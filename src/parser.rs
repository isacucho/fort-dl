use anyhow::{anyhow, Result};
use byteorder::{LittleEndian, ReadBytesExt};
use flate2::read::ZlibDecoder;
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::types::*;

pub const MANIFEST_MAGIC: u32 = 0x44BEC00C;
pub const CHUNKDB_MAGIC: u32 = 0xB1FE3AA3;
pub const CHUNK_MAGIC: u32 = 0xB1FE3AA2;

/// Read an FString (length-prefixed string) from a binary stream
fn read_fstring<R: Read>(reader: &mut R) -> Result<String> {
    let len = reader.read_u32::<LittleEndian>()? as usize;
    if len == 0 {
        return Ok(String::new());
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    // Remove null terminator
    if buf.last() == Some(&0) {
        buf.pop();
    }
    Ok(String::from_utf8_lossy(&buf).to_string())
}

/// Parse an Epic Games manifest file
pub fn parse_manifest(data: &[u8]) -> Result<Manifest> {
    let mut cursor = Cursor::new(data);

    let magic = cursor.read_u32::<LittleEndian>()?;
    if magic != MANIFEST_MAGIC {
        return Err(anyhow!("Invalid manifest magic: 0x{:08X}", magic));
    }

    let header_size = cursor.read_i32::<LittleEndian>()?;
    let data_size_uncompressed = cursor.read_i32::<LittleEndian>()?;
    let _data_size_compressed = cursor.read_i32::<LittleEndian>()?;

    let mut sha_hash = [0u8; 20];
    cursor.read_exact(&mut sha_hash)?;

    let stored_as = cursor.read_u8()?;
    let _version = cursor.read_i32::<LittleEndian>()?;

    cursor.seek(SeekFrom::Start(header_size as u64))?;

    let decompressed_data: Vec<u8> = if stored_as & 0x01 != 0 {
        let mut compressed = vec![0u8; data.len() - header_size as usize];
        cursor.read_exact(&mut compressed)?;

        let mut decoder = ZlibDecoder::new(&compressed[..]);
        let mut decompressed = Vec::with_capacity(data_size_uncompressed as usize);
        decoder.read_to_end(&mut decompressed)?;
        decompressed
    } else {
        data[header_size as usize..].to_vec()
    };

    let mut reader = Cursor::new(&decompressed_data);

    let meta_size = reader.read_u32::<LittleEndian>()?;
    reader.seek(SeekFrom::Start(meta_size as u64))?;

    let _chunk_data_size = reader.read_u32::<LittleEndian>()?;
    let _chunk_data_version = reader.read_u8()?;
    let chunk_count = reader.read_u32::<LittleEndian>()?;

    let mut chunks = Vec::with_capacity(chunk_count as usize);
    let mut chunk_lookup = HashMap::new();

    for i in 0..chunk_count {
        let guid = GUID::read(&mut reader)?;
        chunk_lookup.insert(guid.clone(), i as usize);
        chunks.push(ChunkInfo {
            guid,
            hash: 0,
            sha_hash: [0; 20],
            group: 0,
            window_size: 0,
            file_size: 0,
        });
    }

    for chunk in &mut chunks {
        chunk.hash = reader.read_u64::<LittleEndian>()?;
    }
    for chunk in &mut chunks {
        reader.read_exact(&mut chunk.sha_hash)?;
    }
    for chunk in &mut chunks {
        chunk.group = reader.read_u8()?;
    }
    for chunk in &mut chunks {
        chunk.window_size = reader.read_u32::<LittleEndian>()?;
    }
    for chunk in &mut chunks {
        chunk.file_size = reader.read_u64::<LittleEndian>()?;
    }

    let _file_data_size = reader.read_u32::<LittleEndian>()?;
    let _file_data_version = reader.read_u8()?;
    let file_count = reader.read_u32::<LittleEndian>()?;

    let mut files: Vec<FileEntry> = Vec::with_capacity(file_count as usize);

    for _ in 0..file_count {
        let filename = read_fstring(&mut reader)?;
        files.push(FileEntry {
            filename,
            sha_hash: [0; 20],
            chunk_parts: Vec::new(),
        });
    }

    // Skip symlink targets
    for _ in 0..file_count {
        let _ = read_fstring(&mut reader)?;
    }

    for file in &mut files {
        reader.read_exact(&mut file.sha_hash)?;
    }

    // Skip file meta flags
    for _ in 0..file_count {
        reader.read_u8()?;
    }

    // Skip install tags
    for _ in 0..file_count {
        let tag_count = reader.read_u32::<LittleEndian>()?;
        for _ in 0..tag_count {
            let _ = read_fstring(&mut reader)?;
        }
    }

    for file in &mut files {
        let part_count = reader.read_u32::<LittleEndian>()?;
        file.chunk_parts = Vec::with_capacity(part_count as usize);

        for _ in 0..part_count {
            let data_size = reader.read_u32::<LittleEndian>()?;
            let parent_guid = GUID::read(&mut reader)?;
            let offset = reader.read_u32::<LittleEndian>()?;
            let size = reader.read_u32::<LittleEndian>()?;

            file.chunk_parts.push(ChunkPart {
                data_size,
                parent_guid,
                offset,
                size,
            });
        }
    }

    Ok(Manifest {
        chunks,
        files,
        chunk_lookup,
    })
}

/// Parse a chunkdb file header to get chunk locations
pub fn parse_chunkdb(data: &[u8]) -> Result<ChunkDB> {
    let mut cursor = Cursor::new(data);

    let magic = cursor.read_u32::<LittleEndian>()?;
    if magic != CHUNKDB_MAGIC {
        return Err(anyhow!("Invalid chunkdb magic: 0x{:08X}", magic));
    }

    let _version = cursor.read_u32::<LittleEndian>()?;
    let _header_size = cursor.read_u32::<LittleEndian>()?;
    let _data_size = cursor.read_u64::<LittleEndian>()?;
    let chunk_count = cursor.read_u32::<LittleEndian>()?;

    let mut locations = Vec::with_capacity(chunk_count as usize);

    for _ in 0..chunk_count {
        let chunk_id = GUID::read(&mut cursor)?;
        let byte_start = cursor.read_u64::<LittleEndian>()?;
        let byte_size = cursor.read_u32::<LittleEndian>()?;

        locations.push(ChunkLocation {
            chunk_id,
            byte_start,
            byte_size,
        });
    }

    Ok(ChunkDB { locations })
}

/// Decompress a single chunk from chunkdb data
pub fn decompress_chunk(data: &[u8], offset: u64) -> Result<Vec<u8>> {
    let mut cursor = Cursor::new(data);
    cursor.seek(SeekFrom::Start(offset))?;

    let magic = cursor.read_u32::<LittleEndian>()?;
    if magic != CHUNK_MAGIC {
        return Err(anyhow!("Invalid chunk magic at offset {}", offset));
    }

    let _version = cursor.read_u32::<LittleEndian>()?;
    let header_size = cursor.read_u32::<LittleEndian>()?;
    let data_size = cursor.read_u32::<LittleEndian>()?;

    cursor.seek(SeekFrom::Current(16 + 8))?; // Skip GUID, rolling hash

    let stored_as = cursor.read_u8()?;
    cursor.seek(SeekFrom::Start(offset + header_size as u64))?;

    let mut chunk_data = vec![0u8; data_size as usize];
    cursor.read_exact(&mut chunk_data)?;

    if stored_as & 0x01 != 0 {
        let mut decoder = ZlibDecoder::new(&chunk_data[..]);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)?;
        Ok(decompressed)
    } else {
        Ok(chunk_data)
    }
}

/// Parsed chunkdb info from Full.ini
#[derive(Debug, Clone)]
pub struct ChunkDBInfo {
    pub path: String,
    pub size: u64,
}

/// Parse Full.ini to extract tag -> chunkdb mappings with sizes
pub fn parse_full_ini(content: &str) -> HashMap<String, Vec<String>> {
    parse_full_ini_with_sizes(content)
        .into_iter()
        .map(|(tag, infos)| (tag, infos.into_iter().map(|i| i.path).collect()))
        .collect()
}

/// Parse Full.ini to extract tag -> chunkdb mappings with sizes
pub fn parse_full_ini_with_sizes(content: &str) -> HashMap<String, Vec<ChunkDBInfo>> {
    let mut tags: HashMap<String, Vec<ChunkDBInfo>> = HashMap::new();
    let mut current_tag: Option<String> = None;

    for line in content.lines() {
        let line = line.trim();

        if line.starts_with('[') && line.ends_with(']') {
            // Section header: [manifest_id.manifest,TagName]
            if let Some(comma_pos) = line.rfind(',') {
                let tag = &line[comma_pos + 1..line.len() - 1];
                current_tag = Some(tag.to_string());
                tags.entry(tag.to_string()).or_default();
            }
        } else if line.starts_with("S3Download=") {
            if let Some(ref tag) = current_tag {
                // Parse: S3Download="/ChunkDbs/xxx.chunkdb,size"
                let value = line.trim_start_matches("S3Download=").trim_matches('"');
                if let Some(comma_pos) = value.rfind(',') {
                    let path = value[..comma_pos].to_string();
                    let size = value[comma_pos + 1..]
                        .parse::<u64>()
                        .unwrap_or(0);
                    tags.get_mut(tag).unwrap().push(ChunkDBInfo { path, size });
                }
            }
        }
    }

    tags
}

/// Build a map of chunkdb path -> expected size
pub fn build_size_map(content: &str) -> HashMap<String, u64> {
    let mut size_map = HashMap::new();
    
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("S3Download=") {
            let value = line.trim_start_matches("S3Download=").trim_matches('"');
            if let Some(comma_pos) = value.rfind(',') {
                let path = value[..comma_pos].to_string();
                if let Ok(size) = value[comma_pos + 1..].parse::<u64>() {
                    size_map.insert(path, size);
                }
            }
        }
    }
    
    size_map
}

