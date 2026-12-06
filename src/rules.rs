use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::calendar::CivilDate;

fn default_font_color() -> [u8; 3] {
    [0x7c, 0xc8, 0xff]
}

fn default_font_scale() -> f32 {
    1.35
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinanceConfig {
    pub starting_balance: f64,
    #[serde(default)]
    pub low_balance_threshold: f64,
    #[serde(default)]
    pub anchor_date: Option<String>,
    #[serde(default)]
    pub track_today: bool,
    #[serde(default)]
    pub cleared_transactions: HashSet<String>, // NEW: Tracks cleared items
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
    #[serde(default = "default_font_color")]
    pub font_color: [u8; 3],
    #[serde(default = "default_font_scale")]
    pub font_scale: f32,
}

impl Default for FinanceConfig {
    fn default() -> Self {
        Self {
            starting_balance: 1200.00,
            low_balance_threshold: 0.0,
            anchor_date: None,
            track_today: false,
            cleared_transactions: HashSet::new(),
            monthly_incomes: vec![MonthlyIncomeRule {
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
                    name: "Utilities / Internet".to_string(),
                    amount: 145.00,
                    day_of_month: 10,
                    from_date: None,
                    to_date: None,
                },
                FixedPaymentRule {
                    name: "Phone Plan".to_string(),
                    amount: 25.00,
                    day_of_month: 20,
                    from_date: None,
                    to_date: None,
                },
            ],
            yearly_payments: vec![YearlyPaymentRule {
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
                name: "Biweekly Paycheck".to_string(),
                amount: 950.00,
                start_date: "2026-12-11".to_string(),
                from_date: None,
                to_date: None,
            }],
            biweekly_payments: Vec::new(),
            social_security_incomes: Vec::new(),
            one_off_items: Vec::new(),
            font_color: default_font_color(),
            font_scale: default_font_scale(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthlyIncomeRule {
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
    pub name: String,
    pub amount: f64,
    pub day_of_month: u32,
    #[serde(default)]
    pub from_date: Option<String>,
    #[serde(default)]
    pub to_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YearlyPaymentRule {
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
    pub name: String,
    pub amount: f64,
    pub date: String,
}

#[derive(Debug, Clone)]
pub struct ScheduledItem {
    pub label: String,
    pub name: String,
    pub delta: f64,
}

pub fn ss_wednesday_ordinal(birth_day: u32) -> u32 {
    match birth_day {
        1..=10 => 2,
        11..=20 => 3,
        _ => 4,
    }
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

pub fn items_on_date(cfg: &FinanceConfig, date: CivilDate) -> Result<Vec<ScheduledItem>, String> {
    let mut items = Vec::new();

    for r in &cfg.monthly_incomes {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let scheduled = CivilDate::clamped(date.year, date.month, r.day_of_month);
        if scheduled == date {
            items.push(ScheduledItem {
                label: format!("[Monthly Income] {}", r.name),
                name: r.name.clone(),
                delta: r.amount.abs(),
            });
        }
    }

    for r in &cfg.semimonthly_incomes {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let a = CivilDate::clamped(date.year, date.month, r.day_of_month_a);
        let b = CivilDate::clamped(date.year, date.month, r.day_of_month_b);
        let fires = (a == date) || (b == date && b != a);
        if fires {
            items.push(ScheduledItem {
                label: format!("[Semimonthly Income] {}", r.name),
                name: r.name.clone(),
                delta: r.amount.abs(),
            });
        }
    }

    for r in &cfg.weekly_incomes {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let anchor = CivilDate::parse_ymd(&r.start_date)?;
        let diff_days = date.to_days() - anchor.to_days();
        if diff_days >= 0 && diff_days % 7 == 0 {
            items.push(ScheduledItem {
                label: format!("[Weekly Income] {}", r.name),
                name: r.name.clone(),
                delta: r.amount.abs(),
            });
        }
    }

    for r in &cfg.social_security_incomes {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let fires = if let Some(override_day) = r.payment_day_override {
            let scheduled = CivilDate::clamped(date.year, date.month, override_day);
            scheduled == date
        } else {
            if date.weekday_sun0() != 3 { false } else {
                let ordinal = (date.day - 1) / 7 + 1;
                ordinal == ss_wednesday_ordinal(r.birth_day)
            }
        };
        if fires {
            items.push(ScheduledItem {
                label: format!("[Social Security] {}", r.name),
                name: r.name.clone(),
                delta: r.amount.abs(),
            });
        }
    }

    for r in &cfg.fixed_payments {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let scheduled = CivilDate::clamped(date.year, date.month, r.day_of_month);
        if scheduled == date {
            items.push(ScheduledItem {
                label: format!("[Fixed Payment] {}", r.name),
                name: r.name.clone(),
                delta: -r.amount.abs(),
            });
        }
    }

    for r in &cfg.yearly_payments {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        if r.month == date.month {
            let scheduled = CivilDate::clamped(date.year, r.month, r.day);
            if scheduled == date {
                items.push(ScheduledItem {
                    label: format!("[Yearly Payment] {}", r.name),
                    name: r.name.clone(),
                    delta: -r.amount.abs(),
                });
            }
        }
    }

    for r in &cfg.semiannual_payments {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let diff = (date.month as i32 - r.start_month.clamp(1, 12) as i32).rem_euclid(6);
        if diff == 0 {
            let scheduled = CivilDate::clamped(date.year, date.month, r.day);
            if scheduled == date {
                items.push(ScheduledItem {
                    label: format!("[Semiannual Payment] {}", r.name),
                    name: r.name.clone(),
                    delta: -r.amount.abs(),
                });
            }
        }
    }

    for r in &cfg.quarterly_payments {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let diff = (date.month as i32 - r.start_month.clamp(1, 12) as i32).rem_euclid(3);
        if diff == 0 {
            let scheduled = CivilDate::clamped(date.year, date.month, r.day);
            if scheduled == date {
                items.push(ScheduledItem {
                    label: format!("[Quarterly Payment] {}", r.name),
                    name: r.name.clone(),
                    delta: -r.amount.abs(),
                });
            }
        }
    }

    for r in &cfg.biweekly_incomes {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let anchor = CivilDate::parse_ymd(&r.start_date)?;
        let diff_days = date.to_days() - anchor.to_days();
        if diff_days >= 0 && diff_days % 14 == 0 {
            items.push(ScheduledItem {
                label: format!("[Biweekly Income] {}", r.name),
                name: r.name.clone(),
                delta: r.amount.abs(),
            });
        }
    }

    for r in &cfg.biweekly_payments {
        if !date_in_window(date, &r.from_date, &r.to_date)? { continue; }
        let anchor = CivilDate::parse_ymd(&r.start_date)?;
        let diff_days = date.to_days() - anchor.to_days();
        if diff_days >= 0 && diff_days % 14 == 0 {
            items.push(ScheduledItem {
                label: format!("[Biweekly Payment] {}", r.name),
                name: r.name.clone(),
                delta: -r.amount.abs(),
            });
        }
    }

    for item in &cfg.one_off_items {
        let dt = CivilDate::parse_ymd(&item.date)?;
        if dt == date {
            let tag = if item.amount >= 0.0 { "[One-Off Deposit]" } else { "[One-Off Withdrawal]" };
            items.push(ScheduledItem {
                label: format!("{tag} {}", item.name),
                name: item.name.clone(),
                delta: item.amount,
            });
        }
    }

    Ok(items)
}