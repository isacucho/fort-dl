use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use rayon::prelude::*;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::types::FileEntry;

/// Information about an installed file
#[derive(Debug, Clone)]
pub struct InstalledFile {
    pub path: String,
    pub size: u64,
    pub sha_hash: Option<[u8; 20]>,
    pub verified: bool,
}

/// Information about an installed tag from the journal
#[derive(Debug, Clone)]
pub struct InstalledTag {
    pub name: String,
    pub manifest_name: Option<String>,
    pub last_update_time: Option<String>,
    pub last_access_time: Option<String>,
    pub has_chunkdb_source: bool,
}

/// Parsed journal information
#[derive(Debug, Clone, Default)]
pub struct JournalInfo {
    pub version: u32,
    pub branch: String,
    pub tags: HashMap<String, InstalledTag>,
}

/// Result of scanning an installation
#[derive(Debug)]
pub struct ScanResult {
    pub journal: Option<JournalInfo>,
    pub installed_tags: Vec<String>,
    pub files: HashMap<String, InstalledFile>,
    pub total_size: u64,
    pub verified_count: usize,
    pub corrupted_count: usize,
    pub missing_count: usize,
}

/// Parse the ManifestArchive.journal file
pub fn parse_journal(path: &Path) -> Result<JournalInfo> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    
    let mut journal = JournalInfo::default();
    let mut current_section: Option<String> = None;
    let mut current_tag: Option<InstalledTag> = None;
    
    for line in reader.lines() {
        let line = line?;
        let line = line.trim();
        
        if line.is_empty() {
            if let Some(tag) = current_tag.take() {
                journal.tags.insert(tag.name.clone(), tag);
            }
            continue;
        }
        
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(tag) = current_tag.take() {
                journal.tags.insert(tag.name.clone(), tag);
            }
            
            let section = &line[1..line.len() - 1];
            current_section = Some(section.to_string());
            
            if section != "ManifestVersion" {
                current_tag = Some(InstalledTag {
                    name: section.to_string(),
                    manifest_name: None,
                    last_update_time: None,
                    last_access_time: None,
                    has_chunkdb_source: false,
                });
            }
        } else if let Some(eq_pos) = line.find('=') {
            let key = &line[..eq_pos];
            let value = &line[eq_pos + 1..];
            
            match current_section.as_deref() {
                Some("ManifestVersion") => {
                    match key {
                        "Version" => journal.version = value.parse().unwrap_or(1),
                        "Branch" => journal.branch = value.to_string(),
                        _ => {}
                    }
                }
                Some(_) => {
                    if let Some(ref mut tag) = current_tag {
                        match key {
                            "ManifestName" => tag.manifest_name = Some(value.to_string()),
                            "LastUpdateTime" => tag.last_update_time = Some(value.to_string()),
                            "LastAccessTime" => tag.last_access_time = Some(value.to_string()),
                            "LastContentBackgroundDownloadType" => {
                                tag.has_chunkdb_source = value.contains("ChunkDBs");
                            }
                            _ => {}
                        }
                    }
                }
                None => {}
            }
        }
    }
    
    if let Some(tag) = current_tag {
        journal.tags.insert(tag.name.clone(), tag);
    }
    
    Ok(journal)
}

/// Check if a tag is considered "installed" based on journal entry
impl InstalledTag {
    pub fn is_installed(&self) -> bool {
        // A tag is installed if it has a manifest name and a non-null LastUpdateTime
        self.manifest_name.is_some() 
            && self.last_update_time.as_deref() != Some("0001.01.01-00.00.00")
            && self.last_update_time.is_some()
    }
    
    /// Check if the tag has files (vs just being marked for download)
    pub fn has_files(&self) -> bool {
        self.manifest_name.is_some()
    }
}

/// Compute SHA1 hash of a file
pub fn compute_file_sha1(path: &Path) -> Result<[u8; 20]> {
    let mut file = File::open(path)?;
    let mut hasher = Sha1::new();
    let mut buffer = [0u8; 8192];
    
    loop {
        let bytes_read = file.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    
    let result = hasher.finalize();
    let mut hash = [0u8; 20];
    hash.copy_from_slice(&result);
    Ok(hash)
}

/// Scan an installation directory to find installed files
pub fn scan_installation(
    output_dir: &Path,
    manifest_files: Option<&[FileEntry]>,
    verify_hashes: bool,
    pb: &ProgressBar,
) -> Result<ScanResult> {
    let bundles_dir = output_dir.join("InstalledBundles");
    let journal_path = bundles_dir.join("ManifestArchive.journal");
    
    let journal = if journal_path.exists() {
        parse_journal(&journal_path).ok()
    } else {
        None
    };
    
    let installed_tags: Vec<String> = journal
        .as_ref()
        .map(|j| {
            j.tags
                .iter()
                .filter(|(_, tag)| tag.has_files())
                .map(|(name, _)| name.clone())
                .collect()
        })
        .unwrap_or_default();
    
    let mut files: HashMap<String, InstalledFile> = HashMap::new();
    let mut total_size: u64 = 0;
    
    if bundles_dir.exists() {
        let all_files: Vec<_> = walkdir::WalkDir::new(&bundles_dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| {
                let name = e.file_name().to_string_lossy();
                !name.ends_with(".journal") && !name.ends_with(".json")
            })
            .collect();
        
        pb.set_length(all_files.len() as u64);
        pb.set_style(
            ProgressStyle::default_bar()
                .template("  [{bar:40.cyan/blue}] {pos}/{len} {msg}")
                .unwrap()
                .progress_chars("█▓░"),
        );
        pb.set_message("scanning files...");
        
        for entry in all_files {
            let path = entry.path();
            let relative_path = path
                .strip_prefix(&bundles_dir)
                .unwrap_or(path)
                .to_string_lossy()
                .to_string();
            
            if let Ok(metadata) = fs::metadata(path) {
                let size = metadata.len();
                total_size += size;
                
                files.insert(
                    relative_path,
                    InstalledFile {
                        path: path.to_string_lossy().to_string(),
                        size,
                        sha_hash: None,
                        verified: false,
                    },
                );
            }
            
            pb.inc(1);
        }
    }
    
    let (verified_count, corrupted_count, missing_count) = if verify_hashes {
        if let Some(manifest_files) = manifest_files {
            // Reset progress bar for verification phase
            pb.set_position(0);
            pb.set_message("verifying...");
            verify_files(&mut files, manifest_files, &bundles_dir, pb)?
        } else {
            pb.finish_and_clear();
            (0, 0, 0)
        }
    } else {
        pb.finish_and_clear();
        (0, 0, 0)
    };
    
    Ok(ScanResult {
        journal,
        installed_tags,
        files,
        total_size,
        verified_count,
        corrupted_count,
        missing_count,
    })
}

/// Verify installed files against manifest
fn verify_files(
    files: &mut HashMap<String, InstalledFile>,
    manifest_files: &[FileEntry],
    _bundles_dir: &Path,
    pb: &ProgressBar,
) -> Result<(usize, usize, usize)> {
    // Manifest contains raw filenames, but files are stored under tag subdirectories
    let mut expected_files: HashMap<String, &FileEntry> = HashMap::new();
    for file in manifest_files {
        expected_files.insert(file.filename.clone(), file);
    }
    
    let verified_count = AtomicUsize::new(0);
    let corrupted_count = AtomicUsize::new(0);
    
    let verifiable: Vec<_> = files
        .iter()
        .filter_map(|(rel_path, installed)| {
            // Format: TagName/path/to/file.ext
            if let Some(slash_pos) = rel_path.find('/') {
                let filename = &rel_path[slash_pos + 1..];
                if let Some(manifest_file) = expected_files.get(filename) {
                    return Some((rel_path.clone(), installed.clone(), *manifest_file));
                }
            }
            None
        })
        .collect();
    
    if verifiable.is_empty() {
        pb.finish_and_clear();
        return Ok((0, 0, 0));
    }
    
    pb.set_length(verifiable.len() as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("  [{bar:40.cyan/blue}] {pos}/{len} verifying...")
            .unwrap()
            .progress_chars("█▓░"),
    );
    
    let results: Vec<(String, bool, Option<[u8; 20]>)> = verifiable
        .par_iter()
        .map(|(rel_path, installed, manifest_file)| {
            let path = Path::new(&installed.path);
            
            if let Ok(hash) = compute_file_sha1(path) {
                let verified = hash == manifest_file.sha_hash;
                if verified {
                    verified_count.fetch_add(1, Ordering::Relaxed);
                } else {
                    corrupted_count.fetch_add(1, Ordering::Relaxed);
                }
                pb.inc(1);
                (rel_path.clone(), verified, Some(hash))
            } else {
                pb.inc(1);
                (rel_path.clone(), false, None)
            }
        })
        .collect();
    
    pb.finish_and_clear();
    
    for (rel_path, verified, hash) in results {
        if let Some(file) = files.get_mut(&rel_path) {
            file.verified = verified;
            file.sha_hash = hash;
        }
    }
    
    let installed_filenames: HashSet<_> = files
        .keys()
        .filter_map(|rel_path| {
            rel_path.find('/').map(|pos| &rel_path[pos + 1..])
        })
        .collect();
    
    let missing_count = manifest_files
        .iter()
        .filter(|f| !installed_filenames.contains(f.filename.as_str()))
        .count();
    
    Ok((
        verified_count.load(Ordering::Relaxed),
        corrupted_count.load(Ordering::Relaxed),
        missing_count,
    ))
}

/// Check which files from the manifest are already installed and verified
pub fn get_installed_files(
    scan_result: &ScanResult,
    manifest_files: &[FileEntry],
) -> HashSet<String> {
    let mut installed = HashSet::new();
    
    let installed_paths: HashMap<&str, &InstalledFile> = scan_result
        .files
        .iter()
        .filter_map(|(rel_path, file)| {
            rel_path.find('/').map(|pos| (&rel_path[pos + 1..], file))
        })
        .collect();
    
    for manifest_file in manifest_files {
        if let Some(installed_file) = installed_paths.get(manifest_file.filename.as_str()) {
            if installed_file.verified || installed_file.sha_hash.is_none() {
                installed.insert(manifest_file.filename.clone());
            }
        }
    }
    
    installed
}

/// Get tags that need files extracted (not already fully installed)
pub fn get_tags_needing_extraction(
    scan_result: &ScanResult,
    selected_tags: &[String],
    tag_files: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    let mut needs_extraction = Vec::new();
    
    for tag in selected_tags {
        if let Some(files) = tag_files.get(tag) {
            let all_installed = files.iter().all(|f| {
                scan_result.files.keys().any(|installed| {
                    if let Some(pos) = installed.find('/') {
                        &installed[pos + 1..] == f.as_str()
                    } else {
                        false
                    }
                })
            });
            
            if !all_installed {
                needs_extraction.push(tag.clone());
            }
        } else {
            needs_extraction.push(tag.clone());
        }
    }
    
    needs_extraction
}

/// Merge a new installation with an existing journal
pub fn merge_journals(
    existing: &JournalInfo,
    new_tags: &[String],
    new_manifest_id: &str,
) -> JournalInfo {
    let mut merged = existing.clone();
    let manifest_name = format!("{}.manifest", new_manifest_id);
    
    for tag in new_tags {
        merged.tags.insert(
            tag.clone(),
            InstalledTag {
                name: tag.clone(),
                manifest_name: Some(manifest_name.clone()),
                last_update_time: Some("0001.01.01-00.00.00".to_string()),
                last_access_time: Some(chrono::Utc::now().format("%Y.%m.%d-%H.%M.%S").to_string()),
                has_chunkdb_source: true,
            },
        );
    }
    
    merged
}
