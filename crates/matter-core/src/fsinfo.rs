//! Filesystem facts the standard library does not expose portably.

use std::{
    fs::Metadata,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn to_ms(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    }
}

pub fn modified_ms(m: &Metadata) -> Option<i64> {
    m.modified().ok().map(to_ms)
}

pub fn created_ms(m: &Metadata) -> Option<i64> {
    m.created().ok().map(to_ms)
}

/// Whether reading the file would make a sync client download it.
#[cfg(windows)]
pub fn is_cloud_only(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    m.file_attributes()
        & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE)
        != 0
}

#[cfg(not(windows))]
pub fn is_cloud_only(_: &Metadata) -> bool {
    false
}

/// Stable identity of a file on its volume. It survives renames and moves.
#[cfg(windows)]
pub fn file_key(path: &Path) -> Option<String> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    // Access 0 reads attributes only, so it works on locked files and never recalls content.
    let file = std::fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is open for the whole call and `info` is a valid out pointer.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as _, &mut info) };
    let index = (info.nFileIndexHigh as u64) << 32 | info.nFileIndexLow as u64;
    (ok != 0 && index != 0).then(|| format!("{:x}:{:x}", info.dwVolumeSerialNumber, index))
}

#[cfg(unix)]
pub fn file_key(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).ok()?;
    Some(format!("{:x}:{:x}", m.dev(), m.ino()))
}

/// Absolute path with links resolved, without the `\\?\` prefix where it is not needed.
pub fn canonical(path: &Path) -> std::io::Result<PathBuf> {
    let full = path.canonicalize()?;
    let s = full.to_string_lossy();
    Ok(match s.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(unc) => PathBuf::from(format!(r"\\{unc}")),
            None => PathBuf::from(rest),
        },
        None => full,
    })
}

/// Case-insensitive containment on whole path components.
pub fn is_within(path: &str, dir: &str) -> bool {
    let (p, d) = (path.to_lowercase(), dir.to_lowercase());
    let d = d.trim_end_matches(['\\', '/']);
    match p.strip_prefix(d) {
        Some("") => true,
        Some(rest) => rest.starts_with(['\\', '/']),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containment_respects_components() {
        assert!(is_within(r"C:\Docs\a.txt", r"c:\docs"));
        assert!(is_within(r"C:\a", r"C:\"));
        assert!(!is_within(r"C:\Docs2\a.txt", r"C:\Docs"));
    }

    #[test]
    fn key_survives_rename() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        std::fs::write(&a, "x").unwrap();
        let key = file_key(&a);
        assert!(key.is_some());
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(file_key(&b), key);
    }
}
