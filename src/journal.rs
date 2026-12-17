use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use uuid::Uuid;
use crate::config::canonical_bundle_folder;

/// Information about an installed tag
#[derive(Debug, Clone)]
pub struct TagInfo {
    pub name: String,
    pub manifest_name: String,
    pub has_files: bool,  // Whether this tag actually has extracted files
    pub is_optional: bool,
}

/// Generate or update the ManifestArchive.journal file
/// 
/// Merges with existing journal if present, otherwise creates new one.
pub fn generate_journal(
    output_dir: &Path,
    manifest_id: &str,
    branch: &str,
    installed_tags: &[String],
    tags_with_files: &[String],
    existing_journal: Option<&crate::scanner::JournalInfo>,
) -> std::io::Result<()> {
    
    let journal_path = output_dir.join("InstalledBundles").join("ManifestArchive.journal");
    
    if let Some(parent) = journal_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut file = File::create(&journal_path)?;
    let now: DateTime<Utc> = Utc::now();
    // Use current time for LastAccessTime (tracking purposes only)
    let access_timestamp = now.format("%Y.%m.%d-%H.%M.%S").to_string();
    let manifest_name = format!("{}.manifest", manifest_id);

    writeln!(file, "[ManifestVersion]")?;
    writeln!(file, "Version=1")?;
    writeln!(file, "Branch={}", branch)?;
    writeln!(file)?;

    let mut installed_tags_canonical: std::collections::HashSet<String> = installed_tags
        .iter()
        .map(|t| canonical_bundle_folder(t).to_string())
        .collect();
    let tags_with_files_canonical: std::collections::HashSet<String> = tags_with_files
        .iter()
        .map(|t| canonical_bundle_folder(t).to_string())
        .collect();

    let mut all_tags: std::collections::HashSet<String> = installed_tags_canonical.clone();
    if let Some(existing) = existing_journal {
        for tag_name in existing.tags.keys() {
            all_tags.insert(canonical_bundle_folder(tag_name).to_string());
        }
    }

    let mut sorted_tags: Vec<String> = all_tags.into_iter().collect();
    sorted_tags.sort();

    for tag in &sorted_tags {
        let has_files = tags_with_files_canonical.contains(tag);
        let is_new = installed_tags_canonical.contains(tag);

        let existing_tag = existing_journal.and_then(|j| {
            j.tags
                .iter()
                .find(|(name, _)| canonical_bundle_folder(name) == tag)
                .map(|(_, info)| info)
        });
        
        writeln!(file, "[{}]", tag)?;
        
        if has_files || (existing_tag.is_some() && existing_tag.unwrap().has_files()) {
            writeln!(file, "ManifestName={}", manifest_name)?;
            writeln!(file, "NextManifestName=")?;
            writeln!(file, "LastUpdateTime={}", access_timestamp)?;
            if is_new {
                writeln!(file, "LastAccessTime={}", access_timestamp)?;
            } else if let Some(existing) = existing_tag {
                if let Some(ref last_access) = existing.last_access_time {
                    writeln!(file, "LastAccessTime={}", last_access)?;
                } else {
                    writeln!(file, "LastAccessTime={}", access_timestamp)?;
                }
            } else {
                writeln!(file, "LastAccessTime={}", access_timestamp)?;
            }
        }
        writeln!(file, "LastContentBackgroundDownloadType=InstallBundleSourceBPS:ChunkDBs")?;
        writeln!(file)?;
    }

    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct InstallBundleReport {
    pub context_name: String,
    pub session_id: String,
    pub loaded_count: u32,
    pub source_reports: Vec<SourceReport>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct SourceReport {
    pub source_type: String,
    pub target_version: String,
    pub bundles: Vec<BundleState>,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct BundleState {
    pub name: String,
    pub state: BundleStateValue,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct BundleStateValue {
    #[serde(rename = "Type")]
    pub state_type: String,
    pub value: BundleStateData,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct BundleStateData {
    pub downloaded_size: u64,
}

/// Generate InstallBundleManagerReportCache.json
pub fn generate_install_bundle_report(
    output_dir: &Path,
    target_version: &str,
    installed_tags: &[String],
    tag_sizes: &HashMap<String, u64>,
) -> std::io::Result<()> {
    let report_path = output_dir.join("InstallBundleManagerReportCache.json");
    let session_id = Uuid::new_v4().to_string().replace("-", "").to_uppercase();

    let mut canonical_sizes: HashMap<String, u64> = HashMap::new();
    for tag in installed_tags {
        let canonical = canonical_bundle_folder(tag).to_string();
        let size = tag_sizes.get(tag).copied().unwrap_or(0);
        *canonical_sizes.entry(canonical).or_insert(0) += size;
    }

    let bundles: Vec<BundleState> = canonical_sizes
        .into_iter()
        .map(|(name, downloaded_size)| BundleState {
            name,
            state: BundleStateValue {
                state_type: "StateUpdated".to_string(),
                value: BundleStateData { downloaded_size },
            },
        })
        .collect();

    let report = InstallBundleReport {
        context_name: "ESP".to_string(),
        session_id,
        loaded_count: 1,
        source_reports: vec![SourceReport {
            source_type: "BuildPatchServices".to_string(),
            target_version: target_version.to_string(),
            bundles,
        }],
    };

    let json = serde_json::to_string_pretty(&report)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    
    fs::write(&report_path, json)?;

    Ok(())
}
