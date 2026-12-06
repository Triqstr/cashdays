use serde::{Deserialize, Serialize};

use crate::calendar::CivilDate;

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
    pub starting_balance: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferRule {
    pub name: String,
    pub from_account: String,
    pub to_account: String,
    pub amount: f64,
    pub date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceConfig {
    /// Legacy single-account starting balance. Only used during migration.
    #[serde(default)]
    pub starting_balance: f64,
    #[serde(default)]
    pub low_balance_threshold: f64,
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
    #[serde(default = "default_font_color")]
    pub font_color: [u8; 3],
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
}

impl FinanceConfig {
    /// Ensures at least one account exists and every rule points to a valid one.
    /// Migrates legacy single-account configs by creating a `Main` account.
    pub fn ensure_accounts(&mut self) {
        if self.accounts.is_empty() {
            let start = if self.starting_balance != 0.0 {
                self.starting_balance
            } else {
                1200.0
            };
            self.accounts.push(AccountInfo {
                id: "main".to_string(),
                name: "Main".to_string(),
                starting_balance: start,
            });
            self.starting_balance = 0.0;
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
            starting_balance: 0.0,
            low_balance_threshold: 0.0,
            anchor_date: None,
            accounts: vec![AccountInfo {
                id: main_id.clone(),
                name: "Main".to_string(),
                starting_balance: 1200.00,
            }],
            transfers: Vec::new(),
            monthly_incomes: vec![MonthlyIncomeRule {
                account_id: main_id.clone(),
                name: "Monthly Pension / Stipend".to_string(),
                amount: 1850.00,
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
                    amount: 145.00,
                    day_of_month: 10,
                    from_date: None,
                    to_date: None,
                    skip_dates: Vec::new(),
                },
                FixedPaymentRule {
                    account_id: main_id.clone(),
                    name: "Phone Plan".to_string(),
                    amount: 25.00,
                    day_of_month: 20,
                    from_date: None,
                    to_date: None,
                    skip_dates: Vec::new(),
                },
            ],
            yearly_payments: vec![YearlyPaymentRule {
                account_id: main_id.clone(),
                name: "Annual Vehicle Registration / Insurance".to_string(),
                amount: 240.00,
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
                amount: 950.00,
                start_date: "2026-12-11".to_string(),
                from_date: None,
                to_date: None,
            }],
            biweekly_payments: Vec::new(),
            social_security_incomes: Vec::new(),
            one_off_items: Vec::new(),
            cleared_transactions: Vec::new(),
            font_color: default_font_color(),
            font_scale: default_font_scale(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyIncomeRule {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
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
    pub amount: f64,
    pub date: String,
}

#[derive(Debug, Clone)]
pub struct ScheduledItem {
    pub label: String,
    pub delta: f64,
}

pub fn transaction_clear_key(date_ymd: &str, account_id: &str, label: &str, delta: f64) -> String {
    format!("{date_ymd}|{account_id}|{label}|{delta:.2}")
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
            let tag = if item.amount >= 0.0 { "[One-Off Deposit]" } else { "[One-Off Withdrawal]" };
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
