use anyhow::Result;
use byteorder::{LittleEndian, ReadBytesExt};
use std::collections::HashMap;
use std::io::Read;

/// 128-bit GUID used for chunk identification
#[derive(Debug, Clone)]
pub struct GUID {
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub d: u32,
}

impl GUID {
    pub fn read<R: Read>(reader: &mut R) -> Result<Self> {
        Ok(GUID {
            a: reader.read_u32::<LittleEndian>()?,
            b: reader.read_u32::<LittleEndian>()?,
            c: reader.read_u32::<LittleEndian>()?,
            d: reader.read_u32::<LittleEndian>()?,
        })
    }

    pub fn to_hex_string(&self) -> String {
        format!("{:08X}{:08X}{:08X}{:08X}", self.a, self.b, self.c, self.d)
    }
}

impl PartialEq for GUID {
    fn eq(&self, other: &Self) -> bool {
        self.a == other.a && self.b == other.b && self.c == other.c && self.d == other.d
    }
}

impl Eq for GUID {}

impl std::hash::Hash for GUID {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.a.hash(state);
        self.b.hash(state);
        self.c.hash(state);
        self.d.hash(state);
    }
}

/// Information about a single chunk in the manifest
#[derive(Debug)]
pub struct ChunkInfo {
    pub guid: GUID,
    pub hash: u64,
    pub sha_hash: [u8; 20],
    pub group: u8,
    pub window_size: u32,
    pub file_size: u64,
}

/// A part of a file that references a chunk
#[derive(Debug)]
pub struct ChunkPart {
    pub data_size: u32,
    pub parent_guid: GUID,
    pub offset: u32,
    pub size: u32,
}

/// A file entry in the manifest
#[derive(Debug)]
pub struct FileEntry {
    pub filename: String,
    pub sha_hash: [u8; 20],
    pub chunk_parts: Vec<ChunkPart>,
}

/// Parsed manifest containing all chunks and files
#[derive(Debug)]
pub struct Manifest {
    pub chunks: Vec<ChunkInfo>,
    pub files: Vec<FileEntry>,
    pub chunk_lookup: HashMap<GUID, usize>,
}

/// Location of a chunk within a chunkdb file
#[derive(Debug)]
pub struct ChunkLocation {
    pub chunk_id: GUID,
    pub byte_start: u64,
    pub byte_size: u32,
}

/// Parsed chunkdb table of contents
#[derive(Debug)]
pub struct ChunkDB {
    pub locations: Vec<ChunkLocation>,
}

/// Download task information
#[derive(Debug, Clone)]
pub struct DownloadTask {
    pub url: String,
    pub local_path: std::path::PathBuf,
    pub expected_size: Option<u64>,
    pub expected_hash: Option<String>,
}

/// Result of a download operation
#[derive(Debug)]
pub struct DownloadResult {
    pub path: std::path::PathBuf,
    pub data: Vec<u8>,
    pub was_cached: bool,
    pub verified: bool,
}

