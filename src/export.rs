//! The phone file: `export/lowest_balance.txt` next to the data file. It lists the lowest
//! end-of-day balance of the account named "Main" for the rest of this month and for next
//! month. Point Syncthing at the `export` folder only, so the data file itself isn't synced.
//!
//! The window writes it when Cashdays starts, after every save, and when the window is shown,
//! hidden to the tray or closed. A background thread also rewrites it once an hour and as soon
//! as the date changes, because Cashdays usually keeps running in the tray for days and the
//! window does not run while it is hidden.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::calendar::{days_in_month, local_time_hm, month_name, CivilDate};
use crate::ledger::project_account_balances;
use crate::money::{fmt_dollars, Cents};
use crate::rules::FinanceConfig;

pub const FILE_NAME: &str = "lowest_balance.txt";

/// While Cashdays runs, the file is rewritten at least this often.
pub const REFRESH_EVERY: Duration = Duration::from_secs(3600);

/// The `export` folder next to the data file.
pub fn export_dir(config_path: &str) -> PathBuf {
    Path::new(config_path)
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("export")
}

/// The full text of the phone file. `updated` is what follows "Updated: ", for example
/// "2026-12-11 at 17:40".
pub fn report_text(cfg: &FinanceConfig, today: CivilDate, updated: &str) -> Result<String, String> {
    let (ny, nm) = if today.month == 12 {
        (today.year + 1, 1)
    } else {
        (today.year, today.month + 1)
    };
    let first_next = CivilDate::new(ny, nm, 1)?;
    let end_this = CivilDate::new(today.year, today.month, days_in_month(today.year, today.month))?;
    let end_next = CivilDate::new(ny, nm, days_in_month(ny, nm))?;

    let mut out = String::new();
    out.push_str("CASHDAYS - MAIN ACCOUNT\n");
    out.push_str(&format!("Updated: {updated}\n\n"));

    let main = cfg
        .accounts
        .iter()
        .find(|a| a.name.trim().eq_ignore_ascii_case("main"));
    let Some(acc) = main else {
        out.push_str("No account named \"Main\" was found.\n");
        return Ok(out);
    };

    // Same start as Daily Balances: the Anchor Date, or today when it is not set or not valid.
    let start = cfg
        .anchor_date
        .as_deref()
        .and_then(|s| CivilDate::parse_ymd(s).ok())
        .unwrap_or(today);
    let span = end_next.to_days() - start.to_days();
    let rows = project_account_balances(cfg, acc, today, start, span)?;
    let lowest = |from: CivilDate, to: CivilDate| -> Option<(Cents, CivilDate)> {
        rows.iter()
            .filter(|r| r.date >= from && r.date <= to)
            .min_by_key(|r| r.ending_balance)
            .map(|r| (r.ending_balance, r.date))
    };
    let threshold = cfg.low_balance_threshold;
    let mut warn = false;

    out.push_str(&format!(
        "LOWEST BALANCE THIS MONTH ({} {}, today onward)\n",
        month_name(today.month),
        today.year
    ));
    match lowest(today, end_this) {
        Some((bal, d)) => {
            out.push_str(&format!("  {} on {}\n\n", fmt_dollars(bal), d.fmt_ymd()));
            warn |= bal < threshold;
        }
        None => out.push_str("  (no projection - check the anchor date)\n\n"),
    }

    out.push_str(&format!("LOWEST BALANCE NEXT MONTH ({} {})\n", month_name(nm), ny));
    match lowest(first_next, end_next) {
        Some((bal, d)) => {
            out.push_str(&format!("  {} on {}\n\n", fmt_dollars(bal), d.fmt_ymd()));
            warn |= bal < threshold;
        }
        None => out.push_str("  (no projection - check the anchor date)\n\n"),
    }

    if let Some(r) = rows.iter().find(|r| r.date == today) {
        out.push_str(&format!("BALANCE TODAY: {}\n", fmt_dollars(r.ending_balance)));
    }
    if warn {
        out.push_str(&format!(
            "\nWARNING: below your warning level of {}\n",
            fmt_dollars(threshold)
        ));
    }
    Ok(out)
}

/// "2026-12-11 at 17:40" (or just the date if the clock can't be read).
pub fn updated_stamp(today: CivilDate) -> String {
    match local_time_hm() {
        Some((h, m)) => format!("{} at {h:02}:{m:02}", today.fmt_ymd()),
        None => today.fmt_ymd(),
    }
}

/// Writes the phone file for `cfg` next to `config_path`, stamped with the current time.
/// Returns the file's path.
pub fn write_report(config_path: &str, cfg: &FinanceConfig, today: CivilDate) -> Result<PathBuf, String> {
    let text = report_text(cfg, today, &updated_stamp(today))?;
    let dir = export_dir(config_path);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create '{}': {e}", dir.display()))?;
    let file = dir.join(FILE_NAME);
    // Nothing to do if the file already says exactly this (same minute, same numbers).
    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        crate::storage::write_atomic(&file.to_string_lossy(), &text)
            .map_err(|e| format!("Could not write '{}': {e}", file.display()))?;
    }
    Ok(file)
}

/// Remembers when the phone file was last written, for the background thread.
pub struct RefreshClock {
    last: Option<(CivilDate, Instant)>,
}

impl Default for RefreshClock {
    fn default() -> Self {
        Self::new()
    }
}

impl RefreshClock {
    pub fn new() -> Self {
        Self { last: None }
    }

    /// True when the file should be written now: never written yet, the date has changed
    /// since (midnight passed), or `REFRESH_EVERY` has gone by.
    pub fn due(&self, today: CivilDate, now: Instant) -> bool {
        match self.last {
            None => true,
            Some((day, at)) => day != today || now.duration_since(at) >= REFRESH_EVERY,
        }
    }

    pub fn written(&mut self, today: CivilDate, now: Instant) {
        self.last = Some((today, now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> CivilDate {
        CivilDate::new(y, m, day).unwrap()
    }

    #[test]
    fn report_for_the_default_config() {
        // Default config: Main starts at $1,200.00 on the anchor (today when not set).
        let text = report_text(&FinanceConfig::default(), d(2026, 12, 7), "2026-12-07 at 08:05").unwrap();
        println!("{text}");
        assert!(text.contains("Updated: 2026-12-07 at 08:05"), "{text}");
        // Dec 10 bill ($145) brings it to $1,055 before the Dec 11 paycheck.
        assert!(text.contains("$1055.00 on 2026-12-10"), "{text}");
        // January 1 pension is the lowest point of next month.
        assert!(text.contains("$4780.00 on 2027-01-01"), "{text}");
        assert!(text.contains("BALANCE TODAY: $1200.00"), "{text}");
    }

    #[test]
    fn the_report_follows_the_date_it_is_written_on() {
        // The bug: the file kept saying the day Cashdays was started. Written two days later,
        // it must show the new date and look at the new day's months.
        let cfg = FinanceConfig::default();
        let dec = report_text(&cfg, d(2026, 12, 30), "2026-12-30 at 23:59").unwrap();
        let jan = report_text(&cfg, d(2027, 1, 1), "2027-01-01 at 00:00").unwrap();
        assert!(dec.contains("THIS MONTH (December 2026"), "{dec}");
        assert!(jan.contains("THIS MONTH (January 2027"), "{jan}");
        assert!(jan.contains("NEXT MONTH (February 2027)"), "{jan}");
        assert!(jan.contains("Updated: 2027-01-01 at 00:00"), "{jan}");
        assert_ne!(dec, jan);
    }

    #[test]
    fn no_main_account_is_said_plainly() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts[0].name = "Checking".into();
        let text = report_text(&cfg, d(2026, 12, 7), "x").unwrap();
        assert!(text.contains("No account named \"Main\""), "{text}");
    }

    #[test]
    fn write_report_puts_the_file_in_the_export_folder() {
        let dir = std::env::temp_dir().join(format!("cashdays_export_mod_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("finance_config.json").to_string_lossy().into_owned();
        let file = write_report(&cfg_path, &FinanceConfig::default(), d(2026, 12, 7)).unwrap();
        assert_eq!(file, dir.join("export").join(FILE_NAME));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("CASHDAYS - MAIN ACCOUNT\nUpdated: 2026-12-07"), "{text}");
        // No temporary files left behind for Syncthing to pick up.
        let names: Vec<String> = std::fs::read_dir(dir.join("export"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [FILE_NAME]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refresh_is_due_at_start_every_hour_and_when_the_date_changes() {
        let mut clock = RefreshClock::new();
        let t0 = Instant::now();
        let today = d(2026, 12, 11);
        assert!(clock.due(today, t0), "first time: write right away");
        clock.written(today, t0);
        assert!(!clock.due(today, t0 + Duration::from_secs(30)));
        assert!(!clock.due(today, t0 + Duration::from_secs(3599)));
        assert!(clock.due(today, t0 + Duration::from_secs(3600)), "an hour later");
        assert!(
            clock.due(d(2026, 12, 12), t0 + Duration::from_secs(60)),
            "midnight passed: write right away, not up to an hour later"
        );
        println!("Due at start: yes; after 30 s: no; after 1 hour: yes; new date: yes");
    }

    #[test]
    fn updated_stamp_has_the_date_and_a_time() {
        let s = updated_stamp(d(2026, 12, 11));
        assert!(s.starts_with("2026-12-11"), "{s}");
        #[cfg(unix)]
        {
            assert_eq!(s.len(), "2026-12-11 at 17:40".len(), "{s}");
            assert!(s.contains(" at "), "{s}");
        }
    }
}
