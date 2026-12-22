#[cfg(feature = "desktop")]
mod autostart;
#[cfg(feature = "desktop")]
mod desktop_reminders;
#[cfg(feature = "desktop")]
mod features;
mod guides;
#[cfg(feature = "desktop")]
mod gui;
#[cfg(feature = "desktop")]
mod updates;

// The engine lives in the library crate; these names keep `crate::calendar::...` style paths
// working in the modules of this program.
#[allow(unused_imports)]
use finance_cal::{backup, calendar, export, ledger, marks, money, reminders, rules, storage};

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use calendar::{local_today_date, print_perpetual_month, CivilDate};
use guides::print_guide;
use ledger::{print_daily_ledger, project_total_balances};
use rules::all_items_on_date_lenient;

/// Legacy location: relative to the directory the app was launched from.
const LEGACY_CONFIG_PATH: &str = "finance_config.json";
const CONFIG_FILE_NAME: &str = "finance_config.json";

/// Per-user data directory following the XDG spec. Inside Flatpak, `XDG_DATA_HOME` is
/// `~/.var/app/<app-id>/data`, so no host filesystem access is needed.
fn data_dir() -> PathBuf {
    if let Some(x) = env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(x).join("cashdays");
    }
    if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join(".local/share/cashdays");
    }
    if let Some(appdata) = env::var_os("APPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(appdata).join("Cashdays");
    }
    PathBuf::from(".")
}

/// Resolves the config path, creating the data directory and doing the one-time migration:
/// if the new location has no config but `./finance_config.json` exists, copy it over
/// (the original is left in place).
fn resolve_config_path() -> Result<String, String> {
    let dir = data_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Could not create data directory '{}': {e}", dir.display()))?;
    let target = dir.join(CONFIG_FILE_NAME);
    if !target.exists() && Path::new(LEGACY_CONFIG_PATH).is_file() {
        fs::copy(LEGACY_CONFIG_PATH, &target).map_err(|e| {
            format!(
                "Could not migrate '{LEGACY_CONFIG_PATH}' to '{}': {e}",
                target.display()
            )
        })?;
        println!(
            "Copied existing '{LEGACY_CONFIG_PATH}' to '{}'.",
            target.display()
        );
    }
    Ok(target.to_string_lossy().into_owned())
}

fn print_help() {
    println!("Cashdays v{} - Personal Finance Calendar (Rust)", env!("CARGO_PKG_VERSION"));
    println!("\nDefault:\n  cargo run                    Launch desktop GUI");
    println!("\nCLI Commands:");
    println!("  balance [--days N] [--all-days] [--today YYYY-MM-DD]");
    println!("  cal [YYYY MM] [--today YYYY-MM-DD]");
    println!("  guide [all|monthly|fixed|yearly|biweekly]");
    println!("\nWindow options:");
    println!("  --autostart                  Start hidden in the system tray (used at login)");
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();

    let mut today = local_today_date();
    let mut positional = Vec::new();
    let mut days_ahead: i64 = 45;
    let mut show_all_days = false;
    let mut force_cli = false;
    let mut today_fixed = false;
    // Started by the desktop at login: go straight to the tray.
    let mut start_in_tray = false;
    // Started by "Restart to update": the old Cashdays is about to close.
    let mut after_update = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cli" => force_cli = true,
            "--autostart" => start_in_tray = true,
            "--after-update" => after_update = true,
            "--today" => {
                today_fixed = true;
                i += 1;
                today = CivilDate::parse_ymd(
                    args.get(i).ok_or("--today requires YYYY-MM-DD")?
                )?;
            }
            "--days" => {
                i += 1;
                let v = args.get(i).ok_or("--days requires an integer")?;
                days_ahead = v.parse().map_err(|_| format!("Invalid --days '{v}'"))?;
            }
            "--all-days" => show_all_days = true,
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    // Opening the window (no command given) means the person may have no terminal, so
    // start-up problems are also shown in a small window, not only printed.
    let window_mode = positional.is_empty() && !force_cli && cfg!(feature = "desktop");

    let resolved = resolve_config_path();
    #[cfg(not(all(feature = "desktop", unix)))]
    let _ = after_update;

    // Only one window per data folder: if Cashdays is already running (often hidden in the
    // tray), ask it to show its window and stop here. Checked before the data file is read,
    // so this copy never touches it.
    #[cfg(all(feature = "desktop", unix))]
    let instance = match (&resolved, window_mode) {
        (Ok(path), true) => {
            use finance_cal::single_instance::{claim, Claim, Request};
            let dir = Path::new(path).parent().unwrap_or_else(|| Path::new("."));
            if after_update {
                finance_cal::single_instance::wait_until_closed(
                    dir,
                    std::time::Duration::from_secs(20),
                );
            }
            let request = if start_in_tray { Request::StayHidden } else { Request::Show };
            match claim(dir, request) {
                Claim::AlreadyRunning => {
                    if start_in_tray {
                        println!("Cashdays is already running.");
                    } else {
                        println!("Cashdays is already running; its window was brought up.");
                    }
                    return Ok(());
                }
                Claim::First(guard) => Some(guard),
                Claim::Unchecked => None,
            }
        }
        _ => None,
    };

    let loaded = resolved
        .map_err(rules::ConfigError::Other)
        .and_then(|path| {
            storage::load_or_init_config(&path).map(|(cfg, notes)| (path, cfg, notes))
        });
    let (config_path, cfg, notes) = match loaded {
        Ok(v) => v,
        Err(err) => {
            #[cfg(feature = "desktop")]
            if window_mode {
                // The error window can't show anything for a later start: let that one
                // start (and show the problem) instead of waiting on this one.
                #[cfg(unix)]
                drop(instance);
                eprintln!("Error: {err}");
                gui::show_startup_error(&err);
                std::process::exit(1);
            }
            let _ = window_mode;
            return Err(err.to_string());
        }
    };
    for note in &notes {
        println!("{note}");
    }

    if positional.is_empty() && !force_cli {
        #[cfg(feature = "desktop")]
        {
            #[cfg(not(unix))]
            let instance = None;
            return gui::run_gui(config_path, cfg, today, today_fixed, start_in_tray, instance);
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = (today_fixed, &config_path, start_in_tray);
            return Err(
                "This build has no desktop window. Give a command: balance, cal or guide (see --help)."
                    .to_string(),
            );
        }
    }

    let cmd = positional.first().map(|s| s.as_str()).unwrap_or("balance");
    match cmd {
        "balance" => {
            let start = match &cfg.anchor_date {
                Some(s) => CivilDate::parse_ymd(s)?,
                None => today,
            };
            let rows = project_total_balances(&cfg, today, start, days_ahead)?;
            print_daily_ledger(&rows, show_all_days);
        }
        "cal" => {
            let year: i32 = if let Some(y) = positional.get(1) {
                y.parse().map_err(|_| format!("Invalid year '{y}'"))?
            } else {
                today.year
            };
            let month: u32 = if let Some(m) = positional.get(2) {
                m.parse().map_err(|_| format!("Invalid month '{m}'"))?
            } else {
                today.month
            };
            let total = calendar::days_in_month(year, month);
            let mut event_days = Vec::new();
            for d in 1..=total {
                let dt = CivilDate::new(year, month, d)?;
                if !all_items_on_date_lenient(&cfg, dt).0.is_empty() {
                    event_days.push(d);
                }
            }
            // A rule with a bad date is left out of the calendar; say so instead of hiding it.
            for w in rules::config_warnings(&cfg) {
                eprintln!("Warning: {w}{}", if w.rule_left_out { " (left out)" } else { "" });
            }
            print_perpetual_month(year, month, today, &event_days)?;
        }
        "guide" => {
            let topic = positional.get(1).map(|s| s.as_str()).unwrap_or("all");
            print_guide(topic);
        }
        other => {
            return Err(format!("Unknown command '{other}'. Run with --help for usage."));
        }
    }
    Ok(())
}