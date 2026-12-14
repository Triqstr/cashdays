//! Backups of the data file: copies kept in a `backups` folder next to it.
//!
//! "Back up now" copies the data file there with the date and time in its name. "Restore"
//! puts one of those copies back as the data file, after checking that it can be read and
//! after keeping a copy of the current data (so a restore can itself be undone). A backup
//! file from anywhere else (another computer, a USB stick) can be restored by copying it
//! into the backups folder first.

use std::path::{Path, PathBuf};

use crate::calendar::{local_time_hm, local_today_date};
use crate::rules::{parse_config_text, FinanceConfig};
use crate::storage::write_atomic;

/// The `backups` folder next to the data file.
pub fn backup_dir(config_path: &str) -> PathBuf {
    Path::new(config_path)
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

/// The local date and time as "2026-12-14_1530", for backup file names.
pub fn now_stamp() -> String {
    let (h, m) = local_time_hm().unwrap_or((0, 0));
    format!("{}_{:02}{:02}", local_today_date().fmt_ymd(), h, m)
}

/// Copies the data file into the backups folder as `finance_config-<stamp>.json`, or
/// `finance_config-<stamp>-<why>.json` when `why` is given. A second backup in the same
/// minute gets "-2", "-3" and so on, so a backup is never overwritten. Returns its path.
pub fn create_backup(config_path: &str, stamp: &str, why: Option<&str>) -> Result<PathBuf, String> {
    let text = std::fs::read_to_string(config_path)
        .map_err(|e| format!("Could not read the data file '{config_path}': {e}"))?;
    let dir = backup_dir(config_path);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create the backups folder '{}': {e}", dir.display()))?;
    let base = match why {
        Some(w) => format!("finance_config-{stamp}-{w}"),
        None => format!("finance_config-{stamp}"),
    };
    let mut path = dir.join(format!("{base}.json"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base}-{n}.json"));
        n += 1;
    }
    write_atomic(&path.to_string_lossy(), &text)
        .map_err(|e| format!("Could not write the backup '{}': {e}", path.display()))?;
    Ok(path)
}

/// One file in the backups folder.
#[derive(Debug, Clone, PartialEq)]
pub struct BackupFile {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
}

/// The `.json` files in the backups folder, newest first (by the time the file was last
/// changed, so copies brought in from elsewhere sort sensibly too).
pub fn list_backups(config_path: &str) -> Vec<BackupFile> {
    let Ok(entries) = std::fs::read_dir(backup_dir(config_path)) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, BackupFile)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_string_lossy().to_string();
            if !name.ends_with(".json") || name.contains(".tmp-") {
                return None;
            }
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let time = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            Some((time, BackupFile { name, path, size: meta.len() }))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.name.cmp(&a.1.name)));
    files.into_iter().map(|(_, f)| f).collect()
}

/// Reads a backup and checks that Cashdays can use it. Nothing is changed.
pub fn read_backup(path: &Path) -> Result<FinanceConfig, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Could not read '{}': {e}", path.display()))?;
    parse_config_text(&raw, &path.to_string_lossy())
        .map(|p| p.cfg)
        .map_err(|e| format!("'{}' can't be used: {e}", path.display()))
}

/// Puts a backup back as the data file. First checks that the backup can be read (a broken
/// file or one from a newer Cashdays is refused and nothing changes), then keeps a copy of
/// the current data in the backups folder (named "...-before-restore"), then replaces the
/// data file in one step. Returns the path of that copy of the current data.
pub fn restore_backup(config_path: &str, backup: &Path, stamp: &str) -> Result<PathBuf, String> {
    let cfg = read_backup(backup)?;
    let text = serde_json::to_string_pretty(&cfg)
        .map_err(|e| format!("Could not prepare the backup: {e}"))?;
    let kept = if Path::new(config_path).exists() {
        create_backup(config_path, stamp, Some("before-restore"))?
    } else {
        PathBuf::new()
    };
    write_atomic(config_path, &text)
        .map_err(|e| format!("Could not write the data file '{config_path}': {e}"))?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_file(tag: &str) -> (PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("cashdays_backup_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("finance_config.json");
        let mut cfg = FinanceConfig::default();
        cfg.accounts[0].starting_balance = 123_45;
        std::fs::write(&file, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();
        (dir, file.to_string_lossy().to_string())
    }

    #[test]
    fn back_up_now_copies_the_data_file_and_never_overwrites() {
        let (dir, file) = temp_data_file("create");
        let a = create_backup(&file, "2026-12-14_1530", None).unwrap();
        let b = create_backup(&file, "2026-12-14_1530", None).unwrap();
        println!("Backed up twice in the same minute: {:?}, {:?}", a.file_name().unwrap(), b.file_name().unwrap());
        assert_eq!(a, dir.join("backups").join("finance_config-2026-12-14_1530.json"));
        assert_eq!(b, dir.join("backups").join("finance_config-2026-12-14_1530-2.json"));
        assert_eq!(std::fs::read_to_string(&a).unwrap(), std::fs::read_to_string(&file).unwrap());
        let names: Vec<String> = list_backups(&file).into_iter().map(|f| f.name).collect();
        println!("Backups listed: {names:?}");
        assert_eq!(names.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_puts_a_backup_back_and_keeps_the_current_data() {
        let (dir, file) = temp_data_file("restore");
        let backup = create_backup(&file, "2026-12-14_1500", None).unwrap();
        // Change the data after the backup.
        let mut cfg = FinanceConfig::default();
        cfg.accounts[0].starting_balance = 999_00;
        std::fs::write(&file, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();

        let kept = restore_backup(&file, &backup, "2026-12-14_1600").unwrap();
        let now = read_backup(Path::new(&file)).unwrap();
        let before = read_backup(&kept).unwrap();
        println!(
            "Restored: Main starts at {} cents again; the data from before the restore is kept as {:?} (Main {} cents)",
            now.accounts[0].starting_balance,
            kept.file_name().unwrap(),
            before.accounts[0].starting_balance
        );
        assert_eq!(now.accounts[0].starting_balance, 123_45);
        assert_eq!(before.accounts[0].starting_balance, 999_00);
        assert!(kept.to_string_lossy().ends_with("finance_config-2026-12-14_1600-before-restore.json"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_or_newer_backup_is_refused_and_nothing_changes() {
        let (dir, file) = temp_data_file("refuse");
        let original = std::fs::read_to_string(&file).unwrap();
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        let broken = backups.join("broken.json");
        std::fs::write(&broken, "{ this is not json").unwrap();
        let newer = backups.join("newer.json");
        std::fs::write(&newer, r#"{"version": 999}"#).unwrap();
        for bad in [&broken, &newer] {
            let err = restore_backup(&file, bad, "2026-12-14_1700").unwrap_err();
            println!("Restore {:?}: refused ({err})", bad.file_name().unwrap());
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original, "data file untouched");
        let names: Vec<String> = list_backups(&file).into_iter().map(|f| f.name).collect();
        assert!(!names.iter().any(|n| n.contains("before-restore")), "no copy made: {names:?}");
        println!("Data file unchanged, no extra copies made.");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_from_an_older_cashdays_is_upgraded_when_restored() {
        let (dir, file) = temp_data_file("old");
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        // Before integer cents: money written as dollars with decimals.
        let old = backups.join("from-old-computer.json");
        std::fs::write(
            &old,
            r#"{"accounts":[{"id":"main","name":"Main","starting_balance":250.5}]}"#,
        )
        .unwrap();
        restore_backup(&file, &old, "2026-12-14_1800").unwrap();
        let now = read_backup(Path::new(&file)).unwrap();
        println!("Old-style backup restored: Main starts at {} cents", now.accounts[0].starting_balance);
        assert_eq!(now.accounts[0].starting_balance, 250_50);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
