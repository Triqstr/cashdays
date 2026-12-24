use serde::{Deserialize, Serialize};

use crate::calendar::CivilDate;
use crate::money::{fmt_dollars, legacy_dollars_to_cents, Cents};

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

fn default_days_ahead() -> i64 {
    45
}

/// Daily Balances looks at most this many days past today.
pub const DAYS_AHEAD_MAX: i64 = 3650;

/// Smallest and largest text size (1.00x is egui's normal size).
pub const FONT_SCALE_MIN: f32 = 1.0;
pub const FONT_SCALE_MAX: f32 = 2.3;

/// Brings a text size into FONT_SCALE_MIN..=FONT_SCALE_MAX. A file saved when the range was
/// wider (0.80x to 2.50x) still loads; its size is just moved to the nearest allowed one.
pub fn clamp_font_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(FONT_SCALE_MIN, FONT_SCALE_MAX)
    } else {
        default_font_scale()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountInfo {
    pub id: String,
    pub name: String,
    pub starting_balance: Cents,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransferRule {
    pub name: String,
    pub from_account: String,
    pub to_account: String,
    pub amount: Cents,
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Bills and deposits marked cleared before their date: the clear key, and the day it was
    /// marked. They count on that day instead of their own. Left out of the file while empty.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub cleared_early: std::collections::BTreeMap<String, String>,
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
    /// Daily Balances: how many days past today to show (1 to `DAYS_AHEAD_MAX`).
    #[serde(default = "default_days_ahead")]
    pub days_ahead: i64,
    /// Daily Balances: list every day, not only the days with something scheduled.
    #[serde(default)]
    pub show_every_day: bool,
    /// Daily Balances: leave out the Net column.
    #[serde(default)]
    pub hide_net_column: bool,
    /// Perpetual Calendar: show the month as a journal (each date with its bills listed)
    /// instead of the small grid. Not saved: Cashdays always starts with the grid. (An older
    /// file that has it is read without error and the value is ignored.)
    #[serde(skip)]
    pub calendar_journal: bool,
    /// Perpetual Calendar journal: also list dates with nothing scheduled.
    #[serde(default)]
    pub journal_show_empty_dates: bool,
    /// Deposits wait until cleared: a deposit dated from this day ("YYYY-MM-DD") up to today
    /// counts in the balances only once it is marked cleared on the Transactions tab (then it
    /// counts on its own date). Future deposits count as usual; withdrawals and transfers are
    /// never held back. Not a setting: the window fills it in with the day it first runs with
    /// this rule (see `seed_deposits_wait`), so deposits from before then, never marked
    /// cleared, keep counting. None (only before that first run) means nothing waits.
    #[serde(default)]
    pub deposits_wait_since: Option<String>,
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
                skip_dates: Vec::new(),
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
            cleared_early: Default::default(),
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
            days_ahead: default_days_ahead(),
            show_every_day: false,
            hide_net_column: false,
            calendar_journal: false,
            journal_show_empty_dates: false,
            deposits_wait_since: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Due dates to skip. Left out of the file while empty, so a file without any stays the
    /// same as before this was added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_dates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Due dates to skip. Left out of the file while empty, so a file without any stays the
    /// same as before this was added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_dates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Due dates to skip. Left out of the file while empty, so a file without any stays the
    /// same as before this was added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_dates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Due dates to skip. Left out of the file while empty, so a file without any stays the
    /// same as before this was added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip_dates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OneOffItem {
    #[serde(default)]
    pub account_id: String,
    pub name: String,
    pub amount: Cents,
    pub date: String,
    /// What the money was for, when one purchase covers several things. Only for showing and
    /// searching: balances, clear keys and the bank check use `amount`. Left out of the file
    /// while empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<SplitPart>,
}

/// One part of a split one-off. The amount has no sign: the one-off itself is the deposit or
/// the withdrawal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitPart {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub amount: Cents,
}

impl SplitPart {
    /// Added, but nothing typed in it yet.
    pub fn is_blank(&self) -> bool {
        self.name.trim().is_empty() && self.amount == 0
    }
}

/// What is left of an amount after its parts. Below zero when the parts come to more.
pub fn not_split(amount: Cents, parts: &[SplitPart]) -> Cents {
    parts.iter().fold(amount.saturating_abs(), |left, p| left.saturating_sub(p.amount.saturating_abs()))
}

/// The parts in one line: "Groceries $62.10, Household $25.40, Not split $12.50". None when
/// the item isn't split.
pub fn split_note(amount: Cents, parts: &[SplitPart]) -> Option<String> {
    let mut out: Vec<String> = parts
        .iter()
        .filter(|p| !p.is_blank())
        .map(|p| {
            let name = if p.name.trim().is_empty() { "No name" } else { p.name.trim() };
            format!("{name} {}", fmt_dollars(p.amount.saturating_abs()))
        })
        .collect();
    if out.is_empty() {
        return None;
    }
    match not_split(amount, parts) {
        0 => {}
        left if left > 0 => out.push(format!("Not split {}", fmt_dollars(left))),
        over => out.push(format!("{} too much", fmt_dollars(over.saturating_abs()))),
    }
    Some(out.join(", "))
}

/// How much of an item a search counts, with the item's own sign. When parts match, only they
/// count, and never more than the item itself. Otherwise the item's name has to match, and
/// then all of it counts. None when nothing matches. `hit` says whether a name matches.
pub fn search_amount(name: &str, item: &ScheduledItem, hit: impl Fn(&str) -> bool) -> Option<Cents> {
    let mut found = item.parts.iter().filter(|p| !p.is_blank() && hit(&p.name)).peekable();
    if found.peek().is_some() {
        let sum = found.fold(0, |sum: Cents, p| sum.saturating_add(p.amount.saturating_abs()));
        let sum = sum.min(item.delta.saturating_abs());
        return Some(if item.delta < 0 { -sum } else { sum });
    }
    hit(name).then_some(item.delta)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledItem {
    pub label: String,
    pub delta: Cents,
    /// The parts of a split one-off. Empty for everything else.
    pub parts: Vec<SplitPart>,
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

// ─── Scheduling ─────────────────────────────────────────────────────────────────────────

/// One thing wrong with one rule (or one other setting), in words a person can act on.
///
/// The scheduler never fails the whole day because of one bad rule. It leaves that rule out,
/// carries on with the good ones, and reports a `ScheduleWarning` for the bad one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleWarning {
    /// Which rule, e.g. `Fixed Payment "Rent"`.
    pub rule: String,
    /// What is wrong, e.g. `From date "2" is not valid: ...`.
    pub problem: String,
    /// True when the rule is left out of the schedule because of this problem. False when the
    /// rule still works and only the bad part (for example one skip date) is ignored.
    pub rule_left_out: bool,
}

impl std::fmt::Display for ScheduleWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.rule, self.problem)
    }
}

fn warnings_as_text(warnings: &[ScheduleWarning]) -> String {
    warnings
        .iter()
        .map(|w| w.to_string())
        .collect::<Vec<_>>()
        .join("; ")
}

/// Problem with a date that may be left empty (From / To). Empty or spaces-only is fine.
fn optional_date_problem(field: &str, text: &Option<String>) -> Option<String> {
    let s = text.as_deref()?.trim();
    if s.is_empty() {
        return None;
    }
    CivilDate::parse_ymd(s)
        .err()
        .map(|e| format!("{field} \"{s}\" is not valid: {e}"))
}

/// Problem with a date that must be filled in (start date, one-off date, transfer date).
fn required_date_problem(field: &str, text: &str) -> Option<String> {
    let s = text.trim();
    if s.is_empty() {
        return Some(format!("{field} is empty (use YYYY-MM-DD)"));
    }
    CivilDate::parse_ymd(s)
        .err()
        .map(|e| format!("{field} \"{s}\" is not valid: {e}"))
}

/// Problems with a rule's optional From / To window.
fn window_problems(from: &Option<String>, to: &Option<String>) -> Vec<String> {
    let mut v = Vec::new();
    v.extend(optional_date_problem("From date", from));
    v.extend(optional_date_problem("To date", to));
    v
}

/// Same as `window_problems`, plus a required start date.
fn window_and_start_problems(
    from: &Option<String>,
    to: &Option<String>,
    start: &str,
) -> Vec<String> {
    let mut v = window_problems(from, to);
    v.extend(required_date_problem("Start date", start));
    v
}

/// True when the rule has no problems. Otherwise records a warning for it and returns false,
/// and the caller leaves the rule out.
fn rule_usable(
    warnings: &mut Vec<ScheduleWarning>,
    kind: &str,
    name: &str,
    problems: Vec<String>,
) -> bool {
    if problems.is_empty() {
        return true;
    }
    warnings.push(ScheduleWarning {
        rule: format!("{kind} \"{name}\""),
        problem: problems.join("; "),
        rule_left_out: true,
    });
    false
}

/// True when `date` is inside the From / To window. Both ends were checked by
/// `window_problems` first; an unreadable end (which cannot reach here) counts as "no limit".
fn in_window(date: CivilDate, from: &Option<String>, to: &Option<String>) -> bool {
    let parse = |o: &Option<String>| {
        o.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| CivilDate::parse_ymd(s).ok())
    };
    if let Some(f) = parse(from) {
        if date < f {
            return false;
        }
    }
    if let Some(t) = parse(to) {
        if date > t {
            return false;
        }
    }
    true
}

/// True when `text` is a valid date equal to `date`. "2026-12-5" and "2026-12-05" are the
/// same day.
fn same_day(text: &str, date: CivilDate) -> bool {
    CivilDate::parse_ymd(text).map_or(false, |d| d == date)
}

/// True when a bill is skipped on `date`. A bad skip date only means that one skip is ignored
/// (with a warning); the bill itself still counts.
fn skips(
    warnings: &mut Vec<ScheduleWarning>,
    kind: &str,
    name: &str,
    skip_dates: &[String],
    date: CivilDate,
) -> bool {
    for sd in skip_dates {
        if let Some(p) = required_date_problem("Skip date", sd) {
            warnings.push(ScheduleWarning {
                rule: format!("{kind} \"{name}\""),
                problem: format!("{p}; this skip is ignored"),
                rule_left_out: false,
            });
        }
    }
    skip_dates.iter().any(|sd| same_day(sd, date))
}

/// Items that fire on `date` for the given account, plus a warning for every rule that has
/// a bad date and was therefore left out. Good rules are never affected by bad ones.
pub fn items_for_account_lenient(
    cfg: &FinanceConfig,
    account_id: &str,
    date: CivilDate,
) -> (Vec<ScheduledItem>, Vec<ScheduleWarning>) {
    let mut items = Vec::new();
    let mut warnings = Vec::new();
    let m = |id: &str| id == account_id;

    for r in cfg.monthly_incomes.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Monthly Income", &r.name, problems) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        if CivilDate::clamped(date.year, date.month, r.day_of_month) == date {
            items.push(ScheduledItem {
                label: format!("[Monthly Income] {}", r.name),
                delta: r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.semimonthly_incomes.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Semimonthly Income", &r.name, problems) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let a = CivilDate::clamped(date.year, date.month, r.day_of_month_a);
        let b = CivilDate::clamped(date.year, date.month, r.day_of_month_b);
        if (a == date) || (b == date && b != a) {
            items.push(ScheduledItem {
                label: format!("[Semimonthly Income] {}", r.name),
                delta: r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.weekly_incomes.iter().filter(|r| m(&r.account_id)) {
        let problems = window_and_start_problems(&r.from_date, &r.to_date, &r.start_date);
        if !rule_usable(&mut warnings, "Weekly Income", &r.name, problems) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let Ok(anchor) = CivilDate::parse_ymd(&r.start_date) else { continue };
        let diff = date.to_days() - anchor.to_days();
        if diff >= 0 && diff % 7 == 0 {
            items.push(ScheduledItem {
                label: format!("[Weekly Income] {}", r.name),
                delta: r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.social_security_incomes.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Social Security", &r.name, problems) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let fires = if let Some(ov) = r.payment_day_override {
            CivilDate::clamped(date.year, date.month, ov) == date
        } else {
            date.weekday_sun0() == 3 && (date.day - 1) / 7 + 1 == ss_wednesday_ordinal(r.birth_day)
        };
        if fires {
            items.push(ScheduledItem {
                label: format!("[Social Security] {}", r.name),
                delta: r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.fixed_payments.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Fixed Payment", &r.name, problems) { continue; }
        if skips(&mut warnings, "Fixed Payment", &r.name, &r.skip_dates, date) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        if CivilDate::clamped(date.year, date.month, r.day_of_month) == date {
            items.push(ScheduledItem {
                label: format!("[Fixed Payment] {}", r.name),
                delta: -r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.yearly_payments.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Yearly Payment", &r.name, problems) { continue; }
        if skips(&mut warnings, "Yearly Payment", &r.name, &r.skip_dates, date) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        if r.month == date.month && CivilDate::clamped(date.year, r.month, r.day) == date {
            items.push(ScheduledItem {
                label: format!("[Yearly Payment] {}", r.name),
                delta: -r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.semiannual_payments.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Semiannual Payment", &r.name, problems) { continue; }
        if skips(&mut warnings, "Semiannual Payment", &r.name, &r.skip_dates, date) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let diff = (date.month as i32 - r.start_month.clamp(1, 12) as i32).rem_euclid(6);
        if diff == 0 && CivilDate::clamped(date.year, date.month, r.day) == date {
            items.push(ScheduledItem {
                label: format!("[Semiannual Payment] {}", r.name),
                delta: -r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.quarterly_payments.iter().filter(|r| m(&r.account_id)) {
        let problems = window_problems(&r.from_date, &r.to_date);
        if !rule_usable(&mut warnings, "Quarterly Payment", &r.name, problems) { continue; }
        if skips(&mut warnings, "Quarterly Payment", &r.name, &r.skip_dates, date) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let diff = (date.month as i32 - r.start_month.clamp(1, 12) as i32).rem_euclid(3);
        if diff == 0 && CivilDate::clamped(date.year, date.month, r.day) == date {
            items.push(ScheduledItem {
                label: format!("[Quarterly Payment] {}", r.name),
                delta: -r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.biweekly_incomes.iter().filter(|r| m(&r.account_id)) {
        let problems = window_and_start_problems(&r.from_date, &r.to_date, &r.start_date);
        if !rule_usable(&mut warnings, "Biweekly Income", &r.name, problems) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let Ok(anchor) = CivilDate::parse_ymd(&r.start_date) else { continue };
        let diff = date.to_days() - anchor.to_days();
        if diff >= 0 && diff % 14 == 0 {
            items.push(ScheduledItem {
                label: format!("[Biweekly Income] {}", r.name),
                delta: r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for r in cfg.biweekly_payments.iter().filter(|r| m(&r.account_id)) {
        let problems = window_and_start_problems(&r.from_date, &r.to_date, &r.start_date);
        if !rule_usable(&mut warnings, "Biweekly Payment", &r.name, problems) { continue; }
        if skips(&mut warnings, "Biweekly Payment", &r.name, &r.skip_dates, date) { continue; }
        if !in_window(date, &r.from_date, &r.to_date) { continue; }
        let Ok(anchor) = CivilDate::parse_ymd(&r.start_date) else { continue };
        let diff = date.to_days() - anchor.to_days();
        if diff >= 0 && diff % 14 == 0 {
            items.push(ScheduledItem {
                label: format!("[Biweekly Payment] {}", r.name),
                delta: -r.amount.abs(),
                parts: Vec::new(),
            });
        }
    }

    for item in cfg.one_off_items.iter().filter(|i| m(&i.account_id)) {
        let problems: Vec<String> = required_date_problem("Date", &item.date).into_iter().collect();
        if !rule_usable(&mut warnings, "One-Off item", &item.name, problems) { continue; }
        if same_day(&item.date, date) {
            let tag = if item.amount >= 0 { "[One-Off Deposit]" } else { "[One-Off Withdrawal]" };
            items.push(ScheduledItem {
                label: format!("{tag} {}", item.name),
                delta: item.amount,
                parts: item.parts.clone(),
            });
        }
    }

    (items, warnings)
}

/// Returns the items that fire on `date` for the given account. Strict: if any rule had to
/// be left out because of a bad date, this is an error naming the rule. Use
/// `items_for_account_lenient` when the good rules should keep working.
pub fn items_for_account(
    cfg: &FinanceConfig,
    account_id: &str,
    date: CivilDate,
) -> Result<Vec<ScheduledItem>, String> {
    let (items, warnings) = items_for_account_lenient(cfg, account_id, date);
    let left_out: Vec<ScheduleWarning> =
        warnings.into_iter().filter(|w| w.rule_left_out).collect();
    if left_out.is_empty() {
        Ok(items)
    } else {
        Err(warnings_as_text(&left_out))
    }
}

#[derive(Debug, Clone)]
pub struct TaggedItem {
    pub account_id: String,
    pub item: ScheduledItem,
}

/// All items across all accounts on `date`, plus a warning for every rule left out.
pub fn all_items_on_date_lenient(
    cfg: &FinanceConfig,
    date: CivilDate,
) -> (Vec<TaggedItem>, Vec<ScheduleWarning>) {
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    for acc in &cfg.accounts {
        let (items, w) = items_for_account_lenient(cfg, &acc.id, date);
        warnings.extend(w);
        for item in items {
            out.push(TaggedItem {
                account_id: acc.id.clone(),
                item,
            });
        }
    }
    (out, warnings)
}

/// All items across all accounts on `date`. Strict, like `items_for_account`.
pub fn all_items_on_date(cfg: &FinanceConfig, date: CivilDate) -> Result<Vec<TaggedItem>, String> {
    let (items, warnings) = all_items_on_date_lenient(cfg, date);
    let left_out: Vec<ScheduleWarning> =
        warnings.into_iter().filter(|w| w.rule_left_out).collect();
    if left_out.is_empty() {
        Ok(items)
    } else {
        Err(warnings_as_text(&left_out))
    }
}

/// Gives each item its clear key. Two items on the same day with the same account, label and
/// amount would get the same plain key, so marking one cleared would clear both. Here the
/// first one keeps the plain key (everything already marked cleared stays cleared) and later
/// duplicates get "#2", "#3", ... in schedule order.
fn add_clear_keys(date: CivilDate, items: Vec<TaggedItem>) -> Vec<(TaggedItem, String)> {
    let ymd = date.fmt_ymd();
    let mut seen: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for t in items {
        let base = transaction_clear_key(&ymd, &t.account_id, &t.item.label, t.item.delta);
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        let key = if *n == 1 { base } else { format!("{base}#{n}") };
        out.push((t, key));
    }
    out
}

/// Like `all_items_on_date_lenient`, but each item comes with its clear key (see
/// `add_clear_keys`).
pub fn keyed_items_on_date_lenient(
    cfg: &FinanceConfig,
    date: CivilDate,
) -> (Vec<(TaggedItem, String)>, Vec<ScheduleWarning>) {
    let (items, warnings) = all_items_on_date_lenient(cfg, date);
    (add_clear_keys(date, items), warnings)
}

/// Like `all_items_on_date`, but each item comes with its clear key. Strict.
pub fn keyed_items_on_date(
    cfg: &FinanceConfig,
    date: CivilDate,
) -> Result<Vec<(TaggedItem, String)>, String> {
    Ok(add_clear_keys(date, all_items_on_date(cfg, date)?))
}

/// First run with "deposits wait until cleared": deposits from `today` on wait to be cleared,
/// older ones keep counting. Returns true when it filled the date in (so the file is saved).
pub fn seed_deposits_wait(cfg: &mut FinanceConfig, today: CivilDate) -> bool {
    if cfg.deposits_wait_since.is_some() {
        return false;
    }
    cfg.deposits_wait_since = Some(today.fmt_ymd());
    true
}

/// The date of the transaction a clear key belongs to: keys start with it.
fn key_date(key: &str) -> Option<CivilDate> {
    CivilDate::parse_ymd(key.split('|').next()?).ok()
}

/// The day a transaction counts on because it was marked cleared before its own date. None
/// when it wasn't: then it counts on its date.
pub fn early_day(cfg: &FinanceConfig, key: &str) -> Option<CivilDate> {
    let day = CivilDate::parse_ymd(cfg.cleared_early.get(key)?).ok()?;
    (day < key_date(key)? && cfg.cleared_transactions.iter().any(|k| k == key)).then_some(day)
}

/// Ticks or unticks a transaction. Ticked before its date, it counts from today; unticked, it
/// goes back to its own date.
pub fn set_cleared(cfg: &mut FinanceConfig, key: &str, on: bool, today: CivilDate) {
    if !on {
        cfg.cleared_transactions.retain(|k| k != key);
        cfg.cleared_early.remove(key);
    } else if !cfg.cleared_transactions.iter().any(|k| k == key) {
        cfg.cleared_transactions.push(key.to_string());
        cfg.cleared_early.remove(key);
        if key_date(key).is_some_and(|due| today < due) {
            cfg.cleared_early.insert(key.to_string(), today.fmt_ymd());
        }
    }
}

/// Forgets the early days of marks that are gone.
pub fn prune_cleared_early(cfg: &mut FinanceConfig) {
    let marks: std::collections::HashSet<&String> = cfg.cleared_transactions.iter().collect();
    cfg.cleared_early.retain(|k, _| marks.contains(k));
}

/// A bill or deposit on the day it counts.
pub struct DayItem {
    pub tagged: TaggedItem,
    pub key: String,
    /// Its own date, when it was cleared early and counts on this day instead. The label says
    /// so too.
    pub due: Option<CivilDate>,
}

/// What counts on `date`: its own bills and deposits, without those cleared earlier, and then
/// the later ones that were cleared early on this day.
pub fn day_items(cfg: &FinanceConfig, date: CivilDate) -> Vec<DayItem> {
    let mut out: Vec<DayItem> = keyed_items_on_date_lenient(cfg, date)
        .0
        .into_iter()
        .filter(|(_, key)| cfg.cleared_early.is_empty() || early_day(cfg, key).is_none())
        .map(|(tagged, key)| DayItem { tagged, key, due: None })
        .collect();
    let ymd = date.fmt_ymd();
    for key in cfg.cleared_early.iter().filter(|(_, d)| **d == ymd).map(|(k, _)| k) {
        if early_day(cfg, key).is_none() {
            continue;
        }
        let Some(due) = key_date(key) else { continue };
        // Nothing has this key any more when the bill was deleted: then it doesn't count.
        let found = keyed_items_on_date_lenient(cfg, due).0.into_iter().find(|(_, k)| k == key);
        if let Some((mut tagged, key)) = found {
            tagged.item.label += &format!(" (early, due {})", due.fmt_ymd());
            out.push(DayItem { tagged, key, due: Some(due) });
        }
    }
    out
}

/// The items of one account on `date`, split into those that count in the balances and the
/// deposits that are waiting to be cleared (see `FinanceConfig::deposits_wait_since`). With the
/// setting off, or for a date after `today`, nothing waits. Strict, like `items_for_account`.
pub fn counted_items_for_account(
    cfg: &FinanceConfig,
    acc_id: &str,
    date: CivilDate,
    today: CivilDate,
) -> Result<(Vec<ScheduledItem>, Vec<ScheduledItem>), String> {
    let items = items_for_account(cfg, acc_id, date)?;
    if !cfg.cleared_early.is_empty() {
        let mut counted = Vec::new();
        let mut waiting = Vec::new();
        for i in day_items(cfg, date).into_iter().filter(|i| i.tagged.account_id == acc_id) {
            let delta = i.tagged.item.delta;
            if i.due.is_none() && deposit_is_waiting(cfg, date, today, delta, &i.key) {
                waiting.push(i.tagged.item);
            } else {
                counted.push(i.tagged.item);
            }
        }
        return Ok((counted, waiting));
    }
    let since = cfg
        .deposits_wait_since
        .as_deref()
        .and_then(|s| CivilDate::parse_ymd(s).ok());
    let Some(since) = since else {
        return Ok((items, Vec::new()));
    };
    if date > today || date < since || !items.iter().any(|i| i.delta > 0) {
        return Ok((items, Vec::new()));
    }
    // The clear keys of this account's items, in the same order as `items`.
    let keyed: Vec<(TaggedItem, String)> = keyed_items_on_date_lenient(cfg, date)
        .0
        .into_iter()
        .filter(|(t, _)| t.account_id == acc_id)
        .collect();
    let mut counted = Vec::new();
    let mut waiting = Vec::new();
    for (i, item) in items.into_iter().enumerate() {
        let cleared = keyed
            .get(i)
            .filter(|(t, _)| t.item == item)
            .is_some_and(|(_, key)| cfg.cleared_transactions.contains(key));
        if item.delta > 0 && !cleared {
            waiting.push(item);
        } else {
            counted.push(item);
        }
    }
    Ok((counted, waiting))
}

/// True for a deposit that is listed but doesn't count in the balances yet: its date has come
/// and it hasn't been marked cleared. The same test as `counted_items_for_account`, for one item
/// and its clear key.
pub fn deposit_is_waiting(
    cfg: &FinanceConfig,
    date: CivilDate,
    today: CivilDate,
    delta: Cents,
    key: &str,
) -> bool {
    let since = cfg
        .deposits_wait_since
        .as_deref()
        .and_then(|s| CivilDate::parse_ymd(s).ok());
    delta > 0
        && date <= today
        && since.is_some_and(|s| date >= s)
        && !cfg.cleared_transactions.iter().any(|k| k == key)
}

/// Deletes every one-off and every transfer, with their cleared marks and dismissed
/// reminders. Accounts and repeating rules stay, and so do the rules' cleared marks: without
/// those, past paychecks would go back to waiting and drop out of the balances. Returns how many
/// one-offs and transfers were deleted.
pub fn delete_all_transactions(cfg: &mut FinanceConfig) -> (usize, usize) {
    let counts = (cfg.one_off_items.len(), cfg.transfers.len());
    cfg.one_off_items.clear();
    cfg.transfers.clear();
    // A key is date|account|label|amount, and a one-off's label starts with its tag.
    let rule_key = |k: &String| {
        let label = k.splitn(3, '|').nth(2).unwrap_or("");
        !label.starts_with("[One-Off Deposit] ")
            && !label.starts_with("[One-Off Withdrawal] ")
            && !is_transfer_key(k)
    };
    cfg.cleared_transactions.retain(rule_key);
    prune_cleared_early(cfg);
    cfg.dismissed_reminders.retain(rule_key);
    counts
}

/// Every date problem in the whole config, listed once per rule (not once per day). This is
/// what the window's warning bar shows. It covers all rule types, one-off items, transfers
/// (whose dates are matched exactly, so a bad one would otherwise never fire and nobody
/// would know), skip dates, the anchor date and the reminder start date.
pub fn config_warnings(cfg: &FinanceConfig) -> Vec<ScheduleWarning> {
    let mut out = Vec::new();
    // Rule problems do not depend on the day, so any day will do.
    let any_day = CivilDate { year: 2000, month: 1, day: 1 };
    for acc in &cfg.accounts {
        out.extend(items_for_account_lenient(cfg, &acc.id, any_day).1);
    }
    for t in &cfg.transfers {
        if let Some(p) = required_date_problem("Date", &t.date) {
            out.push(ScheduleWarning {
                rule: format!("Transfer \"{}\"", t.name),
                problem: format!("{p}; it never happens until fixed"),
                rule_left_out: true,
            });
        }
    }
    if let Some(a) = &cfg.anchor_date {
        if let Some(p) = optional_date_problem("Anchor date", &Some(a.clone())) {
            out.push(ScheduleWarning {
                rule: "Anchor date".to_string(),
                problem: format!("{p}; today's date is used instead"),
                rule_left_out: false,
            });
        }
    }
    if let Some(s) = &cfg.reminders_since {
        if let Some(p) = optional_date_problem("Reminder start date", &Some(s.clone())) {
            out.push(ScheduleWarning {
                rule: "Bill reminders".to_string(),
                problem: format!("{p}; today's date is used instead"),
                rule_left_out: false,
            });
        }
    }
    out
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

/// The names of the rules and one-off items that use an account ("Phone Plan (Fixed
/// Payment)") and of the transfers that involve it ("Rainy day fund: Main to Savings"), in the
/// order the Agenda lists them. Used to show what removing the account would affect.
pub fn account_item_names(cfg: &FinanceConfig, acc_id: &str) -> (Vec<String>, Vec<String>) {
    let mut rules = Vec::new();
    macro_rules! names {
        ($v:expr, $kind:expr) => {
            for r in $v.iter().filter(|r| r.account_id == acc_id) {
                let name = r.name.trim();
                let name = if name.is_empty() { "(no name)" } else { name };
                rules.push(format!("{name} ({})", $kind));
            }
        };
    }
    names!(cfg.one_off_items, "One-Off");
    names!(cfg.monthly_incomes, "Monthly Income");
    names!(cfg.semimonthly_incomes, "Semimonthly Income");
    names!(cfg.weekly_incomes, "Weekly Income");
    names!(cfg.social_security_incomes, "Social Security");
    names!(cfg.fixed_payments, "Fixed Payment");
    names!(cfg.yearly_payments, "Yearly Payment");
    names!(cfg.semiannual_payments, "Semiannual Payment");
    names!(cfg.quarterly_payments, "Quarterly Payment");
    names!(cfg.biweekly_incomes, "Biweekly Income");
    names!(cfg.biweekly_payments, "Biweekly Payment");
    let transfers = cfg
        .transfers
        .iter()
        .filter(|t| t.from_account == acc_id || t.to_account == acc_id)
        .map(|t| {
            let route = format!(
                "{} to {}",
                account_name(cfg, &t.from_account),
                account_name(cfg, &t.to_account)
            );
            match t.name.trim() {
                "" => format!("Transfer: {route}"),
                n => format!("{n}: {route}"),
            }
        })
        .collect();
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
    while let Some(i) = cfg.transfers.iter().position(|t| t.from_account == acc_id || t.to_account == acc_id) {
        crate::marks::remove_transfer(cfg, i);
    }
    cfg.accounts.retain(|a| a.id != acc_id);
    if let Some(to) = &target {
        // Their cleared marks go along, or past paychecks would go back to waiting.
        crate::marks::move_account(cfg, acc_id, to);
    }
    Ok(RemovalReport {
        rules_affected: affected,
        transfers_deleted,
    })
}

/// A transfer only counts when both of its accounts exist. Otherwise money would leave one
/// account and arrive nowhere (or the reverse), and the forecast would be wrong.
pub fn transfer_is_valid(cfg: &FinanceConfig, t: &TransferRule) -> bool {
    let has = |id: &str| cfg.accounts.iter().any(|a| a.id == id);
    has(&t.from_account) && has(&t.to_account)
}

/// The clear key of one side of a transfer: the account it leaves (`out`) or the one it reaches.
/// Each bank shows it separately, so each side has its own. It holds the accounts' ids, not
/// their names, so renaming an account or the transfer doesn't lose the mark.
pub fn transfer_key(t: &TransferRule, out: bool, date: CivilDate) -> String {
    let (account, label, delta) = if out {
        (&t.from_account, format!("[Transfer out] {}", t.to_account), -t.amount)
    } else {
        (&t.to_account, format!("[Transfer in] {}", t.from_account), t.amount)
    };
    transaction_clear_key(&date.fmt_ymd(), account, &label, delta)
}

pub fn is_transfer_key(key: &str) -> bool {
    key.splitn(3, '|').nth(2).is_some_and(|l| l.starts_with("[Transfer out] ") || l.starts_with("[Transfer in] "))
}

/// The transfers dated `date`, each with the clear keys of its two sides (out, in). A second
/// identical one gets "#2", like other transactions.
fn transfers_with_keys(cfg: &FinanceConfig, date: CivilDate) -> Vec<(&TransferRule, [String; 2])> {
    let mut seen: std::collections::HashMap<String, u32> = Default::default();
    let mut numbered = |base: String| {
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        if *n == 1 { base } else { format!("{base}#{n}") }
    };
    cfg.transfers
        .iter()
        .filter(|t| same_day(&t.date, date) && transfer_is_valid(cfg, t))
        .map(|t| (t, [numbered(transfer_key(t, true, date)), numbered(transfer_key(t, false, date))]))
        .collect()
}

/// The two sides of each transfer dated `date`, as rows for the Transactions tab.
fn keyed_transfers_on_date(cfg: &FinanceConfig, date: CivilDate) -> Vec<(TaggedItem, String)> {
    let mut rows = Vec::new();
    for (t, [out, into]) in transfers_with_keys(cfg, date) {
        let name = match t.name.trim() {
            "" | "Transfer" => String::new(),
            name => format!(": {name}"),
        };
        let mut row = |account_id: &str, label: String, delta, key| {
            rows.push((TaggedItem { account_id: account_id.into(), item: ScheduledItem { label, delta, parts: Vec::new() } }, key));
        };
        row(&t.from_account, format!("[Transfer] Transfer to {}{name}", account_name(cfg, &t.to_account)), -t.amount, out);
        row(&t.to_account, format!("[Transfer] Transfer from {}{name}", account_name(cfg, &t.from_account)), t.amount, into);
    }
    rows
}

/// Everything on `date` that can be ticked on the Transactions tab: bills, deposits and
/// transfers, each with its clear key.
pub fn keyed_transactions_on_date(cfg: &FinanceConfig, date: CivilDate) -> Vec<(TaggedItem, String)> {
    let mut rows = keyed_items_on_date_lenient(cfg, date).0;
    rows.extend(keyed_transfers_on_date(cfg, date));
    rows
}

/// The sides of later transfers that were ticked early on `date`.
pub fn transfers_ticked_early_on(cfg: &FinanceConfig, date: CivilDate) -> Vec<(TaggedItem, String)> {
    let ymd = date.fmt_ymd();
    cfg.cleared_early
        .iter()
        .filter(|(k, day)| **day == ymd && is_transfer_key(k) && early_day(cfg, k).is_some())
        .filter_map(|(k, _)| keyed_transfers_on_date(cfg, key_date(k)?).into_iter().find(|(_, key)| key == k))
        .collect()
}

/// Transfers that count on `date`. That is their own date, or the day one of their sides was
/// ticked before it: both sides move together, so the total never changes. Dates are compared as
/// dates, so "2026-12-5" and "2026-12-05" are the same day; a transfer whose date is not valid
/// never matches (the window's warning bar reports it, see `config_warnings`).
pub fn transfers_on_date<'a>(cfg: &'a FinanceConfig, date: CivilDate) -> Vec<&'a TransferRule> {
    let mut dues = vec![date];
    let ymd = date.fmt_ymd();
    for (key, _) in cfg.cleared_early.iter().filter(|(k, day)| **day == ymd && is_transfer_key(k)) {
        dues.extend(key_date(key).filter(|d| !dues.contains(d)));
    }
    dues.into_iter()
        .flat_map(|due| transfers_with_keys(cfg, due).into_iter().map(move |(t, keys)| (due, t, keys)))
        .filter(|(due, _, keys)| {
            keys.iter().filter_map(|k| early_day(cfg, k)).min().unwrap_or(*due) == date
        })
        .map(|(_, t, _)| t)
        .collect()
}

/// " (early, due 2026-12-30)" for a transfer that counts on `date` because it was ticked before
/// its own date. Empty otherwise.
pub fn transfer_early_note(t: &TransferRule, date: CivilDate) -> String {
    match CivilDate::parse_ymd(&t.date) {
        Ok(due) if due != date => format!(" (early, due {})", due.fmt_ymd()),
        _ => String::new(),
    }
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

// ─── Config file version ────────────────────────────────────────────────────────────────

/// The format version a config file says it has: its `version` number, or 1 for the old files
/// that have none. An error if the field is there but is not a whole number, because then we
/// cannot tell which version wrote the file and must not guess.
pub fn file_version(v: &serde_json::Value) -> Result<u64, String> {
    match v.get("version") {
        None => Ok(1),
        Some(x) => x
            .as_u64()
            .ok_or_else(|| format!("its \"version\" field is {x}, which is not a whole number")),
    }
}

/// A config file written by a newer Cashdays than this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewerVersion {
    pub path: String,
    /// The version the file says it has.
    pub file_version: u64,
    /// The highest version this Cashdays understands (`CONFIG_VERSION`).
    pub supported_version: u32,
}

impl std::fmt::Display for NewerVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "The data file '{}' was saved by a newer version of Cashdays (file format version {}; \
             this version understands up to {}). It has not been opened and will not be changed. \
             Update Cashdays, or restore an older copy of the file.",
            self.path, self.file_version, self.supported_version
        )
    }
}

/// Why a config file could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// The file is from a newer Cashdays. Nothing was read beyond its version and nothing
    /// was changed.
    TooNew(NewerVersion),
    /// Anything else (unreadable, not valid JSON, unusable version field, ...).
    Other(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::TooNew(n) => n.fmt(f),
            ConfigError::Other(s) => f.write_str(s),
        }
    }
}

/// Refuses a config file whose version is higher than `CONFIG_VERSION`, or whose version
/// cannot be read. This is the first thing done with a file, before any upgrade, default or
/// write, so a newer file is never altered.
pub fn check_not_newer(v: &serde_json::Value, path: &str) -> Result<(), ConfigError> {
    let version = file_version(v)
        .map_err(|e| ConfigError::Other(format!("'{path}' cannot be used: {e}.")))?;
    if version > CONFIG_VERSION as u64 {
        return Err(ConfigError::TooNew(NewerVersion {
            path: path.to_string(),
            file_version: version,
            supported_version: CONFIG_VERSION,
        }));
    }
    Ok(())
}

/// A config read from text: the settings, and whether an old-format file was upgraded in
/// memory (the caller decides whether to write that back).
#[derive(Debug)]
pub struct ParsedConfig {
    pub cfg: FinanceConfig,
    pub migrated: bool,
}

/// Turns config-file text into settings: parse, refuse newer versions, upgrade old formats,
/// make sure every rule has an account. `path` is only used in messages.
pub fn parse_config_text(raw: &str, path: &str) -> Result<ParsedConfig, ConfigError> {
    let mut value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|e| ConfigError::Other(format!("Failed to parse '{path}': {e}")))?;
    check_not_newer(&value, path)?;
    let migrated = migrate_legacy_config(&mut value);
    adopt_legacy_balance(&mut value);
    let mut cfg: FinanceConfig = serde_json::from_value(value)
        .map_err(|e| ConfigError::Other(format!("Failed to parse '{path}': {e}")))?;
    cfg.ensure_accounts();
    cfg.font_scale = clamp_font_scale(cfg.font_scale);
    cfg.days_ahead = cfg.days_ahead.clamp(1, DAYS_AHEAD_MAX);
    Ok(ParsedConfig { cfg, migrated })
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
            parts: Vec::new(),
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

    // ─── Bad dates in rules ───────────────────────────────────────────────────────────

    fn d(y: i32, m: u32, day: u32) -> CivilDate {
        CivilDate::new(y, m, day).unwrap()
    }

    fn bad() -> Option<String> {
        Some("2".to_string())
    }

    /// (label, amount) pairs, for comparing what the scheduler produced.
    fn pairs(items: &[TaggedItem]) -> Vec<(String, Cents)> {
        items.iter().map(|t| (t.item.label.clone(), t.item.delta)).collect()
    }

    /// Default config plus a second bill on the 10th, so Dec 10 has two bills.
    fn cfg_with_water() -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.fixed_payments.push(FixedPaymentRule {
            account_id: "main".into(),
            name: "Water".into(),
            amount: 3_000,
            day_of_month: 10,
            from_date: None,
            to_date: None,
            skip_dates: Vec::new(),
        });
        cfg
    }

    #[test]
    fn a_bad_date_in_one_rule_does_not_hide_the_other_bills_that_day() {
        let mut cfg = cfg_with_water();
        cfg.fixed_payments[0].from_date = bad(); // Utilities, due Dec 10
        let date = d(2026, 12, 10);

        let (items, warnings) = items_for_account_lenient(&cfg, "main", date);
        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["[Fixed Payment] Water"], "the good bill is still there");
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].rule, "Fixed Payment \"Utilities / Internet\"");
        assert!(warnings[0].problem.contains("From date \"2\""), "{}", warnings[0]);
        assert!(warnings[0].rule_left_out);

        let (keyed, w) = keyed_items_on_date_lenient(&cfg, date);
        assert_eq!(keyed.len(), 1);
        assert_eq!(w.len(), 1);

        // The strict versions still refuse, and say which rule.
        let err = items_for_account(&cfg, "main", date).unwrap_err();
        assert!(err.contains("Utilities / Internet") && err.contains("From date"), "{err}");
        assert!(all_items_on_date(&cfg, date).is_err());
        assert!(keyed_items_on_date(&cfg, date).is_err());
    }

    #[test]
    fn leaving_out_a_bad_rule_is_exactly_like_deleting_it() {
        let mut with_bad = FinanceConfig::default();
        with_bad.biweekly_incomes[0].start_date = "13-13-13".into();
        let mut without = FinanceConfig::default();
        without.biweekly_incomes.clear();
        for i in 0..120 {
            let day = d(2026, 12, 1).add_days(i);
            let (a, wa) = all_items_on_date_lenient(&with_bad, day);
            let (b, wb) = all_items_on_date_lenient(&without, day);
            assert_eq!(pairs(&a), pairs(&b), "on {}", day.fmt_ymd());
            assert_eq!(wa.len(), 1);
            assert!(wb.is_empty());
        }
    }

    #[test]
    fn clear_keys_stay_the_same_when_another_rule_is_bad() {
        let mut cfg = cfg_with_water();
        let dup = cfg.fixed_payments[2].clone(); // Water (after Utilities and Phone)
        cfg.fixed_payments.push(dup); // two identical "Water" bills
        cfg.fixed_payments[0].to_date = Some("soon".into());
        let (keyed, warnings) = keyed_items_on_date_lenient(&cfg, d(2026, 12, 10));
        assert_eq!(warnings.len(), 1);
        let keys: Vec<&str> = keyed.iter().map(|(_, k)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "2026-12-10|main|[Fixed Payment] Water|-3000",
                "2026-12-10|main|[Fixed Payment] Water|-3000#2",
            ]
        );
    }

    /// One bad rule of every kind; each must be reported by name, in one list.
    #[test]
    fn every_kind_of_rule_reports_its_bad_date_by_name() {
        let mut cfg = FinanceConfig::default();
        cfg.monthly_incomes.clear();
        cfg.fixed_payments.clear();
        cfg.yearly_payments.clear();
        cfg.biweekly_incomes.clear();
        let a = || "main".to_string();
        cfg.monthly_incomes.push(MonthlyIncomeRule {
            account_id: a(), name: "m".into(), amount: 1, day_of_month: 1,
            from_date: Some("x".into()), to_date: None,
        });
        cfg.semimonthly_incomes.push(SemimonthlyIncomeRule {
            account_id: a(), name: "sm".into(), amount: 1, day_of_month_a: 1, day_of_month_b: 15,
            from_date: None, to_date: Some("2027-02-30".into()),
        });
        cfg.weekly_incomes.push(WeeklyIncomeRule {
            account_id: a(), name: "w".into(), amount: 1, start_date: "2026-13-01".into(),
            from_date: None, to_date: None,
        });
        cfg.social_security_incomes.push(SocialSecurityRule {
            account_id: a(), name: "ss".into(), amount: 1, birth_day: 5,
            payment_day_override: None, from_date: bad(), to_date: None,
        });
        cfg.fixed_payments.push(FixedPaymentRule {
            account_id: a(), name: "f".into(), amount: 1, day_of_month: 1,
            from_date: None, to_date: Some("2027/01/01".into()), skip_dates: Vec::new(),
        });
        cfg.yearly_payments.push(YearlyPaymentRule {
            account_id: a(), name: "y".into(), amount: 1, month: 1, day: 1,
            from_date: bad(), to_date: None,
                skip_dates: Vec::new(),
        });
        cfg.semiannual_payments.push(SemiannualPaymentRule {
            account_id: a(), name: "sa".into(), amount: 1, start_month: 1, day: 1,
            from_date: bad(), to_date: None,
                skip_dates: Vec::new(),
        });
        cfg.quarterly_payments.push(QuarterlyPaymentRule {
            account_id: a(), name: "q".into(), amount: 1, start_month: 1, day: 1,
            from_date: bad(), to_date: None,
                skip_dates: Vec::new(),
        });
        cfg.biweekly_incomes.push(BiweeklyIncomeRule {
            account_id: a(), name: "bi".into(), amount: 1, start_date: "".into(),
            from_date: None, to_date: None,
        });
        cfg.biweekly_payments.push(BiweeklyPaymentRule {
            account_id: a(), name: "bp".into(), amount: 1, start_date: "2026-02-30".into(),
            from_date: None, to_date: None,
                skip_dates: Vec::new(),
        });
        cfg.one_off_items.push(OneOffItem {
            account_id: a(), name: "o".into(), amount: -1, date: "tomorrow".into(),
            parts: Vec::new(),
        });

        let w = config_warnings(&cfg);
        for rule in [
            "Monthly Income \"m\"", "Semimonthly Income \"sm\"", "Weekly Income \"w\"",
            "Social Security \"ss\"", "Fixed Payment \"f\"", "Yearly Payment \"y\"",
            "Semiannual Payment \"sa\"", "Quarterly Payment \"q\"", "Biweekly Income \"bi\"",
            "Biweekly Payment \"bp\"", "One-Off item \"o\"",
        ] {
            assert_eq!(w.iter().filter(|x| x.rule == rule).count(), 1, "{rule}: {w:?}");
        }
        assert_eq!(w.len(), 11);
        assert!(w.iter().all(|x| x.rule_left_out));
        // None of them produces an item, and nothing panics, on any day.
        for i in 0..400 {
            let (items, _) = all_items_on_date_lenient(&cfg, d(2026, 1, 1).add_days(i));
            assert!(items.is_empty());
        }
    }

    #[test]
    fn a_bad_to_date_is_reported_even_when_the_from_date_already_rules_the_day_out() {
        let mut cfg = FinanceConfig::default();
        cfg.fixed_payments[0].from_date = Some("2030-01-01".into());
        cfg.fixed_payments[0].to_date = Some("garbage".into());
        // Dec 2026 is before the From date, which used to hide the problem.
        let (_, w) = items_for_account_lenient(&cfg, "main", d(2026, 12, 10));
        assert_eq!(w.len(), 1);
        assert!(w[0].problem.contains("To date \"garbage\""), "{}", w[0]);
    }

    #[test]
    fn empty_or_blank_from_and_to_are_fine() {
        let mut cfg = FinanceConfig::default();
        cfg.fixed_payments[0].from_date = Some(String::new());
        cfg.fixed_payments[0].to_date = Some("   ".into());
        cfg.monthly_incomes[0].from_date = Some(" 2026-01-01 ".into()); // spaces around a good date
        assert!(config_warnings(&cfg).is_empty());
        assert!(config_warnings(&FinanceConfig::default()).is_empty());
        assert!(items_for_account(&cfg, "main", d(2026, 12, 10)).is_ok());
    }

    #[test]
    fn transfer_and_skip_dates_match_as_dates_not_as_text() {
        let mut cfg = two_account_cfg(); // one transfer, dated 2026-12-05
        cfg.transfers[0].date = "2026-12-5".into();
        assert_eq!(transfers_on_date(&cfg, d(2026, 12, 5)).len(), 1);
        assert!(config_warnings(&cfg).is_empty());

        let mut cfg = FinanceConfig::default(); // Utilities is on the 10th
        cfg.fixed_payments[0].skip_dates = vec!["2027-1-10".into()];
        let jan10 = items_for_account(&cfg, "main", d(2027, 1, 10)).unwrap();
        assert!(jan10.iter().all(|i| !i.label.contains("Utilities")), "skipped");
        let feb10 = items_for_account(&cfg, "main", d(2027, 2, 10)).unwrap();
        assert!(feb10.iter().any(|i| i.label.contains("Utilities")), "other months unaffected");
    }

    #[test]
    fn a_bad_transfer_date_is_reported_and_never_fires() {
        let mut cfg = two_account_cfg();
        cfg.transfers[0].date = "soon".into();
        let w = config_warnings(&cfg);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].rule, "Transfer \"t\"");
        assert!(w[0].rule_left_out);
        for i in 0..60 {
            assert!(transfers_on_date(&cfg, d(2026, 12, 1).add_days(i)).is_empty());
        }
    }

    #[test]
    fn a_bad_skip_date_is_ignored_but_the_bill_still_counts() {
        let mut cfg = FinanceConfig::default();
        cfg.fixed_payments[0].skip_dates = vec!["nope".into()];
        // Not a rule left out, so even the strict version is happy and the bill is there.
        let items = items_for_account(&cfg, "main", d(2026, 12, 10)).unwrap();
        assert!(items.iter().any(|i| i.label.contains("Utilities")));
        let w = config_warnings(&cfg);
        assert_eq!(w.len(), 1);
        assert!(!w[0].rule_left_out);
        assert!(w[0].problem.contains("Skip date \"nope\""), "{}", w[0]);
    }

    #[test]
    fn bad_anchor_and_reminder_start_dates_are_reported() {
        let mut cfg = FinanceConfig::default();
        cfg.anchor_date = Some("01/12/2026".into());
        cfg.reminders_since = Some("soon".into());
        let w = config_warnings(&cfg);
        assert_eq!(w.len(), 2);
        assert!(w.iter().all(|x| !x.rule_left_out));
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.reminders_since = Some(String::new());
        assert!(config_warnings(&cfg).is_empty());
    }

    // ─── Config file version ──────────────────────────────────────────────────────────

    #[test]
    fn a_newer_file_is_refused_with_the_path_and_both_version_numbers() {
        let err = parse_config_text(r#"{"version": 3, "accounts": []}"#, "/data/finance_config.json")
            .unwrap_err();
        assert_eq!(
            err,
            ConfigError::TooNew(NewerVersion {
                path: "/data/finance_config.json".into(),
                file_version: 3,
                supported_version: CONFIG_VERSION,
            })
        );
        let text = err.to_string();
        assert!(text.contains("/data/finance_config.json"), "{text}");
        assert!(text.contains("version 3"), "{text}");
        assert!(text.contains("up to 2"), "{text}");
    }

    #[test]
    fn the_version_is_checked_before_anything_else_in_the_file_is_read() {
        // A future file may well contain things this version cannot parse.
        let weird = r#"{"version": 9, "monthly_incomes": "now a different shape", "amount": {}}"#;
        assert!(matches!(
            parse_config_text(weird, "p").unwrap_err(),
            ConfigError::TooNew(NewerVersion { file_version: 9, .. })
        ));
        let huge = r#"{"version": 99999999999}"#;
        assert!(matches!(
            parse_config_text(huge, "p").unwrap_err(),
            ConfigError::TooNew(NewerVersion { file_version: 99_999_999_999, .. })
        ));
    }

    #[test]
    fn current_and_older_files_still_load() {
        let now = parse_config_text(r#"{"version": 2}"#, "p").unwrap();
        assert!(!now.migrated);
        assert_eq!(now.cfg.version, 2);
        let old = parse_config_text(r#"{"version": 1, "starting_balance": 10.5}"#, "p").unwrap();
        assert!(old.migrated);
        assert_eq!(old.cfg.accounts[0].starting_balance, 1_050);
        let none = parse_config_text(r#"{"starting_balance": 10.5}"#, "p").unwrap();
        assert!(none.migrated, "no version at all means the old format");
        let default_text = serde_json::to_string(&FinanceConfig::default()).unwrap();
        assert!(!parse_config_text(&default_text, "p").unwrap().migrated);
    }

    #[test]
    fn a_text_size_outside_the_range_still_loads_and_is_clamped() {
        // (font_scale in the file, font_scale after loading)
        for (saved, loaded) in [
            ("0.8", 1.0),
            ("0.5", 1.0),
            ("1.0", 1.0),
            ("1.35", 1.35),
            ("2.3", 2.3),
            ("2.5", 2.3),
            ("9", 2.3),
        ] {
            let text = format!(r#"{{"version": 2, "font_scale": {saved}}}"#);
            let cfg = parse_config_text(&text, "p").unwrap().cfg;
            println!("font_scale {saved:>4} in the file loads as {:.2}", cfg.font_scale);
            assert_eq!(cfg.font_scale, loaded);
        }
        let missing = parse_config_text(r#"{"version": 2}"#, "p").unwrap().cfg;
        assert_eq!(missing.font_scale, 1.35, "no font_scale: the default");
        assert_eq!(clamp_font_scale(f32::NAN), 1.35);
    }

    #[test]
    fn account_item_names_lists_what_removing_an_account_affects() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo { id: "test".into(), name: "Test".into(), starting_balance: 0 });
        cfg.one_off_items.push(OneOffItem {
            account_id: "test".into(),
            name: "Test bill".into(),
            amount: -1200,
            date: "2026-12-20".into(),
            parts: Vec::new(),
        });
        cfg.fixed_payments[0].account_id = "test".into();
        cfg.transfers.push(TransferRule {
            name: String::new(),
            from_account: "main".into(),
            to_account: "test".into(),
            amount: 500,
            date: "2026-12-21".into(),
        });
        let (rules, transfers) = account_item_names(&cfg, "test");
        println!("Account Test is used by: {rules:?}; transfers: {transfers:?}");
        assert_eq!(rules.len(), account_usage(&cfg, "test").0);
        assert_eq!(rules[0], "Test bill (One-Off)");
        assert!(rules[1].ends_with("(Fixed Payment)"));
        assert_eq!(transfers, ["Transfer: Main to Test"]);
        let (main_rules, _) = account_item_names(&cfg, "main");
        assert!(!main_rules.iter().any(|r| r.contains("Test bill")));
    }

    #[test]
    fn hide_net_and_calendar_journal_are_saved_with_safe_defaults() {
        // A file from before these settings existed: Net shown, empty dates hidden.
        let old = parse_config_text(r#"{"version": 2}"#, "p").unwrap().cfg;
        println!(
            "old file: hide_net_column {}, calendar_journal {}, journal_show_empty_dates {}",
            old.hide_net_column, old.calendar_journal, old.journal_show_empty_dates
        );
        assert!(!old.hide_net_column && !old.calendar_journal && !old.journal_show_empty_dates);
        let mut cfg = FinanceConfig::default();
        cfg.hide_net_column = true;
        cfg.calendar_journal = true;
        cfg.journal_show_empty_dates = true;
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        let back = parse_config_text(&text, "p").unwrap().cfg;
        println!(
            "set true / true / true, loaded {} / {} / {} (Journal view is never saved)",
            back.hide_net_column, back.calendar_journal, back.journal_show_empty_dates
        );
        assert!(back.hide_net_column && back.journal_show_empty_dates);
        assert!(!text.contains("calendar_journal") && !back.calendar_journal);
        // A file written by the earlier Develop build, which saved Journal view, still loads
        // and starts with the grid.
        let earlier = parse_config_text(r#"{"version": 2, "calendar_journal": true}"#, "p")
            .unwrap()
            .cfg;
        println!("file with \"calendar_journal\": true loads with calendar_journal {}", earlier.calendar_journal);
        assert!(!earlier.calendar_journal);
    }

    #[test]
    fn deposits_wait_since_is_filled_in_once_and_saved() {
        let mut cfg = FinanceConfig::default();
        let today = CivilDate::new(2026, 12, 14).unwrap();
        assert!(seed_deposits_wait(&mut cfg, today));
        assert_eq!(cfg.deposits_wait_since.as_deref(), Some("2026-12-14"));
        // A later start leaves the first day alone.
        assert!(!seed_deposits_wait(&mut cfg, CivilDate::new(2027, 1, 5).unwrap()));
        assert_eq!(cfg.deposits_wait_since.as_deref(), Some("2026-12-14"));
        println!("First run fills in 2026-12-14; a run on 2027-01-05 keeps it");
    }

    #[test]
    fn deposits_wait_since_is_saved_and_off_in_old_files() {
        let old = parse_config_text(r#"{"version": 2}"#, "p").unwrap().cfg;
        assert_eq!(old.deposits_wait_since, None);
        let mut cfg = FinanceConfig::default();
        cfg.deposits_wait_since = Some("2026-12-14".into());
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        let back = parse_config_text(&text, "p").unwrap().cfg;
        println!("old file: {:?}; saved and loaded: {:?}", old.deposits_wait_since, back.deposits_wait_since);
        assert_eq!(back.deposits_wait_since.as_deref(), Some("2026-12-14"));
    }


    #[test]
    fn days_ahead_and_show_every_day_are_saved_with_safe_defaults() {
        // A file from before these settings existed: Days Ahead 45, Show every day off.
        let old = parse_config_text(r#"{"version": 2}"#, "p").unwrap().cfg;
        println!("old file: days_ahead {}, show_every_day {}", old.days_ahead, old.show_every_day);
        assert_eq!((old.days_ahead, old.show_every_day), (45, false));
        // Saved values come back.
        let mut cfg = FinanceConfig::default();
        cfg.days_ahead = 400;
        cfg.show_every_day = true;
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        let back = parse_config_text(&text, "p").unwrap().cfg;
        println!("saved 400 / true, loaded {} / {}", back.days_ahead, back.show_every_day);
        assert_eq!((back.days_ahead, back.show_every_day), (400, true));
        assert_eq!(back, cfg, "everything else comes back unchanged too");
        // Hand-edited nonsense is brought into range.
        for (saved, loaded) in [("0", 1), ("-5", 1), ("99999", DAYS_AHEAD_MAX)] {
            let text = format!(r#"{{"version": 2, "days_ahead": {saved}}}"#);
            assert_eq!(parse_config_text(&text, "p").unwrap().cfg.days_ahead, loaded);
        }
    }

    #[test]
    fn a_version_field_that_is_not_a_whole_number_is_not_guessed_at() {
        for text in [
            r#"{"version": "3"}"#,
            r#"{"version": 2.5}"#,
            r#"{"version": -1}"#,
            r#"{"version": null}"#,
            r#"{"version": [3]}"#,
        ] {
            match parse_config_text(text, "p").unwrap_err() {
                ConfigError::Other(msg) => assert!(msg.contains("version"), "{msg}"),
                other => panic!("{text}: {other:?}"),
            }
        }
    }

    #[test]
    fn every_kind_of_bill_can_skip_a_date() {
        for (kind, when, due, later) in [
            ("fixed_payments", r#""day_of_month": 31"#, "2027-02-28", "2027-03-31"),
            ("yearly_payments", r#""month": 2, "day": 10"#, "2027-02-10", "2028-02-10"),
            ("semiannual_payments", r#""start_month": 2, "day": 10"#, "2027-02-10", "2027-08-10"),
            ("quarterly_payments", r#""start_month": 2, "day": 10"#, "2027-02-10", "2027-05-10"),
            ("biweekly_payments", r#""start_date": "2027-01-27""#, "2027-02-10", "2027-02-24"),
        ] {
            let file = |skips: &str| {
                let text = format!(
                    r#"{{"version": 2, "accounts": [{{"id": "main", "name": "Main", "starting_balance": 0}}],
                        "{kind}": [{{"account_id": "main", "name": "Bill", "amount": 500, {when}{skips}}}]}}"#
                );
                parse_config_text(&text, "p").unwrap().cfg
            };
            let on = |cfg: &FinanceConfig, d: &str| {
                items_for_account(cfg, "main", CivilDate::parse_ymd(d).unwrap()).unwrap().iter().filter(|i| i.label.ends_with("] Bill")).count()
            };
            // Written with and without leading zeros, like every other date.
            let skipped = file(&format!(r#", "skip_dates": ["{}"]"#, due.replace("-0", "-")));
            let plain = file("");
            println!("{kind}: due {due}; with the skip {}, {later} {}", on(&skipped, due), on(&skipped, later));
            assert_eq!((on(&plain, due), on(&plain, later)), (1, 1));
            assert_eq!((on(&skipped, due), on(&skipped, later)), (0, 1), "{kind}: only that one date");

            let text = serde_json::to_string(&skipped).unwrap();
            assert_eq!(parse_config_text(&text, "p").unwrap().cfg, skipped, "{kind}: saved and loaded again");
            if kind != "fixed_payments" {
                let text = serde_json::to_string(&plain).unwrap();
                assert!(!text.contains("skip_dates"), "{kind}: no skips, so the file is as it was");
            }

            let bad = file(r#", "skip_dates": ["nope"]"#);
            let w = config_warnings(&bad);
            assert!(w.len() == 1 && !w[0].rule_left_out && w[0].problem.contains("this skip is ignored"), "{w:?}");
            assert_eq!(on(&bad, due), 1, "{kind}: a bad skip date doesn't stop the bill");
        }
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    fn part(name: &str, amount: Cents) -> SplitPart {
        SplitPart { name: name.into(), amount }
    }

    /// One $100.00 trip to Walmart on Dec 5, from an account that starts at $1,000.
    fn walmart(parts: Vec<SplitPart>) -> FinanceConfig {
        let mut cfg = FinanceConfig { anchor_date: Some("2026-12-01".into()), ..Default::default() };
        cfg.monthly_incomes.clear();
        cfg.fixed_payments.clear();
        cfg.biweekly_incomes.clear();
        cfg.accounts[0].starting_balance = 100_000;
        cfg.one_off_items = vec![OneOffItem {
            account_id: "main".into(),
            name: "Walmart".into(),
            amount: -10_000,
            date: "2026-12-05".into(),
            parts,
        }];
        cfg
    }

    fn splits() -> Vec<(&'static str, Vec<SplitPart>)> {
        vec![
            ("not split", vec![]),
            ("partly split", vec![part("Groceries", 6_210), part("Household", 2_540)]),
            ("split too far", vec![part("Groceries", 6_210), part("Household", 9_000)]),
        ]
    }

    #[test]
    fn a_split_never_changes_balances_ticks_or_the_bank_check() {
        let today = CivilDate::new(2026, 12, 7).unwrap();
        let start = CivilDate::new(2026, 12, 1).unwrap();
        let day = CivilDate::new(2026, 12, 5).unwrap();
        for (what, parts) in splits() {
            let mut cfg = walmart(parts);
            let keys: Vec<String> = keyed_transactions_on_date(&cfg, day).into_iter().map(|(_, k)| k).collect();
            assert_eq!(keys, ["2026-12-05|main|[One-Off Withdrawal] Walmart|-10000"]);
            let rows = crate::ledger::project_account_balances(&cfg, &cfg.accounts[0], today, start, 10).unwrap();
            assert_eq!(rows[4].notes, ["[One-Off Withdrawal] Walmart (-100.00)"]);
            set_cleared(&mut cfg, &keys[0], true, today);
            let bank = crate::bank::bank_check(&cfg, "main", today).unwrap();
            println!("{what:<14}: 1 row to tick, balance {}, the bank should show {}", fmt_dollars(rows[10].ending_balance), fmt_dollars(bank.expected));
            assert_eq!((rows[10].ending_balance, bank.expected), (90_000, 90_000));
        }
    }

    #[test]
    fn what_is_left_and_what_a_search_counts() {
        let day = CivilDate::new(2026, 12, 5).unwrap();
        let count = |cfg: &FinanceConfig, search: &str| {
            let (item, _) = items_for_account_lenient(cfg, "main", day);
            search_amount("Walmart", &item[0], |name| name.to_lowercase().contains(search))
        };
        for ((what, parts), (note, groceries, both)) in splits().into_iter().zip([
            (None, None, None),
            (Some("Groceries $62.10, Household $25.40, Not split $12.50"), Some(-6_210), Some(-8_750)),
            (Some("Groceries $62.10, Household $90.00, $52.10 too much"), Some(-6_210), Some(-10_000)),
        ]) {
            let cfg = walmart(parts.clone());
            let got = split_note(-10_000, &parts);
            println!("{what:<14}: {}", got.as_deref().unwrap_or("(no second line)"));
            assert_eq!(got.as_deref(), note);
            assert_eq!(count(&cfg, "groceries"), groceries);
            assert_eq!(count(&cfg, "o"), both, "two parts match: both, but never more than was paid");
            assert_eq!(count(&cfg, "walmart"), Some(-10_000), "the store's name: all of it");
            assert_eq!(count(&cfg, "dentist"), None);
        }
        let mut refund = walmart(vec![part("Groceries", 1_500)]);
        refund.one_off_items[0].amount = 4_000;
        assert_eq!(count(&refund, "groceries"), Some(1_500), "a deposit counts as a deposit");
        // "Walmart groceries" with a groceries part: the part decides, not the name.
        let item = ScheduledItem { label: String::new(), delta: -10_000, parts: vec![part("Groceries", 6_210)] };
        assert_eq!(search_amount("Walmart groceries", &item, |n| n.to_lowercase().contains("groceries")), Some(-6_210));
    }

    #[test]
    fn the_data_file_changes_only_when_something_is_split() {
        let old = r#"{"version": 2, "accounts": [{"id": "main", "name": "Main", "starting_balance": 100000}],
            "one_off_items": [{"account_id": "main", "name": "Walmart", "amount": -10000, "date": "2026-12-05"}]}"#;
        let cfg = parse_config_text(old, "p").unwrap().cfg;
        assert!(cfg.one_off_items[0].parts.is_empty());
        let text = serde_json::to_string(&cfg).unwrap();
        assert!(!text.contains("parts"));
        println!("A file from before splits opens, and is saved without \"parts\"");

        let cfg = walmart(vec![part("Groceries", 6_210)]);
        let text = serde_json::to_string(&cfg).unwrap();
        assert!(text.contains(r#""parts":[{"name":"Groceries","amount":6210}]"#));
        assert_eq!(parse_config_text(&text, "p").unwrap().cfg, cfg);
        println!("A split is saved and comes back the same");
    }

    #[test]
    fn editing_the_parts_keeps_the_tick() {
        let today = CivilDate::new(2026, 12, 7).unwrap();
        // Two trips for the same amount on the same day: one ticked, then both.
        for ticks in [1, 2] {
            let mut cfg = walmart(vec![]);
            let twin = cfg.one_off_items[0].clone();
            cfg.one_off_items.push(twin);
            let key = "2026-12-05|main|[One-Off Withdrawal] Walmart|-10000";
            cfg.cleared_transactions = vec![key.to_string(), format!("{key}#2")][..ticks].to_vec();
            let mut keeper = crate::marks::MarkKeeper::default();
            for amount in [0, 6, 62, 6_210] {
                let before = cfg.clone();
                cfg.one_off_items[1].parts = vec![part("Groceries", amount)];
                keeper.follow(&before, &mut cfg, today);
                assert_eq!(cfg.cleared_transactions.len(), ticks);
            }
            println!("{ticks} of 2 ticked, parts typed in: still {} ticked", cfg.cleared_transactions.len());
        }
    }
}
