# Fortnite Internal File Formats Documentation

This documentation covers the internal file formats used by Fortnite's content delivery system on mobile platforms (Android/iOS).

## Overview

Fortnite uses Epic Games' Build Patch Services (BPS) for content delivery. The system consists of:

1. **Manifest files** - Describe all files and their chunk composition
2. **ChunkDB files** - Container files holding compressed chunks
3. **Chunk files** - Individual compressed data blocks
4. **Full.ini** - Configuration file mapping tags to ChunkDB files

## Table of Contents

- [Manifest Format](./manifest.md)
- [ChunkDB Format](./chunkdb.md)
- [Chunk Format](./chunk.md)
- [Full.ini Format](./full-ini.md)
- [USMAP Format](./usmap.md)
- [Directory Structure](./directory-structure.md)

## CDN Structure

Files are hosted on Epic's CDN at:
```
https://epicgames-download1.akamaized.net/Builds/Fortnite/Content/CloudDir/
```

Typical paths:
- `{manifest_id}/Full.ini` - Tag configuration
- `{manifest_id}.manifest` - Build manifest
- `/ChunkDbs/{manifest_id}_{tag}.part{N}.chunkdb` - Chunk database files

## Quick Reference

| File Type | Magic Number | Description |
|-----------|--------------|-------------|
| Manifest | `0x44BEC00C` | File composition data |
| ChunkDB | `0xB1FE3AA3` | Chunk container |
| Chunk | `0xB1FE3AA2` | Compressed data block |
| USMAP | `0x30C4` | Type mappings |

## Related Tools

- **FModel** - Asset viewer/extractor
- **CUE4Parse** - C# library for parsing UE4/5 assets
- **This downloader** - Downloads and extracts content from BPS

