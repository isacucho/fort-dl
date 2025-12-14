# USMAP File Format

USMAP files (`.usmap`) are Unreal Engine mapping files that provide type/property schema definitions for parsing game assets. They're essential for reading unversioned Unreal Engine assets.

## Purpose

Fortnite uses **unversioned serialization** for its assets, meaning the assets don't contain their own type information. The USMAP file provides the "dictionary" needed to interpret the binary data in `.pak`, `.ucas`, and `.utoc` files.

## File Structure

```
┌─────────────────────────────────────┐
│ USMAP Header                        │
├─────────────────────────────────────┤
│ Compressed Data (Zstd/Oodle/etc)    │
│  ├─ Names Section                   │
│  ├─ Enums Section                   │
│  └─ Structs Section                 │
└─────────────────────────────────────┘
```

## USMAP Header

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 2 | u16 | Magic | `0x30C4` |
| 0x02 | 1 | u8 | Version | Format version |
| 0x03 | 1 | u8 | Compression | Compression method |
| 0x04 | 4 | u32 | CompressedSize | Size of compressed data |
| 0x08 | 4 | u32 | DecompressedSize | Size after decompression |

### Compression Methods

| Value | Method |
|-------|--------|
| 0 | None |
| 1 | Oodle |
| 2 | Brotli |
| 3 | Zstandard |

### Version History

| Version | Changes |
|---------|---------|
| 0-2 | Legacy formats |
| 3 | Current stable |
| 4 | Extended format |

## Decompressed Data Format

### Names Section

```
u32 NameCount
Names[NameCount]:
    u16 Length
    [u8; Length] UTF-8 String
```

Names are referenced by index throughout the rest of the file.

### Enums Section

```
u32 EnumCount
Enums[EnumCount]:
    u32 NameIndex        // Index into names array
    u8  EnumNamesSize    // Size of value indices (0=u8, 1=u16, 2=u32)
    u8  ValueCount       // Number of enum values
    Values[ValueCount]:
        NameIndex        // Size depends on EnumNamesSize
```

### Structs Section

```
u32 StructCount
Structs[StructCount]:
    u32 NameIndex           // Struct name
    u32 SuperStructIndex    // Parent struct (0xFFFFFFFF if none)
    u16 PropertyCount       // Total properties
    u16 SerializableCount   // Serializable properties
    Properties[SerializableCount]:
        u16 SchemaIndex     // Schema type
        u8  ArrayDim        // Array dimensions
        u32 NameIndex       // Property name
        PropertyType        // Type information (variable)
```

## Property Types

Properties have a type indicator followed by type-specific data:

| Type ID | Name | Additional Data |
|---------|------|-----------------|
| 0 | ByteProperty | EnumNameIndex |
| 1 | BoolProperty | - |
| 2 | IntProperty | - |
| 3 | FloatProperty | - |
| 4 | ObjectProperty | - |
| 5 | NameProperty | - |
| 6 | DelegateProperty | - |
| 7 | DoubleProperty | - |
| 8 | ArrayProperty | InnerType |
| 9 | StructProperty | StructNameIndex |
| 10 | StrProperty | - |
| 11 | TextProperty | - |
| 12 | InterfaceProperty | - |
| 13 | MulticastDelegateProperty | - |
| 14 | WeakObjectProperty | - |
| 15 | LazyObjectProperty | - |
| 16 | AssetObjectProperty | - |
| 17 | SoftObjectProperty | - |
| 18 | UInt64Property | - |
| 19 | UInt32Property | - |
| 20 | UInt16Property | - |
| 21 | Int64Property | - |
| 22 | Int16Property | - |
| 23 | Int8Property | - |
| 24 | MapProperty | KeyType, ValueType |
| 25 | SetProperty | InnerType |
| 26 | EnumProperty | InnerType, EnumNameIndex |
| 27 | FieldPathProperty | - |

## Example: Reading Names

```python
import struct
import zstandard as zstd

with open("fortnite.usmap", "rb") as f:
    data = f.read()

# Parse header
magic = struct.unpack("<H", data[0:2])[0]
assert magic == 0x30C4

version = data[2]
compression = data[3]
compressed_size = struct.unpack("<I", data[4:8])[0]
decompressed_size = struct.unpack("<I", data[8:12])[0]

# Decompress (assuming zstd)
if compression == 3:
    dctx = zstd.ZstdDecompressor()
    decompressed = dctx.decompress(data[12:])

# Read names
pos = 0
name_count = struct.unpack("<I", decompressed[pos:pos+4])[0]
pos += 4

names = []
for _ in range(name_count):
    length = struct.unpack("<H", decompressed[pos:pos+2])[0]
    pos += 2
    name = decompressed[pos:pos+length].decode('utf-8')
    pos += length
    names.append(name)

print(f"Loaded {len(names)} names")
```

## File Naming Convention

USMAP files typically follow this pattern:
```
++Fortnite+Release-{Version}-CL-{Changelist}_zs.usmap
```

The `_zs` suffix indicates Zstandard compression.

Example:
```
++Fortnite+Release-39.10-CL-48971054_zs.usmap
```

## Usage with AES Keys

To extract and read Fortnite assets, you need:

1. **USMAP file** - Provides type mappings
2. **AES key** - Decrypts encrypted pak files

Example AES key format:
```
0x37F0D997D39EEC065AC6245A4A06ADA3D863D7DD984F223F7B0A97513DC573AE
```

## Tools

- **FModel** - GUI tool for viewing/extracting assets
- **CUE4Parse** - C# library for parsing UE assets
- **UModel** - Command-line asset viewer

## Typical Contents

A Fortnite USMAP file contains:
- ~200,000+ names
- ~6,000+ enums
- ~70,000+ structs

This includes all gameplay types, UI elements, cosmetics, and engine types.

