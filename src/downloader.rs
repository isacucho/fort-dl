use anyhow::Result;
use futures_util::StreamExt;
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Semaphore;

use crate::parser::CHUNKDB_MAGIC;
use crate::types::DownloadResult;
use crate::utils::{format_bytes, wrap_disk_full_error};

/// Statistics for download operations
#[derive(Debug, Default)]
pub struct DownloadStats {
    pub total_files: AtomicUsize,
    pub cached_files: AtomicUsize,
    pub downloaded_files: AtomicUsize,
    pub failed_files: AtomicUsize,
    pub redownloaded_files: AtomicUsize,
    pub total_bytes: AtomicU64,
    pub cached_bytes: AtomicU64,
    pub downloaded_bytes: AtomicU64,
}

impl DownloadStats {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Compute SHA1 hash of data
pub fn compute_sha1(data: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(data);
    let result = hasher.finalize();
    hex::encode(result)
}

/// Validation result for cached files
#[derive(Debug)]
pub enum CacheValidation {
    /// File is valid and can be used
    Valid,
    /// File doesn't exist
    Missing,
    /// File size doesn't match expected
    SizeMismatch { expected: u64, actual: u64 },
    /// File appears truncated or corrupted (invalid magic)
    Corrupted(String),
    /// Hash mismatch
    HashMismatch,
}

/// Validate a cached chunkdb file
pub fn validate_cached_chunkdb(path: &Path, expected_size: Option<u64>) -> CacheValidation {
    let metadata = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return CacheValidation::Missing,
    };

    let actual_size = metadata.len();

    if let Some(expected) = expected_size {
        if actual_size != expected {
            return CacheValidation::SizeMismatch {
                expected,
                actual: actual_size,
            };
        }
    }

    if actual_size >= 4 {
        match fs::read(path) {
            Ok(data) => {
                if data.len() >= 4 {
                    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
                    if magic != CHUNKDB_MAGIC {
                        return CacheValidation::Corrupted(format!(
                            "Invalid magic: 0x{:08X} (expected 0x{:08X})",
                            magic, CHUNKDB_MAGIC
                        ));
                    }
                }
            }
            Err(e) => {
                return CacheValidation::Corrupted(format!("Read error: {}", e));
            }
        }
    }

    CacheValidation::Valid
}

/// Download a single file with size validation
pub async fn download_file(
    client: &reqwest::Client,
    url: &str,
    path: &Path,
    expected_size: Option<u64>,
    force: bool,
) -> Result<DownloadResult> {
    if !force {
        let validation = validate_cached_chunkdb(path, expected_size);
        
        match validation {
            CacheValidation::Valid => {
                let data = fs::read(path)?;
                return Ok(DownloadResult {
                    path: path.to_path_buf(),
                    data,
                    was_cached: true,
                    verified: true,
                });
            }
            CacheValidation::Missing => {}
            CacheValidation::SizeMismatch { expected, actual } => {
                eprintln!(
                    "  ⚠ {} size mismatch ({} vs expected {}), re-downloading",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    format_bytes(actual),
                    format_bytes(expected)
                );
            }
            CacheValidation::Corrupted(reason) => {
                eprintln!(
                    "  ⚠ {} corrupted ({}), re-downloading",
                    path.file_name().unwrap_or_default().to_string_lossy(),
                    reason
                );
            }
            CacheValidation::HashMismatch => {
                eprintln!(
                    "  ⚠ {} hash mismatch, re-downloading",
                    path.file_name().unwrap_or_default().to_string_lossy()
                );
            }
        }
    }

    let response = client.get(url).send().await?;

    if !response.status().is_success() {
        return Err(anyhow::anyhow!(
            "HTTP error {}: {}",
            response.status().as_u16(),
            url
        ));
    }

    let content_length = response.content_length();
    let data = response.bytes().await?.to_vec();

    if let Some(expected_len) = content_length {
        if data.len() as u64 != expected_len {
            return Err(anyhow::anyhow!(
                "Incomplete download: got {} bytes, expected {}",
                data.len(),
                expected_len
            ));
        }
    }

    if let Some(expected) = expected_size {
        if data.len() as u64 != expected {
            return Err(anyhow::anyhow!(
                "Size mismatch: got {} bytes, expected {}",
                data.len(),
                expected
            ));
        }
    }

    if data.len() >= 4 {
        let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if magic != CHUNKDB_MAGIC {
            return Err(anyhow::anyhow!(
                "Invalid chunkdb magic: 0x{:08X}",
                magic
            ));
        }
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| wrap_disk_full_error(e, "while creating cache directory"))?;
    }
    fs::write(path, &data)
        .map_err(|e| wrap_disk_full_error(e, "while writing downloaded file to cache"))?;

    Ok(DownloadResult {
        path: path.to_path_buf(),
        data,
        was_cached: false,
        verified: true,
    })
}

/// Download a file with progress bar (for manifest/ini files)
pub async fn download_file_with_progress(
    client: &reqwest::Client,
    url: &str,
    path: &Path,
    pb: &ProgressBar,
) -> Result<Vec<u8>> {
    let filename = path.file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());

    // Check cache - for non-chunkdb files, just check existence
    if path.exists() {
        let data = fs::read(path)?;
        pb.finish_and_clear();
        return Ok(data);
    }

    pb.set_style(
        ProgressStyle::default_bar()
            .template("  {spinner:.green} [{bar:40.cyan/blue}] {bytes}/{total_bytes} {msg}")
            .unwrap()
            .progress_chars("█▓░"),
    );
    pb.set_message(filename.clone());

    let response = client.get(url).send().await?;
    
    if !response.status().is_success() {
        pb.finish_and_clear();
        return Err(anyhow::anyhow!(
            "HTTP error {}: {}",
            response.status().as_u16(),
            url
        ));
    }
    
    let total_size = response.content_length().unwrap_or(0);
    pb.set_length(total_size);

    let mut stream = response.bytes_stream();
    let mut data = Vec::with_capacity(total_size as usize);

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        data.extend_from_slice(&chunk);
        pb.set_position(data.len() as u64);
    }

    pb.finish_and_clear();

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| wrap_disk_full_error(e, "while creating cache directory"))?;
    }
    fs::write(path, &data)
        .map_err(|e| wrap_disk_full_error(e, "while writing downloaded file to cache"))?;

    Ok(data)
}

/// Download multiple files in parallel with progress tracking and size validation
pub async fn download_files_parallel(
    client: &reqwest::Client,
    downloads: Vec<(String, PathBuf)>,
    expected_sizes: &HashMap<String, u64>,
    concurrency: usize,
    multi_progress: &MultiProgress,
    force: bool,
) -> Result<(Vec<DownloadResult>, DownloadStats)> {
    let stats = Arc::new(DownloadStats::new());
    let semaphore = Arc::new(Semaphore::new(concurrency));
    let client = Arc::new(client.clone());
    let expected_sizes = Arc::new(expected_sizes.clone());

    let total_files = downloads.len();

    let overall_pb = multi_progress.add(ProgressBar::new(total_files as u64));
    overall_pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{bar:40.cyan/blue}] {pos}/{len} ({percent}%) | ⬇ {msg}")
            .unwrap()
            .progress_chars("█▓░"),
    );

    let status_pb = multi_progress.add(ProgressBar::new_spinner());
    status_pb.set_style(
        ProgressStyle::default_spinner()
            .template("{spinner:.blue} {msg}")
            .unwrap(),
    );

    let overall_pb = Arc::new(overall_pb);
    let status_pb = Arc::new(status_pb);

    let tasks: Vec<_> = downloads
        .into_iter()
        .map(|(url, path)| {
            let semaphore = Arc::clone(&semaphore);
            let client = Arc::clone(&client);
            let stats = Arc::clone(&stats);
            let overall_pb = Arc::clone(&overall_pb);
            let status_pb = Arc::clone(&status_pb);
            let expected_sizes = Arc::clone(&expected_sizes);

            // Extract the CDN path from URL to look up expected size
            // Full.ini has paths like "/ChunkDbs/xxx.chunkdb"
            let cdn_path = if url.contains("/ChunkDbs/") {
                url.split("/ChunkDbs/").last()
                    .map(|s| format!("/ChunkDbs/{}", s))
                    .unwrap_or_default()
            } else {
                String::new()
            };

            tokio::spawn(async move {
                let _permit = semaphore.acquire().await.unwrap();

                let filename = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "unknown".to_string());

                status_pb.set_message(format!("downloading {}", filename));

                let expected_size = expected_sizes.get(&cdn_path).copied();

                let result = download_file(&client, &url, &path, expected_size, force).await;

                match &result {
                    Ok(res) => {
                        stats.total_files.fetch_add(1, Ordering::Relaxed);
                        stats.total_bytes.fetch_add(res.data.len() as u64, Ordering::Relaxed);

                        if res.was_cached {
                            stats.cached_files.fetch_add(1, Ordering::Relaxed);
                            stats.cached_bytes.fetch_add(res.data.len() as u64, Ordering::Relaxed);
                        } else {
                            stats.downloaded_files.fetch_add(1, Ordering::Relaxed);
                            stats.downloaded_bytes.fetch_add(res.data.len() as u64, Ordering::Relaxed);
                        }
                    }
                    Err(_) => {
                        stats.failed_files.fetch_add(1, Ordering::Relaxed);
                    }
                }

                overall_pb.inc(1);

                let cached = stats.cached_files.load(Ordering::Relaxed);
                let downloaded = stats.downloaded_files.load(Ordering::Relaxed);
                let downloaded_mb = stats.downloaded_bytes.load(Ordering::Relaxed) / (1024 * 1024);
                overall_pb.set_message(format!(
                    "{} cached, {} downloaded ({} MB)",
                    cached, downloaded, downloaded_mb
                ));

                result
            })
        })
        .collect();

    let mut results = Vec::with_capacity(tasks.len());

    for task in tasks {
        match task.await {
            Ok(Ok(result)) => results.push(result),
            Ok(Err(e)) => {
                eprintln!("Download error: {}", e);
            }
            Err(e) => {
                eprintln!("Task error: {}", e);
            }
        }
    }

    overall_pb.finish_and_clear();
    status_pb.finish_and_clear();

    let final_stats = DownloadStats {
        total_files: AtomicUsize::new(stats.total_files.load(Ordering::Relaxed)),
        cached_files: AtomicUsize::new(stats.cached_files.load(Ordering::Relaxed)),
        downloaded_files: AtomicUsize::new(stats.downloaded_files.load(Ordering::Relaxed)),
        failed_files: AtomicUsize::new(stats.failed_files.load(Ordering::Relaxed)),
        redownloaded_files: AtomicUsize::new(stats.redownloaded_files.load(Ordering::Relaxed)),
        total_bytes: AtomicU64::new(stats.total_bytes.load(Ordering::Relaxed)),
        cached_bytes: AtomicU64::new(stats.cached_bytes.load(Ordering::Relaxed)),
        downloaded_bytes: AtomicU64::new(stats.downloaded_bytes.load(Ordering::Relaxed)),
    };

    Ok((results, final_stats))
}
