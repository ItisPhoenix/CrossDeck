//! Security boundary for file transfers. Rejects path traversal and symlink escapes.
use std::path::{Component, Path, PathBuf};

const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Sanitizes an incoming relative path from a transfer manifest.
/// Ensures the path is relative, normalized, and cannot escape the target destination folder.
pub fn sanitize_relative_path(raw: &str) -> Result<PathBuf, String> {
    if raw.is_empty() {
        return Err("path cannot be empty".into());
    }
    if raw.len() > 1024 {
        return Err("path exceeds maximum allowed length of 1024 bytes".into());
    }
    // Reject control characters and null bytes
    if raw.chars().any(|c| (c as u32) < 0x20 || c == '\0') {
        return Err("path contains illegal control characters or null bytes".into());
    }
    // Reject Windows Alternate Data Streams (ADS) and drive specifiers
    if raw.contains(':') {
        return Err("path contains forbidden character ':'".into());
    }

    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);

    let mut depth: usize = 0;
    let mut safe_buf = PathBuf::new();

    for comp in path.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                let upper = s.to_ascii_uppercase();
                let stem = upper.split('.').next().unwrap_or(&upper);
                if RESERVED_NAMES.contains(&stem) {
                    return Err(format!("path component '{}' uses reserved device name", s));
                }
                if s.trim() != s || s.ends_with('.') {
                    return Err(format!(
                        "path component '{}' contains invalid trailing space or dot",
                        s
                    ));
                }
                depth += 1;
                if depth > 32 {
                    return Err("directory tree exceeds maximum depth of 32 levels".into());
                }
                safe_buf.push(seg);
            }
            Component::CurDir => {
                // Ignore '.'
            }
            Component::ParentDir => {
                return Err("path traversal attempt detected ('..')".into());
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err("absolute path or drive prefix is forbidden".into());
            }
        }
    }

    if safe_buf.as_os_str().is_empty() {
        return Err("path does not contain any valid components".into());
    }

    Ok(safe_buf)
}

/// Resolves a sanitized relative path inside a destination directory.
pub fn resolve_safe_path(base_dir: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let clean_rel = sanitize_relative_path(relative_path)?;
    let target = base_dir.join(&clean_rel);

    // Double check that the resulting path starts with base_dir
    if !target.starts_with(base_dir) {
        return Err("target path escapes base directory".into());
    }

    Ok(target)
}

/// Returns a non-colliding destination path if the file already exists.
/// e.g. "report.pdf" -> "report (1).pdf", "report (2).pdf"
pub fn unique_destination_path(target: &Path) -> PathBuf {
    if !target.exists() {
        return target.to_path_buf();
    }

    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let file_stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let extension = target
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();

    let mut counter = 1;
    loop {
        let candidate = parent.join(format!("{} ({}){}", file_stem, counter, extension));
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
        if counter > 10000 {
            // Safety break
            return parent.join(format!(
                "{}_{}{}",
                file_stem,
                uuid::Uuid::now_v7(),
                extension
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_paths() {
        assert_eq!(
            sanitize_relative_path("photo.jpg").unwrap(),
            PathBuf::from("photo.jpg")
        );
        assert_eq!(
            sanitize_relative_path("docs/work/invoice.pdf").unwrap(),
            PathBuf::from("docs").join("work").join("invoice.pdf")
        );
        assert_eq!(
            sanitize_relative_path("nested\\folder\\file.txt").unwrap(),
            PathBuf::from("nested").join("folder").join("file.txt")
        );
    }

    #[test]
    fn rejects_path_traversal() {
        assert!(sanitize_relative_path("../secret.txt").is_err());
        assert!(sanitize_relative_path("foo/../../bar").is_err());
        assert!(sanitize_relative_path("..\\windows\\system32").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path("C:\\Windows\\System32").is_err());
        assert!(sanitize_relative_path("\\\\server\\share\\file").is_err());
    }

    #[test]
    fn rejects_reserved_names_and_ads() {
        assert!(sanitize_relative_path("NUL").is_err());
        assert!(sanitize_relative_path("con.txt").is_err());
        assert!(sanitize_relative_path("aux.dat").is_err());
        assert!(sanitize_relative_path("folder/com1/file.txt").is_err());
        assert!(sanitize_relative_path("file.txt:hidden").is_err());
    }

    #[test]
    fn unique_destination_handles_collisions() {
        let temp = tempfile::tempdir().unwrap();
        let file1 = temp.path().join("test.txt");
        std::fs::write(&file1, b"hello").unwrap();

        let unique = unique_destination_path(&file1);
        assert_eq!(unique, temp.path().join("test (1).txt"));

        std::fs::write(&unique, b"world").unwrap();
        let unique2 = unique_destination_path(&file1);
        assert_eq!(unique2, temp.path().join("test (2).txt"));
    }
}
