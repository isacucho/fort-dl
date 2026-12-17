pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// Check if an IO error is a disk full error
pub fn is_disk_full_error(err: &std::io::Error) -> bool {
    // Check error kind
    if matches!(err.kind(), std::io::ErrorKind::Other | std::io::ErrorKind::StorageFull) {
        return true;
    }
    
    // Check raw OS error code (ENOSPC = 28 on Unix, ERROR_DISK_FULL on Windows)
    #[cfg(unix)]
    if err.raw_os_error() == Some(28) {
        return true;
    }
    
    #[cfg(windows)]
    if err.raw_os_error() == Some(112) {
        return true;
    }
    
    // Check error message as fallback
    let msg = err.to_string().to_lowercase();
    msg.contains("no space left on device")
        || msg.contains("disk is full")
        || msg.contains("disk full")
        || msg.contains("out of disk space")
}

/// Wrap an IO error with a better error message if it's a disk full error
pub fn wrap_disk_full_error(err: std::io::Error, context: &str) -> anyhow::Error {
    if is_disk_full_error(&err) {
        anyhow::anyhow!("Disk full error {}: {}. Free up space and try again.", context, err)
    } else {
        anyhow::Error::from(err).context(context.to_string())
    }
}

/// Try to extract a build version string from manifest bytes.
/// Example: "++Fortnite+Release-39.40-CL-50577083-IOS"
pub fn extract_build_version_from_manifest_bytes(data: &[u8]) -> Option<String> {
    const NEEDLE: &str = "++Fortnite+Release-";
    let needle = NEEDLE.as_bytes();

    let mut i = 0;
    while i + needle.len() <= data.len() {
        if &data[i..i + needle.len()] == needle {
            let mut end = i + needle.len();
            while end < data.len() {
                let b = data[end];
                let is_allowed = (b'0'..=b'9').contains(&b)
                    || (b'a'..=b'z').contains(&b)
                    || (b'A'..=b'Z').contains(&b)
                    || b == b'+' || b == b'-' || b == b'.' || b == b'_';
                if !is_allowed {
                    break;
                }
                end += 1;
            }
            if end > i + needle.len() {
                return String::from_utf8(data[i..end].to_vec()).ok();
            }
        }
        i += 1;
    }
    None
}

/// Derive the branch portion from a full build version string.
/// Example: "++Fortnite+Release-39.40-CL-50577083-IOS" -> "++Fortnite+Release-39.40"
pub fn branch_from_build_version(build_version: &str) -> Option<String> {
    if let Some(pos) = build_version.find("-CL-") {
        return Some(build_version[..pos].to_string());
    }
    None
}

/// Check if a build version string looks "full" (includes CL and platform).
pub fn is_full_build_version(build_version: &str) -> bool {
    build_version.contains("-CL-") && (build_version.ends_with("-IOS") || build_version.ends_with("-Android"))
}

#[derive(serde::Deserialize)]
struct CloudContent {
    #[serde(rename = "BuildVersion")]
    build_version: String,
    #[serde(rename = "Platform")]
    platform: String,
}

/// Read cloudcontent.json and return a full target version string if possible.
pub fn read_cloudcontent_target_version(path: &std::path::Path) -> Option<String> {
    let data = std::fs::read_to_string(path).ok()?;
    let parsed: CloudContent = serde_json::from_str(&data).ok()?;
    if parsed.build_version.is_empty() || parsed.platform.is_empty() {
        return None;
    }
    Some(format!("{}-{}", parsed.build_version, parsed.platform))
}
