# Chunk File Format

Chunks are the fundamental data units in Epic's Build Patch Services. Each chunk contains compressed game data that can be combined with other chunks to form complete files.

## File Structure

```
┌─────────────────────────────────────┐
│ FChunkHeader                        │
├─────────────────────────────────────┤
│ Chunk Data (compressed or raw)      │
└─────────────────────────────────────┘
```

## FChunkHeader

| Offset | Size | Type | Field | Description |
|--------|------|------|-------|-------------|
| 0x00 | 4 | u32 | Magic | `0xB1FE3AA2` |
| 0x04 | 4 | u32 | Version | Header version |
| 0x08 | 4 | u32 | HeaderSize | Size of header |
| 0x0C | 4 | u32 | DataSizeCompressed | Size of data after header |
| 0x10 | 16 | GUID | GUID | Unique chunk identifier |
| 0x20 | 8 | u64 | RollingHash | Rolling hash for verification |
| 0x28 | 1 | u8 | StoredAs | Storage/compression flags |
| 0x29 | 20 | [u8; 20] | SHAHash | SHA1 hash (optional) |
| 0x3D | 1 | u8 | HashType | Hash type flags |

**Note**: Field offsets may vary by version. Always use `HeaderSize` to find data start.

### Version History

| Version | Min Header Size | Changes |
|---------|-----------------|---------|
| 1 | 41 | Initial version |
| 2 | 62 | Added SHAHash, HashType |
| 3 | 62 | Current version |

### StoredAs Flags (EChunkStorageFlags)

| Value | Name | Description |
|-------|------|-------------|
| 0x00 | None | Uncompressed data |
| 0x01 | Compressed | Zlib compressed |
| 0x02 | Encrypted | AES encrypted (rare) |

### HashType Flags (EChunkHashFlags)

| Bit | Name | Description |
|-----|------|-------------|
| 0x01 | RollingPoly64 | Has rolling hash |
| 0x02 | Sha1 | Has SHA1 hash |

## Decompression

### Zlib Compressed (StoredAs & 0x01)

```rust
fn decompress_chunk(data: &[u8], offset: u64) -> Vec<u8> {
    let header = parse_header(data, offset);
    
    let compressed_data = &data[
        (offset + header.header_size) as usize..
        (offset + header.header_size + header.data_size) as usize
    ];
    
    if header.stored_as & 0x01 != 0 {
        // Zlib decompress
        let mut decoder = ZlibDecoder::new(compressed_data);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)?;
        decompressed
    } else {
        // Raw data
        compressed_data.to_vec()
    }
}
```

### Typical Decompressed Size

Chunks typically decompress to 1 MiB (1,048,576 bytes), though the last chunk of a file may be smaller.

## Chunk Identification

Chunks are identified by their GUID. The GUID is used to:
1. Look up chunks in the manifest's FChunkDataList
2. Find chunks in ChunkDB files via the TOC
3. Reference chunks in file ChunkParts

## Example Hex Dump

```
00000000: a2 3a fe b1 03 00 00 00  3e 00 00 00 00 10 00 00  .:......>.......
00000010: 12 34 56 78 9a bc de f0  12 34 56 78 9a bc de f0  .4Vx.....4Vx....
00000020: ab cd ef 12 34 56 78 9a  01 00 00 00 00 00 00 00  ....4Vx.........
00000030: 00 00 00 00 00 00 00 00  00 00 00 00 00 00 03     ...............

Parsed:
  Magic: 0xB1FE3AA2 ✓
  Version: 3
  HeaderSize: 62 (0x3E)
  DataSizeCompressed: 4096 (0x1000)
  GUID: 78563412-F0DEBC9A-78563412-F0DEBC9A
  RollingHash: 0x9A78563412EFCDAB
  StoredAs: 0x01 (Compressed)
  SHAHash: 00000000...
  HashType: 0x03 (RollingPoly64 | Sha1)
```

## Chunk Groups

Chunks are organized into groups (0-255) based on their content. The group number is stored in the manifest's FChunkDataList and can be used to:
- Organize chunks by type
- Prioritize downloads
- Group related content

## Window Size

The `WindowSize` field in the manifest's chunk info indicates the decompression window size, typically 1 MiB. This is the maximum size of decompressed data from a single chunk.

## Integrity Verification

To verify a chunk:

1. **Magic check**: First 4 bytes must be `0xB1FE3AA2`
2. **SHA1 hash**: If HashType includes Sha1 flag, verify against SHAHash
3. **Rolling hash**: If HashType includes RollingPoly64, verify against RollingHash
4. **Decompression**: Data must decompress without errors

```rust
fn verify_chunk(chunk: &[u8], expected_sha: &[u8; 20]) -> bool {
    let decompressed = decompress_chunk(chunk, 0);
    let actual_sha = sha1(&decompressed);
    actual_sha == expected_sha
}
```

