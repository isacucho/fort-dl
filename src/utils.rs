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
