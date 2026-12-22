//! "Check with bank": what the bank should show for an account, and what may explain a
//! difference. Only what is ticked counts, because that is what the bank has seen.

use crate::calendar::CivilDate;
use crate::money::{fmt_dollars, Cents};
use crate::rules::{keyed_transactions_on_date, FinanceConfig};

#[derive(Debug, Clone, PartialEq)]
pub struct BankRow {
    pub date: CivilDate,
    pub name: String,
    pub amount: Cents,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BankCheck {
    /// The starting balance and everything ticked: what the bank should show.
    pub expected: Cents,
    pub ticked: Vec<BankRow>,
    /// From the Anchor Date through today, not ticked.
    pub not_ticked: Vec<BankRow>,
}

/// None when the account doesn't exist.
pub fn bank_check(cfg: &FinanceConfig, account_id: &str, today: CivilDate) -> Option<BankCheck> {
    let account = cfg.accounts.iter().find(|a| a.id == account_id)?;
    let start = cfg.anchor_date.as_deref().and_then(|s| CivilDate::parse_ymd(s).ok()).unwrap_or(today);
    let marks: std::collections::HashSet<&str> = cfg.cleared_transactions.iter().map(String::as_str).collect();
    let mut days: Vec<CivilDate> = (0..=(today.to_days() - start.to_days())).map(|n| start.add_days(n)).collect();
    // Later ones count too when they are ticked: the bank had them early.
    let mut later: Vec<CivilDate> = marks
        .iter()
        .filter_map(|k| CivilDate::parse_ymd(k.split('|').next()?).ok())
        .filter(|d| *d > today && *d >= start)
        .collect();
    later.sort();
    later.dedup();
    days.extend(later);
    let mut check = BankCheck { expected: account.starting_balance, ticked: Vec::new(), not_ticked: Vec::new() };
    for date in days {
        for (t, key) in keyed_transactions_on_date(cfg, date) {
            if t.account_id != account_id {
                continue;
            }
            let label = &t.item.label;
            let row = BankRow {
                date,
                name: label.split_once("] ").map_or(label.as_str(), |(_, name)| name).to_string(),
                amount: t.item.delta,
                key,
            };
            if marks.contains(row.key.as_str()) {
                check.expected += row.amount;
                check.ticked.push(row);
            } else if date <= today {
                check.not_ticked.push(row);
            }
        }
    }
    Some(check)
}

/// What may explain the difference between what the bank shows and what it should, in plain
/// words. Empty when they match.
pub fn explain(check: &BankCheck, bank: Cents) -> Vec<String> {
    let off = bank - check.expected;
    if off == 0 {
        return Vec::new();
    }
    let list = |rows: &[BankRow], amount: Cents| -> Vec<String> {
        let found = rows.iter().rev().filter(|r| r.amount == amount);
        found.take(3).map(|r| format!("{} on {}", r.name, r.date.fmt_ymd())).collect()
    };
    let mut out = Vec::new();
    let missing = list(&check.not_ticked, off);
    if !missing.is_empty() {
        out.push(format!("Not ticked, and exactly this amount: {}. Tick it if the bank shows it.", missing.join("; ")));
    }
    let extra = list(&check.ticked, -off);
    if !extra.is_empty() {
        out.push(format!("Ticked, and exactly this amount: {}. Untick it if the bank doesn't show it yet.", extra.join("; ")));
    }
    if missing.is_empty() && check.not_ticked.len() > 1 && check.not_ticked.iter().map(|r| r.amount).sum::<Cents>() == off {
        out.push("Everything not ticked yet adds up to exactly this.".to_string());
    }
    if out.is_empty() {
        out.push(format!(
            "No single item is exactly {}. Tick what the bank already shows. If it's still off after that, look for something not entered in Cashdays, or a different amount.",
            fmt_dollars(off.abs())
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{project_account_balances, project_total_balances};
    use crate::marks::MarkKeeper;
    use crate::rules::{delete_all_transactions, keyed_transactions_on_date, parse_config_text, remove_account, set_cleared};

    fn day(s: &str) -> CivilDate {
        CivilDate::parse_ymd(s).unwrap()
    }

    /// Main $1,000 and Savings $500 from Dec 1. Today is Dec 15.
    fn home() -> FinanceConfig {
        parse_config_text(
            r#"{"version": 2, "anchor_date": "2026-12-01", "deposits_wait_since": "2026-12-01",
                "accounts": [{"id": "main", "name": "Main", "starting_balance": 100000}, {"id": "save", "name": "Savings", "starting_balance": 50000}],
                "fixed_payments": [{"account_id": "main", "name": "Rent", "amount": 30000, "day_of_month": 5}],
                "monthly_incomes": [{"account_id": "main", "name": "Pay", "amount": 200000, "day_of_month": 3}],
                "one_off_items": [{"account_id": "main", "name": "Groceries", "amount": -4210, "date": "2026-12-12"}],
                "transfers": [{"name": "Rainy day", "from_account": "main", "to_account": "save", "amount": 10000, "date": "2026-12-10"},
                              {"name": "Transfer", "from_account": "main", "to_account": "save", "amount": 2500, "date": "2026-12-20"}]}"#,
            "p",
        )
        .unwrap()
        .cfg
    }

    fn tick(cfg: &mut FinanceConfig, date: &str, name: &str) {
        let key = keyed_transactions_on_date(cfg, day(date)).into_iter().find(|(t, _)| t.item.label.contains(name)).unwrap().1;
        set_cleared(cfg, &key, true, day("2026-12-15"));
    }

    fn ends(cfg: &FinanceConfig) -> Vec<Vec<Cents>> {
        project_total_balances(cfg, day("2026-12-15"), day("2026-12-01"), 40).unwrap().into_iter().map(|r| r.account_balances).collect()
    }

    #[test]
    fn only_what_is_ticked_counts_and_the_difference_is_explained() {
        let today = day("2026-12-15");
        let mut cfg = home();
        let show = |cfg: &FinanceConfig, what: &str, bank: Cents| {
            let c = bank_check(cfg, "main", today).unwrap();
            let why = explain(&c, bank);
            println!("{what}: ticked says {}, bank says {}\n    {}", fmt_dollars(c.expected), fmt_dollars(bank), if why.is_empty() { "Matches".into() } else { why.join(" ") });
            (c, why.join(" "))
        };
        assert_eq!(show(&cfg, "Nothing ticked", 100_000).0.not_ticked.len(), 4);
        tick(&mut cfg, "2026-12-03", "Pay");
        tick(&mut cfg, "2026-12-05", "Rent");
        tick(&mut cfg, "2026-12-10", "Rainy day");
        let (c, why) = show(&cfg, "Groceries not ticked", 255_790);
        assert_eq!(c.expected, 260_000);
        assert!(why.contains("Not ticked, and exactly this amount: Groceries on 2026-12-12"));
        tick(&mut cfg, "2026-12-12", "Groceries");
        assert_eq!(show(&cfg, "All ticked", 255_790).1, "");
        assert!(show(&cfg, "Transfer not at the bank yet", 265_790).1.contains("Ticked, and exactly this amount: Transfer to Savings: Rainy day on 2026-12-10"));
        assert!(show(&cfg, "Coffee not entered", 255_290).1.contains("No single item is exactly $5.00"));
        // Each side of the transfer is ticked for its own bank.
        let save = bank_check(&cfg, "save", today).unwrap();
        assert_eq!((save.expected, save.not_ticked.len()), (50_000, 1));
        tick(&mut cfg, "2026-12-10", "from Main");
        assert_eq!(bank_check(&cfg, "save", today).unwrap().expected, 60_000);
        assert!(bank_check(&cfg, "gone", today).is_none());
    }

    #[test]
    fn everything_ticked_gives_the_same_number_as_daily_balances() {
        let today = day("2026-12-15");
        let mut cfg = home();
        for n in 0..15 {
            for (_, key) in keyed_transactions_on_date(&cfg, day("2026-12-01").add_days(n)) {
                set_cleared(&mut cfg, &key, true, today);
            }
        }
        for a in &cfg.accounts {
            let daily = project_account_balances(&cfg, a, today, day("2026-12-01"), 14).unwrap()[14].ending_balance;
            println!("{}: Daily Balances {}, bank check {}", a.name, fmt_dollars(daily), fmt_dollars(bank_check(&cfg, &a.id, today).unwrap().expected));
            assert_eq!(bank_check(&cfg, &a.id, today).unwrap().expected, daily);
        }
    }

    #[test]
    fn ticking_a_transfer_changes_balances_only_when_it_is_early() {
        let mut cfg = home();
        let plain = ends(&cfg);
        tick(&mut cfg, "2026-12-10", "to Savings");
        tick(&mut cfg, "2026-12-10", "from Main");
        assert_eq!(ends(&cfg), plain, "on or after its date: nothing moves");
        // Dec 20's, ticked today, Dec 15: both accounts move from today. The total never does.
        tick(&mut cfg, "2026-12-20", "to Savings");
        let early = ends(&cfg);
        for (n, (a, b)) in plain.iter().zip(&early).enumerate() {
            let moved = if (14..19).contains(&n) { 2_500 } else { 0 };
            assert_eq!((b[0], b[1]), (a[0] - moved, a[1] + moved), "Dec {}", n + 1);
        }
        let rows = project_total_balances(&cfg, day("2026-12-15"), day("2026-12-01"), 30).unwrap();
        println!("Dec 15: {:?}\nDec 20: {:?}", rows[14].notes, rows[19].notes);
        assert_eq!(rows[14].notes, ["[Transfer] Main to Savings (early, due 2026-12-20) (25.00)"]);
        assert!(rows[19].notes.is_empty());
        // Ticking the other side a day later doesn't count it twice.
        let into = keyed_transactions_on_date(&cfg, day("2026-12-20")).pop().unwrap().1;
        set_cleared(&mut cfg, &into, true, day("2026-12-16"));
        assert_eq!(ends(&cfg), early);
        for (_, key) in keyed_transactions_on_date(&cfg, day("2026-12-20")) {
            set_cleared(&mut cfg, &key, false, day("2026-12-16"));
        }
        assert_eq!(ends(&cfg), plain, "unticked, it is back on its own date");
    }

    #[test]
    fn a_transfer_keeps_its_ticks_when_it_is_edited_and_takes_them_along_when_deleted() {
        let today = day("2026-12-15");
        let mut cfg = home();
        tick(&mut cfg, "2026-12-10", "to Savings");
        tick(&mut cfg, "2026-12-10", "from Main");
        let start = cfg.clone();
        let mut keeper = MarkKeeper::default();
        let mut edit = |cfg: &mut FinanceConfig, f: &dyn Fn(&mut FinanceConfig)| {
            let before = cfg.clone();
            f(cfg);
            keeper.follow(&before, cfg, today);
        };
        for d in ["2026-12-1", "2026-12-", "2026-12", "2026-12-0", "2026-12-08"] {
            edit(&mut cfg, &|c| c.transfers[0].date = d.into());
        }
        for a in [100, 1_200, 12_000] {
            edit(&mut cfg, &|c| c.transfers[0].amount = a);
        }
        edit(&mut cfg, &|c| c.transfers[0].name = "Holiday".into());
        println!("Edited: {:?}", cfg.cleared_transactions);
        assert_eq!(cfg.cleared_transactions, ["2026-12-08|main|[Transfer out] save|-12000", "2026-12-08|save|[Transfer in] main|12000"]);
        edit(&mut cfg, &|c| c.accounts[1].name = "Nest egg".into());
        assert_eq!(bank_check(&cfg, "save", today).unwrap().expected, 62_000, "renaming the account keeps it too");
        // Only one side ticked: only that side follows.
        let out = cfg.cleared_transactions[0].clone();
        edit(&mut cfg, &|c| set_cleared(c, &out, false, today));
        edit(&mut cfg, &|c| c.transfers[0].amount = 13_000);
        assert_eq!(cfg.cleared_transactions, ["2026-12-08|save|[Transfer in] main|13000"]);

        let mut c = start.clone();
        crate::marks::remove_transfer(&mut c, 0);
        assert!(c.cleared_transactions.is_empty() && c.transfers.len() == 1);
        let mut c = start.clone();
        delete_all_transactions(&mut c);
        assert!(c.cleared_transactions.is_empty());
        let mut c = start;
        remove_account(&mut c, "save", Some("main")).unwrap();
        assert!(c.cleared_transactions.is_empty() && c.transfers.is_empty());
    }

    #[test]
    fn two_identical_transfers_are_ticked_one_at_a_time() {
        let mut cfg = home();
        cfg.transfers.push(cfg.transfers[0].clone());
        let keys: Vec<String> = keyed_transactions_on_date(&cfg, day("2026-12-10")).into_iter().map(|(_, k)| k).collect();
        println!("{keys:#?}");
        assert_eq!(keys.iter().collect::<std::collections::HashSet<_>>().len(), 4);
        set_cleared(&mut cfg, &keys[2], true, day("2026-12-15"));
        assert_eq!(bank_check(&cfg, "main", day("2026-12-15")).unwrap().expected, 90_000);
    }
}
