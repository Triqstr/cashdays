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
    self, AccountInfo, FinanceConfig, ScheduledItem, account_name, counted_items_for_account,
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
    /// Clear: what to mark cleared (`on`) or not cleared.
    #[serde(default)]
    changes: Vec<Change>,
}

#[derive(Deserialize)]
struct Change {
    key: String,
    on: bool,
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
        "clear" => clear(&req, cfg),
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

/// The file's text with some transactions marked cleared or not cleared, and nothing else
/// changed, written the way the desktop writes it. A transaction that is no longer in the file
/// (the desktop edited or deleted it) is left alone and listed in `missing`.
fn clear(req: &Request, mut cfg: FinanceConfig) -> Result<Value, String> {
    let mut missing = Vec::new();
    for c in &req.changes {
        let marked = cfg.cleared_transactions.contains(&c.key);
        if !c.on {
            cfg.cleared_transactions.retain(|k| *k != c.key);
        } else if !marked {
            // A key starts with the date of the transaction.
            let there = c
                .key
                .split('|')
                .next()
                .and_then(|d| CivilDate::parse_ymd(d).ok())
                .is_some_and(|d| {
                    keyed_items_on_date_lenient(&cfg, d).0.iter().any(|(_, k)| *k == c.key)
                });
            if there {
                cfg.cleared_transactions.push(c.key.clone());
            } else {
                missing.push(&c.key);
            }
        }
    }
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    Ok(json!({ "text": text, "missing": missing }))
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
    let bills = finance_cal::reminders::due_bills(cfg, today);
    Ok(json!({
        "days_ahead": ahead,
        "threshold": cfg.low_balance_threshold,
        "low": low,
        "reminder": (!bills.is_empty())
            .then(|| finance_cal::reminders::summary_line(&bills, today)),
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
