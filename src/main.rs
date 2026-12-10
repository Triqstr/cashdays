#[cfg(feature = "desktop")]
mod desktop_reminders;
mod guides;
#[cfg(feature = "desktop")]
mod gui;

// The engine lives in the library crate; these names keep `crate::calendar::...` style paths
// working in the modules of this program.
#[allow(unused_imports)]
use finance_cal::{calendar, ledger, money, reminders, rules, storage};

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use calendar::{local_today_date, print_perpetual_month, CivilDate};
use guides::print_guide;
use ledger::{print_daily_ledger, project_total_balances};
use rules::{all_items_on_date, FinanceConfig};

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

fn load_or_init_config(path: &str) -> Result<FinanceConfig, String> {
    if !Path::new(path).exists() {
        let default_cfg = FinanceConfig::default();
        let json = serde_json::to_string_pretty(&default_cfg)
            .map_err(|e| format!("Failed to serialize default config: {e}"))?;
        storage::write_atomic(path, &json)
            .map_err(|e| format!("Failed to write default '{path}': {e}"))?;
        println!("Created starter config at '{path}'.");
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("Failed to read '{path}': {e}"))?;
    let mut value: serde_json::Value =
        serde_json::from_str(&raw).map_err(|e| format!("Failed to parse '{path}': {e}"))?;

    // Old config files stored amounts as decimal dollars. Convert them to integer cents,
    // keeping a backup of the original file the first time.
    let migrated = rules::migrate_legacy_config(&mut value);
    // Single-account files: keep a real $0 balance instead of replacing it with a default.
    rules::adopt_legacy_balance(&mut value);

    let mut cfg: FinanceConfig = serde_json::from_value(value)
        .map_err(|e| format!("Failed to parse '{path}': {e}"))?;
    cfg.ensure_accounts();

    if migrated {
        let backup = format!("{path}.bak-before-cents");
        if !Path::new(&backup).exists() {
            fs::write(&backup, &raw)
                .map_err(|e| format!("Could not back up '{path}' to '{backup}': {e}"))?;
        }
        let json = serde_json::to_string_pretty(&cfg)
            .map_err(|e| format!("Failed to serialize migrated config: {e}"))?;
        storage::write_atomic(path, &json)
            .map_err(|e| format!("Failed to write migrated '{path}': {e}"))?;
        println!("Upgraded '{path}' to integer-cents format (backup: '{backup}').");
    }
    Ok(cfg)
}

fn print_help() {
    println!("Cashdays v{} - Personal Finance Calendar (Rust)", env!("CARGO_PKG_VERSION"));
    println!("\nDefault:\n  cargo run                    Launch desktop GUI");
    println!("\nCLI Commands:");
    println!("  balance [--days N] [--all-days] [--today YYYY-MM-DD]");
    println!("  cal [YYYY MM] [--today YYYY-MM-DD]");
    println!("  guide [all|monthly|fixed|yearly|biweekly]");
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let config_path = resolve_config_path()?;
    let cfg = load_or_init_config(&config_path)?;

    let mut today = local_today_date();
    let mut positional = Vec::new();
    let mut days_ahead: i64 = 45;
    let mut show_all_days = false;
    let mut force_cli = false;
    let mut today_fixed = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cli" => force_cli = true,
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

    if positional.is_empty() && !force_cli {
        #[cfg(feature = "desktop")]
        {
            return gui::run_gui(config_path, cfg, today, today_fixed);
        }
        #[cfg(not(feature = "desktop"))]
        {
            let _ = today_fixed;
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
                if !all_items_on_date(&cfg, dt)?.is_empty() {
                    event_days.push(d);
                }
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