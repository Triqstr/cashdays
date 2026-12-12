//! Safe config-file writing and detection of changes made by another window.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

use crate::rules::{check_not_newer, parse_config_text, ConfigError, FinanceConfig};

/// Writes `contents` to `path` without ever leaving a half-written file: the text goes to a
/// temporary file in the same folder, is flushed to disk, and then renamed over the real file
/// (a rename replaces the file in one step). A crash or power cut leaves either the complete
/// old file or the complete new one.
pub fn write_atomic(path: &str, contents: &str) -> std::io::Result<()> {
    // Process id plus a counter, so two threads of one Cashdays (the window and the
    // background thread both write the phone file) never share a temporary file.
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = format!("{path}.tmp-{}-{n}", std::process::id());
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

/// Refuses to let anything overwrite a config file that a newer Cashdays wrote (or whose
/// version cannot be read). Call this right before every save of the config file. A missing,
/// unreadable or not-JSON file is not a reason to refuse: saving is how it gets replaced.
pub fn refuse_if_newer(path: &str) -> Result<(), ConfigError> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Ok(());
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Ok(());
    };
    check_not_newer(&value, path)
}

/// Opens the config file at `path`, creating a starter file if there is none, and upgrading
/// an old-format file (keeping a `.bak-before-cents` backup). Returns the settings and a few
/// plain-text notes for the program to print.
///
/// A file from a newer Cashdays is refused before anything else happens: it is not upgraded,
/// not rewritten, no backup or temporary file is made next to it.
pub fn load_or_init_config(path: &str) -> Result<(FinanceConfig, Vec<String>), ConfigError> {
    let other = |msg: String| ConfigError::Other(msg);
    let mut notes = Vec::new();
    if !Path::new(path).exists() {
        let json = serde_json::to_string_pretty(&FinanceConfig::default())
            .map_err(|e| other(format!("Failed to serialize default config: {e}")))?;
        write_atomic(path, &json)
            .map_err(|e| other(format!("Failed to write default '{path}': {e}")))?;
        notes.push(format!("Created starter config at '{path}'."));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| other(format!("Failed to read '{path}': {e}")))?;
    let parsed = parse_config_text(&raw, path)?;

    // Old config files stored amounts as decimal dollars; they were converted to integer
    // cents in memory. Keep a backup of the original the first time, then write the new form.
    if parsed.migrated {
        let backup = format!("{path}.bak-before-cents");
        if !Path::new(&backup).exists() {
            fs::write(&backup, &raw)
                .map_err(|e| other(format!("Could not back up '{path}' to '{backup}': {e}")))?;
        }
        let json = serde_json::to_string_pretty(&parsed.cfg)
            .map_err(|e| other(format!("Failed to serialize migrated config: {e}")))?;
        write_atomic(path, &json)
            .map_err(|e| other(format!("Failed to write migrated '{path}': {e}")))?;
        notes.push(format!(
            "Upgraded '{path}' to integer-cents format (backup: '{backup}')."
        ));
    }
    Ok((parsed.cfg, notes))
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

    fn files_in(p: &str) -> Vec<String> {
        let dir = Path::new(p).parent().unwrap();
        let mut v: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_newer_file_is_refused_and_left_exactly_as_it_was() {
        let p = temp_path("newer_load", "finance_config.json");
        let text = "{\n  \"version\": 3,\n  \"things_from_the_future\": [1, 2, 3]\n}\n";
        fs::write(&p, text).unwrap();
        let before = stamp(&p);
        let err = load_or_init_config(&p).unwrap_err();
        match &err {
            ConfigError::TooNew(n) => {
                assert_eq!(n.path, p);
                assert_eq!(n.file_version, 3);
                assert_eq!(n.supported_version, crate::rules::CONFIG_VERSION);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read_to_string(&p).unwrap(), text, "contents untouched");
        assert_eq!(stamp(&p), before, "not even rewritten with the same text");
        assert_eq!(
            files_in(&p),
            ["finance_config.json"],
            "no backup, temporary or starter files were created next to it"
        );
    }

    #[test]
    fn saving_is_refused_over_a_newer_file_but_allowed_otherwise() {
        let newer = temp_path("refuse", "newer.json");
        fs::write(&newer, r#"{"version": 3}"#).unwrap();
        assert!(matches!(refuse_if_newer(&newer), Err(ConfigError::TooNew(_))));

        let current = temp_path("refuse", "current.json");
        fs::write(&current, r#"{"version": 2}"#).unwrap();
        assert!(refuse_if_newer(&current).is_ok());

        let old = temp_path("refuse", "old.json");
        fs::write(&old, r#"{"starting_balance": 1.5}"#).unwrap();
        assert!(refuse_if_newer(&old).is_ok());

        assert!(refuse_if_newer(&temp_path("refuse", "missing.json")).is_ok());

        let junk = temp_path("refuse", "junk.json");
        fs::write(&junk, "this is not json").unwrap();
        assert!(refuse_if_newer(&junk).is_ok(), "a broken file may be replaced by a save");

        // A version we cannot read is treated like a newer one: do not overwrite it.
        let odd = temp_path("refuse", "odd.json");
        fs::write(&odd, r#"{"version": "three"}"#).unwrap();
        assert!(refuse_if_newer(&odd).is_err());
    }

    #[test]
    fn a_file_that_a_newer_version_replaced_is_noticed_before_the_next_save() {
        // What the window does before each save: our own file is fine, then another
        // program (a newer Cashdays) replaces it, and the next save must be refused.
        let p = temp_path("replaced", "cfg.json");
        write_atomic(&p, r#"{"version": 2}"#).unwrap();
        assert!(refuse_if_newer(&p).is_ok());
        write_atomic(&p, r#"{"version": 4, "x": 1}"#).unwrap();
        match refuse_if_newer(&p) {
            Err(ConfigError::TooNew(n)) => assert_eq!(n.file_version, 4),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn missing_file_gets_a_starter_and_current_file_is_not_rewritten() {
        let p = temp_path("starter", "finance_config.json");
        let (cfg, notes) = load_or_init_config(&p).unwrap();
        assert_eq!(cfg.version, crate::rules::CONFIG_VERSION);
        assert_eq!(notes.len(), 1);
        assert!(notes[0].starts_with("Created starter config"));
        let after_create = stamp(&p);
        let (_, notes) = load_or_init_config(&p).unwrap();
        assert!(notes.is_empty());
        assert_eq!(stamp(&p), after_create, "loading a current file writes nothing");
        assert_eq!(files_in(&p), ["finance_config.json"]);
    }

    #[test]
    fn an_old_file_is_upgraded_with_a_backup_of_the_original() {
        let p = temp_path("upgrade", "finance_config.json");
        let old = r#"{"starting_balance": 12.34}"#;
        fs::write(&p, old).unwrap();
        let (cfg, notes) = load_or_init_config(&p).unwrap();
        assert_eq!(cfg.accounts[0].starting_balance, 1_234);
        assert_eq!(notes.len(), 1);
        assert_eq!(fs::read_to_string(format!("{p}.bak-before-cents")).unwrap(), old);
        assert!(fs::read_to_string(&p).unwrap().contains("\"version\": 2"));
        // Second load: already current, no new note.
        let (_, notes) = load_or_init_config(&p).unwrap();
        assert!(notes.is_empty());
    }
}
