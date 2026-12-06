use eframe::egui;

use crate::calendar::{days_in_month, month_name, CivilDate};
use crate::ledger::{project_daily_balances, DailyRow};
use crate::rules::{
    items_on_date, ss_wednesday_ordinal, BiweeklyIncomeRule, BiweeklyPaymentRule, FinanceConfig,
    FixedPaymentRule, MonthlyIncomeRule, OneOffItem, QuarterlyPaymentRule, SemiannualPaymentRule,
    SemimonthlyIncomeRule, SocialSecurityRule, WeeklyIncomeRule, YearlyPaymentRule,
};

fn ss_ordinal_desc(ordinal: u32) -> &'static str {
    match ordinal {
        1 => "1st",
        2 => "2nd",
        3 => "3rd",
        4 => "4th",
        5 => "5th",
        _ => "?",
    }
}

fn parse_opt_date(s: &str, field: &str) -> Result<Option<String>, String> {
    let s = s.trim();
    if s.is_empty() { return Ok(None); }
    CivilDate::parse_ymd(s).map_err(|e| format!("{field}: {e}"))?;
    Ok(Some(s.to_string()))
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Balances,
    Transactions,
    Calendar,
    Agenda,
}

pub struct FinanceGuiApp {
    config_path: String,
    cfg: FinanceConfig,
    today: CivilDate,
    tab: Tab,
    days_ahead: i64,
    show_all_days: bool,
    cal_year: i32,
    cal_month: u32,
    status_msg: String,
    needs_save: bool,
    highlight_from: Option<CivilDate>,
    confirm_reset: bool,

    sum_search: String,
    sum_start: String,
    sum_end: String,

    anchor_date_str: String,
    initial_anchor_date: CivilDate,
    editing_start_date: bool,

    new_monthly_name: String,
    new_monthly_amount: f64,
    new_monthly_day: u32,
    new_monthly_from: String,
    new_monthly_to: String,

    new_semimonthly_name: String,
    new_semimonthly_amount: f64,
    new_semimonthly_day_a: u32,
    new_semimonthly_day_b: u32,
    new_semimonthly_from: String,
    new_semimonthly_to: String,

    new_weekly_name: String,
    new_weekly_amount: f64,
    new_weekly_start: String,
    new_weekly_from: String,
    new_weekly_to: String,

    new_ss_name: String,
    new_ss_amount: f64,
    new_ss_birth_day: u32,
    new_ss_override_enabled: bool,
    new_ss_override_day: u32,
    new_ss_from: String,
    new_ss_to: String,

    new_fixed_name: String,
    new_fixed_amount: f64,
    new_fixed_day: u32,
    new_fixed_from: String,
    new_fixed_to: String,

    new_yearly_name: String,
    new_yearly_amount: f64,
    new_yearly_month: u32,
    new_yearly_day: u32,
    new_yearly_from: String,
    new_yearly_to: String,

    new_semiannual_name: String,
    new_semiannual_amount: f64,
    new_semiannual_start_month: u32,
    new_semiannual_day: u32,
    new_semiannual_from: String,
    new_semiannual_to: String,

    new_quarterly_name: String,
    new_quarterly_amount: f64,
    new_quarterly_start_month: u32,
    new_quarterly_day: u32,
    new_quarterly_from: String,
    new_quarterly_to: String,

    new_biweekly_name: String,
    new_biweekly_amount: f64,
    new_biweekly_start: String,
    new_biweekly_from: String,
    new_biweekly_to: String,

    new_biweekly_payment_name: String,
    new_biweekly_payment_amount: f64,
    new_biweekly_payment_start: String,
    new_biweekly_payment_from: String,
    new_biweekly_payment_to: String,

    new_oneoff_name: String,
    new_oneoff_amount: f64,
    new_oneoff_date: String,
}

impl FinanceGuiApp {
    pub fn new(config_path: String, cfg: FinanceConfig, today: CivilDate) -> Self {
        let default_date = today.fmt_ymd();
        let anchor_str = cfg.anchor_date.clone().unwrap_or_else(|| today.fmt_ymd());
        let initial_anchor = CivilDate::parse_ymd(&anchor_str).unwrap_or(today);

        Self {
            config_path, cfg, today,
            tab: Tab::Balances,
            days_ahead: 45,
            show_all_days: false,
            cal_year: today.year,
            cal_month: today.month,
            status_msg: "Ready".to_string(),
            needs_save: false,
            highlight_from: None,
            confirm_reset: false,

            sum_search: String::new(),
            sum_start: String::new(),
            sum_end: String::new(),
            anchor_date_str: anchor_str,
            initial_anchor_date: initial_anchor,
            editing_start_date: false,

            new_monthly_name: "New Monthly Income".to_string(),
            new_monthly_amount: 1000.0,
            new_monthly_day: 1,
            new_monthly_from: String::new(),
            new_monthly_to: String::new(),

            new_semimonthly_name: "New Semimonthly Pay".to_string(),
            new_semimonthly_amount: 1000.0,
            new_semimonthly_day_a: 1,
            new_semimonthly_day_b: 15,
            new_semimonthly_from: String::new(),
            new_semimonthly_to: String::new(),

            new_weekly_name: "New Weekly Pay".to_string(),
            new_weekly_amount: 500.0,
            new_weekly_start: default_date.clone(),
            new_weekly_from: String::new(),
            new_weekly_to: String::new(),

            new_ss_name: "New Social Security".to_string(),
            new_ss_amount: 1500.0,
            new_ss_birth_day: 1,
            new_ss_override_enabled: false,
            new_ss_override_day: 3,
            new_ss_from: String::new(),
            new_ss_to: String::new(),

            new_fixed_name: "New Bill".to_string(),
            new_fixed_amount: 100.0,
            new_fixed_day: 15,
            new_fixed_from: String::new(),
            new_fixed_to: String::new(),

            new_yearly_name: "New Yearly Bill".to_string(),
            new_yearly_amount: 200.0,
            new_yearly_month: 6,
            new_yearly_day: 1,
            new_yearly_from: String::new(),
            new_yearly_to: String::new(),

            new_semiannual_name: "New Semiannual Bill".to_string(),
            new_semiannual_amount: 400.0,
            new_semiannual_start_month: 4,
            new_semiannual_day: 15,
            new_semiannual_from: String::new(),
            new_semiannual_to: String::new(),

            new_quarterly_name: "New Quarterly Bill".to_string(),
            new_quarterly_amount: 300.0,
            new_quarterly_start_month: 1,
            new_quarterly_day: 15,
            new_quarterly_from: String::new(),
            new_quarterly_to: String::new(),

            new_biweekly_name: "New Biweekly Pay".to_string(),
            new_biweekly_amount: 800.0,
            new_biweekly_start: default_date.clone(),
            new_biweekly_from: String::new(),
            new_biweekly_to: String::new(),

            new_biweekly_payment_name: "New Biweekly Payment".to_string(),
            new_biweekly_payment_amount: 200.0,
            new_biweekly_payment_start: default_date.clone(),
            new_biweekly_payment_from: String::new(),
            new_biweekly_payment_to: String::new(),

            new_oneoff_name: "New Transaction".to_string(),
            new_oneoff_amount: 150.0,
            new_oneoff_date: default_date,
        }
    }

    fn apply_font_scale(&mut self, ctx: &egui::Context) {
        self.cfg.font_scale = self.cfg.font_scale.clamp(0.8, 2.5);
        let mut style = (*ctx.style()).clone();
        let base_body = 14.0 * self.cfg.font_scale;
        let base_heading = 20.0 * self.cfg.font_scale;
        let base_small = 12.0 * self.cfg.font_scale;

        style.text_styles.insert(egui::TextStyle::Body, egui::FontId::new(base_body, egui::FontFamily::Proportional));
        style.text_styles.insert(egui::TextStyle::Button, egui::FontId::new(base_body, egui::FontFamily::Proportional));
        style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::new(base_heading, egui::FontFamily::Proportional));
        style.text_styles.insert(egui::TextStyle::Small, egui::FontId::new(base_small, egui::FontFamily::Proportional));
        style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::new(base_body, egui::FontFamily::Monospace));

        style.visuals.override_text_color = Some(egui::Color32::from_rgb(
            self.cfg.font_color[0], self.cfg.font_color[1], self.cfg.font_color[2],
        ));

        ctx.set_style(style);
    }

    fn save_config(&mut self) {
        match serde_json::to_string_pretty(&self.cfg) {
            Ok(json) => match std::fs::write(&self.config_path, json) {
                Ok(()) => { self.status_msg = format!("Saved {}", self.config_path); self.needs_save = false; }
                Err(e) => self.status_msg = format!("Save failed: {e}"),
            },
            Err(e) => self.status_msg = format!("Serialize failed: {e}"),
        }
    }

    fn shift_month(&mut self, delta_months: i32) {
        let total = (self.cal_year * 12 + (self.cal_month as i32 - 1)) + delta_months;
        self.cal_year = total.div_euclid(12);
        self.cal_month = (total.rem_euclid(12) + 1) as u32;
    }

    fn draw_top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Cashdays");
            ui.separator();
            ui.selectable_value(&mut self.tab, Tab::Balances, "Daily Balances");
            ui.selectable_value(&mut self.tab, Tab::Transactions, "Transactions");
            ui.selectable_value(&mut self.tab, Tab::Calendar, "Perpetual Calendar");
            ui.selectable_value(&mut self.tab, Tab::Agenda, "Agenda");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("Today: {}", self.today.fmt_ymd()));
                ui.separator();
                if ui.color_edit_button_srgb(&mut self.cfg.font_color).on_hover_text("Change font color").changed() {
                    self.needs_save = true;
                }
                ui.label("Color:");
                ui.separator();
                if ui.button("A+").clicked() { self.cfg.font_scale = (self.cfg.font_scale + 0.1).min(2.5); self.needs_save = true; }
                if ui.add(egui::DragValue::new(&mut self.cfg.font_scale).speed(0.05).range(0.8..=2.5).fixed_decimals(2).suffix("x")).changed() { self.needs_save = true; }
                if ui.button("A-").clicked() { self.cfg.font_scale = (self.cfg.font_scale - 0.1).max(0.8); self.needs_save = true; }
                ui.label("Font:");
            });
        });
    }

    fn draw_transactions_tab(&mut self, ui: &mut egui::Ui) {
        let start = if self.cfg.track_today {
            self.today
        } else {
            match &self.cfg.anchor_date {
                Some(s) => {
                    let parsed = CivilDate::parse_ymd(s).unwrap_or(self.today);
                    if parsed < self.initial_anchor_date { self.initial_anchor_date } else { parsed }
                },
                None => self.today,
            }
        };

        ui.horizontal(|ui| {
            ui.heading("All Transactions");
            ui.label(format!("({} days starting from {})", self.days_ahead, start.fmt_ymd()));
        });
        ui.separator();

        let mut all_items: Vec<(CivilDate, crate::rules::ScheduledItem)> = Vec::new();

        for offset in 0..=self.days_ahead {
            let d = start.add_days(offset);
            if let Ok(items) = items_on_date(&self.cfg, d) {
                for item in items {
                    all_items.push((d, item));
                }
            }
        }

        all_items.sort_by(|a, b| a.0.cmp(&b.0));

        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("transactions_grid")
                .striped(true)
                .num_columns(4)
                .spacing([20.0, 8.0])
                .show(ui, |ui| {
                    ui.strong("Date");
                    ui.strong("Description");
                    ui.strong("Amount");
                    ui.strong("Cleared");
                    ui.end_row();

                    for (date, item) in all_items {
                        let key = format!("{}|{}", item.label, date.fmt_ymd());
                        let mut is_cleared = self.cfg.cleared_transactions.contains(&key);

                        ui.label(date.fmt_ymd());
                        ui.label(item.name);
                        if item.delta >= 0.0 {
                            ui.colored_label(egui::Color32::LIGHT_GREEN, format!("+${:.2}", item.delta));
                        } else {
                            ui.colored_label(egui::Color32::LIGHT_RED, format!("-${:.2}", item.delta.abs()));
                        }

                        if ui.checkbox(&mut is_cleared, "").changed() {
                            if is_cleared {
                                self.cfg.cleared_transactions.insert(key);
                            } else {
                                self.cfg.cleared_transactions.remove(&key);
                            }
                            self.needs_save = true;
                        }
                        ui.end_row();
                    }
                });
        });
    }

    fn draw_balances_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Starting Balance:");
            if ui.add(egui::DragValue::new(&mut self.cfg.starting_balance).speed(5.0).prefix("$")).changed() { self.needs_save = true; }
            ui.separator();
            ui.label("Warn below:");
            if ui.add(egui::DragValue::new(&mut self.cfg.low_balance_threshold).speed(5.0).prefix("$")).changed() { self.needs_save = true; }
            ui.separator();

            ui.label("Days to show:");
            let mut days_u32 = self.days_ahead.max(1) as u32;
            if ui.add(egui::DragValue::new(&mut days_u32).range(1..=3650)).changed() { self.days_ahead = days_u32 as i64; }
            ui.checkbox(&mut self.show_all_days, "Show every day");
            if ui.button("Save Balance").clicked() { self.save_config(); }
        });

        ui.horizontal(|ui| {
            if ui.checkbox(&mut self.cfg.track_today, "Track Today").changed() {
                if !self.cfg.track_today {
                    self.anchor_date_str = self.initial_anchor_date.fmt_ymd();
                    self.cfg.anchor_date = Some(self.anchor_date_str.clone());
                }
                self.editing_start_date = false;
                self.needs_save = true;
            }

            ui.label("Start Date:");

            if self.cfg.track_today {
                ui.label(egui::RichText::new("Today").strong().color(egui::Color32::LIGHT_BLUE));
            } else if self.editing_start_date {
                let mut start_str = self.anchor_date_str.clone();
                if ui.add(egui::TextEdit::singleline(&mut start_str).desired_width(100.0)).changed() {
                    if let Ok(_) = CivilDate::parse_ymd(&start_str) {
                        self.anchor_date_str = start_str;
                        self.cfg.anchor_date = Some(self.anchor_date_str.clone());
                        self.needs_save = true;
                    }
                }
                if ui.button("Save").clicked() {
                    self.editing_start_date = false;
                }
                if ui.button("Reset").on_hover_text("Reset to original").clicked() {
                    self.anchor_date_str = self.initial_anchor_date.fmt_ymd();
                    self.cfg.anchor_date = Some(self.anchor_date_str.clone());
                    self.editing_start_date = false;
                    self.needs_save = true;
                }
            } else {
                ui.label(egui::RichText::new(&self.anchor_date_str).strong().color(egui::Color32::LIGHT_BLUE));
                if ui.button("Change").clicked() {
                    self.editing_start_date = true;
                    self.cfg.track_today = false;
                }
            }

            ui.separator();

            match self.highlight_from {
                Some(d) => {
                    ui.label(format!("Highlighted from {}", d.fmt_ymd()));
                    if ui.button("Clear highlight").clicked() { self.highlight_from = None; }
                }
                None => { ui.label("Click any date to highlight it and every row after it."); }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let icon = egui::Image::new(egui::include_image!("../cashdays.png"))
                    .max_size(egui::vec2(40.0, 40.0));

                let donate_btn = ui.add(
                    egui::Button::image(icon)
                        .frame(false)
                ).on_hover_text("Support Cashdays on Ko-fi");

                if donate_btn.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab("https://ko-fi.com/futureflow"));
                }

                ui.add_space(10.0);
                ui.label(egui::RichText::new("Donate>>>").strong().color(egui::Color32::LIGHT_GREEN));
            });
        });

        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Sum by name:");
            ui.add(
                egui::TextEdit::singleline(&mut self.sum_search)
                    .hint_text("e.g., Electric")
                    .desired_width(120.0)
                    .id_source("sum_search_input"),
            );

            ui.separator();
            ui.label("From:");
            ui.add(
                egui::TextEdit::singleline(&mut self.sum_start)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(90.0)
                    .id_source("sum_start_input"),
            );
            ui.label("To:");
            ui.add(
                egui::TextEdit::singleline(&mut self.sum_end)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(90.0)
                    .id_source("sum_end_input"),
            );

            let total_days = days_in_month(self.today.year, self.today.month);
            if let Ok(end_of_month) = CivilDate::new(self.today.year, self.today.month, total_days) {
                let days_left = end_of_month.to_days() - self.today.to_days();
                ui.separator();
                ui.colored_label(
                    egui::Color32::LIGHT_BLUE,
                    format!("{} days left in month", days_left),
                );
            }

            if !self.sum_search.is_empty() {
                let search = self.sum_search.to_lowercase();

                let start_date = if self.sum_start.trim().is_empty() {
                    if self.cfg.track_today {
                        self.today
                    } else {
                        match &self.cfg.anchor_date {
                            Some(s) => CivilDate::parse_ymd(s).unwrap_or(self.today),
                            None => self.today,
                        }
                    }
                } else {
                    CivilDate::parse_ymd(&self.sum_start).unwrap_or(self.today)
                };

                let end_date = if self.sum_end.trim().is_empty() {
                    start_date.add_days(self.days_ahead)
                } else {
                    CivilDate::parse_ymd(&self.sum_end).unwrap_or(start_date.add_days(self.days_ahead))
                };

                if end_date >= start_date {
                    let days = end_date.to_days() - start_date.to_days();
                    let mut pos = 0.0;
                    let mut neg = 0.0;

                    for offset in 0..=days {
                        let d = start_date.add_days(offset);
                        if let Ok(items) = items_on_date(&self.cfg, d) {
                            for item in items {
                                if item.label.to_lowercase().contains(&search) {
                                    if item.delta >= 0.0 { pos += item.delta; } else { neg += item.delta; }
                                }
                            }
                        }
                    }

                    if pos != 0.0 || neg != 0.0 {
                        ui.separator();
                        ui.colored_label(egui::Color32::LIGHT_GREEN, format!("+${:.2}", pos));
                        ui.colored_label(egui::Color32::LIGHT_RED, format!("-${:.2}", neg.abs()));
                        ui.strong(format!("Net: ${:.2}", pos + neg));
                    } else {
                        ui.separator();
                        ui.label("No matches in range.");
                    }
                } else {
                    ui.separator();
                    ui.colored_label(egui::Color32::LIGHT_RED, "End date is before start date.");
                }
            }
        });
        ui.separator();

        let start = if self.cfg.track_today {
            self.today
        } else {
            match &self.cfg.anchor_date {
                Some(s) => {
                    let parsed = CivilDate::parse_ymd(s).unwrap_or(self.today);
                    if parsed < self.initial_anchor_date { self.initial_anchor_date } else { parsed }
                },
                None => self.today,
            }
        };
        let threshold = self.cfg.low_balance_threshold;
        let projection = project_daily_balances(&self.cfg, self.today, start, self.days_ahead);

        match projection {
            Ok(rows) => {
                let below: Vec<&DailyRow> = rows.iter().filter(|r| r.ending_balance < threshold).collect();
                if !below.is_empty() {
                    let first = below.first().unwrap();
                    let min_row = below.iter().min_by(|a, b| a.ending_balance.partial_cmp(&b.ending_balance).unwrap_or(std::cmp::Ordering::Equal)).unwrap();
                    let msg = format!("⚠ Projected to drop below ${:.2} on {} — lowest ${:.2} on {}. {} low day(s) in window.", threshold, first.date.fmt_ymd(), min_row.ending_balance, min_row.date.fmt_ymd(), below.len());
                    ui.colored_label(egui::Color32::LIGHT_RED, msg);
                    ui.separator();
                }

                const W_DATE: f32 = 92.0;
                const W_MARKER: f32 = 60.0;
                const W_NET: f32 = 80.0;
                const W_BAL: f32 = 100.0;
                const ROW_H: f32 = 20.0;
                let highlight_color = egui::Color32::from_rgb(45, 85, 130);

                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_sized([W_DATE, ROW_H], egui::Label::new(egui::RichText::new("Date").strong()));
                        ui.add_sized([W_MARKER, ROW_H], egui::Label::new(egui::RichText::new("Marker").strong()));
                        ui.add_sized([W_NET, ROW_H], egui::Label::new(egui::RichText::new("Net").strong()));
                        ui.add_sized([W_BAL, ROW_H], egui::Label::new(egui::RichText::new("Balance").strong()));
                        ui.strong("Scheduled Items");
                    });
                    ui.separator();

                    for row in &rows {
                        let has_events = !row.notes.is_empty();
                        if !self.show_all_days && !row.is_today && !has_events { continue; }
                        let is_highlighted = self.highlight_from.map_or(false, |h| row.date >= h);
                        let fill = if is_highlighted { highlight_color } else { egui::Color32::TRANSPARENT };
                        let bal_below = row.ending_balance < threshold;
                        let bal_text = if bal_below {
                            egui::RichText::new(format!("${:.2}", row.ending_balance)).color(egui::Color32::LIGHT_RED).strong()
                        } else {
                            egui::RichText::new(format!("${:.2}", row.ending_balance))
                        };

                        egui::Frame::new().fill(fill).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let date_resp = ui.add_sized([W_DATE, ROW_H], egui::Label::new(row.date.fmt_ymd()).sense(egui::Sense::click()));
                                if date_resp.clicked() {
                                    self.highlight_from = if self.highlight_from == Some(row.date) { None } else { Some(row.date) };
                                }
                                if date_resp.hovered() { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
                                ui.add_sized([W_MARKER, ROW_H], egui::Label::new(if row.is_today { "TODAY" } else { "" }));
                                ui.add_sized([W_NET, ROW_H], egui::Label::new(format!("{:+.2}", row.net_change)));
                                ui.add_sized([W_BAL, ROW_H], egui::Label::new(bal_text));
                                let events = if row.notes.is_empty() { "-".to_string() } else { row.notes.join("; ") };
                                ui.add(egui::Label::new(events).wrap());
                            });
                        });
                    }
                });
            }
            Err(err) => { ui.colored_label(egui::Color32::RED, format!("Projection error: {err}")); }
        }
    }

    fn draw_calendar_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("< Prev").clicked() { self.shift_month(-1); }
            ui.label("Year:");
            ui.add(egui::DragValue::new(&mut self.cal_year).range(1900..=9999));
            ui.label("Month:");
            ui.add(egui::DragValue::new(&mut self.cal_month).range(1..=12));
            if ui.button("Next >").clicked() { self.shift_month(1); }
            if ui.button("Today").clicked() { self.cal_year = self.today.year; self.cal_month = self.today.month; }
        });
        ui.separator();
        ui.heading(format!("{} {}", month_name(self.cal_month), self.cal_year));
        ui.add_space(6.0);
        let total_days = days_in_month(self.cal_year, self.cal_month);
        let first = CivilDate::new(self.cal_year, self.cal_month, 1).unwrap_or(self.today);
        let leading_blanks = first.weekday_sun0();

        egui::Grid::new("perpetual_cal_grid").num_columns(7).spacing([16.0, 12.0]).show(ui, |ui| {
            for dow in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] { ui.strong(dow); }
            ui.end_row();
            let mut col = 0;
            for _ in 0..leading_blanks { ui.label(""); col += 1; }
            for d in 1..=total_days {
                let dt = CivilDate::new(self.cal_year, self.cal_month, d).unwrap_or(self.today);
                let has_event = items_on_date(&self.cfg, dt).map(|v| !v.is_empty()).unwrap_or(false);
                let is_today = self.today == dt;
                let label_text = if is_today && has_event { format!("[{d}*]") } else if is_today { format!("[{d}]") } else if has_event { format!("{d}*") } else { format!("{d}") };
                if is_today { ui.colored_label(egui::Color32::YELLOW, egui::RichText::new(label_text).strong()); }
                else if has_event { ui.colored_label(egui::Color32::LIGHT_GREEN, label_text); }
                else { ui.label(label_text); }
                col += 1;
                if col == 7 { ui.end_row(); col = 0; }
            }
            if col != 0 { ui.end_row(); }
        });
        ui.add_space(10.0);
        ui.label("[D] = Today   |   D* = Scheduled cash rule item");
    }

    fn draw_agenda_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Save All Changes").clicked() { self.save_config(); }
            ui.label("Additions and removals save automatically; click Save All Changes after inline edits. From/To dates are inclusive; leave blank for unbounded.");
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.collapsing("One-Off Deposits & Withdrawals", |ui| {
                ui.label("Adds a single deposit (+) or withdrawal (-) on a specific YYYY-MM-DD date.");

                egui::ScrollArea::vertical()
                    .max_height(250.0)
                    .show(ui, |ui| {
                        let mut remove_idx: Option<usize> = None;
                        for (idx, item) in self.cfg.one_off_items.iter_mut().enumerate() {
                            ui.push_id(("oneoff", idx), |ui| {
                                ui.horizontal(|ui| {
                                    let kind = if item.amount >= 0.0 { "Deposit" } else { "Withdrawal" };
                                    ui.label(format!("[{kind}]"));
                                    ui.text_edit_singleline(&mut item.name);
                                    ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                                    ui.label("Date:");
                                    ui.text_edit_singleline(&mut item.date);
                                    if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                                });
                            });
                        }
                        if let Some(idx) = remove_idx { self.cfg.one_off_items.remove(idx); self.save_config(); }
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Item:");
                    ui.text_edit_singleline(&mut self.new_oneoff_name);
                    ui.add(egui::DragValue::new(&mut self.new_oneoff_amount).speed(5.0).prefix("$"));
                    ui.label("Date:");
                    ui.text_edit_singleline(&mut self.new_oneoff_date);
                    if ui.button("+ Add Deposit").clicked() {
                        let date_str = self.new_oneoff_date.trim().to_string();
                        if let Err(err) = CivilDate::parse_ymd(&date_str) { self.status_msg = format!("Invalid date: {err}"); }
                        else {
                            let name = if self.new_oneoff_name.trim().is_empty() { "Deposit".to_string() } else { self.new_oneoff_name.trim().to_string() };
                            self.cfg.one_off_items.push(OneOffItem { name, amount: self.new_oneoff_amount.abs(), date: date_str });
                            self.save_config();
                        }
                    }
                    if ui.button("- Add Withdrawal").clicked() {
                        let date_str = self.new_oneoff_date.trim().to_string();
                        if let Err(err) = CivilDate::parse_ymd(&date_str) { self.status_msg = format!("Invalid date: {err}"); }
                        else {
                            let name = if self.new_oneoff_name.trim().is_empty() { "Withdrawal".to_string() } else { self.new_oneoff_name.trim().to_string() };
                            self.cfg.one_off_items.push(OneOffItem { name, amount: -self.new_oneoff_amount.abs(), date: date_str });
                            self.save_config();
                        }
                    }
                });
            });

            ui.collapsing("Monthly Income", |ui| {
                ui.label("Recurring income once per calendar month; day clamps to month-end.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.monthly_incomes.iter_mut().enumerate() {
                    ui.push_id(("monthly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Monthly Income]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Day:");
                            ui.add(egui::DragValue::new(&mut item.day_of_month).range(1..=31));
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                            ui.label("(YYYY-MM-DD, blank = unbounded)");
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.monthly_incomes.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_monthly_name);
                    ui.add(egui::DragValue::new(&mut self.new_monthly_amount).speed(5.0).prefix("$"));
                    ui.label("Day:");
                    ui.add(egui::DragValue::new(&mut self.new_monthly_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_monthly_from, "From");
                        let to = parse_opt_date(&self.new_monthly_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_monthly_name.trim().is_empty() { "Monthly Income".to_string() } else { self.new_monthly_name.trim().to_string() };
                                self.cfg.monthly_incomes.push(MonthlyIncomeRule { name, amount: self.new_monthly_amount.abs(), day_of_month: self.new_monthly_day, from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_monthly_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_monthly_to);
                });
            });

            ui.collapsing("Semimonthly Income (Twice a Month)", |ui| {
                ui.label("Income paid twice per month on two fixed days (e.g. 1st & 15th). Each day clamps to month-end independently.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.semimonthly_incomes.iter_mut().enumerate() {
                    ui.push_id(("semimonthly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Semimonthly Income]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Days:");
                            ui.add(egui::DragValue::new(&mut item.day_of_month_a).range(1..=31));
                            ui.label("&");
                            ui.add(egui::DragValue::new(&mut item.day_of_month_b).range(1..=31));
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.semimonthly_incomes.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_semimonthly_name);
                    ui.add(egui::DragValue::new(&mut self.new_semimonthly_amount).speed(5.0).prefix("$"));
                    ui.label("Days:");
                    ui.add(egui::DragValue::new(&mut self.new_semimonthly_day_a).range(1..=31));
                    ui.label("&");
                    ui.add(egui::DragValue::new(&mut self.new_semimonthly_day_b).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_semimonthly_from, "From");
                        let to = parse_opt_date(&self.new_semimonthly_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_semimonthly_name.trim().is_empty() { "Semimonthly Income".to_string() } else { self.new_semimonthly_name.trim().to_string() };
                                self.cfg.semimonthly_incomes.push(SemimonthlyIncomeRule { name, amount: self.new_semimonthly_amount.abs(), day_of_month_a: self.new_semimonthly_day_a, day_of_month_b: self.new_semimonthly_day_b, from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_semimonthly_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_semimonthly_to);
                });
            });

            ui.collapsing("Weekly Income", |ui| {
                ui.label("Income every 7 days starting from a specific YYYY-MM-DD date.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.weekly_incomes.iter_mut().enumerate() {
                    ui.push_id(("weekly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Weekly Income]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Start:");
                            ui.text_edit_singleline(&mut item.start_date);
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.weekly_incomes.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_weekly_name);
                    ui.add(egui::DragValue::new(&mut self.new_weekly_amount).speed(5.0).prefix("$"));
                    ui.label("Start:");
                    ui.text_edit_singleline(&mut self.new_weekly_start);
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_weekly_from, "From");
                        let to = parse_opt_date(&self.new_weekly_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let date_str = self.new_weekly_start.trim().to_string();
                                if let Err(err) = CivilDate::parse_ymd(&date_str) { self.status_msg = format!("Invalid start date: {err}"); }
                                else {
                                    let name = if self.new_weekly_name.trim().is_empty() { "Weekly Income".to_string() } else { self.new_weekly_name.trim().to_string() };
                                    self.cfg.weekly_incomes.push(WeeklyIncomeRule { name, amount: self.new_weekly_amount.abs(), start_date: date_str, from_date: f, to_date: t });
                                    self.save_config();
                                }
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_weekly_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_weekly_to);
                });
            });

            ui.collapsing("Social Security Income", |ui| {
                ui.label("Payment date derived from the beneficiary's birth day-of-month (SSA post-1997 schedule):");
                ui.label("  • Birth day 1–10  → 2nd Wednesday of every month");
                ui.label("  • Birth day 11–20 → 3rd Wednesday of every month");
                ui.label("  • Birth day 21–31 → 4th Wednesday of every month");
                ui.label("Tick \"Fixed day\" for SSI (1st) or pre-May-1997 filers (3rd).");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.social_security_incomes.iter_mut().enumerate() {
                    ui.push_id(("ss", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Social Security]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            match item.payment_day_override {
                                Some(day) => {
                                    ui.label("Fixed day:");
                                    let mut d = day;
                                    if ui.add(egui::DragValue::new(&mut d).range(1..=31)).changed() { item.payment_day_override = Some(d); }
                                }
                                None => {
                                    ui.label("Birth day:");
                                    ui.add(egui::DragValue::new(&mut item.birth_day).range(1..=31));
                                    let ordinal = ss_wednesday_ordinal(item.birth_day);
                                    ui.label(format!("→ {} Wed", ss_ordinal_desc(ordinal)));
                                }
                            }
                            let mut has_override = item.payment_day_override.is_some();
                            if ui.checkbox(&mut has_override, "Fixed day").changed() {
                                if has_override { item.payment_day_override = Some(item.payment_day_override.unwrap_or(3)); }
                                else { item.payment_day_override = None; }
                            }
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.social_security_incomes.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_ss_name);
                    ui.add(egui::DragValue::new(&mut self.new_ss_amount).speed(5.0).prefix("$"));
                    if self.new_ss_override_enabled {
                        ui.label("Day:");
                        ui.add(egui::DragValue::new(&mut self.new_ss_override_day).range(1..=31));
                    } else {
                        ui.label("Birth day:");
                        ui.add(egui::DragValue::new(&mut self.new_ss_birth_day).range(1..=31));
                    }
                    ui.checkbox(&mut self.new_ss_override_enabled, "Fixed day");
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_ss_from, "From");
                        let to = parse_opt_date(&self.new_ss_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_ss_name.trim().is_empty() { "Social Security".to_string() } else { self.new_ss_name.trim().to_string() };
                                let override_val = if self.new_ss_override_enabled { Some(self.new_ss_override_day.clamp(1, 31)) } else { None };
                                self.cfg.social_security_incomes.push(SocialSecurityRule { name, amount: self.new_ss_amount.abs(), birth_day: self.new_ss_birth_day.clamp(1, 31), payment_day_override: override_val, from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_ss_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_ss_to);
                });
            });

            ui.collapsing("Fixed Payments (Monthly Bills)", |ui| {
                ui.label("Recurring monthly bills. For variable bills, use a conservative estimate and add a one-off adjustment when the actual bill arrives.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.fixed_payments.iter_mut().enumerate() {
                    ui.push_id(("fixed", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Fixed Payment]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Day:");
                            ui.add(egui::DragValue::new(&mut item.day_of_month).range(1..=31));
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.fixed_payments.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_fixed_name);
                    ui.add(egui::DragValue::new(&mut self.new_fixed_amount).speed(5.0).prefix("$"));
                    ui.label("Day:");
                    ui.add(egui::DragValue::new(&mut self.new_fixed_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_fixed_from, "From");
                        let to = parse_opt_date(&self.new_fixed_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_fixed_name.trim().is_empty() { "Bill".to_string() } else { self.new_fixed_name.trim().to_string() };
                                self.cfg.fixed_payments.push(FixedPaymentRule { name, amount: self.new_fixed_amount.abs(), day_of_month: self.new_fixed_day, from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_fixed_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_fixed_to);
                });
            });

            ui.collapsing("Yearly Payments", |ui| {
                ui.label("Annual expenses. Feb 29 clamps to Feb 28 in non-leap years.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.yearly_payments.iter_mut().enumerate() {
                    ui.push_id(("yearly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Yearly Payment]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Month:");
                            ui.add(egui::DragValue::new(&mut item.month).range(1..=12));
                            ui.label("Day:");
                            ui.add(egui::DragValue::new(&mut item.day).range(1..=31));
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.yearly_payments.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_yearly_name);
                    ui.add(egui::DragValue::new(&mut self.new_yearly_amount).speed(5.0).prefix("$"));
                    ui.label("Month:");
                    ui.add(egui::DragValue::new(&mut self.new_yearly_month).range(1..=12));
                    ui.label("Day:");
                    ui.add(egui::DragValue::new(&mut self.new_yearly_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_yearly_from, "From");
                        let to = parse_opt_date(&self.new_yearly_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_yearly_name.trim().is_empty() { "Yearly Payment".to_string() } else { self.new_yearly_name.trim().to_string() };
                                self.cfg.yearly_payments.push(YearlyPaymentRule { name, amount: self.new_yearly_amount.abs(), month: self.new_yearly_month, day: self.new_yearly_day, from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_yearly_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_yearly_to);
                });
            });

            ui.collapsing("Semiannual Payments (Twice a Year)", |ui| {
                ui.label("Expenses that recur every 6 months. Set Start Month to either firing month; it fires in that month and again 6 months later.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.semiannual_payments.iter_mut().enumerate() {
                    ui.push_id(("semiannual", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Semiannual Payment]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Start Month:");
                            ui.add(egui::DragValue::new(&mut item.start_month).range(1..=12));
                            ui.label("Day:");
                            ui.add(egui::DragValue::new(&mut item.day).range(1..=31));
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.semiannual_payments.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_semiannual_name);
                    ui.add(egui::DragValue::new(&mut self.new_semiannual_amount).speed(5.0).prefix("$"));
                    ui.label("Start Month:");
                    ui.add(egui::DragValue::new(&mut self.new_semiannual_start_month).range(1..=12));
                    ui.label("Day:");
                    ui.add(egui::DragValue::new(&mut self.new_semiannual_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_semiannual_from, "From");
                        let to = parse_opt_date(&self.new_semiannual_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_semiannual_name.trim().is_empty() { "Semiannual Payment".to_string() } else { self.new_semiannual_name.trim().to_string() };
                                self.cfg.semiannual_payments.push(SemiannualPaymentRule { name, amount: self.new_semiannual_amount.abs(), start_month: self.new_semiannual_start_month.clamp(1, 12), day: self.new_semiannual_day.clamp(1, 31), from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_semiannual_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_semiannual_to);
                });
            });

            ui.collapsing("Quarterly Payments", |ui| {
                ui.label("Expenses that recur every 3 months (property tax, insurance, HOA, estimated quarterly taxes).");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.quarterly_payments.iter_mut().enumerate() {
                    ui.push_id(("quarterly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Quarterly Payment]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Start Month:");
                            ui.add(egui::DragValue::new(&mut item.start_month).range(1..=12));
                            ui.label("Day:");
                            ui.add(egui::DragValue::new(&mut item.day).range(1..=31));
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.quarterly_payments.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_quarterly_name);
                    ui.add(egui::DragValue::new(&mut self.new_quarterly_amount).speed(5.0).prefix("$"));
                    ui.label("Start Month:");
                    ui.add(egui::DragValue::new(&mut self.new_quarterly_start_month).range(1..=12));
                    ui.label("Day:");
                    ui.add(egui::DragValue::new(&mut self.new_quarterly_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_quarterly_from, "From");
                        let to = parse_opt_date(&self.new_quarterly_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let name = if self.new_quarterly_name.trim().is_empty() { "Quarterly Payment".to_string() } else { self.new_quarterly_name.trim().to_string() };
                                self.cfg.quarterly_payments.push(QuarterlyPaymentRule { name, amount: self.new_quarterly_amount.abs(), start_month: self.new_quarterly_start_month.clamp(1, 12), day: self.new_quarterly_day.clamp(1, 31), from_date: f, to_date: t });
                                self.save_config();
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_quarterly_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_quarterly_to);
                });
            });

            ui.collapsing("Biweekly Income", |ui| {
                ui.label("Income every 14 days from an anchor date.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.biweekly_incomes.iter_mut().enumerate() {
                    ui.push_id(("biweekly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Biweekly Income]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Start:");
                            ui.text_edit_singleline(&mut item.start_date);
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.biweekly_incomes.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_biweekly_name);
                    ui.add(egui::DragValue::new(&mut self.new_biweekly_amount).speed(5.0).prefix("$"));
                    ui.label("Start:");
                    ui.text_edit_singleline(&mut self.new_biweekly_start);
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_biweekly_from, "From");
                        let to = parse_opt_date(&self.new_biweekly_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let date_str = self.new_biweekly_start.trim().to_string();
                                if let Err(err) = CivilDate::parse_ymd(&date_str) { self.status_msg = format!("Invalid start date: {err}"); }
                                else {
                                    let name = if self.new_biweekly_name.trim().is_empty() { "Biweekly Income".to_string() } else { self.new_biweekly_name.trim().to_string() };
                                    self.cfg.biweekly_incomes.push(BiweeklyIncomeRule { name, amount: self.new_biweekly_amount.abs(), start_date: date_str, from_date: f, to_date: t });
                                    self.save_config();
                                }
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_biweekly_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_biweekly_to);
                });
            });

            ui.collapsing("Biweekly Payments", |ui| {
                ui.label("Payments every 14 days. Child support, alimony, 14-day installments.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.biweekly_payments.iter_mut().enumerate() {
                    ui.push_id(("biweekly_payment", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Biweekly Payment]");
                            ui.text_edit_singleline(&mut item.name);
                            ui.add(egui::DragValue::new(&mut item.amount).speed(5.0).prefix("$"));
                            ui.label("Start:");
                            ui.text_edit_singleline(&mut item.start_date);
                            if ui.button("Remove").clicked() { remove_idx = Some(idx); }
                        });
                        ui.horizontal(|ui| {
                            ui.label("  From:");
                            let mut from_s = item.from_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut from_s).changed() { item.from_date = if from_s.trim().is_empty() { None } else { Some(from_s) }; }
                            ui.label("To:");
                            let mut to_s = item.to_date.clone().unwrap_or_default();
                            if ui.text_edit_singleline(&mut to_s).changed() { item.to_date = if to_s.trim().is_empty() { None } else { Some(to_s) }; }
                        });
                    });
                }
                if let Some(idx) = remove_idx { self.cfg.biweekly_payments.remove(idx); self.save_config(); }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_edit_singleline(&mut self.new_biweekly_payment_name);
                    ui.add(egui::DragValue::new(&mut self.new_biweekly_payment_amount).speed(5.0).prefix("$"));
                    ui.label("Start:");
                    ui.text_edit_singleline(&mut self.new_biweekly_payment_start);
                    if ui.button("+ Add").clicked() {
                        let from = parse_opt_date(&self.new_biweekly_payment_from, "From");
                        let to = parse_opt_date(&self.new_biweekly_payment_to, "To");
                        match (from, to) {
                            (Ok(f), Ok(t)) => {
                                let date_str = self.new_biweekly_payment_start.trim().to_string();
                                if let Err(err) = CivilDate::parse_ymd(&date_str) { self.status_msg = format!("Invalid start date: {err}"); }
                                else {
                                    let name = if self.new_biweekly_payment_name.trim().is_empty() { "Biweekly Payment".to_string() } else { self.new_biweekly_payment_name.trim().to_string() };
                                    self.cfg.biweekly_payments.push(BiweeklyPaymentRule { name, amount: self.new_biweekly_payment_amount.abs(), start_date: date_str, from_date: f, to_date: t });
                                    self.save_config();
                                }
                            }
                            (Err(e), _) | (_, Err(e)) => { self.status_msg = format!("Invalid date: {e}"); }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_edit_singleline(&mut self.new_biweekly_payment_from);
                    ui.label("To:");
                    ui.text_edit_singleline(&mut self.new_biweekly_payment_to);
                });
            });

            ui.add_space(12.0);
            ui.separator();
            ui.collapsing("Quick Reference", |ui| {
                ui.label("• Positive amounts are income/deposits; negative amounts are payments/withdrawals.");
                ui.label("• Day 31 automatically clamps to the last day of shorter months.");
                ui.label("• Semimonthly rules fire on two fixed days each month, both independently clamped.");
                ui.label("• Weekly rules fire on start_date and every 7 days from then on.");
                ui.label("• Biweekly rules (income or payment) fire on start_date and every 14 days from then on.");
                ui.label("• Semiannual rules fire in start_month and again 6 months later; day clamps to month-end.");
                ui.label("• Quarterly rules fire in start_month and every 3 months after; day clamps to month-end.");
                ui.label("• Social Security: birth day 1–10 → 2nd Wed, 11–20 → 3rd Wed, 21–31 → 4th Wed. Use \"Fixed day\" for SSI (1st) or pre-1997 filers (3rd).");
                ui.label("• Low-balance warning: set \"Warn below\" on the Daily Balances tab.");
                ui.label("• Daily Balances previews; Calendar shows scheduled days with *.");
                ui.label("• Click a date in Daily Balances to highlight it and every row after it.");

                ui.add_space(8.0);
                ui.separator();
                ui.label(egui::RichText::new("Variable bills (electric, water, gas)").strong());
                ui.label("These bills change amount every month, so don't try to model them exactly. Use the estimate-plus-adjustment pattern:");
                ui.label("1. Enter the bill as a Fixed Payment using a conservative estimate — the upper end of the typical range. Example: electric that varies $100–$140 → Fixed Payment at $135, day 10.");
                ui.label("2. When the actual bill arrives and differs meaningfully (say > $15), add a One-Off item on the bill date for the difference. Bill came in at $118 → add a +$17 Deposit on that date. The projection reconciles to the actual without editing the original rule.");
                ui.label("3. If the baseline drifts (rates rose, usage changed), update the Fixed Payment amount once a year — not every month. A $15 error on one bill is fine; projections are for spotting trends, not tracking to the penny.");

                ui.add_space(4.0);
                ui.label(egui::RichText::new("Predictable seasonal swings").strong());
                ui.label("If winter heating is consistent year to year, split into two rules: a base-rate Fixed Payment for the off-season, and a higher winter Fixed Payment for the winter window.");
                ui.label("Use the From and To fields on the winter Fixed Payment rule to limit it to Dec 1 – Feb 28.");

                ui.add_space(4.0);
                ui.label(egui::RichText::new("What not to do").strong());
                ui.label("Don't create 12 date-bounded rules per year for a variable bill. It's bookkeeping the tool should spare you, and it's fragile — one forgotten entry and the projection is wrong.");
                ui.label("Truly volatile bills (variable-rate gas, occasional huge water bills) are best modeled as: rough Fixed Payment for baseline + one-off adjustment when the actual is known.");
            });

            ui.add_space(20.0);
            ui.separator();
            ui.label(egui::RichText::new("Danger Zone").strong().color(egui::Color32::LIGHT_RED));
            ui.horizontal(|ui| {
                if ui.button("Reset All Data / Start New").clicked() {
                    self.confirm_reset = true;
                }
                ui.label("This will permanently erase all your rules and transactions so you can start fresh.");
            });
        });
    }

    fn draw_reset_window(&mut self, ctx: &egui::Context) {
        if self.confirm_reset {
            let mut is_open = true;
            let mut perform_reset = false;
            let mut cancel = false;

            egui::Window::new("Confirm Reset")
                .collapsible(false)
                .resizable(false)
                .open(&mut is_open)
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new("Are you absolutely sure?").strong().color(egui::Color32::LIGHT_RED));
                    ui.label("This will permanently erase all your rules, one-off transactions, and cleared checkboxes.");
                    ui.label("Your font color and size will be preserved.");
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        if ui.button("Yes, Erase Everything").clicked() {
                            perform_reset = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });

            if perform_reset {
                let old_color = self.cfg.font_color;
                let old_scale = self.cfg.font_scale;

                self.cfg = FinanceConfig::default();

                self.cfg.font_color = old_color;
                self.cfg.font_scale = old_scale;

                self.cfg.anchor_date = None;
                self.cfg.track_today = false;
                self.anchor_date_str = self.today.fmt_ymd();
                self.initial_anchor_date = self.today;

                self.save_config();
                self.status_msg = "All data has been reset.".to_string();
                self.confirm_reset = false;
            } else if cancel || !is_open {
                self.confirm_reset = false;
            }
        }
    }
}

impl eframe::App for FinanceGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_font_scale(ctx);
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| { self.draw_top_bar(ui); });
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| { ui.label(&self.status_msg); });
        egui::CentralPanel::default().show(ctx, |ui| match self.tab {
            Tab::Balances => self.draw_balances_tab(ui),
            Tab::Transactions => self.draw_transactions_tab(ui),
            Tab::Calendar => self.draw_calendar_tab(ui),
            Tab::Agenda => self.draw_agenda_tab(ui),
        });

        self.draw_reset_window(ctx);

        if self.needs_save && !ctx.input(|i| i.pointer.any_down()) { self.save_config(); }
    }
}

pub fn run_gui(
    config_path: String,
    cfg: FinanceConfig,
    today: CivilDate,
) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 750.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Cashdays",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            Ok(Box::new(FinanceGuiApp::new(config_path, cfg, today)))
        }),
    )
    .map_err(|e| format!("GUI error: {e}"))
}