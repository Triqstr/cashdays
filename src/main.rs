mod calendar;
mod guides;
mod gui;
mod ledger;
mod rules;

use std::env;
use std::fs;
use std::path::Path;

use calendar::{local_today_date, print_perpetual_month, CivilDate};
use guides::print_guide;
use ledger::{print_daily_ledger, project_daily_balances};
use rules::{items_on_date, FinanceConfig};

/// Returns the correct path for the config file.
/// Uses XDG_CONFIG_HOME (which Flatpak redirects to ~/.var/app/...) 
/// or defaults to ~/.config/cashdays/finance_config.json.
fn get_config_path() -> String {
    let base = std::env::var("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let mut p = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_string()));
            p.push(".config");
            p
        });
    let mut dir = base.join("cashdays");
    let _ = std::fs::create_dir_all(&dir);
    dir.push("finance_config.json");
    dir.to_string_lossy().into_owned()
}

fn load_or_init_config(path: &str) -> Result<FinanceConfig, String> {
    if !Path::new(path).exists() {
        let default_cfg = FinanceConfig::default();
        let json = serde_json::to_string_pretty(&default_cfg)
            .map_err(|e| format!("Failed to serialize default config: {e}"))?;
        fs::write(path, json)
            .map_err(|e| format!("Failed to write default '{path}': {e}"))?;
        println!("Created starter config at '{path}'.");
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{path}': {e}"))?;
    serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse '{path}': {e}"))
}

fn print_help() {
    println!("Cashdays v0.1.0 - Personal Finance Calendar (Rust)");
    println!("\nDefault:");
    println!("  cargo run                    Launch desktop GUI window");
    println!("\nCLI Commands:");
    println!("  balance [--days N] [--all-days] [--today YYYY-MM-DD]");
    println!("      Show present and future daily balances (default: 45 days ahead).");
    println!("  cal [YYYY MM] [--today YYYY-MM-DD]");
    println!("      Show perpetual calendar for any month/year (default: current month).");
    println!("  guide [all|monthly|fixed|yearly|biweekly]");
    println!("      Print user guide for each rule type.");
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Error: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    
    // Get the Flatpak-safe path and load the config
    let config_path = get_config_path();
    let cfg = load_or_init_config(&config_path)?;

    let mut today = local_today_date();
    let mut positional = Vec::new();
    let mut days_ahead: i64 = 45;
    let mut show_all_days = false;
    let mut force_cli = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cli" => {
                force_cli = true;
            }
            "--today" => {
                i += 1;
                let val = args.get(i).ok_or("--today requires YYYY-MM-DD")?;
                today = CivilDate::parse_ymd(val)?;
            }
            "--days" => {
                i += 1;
                let val = args.get(i).ok_or("--days requires an integer")?;
                days_ahead = val.parse::<i64>().map_err(|_| format!("Invalid --days '{val}'"))?;
            }
            "--all-days" => {
                show_all_days = true;
            }
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    if positional.is_empty() && !force_cli {
        // Pass the resolved config_path into the GUI
        return gui::run_gui(config_path, cfg, today);
    }

    let cmd = positional.first().map(|s| s.as_str()).unwrap_or("balance");
    match cmd {
        "balance" => {
            let start = match &cfg.anchor_date {
                Some(s) => CivilDate::parse_ymd(s)?,
                None => today,
            };
            let rows = project_daily_balances(&cfg, today, start, days_ahead)?;
            print_daily_ledger(&rows, show_all_days);
        }
        "cal" => {
            let year: i32 = if let Some(y_str) = positional.get(1) {
                y_str.parse().map_err(|_| format!("Invalid year '{y_str}'"))?
            } else {
                today.year
            };
            let month: u32 = if let Some(m_str) = positional.get(2) {
                m_str.parse().map_err(|_| format!("Invalid month '{m_str}'"))?
            } else {
                today.month
            };

            let total = calendar::days_in_month(year, month);
            let mut event_days = Vec::new();
            for d in 1..=total {
                let dt = CivilDate::new(year, month, d)?;
                if !items_on_date(&cfg, dt)?.is_empty() {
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