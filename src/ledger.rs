use crate::calendar::{days_in_month, CivilDate};
use crate::money::{fmt_cents, fmt_signed, Cents};
use crate::rules::{
    account_name, counted_items_for_account, transfer_early_note, transfer_is_valid, transfers_on_date,
    AccountInfo, FinanceConfig,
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

/// Added to a deposit listed on Daily Balances that doesn't count yet ("Deposits wait until
/// cleared" in Settings).
pub const WAITING: &str = "waiting to clear";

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

        let (counted, waiting) = counted_items_for_account(cfg, &account.id, d, today)?;
        for item in counted {
            running += item.delta;
            day_net += item.delta;
            notes.push(format!("{} ({})", item.label, fmt_signed(item.delta)));
        }
        // Listed, but not counted until marked cleared on the Transactions tab.
        for item in waiting {
            notes.push(format!(
                "{} ({}) {WAITING}",
                item.label,
                fmt_signed(item.delta)
            ));
        }

        for t in transfers_on_date(cfg, d) {
            if !transfer_is_valid(cfg, t) {
                continue;
            }
            if t.from_account == account.id {
                running -= t.amount;
                day_net -= t.amount;
                notes.push(format!(
                    "[Transfer out] to {}{} ({})",
                    account_name(cfg, &t.to_account),
                    transfer_early_note(t, d),
                    fmt_cents(-t.amount)
                ));
            }
            if t.to_account == account.id {
                running += t.amount;
                day_net += t.amount;
                notes.push(format!(
                    "[Transfer in] from {}{} ({})",
                    account_name(cfg, &t.from_account),
                    transfer_early_note(t, d),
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
            let (counted, waiting) = counted_items_for_account(cfg, &acc.id, d, today)?;
            for item in counted {
                running[idx] += item.delta;
                day_net += item.delta;
                notes.push(format!(
                    "{} [{}] ({})",
                    item.label,
                    acc.name,
                    fmt_signed(item.delta)
                ));
            }
            for item in waiting {
                notes.push(format!(
                    "{} [{}] ({}) {WAITING}",
                    item.label,
                    acc.name,
                    fmt_signed(item.delta)
                ));
            }
        }

        for t in transfers_on_date(cfg, d) {
            if !transfer_is_valid(cfg, t) {
                continue;
            }
            let from_idx = cfg.accounts.iter().position(|a| a.id == t.from_account);
            let to_idx = cfg.accounts.iter().position(|a| a.id == t.to_account);
            if let Some(fi) = from_idx {
                running[fi] -= t.amount;
            }
            if let Some(ti) = to_idx {
                running[ti] += t.amount;
            }
            notes.push(format!(
                "[Transfer] {} to {}{} ({})",
                account_name(cfg, &t.from_account),
                account_name(cfg, &t.to_account),
                transfer_early_note(t, d),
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
/// The lowest end-of-day balance from today through the last day of this month, and the first
/// day it is reached, whatever Days Ahead is. `account` is None for all accounts together.
/// None when the Anchor Date is after this month.
pub fn lowest_this_month(
    cfg: &FinanceConfig,
    account: Option<&AccountInfo>,
    today: CivilDate,
) -> Result<Option<(Cents, CivilDate)>, String> {
    let end = CivilDate::new(today.year, today.month, days_in_month(today.year, today.month))?;
    let ends = end_of_day_balances(cfg, account, today, end)?;
    Ok(ends.into_iter().filter(|(_, d)| *d >= today).min_by_key(|(b, _)| *b))
}

/// The balance at the end of the last day of next month, and that day, whatever Days Ahead is.
/// `account` is None for all accounts together. None when the Anchor Date is after next month.
pub fn last_next_month(
    cfg: &FinanceConfig,
    account: Option<&AccountInfo>,
    today: CivilDate,
) -> Result<Option<(Cents, CivilDate)>, String> {
    let (year, month) =
        if today.month == 12 { (today.year + 1, 1) } else { (today.year, today.month + 1) };
    let end = CivilDate::new(year, month, days_in_month(year, month))?;
    Ok(end_of_day_balances(cfg, account, today, end)?.pop())
}

/// Every end-of-day balance from the first day on Daily Balances through `end`.
fn end_of_day_balances(
    cfg: &FinanceConfig,
    account: Option<&AccountInfo>,
    today: CivilDate,
    end: CivilDate,
) -> Result<Vec<(Cents, CivilDate)>, String> {
    // Same start as Daily Balances: the Anchor Date, or today when it is not set or not valid.
    let start = cfg
        .anchor_date
        .as_deref()
        .and_then(|s| CivilDate::parse_ymd(s).ok())
        .unwrap_or(today);
    let days = (end.to_days() - start.to_days()) as i64;
    Ok(match account {
        Some(acc) => project_account_balances(cfg, acc, today, start, days)?
            .iter()
            .map(|r| (r.ending_balance, r.date))
            .collect(),
        None => project_total_balances(cfg, today, start, days)?
            .iter()
            .map(|r| (r.total_balance, r.date))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{FixedPaymentRule, OneOffItem, TransferRule};

    fn d(y: i32, m: u32, day: u32) -> CivilDate {
        CivilDate::new(y, m, day).unwrap()
    }

    /// A config with the given accounts (id, starting balance) and no rules at all.
    fn empty_cfg(accounts: &[(&str, Cents)]) -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.accounts = accounts
            .iter()
            .map(|(id, bal)| AccountInfo {
                id: id.to_string(),
                name: id.to_string(),
                starting_balance: *bal,
            })
            .collect();
        cfg.monthly_incomes.clear();
        cfg.fixed_payments.clear();
        cfg.yearly_payments.clear();
        cfg.biweekly_incomes.clear();
        cfg
    }

    fn transfer(from: &str, to: &str, amount: Cents, date: &str) -> TransferRule {
        TransferRule {
            name: "t".into(),
            from_account: from.into(),
            to_account: to.into(),
            amount,
            date: date.into(),
        }
    }

    #[test]
    fn deposits_wait_until_cleared_withdrawals_do_not() {
        // Default config, today Dec 12. Dec 1 pension +1850, Dec 10 utilities -145,
        // Dec 11 paycheck +950, Dec 20 phone -25, Dec 25 paycheck +950.
        let today = d(2026, 12, 12);
        let mut cfg = FinanceConfig::default();
        let bal = |cfg: &FinanceConfig, day: u32| {
            project_total_balances(cfg, today, d(2026, 12, 1), 30).unwrap()[(day - 1) as usize]
                .total_balance
        };
        let show = |cfg: &FinanceConfig, what: &str| {
            println!(
                "{what:<46} Dec 1 {:>8}  Dec 10 {:>8}  Dec 11 {:>8}  Dec 20 {:>8}  Dec 25 {:>8}",
                fmt_cents(bal(cfg, 1)),
                fmt_cents(bal(cfg, 10)),
                fmt_cents(bal(cfg, 11)),
                fmt_cents(bal(cfg, 20)),
                fmt_cents(bal(cfg, 25))
            )
        };
        show(&cfg, "No start day yet (as before):");
        assert_eq!(bal(&cfg, 11), 120_000 + 185_000 - 14_500 + 95_000);

        // Started Dec 1: the pension (Dec 1) and paycheck (Dec 11) wait; the Dec 10 bill
        // counts; the Dec 25 paycheck is in the future, so it counts.
        cfg.deposits_wait_since = Some("2026-12-01".into());
        show(&cfg, "Started Dec 1, nothing cleared:");
        assert_eq!(bal(&cfg, 1), 120_000);
        assert_eq!(bal(&cfg, 10), 120_000 - 14_500);
        assert_eq!(bal(&cfg, 11), 120_000 - 14_500, "paycheck waits");
        assert_eq!(bal(&cfg, 20), 120_000 - 14_500 - 2_500, "bills still count");
        assert_eq!(bal(&cfg, 25), 120_000 - 14_500 - 2_500 + 95_000, "future paycheck counts");
        let rows = project_total_balances(&cfg, today, d(2026, 12, 1), 30).unwrap();
        let note = rows[10].notes.iter().find(|n| n.contains("Paycheck")).unwrap();
        println!("  Dec 11 is listed as: {note}");
        assert!(note.ends_with(WAITING) && rows[10].total_net_change == 0);

        // Clear the Dec 11 paycheck on Transactions: it counts on Dec 11.
        let key = crate::rules::keyed_items_on_date(&cfg, d(2026, 12, 11))
            .unwrap()
            .into_iter()
            .find(|(t, _)| t.item.delta > 0)
            .unwrap()
            .1;
        cfg.cleared_transactions.push(key);
        show(&cfg, "Dec 11 paycheck cleared:");
        assert_eq!(bal(&cfg, 10), 120_000 - 14_500, "nothing changes before Dec 11");
        assert_eq!(bal(&cfg, 11), 120_000 - 14_500 + 95_000);
        assert_eq!(bal(&cfg, 25), 120_000 - 14_500 + 95_000 - 2_500 + 95_000);

        // Started later (Dec 5): the Dec 1 pension, from before, counts as usual.
        cfg.cleared_transactions.clear();
        cfg.deposits_wait_since = Some("2026-12-05".into());
        show(&cfg, "Started Dec 5, nothing cleared:");
        assert_eq!(bal(&cfg, 1), 120_000 + 185_000);
        assert_eq!(bal(&cfg, 11), 120_000 + 185_000 - 14_500);

        // One account's view agrees with the total.
        let main = cfg.accounts[0].clone();
        let one = project_account_balances(&cfg, &main, today, d(2026, 12, 1), 30).unwrap();
        assert_eq!(one[10].ending_balance, 120_000 + 185_000 - 14_500);
        assert!(one[10].notes.iter().any(|n| n.ends_with(WAITING)));
        println!("  Main on its own: Dec 11 {} (paycheck waiting)", fmt_cents(one[10].ending_balance));
    }

    #[test]
    fn a_waiting_deposit_today_and_a_duplicate_are_handled_separately() {
        // Two identical one-off deposits today: clearing one counts only that one.
        let today = d(2026, 12, 12);
        let mut cfg = empty_cfg(&[("main", 10_000)]);
        cfg.deposits_wait_since = Some("2026-12-01".into());
        for _ in 0..2 {
            cfg.one_off_items.push(OneOffItem {
                account_id: "main".into(),
                name: "Refund".into(),
                amount: 2_000,
                date: "2026-12-12".into(),
                parts: Vec::new(),
            });
        }
        let bal = |cfg: &FinanceConfig| {
            project_total_balances(cfg, today, today, 0).unwrap()[0].total_balance
        };
        assert_eq!(bal(&cfg), 10_000, "both wait, today included");
        let keys: Vec<String> = crate::rules::keyed_items_on_date(&cfg, today)
            .unwrap()
            .into_iter()
            .map(|(_, k)| k)
            .collect();
        cfg.cleared_transactions.push(keys[1].clone());
        println!("Two $20.00 refunds today, cleared {}: balance {}", keys[1], fmt_cents(bal(&cfg)));
        assert_eq!(bal(&cfg), 12_000, "only the cleared one counts");
    }

    #[test]
    fn default_config_december_by_hand() {
        // Start $1,200. Dec 1 pension +1850, Dec 10 utilities -145, Dec 11 paycheck +950,
        // Dec 20 phone -25, Dec 25 paycheck +950.
        let cfg = FinanceConfig::default();
        let rows = project_total_balances(&cfg, d(2026, 12, 9), d(2026, 12, 1), 30).unwrap();
        assert_eq!(rows.len(), 31, "one row per day, both ends included");
        let bal = |day: u32| rows[(day - 1) as usize].total_balance;
        assert_eq!(bal(1), 120_000 + 185_000);
        assert_eq!(bal(9), 305_000);
        assert_eq!(bal(10), 305_000 - 14_500);
        assert_eq!(bal(11), 290_500 + 95_000);
        assert_eq!(bal(19), 385_500);
        assert_eq!(bal(20), 385_500 - 2_500);
        assert_eq!(bal(25), 383_000 + 95_000);
        assert_eq!(bal(31), 478_000);
    }

    #[test]
    fn each_row_balance_is_previous_plus_net_change() {
        let cfg = FinanceConfig::default();
        let rows = project_total_balances(&cfg, d(2026, 12, 9), d(2026, 12, 1), 60).unwrap();
        let mut prev = 120_000;
        for r in &rows {
            assert_eq!(r.total_balance, prev + r.total_net_change, "on {}", r.date.fmt_ymd());
            prev = r.total_balance;
        }
    }

    #[test]
    fn rows_are_consecutive_days_and_mark_today_once() {
        let cfg = FinanceConfig::default();
        let rows = project_total_balances(&cfg, d(2026, 12, 9), d(2026, 12, 1), 20).unwrap();
        for (i, r) in rows.iter().enumerate() {
            assert_eq!(r.date, d(2026, 12, 1).add_days(i as i64));
        }
        let todays: Vec<_> = rows.iter().filter(|r| r.is_today).collect();
        assert_eq!(todays.len(), 1);
        assert_eq!(todays[0].date, d(2026, 12, 9));
    }

    #[test]
    fn zero_days_ahead_gives_just_the_start_day() {
        let cfg = FinanceConfig::default();
        let rows = project_total_balances(&cfg, d(2026, 12, 9), d(2026, 12, 1), 0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].total_balance, 305_000);
    }

    #[test]
    fn real_zero_balance_projects_from_zero() {
        let cfg = empty_cfg(&[("main", 0)]);
        let rows = project_total_balances(&cfg, d(2026, 12, 9), d(2026, 12, 1), 3).unwrap();
        assert!(rows.iter().all(|r| r.total_balance == 0));
    }

    #[test]
    fn balance_can_go_negative() {
        let mut cfg = empty_cfg(&[("main", 5_000)]);
        cfg.one_off_items.push(OneOffItem {
            account_id: "main".into(),
            name: "Repair".into(),
            amount: -20_000,
            date: "2026-12-02".into(),
            parts: Vec::new(),
        });
        let rows = project_total_balances(&cfg, d(2026, 12, 1), d(2026, 12, 1), 2).unwrap();
        assert_eq!(rows[0].total_balance, 5_000);
        assert_eq!(rows[1].total_balance, -15_000);
        assert_eq!(rows[1].total_net_change, -20_000);
        assert_eq!(rows[2].total_balance, -15_000);
    }

    #[test]
    fn transfer_moves_money_between_accounts_but_not_the_total() {
        let mut cfg = empty_cfg(&[("main", 100_000), ("sav", 20_000)]);
        cfg.transfers.push(transfer("main", "sav", 30_000, "2026-12-05"));
        let rows = project_total_balances(&cfg, d(2026, 12, 1), d(2026, 12, 4), 2).unwrap();
        assert_eq!(rows[0].account_balances, vec![100_000, 20_000]);
        assert_eq!(rows[1].account_balances, vec![70_000, 50_000]);
        assert_eq!(rows[1].total_balance, 120_000);
        assert_eq!(rows[1].total_net_change, 0, "a transfer is not income or spending");
        assert_eq!(rows[1].notes, ["[Transfer] main to sav (300.00)"]);
        assert_eq!(rows[2].account_balances, vec![70_000, 50_000]);
    }

    /// The arrows used before (U+2192, U+2190) are not in the window's fonts and showed as
    /// boxes, so transfers are written with plain words.
    #[test]
    fn transfer_notes_use_words_not_arrows() {
        let mut cfg = empty_cfg(&[("main", 100_000), ("sav", 20_000)]);
        cfg.accounts[0].name = "Main".into();
        cfg.accounts[1].name = "Savings".into();
        cfg.transfers.push(transfer("main", "sav", 30_000, "2026-12-05"));
        let main = cfg.accounts[0].clone();
        let sav = cfg.accounts[1].clone();
        let all = project_total_balances(&cfg, d(2026, 12, 5), d(2026, 12, 5), 0).unwrap();
        let m = project_account_balances(&cfg, &main, d(2026, 12, 5), d(2026, 12, 5), 0).unwrap();
        let s = project_account_balances(&cfg, &sav, d(2026, 12, 5), d(2026, 12, 5), 0).unwrap();
        println!("All accounts: {}", all[0].notes[0]);
        println!("Main:         {}", m[0].notes[0]);
        println!("Savings:      {}", s[0].notes[0]);
        assert_eq!(all[0].notes[0], "[Transfer] Main to Savings (300.00)");
        assert_eq!(m[0].notes[0], "[Transfer out] to Savings (-300.00)");
        assert_eq!(s[0].notes[0], "[Transfer in] from Main (+300.00)");
        for n in all[0].notes.iter().chain(&m[0].notes).chain(&s[0].notes) {
            assert!(n.is_ascii(), "{n}");
        }
    }

    #[test]
    fn a_transfer_to_a_missing_account_moves_no_money() {
        // Built directly, as a hand-edited file or another program could.
        let mut cfg = empty_cfg(&[("main", 100_000)]);
        cfg.transfers.push(transfer("main", "ghost", 30_000, "2026-12-05"));
        cfg.transfers.push(transfer("ghost", "main", 20_000, "2026-12-05"));
        let rows = project_total_balances(&cfg, d(2026, 12, 1), d(2026, 12, 4), 2).unwrap();
        assert!(rows.iter().all(|r| r.total_balance == 100_000));
        assert!(rows[1].notes.is_empty());
        let main = cfg.accounts[0].clone();
        let one = project_account_balances(&cfg, &main, d(2026, 12, 1), d(2026, 12, 4), 2).unwrap();
        assert!(one.iter().all(|r| r.ending_balance == 100_000 && r.notes.is_empty()));
    }

    #[test]
    fn single_account_view_shows_transfer_in_and_out() {
        let mut cfg = empty_cfg(&[("main", 100_000), ("sav", 20_000)]);
        cfg.transfers.push(transfer("main", "sav", 30_000, "2026-12-05"));
        let main = cfg.accounts[0].clone();
        let sav = cfg.accounts[1].clone();
        let m = project_account_balances(&cfg, &main, d(2026, 12, 1), d(2026, 12, 4), 2).unwrap();
        let s = project_account_balances(&cfg, &sav, d(2026, 12, 1), d(2026, 12, 4), 2).unwrap();
        assert_eq!(m[1].ending_balance, 70_000);
        assert_eq!(m[1].net_change, -30_000);
        assert!(m[1].notes[0].starts_with("[Transfer out]"));
        assert_eq!(s[1].ending_balance, 50_000);
        assert_eq!(s[1].net_change, 30_000);
        assert!(s[1].notes[0].starts_with("[Transfer in]"));
    }

    #[test]
    fn per_account_projections_add_up_to_the_total() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "sav".into(),
            name: "Savings".into(),
            starting_balance: 50_000,
        });
        cfg.transfers.push(transfer("main", "sav", 10_000, "2026-12-12"));
        let total = project_total_balances(&cfg, d(2026, 12, 9), d(2026, 12, 1), 45).unwrap();
        let per: Vec<Vec<AccountDayEntry>> = cfg
            .accounts
            .iter()
            .map(|a| project_account_balances(&cfg, a, d(2026, 12, 9), d(2026, 12, 1), 45).unwrap())
            .collect();
        for (i, row) in total.iter().enumerate() {
            let sum: Cents = per.iter().map(|p| p[i].ending_balance).sum();
            assert_eq!(row.total_balance, sum, "on {}", row.date.fmt_ymd());
            for (a, p) in per.iter().enumerate() {
                assert_eq!(row.account_balances[a], p[i].ending_balance);
            }
        }
    }

    #[test]
    fn rule_on_day_31_lands_on_the_last_day_of_short_months() {
        let mut cfg = empty_cfg(&[("main", 100_000)]);
        cfg.fixed_payments.push(FixedPaymentRule {
            account_id: "main".into(),
            name: "Rent".into(),
            amount: 50_000,
            day_of_month: 31,
            from_date: None,
            to_date: None,
            skip_dates: Vec::new(),
        });
        let rows = project_total_balances(&cfg, d(2027, 2, 1), d(2027, 2, 26), 4).unwrap();
        // Feb 2027 has 28 days: Feb 26, 27 untouched, Feb 28 pays, Mar 1 does not.
        assert_eq!(rows[1].total_balance, 100_000);
        assert_eq!(rows[2].total_balance, 50_000);
        assert_eq!(rows[2].date, d(2027, 2, 28));
        assert_eq!(rows[3].total_balance, 50_000);
    }

    #[test]
    fn skipped_and_out_of_window_payments_do_not_count() {
        let mut cfg = empty_cfg(&[("main", 100_000)]);
        cfg.fixed_payments.push(FixedPaymentRule {
            account_id: "main".into(),
            name: "Gym".into(),
            amount: 1_000,
            day_of_month: 10,
            from_date: Some("2027-01-01".into()),
            to_date: None,
            skip_dates: vec!["2027-02-10".into()],
        });
        let rows = project_total_balances(&cfg, d(2026, 12, 1), d(2026, 12, 9), 100).unwrap();
        let on = |y, m, day| rows.iter().find(|r| r.date == d(y, m, day)).unwrap();
        assert_eq!(on(2026, 12, 10).total_net_change, 0, "before From date");
        assert_eq!(on(2027, 1, 10).total_net_change, -1_000);
        assert_eq!(on(2027, 2, 10).total_net_change, 0, "skipped date");
        assert_eq!(on(2027, 3, 10).total_net_change, -1_000);
    }

    #[test]
    fn leap_year_boundary_is_one_row_per_day() {
        let cfg = empty_cfg(&[("main", 0)]);
        let rows = project_total_balances(&cfg, d(2028, 2, 1), d(2028, 2, 27), 3).unwrap();
        let dates: Vec<String> = rows.iter().map(|r| r.date.fmt_ymd()).collect();
        assert_eq!(dates, ["2028-02-27", "2028-02-28", "2028-02-29", "2028-03-01"]);
    }

    #[test]
    fn projection_reports_a_rule_it_cannot_evaluate_by_name_instead_of_guessing() {
        let mut cfg = empty_cfg(&[("main", 100_000)]);
        cfg.fixed_payments.push(FixedPaymentRule {
            account_id: "main".into(),
            name: "Rent".into(),
            amount: 50_000,
            day_of_month: 5,
            from_date: Some("2027-13-01".into()),
            to_date: None,
            skip_dates: Vec::new(),
        });
        let err = project_total_balances(&cfg, d(2026, 12, 1), d(2026, 12, 1), 10).unwrap_err();
        assert!(err.contains("Rent") && err.contains("From date"), "{err}");
        let main = cfg.accounts[0].clone();
        assert!(project_account_balances(&cfg, &main, d(2026, 12, 1), d(2026, 12, 1), 10).is_err());
    }

    /// Main $1,000 from Dec 1. Pay of $500 and Rent of $300 are due Jan 3; Rent is there twice.
    fn january() -> FinanceConfig {
        crate::rules::parse_config_text(
            r#"{"version": 2, "anchor_date": "2026-12-01", "deposits_wait_since": "2026-12-01",
                "accounts": [{"id": "main", "name": "Main", "starting_balance": 100000}],
                "monthly_incomes": [{"account_id": "main", "name": "Pay", "amount": 50000, "day_of_month": 3, "from_date": "2027-01-01"}],
                "fixed_payments": [{"account_id": "main", "name": "Rent", "amount": 30000, "day_of_month": 3, "from_date": "2027-01-01"},
                                   {"account_id": "main", "name": "Rent", "amount": 30000, "day_of_month": 3, "from_date": "2027-01-01"}]}"#,
            "p",
        )
        .unwrap()
        .cfg
    }

    #[test]
    fn cleared_early_counts_on_the_day_it_was_cleared() {
        const PAY: &str = "2027-01-03|main|[Monthly Income] Pay|50000";
        const RENT: &str = "2027-01-03|main|[Fixed Payment] Rent|-30000";
        let dec31 = d(2026, 12, 31);
        // The balances of Dec 30 to Jan 4, as they are seen on `today`.
        let show = |what: &str, cfg: &FinanceConfig, today: CivilDate| -> Vec<Cents> {
            let rows = project_account_balances(cfg, &cfg.accounts[0], today, d(2026, 12, 1), 34).unwrap();
            let totals = project_total_balances(cfg, today, d(2026, 12, 1), 34).unwrap();
            println!("{what}");
            for (r, t) in rows[29..].iter().zip(&totals[29..]) {
                println!("  {}  {:>8}  {}", r.date.fmt_ymd(), fmt_cents(r.ending_balance), r.notes.join("; "));
                assert_eq!(r.ending_balance, t.account_balances[0], "All accounts agrees");
            }
            rows[29..].iter().map(|r| r.ending_balance).collect()
        };
        let mut cfg = january();
        let plain = [100_000, 100_000, 100_000, 100_000, 90_000, 90_000];
        assert_eq!(show("Nothing cleared", &cfg, dec31), plain);

        crate::rules::set_cleared(&mut cfg, PAY, true, dec31);
        assert_eq!(show("Pay cleared early, on Dec 31", &cfg, dec31), [100_000, 150_000, 150_000, 150_000, 90_000, 90_000]);
        assert_eq!(show("The same, seen on Jan 4", &cfg, d(2027, 1, 4)), [100_000, 150_000, 150_000, 150_000, 90_000, 90_000], "not twice, and not waiting");

        crate::rules::set_cleared(&mut cfg, RENT, true, dec31);
        assert_eq!(show("And one of the two Rents", &cfg, dec31), [100_000, 120_000, 120_000, 120_000, 90_000, 90_000], "only one moves");
        let text = serde_json::to_string(&cfg).unwrap();
        assert_eq!(crate::rules::parse_config_text(&text, "p").unwrap().cfg, cfg, "saved and loaded again");

        crate::rules::set_cleared(&mut cfg, PAY, false, dec31);
        crate::rules::set_cleared(&mut cfg, RENT, false, dec31);
        assert_eq!(show("Both unticked", &cfg, dec31), plain);
        assert_eq!(cfg, january(), "as if it never happened");

        // On its date or later: as always, on its own date.
        for today in [d(2027, 1, 3), d(2027, 1, 4)] {
            crate::rules::set_cleared(&mut cfg, PAY, true, today);
            assert_eq!(show("Pay cleared on its date or after", &cfg, today), plain);
            assert!(cfg.cleared_early.is_empty());
            crate::rules::set_cleared(&mut cfg, PAY, false, today);
        }
        // A mark from before this feature has no day, and stays on its own date.
        cfg.cleared_transactions.push(PAY.into());
        assert_eq!(show("An older mark", &cfg, dec31), plain);

        // The bill is gone, or is skipped: the early payment goes with it.
        let mut cfg = january();
        crate::rules::set_cleared(&mut cfg, RENT, true, dec31);
        cfg.fixed_payments.clear();
        assert_eq!(show("Rent deleted", &cfg, dec31), [100_000, 100_000, 100_000, 100_000, 150_000, 150_000]);
    }

    #[test]
    fn the_lowest_balance_is_from_today_to_the_end_of_this_month() {
        let one = |name: &str, amount: Cents, date: &str| OneOffItem {
            account_id: "main".into(), name: name.into(), amount, date: date.into(),
            parts: Vec::new(),
        };
        let mut cfg = empty_cfg(&[("main", 100_000), ("savings", 50_000)]);
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.days_ahead = 3; // Doesn't matter: the rest of the month always counts.
        cfg.one_off_items = vec![
            one("Repair", -90_000, "2026-12-03"),
            one("Refund", 90_000, "2026-12-05"),
            one("Tires", -30_000, "2026-12-20"),
            one("Gift", 10_000, "2026-12-24"),
            one("Trip", -10_000, "2026-12-31"),
            one("Roof", -80_000, "2027-01-02"),
        ];
        cfg.deposits_wait_since = None;
        let look = |what: &str, cfg: &FinanceConfig, all: bool, today: CivilDate| {
            let acc = (!all).then(|| &cfg.accounts[0]);
            let got = lowest_this_month(cfg, acc, today).unwrap();
            println!("{what:<38} today {}  -> {}", today.fmt_ymd(),
                got.map_or("nothing".into(), |(b, d)| format!("{} on {}", crate::money::fmt_dollars(b), d.fmt_ymd())));
            // Checked against the daily list itself.
            let mut by_hand: Option<(Cents, CivilDate)> = None;
            for r in project_total_balances(cfg, today, CivilDate::parse_ymd(cfg.anchor_date.as_ref().unwrap()).unwrap(), 90).unwrap() {
                let b = if all { r.total_balance } else { r.account_balances[0] };
                if r.date >= today && (r.date.year, r.date.month) == (today.year, today.month) && by_hand.is_none_or(|(l, _)| b < l) {
                    by_hand = Some((b, r.date));
                }
            }
            assert_eq!(got, by_hand);
            got
        };
        assert_eq!(look("Main, during the low days", &cfg, false, d(2026, 12, 3)), Some((10_000, d(2026, 12, 3))));
        assert_eq!(look("Main, past low days over", &cfg, false, d(2026, 12, 7)), Some((70_000, d(2026, 12, 20))));
        assert_eq!(look("All accounts", &cfg, true, d(2026, 12, 7)), Some((120_000, d(2026, 12, 20))));
        assert_eq!(look("Main, last day of the month", &cfg, false, d(2026, 12, 31)), Some((70_000, d(2026, 12, 31))));
        assert_eq!(look("Main, next month begins", &cfg, false, d(2027, 1, 1)), Some((-10_000, d(2027, 1, 2))));
        cfg.anchor_date = Some("2027-01-01".into());
        assert_eq!(look("Anchor Date is next month", &cfg, false, d(2026, 12, 7)), None);
    }

    #[test]
    fn the_last_balance_next_month_is_on_its_last_day() {
        let one = |name: &str, amount: Cents, date: &str| OneOffItem {
            account_id: "main".into(), name: name.into(), amount, date: date.into(),
            parts: Vec::new(),
        };
        let mut cfg = empty_cfg(&[("main", 100_000), ("savings", 50_000)]);
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.days_ahead = 3; // Doesn't matter: all of next month always counts.
        cfg.deposits_wait_since = None;
        cfg.one_off_items = vec![
            one("Tires", -30_000, "2026-12-20"),
            one("Roof", -80_000, "2027-01-02"),
            one("Pay", 200_000, "2027-01-15"),
            one("Dinner", -5_000, "2027-01-31"),
            one("Trip", -40_000, "2027-02-28"),
            one("Shoes", -7_000, "2027-03-01"),
        ];
        let look = |what: &str, cfg: &FinanceConfig, all: bool, today: CivilDate| {
            let acc = (!all).then(|| &cfg.accounts[0]);
            let got = last_next_month(cfg, acc, today).unwrap();
            println!("{what:<34} today {}  -> {}", today.fmt_ymd(),
                got.map_or("nothing".into(), |(b, d)| format!("{} on {}", crate::money::fmt_dollars(b), d.fmt_ymd())));
            // Checked against the same day in the daily list itself.
            if let Some((b, day)) = got {
                let anchor = CivilDate::parse_ymd(cfg.anchor_date.as_ref().unwrap()).unwrap();
                let rows = project_total_balances(cfg, today, anchor, 500).unwrap();
                let row = rows.iter().find(|r| r.date == day).unwrap();
                assert_eq!(b, if all { row.total_balance } else { row.account_balances[0] });
            }
            got
        };
        // Not January's lowest ($-100 on Jan 2), and Jan 31 itself counts.
        assert_eq!(look("Main, December to January", &cfg, false, d(2026, 12, 7)), Some((185_000, d(2027, 1, 31))));
        assert_eq!(look("All accounts", &cfg, true, d(2026, 12, 7)), Some((235_000, d(2027, 1, 31))));
        assert_eq!(look("Main, Dec 31", &cfg, false, d(2026, 12, 31)), Some((185_000, d(2027, 1, 31))));
        assert_eq!(look("Main, Jan 31 to short February", &cfg, false, d(2027, 1, 31)), Some((145_000, d(2027, 2, 28))));
        assert_eq!(look("Leap year February", &cfg, false, d(2028, 1, 31)), Some((138_000, d(2028, 2, 29))));
        cfg.anchor_date = Some("2027-01-10".into());
        assert_eq!(look("Anchor Date is next month", &cfg, false, d(2026, 12, 7)), Some((295_000, d(2027, 1, 31))));
        cfg.anchor_date = Some("2027-02-01".into());
        assert_eq!(look("Anchor Date is after next month", &cfg, false, d(2026, 12, 7)), None);
    }

    /// Whatever is cleared early, the balance before that day and from its own date on stays
    /// the same, and in between it differs by just that amount.
    #[test]
    fn clearing_early_never_loses_or_doubles_money() {
        let mut tried = 0;
        for shift in 0..40 {
            let mut cfg = FinanceConfig::default();
            cfg.anchor_date = Some("2026-12-01".into());
            cfg.biweekly_incomes[0].start_date = d(2026, 12, 1).add_days(shift % 14).fmt_ymd();
            let twin = cfg.fixed_payments[0].clone();
            cfg.fixed_payments.push(twin);
            let today = d(2026, 12, 2).add_days(shift);
            let start = d(2026, 12, 1);
            let all = |c: &FinanceConfig| -> Vec<Cents> {
                project_account_balances(c, &c.accounts[0], today, start, 120).unwrap().iter().map(|r| r.ending_balance).collect()
            };
            let before = all(&cfg);
            for n in 1..60 {
                let due = today.add_days(n);
                for (t, key) in crate::rules::keyed_items_on_date(&cfg, due).unwrap() {
                    let mut c = cfg.clone();
                    crate::rules::set_cleared(&mut c, &key, true, today);
                    for (i, (a, b)) in before.iter().zip(all(&c)).enumerate() {
                        let day = start.add_days(i as i64);
                        let moved = if day >= today && day < due { t.item.delta } else { 0 };
                        assert_eq!(b - a, moved, "{key} cleared {}, on {}", today.fmt_ymd(), day.fmt_ymd());
                    }
                    tried += 1;
                }
            }
        }
        println!("{tried} bills and deposits cleared early, 121 days checked for each");
        assert!(tried > 300);
    }
}
