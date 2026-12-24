//! Keeps cleared marks with their bill or paycheck when it is edited.
//!
//! A mark in `cleared_transactions` is made of the date, account, name and amount of the
//! transaction. When one of those changes, the mark no longer matches. For a bill that only
//! loses a tick, but a past paycheck would go back to "waiting to clear" and drop out of the
//! balances. So after an edit the marks are moved to what the transactions are called now.
//!
//! In the window an edit arrives one letter at a time, through names, amounts and dates that
//! are only half typed. `MarkKeeper` remembers the marks from before the edit started and
//! places them again after every letter, so nothing is lost on the way.

use serde::Serialize;
use serde_json::{json, Value};

use crate::calendar::CivilDate;
use crate::rules::{
    early_day, keyed_items_on_date_lenient, keyed_transactions_on_date, prune_cleared_early, transfer_is_valid,
    transfer_key, FinanceConfig, TransferRule,
};

/// The lists whose transactions can be marked cleared, as they are called in the data file.
const ONE_OFFS: &str = "one_off_items";

fn lists(cfg: &FinanceConfig) -> Vec<(&'static str, Vec<Value>)> {
    fn values<T: Serialize>(list: &[T]) -> Vec<Value> {
        list.iter().map(|r| serde_json::to_value(r).unwrap_or(Value::Null)).collect()
    }
    vec![
        ("monthly_incomes", values(&cfg.monthly_incomes)),
        ("semimonthly_incomes", values(&cfg.semimonthly_incomes)),
        ("weekly_incomes", values(&cfg.weekly_incomes)),
        ("fixed_payments", values(&cfg.fixed_payments)),
        ("yearly_payments", values(&cfg.yearly_payments)),
        ("semiannual_payments", values(&cfg.semiannual_payments)),
        ("quarterly_payments", values(&cfg.quarterly_payments)),
        ("biweekly_incomes", values(&cfg.biweekly_incomes)),
        ("biweekly_payments", values(&cfg.biweekly_payments)),
        ("social_security_incomes", values(&cfg.social_security_incomes)),
        (ONE_OFFS, values(&cfg.one_off_items)),
    ]
}

/// The one rule that differs between two versions of the settings: its list, its place in it,
/// how it was and how it is. None when nothing changed, or more than one thing did (a rule was
/// added or removed, the file was reloaded): that isn't somebody editing a rule.
fn edited_rule(
    before: &FinanceConfig,
    after: &FinanceConfig,
) -> Option<(&'static str, usize, Value, Value)> {
    let mut found = None;
    for ((kind, old), (_, new)) in lists(before).into_iter().zip(lists(after)) {
        if old.len() != new.len() {
            return None;
        }
        for (i, (o, n)) in old.into_iter().zip(new).enumerate() {
            if o != n {
                if found.is_some() {
                    return None;
                }
                found = Some((kind, i, o, n));
            }
        }
    }
    found
}

/// True for `key` itself and for "key#2", "key#3", ..., which later identical items of the
/// same day get.
pub fn is_one(k: &str, key: &str) -> bool {
    k.strip_prefix(key).is_some_and(|rest| {
        rest.is_empty() || rest.strip_prefix('#').is_some_and(|n| n.parse::<u32>().is_ok())
    })
}

/// How many of the identical items with this key are marked cleared.
pub fn count(cfg: &FinanceConfig, key: &str) -> usize {
    cfg.cleared_transactions.iter().filter(|k| is_one(k, key)).count()
}

/// Marks the first `n` of the identical items with this key cleared, and no others.
pub fn set_count(cfg: &mut FinanceConfig, key: &str, n: usize) {
    cfg.cleared_transactions.retain(|k| !is_one(k, key));
    cfg.cleared_transactions.extend((1..=n).map(|i| {
        if i == 1 { key.to_string() } else { format!("{key}#{i}") }
    }));
    prune_cleared_early(cfg);
}

/// Takes one mark off the identical items with this key. Gives the day it counted on, if it was
/// cleared early.
pub fn take(cfg: &mut FinanceConfig, key: &str) -> Option<CivilDate> {
    let n = count(cfg, key);
    let last = if n <= 1 { key.to_string() } else { format!("{key}#{n}") };
    let early = early_day(cfg, &last);
    set_count(cfg, key, n.saturating_sub(1));
    early
}

/// Marks one more of the identical items with this key cleared. With the day it was cleared, if
/// that was early: it still counts on that day, unless its own date is now no later.
pub fn put(cfg: &mut FinanceConfig, key: &str, early: Option<CivilDate>) {
    let n = count(cfg, key) + 1;
    set_count(cfg, key, n);
    if let Some(day) = early {
        let last = if n == 1 { key.to_string() } else { format!("{key}#{n}") };
        cfg.cleared_early.insert(last.clone(), day.fmt_ymd());
        if early_day(cfg, &last).is_none() {
            cfg.cleared_early.remove(&last);
        }
    }
}

/// Settings with only this rule in them, to see when it falls and what its transactions are
/// called.
fn only(cfg: &FinanceConfig, kind: &str, rule: &Value) -> Option<FinanceConfig> {
    serde_json::from_value(json!({ "accounts": cfg.accounts, kind: [rule] })).ok()
}

/// The clear key of the one transaction on `date` in settings made by `only`.
fn key_on(alone: &FinanceConfig, date: CivilDate) -> Option<String> {
    keyed_items_on_date_lenient(alone, date).0.into_iter().next().map(|(_, key)| key)
}

/// The days on which this rule's transaction is marked cleared. Identical transactions can't
/// be told apart, so a day counts only when all of them are cleared.
fn cleared_days(cfg: &FinanceConfig, kind: &str, rule: &Value) -> Vec<(CivilDate, String)> {
    let Some(alone) = only(cfg, kind, rule) else { return Vec::new() };
    let mut days: Vec<CivilDate> = cfg
        .cleared_transactions
        .iter()
        .filter_map(|k| CivilDate::parse_ymd(k.split('|').next()?).ok())
        .collect();
    days.sort();
    days.dedup();
    days.into_iter()
        .filter_map(|day| {
            let key = key_on(&alone, day)?;
            let same = keyed_items_on_date_lenient(cfg, day)
                .0
                .iter()
                .filter(|(_, k)| is_one(k, &key))
                .count();
            let marked = count(cfg, &key);
            (marked > 0 && marked >= same).then_some((day, key))
        })
        .collect()
}

/// Where the marks of these days go now that the rule is `rule`. When the day moved, a mark goes
/// to the new date in the same month (the same week or two, for weekly and biweekly rules), but
/// a past one never to a date that hasn't come yet: that paycheck hasn't arrived.
fn places(
    cfg: &FinanceConfig,
    kind: &str,
    rule: &Value,
    days: &[(CivilDate, Option<CivilDate>)],
    today: CivilDate,
) -> Vec<(String, Option<CivilDate>)> {
    let Some(alone) = only(cfg, kind, rule) else { return Vec::new() };
    if kind == ONE_OFFS {
        // Its only date, wherever that is now.
        let date = rule["date"].as_str().and_then(|d| CivilDate::parse_ymd(d).ok());
        return match date.and_then(|d| key_on(&alone, d)) {
            Some(key) if !days.is_empty() => vec![(key, days[0].1)],
            _ => Vec::new(),
        };
    }
    let (reach, by_month) = match kind {
        "weekly_incomes" => (3, false),
        "biweekly_incomes" | "biweekly_payments" => (6, false),
        _ => (30, true),
    };
    let mut used: Vec<CivilDate> = Vec::new();
    let mut keys = Vec::new();
    for (day, early) in days {
        let found = (0..=reach)
            .flat_map(|n| [day.add_days(n), day.add_days(-n)])
            .filter(|d| !by_month || (d.year, d.month) == (day.year, day.month))
            .filter(|d| !used.contains(d) && (*day > today || *d <= today))
            .find_map(|d| key_on(&alone, d).map(|key| (d, key)));
        if let Some((d, key)) = found {
            used.push(d);
            keys.push((key, *early));
        }
    }
    keys
}

/// Moves cleared marks along while a rule is being edited. Call `follow` after every change.
#[derive(Default)]
pub struct MarkKeeper {
    edit: Option<Edit>,
    transfer: Option<TransferEdit>,
}

/// The sides of a transfer that are marked cleared: is it the account the money leaves, and the
/// day it was marked, if that was early.
type Sides = Vec<(bool, Option<CivilDate>)>;

/// The transfer being edited, like `Edit`.
struct TransferEdit {
    index: usize,
    sides: Sides,
    rule: TransferRule,
    marks: Vec<String>,
}

/// Which sides of a transfer are cleared. Identical ones can't be told apart, so a side counts
/// only when it is cleared on all of them.
fn cleared_sides(cfg: &FinanceConfig, t: &TransferRule) -> Sides {
    let Ok(date) = CivilDate::parse_ymd(&t.date) else { return Vec::new() };
    if !transfer_is_valid(cfg, t) {
        return Vec::new();
    }
    let rows = keyed_transactions_on_date(cfg, date);
    [true, false]
        .into_iter()
        .filter_map(|out| {
            let key = transfer_key(t, out, date);
            let same = rows.iter().filter(|(_, k)| is_one(k, &key)).count();
            let marked = count(cfg, &key);
            let last = if marked <= 1 { key.clone() } else { format!("{key}#{marked}") };
            (marked > 0 && marked >= same).then(|| (out, early_day(cfg, &last)))
        })
        .collect()
}

/// Takes the marks of these sides off, or puts them on for the transfer as it is now. A past
/// transfer moved to a day that hasn't come yet isn't cleared any more.
fn take_sides(cfg: &mut FinanceConfig, t: &TransferRule, sides: &Sides) {
    if let Ok(date) = CivilDate::parse_ymd(&t.date) {
        for (out, _) in sides {
            take(cfg, &transfer_key(t, *out, date));
        }
    }
}

fn put_sides(cfg: &mut FinanceConfig, t: &TransferRule, sides: &Sides, today: CivilDate) {
    let Ok(date) = CivilDate::parse_ymd(&t.date) else { return };
    if !transfer_is_valid(cfg, t) {
        return;
    }
    for (out, early) in sides {
        if early.is_some() || date <= today {
            put(cfg, &transfer_key(t, *out, date), *early);
        }
    }
}

/// Deletes a transfer with its cleared marks.
pub fn remove_transfer(cfg: &mut FinanceConfig, index: usize) {
    let t = cfg.transfers[index].clone();
    let sides = cleared_sides(cfg, &t);
    take_sides(cfg, &t, &sides);
    cfg.transfers.remove(index);
}

/// Changes a transfer in one step, for the phone. It stays cleared.
pub fn replace_transfer(cfg: &mut FinanceConfig, index: usize, new: TransferRule, today: CivilDate) {
    let old = cfg.transfers[index].clone();
    let sides = cleared_sides(cfg, &old);
    take_sides(cfg, &old, &sides);
    cfg.transfers[index] = new.clone();
    put_sides(cfg, &new, &sides, today);
}

/// The rule being edited.
struct Edit {
    kind: &'static str,
    index: usize,
    /// The days that were cleared when the edit started, and when, if that was early.
    days: Vec<(CivilDate, Option<CivilDate>)>,
    /// The marks put in for those days, for the rule as it is now.
    placed: Vec<String>,
    /// The rule and all the marks as `follow` left them. If they are different next time,
    /// something else happened in between and this is a new edit.
    rule: Value,
    marks: Vec<String>,
}

impl MarkKeeper {
    /// `before` and `cfg` are the settings before and after a change in the window. If the
    /// change was an edit to one bill, paycheck or one-off, its cleared marks are moved to what
    /// its transactions are called now. Anything else is left alone.
    pub fn follow(&mut self, before: &FinanceConfig, cfg: &mut FinanceConfig, today: CivilDate) {
        self.follow_transfer(before, cfg, today);
        let Some((kind, index, old, new)) = edited_rule(before, cfg) else { return };
        let same_edit = self.edit.take().filter(|e| {
            e.kind == kind
                && e.index == index
                && e.rule == old
                && e.marks == cfg.cleared_transactions
        });
        let (days, placed) = match same_edit {
            Some(e) => (e.days, e.placed),
            None => cleared_days(before, kind, &old)
                .into_iter()
                .map(|(day, key)| {
                    let n = count(before, &key);
                    let last = if n <= 1 { key.clone() } else { format!("{key}#{n}") };
                    ((day, early_day(before, &last)), key)
                })
                .unzip(),
        };
        if !days.is_empty() {
            for key in &placed {
                take(cfg, key);
            }
        }
        let placed = places(cfg, kind, &new, &days, today);
        for (key, early) in &placed {
            put(cfg, key, *early);
        }
        let placed = placed.into_iter().map(|(key, _)| key).collect();
        self.edit = Some(Edit {
            kind,
            index,
            days,
            placed,
            rule: new,
            marks: cfg.cleared_transactions.clone(),
        });
    }

    /// The same for a transfer, which has a mark in each of its two accounts.
    fn follow_transfer(&mut self, before: &FinanceConfig, cfg: &mut FinanceConfig, today: CivilDate) {
        if before.transfers.len() != cfg.transfers.len() {
            return;
        }
        let mut changed = (0..cfg.transfers.len()).filter(|&i| before.transfers[i] != cfg.transfers[i]);
        let (Some(index), None) = (changed.next(), changed.next()) else { return };
        let (old, new) = (before.transfers[index].clone(), cfg.transfers[index].clone());
        let same = self
            .transfer
            .take()
            .filter(|e| e.index == index && e.rule == old && e.marks == cfg.cleared_transactions);
        // The marks that are there now belong to `old`; those the edit started with may be more.
        let there = cleared_sides(before, &old);
        take_sides(cfg, &old, &there);
        let sides = same.map_or(there, |e| e.sides);
        put_sides(cfg, &new, &sides, today);
        self.transfer = Some(TransferEdit { index, sides, rule: new, marks: cfg.cleared_transactions.clone() });
    }
}

/// Moves every mark of one account to another, for when its rules move there.
pub fn move_account(cfg: &mut FinanceConfig, from: &str, to: &str) {
    let (moving, staying): (Vec<String>, Vec<String>) = std::mem::take(&mut cfg.cleared_transactions)
        .into_iter()
        .partition(|k| k.split('|').nth(1) == Some(from));
    cfg.cleared_transactions = staying;
    let moving: Vec<(String, Option<CivilDate>)> = moving
        .into_iter()
        .map(|k| {
            let early = cfg.cleared_early.remove(&k).and_then(|d| CivilDate::parse_ymd(&d).ok());
            (k, early)
        })
        .collect();
    for (key, early) in moving {
        let mut parts = key.splitn(3, '|');
        let (Some(date), _, Some(rest)) = (parts.next(), parts.next(), parts.next()) else { continue };
        // Without the "#2" of a second identical item: it gets its number again in its new place.
        let rest = match rest.rsplit_once('#') {
            Some((r, n)) if n.parse::<u32>().is_ok() && r.rsplit_once('|').is_some_and(|(_, a)| a.parse::<i64>().is_ok()) => r,
            _ => rest,
        };
        let key = format!("{date}|{to}|{rest}");
        put(cfg, &key, early);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::project_total_balances;
    use crate::rules::{remove_account, MonthlyIncomeRule, OneOffItem};

    fn today() -> CivilDate {
        CivilDate::new(2026, 12, 15).unwrap()
    }

    fn pay(name: &str, amount: i64, day: u32) -> MonthlyIncomeRule {
        MonthlyIncomeRule {
            account_id: "main".into(),
            name: name.into(),
            amount,
            day_of_month: day,
            from_date: None,
            to_date: None,
        }
    }

    /// $1,000 from Nov 1 and a $1,850 pension on the 3rd, November's and December's cleared.
    fn home() -> FinanceConfig {
        let mut cfg: FinanceConfig = serde_json::from_value(json!({
            "anchor_date": "2026-11-01", "deposits_wait_since": "2026-11-01",
            "accounts": [{"id": "main", "name": "Main", "starting_balance": 100_000},
                         {"id": "save", "name": "Savings", "starting_balance": 0}],
            "cleared_transactions": ["2026-11-03|main|[Monthly Income] Pension|185000",
                                     "2026-12-03|main|[Monthly Income] Pension|185000"],
        }))
        .unwrap();
        cfg.monthly_incomes = vec![pay("Pension", 185_000, 3)];
        cfg
    }

    fn balance(cfg: &FinanceConfig) -> i64 {
        let start = CivilDate::new(2026, 11, 1).unwrap();
        let days = today().to_days() - start.to_days();
        project_total_balances(cfg, today(), start, days).unwrap().pop().unwrap().total_balance
    }

    /// One change in the window, the way `gui.rs` does it.
    fn change(keeper: &mut MarkKeeper, cfg: &mut FinanceConfig, edit: impl FnOnce(&mut FinanceConfig)) {
        let before = cfg.clone();
        edit(cfg);
        keeper.follow(&before, cfg, today());
    }

    #[test]
    fn renaming_a_paycheck_letter_by_letter_keeps_the_balance() {
        let (mut cfg, mut keeper) = (home(), MarkKeeper::default());
        let was = balance(&cfg);
        assert_eq!(was, 470_000);
        for name in ["Pensio", "Pensi", "P", "", "T", "Te", "Teacher", "Teacher pension"] {
            change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].name = name.into());
            assert_eq!(balance(&cfg), was, "while the name is {name:?}");
        }
        assert_eq!(
            cfg.cleared_transactions,
            ["2026-11-03|main|[Monthly Income] Teacher pension|185000",
             "2026-12-03|main|[Monthly Income] Teacher pension|185000"]
        );
        println!("Renamed letter by letter: today's balance stayed at $4700.00, both marks moved");
    }

    #[test]
    fn changing_the_amount_the_account_and_the_day_keeps_paychecks_cleared() {
        let (mut cfg, mut keeper) = (home(), MarkKeeper::default());
        // Typing 1900.00 passes through 1 and 19 dollars.
        for amount in [100, 1_900, 19_000, 190_000] {
            change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].amount = amount);
        }
        assert_eq!(balance(&cfg), 100_000 + 2 * 190_000);
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].account_id = "save".into());
        assert_eq!(balance(&cfg), 100_000 + 2 * 190_000);
        // The 12th, typed as 1 and then 12.
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].day_of_month = 1);
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].day_of_month = 12);
        assert_eq!(balance(&cfg), 100_000 + 2 * 190_000);
        assert_eq!(
            cfg.cleared_transactions,
            ["2026-11-12|save|[Monthly Income] Pension|190000",
             "2026-12-12|save|[Monthly Income] Pension|190000"]
        );
        println!("New amount, account and day: both paychecks are still cleared");
    }

    #[test]
    fn a_day_that_has_not_come_yet_is_not_cleared_but_comes_back_if_undone() {
        let (mut cfg, mut keeper) = (home(), MarkKeeper::default());
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].day_of_month = 20);
        assert_eq!(
            cfg.cleared_transactions,
            ["2026-11-20|main|[Monthly Income] Pension|185000"],
            "November's moves to the 20th, December's hasn't come yet"
        );
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].day_of_month = 3);
        assert_eq!(cfg.cleared_transactions, home().cleared_transactions);
        println!("Day 3 to 20 and back to 3: both marks are back");
    }

    #[test]
    fn marks_made_in_between_are_kept() {
        let (mut cfg, mut keeper) = (home(), MarkKeeper::default());
        cfg.cleared_transactions.pop();
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].name = "Pay".into());
        // December's is ticked on Transactions, then the name is changed again.
        change(&mut keeper, &mut cfg, |c| {
            c.cleared_transactions.push("2026-12-03|main|[Monthly Income] Pay|185000".into())
        });
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[0].name = "Payday".into());
        assert_eq!(cfg.cleared_transactions.len(), 2);
        assert!(cfg.cleared_transactions.iter().all(|k| k.contains("] Payday|")));
    }

    #[test]
    fn one_offs_keep_their_mark_through_a_half_typed_date() {
        let (mut cfg, mut keeper) = (home(), MarkKeeper::default());
        cfg.one_off_items.push(OneOffItem {
            account_id: "main".into(), name: "Check".into(), amount: 7_000, date: "2026-12-10".into(),
            parts: Vec::new(),
        });
        cfg.cleared_transactions.push("2026-12-10|main|[One-Off Deposit] Check|7000".into());
        let was = balance(&cfg);
        for date in ["2026-12-1", "2026-12-", "2026-12", "2026-12-", "2026-12-0", "2026-12-08"] {
            change(&mut keeper, &mut cfg, |c| c.one_off_items[0].date = date.into());
        }
        change(&mut keeper, &mut cfg, |c| c.one_off_items[0].amount = 7_500);
        assert_eq!(balance(&cfg), was + 500);
        assert!(cfg.cleared_transactions.contains(&"2026-12-08|main|[One-Off Deposit] Check|7500".to_string()));
        println!("One-off deposit: new date and amount, still cleared");
    }

    #[test]
    fn other_rules_and_identical_ones_are_left_alone() {
        let (mut cfg, mut keeper) = (home(), MarkKeeper::default());
        // Two identical paychecks; only one of December's is cleared.
        cfg.monthly_incomes.push(pay("Pension", 185_000, 3));
        cfg.monthly_incomes.push(pay("Rent from lodger", 40_000, 3));
        cfg.cleared_transactions.push("2026-12-03|main|[Monthly Income] Rent from lodger|40000".into());
        let was = balance(&cfg);
        change(&mut keeper, &mut cfg, |c| c.monthly_incomes[1].name = "Second".into());
        assert_eq!(balance(&cfg), was, "the cleared one stays cleared, the other stays waiting");
        assert!(cfg.cleared_transactions.contains(&"2026-12-03|main|[Monthly Income] Rent from lodger|40000".to_string()));
        // Adding or removing a rule, or changing several at once, moves nothing.
        let marks = cfg.cleared_transactions.clone();
        change(&mut keeper, &mut cfg, |c| { c.monthly_incomes.remove(1); });
        change(&mut keeper, &mut cfg, |c| { c.monthly_incomes[0].name = "A".into(); c.monthly_incomes[1].name = "B".into(); });
        assert_eq!(cfg.cleared_transactions, marks);
    }

    #[test]
    fn removing_an_account_moves_the_marks_with_the_rules() {
        let mut cfg = home();
        // The same paycheck already exists in the other account, cleared in December.
        let mut twin = pay("Pension", 185_000, 3);
        twin.account_id = "save".into();
        cfg.monthly_incomes.push(twin);
        cfg.cleared_transactions.push("2026-12-03|save|[Monthly Income] Pension|185000".into());
        let was = balance(&cfg) - 100_000; // Main's own starting money goes with the account
        remove_account(&mut cfg, "main", Some("save")).unwrap();
        assert_eq!(balance(&cfg), was);
        assert_eq!(
            cfg.cleared_transactions,
            ["2026-11-03|save|[Monthly Income] Pension|185000",
             "2026-12-03|save|[Monthly Income] Pension|185000",
             "2026-12-03|save|[Monthly Income] Pension|185000#2"]
        );
        println!("Account removed, rules moved to Savings: their paychecks are still cleared");
    }

    #[test]
    fn an_early_day_follows_its_bill_when_it_is_edited() {
        let mut cfg = crate::rules::parse_config_text(
            r#"{"version": 2, "accounts": [{"id": "main", "name": "Main", "starting_balance": 0}, {"id": "save", "name": "Savings", "starting_balance": 0}],
                "fixed_payments": [{"account_id": "main", "name": "Rent", "amount": 30000, "day_of_month": 20}]}"#,
            "p",
        )
        .unwrap()
        .cfg;
        let today = CivilDate::parse_ymd("2026-12-15").unwrap();
        crate::rules::set_cleared(&mut cfg, "2026-12-20|main|[Fixed Payment] Rent|-30000", true, today);
        let mut keeper = MarkKeeper::default();
        let mut edit = |cfg: &mut FinanceConfig, f: &dyn Fn(&mut crate::rules::FixedPaymentRule)| {
            let before = cfg.clone();
            f(&mut cfg.fixed_payments[0]);
            keeper.follow(&before, cfg, today);
            println!("{:?} early {:?}", cfg.cleared_transactions, cfg.cleared_early);
            cfg.cleared_early.clone().into_iter().collect::<Vec<_>>()
        };
        let one = |k: &str| vec![(k.to_string(), "2026-12-15".to_string())];
        assert_eq!(edit(&mut cfg, &|r| r.name = "Re".into()), one("2026-12-20|main|[Fixed Payment] Re|-30000"));
        assert_eq!(edit(&mut cfg, &|r| r.amount = 31_000), one("2026-12-20|main|[Fixed Payment] Re|-31000"));
        // Half typed: the 2nd, which has passed. The rest of the number brings it back.
        assert_eq!(edit(&mut cfg, &|r| r.day_of_month = 2), []);
        assert_eq!(edit(&mut cfg, &|r| r.day_of_month = 28), one("2026-12-28|main|[Fixed Payment] Re|-31000"));
        crate::rules::remove_account(&mut cfg, "main", Some("save")).unwrap();
        assert_eq!(cfg.cleared_early.keys().collect::<Vec<_>>(), ["2026-12-28|save|[Fixed Payment] Re|-31000"]);
        crate::rules::set_cleared(&mut cfg, "2026-12-28|save|[Fixed Payment] Re|-31000", false, today);
        assert!(cfg.cleared_early.is_empty() && cfg.cleared_transactions.is_empty());
    }
}
