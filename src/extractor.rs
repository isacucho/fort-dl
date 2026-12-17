use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use memmap2::Mmap;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use crate::config::canonical_bundle_folder;
use crate::parser::{decompress_chunk, parse_chunkdb};
use crate::types::{FileEntry, GUID};
use crate::utils::wrap_disk_full_error;

/// Result of extracting files for a tag
#[derive(Debug, Default)]
pub struct TagExtractionResult {
    pub extracted_count: usize,
    pub skipped_count: usize,
    pub skipped_existing: usize,
    pub total_bytes: u64,
}

/// Memory-mapped chunkdb file with parsed index
pub struct MappedChunkDB {
    pub mmap: Mmap,
    pub chunk_offsets: HashMap<GUID, u64>,
}

impl MappedChunkDB {
    /// Open and parse a chunkdb file
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let mmap = unsafe { Mmap::map(&file)? };
        
        let chunkdb = parse_chunkdb(&mmap)?;
        let mut chunk_offsets = HashMap::with_capacity(chunkdb.locations.len());
        
        for loc in chunkdb.locations {
            chunk_offsets.insert(loc.chunk_id, loc.byte_start);
        }
        
        Ok(MappedChunkDB { mmap, chunk_offsets })
    }
    
    /// Get decompressed chunk data
    pub fn get_chunk(&self, guid: &GUID) -> Option<Vec<u8>> {
        let offset = self.chunk_offsets.get(guid)?;
        decompress_chunk(&self.mmap, *offset).ok()
    }
    
    /// Check if this chunkdb contains a chunk
    pub fn contains(&self, guid: &GUID) -> bool {
        self.chunk_offsets.contains_key(guid)
    }
}

/// Index of all available chunks across multiple chunkdb files
pub struct ChunkIndex {
    /// Map from chunk GUID to index of chunkdb file that contains it
    pub chunk_to_db: HashMap<GUID, usize>,
    /// Memory-mapped chunkdb files
    pub dbs: Vec<MappedChunkDB>,
}

impl ChunkIndex {
    /// Build an index from chunkdb files in cache directory
    pub fn build(cache_dir: &Path, chunkdb_files: &[String], pb: &ProgressBar) -> Result<Self> {
        let mut chunk_to_db = HashMap::new();
        let mut dbs = Vec::with_capacity(chunkdb_files.len());
        
        pb.set_length(chunkdb_files.len() as u64);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("  [{bar:40.cyan/blue}] {pos}/{len} {msg}")
                .unwrap()
                .progress_chars("█▓░"),
        );
        pb.set_message("indexing...");
        
        for chunkdb_path in chunkdb_files.iter() {
            let filename = chunkdb_path.split('/').last().unwrap_or("unknown.chunkdb");
            let local_path = cache_dir.join(filename);
            
            if !local_path.exists() {
                pb.inc(1);
                continue;
            }
            
            match MappedChunkDB::open(&local_path) {
                Ok(db) => {
                    let db_idx = dbs.len();
                    for guid in db.chunk_offsets.keys() {
                        chunk_to_db.insert(guid.clone(), db_idx);
                    }
                    dbs.push(db);
                }
                Err(e) => {
                    eprintln!("Warning: Failed to open {}: {}", filename, e);
                }
            }
            
            pb.inc(1);
        }
        
        pb.finish_and_clear();
        
        Ok(ChunkIndex { chunk_to_db, dbs })
    }
    
    /// Get decompressed chunk data
    pub fn get_chunk(&self, guid: &GUID) -> Option<Vec<u8>> {
        let db_idx = self.chunk_to_db.get(guid)?;
        self.dbs.get(*db_idx)?.get_chunk(guid)
    }
    
    /// Check if a chunk is available
    pub fn contains(&self, guid: &GUID) -> bool {
        self.chunk_to_db.contains_key(guid)
    }
    
    /// Get the set of all chunk GUIDs
    pub fn all_guids(&self) -> HashSet<GUID> {
        self.chunk_to_db.keys().cloned().collect()
    }
}

/// Build a mapping of which chunks belong to which tag
pub fn build_tag_chunk_map(
    tags: &HashMap<String, Vec<String>>,
    selected_tags: &[String],
    cache_dir: &Path,
) -> HashMap<String, HashSet<GUID>> {
    let mut tag_chunks: HashMap<String, HashSet<GUID>> = HashMap::new();

    for tag in selected_tags {
        tag_chunks.insert(tag.clone(), HashSet::new());

        if let Some(paths) = tags.get(tag) {
            for chunkdb_path in paths {
                let filename = chunkdb_path.split('/').last().unwrap_or("unknown.chunkdb");
                let local_path = cache_dir.join(filename);

                if let Ok(chunkdb_data) = fs::read(&local_path) {
                    if let Ok(chunkdb) = parse_chunkdb(&chunkdb_data) {
                        for loc in &chunkdb.locations {
                            tag_chunks.get_mut(tag).unwrap().insert(loc.chunk_id.clone());
                        }
                    }
                }
            }
        }
    }

    tag_chunks
}

/// Extract a single file using the chunk index
fn extract_single_file(
    file: &FileEntry,
    chunk_index: &ChunkIndex,
    output_path: &Path,
) -> Result<u64> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| wrap_disk_full_error(e, "while creating output directory"))?;
    }
    
    let mut output_file = File::create(output_path)
        .map_err(|e| wrap_disk_full_error(e, "while creating output file"))?;
    let mut total_bytes: u64 = 0;
    
    for part in &file.chunk_parts {
        let chunk_data = chunk_index
            .get_chunk(&part.parent_guid)
            .ok_or_else(|| anyhow::anyhow!("Missing chunk {}", part.parent_guid.to_hex_string()))?;
        
        let start = part.offset as usize;
        let end = start + part.size as usize;
        
        if end <= chunk_data.len() {
            output_file.write_all(&chunk_data[start..end])
                .map_err(|e| wrap_disk_full_error(e, "while writing extracted data"))?;
            total_bytes += part.size as u64;
        } else {
            return Err(anyhow::anyhow!(
                "Chunk data too small: need {}..{}, have {}",
                start, end, chunk_data.len()
            ));
        }
    }
    
    Ok(total_bytes)
}

/// Extract files for a single tag using streaming/on-demand chunk loading
/// 
/// If `installed_files` is provided, files already in that set will be skipped.
/// If `force` is true, existing files will be overwritten.
pub fn extract_tag_files(
    tag: &str,
    files: &[FileEntry],
    tag_chunk_set: &HashSet<GUID>,
    chunk_index: &ChunkIndex,
    output_dir: &Path,
    pb: &ProgressBar,
    installed_files: Option<&HashSet<String>>,
    force: bool,
) -> Result<TagExtractionResult> {
    let folder_tag = canonical_bundle_folder(tag);
    let base_output = output_dir.join("InstalledBundles").join(folder_tag);
    fs::create_dir_all(&base_output)
        .map_err(|e| wrap_disk_full_error(e, "while creating tag output directory"))?;

    let extractable_files: Vec<_> = files
        .iter()
        .filter(|file| {
            let has_tag_chunk = file.chunk_parts.iter()
                .any(|part| tag_chunk_set.contains(&part.parent_guid));
            let all_from_tag = file.chunk_parts.iter()
                .all(|part| tag_chunk_set.contains(&part.parent_guid));
            let all_available = file.chunk_parts.iter()
                .all(|part| chunk_index.contains(&part.parent_guid));
            has_tag_chunk && all_from_tag && all_available
        })
        .collect();

    let total_files = files
        .iter()
        .filter(|file| {
            file.chunk_parts
                .iter()
                .any(|part| tag_chunk_set.contains(&part.parent_guid))
        })
        .count();
    
    let skipped = total_files - extractable_files.len();

    let (to_extract, already_installed): (Vec<_>, Vec<_>) = if let Some(installed) = installed_files {
        if force {
            (extractable_files, Vec::new())
        } else {
            extractable_files.into_iter().partition(|file| !installed.contains(&file.filename))
        }
    } else {
        (extractable_files, Vec::new())
    };

    let skipped_existing = already_installed.len();

    pb.set_length(to_extract.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("  [{bar:40.cyan/blue}] {pos}/{len} {msg}")
            .unwrap()
            .progress_chars("█▓░"),
    );
    pb.set_message(format!("{}...", tag));

    let extracted_count = AtomicUsize::new(0);
    let total_bytes = AtomicU64::new(0);
    let pb = Arc::new(pb.clone());

    let results: Vec<Result<u64>> = to_extract
        .par_iter()
        .map(|file| {
            let output_path = base_output.join(&file.filename);
            let result = extract_single_file(file, chunk_index, &output_path);
            
            if let Ok(bytes) = &result {
                extracted_count.fetch_add(1, Ordering::Relaxed);
                total_bytes.fetch_add(*bytes, Ordering::Relaxed);
            }
            
            pb.inc(1);
            result
        })
        .collect();

    let errors: Vec<_> = results.iter().filter(|r| r.is_err()).collect();
    if !errors.is_empty() && errors.len() <= 5 {
        for err in errors {
            if let Err(e) = err {
                eprintln!("  Warning: {}", e);
            }
        }
    }

    let final_extracted = extracted_count.load(Ordering::Relaxed);
    let final_bytes = total_bytes.load(Ordering::Relaxed);

    pb.finish_and_clear();

    Ok(TagExtractionResult {
        extracted_count: final_extracted,
        skipped_count: skipped,
        skipped_existing,
        total_bytes: final_bytes,
    })
}
