//! The Cashdays engine for a web page. The page sends a JSON request and gets a JSON answer.
//! Every balance, date and reminder comes from the same Rust code as the desktop app
//! (`finance_cal`); nothing is worked out again here. It never touches a file: to mark
//! something cleared it takes the file's text and returns the new text for the page to save.
//!
//! A browser gives Rust no clock, so the page always sends today's date.

use finance_cal::calendar::{CivilDate, days_in_month};
use finance_cal::ledger::{project_account_balances, project_total_balances};
use finance_cal::money::Cents;
use finance_cal::rules::{
    self, AccountInfo, FinanceConfig, OneOffItem, ScheduledItem, account_name, counted_items_for_account,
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
    /// ago like the desktop.
    range: Option<String>,
    /// Transactions: only those with this in their name.
    search: Option<String>,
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
        "oneoffs" => Ok(one_offs(&req, &cfg)),
        "change" => change(&req, cfg, today),
        other => Err(format!("Unknown request: {other}")),
    }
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
        _ => (today.add_days(-7), today.add_days(ahead)),
    };
    let search = req.search.as_deref().unwrap_or("").trim().to_lowercase();
    let cleared: std::collections::HashSet<&str> =
        cfg.cleared_transactions.iter().map(String::as_str).collect();
    let mut rows = Vec::new();
    for offset in 0..=(to.to_days() - from.to_days()) {
        let date = from.add_days(offset);
        for (t, key) in keyed_items_on_date_lenient(cfg, date).0 {
            let name = plain(&t.item.label);
            if req.account.as_ref().is_some_and(|id| *id != t.account_id)
                || !name.to_lowercase().contains(&search)
            {
                continue;
            }
            rows.push(Transaction {
                date: date.fmt_ymd(),
                today: date == today,
                name: name.to_string(),
                account: account_name(cfg, &t.account_id).to_string(),
                amount: t.item.delta,
                cleared: cleared.contains(key.as_str()),
                key,
            });
        }
    }
    Ok(json!({ "rows": rows }))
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

/// How many of the one-offs with this key are marked cleared.
fn marks(cfg: &FinanceConfig, key: &str) -> usize {
    let is_one = |k: &String| {
        k == key
            || k.strip_prefix(key)
                .and_then(|rest| rest.strip_prefix('#'))
                .is_some_and(|n| n.parse::<u32>().is_ok())
    };
    cfg.cleared_transactions.iter().filter(|k| is_one(k)).count()
}

/// Marks the first `n` of the identical one-offs with this key cleared, and no others.
fn set_marks(cfg: &mut FinanceConfig, key: &str, n: usize) {
    let had = marks(cfg, key);
    let all: Vec<String> = (0..had.max(n) + cfg.one_off_items.len()).map(|i| nth_key(key, i)).collect();
    cfg.cleared_transactions.retain(|k| !all.contains(k));
    cfg.cleared_transactions.extend(all.into_iter().take(n));
}

/// Takes a one-off out, with its cleared mark if it has one. Gives its place in the list and
/// whether it was cleared, or None when it isn't there any more. Identical ones can't be told
/// apart, so a cleared one is taken only when all of them are.
fn take_one_off(cfg: &mut FinanceConfig, old: &OneOffItem) -> Option<(usize, bool)> {
    let at = cfg.one_off_items.iter().rposition(|i| i == old)?;
    let mut cleared = false;
    if let Some(key) = key_of(cfg, old) {
        let same = cfg.one_off_items.iter().filter(|i| key_of(cfg, i).as_ref() == Some(&key)).count();
        let marked = marks(cfg, &key).min(same);
        cleared = marked == same;
        set_marks(cfg, &key, marked - usize::from(cleared));
    }
    cfg.one_off_items.remove(at);
    Some((at, cleared))
}

/// What is wrong with a one-off, if anything.
fn check(cfg: &FinanceConfig, item: &OneOffItem) -> Result<(), String> {
    if item.amount == 0 {
        return Err("Enter an amount.".to_string());
    }
    if item.amount.abs() > 99_999_999_999 {
        return Err("That amount is too large.".to_string());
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
            Change::Mark { key, on: false } => cfg.cleared_transactions.retain(|k| k != key),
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
                        keyed_items_on_date_lenient(&cfg, d).0.iter().any(|(_, k)| k == key)
                    });
                if there {
                    cfg.cleared_transactions.push(key.clone());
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
                    let marked = marks(&cfg, &key).min(same);
                    set_marks(&mut cfg, &key, marked);
                }
                cfg.one_off_items.push(item);
            }
            Change::Edit { old, item } => {
                check(&cfg, item)?;
                let item = tidy(item);
                let Some((at, cleared)) = take_one_off(&mut cfg, old) else {
                    missing += 1;
                    continue;
                };
                // It stays cleared, so fixing a typo doesn't put a deposit back to waiting.
                let key = key_of(&cfg, &item);
                let same = cfg.one_off_items.iter().filter(|i| key.is_some() && key_of(&cfg, i) == key).count();
                cfg.one_off_items.insert(at, item);
                if let Some(key) = key {
                    let marked = marks(&cfg, &key).min(same);
                    set_marks(&mut cfg, &key, marked + usize::from(cleared));
                }
            }
            Change::Dismiss { keys } => {
                // A bill that came due on the desktop in the meantime still gets its reminder.
                let mut seen = finance_cal::reminders::due_bills(&cfg, today);
                seen.retain(|b| keys.contains(&b.key));
                finance_cal::reminders::dismiss_all(&mut cfg, &seen, today);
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

/// The one-offs, newest first like the desktop's Agenda.
fn one_offs(req: &Request, cfg: &FinanceConfig) -> Value {
    let search = req.search.as_deref().unwrap_or("").trim().to_lowercase();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut rows = Vec::new();
    for item in &cfg.one_off_items {
        let key = key_of(cfg, item).map(|k| {
            let n = seen.entry(k.clone()).or_insert(0);
            *n += 1;
            nth_key(&k, *n - 1)
        });
        if req.account.as_ref().is_some_and(|id| *id != item.account_id)
            || !item.name.to_lowercase().contains(&search)
        {
            continue;
        }
        rows.push(json!({
            "item": item,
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
            let mut add = |name: String, amount: Cents, neutral: bool| {
                items.push(Item { name, amount, waiting: false, neutral })
            };
            match &req.account {
                None => add(format!("Transfer {from} to {to}"), t.amount, true),
                Some(id) => {
                    if t.from_account == *id {
                        add(format!("Transfer to {to}"), -t.amount, false);
                    }
                    if t.to_account == *id {
                        add(format!("Transfer from {from}"), t.amount, false);
                    }
                }
            }
        }
        rows.push(Day { date: date.fmt_ymd(), today: *date == today, balance: *balance, items });
    }

    let low = ends
        .iter()
        .find(|(d, b)| *d >= today && *b < cfg.low_balance_threshold)
        .map(|(d, _)| d.fmt_ymd());
    // The same switch as the desktop's, in Settings.
    let bills = if cfg.bill_banner_enabled {
        finance_cal::reminders::due_bills(cfg, today)
    } else {
        Vec::new()
    };
    Ok(json!({
        "days_ahead": ahead,
        "threshold": cfg.low_balance_threshold,
        "low": low,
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
        OneOffItem { account_id: "main".into(), name: name.into(), amount, date: date.into() }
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
}
