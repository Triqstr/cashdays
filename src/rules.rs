use serde::{Deserialize, Serialize};

use crate::calendar::CivilDate;
use crate::money::{legacy_dollars_to_cents, Cents};

/// Config file format version. 1 = old (amounts were decimal dollars as floats),
/// 2 = amounts are whole cents stored as integers.
pub const CONFIG_VERSION: u32 = 2;

/// Which color theme the window uses. Light uses the Snowblind Sunset colors.
/// Older configs that say "system" or "custom" still load ("system" becomes Dark, the
/// original look; "custom" becomes Light).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[serde(alias = "custom")]
    Light,
    #[default]
    #[serde(alias = "system")]
    Dark,
}

fn default_true() -> bool {
    true
}

fn default_font_color_light() -> [u8; 3] {
    [28, 36, 44]
}

fn default_font_color() -> [u8; 3] {
    [0x7c, 0xc8, 0xff]
}

fn default_font_scale() -> f32 {
    1.35
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountInfo {
    pub id: String,
    pub name: String,
    pub starting_balance: Cents,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferRule {
    pub name: String,
    pub from_account: String,
    pub to_account: String,
    pub amount: Cents,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceConfig {
    /// File format version (see `CONFIG_VERSION`). Missing in old files.
    #[serde(default)]
    pub version: u32,
    /// Legacy single-account starting balance. Only used during migration.
    #[serde(default)]
    pub starting_balance: Cents,
    #[serde(default)]
    pub low_balance_threshold: Cents,
    #[serde(default)]
    pub anchor_date: Option<String>,
    #[serde(default)]
    pub accounts: Vec<AccountInfo>,
    #[serde(default)]
    pub transfers: Vec<TransferRule>,
    #[serde(default)]
    pub monthly_incomes: Vec<MonthlyIncomeRule>,
    #[serde(default)]
    pub semimonthly_incomes: Vec<SemimonthlyIncomeRule>,
    #[serde(default)]
    pub weekly_incomes: Vec<WeeklyIncomeRule>,
    #[serde(default)]
    pub fixed_payments: Vec<FixedPaymentRule>,
    #[serde(default)]
    pub yearly_payments: Vec<YearlyPaymentRule>,
    #[serde(default)]
    pub semiannual_payments: Vec<SemiannualPaymentRule>,
    #[serde(default)]
    pub quarterly_payments: Vec<QuarterlyPaymentRule>,
    #[serde(default)]
    pub biweekly_incomes: Vec<BiweeklyIncomeRule>,
    #[serde(default)]
    pub biweekly_payments: Vec<BiweeklyPaymentRule>,
    #[serde(default)]
    pub social_security_incomes: Vec<SocialSecurityRule>,
    #[serde(default)]
    pub one_off_items: Vec<OneOffItem>,
    #[serde(default)]
    pub cleared_transactions: Vec<String>,
    /// Year for which the "new year: review effective dates" reminder was last dismissed.
    #[serde(default)]
    pub reminder_dismissed_year: Option<i32>,
    /// Bill reminders only cover bills dated on or after this day (set on first run).
    #[serde(default)]
    pub reminders_since: Option<String>,
    /// Keys (same format as cleared transactions) of bills whose reminder was dismissed.
    #[serde(default)]
    pub dismissed_reminders: Vec<String>,
    /// Show the bill reminder banner at the top of the window (default on).
    #[serde(default = "default_true")]
    pub bill_banner_enabled: bool,
    /// Send desktop notifications for due bills (default on).
    #[serde(default = "default_true")]
    pub bill_notifications_enabled: bool,
    /// Daily Balances: hide rows dated before today.
    #[serde(default)]
    pub hide_past_dates: bool,
    #[serde(default = "default_font_color")]
    pub font_color: [u8; 3],
    /// Text color used in light mode (font_color is used in dark mode).
    #[serde(default = "default_font_color_light")]
    pub font_color_light: [u8; 3],
    #[serde(default)]
    pub theme: ThemeChoice,
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
}

impl FinanceConfig {
    /// Ensures at least one account exists and every rule points to a valid one.
    /// Migrates legacy single-account configs by creating a `Main` account.
    pub fn ensure_accounts(&mut self) {
        if self.accounts.is_empty() {
            let start = if self.starting_balance != 0 {
                self.starting_balance
            } else {
                120_000
            };
            self.accounts.push(AccountInfo {
                id: "main".to_string(),
                name: "Main".to_string(),
                starting_balance: start,
            });
            self.starting_balance = 0;
        }

        let default_id = self.accounts[0].id.clone();
        let account_ids: std::collections::HashSet<String> =
            self.accounts.iter().map(|a| a.id.clone()).collect();

        let fix = |id: &mut String| {
            if id.is_empty() || !account_ids.contains(id) {
                *id = default_id.clone();
            }
        };

        for r in &mut self.monthly_incomes { fix(&mut r.account_id); }
        for r in &mut self.semimonthly_incomes { fix(&mut r.account_id); }
        for r in &mut self.weekly_incomes { fix(&mut r.account_id); }
        for r in &mut self.fixed_payments { fix(&mut r.account_id); }
        for r in &mut self.yearly_payments { fix(&mut r.account_id); }
        for r in &mut self.semiannual_payments { fix(&mut r.account_id); }
        for r in &mut self.quarterly_payments { fix(&mut r.account_id); }
        for r in &mut self.biweekly_incomes { fix(&mut r.account_id); }
        for r in &mut self.biweekly_payments { fix(&mut r.account_id); }
        for r in &mut self.social_security_incomes { fix(&mut r.account_id); }
        for r in &mut self.one_off_items { fix(&mut r.account_id); }
        for t in &mut self.transfers {
            fix(&mut t.from_account);
            fix(&mut t.to_account);
        }
        self.transfers.retain(|t| t.from_account != t.to_account);
    }
}

impl Default for FinanceConfig {
    fn default() -> Self {
        let main_id = "main".to_string();
        Self {
            version: CONFIG_VERSION,
            starting_balance: 0,
            low_balance_threshold: 0,
            anchor_date: None,
            accounts: vec![AccountInfo {
                id: main_id.clone(),
                name: "Main".to_string(),
                starting_balance: 120_000,
            }],
            transfers: Vec::new(),
            monthly_incomes: vec![MonthlyIncomeRule {
                account_id: main_id.clone(),
                name: "Monthly Pension / Stipend".to_string(),
                amount: 185_000,
                day_of_month: 1,
                from_date: None,
                to_date: None,
            }],
            semimonthly_incomes: Vec::new(),
            weekly_incomes: Vec::new(),
            fixed_payments: vec![
                FixedPaymentRule {
                    account_id: main_id.clone(),
                    name: "Utilities / Internet".to_string(),
                    amount: 14_500,
                    day_of_month: 10,
                    from_date: None,
                    to_date: None,
                    skip_dates: Vec::new(),
                },
                FixedPaymentRule {
                    account_id: main_id.clone(),
                    name: "Phone Plan".to_string(),
                    amount: 2_500,
                    day_of_month: 20,
                    from_date: None,
                    to_date: None,
                    skip_dates: Vec::new(),
                },
            ],
            yearly_payments: vec![YearlyPaymentRule {
                account_id: main_id.clone(),
                name: "Annual Vehicle Registration / Insurance".to_string(),
                amount: 24_000,
                month: 3,
                day: 15,
                from_date: None,
                to_date: None,
            }],
            semiannual_payments: Vec::new(),
            quarterly_payments: Vec::new(),
            biweekly_incomes: vec![BiweeklyIncomeRule {
                account_id: main_id,
                name: "Biweekly Paycheck".to_string(),
                amount: 95_000,
                start_date: "2026-12-11".to_string(),
                from_date: None,
                to_date: None,
            }],
            biweekly_payments: Vec::new(),
            social_security_incomes: Vec::new(),
            one_off_items: Vec::new(),
            cleared_transactions: Vec::new(),
            reminder_dismissed_year: None,
            reminders_since: None,
            dismissed_reminders: Vec::new(),
            bill_banner_enabled: true,
            bill_notifications_enabled: true,
            hide_past_dates: false,
            font_color: default_font_color(),
            font_color_light: default_font_color_light(),
            theme: ThemeChoice::Dark,
            font_scale: default_font_scale(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyIncomeRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub day_of_month: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemimonthlyIncomeRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub day_of_month_a: u32,
    pub day_of_month_b: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeeklyIncomeRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub start_date: String,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixedPaymentRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub day_of_month: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
    #[serde(default)]
    pub skip_dates: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YearlyPaymentRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub month: u32,
    pub day: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemiannualPaymentRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub start_month: u32,
    pub day: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarterlyPaymentRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub start_month: u32,
    pub day: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiweeklyIncomeRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub start_date: String,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BiweeklyPaymentRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub start_date: String,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialSecurityRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub birth_day: u32,
    #[serde(default)]
    pub payment_day_override: Option<u32>,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OneOffItem {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub date: String,
}

#[derive(Debug, Clone)]
pub struct ScheduledItem {
    pub label: String,
    pub delta: Cents,
}

pub fn transaction_clear_key(date_ymd: &str, account_id: &str, label: &str, delta: Cents) -> String {
    format!("{date_ymd}|{account_id}|{label}|{delta}")
}

pub fn ss_wednesday_ordinal(birth_day: u32) -> u32 {
    match birth_day {
        1..=10 => 2,
        11..=20 => 3,
        _ => 4,
    }
}

pub fn account_name<'a>(cfg: &'a FinanceConfig, id: &str) -> &'a str {
    cfg.accounts
        .iter()
        .find(|a| a.id == id)
        .map(|a| a.name.as_str())
        .unwrap_or("?")
}

fn date_in_window(
    date: CivilDate,
    from: &Option<String>,
    to: &Option<String>,
) -> Result<bool, String> {
    if let Some(f) = from {
        let s = f.trim();
        if !s.is_empty() && date < CivilDate::parse_ymd(s)? {
            return Ok(false);
        }
    }
    if let Some(t) = to {
        let s = t.trim();
        if !s.is_empty() && date > CivilDate::parse_ymd(s)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Returns the items that fire on `date` for the given account.
pub fn items_for_account(
    cfg: &FinanceConfig,
    account_id: &str,
    date: CivilDate,
) -> Result<Vec<ScheduledItem>, String> {
    let mut items = Vec::new();
    let m = |id: &str| id == account_id;

    for r in cfg.monthly_incomes.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        if CivilDate::clamped(date.year, date.month, r.day_of_month) == date {
            items.push(ScheduledItem {
                label: format!("[Monthly Income] {}", r.name),
                delta: r.amount.abs(),
            });
        }
    }

    for r in cfg.semimonthly_incomes.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let a = CivilDate::clamped(date.year, date.month, r.day_of_month_a);
        let b = CivilDate::clamped(date.year, date.month, r.day_of_month_b);
        if (a == date) || (b == date && b != a) {
            items.push(ScheduledItem {
                label: format!("[Semimonthly Income] {}", r.name),
                delta: r.amount.abs(),
            });
        }
    }

    for r in cfg.weekly_incomes.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let anchor = CivilDate::parse_ymd(&r.start_date)?;
        let diff = date.to_days() - anchor.to_days();
        if diff >= 0 && diff % 7 == 0 {
            items.push(ScheduledItem {
                label: format!("[Weekly Income] {}", r.name),
                delta: r.amount.abs(),
            });
        }
    }

    for r in cfg.social_security_incomes.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let fires = if let Some(ov) = r.payment_day_override {
            CivilDate::clamped(date.year, date.month, ov) == date
        } else {
            date.weekday_sun0() == 3 && (date.day - 1) / 7 + 1 == ss_wednesday_ordinal(r.birth_day)
        };
        if fires {
            items.push(ScheduledItem {
                label: format!("[Social Security] {}", r.name),
                delta: r.amount.abs(),
            });
        }
    }

    for r in cfg.fixed_payments.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        if r.skip_dates.contains(&date.fmt_ymd()) { continue; }
        if CivilDate::clamped(date.year, date.month, r.day_of_month) == date {
            items.push(ScheduledItem {
                label: format!("[Fixed Payment] {}", r.name),
                delta: -r.amount.abs(),
            });
        }
    }

    for r in cfg.yearly_payments.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        if r.month == date.month && CivilDate::clamped(date.year, r.month, r.day) == date {
            items.push(ScheduledItem {
                label: format!("[Yearly Payment] {}", r.name),
                delta: -r.amount.abs(),
            });
        }
    }

    for r in cfg.semiannual_payments.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let diff = (date.month as i32 - r.start_month.clamp(1, 12) as i32).rem_euclid(6);
        if diff == 0 && CivilDate::clamped(date.year, date.month, r.day) == date {
            items.push(ScheduledItem {
                label: format!("[Semiannual Payment] {}", r.name),
                delta: -r.amount.abs(),
            });
        }
    }

    for r in cfg.quarterly_payments.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let diff = (date.month as i32 - r.start_month.clamp(1, 12) as i32).rem_euclid(3);
        if diff == 0 && CivilDate::clamped(date.year, date.month, r.day) == date {
            items.push(ScheduledItem {
                label: format!("[Quarterly Payment] {}", r.name),
                delta: -r.amount.abs(),
            });
        }
    }

    for r in cfg.biweekly_incomes.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let anchor = CivilDate::parse_ymd(&r.start_date)?;
        let diff = date.to_days() - anchor.to_days();
        if diff >= 0 && diff % 14 == 0 {
            items.push(ScheduledItem {
                label: format!("[Biweekly Income] {}", r.name),
                delta: r.amount.abs(),
            });
        }
    }

    for r in cfg.biweekly_payments.iter().filter(|r| m(&r.account_id)) {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let anchor = CivilDate::parse_ymd(&r.start_date)?;
        let diff = date.to_days() - anchor.to_days();
        if diff >= 0 && diff % 14 == 0 {
            items.push(ScheduledItem {
                label: format!("[Biweekly Payment] {}", r.name),
                delta: -r.amount.abs(),
            });
        }
    }

    for item in cfg.one_off_items.iter().filter(|i| m(&i.account_id)) {
        if CivilDate::parse_ymd(&item.date)? == date {
            let tag = if item.amount >= 0 { "[One-Off Deposit]" } else { "[One-Off Withdrawal]" };
            items.push(ScheduledItem {
                label: format!("{tag} {}", item.name),
                delta: item.amount,
            });
        }
    }

    Ok(items)
}

#[derive(Debug, Clone)]
pub struct TaggedItem {
    pub account_id: String,
    pub item: ScheduledItem,
}

/// All items across all accounts on `date`.
pub fn all_items_on_date(cfg: &FinanceConfig, date: CivilDate) -> Result<Vec<TaggedItem>, String> {
    let mut out = Vec::new();
    for acc in &cfg.accounts {
        for item in items_for_account(cfg, &acc.id, date)? {
            out.push(TaggedItem {
                account_id: acc.id.clone(),
                item,
            });
        }
    }
    Ok(out)
}

/// Like `all_items_on_date`, but each item comes with its clear key. Two items on the same
/// day with the same account, label and amount would get the same plain key, so marking one
/// cleared would clear both. Here the first one keeps the plain key (everything already marked
/// cleared stays cleared) and later duplicates get "#2", "#3", ... in schedule order.
pub fn keyed_items_on_date(
    cfg: &FinanceConfig,
    date: CivilDate,
) -> Result<Vec<(TaggedItem, String)>, String> {
    let ymd = date.fmt_ymd();
    let mut seen: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for t in all_items_on_date(cfg, date)? {
        let base = transaction_clear_key(&ymd, &t.account_id, &t.item.label, t.item.delta);
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        let key = if *n == 1 { base } else { format!("{base}#{n}") };
        out.push((t, key));
    }
    Ok(out)
}

/// How many rules and one-off items use `acc_id`, and how many transfers involve it.
pub fn account_usage(cfg: &FinanceConfig, acc_id: &str) -> (usize, usize) {
    let mut rules = 0;
    macro_rules! count {
        ($v:expr) => {
            rules += $v.iter().filter(|r| r.account_id == acc_id).count()
        };
    }
    count!(cfg.monthly_incomes);
    count!(cfg.semimonthly_incomes);
    count!(cfg.weekly_incomes);
    count!(cfg.fixed_payments);
    count!(cfg.yearly_payments);
    count!(cfg.semiannual_payments);
    count!(cfg.quarterly_payments);
    count!(cfg.biweekly_incomes);
    count!(cfg.biweekly_payments);
    count!(cfg.social_security_incomes);
    count!(cfg.one_off_items);
    let transfers = cfg
        .transfers
        .iter()
        .filter(|t| t.from_account == acc_id || t.to_account == acc_id)
        .count();
    (rules, transfers)
}

/// What `remove_account` did: rules/one-offs moved or deleted, and transfers deleted.
#[derive(Debug, PartialEq, Eq)]
pub struct RemovalReport {
    pub rules_affected: usize,
    pub transfers_deleted: usize,
}

/// Removes an account. Its rules and one-off items are either moved to `move_to`, or, when
/// `move_to` is None, deleted with the account. Transfers involving it are always deleted.
/// Nothing is changed if the request is invalid (last account, unknown account, or a
/// `move_to` that is missing or is the account itself).
pub fn remove_account(
    cfg: &mut FinanceConfig,
    acc_id: &str,
    move_to: Option<&str>,
) -> Result<RemovalReport, String> {
    if !cfg.accounts.iter().any(|a| a.id == acc_id) {
        return Err("No such account".to_string());
    }
    if cfg.accounts.len() <= 1 {
        return Err("Cannot remove the last account".to_string());
    }
    let target: Option<String> = match move_to {
        Some(id) if id != acc_id && cfg.accounts.iter().any(|a| a.id == id) => Some(id.to_string()),
        Some(_) => return Err("Pick a different account to move the rules to".to_string()),
        None => None,
    };
    let (_, transfers_deleted) = account_usage(cfg, acc_id);
    let mut affected = 0usize;
    macro_rules! handle {
        ($v:expr) => {
            match &target {
                Some(t) => {
                    for r in $v.iter_mut().filter(|r| r.account_id == acc_id) {
                        r.account_id = t.clone();
                        affected += 1;
                    }
                }
                None => {
                    let before = $v.len();
                    $v.retain(|r| r.account_id != acc_id);
                    affected += before - $v.len();
                }
            }
        };
    }
    handle!(cfg.monthly_incomes);
    handle!(cfg.semimonthly_incomes);
    handle!(cfg.weekly_incomes);
    handle!(cfg.fixed_payments);
    handle!(cfg.yearly_payments);
    handle!(cfg.semiannual_payments);
    handle!(cfg.quarterly_payments);
    handle!(cfg.biweekly_incomes);
    handle!(cfg.biweekly_payments);
    handle!(cfg.social_security_incomes);
    handle!(cfg.one_off_items);
    cfg.transfers
        .retain(|t| t.from_account != acc_id && t.to_account != acc_id);
    cfg.accounts.retain(|a| a.id != acc_id);
    Ok(RemovalReport {
        rules_affected: affected,
        transfers_deleted,
    })
}

pub fn transfers_on_date<'a>(cfg: &'a FinanceConfig, date: CivilDate) -> Vec<&'a TransferRule> {
    let ymd = date.fmt_ymd();
    cfg.transfers.iter().filter(|t| t.date == ymd).collect()
}

/// Keys whose numeric value is money.
const MONEY_KEYS: [&str; 3] = ["amount", "starting_balance", "low_balance_threshold"];

fn convert_money_in_place(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                if MONEY_KEYS.contains(&k.as_str()) {
                    if let Some(x) = val.as_f64() {
                        *val = serde_json::Value::from(legacy_dollars_to_cents(x));
                        continue;
                    }
                }
                convert_money_in_place(val);
            }
        }
        serde_json::Value::Array(items) => {
            for it in items {
                convert_money_in_place(it);
            }
        }
        _ => {}
    }
}

/// Upgrades an OLD config (amounts as decimal dollars, no `version`) to the integer-cents format
/// in place. Returns true if anything was converted. New-format files are left untouched.
///
/// Cleared-transaction keys end in the amount (`...|-145.00`); those are converted too so rows
/// you already marked cleared stay cleared.
pub fn migrate_legacy_config(v: &mut serde_json::Value) -> bool {
    let version = v.get("version").and_then(|x| x.as_u64()).unwrap_or(1);
    if version >= CONFIG_VERSION as u64 {
        return false;
    }
    convert_money_in_place(v);
    if let Some(arr) = v.get_mut("cleared_transactions").and_then(|x| x.as_array_mut()) {
        for item in arr.iter_mut() {
            if let Some(key) = item.as_str() {
                if let Some((head, last)) = key.rsplit_once('|') {
                    if let Ok(x) = last.parse::<f64>() {
                        *item = serde_json::Value::from(format!(
                            "{head}|{}",
                            legacy_dollars_to_cents(x)
                        ));
                    }
                }
            }
        }
    }
    if let Some(obj) = v.as_object_mut() {
        obj.insert("version".to_string(), serde_json::Value::from(CONFIG_VERSION));
    }
    true
}

/// Old single-account files keep their balance in the top-level `starting_balance` and have no
/// accounts. Turn that into a real "Main" account here, while we can still tell a genuine $0
/// from a missing value. (`ensure_accounts` can't: it only sees the number, and would swap a
/// real 0 for its $1,200 starter amount.) Call after `migrate_legacy_config`.
pub fn adopt_legacy_balance(v: &mut serde_json::Value) {
    let Some(obj) = v.as_object_mut() else { return };
    let has_accounts = obj
        .get("accounts")
        .and_then(|a| a.as_array())
        .map_or(false, |a| !a.is_empty());
    if has_accounts {
        return;
    }
    let Some(balance) = obj.get("starting_balance").and_then(|b| b.as_i64()) else {
        return;
    };
    obj.insert(
        "accounts".to_string(),
        serde_json::json!([{ "id": "main", "name": "Main", "starting_balance": balance }]),
    );
    obj.insert("starting_balance".to_string(), serde_json::Value::from(0));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_old(text: &str) -> FinanceConfig {
        let mut v: serde_json::Value = serde_json::from_str(text).unwrap();
        migrate_legacy_config(&mut v);
        adopt_legacy_balance(&mut v);
        let mut cfg: FinanceConfig = serde_json::from_value(v).unwrap();
        cfg.ensure_accounts();
        cfg
    }

    #[test]
    fn old_single_account_file_keeps_a_real_zero_balance() {
        let cfg = load_old(r#"{"starting_balance": 0.0}"#);
        assert_eq!(cfg.accounts.len(), 1);
        assert_eq!(cfg.accounts[0].starting_balance, 0);
        let cfg = load_old(r#"{"starting_balance": 1500.5}"#);
        assert_eq!(cfg.accounts[0].starting_balance, 150_050);
        // Only a file with no balance at all gets the starter amount.
        let cfg = load_old(r#"{}"#);
        assert_eq!(cfg.accounts[0].starting_balance, 120_000);
    }

    #[test]
    fn identical_bills_get_separate_clear_keys() {
        let mut cfg = FinanceConfig::default();
        let rule = cfg.fixed_payments[0].clone();
        cfg.fixed_payments.push(rule);
        let date = CivilDate::new(2026, 12, 10).unwrap();
        let keyed = keyed_items_on_date(&cfg, date).unwrap();
        let utilities: Vec<&String> = keyed
            .iter()
            .filter(|(t, _)| t.item.label.ends_with("Utilities / Internet"))
            .map(|(_, k)| k)
            .collect();
        assert_eq!(utilities.len(), 2);
        assert_ne!(utilities[0], utilities[1]);
        // The first keeps the original key, so old "cleared" marks still match.
        assert_eq!(
            utilities[0],
            "2026-12-10|main|[Fixed Payment] Utilities / Internet|-14500"
        );
        assert!(utilities[1].ends_with("#2"));
    }

    fn two_account_cfg() -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "sav".into(),
            name: "Savings".into(),
            starting_balance: 0,
        });
        cfg.accounts.push(AccountInfo {
            id: "joint".into(),
            name: "Joint".into(),
            starting_balance: 0,
        });
        cfg.fixed_payments[0].account_id = "sav".into(); // Utilities
        cfg.one_off_items.push(OneOffItem {
            account_id: "sav".into(),
            name: "Gift".into(),
            amount: -5_000,
            date: "2026-12-20".into(),
        });
        cfg.transfers.push(TransferRule {
            name: "t".into(),
            from_account: "main".into(),
            to_account: "sav".into(),
            amount: 1_000,
            date: "2026-12-05".into(),
        });
        cfg
    }

    #[test]
    fn removing_an_account_can_move_its_rules_to_a_chosen_account() {
        let mut cfg = two_account_cfg();
        assert_eq!(account_usage(&cfg, "sav"), (2, 1));
        let rep = remove_account(&mut cfg, "sav", Some("joint")).unwrap();
        assert_eq!(rep, RemovalReport { rules_affected: 2, transfers_deleted: 1 });
        assert!(cfg.accounts.iter().all(|a| a.id != "sav"));
        assert_eq!(cfg.fixed_payments[0].account_id, "joint", "not simply the first account");
        assert_eq!(cfg.one_off_items[0].account_id, "joint");
        assert!(cfg.transfers.is_empty());
        assert_eq!(cfg.fixed_payments.len(), 2, "no rules lost");
    }

    #[test]
    fn removing_an_account_can_delete_its_rules_with_it() {
        let mut cfg = two_account_cfg();
        let rep = remove_account(&mut cfg, "sav", None).unwrap();
        assert_eq!(rep, RemovalReport { rules_affected: 2, transfers_deleted: 1 });
        assert_eq!(cfg.fixed_payments.len(), 1);
        assert_eq!(cfg.fixed_payments[0].name, "Phone Plan");
        assert!(cfg.one_off_items.is_empty());
        // Other accounts' rules are untouched.
        assert_eq!(cfg.monthly_incomes.len(), 1);
        assert_eq!(cfg.biweekly_incomes.len(), 1);
    }

    #[test]
    fn invalid_removals_change_nothing() {
        let mut cfg = two_account_cfg();
        let before = serde_json::to_string(&cfg).unwrap();
        assert!(remove_account(&mut cfg, "nope", None).is_err());
        assert!(remove_account(&mut cfg, "sav", Some("sav")).is_err());
        assert!(remove_account(&mut cfg, "sav", Some("ghost")).is_err());
        assert_eq!(serde_json::to_string(&cfg).unwrap(), before);
        let mut single = FinanceConfig::default();
        assert!(remove_account(&mut single, "main", None).is_err());
        assert_eq!(single.accounts.len(), 1);
    }

    fn legacy_json() -> serde_json::Value {
        serde_json::json!({
            "starting_balance": 0.0,
            "low_balance_threshold": 250.5,
            "accounts": [
                {"id": "main", "name": "Main", "starting_balance": 1200.0},
                {"id": "sav", "name": "Savings", "starting_balance": 0.1}
            ],
            "monthly_incomes": [
                {"account_id": "main", "name": "Pension", "amount": 1850, "day_of_month": 1}
            ],
            "fixed_payments": [
                {"account_id": "main", "name": "Phone", "amount": 24.99, "day_of_month": 20}
            ],
            "transfers": [
                {"name": "t", "from_account": "main", "to_account": "sav", "amount": 33.33, "date": "2026-12-20"}
            ],
            "one_off_items": [
                {"account_id": "main", "name": "Refund", "amount": -12.5, "date": "2026-12-12"}
            ],
            "cleared_transactions": [
                "2026-12-10|main|[Fixed Payment] Rent|-600.00",
                "2026-12-01|main|[Monthly Income] A | B|1850.00"
            ]
        })
    }

    #[test]
    fn migrates_old_float_dollars_to_integer_cents() {
        let mut v = legacy_json();
        assert!(migrate_legacy_config(&mut v));
        let cfg: FinanceConfig = serde_json::from_value(v).unwrap();
        assert_eq!(cfg.version, CONFIG_VERSION);
        assert_eq!(cfg.low_balance_threshold, 25_050);
        assert_eq!(cfg.accounts[0].starting_balance, 120_000);
        assert_eq!(cfg.accounts[1].starting_balance, 10);
        assert_eq!(cfg.monthly_incomes[0].amount, 185_000);
        assert_eq!(cfg.fixed_payments[0].amount, 2_499);
        assert_eq!(cfg.transfers[0].amount, 3_333);
        assert_eq!(cfg.one_off_items[0].amount, -1_250);
        assert_eq!(cfg.cleared_transactions[0], "2026-12-10|main|[Fixed Payment] Rent|-60000");
        // a label containing '|' still converts only the trailing amount
        assert_eq!(cfg.cleared_transactions[1], "2026-12-01|main|[Monthly Income] A | B|185000");
    }

    #[test]
    fn migration_is_not_applied_twice() {
        let mut v = legacy_json();
        assert!(migrate_legacy_config(&mut v));
        let once = v.clone();
        assert!(!migrate_legacy_config(&mut v));
        assert_eq!(v, once);
    }

    #[test]
    fn default_config_round_trips_as_integers() {
        let cfg = FinanceConfig::default();
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        assert!(text.contains("\"version\": 2"));
        assert!(text.contains("185000"));
        assert!(!text.contains("185000.0"));
        let back: FinanceConfig = serde_json::from_str(&text).unwrap();
        assert_eq!(back.monthly_incomes[0].amount, 185_000);
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(!migrate_legacy_config(&mut v));
    }

    #[test]
    fn clear_key_uses_integer_cents() {
        assert_eq!(
            transaction_clear_key("2026-12-10", "main", "Rent", -60_000),
            "2026-12-10|main|Rent|-60000"
        );
    }
}
