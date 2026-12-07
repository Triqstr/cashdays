use crate::calendar::CivilDate;
use crate::money::{fmt_cents, fmt_signed, Cents};
use crate::rules::{
    account_name, items_for_account, transfers_on_date, AccountInfo, FinanceConfig,
};

#[derive(Debug, Clone)]
pub struct AccountDayEntry {
    pub date: CivilDate,
    pub is_today: bool,
    pub net_change: Cents,
    pub ending_balance: Cents,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AccountDailyRow {
    pub date: CivilDate,
    pub is_today: bool,
    pub total_net_change: Cents,
    pub total_balance: Cents,
    pub account_balances: Vec<Cents>,
    pub notes: Vec<String>,
}

/// Project balances for a single account.
pub fn project_account_balances(
    cfg: &FinanceConfig,
    account: &AccountInfo,
    today: CivilDate,
    start_date: CivilDate,
    days_ahead: i64,
) -> Result<Vec<AccountDayEntry>, String> {
    let mut running = account.starting_balance;
    let mut rows = Vec::new();

    for offset in 0..=days_ahead {
        let d = start_date.add_days(offset);
        let mut day_net: Cents = 0;
        let mut notes = Vec::new();

        for item in items_for_account(cfg, &account.id, d)? {
            running += item.delta;
            day_net += item.delta;
            notes.push(format!("{} ({})", item.label, fmt_signed(item.delta)));
        }

        for t in transfers_on_date(cfg, d) {
            if t.from_account == account.id {
                running -= t.amount;
                day_net -= t.amount;
                notes.push(format!(
                    "[Transfer out] → {} ({})",
                    account_name(cfg, &t.to_account),
                    fmt_cents(-t.amount)
                ));
            }
            if t.to_account == account.id {
                running += t.amount;
                day_net += t.amount;
                notes.push(format!(
                    "[Transfer in] ← {} ({})",
                    account_name(cfg, &t.from_account),
                    fmt_signed(t.amount)
                ));
            }
        }

        rows.push(AccountDayEntry {
            date: d,
            is_today: d == today,
            net_change: day_net,
            ending_balance: running,
            notes,
        });
    }
    Ok(rows)
}

/// Project total (aggregate across all accounts) with per-account balances per day.
pub fn project_total_balances(
    cfg: &FinanceConfig,
    today: CivilDate,
    start_date: CivilDate,
    days_ahead: i64,
) -> Result<Vec<AccountDailyRow>, String> {
    let mut running: Vec<Cents> = cfg.accounts.iter().map(|a| a.starting_balance).collect();
    let mut rows = Vec::new();

    for offset in 0..=days_ahead {
        let d = start_date.add_days(offset);
        let mut day_net: Cents = 0;
        let mut notes = Vec::new();

        for (idx, acc) in cfg.accounts.iter().enumerate() {
            for item in items_for_account(cfg, &acc.id, d)? {
                running[idx] += item.delta;
                day_net += item.delta;
                notes.push(format!(
                    "{} [{}] ({})",
                    item.label,
                    acc.name,
                    fmt_signed(item.delta)
                ));
            }
        }

        for t in transfers_on_date(cfg, d) {
            let from_idx = cfg.accounts.iter().position(|a| a.id == t.from_account);
            let to_idx = cfg.accounts.iter().position(|a| a.id == t.to_account);
            if let Some(fi) = from_idx {
                running[fi] -= t.amount;
            }
            if let Some(ti) = to_idx {
                running[ti] += t.amount;
            }
            notes.push(format!(
                "[Transfer] {} → {} ({})",
                account_name(cfg, &t.from_account),
                account_name(cfg, &t.to_account),
                fmt_cents(t.amount)
            ));
        }

        let total: Cents = running.iter().sum();
        rows.push(AccountDailyRow {
            date: d,
            is_today: d == today,
            total_net_change: day_net,
            total_balance: total,
            account_balances: running.clone(),
            notes,
        });
    }
    Ok(rows)
}

pub fn print_daily_ledger(rows: &[AccountDailyRow], show_all_days: bool) {
    println!(
        "\n{:<12} | {:<6} | {:>10} | {:>12} | Events",
        "Date", "Marker", "Net", "Total"
    );
    println!("{}", "-".repeat(78));
    for row in rows {
        let has_events = !row.notes.is_empty();
        if !show_all_days && !row.is_today && !has_events {
            continue;
        }
        let marker = if row.is_today { "TODAY" } else { "" };
        let events = if row.notes.is_empty() {
            "-".to_string()
        } else {
            row.notes.join("; ")
        };
        println!(
            "{:<12} | {:<6} | {:>10} | {:>12} | {}",
            row.date.fmt_ymd(),
            marker,
            fmt_signed(row.total_net_change),
            fmt_cents(row.total_balance),
            events
        );
    }
    println!();
}