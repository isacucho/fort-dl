mod config;
mod downloader;
mod extractor;
mod journal;
mod parser;
mod scanner;
mod types;
mod utils;

use anyhow::{anyhow, Result};
use clap::Parser;
use indicatif::MultiProgress;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;
use std::sync::atomic::Ordering;

use config::{canonical_bundle_folder, get_available_layers, get_layer_tags, get_tag_layer, BASE_URL};
use downloader::{download_file_with_progress, download_files_parallel};
use extractor::{build_tag_chunk_map, extract_tag_files, ChunkIndex};
use parser::{build_size_map, parse_full_ini, parse_full_ini_with_sizes, parse_manifest};
use scanner::{scan_installation, get_installed_files, ScanResult};
use utils::{
    branch_from_build_version,
    extract_build_version_from_manifest_bytes,
    format_bytes,
    is_full_build_version,
    read_cloudcontent_target_version,
    wrap_disk_full_error,
};

#[derive(Parser, Debug)]
#[command(name = "fort-dl")]
#[command(about = "Download and extract Fortnite content from Epic's CDN")]
#[command(version)]
struct Args {
    /// Manifest ID (e.g., NSPC0BUObfR2e9vFG0yw6Q3WG92F3A)
    #[arg(short, long)]
    manifest_id: Option<String>,

    /// Content tags to download (e.g., FrontEnd, Startup, Lang.de) - can specify multiple
    #[arg(short, long, num_args = 1..)]
    tag: Vec<String>,

    /// Layer to download (e.g., base-game, festival, creative) - can specify multiple.
    /// Acts like adding multiple -t tags. Use --list-tags to see available layers.
    #[arg(long, num_args = 1..)]
    layer: Vec<String>,

    /// Output directory (should be PersistentDownloadDir)
    #[arg(short, long, default_value = "output")]
    output: PathBuf,

    /// Cache directory for downloaded chunks (defaults to OS temp dir)
    #[arg(short, long)]
    cache: Option<PathBuf>,

    /// Keep cache directory after completion (by default, cache is deleted)
    #[arg(long)]
    keep_cache: bool,

    /// List available tags and exit
    #[arg(long)]
    list_tags: bool,

    /// Only download, don't extract
    #[arg(long)]
    download_only: bool,

    /// Download all available tags
    #[arg(long, conflicts_with_all = ["tag", "base_game", "layer"])]
    all: bool,

    /// Number of concurrent downloads (default: 64)
    #[arg(long, default_value = "64")]
    concurrency: usize,

    /// Download base game tags (Startup, FrontEnd, DefaultGameplayChunk, etc.)
    #[arg(long, conflicts_with_all = ["tag", "all", "layer"])]
    base_game: bool,

    /// Quiet mode - less output
    #[arg(short, long)]
    quiet: bool,

    /// Scan existing installation and show what's installed
    #[arg(long)]
    scan: bool,

    /// Verify installed files against manifest SHA1 hashes (works with --scan or during install)
    #[arg(long)]
    verify: bool,

    /// Force re-download of chunkdb files even if cached
    #[arg(long)]
    force_redownload: bool,

    /// Force re-extraction even if files exist
    #[arg(long)]
    force_extract: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let output_arg_explicitly_set = output_arg_was_explicitly_set();
    let args = Args::parse();

    let multi_progress = MultiProgress::new();

    // Set up cache directory (use OS temp dir if not specified)
    let cache_dir = if let Some(cache) = &args.cache {
        cache.clone()
    } else {
        // Create a stable temp directory for fortnite downloads
        let temp_base = std::env::temp_dir();
        temp_base.join("fort-dl-cache")
    };

    // Handle scan-only mode (no manifest required)
    if args.scan && args.manifest_id.is_none() {
        return handle_scan_only(&args, &multi_progress);
    }

    // For other operations, manifest_id is required
    let manifest_id = args.manifest_id.as_ref().ok_or_else(|| {
        anyhow!("--manifest-id is required for this operation")
    })?;

    let client = reqwest::Client::builder()
        .user_agent("EpicGamesLauncher/1.0")
        .no_proxy()
        .pool_max_idle_per_host(args.concurrency)
        .build()?;

    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| wrap_disk_full_error(e, "while creating cache directory"))?;

    if !args.quiet {
        println!("Downloading Full.ini...");
    }
    let ini_url = format!("{}/{}/Full.ini", BASE_URL, manifest_id);
    let ini_path = cache_dir.join("Full.ini");
    let pb = multi_progress.add(indicatif::ProgressBar::new(0));
    pb.set_message("Full.ini");
    let ini_data = download_file_with_progress(&client, &ini_url, &ini_path, &pb).await?;
    let ini_content = String::from_utf8_lossy(&ini_data);

    let tags = parse_full_ini(&ini_content);
    let size_map = build_size_map(&ini_content);

    if args.list_tags {
        let tags_with_sizes = parse_full_ini_with_sizes(&ini_content);
        
        println!("\nAvailable tags ({} total):\n", tags.len());
        
        let mut tags_by_layer: HashMap<String, Vec<(String, usize, u64)>> = HashMap::new();
        let mut other_tags: Vec<(String, usize, u64)> = Vec::new();
        
        for (tag, infos) in tags_with_sizes.iter() {
            if infos.is_empty() {
                continue;
            }
            
            let total_size: u64 = infos.iter().map(|i| i.size).sum();
            let count = infos.len();
            
            if let Some(layer) = get_tag_layer(tag) {
                tags_by_layer
                    .entry(layer.to_string())
                    .or_insert_with(Vec::new)
                    .push((tag.clone(), count, total_size));
            } else {
                other_tags.push((tag.clone(), count, total_size));
            }
        }
        
        for tags in tags_by_layer.values_mut() {
            tags.sort_by_key(|(name, _, _)| name.clone());
        }
        other_tags.sort_by_key(|(name, _, _)| name.clone());
        
        let layer_order = get_available_layers();
        let mut total_all: u64 = 0;
        
        for layer_name in layer_order {
            if let Some(layer_tags) = tags_by_layer.get(*layer_name) {
                if !layer_tags.is_empty() {
                    println!("{}:", layer_name);
                    let mut layer_total: u64 = 0;
                    for (tag, count, size) in layer_tags {
                        println!(
                            "  {:45} {:3} file(s)  {:>10}",
                            tag,
                            count,
                            format_bytes(*size)
                        );
                        layer_total += size;
                        total_all += size;
                    }
                    println!("  Total: {}\n", format_bytes(layer_total));
                }
            }
        }
        
        if !other_tags.is_empty() {
            println!("Other:");
            let mut other_total: u64 = 0;
            for (tag, count, size) in &other_tags {
                println!(
                    "  {:45} {:3} file(s)  {:>10}",
                    tag,
                    count,
                    format_bytes(*size)
                );
                other_total += size;
                total_all += size;
            }
            println!("  Total: {}\n", format_bytes(other_total));
        }
        
        println!("Total download size: {}", format_bytes(total_all));
        println!("\nUse --layer <layer-name> to download by layer (e.g., --layer base-game --layer festival)");
        println!("Use --base-game to download base game");
        println!("Use --all to download everything");
        return Ok(());
    }

    if !args.quiet {
        println!("Downloading manifest...");
    }
    let manifest_url = format!("{}/{}.manifest", BASE_URL, manifest_id);
    let manifest_path = cache_dir.join(format!("{}.manifest", manifest_id));
    let pb = multi_progress.add(indicatif::ProgressBar::new(0));
    pb.set_message("manifest");
    let manifest_data = download_file_with_progress(&client, &manifest_url, &manifest_path, &pb).await?;

    let manifest = parse_manifest(&manifest_data)?;
    if !args.quiet {
        println!(
            "Parsed manifest: {} chunks, {} files",
            manifest.chunks.len(),
            manifest.files.len()
        );
    }
    let build_version_from_manifest = extract_build_version_from_manifest_bytes(&manifest_data);
    let branch_from_manifest = build_version_from_manifest
        .as_ref()
        .and_then(|v| branch_from_build_version(v));
    let cloudcontent_path = std::path::Path::new(
        "/Applications/Fortnite.app/Wrapper/FortniteClient-IOS-Shipping.app/Cloud/cloudcontent.json",
    );
    let cloudcontent_target_version = read_cloudcontent_target_version(cloudcontent_path);

    if args.scan || args.verify {
        let result = handle_scan_verify(&args, &manifest, &multi_progress);
        // Clean up cache if needed
        if !args.keep_cache && args.cache.is_none() {
            let _ = std::fs::remove_dir_all(&cache_dir);
        }
        return result;
    }

    let mut expanded_tags: Vec<String> = args.tag.clone();
    for layer in &args.layer {
        if let Some(layer_tags) = get_layer_tags(layer) {
            for tag in layer_tags {
                if !expanded_tags.contains(&tag.to_string()) {
                    expanded_tags.push(tag.to_string());
                }
            }
        } else {
            return Err(anyhow!(
                "Unknown layer '{}'. Available layers: {}",
                layer,
                get_available_layers().join(", ")
            ));
        }
    }

    let selected_tags: Vec<String> = if args.all {
        tags.iter()
            .filter(|(_, paths)| !paths.is_empty())
            .map(|(tag, _)| tag.clone())
            .collect()
    } else if args.base_game {
        get_layer_tags("base-game")
            .unwrap_or(&[])
            .iter()
            .map(|s| s.to_string())
            .filter(|tag| tags.contains_key(tag))
            .collect()
    } else if !expanded_tags.is_empty() {
        expanded_tags
    } else {
        return Err(anyhow!(
            "Please specify tags with -t, layers with --layer, or use --base-game or --all"
        ));
    };

    if selected_tags.is_empty() {
        return Err(anyhow!("No tags selected for download"));
    }

    // Scan existing installation (incremental by default, unless force_extract is set)
    // If --verify is specified, verify file hashes and only trust verified files
    let scan_result: Option<ScanResult> = if !args.force_extract {
        if !args.quiet {
            if args.verify {
                println!("Scanning and verifying existing installation...");
            } else {
                println!("Scanning existing installation...");
            }
        }
        let pb = multi_progress.add(indicatif::ProgressBar::new(0));
        match scan_installation(&args.output, Some(&manifest.files), args.verify, &pb) {
            Ok(result) => {
                if !args.quiet && !result.files.is_empty() {
                    println!(
                        "Found {} existing files ({})",
                        result.files.len(),
                        format_bytes(result.total_size)
                    );
                    if args.verify {
                        println!(
                            "  Verified: {} ok, {} corrupted, {} missing",
                            result.verified_count,
                            result.corrupted_count,
                            result.missing_count
                        );
                        if result.corrupted_count > 0 {
                            println!("  Corrupted files will be re-extracted");
                        }
                    }
                    if !result.installed_tags.is_empty() {
                        println!("  Installed tags: {}", result.installed_tags.join(", "));
                    }
                }
                Some(result)
            }
            Err(e) => {
                if !args.quiet {
                    eprintln!("Warning: Could not scan existing installation: {}", e);
                }
                None
            }
        }
    } else {
        None
    };

    let installed_files: Option<HashSet<String>> = if !args.force_extract {
        let files = scan_result
            .as_ref()
            .map(|sr| get_installed_files(sr, &manifest.files))
            .unwrap_or_default();
        if !files.is_empty() && !args.quiet {
            println!("  Will skip {} already-installed files", files.len());
        }
        Some(files)
    } else {
        None
    };

    let mut all_chunkdb_paths: Vec<String> = Vec::new();
    for tag in &selected_tags {
        let paths = tags.get(tag).ok_or_else(|| {
            anyhow!(
                "Tag '{}' not found. Use --list-tags to see available tags.",
                tag
            )
        })?;

        if paths.is_empty() && !args.quiet {
            eprintln!("Warning: No chunkdb files for tag '{}'", tag);
        }

        for path in paths {
            if !all_chunkdb_paths.contains(path) {
                all_chunkdb_paths.push(path.clone());
            }
        }
    }

    if all_chunkdb_paths.is_empty() {
        return Err(anyhow!("No chunkdb files found for specified tags"));
    }

    // Get installed tags from journal (for informational purposes and chunkdb optimization)
    let journal_installed_tags: HashSet<String> = scan_result
        .as_ref()
        .map(|sr| sr.installed_tags.iter().cloned().collect())
        .unwrap_or_default();
    
    let persistent_dir = args.output.clone();
    let bundles_dir = persistent_dir.join("InstalledBundles");
    
    // Also check which tags have directories on disk (files might exist without journal entry)
    let tags_on_disk: HashSet<String> = if bundles_dir.exists() {
        std::fs::read_dir(&bundles_dir)
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().map(|ft| ft.is_dir()).unwrap_or(false))
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default()
    } else {
        HashSet::new()
    };
    
    // Tags are considered "installed" for chunkdb download optimization only
    // At extraction time, we still check individual files - missing files will be re-extracted
    let installed_tags_set: HashSet<String> = journal_installed_tags
        .union(&tags_on_disk)
        .cloned()
        .collect();
    
    if !args.quiet {
        let extra_on_disk: Vec<_> = tags_on_disk.difference(&journal_installed_tags).collect();
        if !extra_on_disk.is_empty() && extra_on_disk.len() <= 5 {
            println!("  Also found on disk (not in journal): {}", 
                extra_on_disk.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
        } else if extra_on_disk.len() > 5 {
            println!("  Also found {} tag(s) on disk not in journal", extra_on_disk.len());
        }
    }

    // Always download all chunkdb files for selected tags
    // This ensures we can detect and re-extract missing/corrupted files
    // Downloads are cached, so this is fast for subsequent runs
    let needed_chunkdb_paths: Vec<String> = all_chunkdb_paths.clone();

    if !args.quiet {
        println!(
            "Selected {} tag(s), {} chunkdb file(s)",
            selected_tags.len(),
            needed_chunkdb_paths.len()
        );
        if selected_tags.len() <= 5 {
            println!("  Tags: {}", selected_tags.join(", "));
        } else {
            println!(
                "  Tags: {}, ... (+{} more)",
                selected_tags[..3].join(", "),
                selected_tags.len() - 3
            );
        }
    }

    let downloaded_files: Vec<types::DownloadResult>;
    let stats: downloader::DownloadStats;
    
    if needed_chunkdb_paths.is_empty() {
        downloaded_files = Vec::new();
        stats = downloader::DownloadStats::default();
        if !args.quiet {
            println!("No downloads needed");
        }
    } else {
        if !args.quiet {
            println!(
                "Downloading {} chunkdb files ({} concurrent)...",
                needed_chunkdb_paths.len(),
                args.concurrency
            );
        }

        let downloads: Vec<(String, PathBuf)> = needed_chunkdb_paths
            .iter()
            .map(|chunkdb_path| {
                let filename = chunkdb_path.split('/').last().unwrap_or("unknown.chunkdb");
                let url = format!("{}{}", BASE_URL, chunkdb_path);
                let local_path = cache_dir.join(filename);
                (url, local_path)
            })
            .collect();

        let (files, download_stats) =
            download_files_parallel(&client, downloads, &size_map, args.concurrency, &multi_progress, args.force_redownload).await?;
        
        downloaded_files = files;
        stats = download_stats;

        if !args.quiet {
            println!(
                "Download complete: {} total ({}), {} cached, {} downloaded",
                stats.total_files.load(Ordering::Relaxed),
                format_bytes(stats.total_bytes.load(Ordering::Relaxed)),
                stats.cached_files.load(Ordering::Relaxed),
                stats.downloaded_files.load(Ordering::Relaxed)
            );
            if stats.failed_files.load(Ordering::Relaxed) > 0 {
                println!(
                    "  Failed: {} files",
                    stats.failed_files.load(Ordering::Relaxed)
                );
            }
        }
    }

    // Populate ChunkDownload cache so the game can reuse chunkdbs without re-downloading.
    if output_arg_explicitly_set {
        wait_for_fortnite_to_close();
    }

    if !args.quiet {
        println!("Populating ChunkDownload cache...");
    }
    if let Err(e) = populate_chunkdownload_cache(
        &persistent_dir,
        &tags,
        &selected_tags,
        &cache_dir,
    ) {
        eprintln!("Warning: Failed to populate ChunkDownload cache: {}", e);
    }

    if args.download_only {
        if bundles_dir.exists() {
            let existing_journal = scan_result.as_ref().and_then(|sr| sr.journal.as_ref());
            let target_version = match cloudcontent_target_version.as_ref() {
                Some(v) if is_full_build_version(v) => Some(v.clone()),
                _ => None,
            }
            .or_else(|| {
                build_version_from_manifest
                    .as_ref()
                    .and_then(|v| if is_full_build_version(v) { Some(v.clone()) } else { None })
            })
            .or_else(|| cloudcontent_target_version.clone())
            .or_else(|| build_version_from_manifest.clone());

            let branch = target_version
                .as_ref()
                .and_then(|v| branch_from_build_version(v))
                .or_else(|| branch_from_manifest.clone())
                .or_else(|| existing_journal.map(|j| j.branch.clone()))
                .unwrap_or_else(|| "++Fortnite+Release-39.10".to_string());

            let all_installed_tags: Vec<String> = if let Some(existing) = existing_journal {
                let mut all_tags: Vec<String> = existing.tags.keys().cloned().collect();
                for tag in &selected_tags {
                    if !all_tags.contains(tag) {
                        all_tags.push(tag.clone());
                    }
                }
                all_tags
            } else {
                selected_tags.clone()
            };

            let all_tags_with_files: Vec<String> = if let Some(sr) = &scan_result {
                let mut all_files: Vec<String> = sr.installed_tags.clone();
                for tag in &selected_tags {
                    if !all_files.contains(tag) {
                        all_files.push(tag.clone());
                    }
                }
                all_files
            } else {
                selected_tags.clone()
            };

            if let Err(e) = journal::generate_journal(
                &persistent_dir,
                manifest_id,
                &branch,
                &all_installed_tags,
                &all_tags_with_files,
                existing_journal,
            ) {
                eprintln!(
                    "Warning: Failed to generate ManifestArchive.journal during download-only: {}",
                    e
                );
            }
        }

        println!("Download complete (--download-only specified)");
        if !args.keep_cache {
            if !args.quiet {
                println!("Cleaning up cache directory...");
            }
            if let Err(e) = std::fs::remove_dir_all(&cache_dir) {
                eprintln!("Warning: Failed to clean up cache directory: {}", e);
            }
        } else {
            println!("Cache directory preserved at: {}", cache_dir.display());
        }
        return Ok(());
    }

    // Build chunk index (memory-mapped, doesn't load data into RAM)
    // Use all_chunkdb_paths (not just needed) since we may have cached files
    if !args.quiet {
        println!("Building chunk index...");
    }
    let pb = multi_progress.add(indicatif::ProgressBar::new(0));
    let chunk_index = ChunkIndex::build(&cache_dir, &all_chunkdb_paths, &pb)?;

    if !args.quiet {
        println!("Indexed {} chunks (memory-mapped)", chunk_index.chunk_to_db.len());
    }

    let tag_chunks = build_tag_chunk_map(&tags, &selected_tags, &cache_dir);

    if !args.quiet {
        println!("Extracting files...");
    }

    // Drop downloaded_files to free memory before extraction
    drop(downloaded_files);

    let mut total_extracted = 0;
    let mut total_skipped = 0;
    let mut total_skipped_existing = 0;
    let mut tags_with_files: Vec<String> = Vec::new();
    let mut tag_sizes: HashMap<String, u64> = HashMap::new();
    let existing_journal = scan_result.as_ref().and_then(|sr| sr.journal.as_ref());

    for tag in &selected_tags {
        // Don't skip entire tags - always try extraction and let file-level skipping handle it
        // This ensures missing/deleted files are properly detected and re-extracted
        let tag_chunk_set = tag_chunks.get(tag).unwrap();

        if tag_chunk_set.is_empty() {
            continue;
        }

        let pb = multi_progress.add(indicatif::ProgressBar::new(0));
        let result = extract_tag_files(
            tag,
            &manifest.files,
            tag_chunk_set,
            &chunk_index,
            &persistent_dir,
            &pb,
            installed_files.as_ref(),
            args.force_extract,
        )?;

        if result.extracted_count > 0 || result.skipped_existing > 0 {
            tags_with_files.push(tag.clone());
            tag_sizes.insert(tag.clone(), result.total_bytes);
            if !args.quiet {
                if result.skipped_existing > 0 {
                    println!(
                        "  {}: {} files extracted, {} skipped (already installed) ({})",
                        tag,
                        result.extracted_count,
                        result.skipped_existing,
                        format_bytes(result.total_bytes)
                    );
                } else {
                    println!(
                        "  {}: {} files ({})",
                        tag,
                        result.extracted_count,
                        format_bytes(result.total_bytes)
                    );
                }
            }
        }

        total_extracted += result.extracted_count;
        total_skipped += result.skipped_count;
        total_skipped_existing += result.skipped_existing;
    }

    let all_installed_tags: Vec<String> = if let Some(existing) = existing_journal {
        let mut all_tags: Vec<String> = existing.tags.keys().cloned().collect();
        for tag in &selected_tags {
            if !all_tags.contains(tag) {
                all_tags.push(tag.clone());
            }
        }
        all_tags
    } else {
        selected_tags.clone()
    };

    let all_tags_with_files: Vec<String> = if let Some(sr) = &scan_result {
        let mut all_files: Vec<String> = sr.installed_tags.clone();
        for tag in &tags_with_files {
            if !all_files.contains(tag) {
                all_files.push(tag.clone());
            }
        }
        all_files
    } else {
        tags_with_files.clone()
    };

    let target_version = match cloudcontent_target_version.as_ref() {
        Some(v) if is_full_build_version(v) => Some(v.clone()),
        _ => None,
    }
    .or_else(|| {
        build_version_from_manifest
            .as_ref()
            .and_then(|v| if is_full_build_version(v) { Some(v.clone()) } else { None })
    })
    .or_else(|| cloudcontent_target_version.clone())
    .or_else(|| build_version_from_manifest.clone());

    let branch = target_version
        .as_ref()
        .and_then(|v| branch_from_build_version(v))
        .or_else(|| branch_from_manifest.clone())
        .or_else(|| existing_journal.map(|j| j.branch.clone()))
        .unwrap_or_else(|| "++Fortnite+Release-39.10".to_string());

    let target_version = target_version.unwrap_or_else(|| branch.clone());

    if let Err(e) = journal::generate_journal(
        &persistent_dir,
        manifest_id,
        &branch,
        &all_installed_tags,
        &all_tags_with_files,
        existing_journal,
    ) {
        eprintln!("Warning: Failed to generate ManifestArchive.journal: {}", e);
    }

    if let Err(e) = journal::generate_install_bundle_report(
        &persistent_dir,
        &target_version,
        &all_tags_with_files,
        &tag_sizes,
    ) {
        eprintln!("Warning: Failed to generate InstallBundleManagerReportCache.json: {}", e);
    }

    if !args.quiet {
        if total_skipped_existing > 0 {
            println!(
                "Done: {} files extracted, {} skipped (not extractable), {} skipped (already installed), {} tags installed",
                total_extracted, total_skipped, total_skipped_existing, all_tags_with_files.len()
            );
        } else {
            println!(
                "Done: {} files extracted, {} skipped, {} tags installed",
                total_extracted, total_skipped, tags_with_files.len()
            );
        }
        println!("Output: {}/InstalledBundles/", args.output.display());
    }

    // Clean up cache if not keeping it
    if !args.keep_cache {
        if !args.quiet {
            println!("Cleaning up cache directory...");
        }
        if let Err(e) = std::fs::remove_dir_all(&cache_dir) {
            eprintln!("Warning: Failed to clean up cache directory: {}", e);
        }
    } else if args.keep_cache && !args.quiet {
        println!("Cache directory preserved at: {}", cache_dir.display());
    }

    Ok(())
}

fn running_fortnite_processes() -> Vec<String> {
    let output = match Command::new("ps").args(["-axo", "comm="]).output() {
        Ok(out) => out,
        Err(_) => return Vec::new(),
    };

    if !output.status.success() {
        return Vec::new();
    }

    let mut fortnite_processes: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter(|line| line.to_ascii_lowercase().contains("fortnite"))
        .map(|line| line.to_string())
        .collect();

    fortnite_processes.sort();
    fortnite_processes.dedup();
    fortnite_processes
}

fn output_arg_was_explicitly_set() -> bool {
    let mut args = std::env::args().skip(1).peekable();

    while let Some(arg) = args.next() {
        if arg == "-o" || arg == "--output" {
            return true;
        }
        if arg.starts_with("--output=") {
            return true;
        }
    }

    false
}

fn wait_for_fortnite_to_close() {
    let mut warned = false;

    loop {
        let running = running_fortnite_processes();
        if running.is_empty() {
            break;
        }

        if !warned {
            eprintln!(
                "Fortnite is still running ({}). Close Fortnite to continue install/download...",
                running.join(", ")
            );
            warned = true;
        }
        thread::sleep(Duration::from_secs(3));
    }
}

/// Handle scan-only mode (no manifest required)
fn handle_scan_only(args: &Args, multi_progress: &MultiProgress) -> Result<()> {
    let persistent_dir = args.output.clone();
    println!("Scanning installation at {}...", persistent_dir.display());
    
    let pb = multi_progress.add(indicatif::ProgressBar::new(0));
    let scan_result = scan_installation(&persistent_dir, None, false, &pb)?;
    
    println!("\n=== Installation Scan Results ===\n");
    
    if let Some(ref journal) = scan_result.journal {
        println!("Journal found:");
        println!("  Version: {}", journal.version);
        println!("  Branch: {}", journal.branch);
        println!();
    } else {
        println!("No journal found (ManifestArchive.journal missing)");
        println!();
    }
    
    if !scan_result.installed_tags.is_empty() {
        println!("Installed tags ({}):", scan_result.installed_tags.len());
        for tag in &scan_result.installed_tags {
            println!("  - {}", tag);
        }
        println!();
    }
    
    println!("Files on disk: {}", scan_result.files.len());
    println!("Total size: {}", format_bytes(scan_result.total_size));
    
    if let Some(ref journal) = scan_result.journal {
        let tags_without_files: Vec<_> = journal.tags.iter()
            .filter(|(name, tag)| tag.has_files() && !scan_result.installed_tags.contains(*name))
            .map(|(name, _)| name.clone())
            .collect();
        
        if !tags_without_files.is_empty() {
            println!("\nTags in journal without files on disk:");
            for tag in tags_without_files {
                println!("  - {}", tag);
            }
        }
    }
    
    Ok(())
}

/// Handle scan with verification against manifest
fn handle_scan_verify(
    args: &Args,
    manifest: &types::Manifest,
    multi_progress: &MultiProgress,
) -> Result<()> {
    let persistent_dir = args.output.clone();
    println!("Scanning and verifying installation at {}...", persistent_dir.display());
    
    let pb = multi_progress.add(indicatif::ProgressBar::new(0));
    let scan_result = scan_installation(&persistent_dir, Some(&manifest.files), args.verify, &pb)?;
    
    println!("\n=== Installation Verification Results ===\n");
    
    if let Some(ref journal) = scan_result.journal {
        println!("Journal found:");
        println!("  Version: {}", journal.version);
        println!("  Branch: {}", journal.branch);
        println!();
    }
    
    if !scan_result.installed_tags.is_empty() {
        println!("Installed tags ({}):", scan_result.installed_tags.len());
        for tag in &scan_result.installed_tags {
            println!("  - {}", tag);
        }
        println!();
    }
    
    println!("Files on disk: {}", scan_result.files.len());
    println!("Total size: {}", format_bytes(scan_result.total_size));
    
    if args.verify {
        println!();
        println!("Verification results:");
        println!("  Verified OK: {}", scan_result.verified_count);
        println!("  Corrupted: {}", scan_result.corrupted_count);
        println!("  Missing from manifest: {}", scan_result.missing_count);
        
        if scan_result.corrupted_count > 0 {
            println!("\nCorrupted files:");
            for (path, file) in &scan_result.files {
                if file.sha_hash.is_some() && !file.verified {
                    println!("  - {}", path);
                }
            }
        }
    }
    
    Ok(())
}

fn populate_chunkdownload_cache(
    output_dir: &PathBuf,
    tags: &HashMap<String, Vec<String>>,
    selected_tags: &[String],
    cache_dir: &PathBuf,
) -> Result<()> {
    let chunkdownload_dir = output_dir.join("ChunkDownload");
    let mut copied = 0usize;
    let mut missing = 0usize;

    for tag in selected_tags {
        let paths = match tags.get(tag) {
            Some(p) => p,
            None => continue,
        };

        for path in paths {
            let filename = path.split('/').last().unwrap_or("");
            if filename.is_empty() {
                continue;
            }

            let src = cache_dir.join(filename);
            if !src.exists() {
                missing += 1;
                continue;
            }

            let dest_dir = chunkdownload_dir.join(canonical_bundle_folder(tag));
            std::fs::create_dir_all(&dest_dir)
                .map_err(|e| wrap_disk_full_error(e, "while creating ChunkDownload dir"))?;

            let dest = dest_dir.join(filename);
            if !dest.exists() {
                std::fs::copy(&src, &dest)
                    .map_err(|e| wrap_disk_full_error(e, "while copying chunkdb"))?;
                copied += 1;
            }
        }
    }

    if copied == 0 && missing > 0 {
        return Err(anyhow!(
            "No chunkdb files were copied ({} missing from cache)",
            missing
        ));
    }

    Ok(())
}
