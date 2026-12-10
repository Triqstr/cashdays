//! Safe config-file writing and detection of changes made by another window.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

/// Writes `contents` to `path` without ever leaving a half-written file: the text goes to a
/// temporary file in the same folder, is flushed to disk, and then renamed over the real file
/// (a rename replaces the file in one step). A crash or power cut leaves either the complete
/// old file or the complete new one.
pub fn write_atomic(path: &str, contents: &str) -> std::io::Result<()> {
    let tmp = format!("{path}.tmp-{}", std::process::id());
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(contents.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    } else if let Some(dir) = Path::new(path).parent() {
        // Best effort: make the rename itself durable too.
        if let Ok(d) = fs::File::open(if dir.as_os_str().is_empty() { Path::new(".") } else { dir }) {
            let _ = d.sync_all();
        }
    }
    result
}

/// A cheap fingerprint of the file on disk (modified time and size), or None if it is missing.
pub type Stamp = Option<(SystemTime, u64)>;

pub fn stamp(path: &str) -> Stamp {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// True when the file on disk is not the one we last read or wrote, i.e. another window (or
/// program) changed it. A missing file is not a change.
pub fn changed_externally(known: &Stamp, now: &Stamp) -> bool {
    now.is_some() && now != known
}

/// Keeps a copy of the file as it is on disk right now, named `<path>.other-window-<unix secs>`.
/// Used before overwriting a file that another window changed. Returns the copy's path.
pub fn keep_copy_of_disk_version(path: &str) -> std::io::Result<String> {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let copy = format!("{path}.other-window-{secs}");
    fs::copy(path, &copy)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path inside a folder used by one test only, so tests running in parallel can't see
    /// each other's files (including the short-lived temp file of an atomic write).
    fn temp_path(test: &str, name: &str) -> String {
        let dir = std::env::temp_dir().join(format!("cashdays_storage_{}_{test}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn atomic_write_replaces_the_file_and_leaves_no_temp_files() {
        let p = temp_path("atomic", "cfg.json");
        write_atomic(&p, "one").unwrap();
        write_atomic(&p, "two").unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "two");
        let dir = Path::new(&p).parent().unwrap();
        let leftovers = fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .count();
        assert_eq!(leftovers, 0);
    }

    #[test]
    fn stamp_changes_when_another_writer_changes_the_file() {
        let p = temp_path("stamp", "stamp.json");
        write_atomic(&p, "a").unwrap();
        let before = stamp(&p);
        assert!(before.is_some());
        write_atomic(&p, "a longer text").unwrap();
        assert_ne!(stamp(&p), before);
        assert_eq!(stamp(&temp_path("stamp", "missing.json")), None);
    }

    #[test]
    fn external_change_is_detected_only_for_a_different_existing_file() {
        let p = temp_path("external", "e.json");
        write_atomic(&p, "mine").unwrap();
        let known = stamp(&p);
        assert!(!changed_externally(&known, &stamp(&p)), "our own write is not a change");
        write_atomic(&p, "theirs, and longer").unwrap();
        assert!(changed_externally(&known, &stamp(&p)));
        assert!(!changed_externally(&known, &None), "a missing file is not a change");
    }

    #[test]
    fn the_other_windows_version_is_kept() {
        let p = temp_path("conflict", "conflict.json");
        write_atomic(&p, "their changes").unwrap();
        let copy = keep_copy_of_disk_version(&p).unwrap();
        assert_eq!(fs::read_to_string(copy).unwrap(), "their changes");
    }
}
