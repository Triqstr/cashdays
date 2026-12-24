//! Bill reminders: which bills are due, the text for the banner and notifications, and the
//! hourly notification schedule. Sending notifications and the system-tray icon live in the
//! desktop program (`desktop_reminders.rs`), not here.
//!
//! Assumptions (change the constants below to adjust):
//! * A bill is any scheduled withdrawal (fixed, yearly, quarterly, semiannual and biweekly
//!   payments, one-off withdrawals). Transfers and income never trigger reminders.
//! * Reminders start `LEAD_DAYS` before the due date and last until the bill is dismissed or
//!   marked cleared on the Transactions tab (looking back at most `LOOKBACK_DAYS`).

use std::time::{Duration, Instant};

use crate::calendar::CivilDate;
use crate::money::{fmt_dollars, Cents};
use crate::rules::{keyed_items_on_date_lenient, FinanceConfig};

/// Start reminding this many days before the due date (1 = the day before).
pub const LEAD_DAYS: i64 = 1;
/// An undismissed, uncleared bill stays on the reminder line for at most this many days.
const LOOKBACK_DAYS: i64 = 30;
/// Desktop notifications repeat this often until the reminder is dismissed.
pub const NOTIFY_INTERVAL: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq)]
pub struct DueBill {
    pub date: CivilDate,
    pub name: String,
    /// Positive cents.
    pub amount: Cents,
    /// Same key format as `cleared_transactions`.
    pub key: String,
}

/// First run with this feature: only bills from today on get reminders, so old bills
/// don't flood you. Returns true if the config changed.
pub fn seed_since(cfg: &mut FinanceConfig, today: CivilDate) -> bool {
    if cfg.reminders_since.is_none() {
        cfg.reminders_since = Some(today.fmt_ymd());
        true
    } else {
        false
    }
}

/// Bills that currently need a reminder, oldest first. A rule with an invalid date is left
/// out (see `rules::config_warnings`); it never hides the other bills.
pub fn due_bills(cfg: &FinanceConfig, today: CivilDate) -> Vec<DueBill> {
    let since = cfg
        .reminders_since
        .as_deref()
        .and_then(|s| CivilDate::parse_ymd(s).ok())
        .unwrap_or(today);
    let floor = today.add_days(-LOOKBACK_DAYS);
    let start = if since > floor { since } else { floor };
    let end = today.add_days(LEAD_DAYS);

    let mut out = Vec::new();
    let mut d = start;
    while d <= end {
        {
            // A rule with a bad date is left out; the other bills that day still count.
            // (The window's warning bar tells the user about the bad rule.)
            let (items, _warnings) = keyed_items_on_date_lenient(cfg, d);
            for (t, key) in items {
                if t.item.delta >= 0 {
                    continue;
                }
                if cfg.cleared_transactions.contains(&key)
                    || cfg.dismissed_reminders.contains(&key)
                {
                    continue;
                }
                let name = match t.item.label.find("] ") {
                    Some(p) => t.item.label[p + 2..].to_string(),
                    None => t.item.label.clone(),
                };
                out.push(DueBill {
                    date: d,
                    name,
                    amount: -t.item.delta,
                    key,
                });
            }
        }
        d = d.add_days(1);
    }
    out
}

/// Dismisses every bill in `bills` and forgets dismissals that are too old to matter.
pub fn dismiss_all(cfg: &mut FinanceConfig, bills: &[DueBill], today: CivilDate) {
    for b in bills {
        if !cfg.dismissed_reminders.contains(&b.key) {
            cfg.dismissed_reminders.push(b.key.clone());
        }
    }
    let cutoff = today.add_days(-(LOOKBACK_DAYS * 2));
    cfg.dismissed_reminders.retain(|k| {
        k.split('|')
            .next()
            .and_then(|d| CivilDate::parse_ymd(d).ok())
            .map_or(true, |d| d >= cutoff)
    });
}

fn when(date: CivilDate, today: CivilDate) -> String {
    match date.to_days() - today.to_days() {
        0 => "due today".to_string(),
        1 => "due tomorrow".to_string(),
        d if d < 0 => format!("was due {}", date.fmt_ymd()),
        _ => format!("due {}", date.fmt_ymd()),
    }
}

/// One line for the banner and the notification body.
pub fn summary_line(bills: &[DueBill], today: CivilDate) -> String {
    let mut parts: Vec<String> = bills
        .iter()
        .take(3)
        .map(|b| format!("{} {} ({})", b.name, fmt_dollars(b.amount), when(b.date, today)))
        .collect();
    if bills.len() > 3 {
        parts.push(format!("+{} more", bills.len() - 3));
    }
    parts.join("; ")
}

/// Decides when a notification is due: right away when bills appear, then once per interval,
/// and starts over once everything is dismissed.
pub struct HourlyGate {
    last: Option<Instant>,
    interval: Duration,
}

impl HourlyGate {
    pub fn new(interval: Duration) -> Self {
        Self {
            last: None,
            interval,
        }
    }

    pub fn due(&mut self, now: Instant, has_bills: bool) -> bool {
        if !has_bills {
            self.last = None;
            return false;
        }
        match self.last {
            Some(t) if now.duration_since(t) < self.interval => false,
            _ => {
                self.last = Some(now);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> CivilDate {
        CivilDate::new(y, m, day).unwrap()
    }

    /// Default config: Utilities $145 on the 10th, Phone $25 on the 20th, yearly $240 on Mar 15.
    fn cfg_since(date: CivilDate) -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.reminders_since = Some(date.fmt_ymd());
        cfg
    }

    #[test]
    fn bill_appears_the_day_before_and_stays_until_dismissed() {
        let cfg = cfg_since(d(2026, 12, 1));
        // Two days before: nothing yet.
        assert!(due_bills(&cfg, d(2026, 12, 8)).is_empty());
        // Day before: Utilities shows up.
        let bills = due_bills(&cfg, d(2026, 12, 9));
        assert_eq!(bills.len(), 1);
        assert_eq!(bills[0].name, "Utilities / Internet");
        assert_eq!(bills[0].amount, 14_500);
        assert_eq!(
            summary_line(&bills, d(2026, 12, 9)),
            "Utilities / Internet $145.00 (due tomorrow)"
        );
        // Still there after the due date passes (that's the "until dismissed" part).
        let later = due_bills(&cfg, d(2026, 12, 12));
        assert_eq!(later.len(), 1);
        assert!(summary_line(&later, d(2026, 12, 12)).contains("was due 2026-12-10"));
    }

    #[test]
    fn income_and_transfers_never_remind() {
        let cfg = cfg_since(d(2026, 12, 1));
        // Dec 11 has the biweekly paycheck only.
        assert!(due_bills(&cfg, d(2026, 12, 10))
            .iter()
            .all(|b| b.name != "Biweekly Paycheck"));
        assert!(due_bills(&cfg, d(2027, 1, 1))
            .iter()
            .all(|b| b.name != "Monthly Pension / Stipend"));
    }

    #[test]
    fn dismissing_or_clearing_removes_the_bill() {
        let mut cfg = cfg_since(d(2026, 12, 1));
        let today = d(2026, 12, 9);
        let bills = due_bills(&cfg, today);
        assert_eq!(bills.len(), 1);

        // Marked cleared on the Transactions tab.
        let mut cleared = cfg.clone();
        cleared.cleared_transactions.push(bills[0].key.clone());
        assert!(due_bills(&cleared, today).is_empty());

        // Dismissed with the button.
        dismiss_all(&mut cfg, &bills, today);
        assert!(due_bills(&cfg, today).is_empty());
        assert_eq!(cfg.dismissed_reminders, vec![bills[0].key.clone()]);
        // Dismissing twice doesn't duplicate.
        dismiss_all(&mut cfg, &bills, today);
        assert_eq!(cfg.dismissed_reminders.len(), 1);
    }

    #[test]
    fn old_bills_before_the_start_date_are_ignored() {
        // Feature switched on Dec 9: the unpaid Nov 10 bill must not appear.
        let cfg = cfg_since(d(2026, 12, 9));
        let bills = due_bills(&cfg, d(2026, 12, 9));
        assert!(bills.iter().all(|b| b.date >= d(2026, 12, 9)));
    }

    #[test]
    fn one_off_withdrawals_count_and_old_dismissals_are_pruned() {
        let mut cfg = cfg_since(d(2026, 12, 1));
        cfg.one_off_items.push(crate::rules::OneOffItem {
            account_id: "main".into(),
            name: "Dentist".into(),
            amount: -9_900,
            date: "2026-12-09".into(),
            parts: Vec::new(),
        });
        let bills = due_bills(&cfg, d(2026, 12, 9));
        assert!(bills.iter().any(|b| b.name == "Dentist" && b.amount == 9_900));
        cfg.dismissed_reminders.push("2026-01-05|main|[Fixed Payment] Old|-100".into());
        dismiss_all(&mut cfg, &bills, d(2026, 12, 9));
        assert!(!cfg.dismissed_reminders.iter().any(|k| k.contains("Old")));
    }

    #[test]
    fn summary_shortens_long_lists() {
        let bills: Vec<DueBill> = (0..5)
            .map(|i| DueBill {
                date: d(2026, 12, 10),
                name: format!("Bill {i}"),
                amount: 1_000,
                key: format!("k{i}"),
            })
            .collect();
        let s = summary_line(&bills, d(2026, 12, 10));
        assert!(s.contains("Bill 0") && s.contains("Bill 2") && !s.contains("Bill 3"));
        assert!(s.ends_with("+2 more"));
    }

    #[test]
    fn notifications_repeat_hourly_until_dismissed() {
        let mut gate = HourlyGate::new(Duration::from_secs(3600));
        let t0 = Instant::now();
        assert!(gate.due(t0, true), "first notification is immediate");
        assert!(!gate.due(t0 + Duration::from_secs(1800), true));
        assert!(!gate.due(t0 + Duration::from_secs(3599), true));
        assert!(gate.due(t0 + Duration::from_secs(3600), true), "repeats after an hour");
        assert!(!gate.due(t0 + Duration::from_secs(3700), true));
        // Dismissed: stops, and a new bill notifies again right away.
        assert!(!gate.due(t0 + Duration::from_secs(3800), false));
        assert!(gate.due(t0 + Duration::from_secs(3900), true));
    }

    #[test]
    fn two_identical_bills_are_cleared_separately() {
        let mut cfg = cfg_since(d(2026, 12, 1));
        let dup = cfg.fixed_payments[0].clone();
        cfg.fixed_payments.push(dup);
        let today = d(2026, 12, 9);
        let bills = due_bills(&cfg, today);
        assert_eq!(bills.len(), 2);
        assert_ne!(bills[0].key, bills[1].key);
        // Marking one cleared leaves the other reminder in place.
        cfg.cleared_transactions.push(bills[0].key.clone());
        let left = due_bills(&cfg, today);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].key, bills[1].key);
    }

    #[test]
    fn banner_and_notification_switches_default_on_even_for_old_configs() {
        assert!(FinanceConfig::default().bill_banner_enabled);
        assert!(FinanceConfig::default().bill_notifications_enabled);
        // A config saved before these options existed has no such keys: both stay on.
        let old: FinanceConfig = serde_json::from_str("{\"version\": 2}").unwrap();
        assert!(old.bill_banner_enabled && old.bill_notifications_enabled);
        // Explicitly off is remembered.
        let off: FinanceConfig = serde_json::from_str(
            "{\"version\": 2, \"bill_banner_enabled\": false, \"bill_notifications_enabled\": false}",
        )
        .unwrap();
        assert!(!off.bill_banner_enabled && !off.bill_notifications_enabled);
    }

    #[test]
    fn seeding_sets_the_start_date_once() {
        let mut cfg = FinanceConfig::default();
        assert!(seed_since(&mut cfg, d(2026, 12, 8)));
        assert_eq!(cfg.reminders_since.as_deref(), Some("2026-12-08"));
        assert!(!seed_since(&mut cfg, d(2027, 1, 1)));
        assert_eq!(cfg.reminders_since.as_deref(), Some("2026-12-08"));
    }

    #[test]
    fn a_rule_with_a_bad_date_does_not_hide_the_other_bills_due_that_day() {
        let mut cfg = cfg_since(d(2026, 12, 1));
        cfg.fixed_payments.push(crate::rules::FixedPaymentRule {
            account_id: "main".into(),
            name: "Water".into(),
            amount: 3_000,
            day_of_month: 10,
            from_date: None,
            to_date: None,
            skip_dates: Vec::new(),
        });
        // Utilities (also due Dec 10) gets a half-typed From date.
        cfg.fixed_payments[0].from_date = Some("2".into());
        let bills = due_bills(&cfg, d(2026, 12, 9));
        assert_eq!(bills.len(), 1, "{bills:?}");
        assert_eq!(bills[0].name, "Water");
        // And the problem is reported, by name.
        let w = crate::rules::config_warnings(&cfg);
        assert_eq!(w.len(), 1);
        assert!(w[0].rule.contains("Utilities"));
    }
}
