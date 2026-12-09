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

#[cfg(test)]
mod tests {
    use super::*;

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
