//! The Cashdays engine for a web page. The page sends a JSON request and gets a JSON answer.
//! Every balance, date and reminder comes from the same Rust code as the desktop app
//! (`finance_cal`); nothing is worked out again here. It never touches a file: to mark
//! something cleared it takes the file's text and returns the new text for the page to save.
//!
//! A browser gives Rust no clock, so the page always sends today's date.

use finance_cal::marks::{count, is_one, put, set_count, take};
use finance_cal::calendar::{CivilDate, days_in_month};
use finance_cal::ledger::{project_account_balances, project_total_balances};
use finance_cal::money::{Cents, fmt_dollars};
use finance_cal::rules::{
    self, AccountInfo, FinanceConfig, OneOffItem, ScheduledItem, TransferRule, account_name, counted_items_for_account,
    keyed_items_on_date_lenient, parse_config_text, transfers_on_date,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Request {
    /// What to do; see `answer`.
    op: String,
    /// The text of the Cashdays data file.
    text: String,
    /// YYYY-MM-DD on the phone.
    today: String,
    /// Account id, or nothing for all accounts.
    account: Option<String>,
    /// Days past today; nothing for the number saved in the file.
    days: Option<i64>,
    /// Transactions: "month" for this month, "all" from the Anchor Date, otherwise from 7 days
    /// ago like the desktop. A date for that one day. Calendar: the month, like "2026-12".
    range: Option<String>,
    /// Transactions: only those with this in their name.
    search: Option<String>,
    /// Bank: the balance the bank shows, as typed.
    bank: Option<String>,
    /// Change: what to do, in order.
    #[serde(default)]
    changes: Vec<Change>,
}

/// One thing done on the phone. Changes are kept apart like this, instead of saving a whole
/// file, so they can be made to whatever the file holds by then.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Change {
    /// Mark a transaction cleared or not.
    Mark { key: String, on: bool },
    /// Add a one-off.
    Add { item: OneOffItem },
    /// Change a one-off. `old` is how it was, to find it: one-offs have no number of their own.
    Edit { old: OneOffItem, item: OneOffItem },
    Delete { old: OneOffItem },
    /// A repeating bill or income. `kind` is the name of its list in the data file. Without
    /// `old` it is added, without `item` it is deleted, with both it is changed. With
    /// `keep_past`, everything up to and including today stays as it was: the old rule ends
    /// today and the new one starts tomorrow.
    Rule {
        kind: String,
        old: Option<Value>,
        item: Option<Value>,
        #[serde(default)]
        keep_past: bool,
    },
    /// A transfer between accounts: added without `old`, deleted without `item`.
    Transfer { old: Option<TransferRule>, item: Option<TransferRule> },
    /// Add an account. `starting_balance` is what it held on the Anchor Date.
    AddAccount { name: String, starting_balance: Cents },
    RenameAccount { id: String, old: String, name: String },
    /// Remove an account that nothing uses. One with bills or transfers needs the desktop, which
    /// asks where they should go.
    RemoveAccount { id: String },
    /// Settings kept in the data file, so they are the same on the desktop. Only those given
    /// are changed.
    Settings { warn_below: Option<Cents>, banner: Option<bool> },
    /// The New year reminder has been read, for this year.
    Newyear { year: i32 },
    /// Dismiss the bill reminders with these keys: the ones that were on screen.
    Dismiss { keys: Vec<String> },
}

#[derive(Serialize)]
struct Transaction {
    date: String,
    today: bool,
    name: String,
    account: String,
    amount: Cents,
    key: String,
    cleared: bool,
    /// The day it counts on, when it was cleared before its date.
    early: Option<String>,
    /// The parts of a split one-off, in one line.
    split: Option<String>,
    /// What the totals add up: all of `amount`, or only the parts the search found.
    counted: Cents,
}

#[derive(Serialize)]
struct Item {
    name: String,
    amount: Cents,
    /// A deposit that doesn't count until it is marked cleared.
    waiting: bool,
    /// A transfer between two accounts in the all-accounts view: it doesn't change the total.
    neutral: bool,
}

#[derive(Serialize)]
struct Day {
    date: String,
    today: bool,
    balance: Cents,
    items: Vec<Item>,
}

/// The name without its "[Fixed Payment] " tag.
fn plain(label: &str) -> &str {
    label.split_once("] ").map_or(label, |(_, name)| name)
}

fn account_items(
    cfg: &FinanceConfig,
    acc: &AccountInfo,
    date: CivilDate,
    today: CivilDate,
    with_account: bool,
) -> Result<Vec<Item>, String> {
    let (counted, waiting) = counted_items_for_account(cfg, &acc.id, date, today)?;
    let item = |i: ScheduledItem, waiting: bool| Item {
        name: if with_account {
            format!("{} [{}]", plain(&i.label), acc.name)
        } else {
            plain(&i.label).to_string()
        },
        amount: i.delta,
        waiting,
        neutral: false,
    };
    Ok(counted
        .into_iter()
        .map(|i| item(i, false))
        .chain(waiting.into_iter().map(|i| item(i, true)))
        .collect())
}

/// The settings in a data file's text.
fn read(text: &str) -> Result<FinanceConfig, String> {
    // Any JSON object would load as a starter file with made-up numbers, so check first.
    let raw: Value = serde_json::from_str(text)
        .map_err(|_| "This isn't a Cashdays data file, or it's damaged.".to_string())?;
    if raw.get("accounts").is_none() && raw.get("starting_balance").is_none() {
        return Err("This isn't a Cashdays data file.".to_string());
    }
    Ok(parse_config_text(text, "the data file").map_err(|e| e.to_string())?.cfg)
}

fn answer(request: &str) -> Result<Value, String> {
    let req: Request = serde_json::from_str(request).map_err(|e| format!("Bad request: {e}"))?;
    let today = CivilDate::parse_ymd(&req.today)?;
    let cfg = read(&req.text)?;
    match req.op.as_str() {
        "accounts" => Ok(json!(
            cfg.accounts.iter().map(|a| json!({"id": a.id, "name": a.name})).collect::<Vec<_>>()
        )),
        "balances" => balances(&req, &cfg, today),
        "transactions" => transactions(&req, &cfg, today),
        "bank" => bank(&req, &cfg, today),
        "oneoffs" => Ok(one_offs(&req, &cfg)),
        "transfers" => Ok(transfer_list(&req, &cfg)),
        "holdings" => Ok(holdings(&cfg, today)),
        "month" => month(&req, &cfg, today),
        "due" => due_dates(&req, &cfg, today),
        "backup" => backup(&cfg, today),
        "rules" => rule_list(&req, &cfg, today),
        "preview" => preview(&req, cfg, today),
        "change" => change(&req, cfg, today),
        other => Err(format!("Unknown request: {other}")),
    }
}

/// True when every word of the search is somewhere in the name: any part of it, in any order,
/// in small or capital letters. An empty search matches everything.
fn matches(name: &str, search: &str) -> bool {
    let name = name.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| name.contains(word))
}

/// How much of a transaction a search counts, or None when it doesn't match. A part of a split
/// one-off matches when at least one word is in the part's own name and the others are there or
/// in the one-off's name, so "walmart groceries" finds the groceries bought at Walmart.
fn search_counts(name: &str, item: &ScheduledItem, search: &str) -> Option<Cents> {
    let search = search.to_lowercase();
    let words: Vec<&str> = search.split_whitespace().collect();
    if words.is_empty() {
        return Some(item.delta);
    }
    let whole = name.to_lowercase();
    rules::search_amount(name, item, |part| {
        let part = part.to_lowercase();
        words.iter().any(|w| part.contains(w)) && words.iter().all(|w| part.contains(w) || whole.contains(w))
    })
}

/// "Check with bank", as on the desktop: what the bank should show, and what may explain a
/// difference. What is typed is never saved.
fn bank(req: &Request, cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let id = req.account.as_deref().unwrap_or("");
    let check = finance_cal::bank::bank_check(cfg, id, today).ok_or("Choose one account.")?;
    let shows = req.bank.as_deref().and_then(finance_cal::money::parse_dollars);
    Ok(json!({
        "expected": check.expected,
        "left": check.not_ticked.len(),
        "off": shows.map(|b| b - check.expected),
        "why": shows.map(|b| finance_cal::bank::explain(&check, b)).unwrap_or_default(),
    }))
}

/// Everything that can be marked cleared, as on the desktop's Transactions tab.
fn transactions(req: &Request, cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let anchor = match &cfg.anchor_date {
        Some(s) => CivilDate::parse_ymd(s).unwrap_or(today),
        None => today,
    };
    let ahead = req.days.unwrap_or(cfg.days_ahead).clamp(1, rules::DAYS_AHEAD_MAX);
    let (from, to) = match req.range.as_deref() {
        Some("month") => (
            CivilDate::new(today.year, today.month, 1)?,
            CivilDate::new(today.year, today.month, days_in_month(today.year, today.month))?,
        ),
        Some("all") => (anchor, today.add_days(ahead)),
        // Dates entered by hand, "from..to". A blank one means as far as "all" goes.
        Some(dates) if dates.contains("..") => {
            let (a, b) = dates.split_once("..").unwrap_or_default();
            let or = |s: &str, other| if s.is_empty() { Ok(other) } else { CivilDate::parse_ymd(s) };
            let (a, b) = (or(a, anchor)?, or(b, today.add_days(ahead))?);
            if i64::from(b.to_days() - a.to_days()) > 2 * rules::DAYS_AHEAD_MAX {
                return Err("Choose up to 20 years at a time.".to_string());
            }
            (a, b)
        }
        // One month, like "2026-12".
        Some(month) if month.len() == 7 => {
            let first = CivilDate::parse_ymd(&format!("{month}-01"))?;
            (first, CivilDate::new(first.year, first.month, days_in_month(first.year, first.month))?)
        }
        // One day, opened from the Calendar.
        Some(day) if day.contains('-') => {
            let day = CivilDate::parse_ymd(day)?;
            (day, day)
        }
        _ => (today.add_days(-7), today.add_days(ahead)),
    };
    let search = req.search.as_deref().unwrap_or("");
    let cleared: std::collections::HashSet<&str> =
        cfg.cleared_transactions.iter().map(String::as_str).collect();
    let mut elsewhere = 0;
    let mut rows = Vec::new();
    for offset in 0..=(to.to_days() - from.to_days()) {
        let date = from.add_days(offset);
        let mut found = rules::keyed_transactions_on_date(cfg, date);
        if from == to {
            // A single day also has the ones that count on it because they were cleared early.
            let early = rules::day_items(cfg, date).into_iter().filter(|i| i.due.is_some());
            found.extend(early.map(|i| (i.tagged, i.key)));
            found.extend(rules::transfers_ticked_early_on(cfg, date));
        }
        for (t, key) in found {
            let name = plain(&t.item.label);
            let Some(counted) = search_counts(name, &t.item, search) else { continue };
            if req.account.as_ref().is_some_and(|id| *id != t.account_id) {
                elsewhere += 1;
                continue;
            }
            rows.push(Transaction {
                date: date.fmt_ymd(),
                today: date == today,
                name: name.to_string(),
                account: account_name(cfg, &t.account_id).to_string(),
                amount: t.item.delta,
                cleared: cleared.contains(key.as_str()),
                early: rules::early_day(cfg, &key).map(|d| d.fmt_ymd()),
                split: rules::split_note(t.item.delta, &t.item.parts),
                counted,
                key,
            });
        }
    }
    Ok(json!({ "rows": rows, "elsewhere": elsewhere, "from": from.fmt_ymd(), "to": to.fmt_ymd() }))
}

/// The clear key of a one-off, without the "#2" that a second identical one gets. None when
/// its date or account is not valid: then it isn't on the Transactions list at all.
fn key_of(cfg: &FinanceConfig, item: &OneOffItem) -> Option<String> {
    let date = CivilDate::parse_ymd(&item.date).ok()?;
    let alone = FinanceConfig {
        accounts: cfg.accounts.clone(),
        one_off_items: vec![item.clone()],
        ..Default::default()
    };
    // The starter rules of a new file are not wanted here, only this one item.
    let (_, key) = keyed_items_on_date_lenient(&alone, date)
        .0
        .into_iter()
        .find(|(t, _)| t.item.label.starts_with("[One-Off "))?;
    Some(key)
}

/// "key", "key#2", "key#3", ...: the keys of identical one-offs on one day, in order.
fn nth_key(key: &str, n: usize) -> String {
    if n == 0 { key.to_string() } else { format!("{key}#{}", n + 1) }
}

/// Takes a one-off out, with its cleared mark if it has one. Gives its place in the list,
/// whether it was cleared and the day it counted on if that was early, or None when it isn't there any more. Identical ones can't be told
/// apart, so a cleared one is taken only when all of them are.
fn take_one_off(cfg: &mut FinanceConfig, old: &OneOffItem) -> Option<(usize, bool, Option<CivilDate>)> {
    let at = cfg.one_off_items.iter().rposition(|i| i == old)?;
    let (mut cleared, mut early) = (false, None);
    if let Some(key) = key_of(cfg, old) {
        let same = cfg.one_off_items.iter().filter(|i| key_of(cfg, i).as_ref() == Some(&key)).count();
        let marked = count(cfg, &key).min(same);
        cleared = marked == same;
        set_count(cfg, &key, marked);
        if cleared {
            early = take(cfg, &key);
        }
    }
    cfg.one_off_items.remove(at);
    Some((at, cleared, early))
}

/// What is wrong with a one-off, if anything.
fn check(cfg: &FinanceConfig, item: &OneOffItem) -> Result<(), String> {
    if item.amount == 0 {
        return Err("Enter an amount.".to_string());
    }
    if item.amount.abs() > 99_999_999_999 {
        return Err("That amount is too large.".to_string());
    }
    let over = rules::not_split(item.amount, &item.parts);
    if over < 0 {
        return Err(format!("The parts are {} more than the amount.", fmt_dollars(over.saturating_abs())));
    }
    CivilDate::parse_ymd(&item.date).map_err(|_| "Choose a date.".to_string())?;
    if !cfg.accounts.iter().any(|a| a.id == item.account_id) {
        return Err("That account isn't in your data any more.".to_string());
    }
    Ok(())
}

fn tidy(item: &OneOffItem) -> OneOffItem {
    let mut item = item.clone();
    item.name = item.name.trim().to_string();
    item.parts.retain(|p| !p.is_blank());
    for p in &mut item.parts {
        p.name = p.name.trim().to_string();
        p.amount = p.amount.saturating_abs();
    }
    if item.name.is_empty() {
        item.name = if item.amount > 0 { "Deposit" } else { "Withdrawal" }.to_string();
    }
    item
}

/// The file's text with the phone's changes made to it and nothing else changed, written the
/// way the desktop writes it. Something the desktop has changed or deleted since is left alone
/// and counted in `missing`.
fn change(req: &Request, mut cfg: FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let mut missing = 0;
    for c in &req.changes {
        match c {
            Change::Mark { key, on: false } => rules::set_cleared(&mut cfg, key, false, today),
            Change::Mark { key, on: true } => {
                if cfg.cleared_transactions.contains(key) {
                    continue;
                }
                // A key starts with the date of the transaction.
                let there = key
                    .split('|')
                    .next()
                    .and_then(|d| CivilDate::parse_ymd(d).ok())
                    .is_some_and(|d| {
                        rules::keyed_transactions_on_date(&cfg, d).iter().any(|(_, k)| k == key)
                    });
                if there {
                    // Before its date, it counts from today.
                    rules::set_cleared(&mut cfg, key, true, today);
                } else {
                    missing += 1;
                }
            }
            Change::Add { item } => {
                check(&cfg, item)?;
                let item = tidy(item);
                // A mark left over from an identical one deleted on the desktop would make the
                // new one start out cleared.
                if let Some(key) = key_of(&cfg, &item) {
                    let same = cfg.one_off_items.iter().filter(|i| key_of(&cfg, i).as_ref() == Some(&key)).count();
                    let marked = count(&cfg, &key).min(same);
                    set_count(&mut cfg, &key, marked);
                }
                cfg.one_off_items.push(item);
            }
            Change::Edit { old, item } => {
                check(&cfg, item)?;
                let item = tidy(item);
                let Some((at, cleared, early)) = take_one_off(&mut cfg, old) else {
                    missing += 1;
                    continue;
                };
                // It stays cleared, so fixing a typo doesn't put a deposit back to waiting.
                let key = key_of(&cfg, &item);
                let same = cfg.one_off_items.iter().filter(|i| key.is_some() && key_of(&cfg, i) == key).count();
                cfg.one_off_items.insert(at, item);
                if let Some(key) = key {
                    let marked = count(&cfg, &key).min(same);
                    set_count(&mut cfg, &key, marked);
                    if cleared {
                        put(&mut cfg, &key, early);
                    }
                }
            }
            Change::Transfer { old, item } => {
                let item = item.as_ref().map(|t| tidy_transfer(&cfg, t)).transpose()?;
                let at = match old {
                    Some(old) => match cfg.transfers.iter().rposition(|t| t == old) {
                        Some(at) => Some(at),
                        None => {
                            missing += 1;
                            continue;
                        }
                    },
                    None => None,
                };
                match (at, item) {
                    (Some(at), Some(item)) => finance_cal::marks::replace_transfer(&mut cfg, at, item, today),
                    (Some(at), None) => {
                        finance_cal::marks::remove_transfer(&mut cfg, at);
                    }
                    (None, Some(item)) => cfg.transfers.push(item),
                    (None, None) => {}
                }
            }
            Change::AddAccount { name, starting_balance } => {
                let name = new_name(&cfg, name, None)?;
                if starting_balance.abs() > 99_999_999_999 {
                    return Err("That amount is too large.".to_string());
                }
                let id = account_id(&cfg.accounts, &name);
                cfg.accounts.push(AccountInfo { id, name, starting_balance: *starting_balance });
            }
            Change::RenameAccount { id, old, name } => {
                let name = new_name(&cfg, name, Some(id))?;
                match cfg.accounts.iter_mut().find(|a| a.id == *id && a.name == *old) {
                    Some(a) => a.name = name,
                    None => missing += 1,
                }
            }
            Change::RemoveAccount { id } => {
                if !cfg.accounts.iter().any(|a| a.id == *id) {
                    missing += 1;
                    continue;
                }
                if rules::account_usage(&cfg, id) != (0, 0) {
                    return Err("Something uses that account now. Remove it on the desktop, which asks where its bills should go.".to_string());
                }
                rules::remove_account(&mut cfg, id, None)?;
            }
            Change::Settings { warn_below, banner } => {
                if let Some(amount) = warn_below {
                    if amount.abs() > 99_999_999_999 {
                        return Err("That amount is too large.".to_string());
                    }
                    cfg.low_balance_threshold = *amount;
                }
                if let Some(on) = banner {
                    cfg.bill_banner_enabled = *on;
                }
            }
            Change::Newyear { year } => {
                // Never back to an earlier year than the desktop has.
                let seen = cfg.reminder_dismissed_year.map_or(*year, |y| y.max(*year));
                cfg.reminder_dismissed_year = Some(seen);
            }
            Change::Dismiss { keys } => {
                // A bill that came due on the desktop in the meantime still gets its reminder.
                let mut seen = finance_cal::reminders::due_bills(&cfg, today);
                seen.retain(|b| keys.contains(&b.key));
                finance_cal::reminders::dismiss_all(&mut cfg, &seen, today);
            }
            Change::Rule { kind, old, item, keep_past } => {
                if !change_rule(&mut cfg, today, kind, old.as_ref(), item.as_ref(), *keep_past)? {
                    missing += 1;
                }
            }
            Change::Delete { old } => {
                if take_one_off(&mut cfg, old).is_none() {
                    missing += 1;
                }
            }
        }
    }
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    Ok(json!({ "text": text, "missing": missing }))
}

// ─── Reminders ───

/// The desktop's New year reminder: how many monthly bills there are, and how many other rules
/// have From / To dates, until it is dismissed for this year.
fn new_year(cfg: &FinanceConfig, today: CivilDate) -> Option<Value> {
    cfg.reminder_dismissed_year.filter(|y| *y < today.year)?;
    let all = serde_json::to_value(cfg).ok()?;
    let dated = |r: &&Value| {
        ["from_date", "to_date"].iter().any(|f| r[f].as_str().is_some_and(|d| !d.trim().is_empty()))
    };
    let others: usize = KINDS
        .iter()
        .filter(|k| **k != "fixed_payments")
        .filter_map(|k| all[k].as_array())
        .map(|list| list.iter().filter(dated).count())
        .sum();
    Some(json!({ "year": today.year, "monthly": cfg.fixed_payments.len(), "others": others }))
}

/// The next days a bill is due, as it is in the form, skipped or not. With a date in `range`,
/// also whether it is due then.
fn due_dates(req: &Request, cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let Some(Change::Rule { kind, item: Some(item), .. }) = req.changes.first() else {
        return Err("No bill was given.".to_string());
    };
    let mut item = item.clone();
    item["skip_dates"] = json!([]);
    check_rule(cfg, &item)?;
    let alone = only(cfg, kind, &item)?;
    let next: Vec<String> = (0..=1100)
        .map(|n| today.add_days(n))
        .filter(|d| only_key(&alone, *d).is_some())
        .take(6)
        .map(|d| d.fmt_ymd())
        .collect();
    let due = match req.range.as_deref() {
        Some(d) => only_key(&alone, CivilDate::parse_ymd(d)?).is_some(),
        None => false,
    };
    Ok(json!({ "next": next, "due": due }))
}

// ─── Calendar ───

/// One month, day by day, like the desktop's Journal view: the bills, deposits and transfers of
/// each day, then the end-of-day balance of each account they belong to. With an account chosen,
/// only what belongs to it.
fn month(req: &Request, cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let first = CivilDate::parse_ymd(&format!("{}-01", req.range.as_deref().unwrap_or("")))?;
    let last = CivilDate::new(first.year, first.month, days_in_month(first.year, first.month))?;
    let wanted = |id: &str| req.account.as_ref().is_none_or(|a| a == id);
    let has = |id: &str| cfg.accounts.iter().any(|a| a.id == id);

    let start = cfg.anchor_date.as_deref().and_then(|s| CivilDate::parse_ymd(s).ok()).unwrap_or(today);
    let far = i64::from(last.to_days() - today.to_days()) > rules::DAYS_AHEAD_MAX;
    let balances = if far || last < start {
        Vec::new()
    } else {
        let days = last.to_days() - start.to_days();
        // A bad date stops the balances; the page says so already.
        project_total_balances(cfg, today, start, days.into()).unwrap_or_default()
    };

    let mut days = Vec::new();
    for n in 0..=(last.to_days() - first.to_days()) {
        let date = first.add_days(n);
        let mut items = Vec::new();
        let mut touched: Vec<&str> = Vec::new();
        let found = rules::day_items(cfg, date);
        for (t, key, due) in found.iter().map(|i| (&i.tagged, &i.key, i.due)).filter(|(t, ..)| wanted(&t.account_id)) {
            items.push(json!({
                "name": plain(&t.item.label),
                "account": account_name(cfg, &t.account_id),
                "amount": t.item.delta,
                "waiting": due.is_none() && rules::deposit_is_waiting(cfg, date, today, t.item.delta, key),
            }));
            touched.push(&t.account_id);
        }
        for t in transfers_on_date(cfg, date) {
            if !has(&t.from_account) || !has(&t.to_account) || !(wanted(&t.from_account) || wanted(&t.to_account)) {
                continue;
            }
            let name = if t.name.trim().is_empty() { "Transfer" } else { t.name.trim() };
            let out = req.account.as_ref() == Some(&t.from_account);
            items.push(json!({
                "name": format!("{name}{}", rules::transfer_early_note(t, date)),
                "account": format!("{} to {}", account_name(cfg, &t.from_account), account_name(cfg, &t.to_account)),
                "amount": if out { -t.amount } else { t.amount },
                "transfer": true,
            }));
            touched.extend([t.from_account.as_str(), t.to_account.as_str()]);
        }
        let ends: Vec<Value> = balances
            .iter()
            .find(|r| r.date == date)
            .map(|r| {
                cfg.accounts
                    .iter()
                    .zip(&r.account_balances)
                    .filter(|(a, _)| wanted(&a.id) && touched.contains(&a.id.as_str()))
                    .map(|(a, b)| json!({ "account": a.name, "balance": b }))
                    .collect()
            })
            .unwrap_or_default();
        days.push(json!({ "date": date.fmt_ymd(), "today": date == today, "items": items, "ends": ends }));
    }
    Ok(json!({ "days": days, "threshold": cfg.low_balance_threshold, "far": far }))
}

// ─── Backups ───

/// What restoring this file would put back: the text to save, written the way the desktop
/// restores one (an old file is brought up to date), and its accounts with today's balances.
fn backup(cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let balances = balances_today(cfg, today);
    let accounts: Vec<Value> = cfg
        .accounts
        .iter()
        .enumerate()
        .map(|(i, a)| json!({ "id": a.id, "name": a.name, "balance": balances.as_ref().map(|b| b[i]) }))
        .collect();
    Ok(json!({ "text": text, "accounts": accounts }))
}

// ─── Transfers and accounts ───

/// A transfer as it is saved, or what is wrong with it.
fn tidy_transfer(cfg: &FinanceConfig, t: &TransferRule) -> Result<TransferRule, String> {
    let mut t = t.clone();
    if t.amount <= 0 {
        return Err("Enter an amount.".to_string());
    }
    if t.amount > 99_999_999_999 {
        return Err("That amount is too large.".to_string());
    }
    CivilDate::parse_ymd(&t.date).map_err(|_| "Choose a date.".to_string())?;
    if t.from_account == t.to_account {
        return Err("From and To must be different accounts.".to_string());
    }
    for id in [&t.from_account, &t.to_account] {
        if !cfg.accounts.iter().any(|a| a.id == *id) {
            return Err("That account isn't in your data any more.".to_string());
        }
    }
    t.name = t.name.trim().to_string();
    if t.name.is_empty() {
        t.name = "Transfer".to_string();
    }
    Ok(t)
}

/// The transfers, newest first. With an account chosen, only those that involve it.
fn transfer_list(req: &Request, cfg: &FinanceConfig) -> Value {
    let search = req.search.as_deref().unwrap_or("");
    let rows: Vec<Value> = cfg
        .transfers
        .iter()
        .rev()
        .filter(|t| req.account.as_ref().is_none_or(|id| *id == t.from_account || *id == t.to_account))
        .filter(|t| matches(&t.name, search))
        .map(|t| {
            json!({
                "item": t,
                "from": account_name(cfg, &t.from_account),
                "to": account_name(cfg, &t.to_account),
                "date": CivilDate::parse_ymd(&t.date).ok().map(|d| d.fmt_ymd()),
            })
        })
        .collect();
    json!({ "rows": rows, "anchor": cfg.anchor_date })
}

/// The accounts in their own order, with today's balance and whether anything uses them.
fn holdings(cfg: &FinanceConfig, today: CivilDate) -> Value {
    let balances = balances_today(cfg, today);
    let rows: Vec<Value> = cfg
        .accounts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            json!({
                "id": a.id,
                "name": a.name,
                "balance": balances.as_ref().map(|b| b[i]),
                "free": cfg.accounts.len() > 1 && rules::account_usage(cfg, &a.id) == (0, 0),
            })
        })
        .collect();
    json!({ "rows": rows, "anchor": cfg.anchor_date })
}

/// A name for a new or renamed account that no other account has.
fn new_name(cfg: &FinanceConfig, name: &str, own_id: Option<&String>) -> Result<String, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Enter a name.".to_string());
    }
    let taken = |a: &AccountInfo| Some(&a.id) != own_id && a.name.trim().eq_ignore_ascii_case(&name);
    if cfg.accounts.iter().any(taken) {
        return Err(format!("You already have an account called {name}."));
    }
    Ok(name)
}

/// An id for a new account, made from its name the way the desktop does.
fn account_id(existing: &[AccountInfo], name: &str) -> String {
    let mut base: String = name.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    if base.is_empty() {
        base = "account".to_string();
    }
    let free = |id: &String| !existing.iter().any(|a| a.id == *id);
    std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}{n}"))).find(free).unwrap_or(base)
}

// ─── Repeating bills and income ───

/// The lists of repeating rules in the data file, bills first, in the desktop's order.
const KINDS: [&str; 10] = [
    "fixed_payments",
    "yearly_payments",
    "semiannual_payments",
    "quarterly_payments",
    "biweekly_payments",
    "monthly_incomes",
    "semimonthly_incomes",
    "weekly_incomes",
    "social_security_incomes",
    "biweekly_incomes",
];

/// What to do with one of those lists.
trait Work {
    type Out;
    fn on<T>(self, list: &mut Vec<T>) -> Result<Self::Out, String>
    where
        T: Clone + PartialEq + Serialize + serde::de::DeserializeOwned;
}

/// Does `work` on the list called `kind`.
fn with_list<W: Work>(cfg: &mut FinanceConfig, kind: &str, work: W) -> Result<W::Out, String> {
    match kind {
        "fixed_payments" => work.on(&mut cfg.fixed_payments),
        "yearly_payments" => work.on(&mut cfg.yearly_payments),
        "semiannual_payments" => work.on(&mut cfg.semiannual_payments),
        "quarterly_payments" => work.on(&mut cfg.quarterly_payments),
        "biweekly_payments" => work.on(&mut cfg.biweekly_payments),
        "monthly_incomes" => work.on(&mut cfg.monthly_incomes),
        "semimonthly_incomes" => work.on(&mut cfg.semimonthly_incomes),
        "weekly_incomes" => work.on(&mut cfg.weekly_incomes),
        "social_security_incomes" => work.on(&mut cfg.social_security_incomes),
        "biweekly_incomes" => work.on(&mut cfg.biweekly_incomes),
        other => Err(format!("Unknown kind of rule: {other}")),
    }
}

/// Replaces `old` with `new` (none: deletes it, two: splits it). Without `old`, adds `new` at
/// the end, where the newest are. False when `old` isn't in the list any more.
struct Replace<'a> {
    old: Option<&'a Value>,
    new: &'a [Value],
}

impl Work for Replace<'_> {
    type Out = bool;
    fn on<T>(self, list: &mut Vec<T>) -> Result<bool, String>
    where
        T: Clone + PartialEq + Serialize + serde::de::DeserializeOwned,
    {
        let typed = |v: &Value| serde_json::from_value::<T>(v.clone()).map_err(|e| format!("Bad rule: {e}"));
        let mut new = self.new.iter().map(typed).collect::<Result<Vec<T>, String>>()?.into_iter();
        if let Some(old) = self.old {
            let old = typed(old)?;
            let Some(at) = list.iter().rposition(|r| *r == old) else {
                return Ok(false);
            };
            match new.next() {
                Some(first) => list[at] = first,
                None => {
                    list.remove(at);
                }
            }
        }
        list.extend(new);
        Ok(true)
    }
}

struct AsValues;
impl Work for AsValues {
    type Out = Vec<Value>;
    fn on<T>(self, list: &mut Vec<T>) -> Result<Vec<Value>, String>
    where
        T: Clone + PartialEq + Serialize + serde::de::DeserializeOwned,
    {
        list.iter().map(|r| serde_json::to_value(r).map_err(|e| e.to_string())).collect()
    }
}

/// A date field that may be empty.
fn optional_date(rule: &Value, field: &str, what: &str) -> Result<Option<CivilDate>, String> {
    match rule[field].as_str().map(str::trim) {
        None | Some("") => Ok(None),
        Some(d) => CivilDate::parse_ymd(d).map(Some).map_err(|_| format!("The {what} date isn't valid.")),
    }
}

/// What is wrong with a repeating rule, if anything.
fn check_rule(cfg: &FinanceConfig, rule: &Value) -> Result<(), String> {
    let amount = rule["amount"].as_i64().unwrap_or(0);
    if amount <= 0 {
        return Err("Enter an amount.".to_string());
    }
    if amount > 99_999_999_999 {
        return Err("That amount is too large.".to_string());
    }
    if rule["name"].as_str().is_none_or(|n| n.trim().is_empty()) {
        return Err("Enter a name.".to_string());
    }
    let account = rule["account_id"].as_str().unwrap_or("");
    if !cfg.accounts.iter().any(|a| a.id == account) {
        return Err("That account isn't in your data any more.".to_string());
    }
    for field in ["day_of_month", "day_of_month_a", "day_of_month_b", "day", "birth_day", "payment_day_override"] {
        let v = &rule[field];
        if !v.is_null() && !v.as_u64().is_some_and(|d| (1..=31).contains(&d)) {
            return Err("The day must be from 1 to 31.".to_string());
        }
    }
    for field in ["month", "start_month"] {
        let v = &rule[field];
        if !v.is_null() && !v.as_u64().is_some_and(|m| (1..=12).contains(&m)) {
            return Err("Choose a month.".to_string());
        }
    }
    if let Some(start) = rule["start_date"].as_str() {
        CivilDate::parse_ymd(start).map_err(|_| "Choose the first date.".to_string())?;
    }
    let from = optional_date(rule, "from_date", "From")?;
    let to = optional_date(rule, "to_date", "To")?;
    if let (Some(f), Some(t)) = (from, to) {
        if f > t {
            return Err("The To date is before the From date.".to_string());
        }
    }
    Ok(())
}

/// A file with only this rule in it, to see when it falls and what its transactions are called.
fn only(cfg: &FinanceConfig, kind: &str, rule: &Value) -> Result<FinanceConfig, String> {
    serde_json::from_value(json!({ "accounts": cfg.accounts, kind: [rule] })).map_err(|e| format!("Bad rule: {e}"))
}

/// The clear key of the one transaction on `date` in a file made by `only`.
fn only_key(alone: &FinanceConfig, date: CivilDate) -> Option<String> {
    keyed_items_on_date_lenient(alone, date).0.into_iter().next().map(|(_, key)| key)
}

fn change_rule(
    cfg: &mut FinanceConfig,
    today: CivilDate,
    kind: &str,
    old: Option<&Value>,
    item: Option<&Value>,
    keep_past: bool,
) -> Result<bool, String> {
    let mut new = Vec::new();
    if keep_past {
        if let Some(old) = old {
            let mut ended = old.clone();
            let last = optional_date(old, "to_date", "To")?.map_or(today, |t| t.min(today));
            ended["to_date"] = json!(last.fmt_ymd());
            new.push(ended);
        }
    }
    if let Some(item) = item {
        let mut item = item.clone();
        item["name"] = json!(item["name"].as_str().unwrap_or("").trim());
        for field in ["from_date", "to_date"] {
            if item[field].as_str().is_some_and(|d| d.trim().is_empty()) {
                item[field] = Value::Null;
            }
        }
        if keep_past {
            let tomorrow = today.add_days(1);
            let from = optional_date(&item, "from_date", "From")?.map_or(tomorrow, |f| f.max(tomorrow));
            item["from_date"] = json!(from.fmt_ymd());
        }
        check_rule(cfg, &item)?;
        new.push(item);
    }

    // The days on which this rule's transaction is marked cleared. Its marks hold the name,
    // amount and account, so without this a change would leave past paychecks unmarked, and
    // they would go back to waiting and drop out of the balances.
    let mut cleared = Vec::new();
    if let Some(old) = old {
        let alone = only(cfg, kind, old)?;
        let mut days: Vec<CivilDate> = cfg
            .cleared_transactions
            .iter()
            .filter_map(|k| CivilDate::parse_ymd(k.split('|').next()?).ok())
            .collect();
        days.sort();
        days.dedup();
        for day in days {
            let Some(key) = only_key(&alone, day) else { continue };
            let same = keyed_items_on_date_lenient(cfg, day).0.iter().filter(|(_, k)| is_one(k, &key)).count();
            let marked = count(cfg, &key);
            if marked > 0 && marked >= same {
                cleared.push((day, key));
            }
        }
    }

    if !with_list(cfg, kind, Replace { old, new: &new })? {
        return Ok(false);
    }

    let alone = new.iter().map(|r| only(cfg, kind, r)).collect::<Result<Vec<_>, String>>()?;
    // When the day moved, the mark goes to the new date in the same month (the same week or two,
    // for weekly and biweekly rules), but a past one never to a date that hasn't come yet. The
    // same as the desktop's marks.rs.
    let (reach, by_month) = match kind {
        "weekly_incomes" => (3, false),
        "biweekly_incomes" | "biweekly_payments" => (6, false),
        _ => (30, true),
    };
    let cleared: Vec<(CivilDate, Option<CivilDate>)> =
        cleared.into_iter().map(|(day, key)| (day, take(cfg, &key))).collect();
    let mut used = Vec::new();
    for (day, early) in cleared {
        let found = (0..=reach)
            .flat_map(|n| [day.add_days(n), day.add_days(-n)])
            .filter(|d| !by_month || (d.year, d.month) == (day.year, day.month))
            .filter(|d| !used.contains(d) && (day > today || *d <= today))
            .find_map(|d| alone.iter().find_map(|a| only_key(a, d)).map(|k| (d, k)));
        if let Some((d, key)) = found {
            used.push(d);
            put(cfg, &key, early);
        }
    }
    Ok(true)
}

/// Each account's balance at the end of today, or None when a bad date is in the way.
fn balances_today(cfg: &FinanceConfig, today: CivilDate) -> Option<Vec<Cents>> {
    let start = match &cfg.anchor_date {
        Some(s) => CivilDate::parse_ymd(s).unwrap_or(today),
        None => today,
    };
    let days = today.to_days() - start.to_days();
    if days < 0 {
        return Some(cfg.accounts.iter().map(|a| a.starting_balance).collect());
    }
    project_total_balances(cfg, today, start, days).ok()?.pop().map(|r| r.account_balances)
}

/// What the changes would do to today's balances, for the accounts where they do something.
fn preview(req: &Request, cfg: FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let before = balances_today(&cfg, today);
    let names: Vec<String> = cfg.accounts.iter().map(|a| a.name.clone()).collect();
    let new = change(req, cfg, today)?;
    let after = balances_today(&read(new["text"].as_str().unwrap_or(""))?, today);
    let mut rows = Vec::new();
    if let (Some(before), Some(after)) = (before, after) {
        for (name, (b, a)) in names.iter().zip(before.into_iter().zip(after)) {
            if a != b {
                rows.push(json!({ "account": name, "now": b, "then": a }));
            }
        }
    }
    Ok(json!(rows))
}

/// Every repeating bill and income: the ones that still go on first, newest first in each kind.
fn rule_list(req: &Request, cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let search = req.search.as_deref().unwrap_or("");
    let mut cfg = cfg.clone();
    let mut rows = Vec::new();
    for kind in KINDS {
        let mut part = Vec::new();
        for rule in with_list(&mut cfg, kind, AsValues)?.into_iter().rev() {
            let account = rule["account_id"].as_str().unwrap_or("").to_string();
            if req.account.as_ref().is_some_and(|id| *id != account)
                || !matches(rule["name"].as_str().unwrap_or(""), search)
            {
                continue;
            }
            let alone = only(&cfg, kind, &rule)?;
            let problem = rules::config_warnings(&alone).first().map(|w| w.problem.clone());
            // A yearly bill can be up to a year away, and skipped dates push it further.
            let next = (0..=800).map(|n| today.add_days(n)).find(|d| only_key(&alone, *d).is_some());
            let ended = optional_date(&rule, "to_date", "To").ok().flatten().is_some_and(|t| t < today);
            part.push(json!({
                "kind": kind,
                "item": rule,
                "account": account_name(&cfg, &account),
                "next": next.map(|d| d.fmt_ymd()),
                "ended": ended,
                "problem": problem,
            }));
        }
        rows.extend(part);
    }
    rows.sort_by_key(|r| r["ended"] == true);
    Ok(json!(rows))
}

/// The one-offs, newest first like the desktop's Agenda.
fn one_offs(req: &Request, cfg: &FinanceConfig) -> Value {
    let search = req.search.as_deref().unwrap_or("");
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut rows = Vec::new();
    for item in &cfg.one_off_items {
        let key = key_of(cfg, item).map(|k| {
            let n = seen.entry(k.clone()).or_insert(0);
            *n += 1;
            nth_key(&k, *n - 1)
        });
        if req.account.as_ref().is_some_and(|id| *id != item.account_id)
            || !(matches(&item.name, search)
                || item.parts.iter().any(|p| matches(&format!("{} {}", item.name, p.name), search)))
        {
            continue;
        }
        rows.push(json!({
            "item": item,
            "split": rules::split_note(item.amount, &item.parts),
            "account": account_name(cfg, &item.account_id),
            "cleared": key.is_some_and(|k| cfg.cleared_transactions.contains(&k)),
            "date": CivilDate::parse_ymd(&item.date).ok().map(|d| d.fmt_ymd()),
        }));
    }
    rows.reverse();
    json!({ "rows": rows, "anchor": cfg.anchor_date })
}

fn balances(req: &Request, cfg: &FinanceConfig, today: CivilDate) -> Result<Value, String> {
    let start = match &cfg.anchor_date {
        Some(s) => CivilDate::parse_ymd(s).unwrap_or(today),
        None => today,
    };
    let ahead = req.days.unwrap_or(cfg.days_ahead).clamp(1, rules::DAYS_AHEAD_MAX);
    // Always `ahead` days past today, however long ago the Anchor Date is.
    let days = (today.to_days() - start.to_days()).max(0) + ahead;

    let ends: Vec<(CivilDate, Cents)> = match &req.account {
        Some(id) => {
            let acc = cfg
                .accounts
                .iter()
                .find(|a| a.id == *id)
                .ok_or("That account isn't in the data file.")?;
            project_account_balances(cfg, acc, today, start, days)?
                .into_iter()
                .map(|r| (r.date, r.ending_balance))
                .collect()
        }
        None => project_total_balances(cfg, today, start, days)?
            .into_iter()
            .map(|r| (r.date, r.total_balance))
            .collect(),
    };

    let exists = |id: &str| cfg.accounts.iter().any(|a| a.id == id);
    let mut rows = Vec::with_capacity(ends.len());
    for (date, balance) in &ends {
        let mut items = Vec::new();
        for acc in &cfg.accounts {
            if req.account.as_ref().is_none_or(|id| *id == acc.id) {
                items.extend(account_items(cfg, acc, *date, today, req.account.is_none())?);
            }
        }
        for t in transfers_on_date(cfg, *date) {
            if !exists(&t.from_account) || !exists(&t.to_account) {
                continue;
            }
            let (from, to) =
                (account_name(cfg, &t.from_account), account_name(cfg, &t.to_account));
            let note = rules::transfer_early_note(t, *date);
            let mut add = |name: String, amount: Cents, neutral: bool| {
                items.push(Item { name, amount, waiting: false, neutral })
            };
            match &req.account {
                None => add(format!("Transfer {from} to {to}{note}"), t.amount, true),
                Some(id) => {
                    if t.from_account == *id {
                        add(format!("Transfer to {to}{note}"), -t.amount, false);
                    }
                    if t.to_account == *id {
                        add(format!("Transfer from {from}{note}"), t.amount, false);
                    }
                }
            }
        }
        rows.push(Day { date: date.fmt_ymd(), today: *date == today, balance: *balance, items });
    }

    // From today to the end of this month, as on the desktop.
    let account = req.account.as_ref().and_then(|id| cfg.accounts.iter().find(|a| a.id == *id));
    let show = |(balance, d): (Cents, CivilDate)| {
        json!({ "balance": balance, "date": d.fmt_ymd(), "low": balance < cfg.low_balance_threshold })
    };
    let lowest = finance_cal::ledger::lowest_this_month(cfg, account, today)?.map(show);
    // The balance on the last day of next month, as on the desktop.
    let next_month = finance_cal::ledger::last_next_month(cfg, account, today)?.map(show);
    // The same switch as the desktop's, in Settings.
    let bills = if cfg.bill_banner_enabled {
        finance_cal::reminders::due_bills(cfg, today)
    } else {
        Vec::new()
    };
    Ok(json!({
        "days_ahead": ahead,
        "threshold": cfg.low_balance_threshold,
        "lowest": lowest,
        "next_month": next_month,
        "banner": cfg.bill_banner_enabled,
        "new_year": new_year(cfg, today),
        "reminder": (!bills.is_empty())
            .then(|| finance_cal::reminders::summary_line(&bills, today)),
        "bills": bills.iter().map(|b| &b.key).collect::<Vec<_>>(),
        "warnings": rules::config_warnings(cfg).iter().map(|w| w.to_string()).collect::<Vec<_>>(),
        "rows": rows,
    }))
}

/// One request, one answer: `{"ok":true,"result":...}` or `{"ok":false,"error":"..."}`.
pub fn run(request: &str) -> String {
    match answer(request) {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(error) => json!({"ok": false, "error": error}),
    }
    .to_string()
}

// ─── What the page calls ───
// The page asks for room with `buffer`, writes its request there, and calls `engine`, which
// returns where the answer is: its length in 4 bytes, then the text. `release` gives back
// the room of an answer.

#[unsafe(no_mangle)]
pub extern "C" fn buffer(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` and `len` must be those of one `buffer` call, and are used up by this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine(ptr: *mut u8, len: usize) -> *mut u8 {
    // SAFETY: promised by the caller, above.
    let request = unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) };
    let text = run(&String::from_utf8_lossy(&request));
    let mut out = Vec::with_capacity(text.len() + 4);
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    Box::into_raw(out.into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` must come from `engine`, and is used up by this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn release(ptr: *mut u8) {
    // SAFETY: promised by the caller; the first 4 bytes are the length `engine` wrote.
    unsafe {
        let len = u32::from_le_bytes(*(ptr as *const [u8; 4])) as usize + 4;
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str, amount: Cents, date: &str) -> OneOffItem {
        OneOffItem { account_id: "main".into(), name: name.into(), amount, date: date.into(), parts: Vec::new() }
    }

    /// A file with these one-offs, the ones marked true cleared.
    fn file(items: &[(OneOffItem, bool)]) -> String {
        let mut cfg = FinanceConfig { one_off_items: items.iter().map(|i| i.0.clone()).collect(), ..Default::default() };
        cfg.ensure_accounts();
        let mut seen: Vec<String> = Vec::new();
        for (item, cleared) in items {
            let key = key_of(&cfg, item).unwrap();
            let n = seen.iter().filter(|k| **k == key).count();
            if *cleared { cfg.cleared_transactions.push(nth_key(&key, n)); }
            seen.push(key);
        }
        serde_json::to_string(&cfg).unwrap()
    }

    fn ask(op: &str, text: &str, changes: Value) -> Value {
        serde_json::from_str(&run(&json!({"op": op, "text": text, "today": "2026-12-15", "changes": changes}).to_string())).unwrap()
    }

    /// (name, cents, cleared), oldest first.
    fn after(text: &str, changes: Value) -> Vec<(String, i64, bool)> {
        let new = ask("change", text, changes);
        assert_eq!(new["ok"], true, "{new}");
        let text = new["result"]["text"].as_str().unwrap().to_string();
        let mut rows: Vec<_> = ask("oneoffs", &text, json!([]))["result"]["rows"].as_array().unwrap().iter()
            .map(|r| (r["item"]["name"].as_str().unwrap().to_string(), r["item"]["amount"].as_i64().unwrap(), r["cleared"].as_bool().unwrap()))
            .collect();
        rows.reverse();
        rows
    }

    fn row(name: &str, amount: i64, cleared: bool) -> (String, i64, bool) { (name.into(), amount, cleared) }

    #[test]
    fn keys_are_the_ones_the_desktop_uses() {
        let mut cfg = FinanceConfig::default();
        cfg.ensure_accounts();
        for item in [one("Gift", 500, "2026-12-5"), one("Tires", -9000, "2026-12-20")] {
            cfg.one_off_items = vec![item.clone(), item.clone()];
            let d = CivilDate::parse_ymd(&item.date).unwrap();
            let want: Vec<String> = keyed_items_on_date_lenient(&cfg, d).0.into_iter().map(|(_, k)| k).filter(|k| k.contains("[One-Off")).collect();
            let key = key_of(&cfg, &item).unwrap();
            assert_eq!(want, [nth_key(&key, 0), nth_key(&key, 1)]);
        }
    }

    #[test]
    fn an_edit_keeps_its_place_and_its_mark() {
        let (a, b, c) = (one("A", -100, "2026-12-10"), one("B", 200, "2026-12-11"), one("C", -300, "2026-12-12"));
        let text = file(&[(a, false), (b.clone(), true), (c, true)]);
        let new = one("B fixed", 250, "2026-12-13");
        assert_eq!(after(&text, json!([{"do": "edit", "old": b, "item": new}])), [row("A", -100, false), row("B fixed", 250, true), row("C", -300, true)]);
    }

    #[test]
    fn identical_ones_keep_the_right_number_of_marks() {
        let x = one("Gas", -4000, "2026-12-10");
        let text = file(&[(x.clone(), true), (x.clone(), false), (x.clone(), false)]);
        assert_eq!(after(&text, json!([{"do": "delete", "old": x}])), [row("Gas", -4000, true), row("Gas", -4000, false)]);
        let text = file(&[(x.clone(), true), (x.clone(), true)]);
        assert_eq!(after(&text, json!([{"do": "delete", "old": x}])), [row("Gas", -4000, true)]);
        // Editing one into a copy of another that is cleared.
        let y = one("Oil", -1, "2026-12-01");
        let text = file(&[(x.clone(), true), (y.clone(), false)]);
        assert_eq!(after(&text, json!([{"do": "edit", "old": y, "item": x}])), [row("Gas", -4000, true), row("Gas", -4000, false)]);
    }

    #[test]
    fn deleting_takes_the_mark_too_and_a_new_copy_starts_uncleared() {
        let x = one("Check", 7000, "2026-12-14");
        let text = file(&[(x.clone(), true)]);
        let got = after(&text, json!([{"do": "delete", "old": x}, {"do": "add", "item": x}]));
        assert_eq!(got, [row("Check", 7000, false)]);
        // The desktop leaves the mark behind when it deletes one.
        let mut v: Value = serde_json::from_str(&text).unwrap();
        v["one_off_items"] = json!([]);
        assert_eq!(after(&v.to_string(), json!([{"do": "add", "item": x}])), [row("Check", 7000, false)]);
    }

    #[test]
    fn bad_entries_are_refused_and_missing_ones_counted() {
        let x = one("X", 100, "2026-12-14");
        let text = file(&[(x.clone(), false)]);
        for (item, want) in [
            (one("Z", 0, "2026-12-14"), "Enter an amount."),
            (one("Z", 5, "2026-02-30"), "Choose a date."),
            (OneOffItem { account_id: "gone".into(), ..x.clone() }, "That account isn't in your data any more."),
        ] {
            assert_eq!(ask("change", &text, json!([{"do": "add", "item": item}]))["error"], want);
        }
        let got = ask("change", &text, json!([{"do": "delete", "old": one("Y", 1, "2026-12-14")}, {"do": "edit", "old": one("Y", 1, "2026-12-14"), "item": x}]));
        assert_eq!(got["result"]["missing"], 2);
        assert_eq!(after(&text, json!([{"do": "add", "item": one("  ", -5, "2026-12-14")}]))[1].0, "Withdrawal");
    }

    fn bill(name: &str, amount: i64, day: u32) -> Value {
        json!({"account_id": "main", "name": name, "amount": amount, "day_of_month": day, "from_date": null, "to_date": null, "skip_dates": []})
    }
    fn pay(name: &str, amount: i64, day: u32) -> Value {
        json!({"account_id": "main", "name": name, "amount": amount, "day_of_month": day, "from_date": null, "to_date": null})
    }

    /// $1,000 in Main from Nov 1, deposits waiting until cleared. Today is Dec 15.
    fn home(bills: Value, pays: Value, cleared: &[&str]) -> String {
        json!({"version": 2, "anchor_date": "2026-11-01", "deposits_wait_since": "2026-11-01",
            "accounts": [{"id": "main", "name": "Main", "starting_balance": 100_000}, {"id": "save", "name": "Savings", "starting_balance": 0}],
            "fixed_payments": bills, "monthly_incomes": pays, "cleared_transactions": cleared}).to_string()
    }
    fn changed(text: &str, change: Value) -> Value {
        let got = ask("change", text, json!([change]));
        assert_eq!(got["ok"], true, "{got}");
        assert_eq!(got["result"]["missing"], 0);
        serde_json::from_str(got["result"]["text"].as_str().unwrap()).unwrap()
    }
    fn main_today(v: &Value) -> i64 {
        balances_today(&read(&v.to_string()).unwrap(), CivilDate::parse_ymd("2026-12-15").unwrap()).unwrap()[0]
    }

    #[test]
    fn changing_a_bill_can_keep_the_past() {
        let text = home(json!([bill("Electric", 10_000, 10)]), json!([]), &[]);
        let (old, new) = (bill("Electric", 10_000, 10), bill("Electric", 15_000, 10));
        assert_eq!(main_today(&serde_json::from_str(&text).unwrap()), 80_000, "two bills so far");
        // Everywhere: the two past ones change as well.
        let v = changed(&text, json!({"do": "rule", "kind": "fixed_payments", "old": old, "item": new}));
        assert_eq!(main_today(&v), 70_000);
        assert_eq!(ask("preview", &text, json!([{"do": "rule", "kind": "fixed_payments", "old": old, "item": new}]))["result"], json!([{"account": "Main", "now": 80_000, "then": 70_000}]));
        // From tomorrow on.
        let keep = json!({"do": "rule", "kind": "fixed_payments", "old": old, "item": new, "keep_past": true});
        let v = changed(&text, keep.clone());
        assert_eq!(main_today(&v), 80_000);
        assert_eq!(ask("preview", &text, json!([keep]))["result"], json!([]));
        assert_eq!(v["fixed_payments"][0]["to_date"], "2026-12-15");
        assert_eq!((&v["fixed_payments"][1]["from_date"], &v["fixed_payments"][1]["amount"]), (&json!("2026-12-16"), &json!(15_000)));
        // January: 80,000 less one new bill.
        let cfg = read(&v.to_string()).unwrap();
        let start = CivilDate::parse_ymd("2026-11-01").unwrap();
        let rows = project_total_balances(&cfg, CivilDate::parse_ymd("2026-12-15").unwrap(), start, 70).unwrap();
        assert_eq!(rows[70].account_balances[0], 65_000);
    }

    #[test]
    fn past_paychecks_stay_cleared_when_a_paycheck_is_edited() {
        let marks = ["2026-11-03|main|[Monthly Income] Pension|200000", "2026-12-03|main|[Monthly Income] Pension|200000"];
        let text = home(json!([]), json!([pay("Pension", 200_000, 3)]), &marks);
        assert_eq!(main_today(&serde_json::from_str(&text).unwrap()), 500_000);
        let edit = |item: Value, keep: bool| changed(&text, json!({"do": "rule", "kind": "monthly_incomes", "old": pay("Pension", 200_000, 3), "item": item, "keep_past": keep}));
        // A new name: nothing goes back to waiting.
        let v = edit(pay("My pension", 200_000, 3), false);
        assert_eq!(main_today(&v), 500_000);
        assert_eq!(v["cleared_transactions"], json!(["2026-11-03|main|[Monthly Income] My pension|200000", "2026-12-03|main|[Monthly Income] My pension|200000"]));
        // A new day: the marks move with it.
        let v = edit(pay("Pension", 200_000, 5), false);
        assert_eq!(main_today(&v), 500_000);
        assert_eq!(v["cleared_transactions"][1], "2026-12-05|main|[Monthly Income] Pension|200000");
        // A new amount from tomorrow on: the past is untouched.
        let v = edit(pay("Pension", 210_000, 3), true);
        assert_eq!(main_today(&v), 500_000);
        assert_eq!(v["cleared_transactions"], json!(marks));
        // Moved to a day that hasn't come yet this month: December's isn't called received.
        let v = edit(pay("Pension", 200_000, 17), false);
        assert_eq!(v["cleared_transactions"], json!(["2026-11-17|main|[Monthly Income] Pension|200000"]));
        // Far enough that another month's date is nearer: it still stays in its own month.
        let v = edit(pay("Pension", 200_000, 20), false);
        assert_eq!(v["cleared_transactions"], json!(["2026-11-20|main|[Monthly Income] Pension|200000"]));
    }

    #[test]
    fn deleting_and_stopping_a_bill() {
        let text = home(json!([bill("Gym", 5_000, 1), bill("Rent", 50_000, 2)]), json!([]), &["2026-12-01|main|[Fixed Payment] Gym|-5000"]);
        let gone = json!({"do": "rule", "kind": "fixed_payments", "old": bill("Gym", 5_000, 1), "item": null});
        let v = changed(&text, gone.clone());
        assert_eq!((v["fixed_payments"].as_array().unwrap().len(), v["cleared_transactions"].clone()), (1, json!([])));
        let mut stop = gone;
        stop["keep_past"] = json!(true);
        let v = changed(&text, stop);
        assert_eq!(v["fixed_payments"][0]["to_date"], "2026-12-15");
        assert_eq!(v["cleared_transactions"].as_array().unwrap().len(), 1);
        assert_eq!(main_today(&v), main_today(&serde_json::from_str(&text).unwrap()));
    }

    #[test]
    fn every_kind_can_be_added_edited_and_deleted_and_shows_its_next_date() {
        let text = home(json!([]), json!([]), &[]);
        let base = |more: Value| { let mut v = json!({"account_id": "main", "name": "Thing", "amount": 1_000, "from_date": null, "to_date": null}); for (k, x) in more.as_object().unwrap() { v[k] = x.clone(); } v };
        for (kind, more, next) in [
            ("fixed_payments", json!({"day_of_month": 31, "skip_dates": ["2026-12-31"]}), "2027-01-31"),
            ("yearly_payments", json!({"month": 3, "day": 5}), "2027-03-05"),
            ("semiannual_payments", json!({"start_month": 2, "day": 5}), "2027-02-05"),
            ("quarterly_payments", json!({"start_month": 12, "day": 14}), "2027-03-14"),
            ("biweekly_payments", json!({"start_date": "2026-12-04"}), "2026-12-18"),
            ("monthly_incomes", json!({"day_of_month": 15}), "2026-12-15"),
            ("semimonthly_incomes", json!({"day_of_month_a": 1, "day_of_month_b": 16}), "2026-12-16"),
            ("weekly_incomes", json!({"start_date": "2026-12-11"}), "2026-12-18"),
            ("social_security_incomes", json!({"birth_day": 12, "payment_day_override": null}), "2026-12-16"),
            ("biweekly_incomes", json!({"start_date": "2026-12-11"}), "2026-12-25"),
        ] {
            let item = base(more);
            let v = changed(&text, json!({"do": "rule", "kind": kind, "old": null, "item": item}));
            assert_eq!(v[kind], json!([item]), "{kind} is saved as given");
            let rows = ask("rules", &v.to_string(), json!([]))["result"].clone();
            assert_eq!((&rows[0]["kind"], &rows[0]["next"], &rows[0]["item"]), (&json!(kind), &json!(next), &item));
            let mut other = item.clone();
            other["amount"] = json!(2_000);
            other["account_id"] = json!("save");
            let w = changed(&v.to_string(), json!({"do": "rule", "kind": kind, "old": item, "item": other}));
            assert_eq!(w[kind], json!([other]));
            let w = changed(&w.to_string(), json!({"do": "rule", "kind": kind, "old": other, "item": null}));
            assert_eq!(w[kind], json!([]));
        }
    }

    #[test]
    fn bad_rules_are_refused() {
        let text = home(json!([]), json!([]), &[]);
        for (field, value, want) in [
            ("amount", json!(0), "Enter an amount."),
            ("name", json!("  "), "Enter a name."),
            ("day_of_month", json!(32), "The day must be from 1 to 31."),
            ("account_id", json!("gone"), "That account isn't in your data any more."),
            ("from_date", json!("2026-13-01"), "The From date isn't valid."),
        ] {
            let mut item = bill("Rent", 100, 1);
            item[field] = value;
            assert_eq!(ask("change", &text, json!([{"do": "rule", "kind": "fixed_payments", "old": null, "item": item}]))["error"], want);
        }
        let mut item = bill("Rent", 100, 1);
        item["from_date"] = json!("2027-02-01");
        item["to_date"] = json!("2027-01-01");
        assert_eq!(ask("change", &text, json!([{"do": "rule", "kind": "fixed_payments", "old": null, "item": item}]))["error"], "The To date is before the From date.");
        let gone = ask("change", &text, json!([{"do": "rule", "kind": "fixed_payments", "old": bill("X", 1, 1), "item": bill("Y", 1, 1)}]));
        assert_eq!(gone["result"]["missing"], 1);
    }

    fn act(text: &str, change: Value) -> Result<Value, String> {
        let got = ask("change", text, json!([change]));
        match got["error"].as_str() {
            Some(e) => Err(e.to_string()),
            None => Ok(got["result"].clone()),
        }
    }
    fn file_of(got: &Value) -> Value {
        serde_json::from_str(got["text"].as_str().unwrap()).unwrap()
    }

    #[test]
    fn transfers_are_ticked_and_checked_with_the_bank() {
        let t = json!({"name": "Rainy day", "from_account": "main", "to_account": "save", "amount": 2500, "date": "2026-12-10"});
        let mut v: Value = serde_json::from_str(&home(json!([]), json!([]), &[])).unwrap();
        if v["accounts"].as_array().unwrap().iter().all(|a| a["id"] != "save") {
            v["accounts"].as_array_mut().unwrap().push(json!({"id": "save", "name": "Savings", "starting_balance": 0}));
        }
        v["transfers"] = json!([t]);
        let asks = |v: &Value, more: Value| {
            let mut q = json!({"op": "transactions", "text": v.to_string(), "today": "2026-12-15", "range": "all"});
            q.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            answer(&q.to_string()).unwrap()
        };
        let rows = asks(&v, json!({}))["rows"].clone();
        let names: Vec<&str> = rows.as_array().unwrap().iter().map(|r| r["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Transfer to Savings: Rainy day", "Transfer from Main: Rainy day"]);
        let start = asks(&v, json!({"op": "bank", "account": "main"}))["expected"].as_i64().unwrap();
        let v = file_of(&act(&v.to_string(), json!({"do": "mark", "key": rows[0]["key"], "on": true})).unwrap());
        let b = asks(&v, json!({"op": "bank", "account": "main", "bank": format!("{}", (start - 2500) / 100)}));
        println!("Transfer ticked: {b}");
        assert_eq!((b["expected"].as_i64().unwrap(), b["off"].as_i64(), b["left"].as_i64()), (start - 2500, Some(0), Some(0)));
        // Edited, it stays ticked. Deleted, its tick goes too.
        let mut new = t.clone();
        new["amount"] = json!(3000);
        let v = file_of(&act(&v.to_string(), json!({"do": "transfer", "old": v["transfers"][0], "item": new})).unwrap());
        assert_eq!(asks(&v, json!({"op": "bank", "account": "main"}))["expected"].as_i64().unwrap(), start - 3000);
        let v = file_of(&act(&v.to_string(), json!({"do": "transfer", "old": v["transfers"][0], "item": null})).unwrap());
        assert_eq!(v["cleared_transactions"], json!([]));
    }

    #[test]
    fn transfers_can_be_added_changed_and_deleted() {
        let text = home(json!([]), json!([]), &[]);
        let t = json!({"name": " Rainy day ", "from_account": "main", "to_account": "save", "amount": 25_000, "date": "2026-12-10"});
        let v = file_of(&act(&text, json!({"do": "transfer", "old": null, "item": t})).unwrap());
        let saved = v["transfers"][0].clone();
        assert_eq!(saved["name"], "Rainy day");
        let today = CivilDate::parse_ymd("2026-12-15").unwrap();
        let both = |v: &Value| balances_today(&read(&v.to_string()).unwrap(), today).unwrap();
        assert_eq!(both(&v), [75_000, 25_000], "out of one and into the other");
        let mut new = saved.clone();
        new["amount"] = json!(10_000);
        let w = file_of(&act(&v.to_string(), json!({"do": "transfer", "old": saved, "item": new})).unwrap());
        assert_eq!(both(&w), [90_000, 10_000]);
        let x = act(&w.to_string(), json!({"do": "transfer", "old": saved, "item": null})).unwrap();
        assert_eq!(x["missing"], 1, "it was changed since, so it isn't deleted");
        let x = file_of(&act(&w.to_string(), json!({"do": "transfer", "old": new, "item": null})).unwrap());
        assert_eq!(x["transfers"], json!([]));
        for (field, value, want) in [
            ("amount", json!(0), "Enter an amount."),
            ("date", json!("2026-02-30"), "Choose a date."),
            ("to_account", json!("main"), "From and To must be different accounts."),
            ("to_account", json!("gone"), "That account isn't in your data any more."),
        ] {
            let mut bad = t.clone();
            bad[field] = value;
            assert_eq!(act(&text, json!({"do": "transfer", "old": null, "item": bad})).unwrap_err(), want);
        }
    }

    #[test]
    fn accounts_can_be_added_renamed_and_removed_when_unused() {
        let text = home(json!([bill("Rent", 100, 1)]), json!([]), &[]);
        let v = file_of(&act(&text, json!({"do": "addaccount", "name": " Credit Card ", "starting_balance": -12_345})).unwrap());
        assert_eq!(v["accounts"][2], json!({"id": "creditcard", "name": "Credit Card", "starting_balance": -12_345}));
        let rows = ask("holdings", &v.to_string(), json!([]))["result"]["rows"].clone();
        assert_eq!((&rows[2]["balance"], &rows[2]["free"], &rows[0]["free"]), (&json!(-12_345), &json!(true), &json!(false)));
        assert!(act(&v.to_string(), json!({"do": "addaccount", "name": "credit card", "starting_balance": 0})).unwrap_err().contains("already have"));
        assert_eq!(act(&text, json!({"do": "addaccount", "name": " ", "starting_balance": 0})).unwrap_err(), "Enter a name.");
        // The same letters after a rename still get an id of their own.
        let v = file_of(&act(&v.to_string(), json!({"do": "renameaccount", "id": "creditcard", "old": "Credit Card", "name": "Visa"})).unwrap());
        let v = file_of(&act(&v.to_string(), json!({"do": "addaccount", "name": "Credit card", "starting_balance": 0})).unwrap());
        assert_eq!((&v["accounts"][2]["name"], &v["accounts"][3]["id"]), (&json!("Visa"), &json!("creditcard2")));
        assert_eq!(act(&v.to_string(), json!({"do": "renameaccount", "id": "main", "old": "Other", "name": "X"})).unwrap()["missing"], 1);
        assert!(act(&v.to_string(), json!({"do": "removeaccount", "id": "main"})).unwrap_err().contains("uses that account"));
        let w = file_of(&act(&v.to_string(), json!({"do": "removeaccount", "id": "creditcard"})).unwrap());
        assert_eq!(w["accounts"].as_array().unwrap().len(), 3);
        assert_eq!(w["fixed_payments"], v["fixed_payments"]);
    }

    #[test]
    fn a_backup_is_checked_and_brought_up_to_date_before_restoring() {
        // From before whole cents: money written as dollars.
        let old = r#"{"accounts":[{"id":"main","name":"Main","starting_balance":250.5}]}"#;
        let got = ask("backup", old, json!([]))["result"].clone();
        assert_eq!(got["accounts"][0], json!({"id": "main", "name": "Main", "balance": 25_050}));
        let again = ask("backup", got["text"].as_str().unwrap(), json!([]))["result"].clone();
        assert_eq!(got, again, "restoring it twice changes nothing more");
        for bad in ["{ not json", r#"{"appointments":[]}"#, r#"{"version":999,"accounts":[]}"#] {
            assert!(ask("backup", bad, json!([]))["error"].is_string(), "{bad}");
        }
    }

    #[test]
    fn the_calendar_lists_a_month_with_end_of_day_balances() {
        let text = home(json!([bill("Rent", 100, 5)]), json!([]), &[]);
        let t = json!({"name": "Rainy day", "from_account": "main", "to_account": "save", "amount": 25_000, "date": "2026-12-10"});
        let text = act(&text, json!({"do": "transfer", "old": null, "item": t})).unwrap()["text"].as_str().unwrap().to_string();
        let month = |account: Value, range: &str| -> Value {
            let req = json!({"op": "month", "text": text, "today": "2026-12-15", "account": account, "range": range});
            serde_json::from_str::<Value>(&run(&req.to_string())).unwrap()["result"].clone()
        };
        let all = month(Value::Null, "2026-12");
        assert_eq!(all["days"].as_array().unwrap().len(), 31);
        let tenth = &all["days"][9];
        assert_eq!((&tenth["items"][0]["account"], &tenth["items"][0]["amount"]), (&json!("Main to Savings"), &json!(25_000)));
        assert_eq!(tenth["ends"].as_array().unwrap().len(), 2, "both accounts end the day with a balance");
        assert_eq!(all["days"][10]["ends"], json!([]), "nothing happened, so no balance");
        let main = month(json!("main"), "2026-12");
        assert_eq!(main["days"][9]["items"][0]["amount"], -25_000, "out of the account chosen");
        assert_eq!(main["days"][9]["ends"].as_array().unwrap().len(), 1);
        assert_eq!(main["days"][4]["items"][0]["name"], "Rent");
        assert_eq!(month(Value::Null, "2028-02")["days"].as_array().unwrap().len(), 29, "a leap year");
        assert_eq!(month(Value::Null, "2040-01")["far"], true);
        assert_eq!(month(Value::Null, "2020-01")["days"][0]["ends"], json!([]), "none before the Anchor Date");
    }

    #[test]
    fn transactions_can_be_listed_for_a_month_or_for_dates() {
        let text = home(json!([bill("Rent", 100, 5)]), json!([]), &[]);
        let list = |range: &str| -> Value {
            let req = json!({"op": "transactions", "text": text, "today": "2026-12-15", "range": range, "days": 30});
            serde_json::from_str(&run(&req.to_string())).unwrap()
        };
        let dates = |range: &str| -> (Vec<String>, String, String) {
            let r = list(range)["result"].clone();
            let rows = r["rows"].as_array().unwrap().iter().map(|t| t["date"].as_str().unwrap().to_string()).collect();
            (rows, r["from"].as_str().unwrap().into(), r["to"].as_str().unwrap().into())
        };
        assert_eq!(dates("2028-02"), (vec!["2028-02-05".into()], "2028-02-01".into(), "2028-02-29".into()));
        assert_eq!(dates("2027-01-05..2027-02-05").0, ["2027-01-05", "2027-02-05"], "both ends count");
        assert_eq!(dates("2027-01-06..2027-02-04").0, [""; 0]);
        assert_eq!(dates("2026-12-10..").2, "2027-01-14", "a blank To goes as far as Days ahead");
        assert!(list("1900-01-01..2100-01-01")["error"].is_string());
    }

    #[test]
    fn a_search_finds_any_part_of_a_name() {
        for (search, found) in [("", true), ("insur", true), ("ANCE", true), ("ins car", true), (" car  ins ", true), ("car boat", false), ("cat", false)] {
            assert_eq!(matches("Car insurance", search), found, "{search:?}");
        }
    }

    #[test]
    fn settings_and_the_new_year_reminder() {
        let mut v: Value = serde_json::from_str(&home(json!([bill("Rent", 100, 5)]), json!([]), &[])).unwrap();
        v["reminder_dismissed_year"] = json!(2025);
        v["yearly_payments"] = json!([{"account_id": "main", "name": "Plates", "amount": 1, "month": 3, "day": 1, "from_date": "2027-01-01"}]);
        let text = v.to_string();
        let got = ask("balances", &text, json!([]))["result"].clone();
        assert_eq!(got["new_year"], json!({"year": 2026, "monthly": 1, "others": 1}));
        let w = file_of(&act(&text, json!({"do": "newyear", "year": 2026})).unwrap());
        assert!(ask("balances", &w.to_string(), json!([]))["result"]["new_year"].is_null());
        let w = file_of(&act(&w.to_string(), json!({"do": "newyear", "year": 2025})).unwrap());
        assert_eq!(w["reminder_dismissed_year"], 2026, "never back");

        let w = file_of(&act(&text, json!({"do": "settings", "warn_below": 25_000})).unwrap());
        assert_eq!((&w["low_balance_threshold"], &w["bill_banner_enabled"]), (&json!(25_000), &json!(true)));
        let w = file_of(&act(&w.to_string(), json!({"do": "settings", "banner": false})).unwrap());
        assert_eq!((&w["low_balance_threshold"], &w["bill_banner_enabled"]), (&json!(25_000), &json!(false)));
    }

    #[test]
    fn the_next_due_dates_of_a_bill_for_skipping() {
        let text = home(json!([]), json!([]), &[]);
        let due = |kind: &str, when: Value, range: Value| -> Value {
            let mut item = json!({"account_id": "main", "name": "Bill", "amount": 500, "from_date": null, "to_date": null, "skip_dates": ["2027-02-10"]});
            item.as_object_mut().unwrap().extend(when.as_object().unwrap().clone());
            let req = json!({"op": "due", "text": text, "today": "2026-12-15", "range": range, "changes": [{"do": "rule", "kind": kind, "old": null, "item": item, "keep_past": false}]});
            serde_json::from_str::<Value>(&run(&req.to_string())).unwrap()
        };
        let yearly = due("yearly_payments", json!({"month": 2, "day": 10}), json!("2027-02-11"));
        assert_eq!(yearly["result"], json!({"next": ["2027-02-10", "2028-02-10", "2029-02-10"], "due": false}), "skipped ones are listed too");
        let two = due("biweekly_payments", json!({"start_date": "2027-01-27"}), json!("2027-02-10"));
        assert_eq!((two["result"]["next"].as_array().unwrap().len(), &two["result"]["due"]), (6, &json!(true)));
        assert!(due("yearly_payments", json!({"month": 2, "day": 0}), Value::Null)["error"].is_string());
    }

    #[test]
    fn a_search_counts_matches_in_other_accounts() {
        let text = home(json!([bill("Rent", 100, 16), {"account_id": "save", "name": "Rent box", "amount": 5, "day_of_month": 17}]), json!([]), &[]);
        let req = json!({"op": "transactions", "text": text, "today": "2026-12-15", "range": "2026-12", "account": "main", "search": "rent"});
        let got = serde_json::from_str::<Value>(&run(&req.to_string())).unwrap()["result"].clone();
        assert_eq!((got["rows"].as_array().unwrap().len(), &got["elsewhere"]), (1, &json!(1)));
    }

    #[test]
    fn balances_tell_the_lowest_one_this_month() {
        let text = home(json!([bill("Rent", 30_000, 20)]), json!([pay("Pension", 200_000, 25)]), &[]);
        let look = |today: &str, account: Value, warn: i64| {
            let mut file: Value = serde_json::from_str(&text).unwrap();
            file["low_balance_threshold"] = json!(warn);
            // One day ahead only: the rest of the month still counts.
            let req = json!({"op": "balances", "text": file.to_string(), "today": today, "account": account, "days": 1});
            serde_json::from_str::<Value>(&run(&req.to_string())).unwrap()["result"]["lowest"].clone()
        };
        let main = look("2026-12-15", json!("main"), 0);
        println!("Main: {main}\nAll:  {}", look("2026-12-15", Value::Null, 0));
        assert_eq!((&main["date"], &main["low"]), (&json!("2026-12-20"), &json!(false)));
        let lowest = main["balance"].as_i64().unwrap();
        assert_eq!(look("2026-12-15", json!("main"), lowest)["low"], json!(false));
        assert_eq!(look("2026-12-15", json!("main"), lowest + 1)["low"], json!(true));
        assert_eq!(look("2026-12-15", Value::Null, 0)["date"], json!("2026-12-20"));
    }

    #[test]
    fn balances_tell_the_last_one_next_month() {
        let text = home(json!([bill("Rent", 30_000, 20)]), json!([pay("Pension", 200_000, 25)]), &[]);
        let look = |account: Value, days: i64, warn: i64| {
            let mut file: Value = serde_json::from_str(&text).unwrap();
            file["low_balance_threshold"] = json!(warn);
            let req = json!({"op": "balances", "text": file.to_string(), "today": "2026-12-15", "account": account, "days": days});
            serde_json::from_str::<Value>(&run(&req.to_string())).unwrap()["result"].clone()
        };
        for account in [json!("main"), Value::Null] {
            let got = look(account.clone(), 1, 0)["next_month"].clone();
            println!("{account}: {got}");
            assert_eq!((&got["date"], &got["low"]), (&json!("2027-01-31"), &json!(false)));
            // The same as that day's row in the list, once the list reaches that far.
            let rows = look(account.clone(), 60, 0)["rows"].clone();
            let row = rows.as_array().unwrap().iter().find(|r| r["date"] == "2027-01-31").unwrap().clone();
            assert_eq!(got["balance"], row["balance"]);
            let last = got["balance"].as_i64().unwrap();
            assert_eq!(look(account.clone(), 1, last)["next_month"]["low"], json!(false));
            assert_eq!(look(account, 1, last + 1)["next_month"]["low"], json!(true));
        }
    }

    #[test]
    fn a_tap_before_its_date_counts_it_from_today() {
        let text = home(json!([bill("Rent", 30_000, 20)]), json!([pay("Pension", 200_000, 18)]), &[]);
        let today = CivilDate::parse_ymd("2026-12-15").unwrap();
        let main = |v: &Value| balances_today(&read(&v.to_string()).unwrap(), today).unwrap()[0];
        let start = main(&serde_json::from_str(&text).unwrap());
        let (rent, pension) = ("2026-12-20|main|[Fixed Payment] Rent|-30000", "2026-12-18|main|[Monthly Income] Pension|200000");
        let v = file_of(&act(&text, json!({"do": "mark", "key": rent, "on": true})).unwrap());
        assert_eq!(main(&v), start - 30_000, "a bill");
        let v = file_of(&act(&v.to_string(), json!({"do": "mark", "key": pension, "on": true})).unwrap());
        assert_eq!(main(&v), start + 170_000, "and a deposit, the same way");
        assert_eq!(v["cleared_early"], json!({rent: "2026-12-15", pension: "2026-12-15"}));
        let list = |op: &str, range: &str| -> Value {
            let req = json!({"op": op, "text": v.to_string(), "today": "2026-12-15", "range": range, "account": "main"});
            serde_json::from_str::<Value>(&run(&req.to_string())).unwrap()["result"].clone()
        };
        let month = list("month", "2026-12");
        assert_eq!(month["days"][14]["items"].as_array().unwrap().len(), 2, "the Calendar has them today");
        assert_eq!((&month["days"][17]["items"], &month["days"][19]["items"]), (&json!([]), &json!([])));
        let rows = list("transactions", "2026-12")["rows"].clone();
        assert!(rows.as_array().unwrap().iter().any(|t| t["date"] == "2026-12-20" && t["early"] == "2026-12-15"), "{rows}");
        assert_eq!(list("transactions", "2026-12-15")["rows"].as_array().unwrap().len(), 2, "that day lists them too");

        // Editing the bill keeps the day.
        let old = v["fixed_payments"][0].clone();
        let mut new = old.clone();
        new["name"] = json!("House");
        new["day_of_month"] = json!(25);
        let w = file_of(&act(&v.to_string(), json!({"do": "rule", "kind": "fixed_payments", "old": old, "item": new, "keep_past": false})).unwrap());
        assert_eq!((main(&w), &w["cleared_early"]["2026-12-25|main|[Fixed Payment] House|-30000"]), (start + 170_000, &json!("2026-12-15")));
        // Both off again: the file is as it was.
        let v = file_of(&act(&v.to_string(), json!({"do": "mark", "key": rent, "on": false})).unwrap());
        let v = file_of(&act(&v.to_string(), json!({"do": "mark", "key": pension, "on": false})).unwrap());
        assert_eq!((main(&v), &v["cleared_early"]), (start, &Value::Null));
    }

    #[test]
    fn an_edited_one_off_keeps_the_day_it_was_cleared_early() {
        let item = |name: &str, date: &str| json!({"account_id": "main", "name": name, "amount": 5_000, "date": date});
        let text = home(json!([]), json!([]), &[]);
        let v = file_of(&act(&text, json!({"do": "add", "item": item("Refund", "2026-12-20")})).unwrap());
        let v = file_of(&act(&v.to_string(), json!({"do": "mark", "key": "2026-12-20|main|[One-Off Deposit] Refund|5000", "on": true})).unwrap());
        let w = file_of(&act(&v.to_string(), json!({"do": "edit", "old": item("Refund", "2026-12-20"), "item": item("Tax refund", "2026-12-22")})).unwrap());
        assert_eq!(w["cleared_early"], json!({"2026-12-22|main|[One-Off Deposit] Tax refund|5000": "2026-12-15"}));
        // To a date that isn't later: still cleared, on its own date.
        let w = file_of(&act(&v.to_string(), json!({"do": "edit", "old": item("Refund", "2026-12-20"), "item": item("Refund", "2026-12-14")})).unwrap());
        assert_eq!((w["cleared_early"].clone(), w["cleared_transactions"].as_array().unwrap().len()), (Value::Null, 1));
        let w = file_of(&act(&v.to_string(), json!({"do": "delete", "old": item("Refund", "2026-12-20")})).unwrap());
        assert_eq!((w["cleared_early"].clone(), w["cleared_transactions"].clone()), (Value::Null, json!([])));
    }

    /// Walmart -$100.00, with $62.10 of groceries and $25.40 of household things.
    fn walmart() -> OneOffItem {
        let part = |name: &str, amount| rules::SplitPart { name: name.into(), amount };
        OneOffItem { parts: vec![part("Groceries", 6_210), part("Household", 2_540)], ..one("Walmart", -10_000, "2026-12-14") }
    }

    fn parts(text: &str) -> Value {
        serde_json::from_str::<Value>(text).unwrap()["one_off_items"][0]["parts"].clone()
    }

    #[test]
    fn saving_on_the_phone_keeps_the_parts() {
        let w = walmart();
        let want = json!([{"name": "Groceries", "amount": 6210}, {"name": "Household", "amount": 2540}]);
        let text = file(&[(w.clone(), false), (one("Gas", -3_850, "2026-12-14"), false)]);
        let save = |change: Value| ask("change", &text, json!([change]))["result"]["text"].as_str().unwrap().to_string();
        let key = "2026-12-14|main|[One-Off Withdrawal] Walmart|-10000";
        for (what, change) in [
            ("ticking it", json!({"do": "mark", "key": key, "on": true})),
            ("deleting another", json!({"do": "delete", "old": one("Gas", -3_850, "2026-12-14")})),
            ("adding an account", json!({"do": "addaccount", "name": "X", "starting_balance": 0})),
            ("changing its date", json!({"do": "edit", "old": w, "item": OneOffItem { date: "2026-12-13".into(), ..walmart() }})),
        ] {
            assert_eq!(parts(&save(change)), want, "{what}");
            println!("{what:<18}: the parts are still there");
        }
        // Blank lines go, signs and spaces too, and taking every part out leaves an ordinary one-off.
        let messy = json!([{"name": " Toys ", "amount": -500}, {"name": " ", "amount": 0}]);
        let edit = |parts: Value| json!({"do": "edit", "old": w, "item": {"account_id": "main", "name": "Walmart", "amount": -10_000, "date": "2026-12-14", "parts": parts}});
        assert_eq!(parts(&save(edit(messy))), json!([{"name": "Toys", "amount": 500}]));
        assert_eq!(parts(&save(edit(json!([])))), Value::Null);
        let over = ask("change", &text, json!([edit(json!([{"name": "TV", "amount": 10_500}]))]));
        println!("Parts too big     : {}", over["error"]);
        assert_eq!(over["error"], "The parts are $5.00 more than the amount.");
    }

    #[test]
    fn changing_the_parts_keeps_the_tick() {
        let text = file(&[(walmart(), true)]);
        let new = OneOffItem { parts: walmart().parts[..1].to_vec(), ..walmart() };
        assert_eq!(after(&text, json!([{"do": "edit", "old": walmart(), "item": new}])), [row("Walmart", -10_000, true)]);
    }

    #[test]
    fn a_search_counts_only_the_matching_part() {
        let text = file(&[(walmart(), false), (one("Farm stand groceries", -2_000, "2026-12-14"), false)]);
        for (search, want) in [
            ("", vec![-10_000, -2_000]),
            ("groceries", vec![-6_210, -2_000]),
            ("house", vec![-2_540]),
            ("walmart", vec![-10_000]),
            ("walmart groceries", vec![-6_210]),
            ("groceries household", vec![]),
        ] {
            let r: Value = serde_json::from_str(&run(&json!({"op": "transactions", "text": text, "today": "2026-12-15", "search": search}).to_string())).unwrap();
            let got: Vec<i64> = r["result"]["rows"].as_array().unwrap().iter().filter(|r| r["date"] == "2026-12-14").map(|r| r["counted"].as_i64().unwrap()).collect();
            println!("Search {search:<22?} counts {got:?} cents");
            assert_eq!(got, want);
        }
        let r: Value = serde_json::from_str(&run(&json!({"op": "oneoffs", "text": text, "today": "2026-12-15", "search": "household"}).to_string())).unwrap();
        assert_eq!(r["result"]["rows"][0]["split"], "Groceries $62.10, Household $25.40, Not split $12.50");
        assert_eq!(r["result"]["rows"].as_array().unwrap().len(), 1);
    }
}
