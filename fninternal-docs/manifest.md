# Manifest File Format

Manifest files (`.manifest`) describe how game files are composed from chunks. They contain metadata about all files in a build and which chunks make up each file.

## File Structure

```
┌─────────────────────────────────────┐
│ FManifestHeader                     │
├─────────────────────────────────────┤
│ Compressed/Raw Manifest Data        │
│  ├─ FManifestMeta                   │
│  ├─ FChunkDataList                  │
│  ├─ FFileManifestList               │
│  └─ FCustomFields                   │
└─────────────────────────────────────┘
```

## FManifestHeader

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | u32 | Magic | `0x44BEC00C` |
| 0x04 | 4 | i32 | HeaderSize | Size of this header |
| 0x08 | 4 | i32 | DataSizeUncompressed | Uncompressed data size |
| 0x0C | 4 | i32 | DataSizeCompressed | Compressed data size |
| 0x10 | 20 | [u8; 20] | SHAHash | SHA1 hash of data |
| 0x24 | 1 | u8 | StoredAs | Storage flags |
| 0x25 | 4 | i32 | Version | Manifest version |

### StoredAs Flags

| Bit | Meaning |
|-----|---------|
| 0x01 | Compressed (zlib) |

## Manifest Data (after decompression)

### FManifestMeta

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | u32 | DataSize | Size of meta section |
| 0x04 | 1 | u8 | DataVersion | Meta data version |
| ... | var | FString | FeatureLevel | Feature level string |
| ... | 1 | u8 | bIsFileData | Is file data |
| ... | 4 | u32 | AppId | Application ID |
| ... | var | FString | AppName | Application name |
| ... | var | FString | BuildVersion | Build version string |
| ... | var | FString | LaunchExe | Launch executable |
| ... | var | FString | LaunchCommand | Launch command |

### FChunkDataList

Contains information about all chunks referenced in the manifest.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | u32 | DataSize | Size of chunk list section |
| 0x04 | 1 | u8 | DataVersion | Chunk list version |
| 0x05 | 4 | u32 | ChunkCount | Number of chunks |

For each chunk:
- **GUID** (16 bytes) - Unique chunk identifier
- **Hash** (8 bytes, u64) - Rolling hash
- **SHAHash** (20 bytes) - SHA1 hash
- **Group** (1 byte, u8) - Chunk group number
- **WindowSize** (4 bytes, u32) - Decompression window
- **FileSize** (8 bytes, u64) - Uncompressed size

### FFileManifestList

Contains information about all files and how they're composed from chunks.

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | u32 | DataSize | Size of file list section |
| 0x04 | 1 | u8 | DataVersion | File list version |
| 0x05 | 4 | u32 | FileCount | Number of files |

For each file:
- **FileName** (FString) - Relative file path
- **SymlinkTarget** (FString) - Symlink target (usually empty)
- **SHAHash** (20 bytes) - SHA1 of complete file
- **FileMetaFlags** (1 byte, u8) - File flags
- **InstallTags** (array of FString) - Installation tags
- **ChunkParts** (array) - How to assemble the file

### ChunkPart Structure

Each ChunkPart describes a piece of a file:

| Size | Type | Field | Description |
|------|------|-------|-------------|
| 4 | u32 | DataSize | Size of this part entry |
| 16 | GUID | ParentGUID | Which chunk contains this data |
| 4 | u32 | Offset | Offset within decompressed chunk |
| 4 | u32 | Size | Size of data to copy |

## File Assembly

To reconstruct a file:

1. Read the file's ChunkParts list
2. For each ChunkPart:
   - Find the chunk by ParentGUID
   - Decompress the chunk
   - Copy `Size` bytes starting at `Offset`
3. Concatenate all parts in order

## Example

A file `FortniteGame/Content/Paks/pakchunk0.pak` might have:

```
ChunkParts:
  [0] ParentGUID: ABC123..., Offset: 0, Size: 1048576
  [1] ParentGUID: DEF456..., Offset: 0, Size: 1048576
  [2] ParentGUID: GHI789..., Offset: 0, Size: 524288
```

The file is 2.5 MB, composed of 3 chunks.

## FString Format

Strings are length-prefixed:

| Size | Type | Field |
|------|------|-------|
| 4 | u32 | Length (including null terminator) |
| Length | [u8] | UTF-8 string data |

If Length is 0, the string is empty.

## GUID Format

GUIDs are stored as 4 little-endian u32 values:

```
struct GUID {
    A: u32,
    B: u32,
    C: u32,
    D: u32,
}
```

Displayed as: `{A:08X}{B:08X}{C:08X}{D:08X}`

