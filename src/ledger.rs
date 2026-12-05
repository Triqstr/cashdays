use crate::calendar::CivilDate;
use crate::rules::{items_on_date, FinanceConfig, ScheduledItem};

#[derive(Debug, Clone)]
pub struct DailyRow {
    pub date: CivilDate,
    pub is_today: bool,
    pub net_change: f64,
    pub ending_balance: f64,
    pub notes: Vec<String>,
    pub items: Vec<ScheduledItem>, // Added so the GUI can calculate sums
}

/// Computes daily balances starting from `start_date` through `start_date + days_ahead`.
/// `starting_balance` is the balance entering `start_date` (before that day's items apply).
pub fn project_daily_balances(
    cfg: &FinanceConfig,
    today: CivilDate,
    start_date: CivilDate,
    days_ahead: i64,
) -> Result<Vec<DailyRow>, String> {
    let mut running = cfg.starting_balance;
    let mut rows = Vec::new();

    for offset in 0..=days_ahead {
        let d = start_date.add_days(offset);
        let items = items_on_date(cfg, d)?;
        let mut day_delta = 0.0;
        let mut notes = Vec::new();
        let mut items_list = Vec::new();

        for item in items {
            day_delta += item.delta;
            notes.push(format!("{} ({:+.2})", item.label, item.delta));
            items_list.push(item);
        }

        running += day_delta;
        rows.push(DailyRow {
            date: d,
            is_today: d == today,
            net_change: day_delta,
            ending_balance: running,
            notes,
            items: items_list,
        });
    }

    Ok(rows)
}

pub fn print_daily_ledger(rows: &[DailyRow], show_all_days: bool) {
    println!(
        "\n{:<12} | {:<6} | {:>10} | {:>12} | Events",
        "Date", "Marker", "Net", "Balance"
    );
    println!("{}", "-".repeat(78));

    for row in rows {
        let has_events = !row.notes.is_empty();
        if !show_all_days && !row.is_today && !has_events {
            continue;
        }
        let marker = if row.is_today { "TODAY" } else { "" };
        let event_str = if row.notes.is_empty() {
            "-".to_string()
        } else {
            row.notes.join("; ")
        };
        println!(
            "{:<12} | {:<6} | {:>+10.2} | {:>12.2} | {}",
            row.date.fmt_ymd(),
            marker,
            row.net_change,
            row.ending_balance,
            event_str
        );
    }
    println!();
}