# ChunkDB File Format

ChunkDB files (`.chunkdb`) are container files that hold multiple compressed chunks. They provide efficient storage and delivery of game content.

## File Structure

```
┌─────────────────────────────────────┐
│ FChunkDatabaseHeader                │
├─────────────────────────────────────┤
│ Table of Contents (TOC)             │
│  └─ FChunkLocation[]                │
├─────────────────────────────────────┤
│ Chunk Data                          │
│  ├─ Chunk 0 (FChunkHeader + data)   │
│  ├─ Chunk 1 (FChunkHeader + data)   │
│  └─ ...                             │
└─────────────────────────────────────┘
```

## FChunkDatabaseHeader

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | u32 | Magic | `0xB1FE3AA3` |
| 0x04 | 4 | u32 | Version | Header version |
| 0x08 | 4 | u32 | HeaderSize | Size of header + TOC |
| 0x0C | 8 | u64 | DataSize | Total size of chunk data |
| 0x14 | 4 | u32 | ChunkCount | Number of chunks in file |

### Version History

| Version | Changes |
|---------|---------|
| 1 | Initial version |
| 2 | Added HeaderSize field |

## Table of Contents (FChunkLocation)

Immediately after the header, there's an array of `ChunkCount` entries:

| Size | Type | Field | Description |
|------|------|-------|-------------|
| 16 | GUID | ChunkId | Unique chunk identifier |
| 8 | u64 | ByteStart | **Absolute** offset in file |
| 4 | u32 | ByteSize | Size of chunk (header + data) |

**Important**: `ByteStart` is an absolute offset from the beginning of the file, NOT relative to the data section.

## Chunk Data Section

After the TOC, the actual chunk data begins. Each chunk is stored as:

1. FChunkHeader (see [chunk.md](./chunk.md))
2. Compressed or raw chunk data

## Example Layout

```
Offset 0x0000: Header
  Magic: 0xB1FE3AA3
  Version: 2
  HeaderSize: 0x100
  DataSize: 0x500000
  ChunkCount: 3

Offset 0x0018: TOC Entry 0
  ChunkId: {ABC12345...}
  ByteStart: 0x100      <- Points to chunk at 0x100
  ByteSize: 0x180000

Offset 0x0034: TOC Entry 1
  ChunkId: {DEF67890...}
  ByteStart: 0x180100   <- Points to chunk at 0x180100
  ByteSize: 0x180000

Offset 0x0050: TOC Entry 2
  ChunkId: {GHI11111...}
  ByteStart: 0x300100
  ByteSize: 0x200000

Offset 0x0100: Chunk 0 Data
  [FChunkHeader]
  [Compressed Data]

Offset 0x180100: Chunk 1 Data
  [FChunkHeader]
  [Compressed Data]

Offset 0x300100: Chunk 2 Data
  [FChunkHeader]
  [Compressed Data]
```

## Reading a ChunkDB

```rust
// Pseudocode
fn read_chunkdb(data: &[u8]) -> ChunkDB {
    let magic = read_u32(data, 0);
    assert!(magic == 0xB1FE3AA3);
    
    let version = read_u32(data, 4);
    let header_size = read_u32(data, 8);
    let data_size = read_u64(data, 12);
    let chunk_count = read_u32(data, 20);
    
    let mut locations = Vec::new();
    let mut pos = 24; // After header
    
    for _ in 0..chunk_count {
        let chunk_id = read_guid(data, pos);
        let byte_start = read_u64(data, pos + 16);
        let byte_size = read_u32(data, pos + 24);
        
        locations.push(ChunkLocation {
            chunk_id,
            byte_start,  // Absolute offset!
            byte_size,
        });
        
        pos += 28;
    }
    
    ChunkDB { locations }
}
```

## Extracting a Chunk

```rust
fn extract_chunk(chunkdb: &[u8], location: &ChunkLocation) -> Vec<u8> {
    // Seek to absolute offset
    let chunk_data = &chunkdb[location.byte_start as usize..];
    
    // Parse chunk header and decompress
    decompress_chunk(chunk_data)
}
```

## File Naming Convention

ChunkDB files follow this naming pattern:
```
{ManifestId}_{TagName}.part{N}.chunkdb
```

Examples:
- `NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_FrontEnd.part1.chunkdb`
- `NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_Lang.de.chunkdb`
- `NSPC0BUObfR2e9vFG0yw6Q3WG92F3A_GFP_BRRoot.part1.chunkdb`

Tags with many chunks are split across multiple part files.

## Validation

When loading cached ChunkDB files, validate:

1. **Magic number** - Must be `0xB1FE3AA3`
2. **File size** - Must match expected size from Full.ini
3. **Chunk integrity** - Each chunk should have valid magic `0xB1FE3AA2`

