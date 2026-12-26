use eframe::egui;

use crate::calendar::{days_in_month, month_name, CivilDate};
use crate::money::{drag_fmt, drag_parse, fmt_dollars, fmt_signed, Cents};
use crate::ledger::{
    project_account_balances, project_total_balances, AccountDailyRow, AccountDayEntry,
};
#[cfg(test)]
use crate::rules::keyed_items_on_date_lenient;
use crate::rules::{
    account_name, all_items_on_date_lenient, config_warnings, items_for_account, not_split,
    ss_wednesday_ordinal, transfers_on_date, AccountInfo, ConfigError, DAYS_AHEAD_MAX, FONT_SCALE_MAX, FONT_SCALE_MIN,
    BiweeklyIncomeRule, BiweeklyPaymentRule, FinanceConfig, FixedPaymentRule, MonthlyIncomeRule,
    OneOffItem, QuarterlyPaymentRule, SemiannualPaymentRule, SemimonthlyIncomeRule,
    SocialSecurityRule, SplitPart, ThemeChoice, TransferRule, WeeklyIncomeRule, YearlyPaymentRule,
};

const DONATE_URL: &str = "https://ko-fi.com/futureflow";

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
    if s.is_empty() {
        return Ok(None);
    }
    CivilDate::parse_ymd(s).map_err(|e| format!("{field}: {e}"))?;
    Ok(Some(s.to_string()))
}

fn make_account_id(existing: &[AccountInfo], base: &str) -> String {
    let mut base_id: String = base
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if base_id.is_empty() {
        base_id = "account".to_string();
    }
    if !existing.iter().any(|a| a.id == base_id) {
        return base_id;
    }
    for i in 2..10000 {
        let cand = format!("{base_id}{i}");
        if !existing.iter().any(|a| a.id == cand) {
            return cand;
        }
    }
    format!("account{}", existing.len() + 1)
}

/// Id of the account named "Main" (not case sensitive), if there is one.
fn main_account_id(cfg: &FinanceConfig) -> Option<String> {
    cfg.accounts
        .iter()
        .find(|a| a.name.trim().eq_ignore_ascii_case("main"))
        .map(|a| a.id.clone())
}

/// What Daily Balances lists for a day, without the tags ("[Fixed Payment]", "[One-Off
/// Deposit]" and so on). Transfers keep the word: "Transfer to Savings (-50.00)".
fn day_items(notes: &[String]) -> String {
    if notes.is_empty() {
        return "-".to_string();
    }
    let plain = |note: &String| {
        let name = clean_label(note);
        if note.starts_with("[Transfer") { format!("Transfer {name}") } else { name.to_string() }
    };
    notes.iter().map(plain).collect::<Vec<_>>().join("; ")
}

/// "Check with bank" on the Transactions tab.
struct BankPanel {
    /// The balance typed in.
    shows: String,
    /// From, To, search, Hide cleared and account as they were, to put back when it closes.
    list_before: (String, String, String, bool, Option<String>),
    /// What the button for old items ticked, for its Undo.
    ticked: Vec<String>,
}

/// Description without the "[Rule type] " prefix the engine puts in front of it.
fn clean_label(label: &str) -> &str {
    match label.find("] ") {
        Some(pos) => &label[pos + 2..],
        None => label,
    }
}

/// Colors that must stay readable on both the dark and the light theme.
mod pal {
    use eframe::egui::Color32;
    use std::sync::atomic::{AtomicBool, Ordering};

    static DARK: AtomicBool = AtomicBool::new(true);

    pub fn set_dark(dark: bool) {
        DARK.store(dark, Ordering::Relaxed);
    }
    pub fn dark() -> bool {
        DARK.load(Ordering::Relaxed)
    }
    fn pick(d: Color32, l: Color32) -> Color32 {
        if dark() { d } else { l }
    }
    pub fn red() -> Color32 {
        pick(Color32::LIGHT_RED, Color32::from_rgb(170, 25, 25))
    }
    pub fn green() -> Color32 {
        pick(Color32::LIGHT_GREEN, Color32::from_rgb(20, 120, 40))
    }
    pub fn warn() -> Color32 {
        pick(Color32::YELLOW, Color32::from_rgb(150, 100, 0))
    }
    pub fn muted() -> Color32 {
        pick(Color32::GRAY, Color32::from_rgb(110, 110, 110))
    }
    pub fn highlight() -> Color32 {
        pick(Color32::from_rgb(45, 85, 130), Color32::from_rgb(190, 215, 245))
    }
    pub fn banner_year() -> Color32 {
        pick(Color32::from_rgb(90, 70, 20), Color32::from_rgb(255, 236, 179))
    }
    /// Orange: a rule has a problem but the app keeps working.
    pub fn banner_problem() -> Color32 {
        pick(Color32::from_rgb(120, 70, 10), Color32::from_rgb(255, 224, 178))
    }
    pub fn banner_bill() -> Color32 {
        pick(Color32::from_rgb(120, 40, 40), Color32::from_rgb(255, 205, 205))
    }
    /// Sunday in the Day column of Daily Balances: a purple badge that stands apart from the
    /// blue row highlight, the red low-balance text and the banner colors. Text and badge
    /// have a contrast of about 8:1 (dark) and 9:1 (light). Returns (badge, text).
    pub fn sunday_colors(dark: bool) -> (Color32, Color32) {
        if dark {
            (Color32::from_rgb(95, 40, 125), Color32::from_rgb(255, 230, 140))
        } else {
            (Color32::from_rgb(225, 205, 245), Color32::from_rgb(70, 20, 110))
        }
    }
}

/// Boxes you type in or choose from (amounts, text, dropdowns, tick boxes) are drawn as an empty
/// rectangle with a thin line around it. Buttons keep their filled look, so the two are easy to
/// tell apart. Everything that draws such a box goes through here.
mod boxes {
    use eframe::egui::{self, Color32, Stroke};

    /// The line around a box. `strong` is for a box under the mouse or a dropdown that is open.
    pub fn line(dark: bool, strong: bool) -> Stroke {
        let color = match (dark, strong) {
            (true, false) => Color32::from_rgb(140, 140, 140),
            (true, true) => Color32::from_rgb(220, 220, 220),
            (false, false) => Color32::from_rgb(75, 105, 110),
            (false, true) => Color32::from_rgb(20, 45, 50),
        };
        Stroke::new(1.0_f32, color)
    }

    /// Draws something with the outlined look, then puts the normal look back.
    fn outlined<R>(ui: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let normal = ui.style().clone();
        let v = ui.visuals_mut();
        let dark = v.dark_mode;
        v.extreme_bg_color = Color32::TRANSPARENT;
        let w = &mut v.widgets;
        for (look, strong) in [
            (&mut w.inactive, false),
            (&mut w.hovered, true),
            (&mut w.active, true),
            (&mut w.open, true),
        ] {
            look.bg_fill = Color32::TRANSPARENT;
            look.weak_bg_fill = Color32::TRANSPARENT;
            look.bg_stroke = line(dark, strong);
        }
        let result = draw(ui);
        ui.set_style(normal);
        result
    }

    pub trait BoxedUi {
        /// Like `add`, for an amount or text box.
        fn add_boxed(&mut self, widget: impl egui::Widget) -> egui::Response;
        /// Like `text_edit_singleline`.
        fn text_boxed(&mut self, text: &mut String) -> egui::Response;
        /// Like `checkbox`.
        fn checkbox_boxed(&mut self, on: &mut bool, label: &str) -> egui::Response;
    }

    impl BoxedUi for egui::Ui {
        fn add_boxed(&mut self, widget: impl egui::Widget) -> egui::Response {
            outlined(self, |ui| ui.add(widget))
        }
        fn text_boxed(&mut self, text: &mut String) -> egui::Response {
            outlined(self, |ui| ui.text_edit_singleline(text))
        }
        fn checkbox_boxed(&mut self, on: &mut bool, label: &str) -> egui::Response {
            outlined(self, |ui| ui.checkbox(on, label))
        }
    }

    pub trait BoxedCombo {
        /// Like `show_ui`. The list that drops down keeps the normal look.
        fn show_boxed<R>(
            self,
            ui: &mut egui::Ui,
            list: impl FnOnce(&mut egui::Ui) -> R,
        ) -> egui::InnerResponse<Option<R>>;
    }

    impl BoxedCombo for egui::ComboBox {
        fn show_boxed<R>(
            self,
            ui: &mut egui::Ui,
            list: impl FnOnce(&mut egui::Ui) -> R,
        ) -> egui::InnerResponse<Option<R>> {
            outlined(ui, |ui| self.show_ui(ui, list))
        }
    }
}
use boxes::{BoxedCombo, BoxedUi};

/// Width of the Day column on Daily Balances: fits "Wed" (the widest day) at the current
/// text size.
fn day_col_width(ui: &egui::Ui) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let strong = ui.visuals().strong_text_color();
    let w = ui.fonts(|f| f.layout_no_wrap("Wed".to_string(), font, strong).size().x);
    (w + 12.0).max(40.0)
}

/// One cell of the Day column: "Sun", "Mon", ... Sundays get a colored badge.
fn day_cell(ui: &mut egui::Ui, date: CivilDate, width: f32, height: f32) {
    let abbr = crate::calendar::weekday_abbr(date);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let h = height.max(ui.text_style_height(&egui::TextStyle::Body));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover());
    if date.weekday_sun0() == 0 {
        let (bg, fg) = pal::sunday_colors(ui.visuals().dark_mode);
        ui.painter().rect_filled(rect.shrink2(egui::vec2(1.0, 1.0)), 4.0, bg);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            abbr,
            font,
            fg,
        );
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            abbr,
            font,
            ui.visuals().text_color(),
        );
    }
}

/// "1 transfer", "2 transfers".
fn count_of(n: usize, thing: &str) -> String {
    format!("{n} {thing}{}", if n == 1 { "" } else { "s" })
}

/// Scroll bars that are easy to see and grab: wide, beside the content instead of over it, and
/// shown whenever there is more to scroll to (egui's own are thin and fade away). The handle
/// uses the strong foreground color of the theme: light gray on dark, dark gray on light.
fn scroll_bars() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        bar_width: 14.0,
        handle_min_length: 36.0,
        foreground_color: true,
        ..egui::style::ScrollStyle::solid()
    }
}

/// How far to scroll the Transactions list in one frame while drag-selecting, for a pointer
/// at height `y`. Inside the list, away from the edges: 0. Within two rows of the top edge,
/// or above it: a positive step (scroll up); within two rows of the bottom edge, or below
/// it: a negative step (scroll down). It starts at 3 rows a second and speeds up the closer
/// the pointer gets to the edge, reaching 25 rows a second at the edge and beyond, so a
/// maximized window (where the pointer can't go past the edge) still scrolls quickly.
fn tx_drag_scroll_step(y: f32, clip: egui::Rect, row_h: f32, dt: f32) -> f32 {
    let zone = 2.0 * row_h;
    let rows_per_sec = |depth: f32| 3.0 + 22.0 * (depth / zone).clamp(0.0, 1.0);
    let frame = dt.clamp(1.0 / 240.0, 0.1);
    if y < clip.min.y + zone {
        rows_per_sec(clip.min.y + zone - y) * row_h * frame
    } else if y > clip.max.y - zone {
        -rows_per_sec(y - (clip.max.y - zone)) * row_h * frame
    } else {
        0.0
    }
}

/// What a Transactions row shows and counts when a one-off is split.
struct TxSplit {
    /// The parts in one line. None when it isn't split.
    note: Option<String>,
    /// What the totals add up: all of the amount, or only the parts a search found.
    counted: Cents,
}

fn tx_cell(ui: &mut egui::Ui, text: egui::RichText, selected: bool) -> egui::Response {
    let text = if selected {
        text.background_color(pal::highlight())
    } else {
        text
    };
    ui.add(
        egui::Label::new(text)
            .selectable(false)
            .sense(egui::Sense::click_and_drag()),
    )
}

/// Going to the tray when started at login (--autostart).
///
/// eframe keeps a new window hidden until its first frame is drawn and then shows it, so
/// hiding it during the first frame does nothing: eframe shows it again right after. That is
/// why the window waits `SETTLE` before it hides. The tray may also start a few seconds after
/// Cashdays at login, so it keeps checking until `GIVE_UP`; with no tray by then, the window
/// stays open, because closing it would quit.
#[derive(Clone, Copy, Debug)]
struct StartInTray {
    started: std::time::Instant,
}

#[derive(Debug, PartialEq, Eq)]
enum StartInTrayStep {
    Wait,
    Hide,
    GiveUp,
}

impl StartInTray {
    const SETTLE: std::time::Duration = std::time::Duration::from_millis(1500);
    const GIVE_UP: std::time::Duration = std::time::Duration::from_secs(30);

    fn new(started: std::time::Instant) -> Self {
        Self { started }
    }

    fn step(&self, now: std::time::Instant, tray_online: bool) -> StartInTrayStep {
        let waited = now.saturating_duration_since(self.started);
        if waited < Self::SETTLE {
            StartInTrayStep::Wait
        } else if tray_online {
            StartInTrayStep::Hide
        } else if waited >= Self::GIVE_UP {
            StartInTrayStep::GiveUp
        } else {
            StartInTrayStep::Wait
        }
    }
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    Balances,
    Calendar,
    Transactions,
    RulesAndGuides,
    Settings,
    Features,
}

/// One line under a date in the calendar journal.
struct JournalRow {
    text: String,
    amount: String,
    account: String,
    kind: JournalKind,
}

enum JournalKind {
    Deposit,
    /// A bill or a transfer.
    Other,
    /// An account's end-of-day balance; `low` when it is under "Warn below".
    Balance { low: bool },
}

/// Dates with the balance of each account, in the order of `FinanceConfig::accounts`.
type MonthBalances = Vec<(CivilDate, Vec<Cents>)>;

/// The last month `journal_balances` worked out, and what it was worked out from.
struct JournalCache {
    year: i32,
    month: u32,
    today: CivilDate,
    cfg: FinanceConfig,
    result: Result<MonthBalances, String>,
}

pub struct FinanceGuiApp {
    journal_cache: Option<JournalCache>,
    /// Said again after the save that follows a change, so "Saved ..." doesn't hide it.
    done_msg: Option<String>,
    tray: std::sync::Arc<crate::desktop_reminders::TrayShared>,
    /// Set when the user really wants to quit (Quit button / tray Quit).
    allow_close: bool,
    window_hidden: bool,
    /// True when started with --today, so the date never changes on its own.
    today_fixed: bool,
    config_path: String,
    cfg: FinanceConfig,
    today: CivilDate,
    tab: Tab,
    cal_year: i32,
    cal_month: u32,
    status_msg: String,
    /// Settings > Updates.
    updater: crate::updates::Updater,
    needs_save: bool,
    highlight_from: Option<CivilDate>,
    /// "All" account view vs a specific account id.
    balance_filter_account_id: Option<String>,
    transaction_filter_account_id: Option<String>,
    /// Target account for new rules added from the Agenda tab.
    add_to_account_id: String,
    /// Transactions selected (by clear-key) for the running sum on the Transactions tab.
    tx_selected: std::collections::HashSet<String>,
    /// Row index where the current drag-selection started.
    tx_drag_anchor: Option<usize>,
    /// Shared vertical scroll offset for the two halves of the all-accounts table.
    multi_scroll_y: f32,
    /// Height of the scrolling part of the right half. The left half is kept the same height, so
    /// both reach the last row together when the right half has a sideways scroll bar.
    multi_view_h: f32,
    /// Horizontal scroll offset shared by the (frozen) header and the data of the right half.
    multi_scroll_x: f32,
    /// Content width of the right half's data, so the header can be padded to match.
    multi_content_w: f32,
    /// Transactions tab: hide rows already marked cleared.
    tx_hide_cleared: bool,
    /// Transactions tab: the list has a cleared row, so "End of Cleared" can be clicked.
    tx_has_cleared: bool,
    /// Transactions tab: text typed into the description search box.
    tx_search: String,
    /// Agenda: the one-off whose parts are open for editing.
    split_open: Option<usize>,
    /// The Transactions tab was opened by clicking a day on the Perpetual Calendar.
    tx_from_calendar: bool,
    /// "Check with bank" is open on the Transactions tab.
    bank: Option<BankPanel>,
    /// Rows cleared while "Hide cleared" is on stay visible until the toggle is flipped.
    tx_keep_visible: std::collections::HashSet<String>,
    /// Transactions tab date range (text boxes; invalid text falls back to the default).
    tx_from_buf: String,
    tx_to_buf: String,
    /// Text typed into the Anchor date box (committed to cfg only when valid).
    anchor_buf: String,
    /// When true, the next Daily Balances frame scrolls the today row into view.
    scroll_to_today: bool,
    /// Agenda > Accounts: the account whose starting balance may be edited right now (after
    /// the person confirmed in the popup). Locked again by Done or by leaving the Agenda.
    unlocked_balance: Option<String>,
    /// Agenda > Accounts: the account whose Edit button was clicked, waiting for the popup.
    confirm_unlock_balance: Option<String>,
    /// Settings: the Anchor Date may be edited right now (it was not set yet, or the person
    /// confirmed in the popup). Locked again by Done or by leaving Settings.
    anchor_unlocked: bool,
    /// Settings: the Anchor Date's Edit button was clicked, waiting for the popup.
    confirm_unlock_anchor: bool,
    /// Shows the "Delete all transactions?" confirmation popup.
    confirm_delete_transactions: bool,
    /// Shows the "clear one-off entries dated before the anchor date" confirmation popup.
    confirm_clear_past_oneoffs: bool,

    new_account_name: String,
    new_account_starting: Cents,

    new_transfer_name: String,
    new_transfer_from: String,
    new_transfer_to: String,
    new_transfer_amount: Cents,
    new_transfer_date: String,

    new_monthly_name: String,
    new_monthly_amount: Cents,
    new_monthly_day: u32,
    new_monthly_from: String,
    new_monthly_to: String,

    new_semimonthly_name: String,
    new_semimonthly_amount: Cents,
    new_semimonthly_day_a: u32,
    new_semimonthly_day_b: u32,
    new_semimonthly_from: String,
    new_semimonthly_to: String,

    new_weekly_name: String,
    new_weekly_amount: Cents,
    new_weekly_start: String,
    new_weekly_from: String,
    new_weekly_to: String,

    new_ss_name: String,
    new_ss_amount: Cents,
    new_ss_birth_day: u32,
    new_ss_override_enabled: bool,
    new_ss_override_day: u32,
    new_ss_from: String,
    new_ss_to: String,

    new_fixed_name: String,
    new_fixed_amount: Cents,
    new_fixed_day: u32,
    new_fixed_from: String,
    new_fixed_to: String,

    new_yearly_name: String,
    new_yearly_amount: Cents,
    new_yearly_month: u32,
    new_yearly_day: u32,
    new_yearly_from: String,
    new_yearly_to: String,

    new_semiannual_name: String,
    new_semiannual_amount: Cents,
    new_semiannual_start_month: u32,
    new_semiannual_day: u32,
    new_semiannual_from: String,
    new_semiannual_to: String,

    new_quarterly_name: String,
    new_quarterly_amount: Cents,
    new_quarterly_start_month: u32,
    new_quarterly_day: u32,
    new_quarterly_from: String,
    new_quarterly_to: String,

    new_biweekly_name: String,
    new_biweekly_amount: Cents,
    new_biweekly_start: String,
    new_biweekly_from: String,
    new_biweekly_to: String,

    new_biweekly_payment_name: String,
    new_biweekly_payment_amount: Cents,
    new_biweekly_payment_start: String,
    new_biweekly_payment_from: String,
    new_biweekly_payment_to: String,

    new_oneoff_name: String,
    new_oneoff_amount: Cents,
    /// Today, until another date is typed. Back to today once that one-off is added.
    new_oneoff_date: String,

    /// What the config file looked like when this window last read or wrote it. If it differs
    /// at save time, another window changed it.
    disk_stamp: crate::storage::Stamp,
    /// Account whose Remove button was clicked, waiting for the user to confirm.
    pending_remove_account: Option<String>,
    /// In that dialog: the account to move the rules to, or None to delete them with it.
    remove_move_to: Option<String>,
    /// In that dialog: the user has picked Move or Delete (nothing is picked for them).
    remove_choice_made: bool,
    /// Settings > Backups: the files in the backups folder, newest first. None = read the
    /// folder again on the next frame.
    backups: Option<Vec<crate::backup::BackupFile>>,
    /// A backup whose Restore button was clicked, waiting for the user to confirm.
    pending_restore: Option<crate::backup::BackupFile>,
    /// Another window changed the config file. Saving is paused until the user picks
    /// Reload or Keep mine in the banner.
    external_change: bool,
    /// The settings as this window last read or wrote them, to tell whether it has edits of its
    /// own. Without any, a change from outside is simply loaded (see `load_outside_change`).
    saved_cfg: FinanceConfig,
    /// When loading a change from outside last failed, so it isn't tried on every frame.
    outside_load_failed: Option<std::time::Instant>,
    /// Moves cleared marks along while a bill, paycheck or one-off is edited.
    mark_keeper: crate::marks::MarkKeeper,
    /// The data file on disk was saved by a newer Cashdays (or its version can't be read).
    /// While set, nothing is written to the file and the file is not reloaded.
    file_problem: Option<ConfigError>,
    last_disk_check: std::time::Instant,
    /// Width of the Font / Color / Today group in the top bar, measured on the last frame.
    top_bar_right_w: f32,
    /// Settings > Starting Cashdays: the autostart file (None when there is no home folder or
    /// this system has no autostart folder). Tests point it at a scratch folder.
    autostart_file: Option<std::path::PathBuf>,
    /// The autostart file is there and switched on, so Cashdays starts at login.
    autostart_on: bool,
    /// What happened the last time the checkbox was clicked (shown under it).
    autostart_note: String,
    /// Started at login with --autostart: hide the window once the tray icon is up.
    start_in_tray: Option<StartInTray>,
    /// The window's size and position the last time it was neither maximized nor minimized.
    normal_place: Option<WindowPlace>,
    /// Set when the window was hidden to the tray: how to put it back when it is shown.
    hidden_place: Option<HiddenPlace>,
    /// After coming back from the tray maximized: the steps still to do (see `window_shown`).
    restore: Option<Restore>,
}

/// Putting a maximized window back after the tray, one step at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Restore {
    /// The size and place un-maximize should go back to.
    normal: WindowPlace,
    /// The next step: `SetNormalSize`, then `Maximize`.
    next: RestoreStep,
    /// When to do it.
    at: std::time::Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RestoreStep {
    SetNormalSize,
    Maximize,
}

/// Size (and position, when the desktop tells it) of the window when it isn't maximized.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WindowPlace {
    size: egui::Vec2,
    pos: Option<egui::Pos2>,
}

/// How the window looked when it went to the tray.
#[derive(Clone, Copy, Debug, PartialEq)]
struct HiddenPlace {
    maximized: bool,
    normal: Option<WindowPlace>,
}

/// Size the main window opens at. Also used to un-maximize to when no other size is known.
const WINDOW_SIZE: [f32; 2] = [1100.0, 750.0];

/// Wait between the steps of putting a maximized window back, so the window manager has
/// finished one step before the next.
const RESTORE_STEP: std::time::Duration = std::time::Duration::from_millis(150);

impl FinanceGuiApp {
    pub fn new(config_path: String, mut cfg: FinanceConfig, today: CivilDate) -> Self {
        cfg.ensure_accounts();
        let saved_cfg_at_start = cfg.clone();
        // First run with bill reminders: only bills from today on get reminders.
        let seeded_bills = crate::reminders::seed_since(&mut cfg, today);
        // First run with "deposits wait until cleared": only deposits from today on wait.
        let seeded_deposits = crate::rules::seed_deposits_wait(&mut cfg, today);
        // First run with this feature: treat the current year as already handled, so the
        // reminder first appears when the next year begins.
        let seeded_reminder = cfg.reminder_dismissed_year.is_none();
        if seeded_reminder {
            cfg.reminder_dismissed_year = Some(today.year);
        }
        let first_id = cfg.accounts[0].id.clone();
        // Daily Balances opens on the account named "Main" when there is one.
        let main_id = main_account_id(&cfg);
        let default_date = today.fmt_ymd();
        let anchor_buf = cfg.anchor_date.clone().unwrap_or_default();
        let disk_stamp = crate::storage::stamp(&config_path);
        let days_ahead = cfg.days_ahead;
        let app = Self {
            tray: Default::default(),
            allow_close: false,
            window_hidden: false,
            today_fixed: true,
            config_path,
            cfg,
            today,
            tab: Tab::Balances,
            cal_year: today.year,
            cal_month: today.month,
            status_msg: "Ready".to_string(),
            updater: crate::updates::Updater::detect(),
            needs_save: seeded_reminder || seeded_bills || seeded_deposits,
            highlight_from: None,
            balance_filter_account_id: main_id,
            transaction_filter_account_id: None,
            add_to_account_id: first_id.clone(),
            tx_selected: std::collections::HashSet::new(),
            tx_drag_anchor: None,
            multi_scroll_y: 0.0,
            multi_view_h: f32::INFINITY,
            journal_cache: None,
            done_msg: None,
            multi_scroll_x: 0.0,
            multi_content_w: 0.0,
            tx_hide_cleared: false,
            tx_has_cleared: false,
            tx_search: String::new(),
            split_open: None,
            tx_from_calendar: false,
            bank: None,
            tx_keep_visible: std::collections::HashSet::new(),
            tx_from_buf: today.add_days(-7).fmt_ymd(),
            tx_to_buf: today.add_days(days_ahead).fmt_ymd(),
            anchor_buf,
            scroll_to_today: true,
            unlocked_balance: None,
            confirm_unlock_balance: None,
            anchor_unlocked: false,
            confirm_unlock_anchor: false,
            confirm_delete_transactions: false,
            confirm_clear_past_oneoffs: false,

            new_account_name: String::new(),
            new_account_starting: 0,

            new_transfer_name: "Transfer".to_string(),
            new_transfer_from: first_id.clone(),
            new_transfer_to: first_id.clone(),
            new_transfer_amount: 10000,
            new_transfer_date: default_date.clone(),

            new_monthly_name: "New Monthly Income".to_string(),
            new_monthly_amount: 100000,
            new_monthly_day: 1,
            new_monthly_from: String::new(),
            new_monthly_to: String::new(),

            new_semimonthly_name: "New Semimonthly Pay".to_string(),
            new_semimonthly_amount: 100000,
            new_semimonthly_day_a: 1,
            new_semimonthly_day_b: 15,
            new_semimonthly_from: String::new(),
            new_semimonthly_to: String::new(),

            new_weekly_name: "New Weekly Pay".to_string(),
            new_weekly_amount: 50000,
            new_weekly_start: default_date.clone(),
            new_weekly_from: String::new(),
            new_weekly_to: String::new(),

            new_ss_name: "New Social Security".to_string(),
            new_ss_amount: 150000,
            new_ss_birth_day: 1,
            new_ss_override_enabled: false,
            new_ss_override_day: 3,
            new_ss_from: String::new(),
            new_ss_to: String::new(),

            new_fixed_name: "New Bill".to_string(),
            new_fixed_amount: 10000,
            new_fixed_day: 15,
            new_fixed_from: String::new(),
            new_fixed_to: String::new(),

            new_yearly_name: "New Yearly Bill".to_string(),
            new_yearly_amount: 20000,
            new_yearly_month: 6,
            new_yearly_day: 1,
            new_yearly_from: String::new(),
            new_yearly_to: String::new(),

            new_semiannual_name: "New Semiannual Bill".to_string(),
            new_semiannual_amount: 40000,
            new_semiannual_start_month: 4,
            new_semiannual_day: 15,
            new_semiannual_from: String::new(),
            new_semiannual_to: String::new(),

            new_quarterly_name: "New Quarterly Bill".to_string(),
            new_quarterly_amount: 30000,
            new_quarterly_start_month: 1,
            new_quarterly_day: 15,
            new_quarterly_from: String::new(),
            new_quarterly_to: String::new(),

            new_biweekly_name: "New Biweekly Pay".to_string(),
            new_biweekly_amount: 80000,
            new_biweekly_start: default_date.clone(),
            new_biweekly_from: String::new(),
            new_biweekly_to: String::new(),

            new_biweekly_payment_name: "New Biweekly Payment".to_string(),
            new_biweekly_payment_amount: 20000,
            new_biweekly_payment_start: default_date.clone(),
            new_biweekly_payment_from: String::new(),
            new_biweekly_payment_to: String::new(),

            new_oneoff_name: "New Item".to_string(),
            new_oneoff_amount: 15000,
            new_oneoff_date: default_date,
            disk_stamp,
            pending_remove_account: None,
            remove_move_to: None,
            remove_choice_made: false,
            backups: None,
            pending_restore: None,
            external_change: false,
            saved_cfg: saved_cfg_at_start,
            outside_load_failed: None,
            mark_keeper: Default::default(),
            file_problem: None,
            last_disk_check: std::time::Instant::now(),
            top_bar_right_w: 0.0,
            autostart_file: None,
            autostart_on: false,
            autostart_note: String::new(),
            start_in_tray: None,
            normal_place: None,
            hidden_place: None,
            restore: None,
        };
        let mut app = app;
        app.autostart_file = crate::autostart::autostart_file();
        app.autostart_on = app
            .autostart_file
            .as_deref()
            .is_some_and(crate::autostart::is_enabled);
        // Keep the phone file fresh on every start (errors are ignored here).
        let _ = app.export_lowest_balance();
        app
    }

    /// Writes `export/lowest_balance.txt` next to the config file (see `export.rs`).
    fn export_lowest_balance(&self) -> Result<(), String> {
        crate::export::write_report(&self.config_path, &self.cfg, self.today).map(|_| ())
    }

    /// Refreshes the phone file and shows a problem in the status line (used when the
    /// window is shown, hidden, closed, or the date changes).
    fn refresh_phone_file(&mut self) {
        if let Err(e) = self.export_lowest_balance() {
            self.status_msg = format!("Phone file could not be written: {e}");
        }
    }

    fn apply_font_scale(&mut self, ctx: &egui::Context) {
        self.cfg.font_scale = crate::rules::clamp_font_scale(self.cfg.font_scale);
        let pref = match self.cfg.theme {
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        };
        ctx.set_theme(pref);
        let mut style = (*ctx.style()).clone();
        pal::set_dark(style.visuals.dark_mode);
        let base_body = 14.0 * self.cfg.font_scale;
        let base_heading = 20.0 * self.cfg.font_scale;
        let base_small = 12.0 * self.cfg.font_scale;

        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::new(base_body, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::new(base_body, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(base_heading, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::new(base_small, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::new(base_body, egui::FontFamily::Monospace),
        );

        let c = if style.visuals.dark_mode {
            self.cfg.font_color
        } else {
            self.cfg.font_color_light
        };
        if !style.visuals.dark_mode {
            // Light mode uses the Snowblind Sunset colors.
            let col = |r: u8, g: u8, b: u8| egui::Color32::from_rgb(r, g, b);
            let background = col(205, 227, 236);
            let panel = col(185, 211, 213);
            let widget = col(151, 182, 175);
            let accent = col(121, 163, 166);
            let v = &mut style.visuals;
            v.panel_fill = background;
            v.window_fill = background;
            v.extreme_bg_color = background;
            v.faint_bg_color = panel;
            v.widgets.noninteractive.bg_fill = panel;
            v.widgets.noninteractive.weak_bg_fill = panel;
            v.widgets.inactive.bg_fill = widget;
            v.widgets.inactive.weak_bg_fill = widget;
            v.widgets.hovered.bg_fill = accent;
            v.widgets.hovered.weak_bg_fill = accent;
            v.widgets.active.bg_fill = accent;
            v.widgets.active.weak_bg_fill = accent;
            v.selection.bg_fill = accent;
        }
        style.visuals.override_text_color = Some(egui::Color32::from_rgb(c[0], c[1], c[2]));
        style.spacing.scroll = scroll_bars();
        ctx.set_style(style);
    }

    /// Saves, unless another window changed the file and the user hasn't chosen yet.
    fn save_config(&mut self) {
        // Look again right before saving. `poll_external_change` only looks every 2 seconds, and
        // a change that arrived since then (from a phone, through Syncthing) would be lost.
        if !self.external_change && self.file_problem.is_none() {
            self.look_for_external_change();
        }
        if self.file_problem.is_some() {
            self.status_msg = "NOT SAVED: the data file is from a newer version of Cashdays, \
                so this window will not change it (see the red bar at the top)."
                .to_string();
            return;
        }
        if self.external_change {
            self.status_msg = "NOT SAVED: your data was also changed on your phone or in another window. \
                Choose Reload or Keep mine in the red bar at the top."
                .to_string();
            return;
        }
        self.write_config();
    }

    /// Checks (at most every 2 seconds) whether another window changed the config file.
    fn poll_external_change(&mut self) {
        if self.external_change
            || self.file_problem.is_some()
            || self.last_disk_check.elapsed() < std::time::Duration::from_secs(2)
        {
            return;
        }
        self.last_disk_check = std::time::Instant::now();
        self.look_for_external_change();
    }

    /// Asks for a choice (Reload / Keep mine) if the file isn't the one this window last read
    /// or wrote.
    fn look_for_external_change(&mut self) {
        let now = crate::storage::stamp(&self.config_path);
        if crate::storage::changed_externally(&self.disk_stamp, &now) {
            // Someone replaced the file. If it is now from a newer Cashdays, lock instead of
            // offering Reload / Keep mine: neither may touch it.
            match crate::storage::refuse_if_newer(&self.config_path) {
                Err(problem) => self.file_problem = Some(problem),
                Ok(()) => self.external_change = true,
            }
        }
    }

    /// True when this window has edits that aren't in the file it last read or wrote.
    fn has_unsaved_edits(&self) -> bool {
        if self.needs_save {
            return true;
        }
        // Journal view is part of the settings but is never saved.
        let mut saved = self.saved_cfg.clone();
        saved.calendar_journal = self.cfg.calendar_journal;
        saved != self.cfg
    }

    /// Loads a change made outside this window (on the phone, or in another window) without
    /// asking, when this window has nothing of its own to lose. With unsaved edits here, the
    /// Reload / Keep mine bar asks instead. Waits while something is being typed or a question
    /// is open, because the rows may move.
    fn load_outside_change(&mut self, typing: bool) {
        if !self.external_change || self.file_problem.is_some() || self.has_unsaved_edits() {
            return;
        }
        let in_fields = typing && matches!(self.tab, Tab::RulesAndGuides | Tab::Settings);
        let question_open = self.pending_remove_account.is_some()
            || self.pending_restore.is_some()
            || self.confirm_unlock_balance.is_some()
            || self.unlocked_balance.is_some()
            || self.confirm_delete_transactions;
        let failed_just_now = self
            .outside_load_failed
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2));
        if in_fields || question_open || failed_just_now {
            return;
        }
        let journal = self.cfg.calendar_journal;
        self.reload_config();
        if self.external_change || self.file_problem.is_some() {
            self.outside_load_failed = Some(std::time::Instant::now());
            return;
        }
        self.outside_load_failed = None;
        self.cfg.calendar_journal = journal;
        self.status_msg = "Loaded changes made on your phone or in another window".to_string();
        self.refresh_phone_file();
    }

    /// Throws away this window's unsaved edits and loads the file as it is now.
    fn reload_config(&mut self) {
        // Taken before reading: a change that lands in between is then noticed, not missed.
        let stamp = crate::storage::stamp(&self.config_path);
        let loaded = match std::fs::read_to_string(&self.config_path) {
            Err(e) => Err(ConfigError::Other(e.to_string())),
            Ok(raw) => crate::rules::parse_config_text(&raw, &self.config_path).map(|p| p.cfg),
        };
        if let Err(ConfigError::TooNew(n)) = &loaded {
            self.file_problem = Some(ConfigError::TooNew(n.clone()));
            self.external_change = false;
            self.status_msg = "Not reloaded: the data file is from a newer version of Cashdays.".to_string();
            return;
        }
        let loaded = loaded.map_err(|e| e.to_string());
        match loaded {
            Ok(cfg) => {
                // Keep the parts open only if the same one-off is still in that place.
                self.split_open = self
                    .split_open
                    .filter(|&i| self.cfg.one_off_items.get(i) == cfg.one_off_items.get(i));
                self.cfg = cfg;
                self.disk_stamp = stamp;
                self.saved_cfg = self.cfg.clone();
                self.external_change = false;
                self.needs_save = false;
                // A file from before this rule (an old backup, say): start it today.
                if crate::rules::seed_deposits_wait(&mut self.cfg, self.today) {
                    self.needs_save = true;
                }
                self.anchor_buf = self.cfg.anchor_date.clone().unwrap_or_default();
                let exists = |id: &Option<String>, cfg: &FinanceConfig| {
                    id.as_ref().map_or(true, |i| cfg.accounts.iter().any(|a| &a.id == i))
                };
                if !exists(&self.balance_filter_account_id, &self.cfg) {
                    self.balance_filter_account_id = None;
                }
                if !exists(&self.transaction_filter_account_id, &self.cfg) {
                    self.transaction_filter_account_id = None;
                }
                if !self.cfg.accounts.iter().any(|a| a.id == self.add_to_account_id) {
                    self.add_to_account_id = self.cfg.accounts[0].id.clone();
                }
                self.pending_remove_account = None;
                self.status_msg = "Reloaded the data file changed by another window".to_string();
            }
            Err(e) => {
                self.status_msg = format!("Could not reload ({e}); keeping what is on screen");
            }
        }
    }

    /// Red bar shown on every tab while another window's changes are waiting.
    fn draw_conflict_bar(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        let mut keep = false;
        egui::Frame::new()
            .fill(pal::banner_bill())
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(pal::red(), egui::RichText::new("Your data was changed on your phone or in another window, and here too.").strong());
                    ui.label("Saving is paused here until you choose:");
                    if ui
                        .button("Reload")
                        .on_hover_text("Discard this window's unsaved edits and load the file as it is now")
                        .clicked()
                    {
                        reload = true;
                    }
                    if ui
                        .button("Keep mine")
                        .on_hover_text("Save this window's version over the file; the other version is kept as a copy")
                        .clicked()
                    {
                        keep = true;
                    }
                });
            });
        if reload {
            self.reload_config();
        } else if keep {
            self.external_change = false;
            self.write_config();
            self.needs_save = false;
        }
    }

    /// Red bar: the data file is from a newer Cashdays, so nothing here will be saved.
    fn draw_newer_file_bar(&mut self, ui: &mut egui::Ui) {
        let text = self.file_problem.as_ref().map(|p| p.to_string()).unwrap_or_default();
        let mut check = false;
        egui::Frame::new()
            .fill(pal::banner_bill())
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.colored_label(
                        pal::red(),
                        egui::RichText::new(
                            "Saving is switched off. Changes you make in this window will NOT be saved.",
                        )
                        .strong(),
                    );
                    ui.label(&text);
                    if ui
                        .button("Check again")
                        .on_hover_text("Look at the file again, for example after you restored an older copy")
                        .clicked()
                    {
                        check = true;
                    }
                });
            });
        if check {
            match crate::storage::refuse_if_newer(&self.config_path) {
                Err(problem) => {
                    self.file_problem = Some(problem);
                    self.status_msg = "The data file is still from a newer version.".to_string();
                }
                Ok(()) => {
                    // The file is readable again. Let the person choose which version to keep.
                    self.file_problem = None;
                    self.external_change = true;
                    self.status_msg = "The data file can be used again. Choose Reload or Keep mine.".to_string();
                }
            }
        }
    }

    /// Orange bar listing every rule with an invalid date. Stays until the rules are fixed.
    fn draw_warning_bar(&mut self, ui: &mut egui::Ui, warnings: &[crate::rules::ScheduleWarning]) {
        const SHOWN: usize = 6;
        let mut go = false;
        egui::Frame::new()
            .fill(pal::banner_problem())
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    let left_out = warnings.iter().filter(|w| w.rule_left_out).count();
                    let head = if left_out > 0 {
                        format!(
                            "{left_out} bill/income rule(s) are being left out because of an invalid date. \
                             Everything else still works."
                        )
                    } else {
                        "A date in your rules is invalid and is being ignored.".to_string()
                    };
                    ui.colored_label(pal::warn(), egui::RichText::new(head).strong());
                    for w in warnings.iter().take(SHOWN) {
                        ui.label(format!("• {w}"));
                    }
                    if warnings.len() > SHOWN {
                        ui.label(format!("… and {} more", warnings.len() - SHOWN));
                    }
                    if ui.button("Fix in Agenda").clicked() {
                        go = true;
                    }
                });
            });
        if go {
            self.tab = Tab::RulesAndGuides;
        }
    }

    /// Shown on the Balances tab when the projection cannot be calculated.
    fn draw_projection_error(&mut self, ui: &mut egui::Ui, error: &str) {
        ui.colored_label(
            pal::red(),
            egui::RichText::new("The balance projection can't be calculated.").strong(),
        );
        ui.colored_label(pal::red(), error);
        ui.label("Your Transactions and Calendar tabs still work. Fix the rule named above:");
        if ui.button("Fix in Agenda").clicked() {
            self.tab = Tab::RulesAndGuides;
        }
    }

    fn write_config(&mut self) {
        // Last line of defence, checked on every write (Save, Keep mine, removing an account):
        // never replace a file that a newer Cashdays wrote.
        if let Err(problem) = crate::storage::refuse_if_newer(&self.config_path) {
            self.file_problem = Some(problem);
            self.status_msg = "NOT SAVED: the data file is from a newer version of Cashdays.".to_string();
            return;
        }
        let json = match serde_json::to_string_pretty(&self.cfg) {
            Ok(j) => j,
            Err(e) => {
                self.status_msg = format!("Serialize failed: {e}");
                return;
            }
        };
        // Warning, not an error: if another Cashdays window changed the file since this one
        // read or wrote it, keep a copy of their version before replacing it.
        let mut warning = String::new();
        let now = crate::storage::stamp(&self.config_path);
        if crate::storage::changed_externally(&self.disk_stamp, &now) {
            warning = match crate::storage::keep_copy_of_disk_version(&self.config_path) {
                Ok(copy) => format!(
                    " WARNING: the file was changed by another window; its version was kept as {copy}."
                ),
                Err(e) => format!(
                    " WARNING: the file was changed by another window and its version could not be kept ({e})."
                ),
            };
        }
        match crate::storage::write_atomic(&self.config_path, &json) {
            Ok(()) => {
                self.disk_stamp = crate::storage::stamp(&self.config_path);
                self.saved_cfg = self.cfg.clone();
                self.status_msg = format!("Saved {}.{warning}", self.config_path);
                self.needs_save = false;
                if let Err(e) = self.export_lowest_balance() {
                    self.status_msg = format!("Saved, but phone file failed: {e}.{warning}");
                }
            }
            Err(e) => self.status_msg = format!("Save failed: {e}"),
        }
    }

    fn shift_month(&mut self, delta_months: i32) {
        let total = (self.cal_year * 12 + (self.cal_month as i32 - 1)) + delta_months;
        self.cal_year = total.div_euclid(12);
        self.cal_month = (total.rem_euclid(12) + 1) as u32;
    }

    /// Tab buttons on the left; Font, Color and Today on the right. When the window is too
    /// narrow for both (or the font is large), the right-hand group moves to its own line
    /// instead of covering the tab buttons.
    fn draw_top_bar(&mut self, ui: &mut egui::Ui) {
        let mut fits = false;
        // Wrapped, so at a very large font the tab buttons continue on a second line.
        ui.horizontal_wrapped(|ui| {
            ui.heading("Cashdays");
            ui.separator();
            ui.selectable_value(&mut self.tab, Tab::Balances, "Daily Balances");
            ui.selectable_value(&mut self.tab, Tab::Calendar, "Perpetual Calendar");
            ui.selectable_value(&mut self.tab, Tab::Transactions, "Transactions");
            ui.selectable_value(&mut self.tab, Tab::RulesAndGuides, "Agenda");
            ui.selectable_value(&mut self.tab, Tab::Settings, "Settings");
            ui.selectable_value(&mut self.tab, Tab::Features, "Features");
            fits = ui.available_size_before_wrap().x >= self.top_bar_right_w;
            if fits {
                self.draw_top_bar_right(ui);
            }
        });
        if !fits {
            ui.horizontal(|ui| self.draw_top_bar_right(ui));
        }
    }

    /// Font size, font color and today's date, right-aligned. Remembers how wide it was, so
    /// the next frame knows whether it fits beside the tabs.
    fn draw_top_bar_right(&mut self, ui: &mut egui::Ui) {
        self.top_bar_right_w = ui
            .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("Today: {}", self.today.fmt_ymd()));
                ui.separator();
                if ui.button("A+").on_hover_text("Larger text (exact size in Settings)").clicked() {
                    self.font_bigger();
                }
                if ui.button("A-").on_hover_text("Smaller text (exact size in Settings)").clicked() {
                    self.font_smaller();
                }
                ui.label("Font:");
                ui.min_rect().width() + ui.spacing().item_spacing.x
            })
            .inner;
    }

    fn font_bigger(&mut self) {
        self.cfg.font_scale = (self.cfg.font_scale + 0.1).min(FONT_SCALE_MAX);
        self.needs_save = true;
    }

    fn font_smaller(&mut self) {
        self.cfg.font_scale = (self.cfg.font_scale - 0.1).max(FONT_SCALE_MIN);
        self.needs_save = true;
    }

    /// Anchor date start of the projection (falls back to today if unset/invalid).
    fn anchor_start(&self) -> CivilDate {
        match &self.cfg.anchor_date {
            Some(s) => CivilDate::parse_ymd(s).unwrap_or(self.today),
            None => self.today,
        }
    }

    /// Number of days to project from `start` so that `days_ahead` days beyond today are
    /// always covered, even when the anchor date is far in the past.
    fn horizon_days(&self, start: CivilDate) -> i64 {
        let since_start = (self.today.to_days() - start.to_days()) as i64;
        since_start.max(0) + self.cfg.days_ahead
    }

    /// Anchor date text box + "Today" button. Shared by the first-time prompt on Daily
    /// Balances and the permanent home of the setting on the Agenda tab.
    fn anchor_editor(&mut self, ui: &mut egui::Ui) {
        ui.label("Anchor date:");
        let edit = ui
            .add_boxed(
                egui::TextEdit::singleline(&mut self.anchor_buf)
                    .desired_width(110.0)
                    .hint_text("YYYY-MM-DD"),
            )
            .on_hover_text(
                "Date your starting balances are true as of (the day you set up your Main account).\n\
                 Daily Balances always begin on this date.",
            );
        if edit.changed() {
            let t = self.anchor_buf.trim().to_string();
            if CivilDate::parse_ymd(&t).is_ok() {
                self.cfg.anchor_date = Some(t);
                self.needs_save = true;
            }
        }
        if ui
            .button("Today")
            .on_hover_text("Anchor to today's date")
            .clicked()
        {
            self.anchor_buf = self.today.fmt_ymd();
            self.cfg.anchor_date = Some(self.anchor_buf.clone());
            self.needs_save = true;
        }
        let t = self.anchor_buf.trim();
        if !t.is_empty() && CivilDate::parse_ymd(t).is_err() {
            ui.colored_label(pal::red(), "invalid date (use YYYY-MM-DD)");
        } else if self.cfg.anchor_date.is_none() {
            ui.label("(not set - starting from today)");
        }
    }

    /// Row two: "Donate>>>" text plus the app icon on the right.
    /// True once a new calendar year has begun and the reminder hasn't been dismissed for it.
    fn new_year_reminder_due(&self) -> bool {
        self.cfg
            .reminder_dismissed_year
            .map_or(false, |y| y < self.today.year)
    }

    /// (number of fixed payments, number of other rules that have a From/To date set)
    fn effective_date_counts(&self) -> (usize, usize) {
        fn has(from: &Option<String>, to: &Option<String>) -> bool {
            let set = |o: &Option<String>| o.as_ref().map_or(false, |s| !s.trim().is_empty());
            set(from) || set(to)
        }
        let c = &self.cfg;
        let others = c.monthly_incomes.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.semimonthly_incomes.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.weekly_incomes.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.yearly_payments.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.semiannual_payments.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.quarterly_payments.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.biweekly_incomes.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.biweekly_payments.iter().filter(|r| has(&r.from_date, &r.to_date)).count()
            + c.social_security_incomes.iter().filter(|r| has(&r.from_date, &r.to_date)).count();
        (c.fixed_payments.len(), others)
    }

    /// New-year reminder bar. Stays until the Dismiss button is clicked.
    fn draw_reminder_bar(&mut self, ui: &mut egui::Ui) {
        let (fixed, others) = self.effective_date_counts();
        let year = self.today.year;
        egui::Frame::new()
            .fill(pal::banner_year())
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(format!("New year reminder ({year}):"));
                    ui.label(format!(
                        "reset your Fixed Payments ({fixed}) and the {others} other rule(s) with From/To \
                         effective dates (COLA, rent increases, subscriptions)."
                    ));
                    if ui.button("Review in Agenda").clicked() {
                        self.tab = Tab::RulesAndGuides;
                    }
                    if ui.button("Dismiss").clicked() {
                        self.cfg.reminder_dismissed_year = Some(year);
                        self.needs_save = true;
                    }
                });
            });
    }

    /// Bill reminder line. Stays on every tab until Dismiss is clicked (or the bill is
    /// marked cleared on the Transactions tab).
    fn draw_bill_bar(&mut self, ui: &mut egui::Ui, bills: &[crate::reminders::DueBill]) {
        let text = crate::reminders::summary_line(bills, self.today);
        egui::Frame::new()
            .fill(pal::banner_bill())
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("Bill reminder:");
                    ui.label(text);
                    if ui.button("Transactions").clicked() {
                        self.tab = Tab::Transactions;
                    }
                    if ui.button("Dismiss").clicked() {
                        crate::reminders::dismiss_all(&mut self.cfg, bills, self.today);
                        self.needs_save = true;
                    }
                });
            });
    }

    fn draw_donate_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if self.tray.online.load(std::sync::atomic::Ordering::SeqCst)
                && ui
                    .button("Quit")
                    .on_hover_text("Closing the window keeps Cashdays in the system tray. Quit exits completely.")
                    .clicked()
            {
                if self.needs_save {
                    self.save_config();
                }
                self.allow_close = true;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            // ── Donate (right side) ──
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Right-to-left: the first item added is the rightmost.
                let icon = ui
                    .add(
                        egui::Image::new(egui::include_image!("../cashdays.png"))
                            .max_height(32.0)
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(DONATE_URL);
                if icon.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(DONATE_URL));
                }
                ui.hyperlink_to("Donate>>>", DONATE_URL);
            });
        });
    }

    fn draw_balances_tab(&mut self, ui: &mut egui::Ui) {
        let accounts_snapshot: Vec<(String, String)> = self
            .cfg
            .accounts
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();

        let showing_account = match &self.balance_filter_account_id {
            Some(id) => accounts_snapshot.iter().find(|(aid, _)| aid == id).cloned(),
            None => None,
        };

        ui.horizontal_wrapped(|ui| {
            ui.label("Show:");
            let selected_label = showing_account
                .as_ref()
                .map(|(_, n)| n.as_str())
                .unwrap_or("All accounts");
            egui::ComboBox::from_id_salt("balances_account_filter")
                .selected_text(selected_label)
                .show_boxed(ui, |ui| {
                    if ui
                        .selectable_label(self.balance_filter_account_id.is_none(), "All accounts")
                        .clicked()
                    {
                        self.balance_filter_account_id = None;
                    }
                    for (id, name) in &accounts_snapshot {
                        let selected = self.balance_filter_account_id.as_ref() == Some(id);
                        if ui.selectable_label(selected, name).clicked() {
                            self.balance_filter_account_id = Some(id.clone());
                        }
                    }
                });
            ui.separator();
            ui.label("Days Ahead:");
            if ui
                .add_boxed(egui::DragValue::new(&mut self.cfg.days_ahead).range(1..=DAYS_AHEAD_MAX))
                .on_hover_text("How many days past today to show")
                .changed()
            {
                self.needs_save = true;
            }
            if ui
                .checkbox_boxed(&mut self.cfg.hide_past_dates, "Hide past dates")
                .changed()
            {
                self.needs_save = true;
            }
            if ui
                .checkbox_boxed(&mut self.cfg.hide_net_column, "Hide Net")
                .on_hover_text("Leave out the Net column (each day's change)")
                .changed()
            {
                self.needs_save = true;
            }
            ui.separator();
            if self.cfg.anchor_date.is_none() {
                // First-time setup: set the anchor right here. After that it is in Settings.
                self.anchor_editor(ui);
                ui.separator();
            }
            if ui
                .button("Today")
                .on_hover_text("Scroll to today's date")
                .clicked()
            {
                self.scroll_to_today = true;
            }
        });

        ui.separator();

        let start = self.anchor_start();
        let horizon = self.horizon_days(start);
        let threshold = self.cfg.low_balance_threshold;

        let rows_data: Result<Vec<AccountDailyRow>, String> =
            project_total_balances(&self.cfg, self.today, start, horizon);
        let single_data: Result<Vec<AccountDayEntry>, String> =
            if let Some(id) = &self.balance_filter_account_id {
                if let Some(acc) = self.cfg.accounts.iter().find(|a| &a.id == id) {
                    project_account_balances(&self.cfg, acc, self.today, start, horizon)
                } else {
                    Err("Account not found".to_string())
                }
            } else {
                Err(String::new())
            };

        match (self.balance_filter_account_id.clone(), rows_data, single_data) {
            (None, Ok(rows), _) => {
                self.draw_lowest(ui, None);
                self.render_multi_rows(ui, &rows, &accounts_snapshot, threshold);
            }
            (Some(id), _, Ok(rows)) => {
                self.draw_lowest(ui, Some(id.as_str()));
                self.render_single_rows(ui, &rows, threshold);
            }
            (_, Err(e), _) if !e.is_empty() => {
                self.draw_projection_error(ui, &e);
            }
            (_, _, Err(e)) if !e.is_empty() => {
                self.draw_projection_error(ui, &e);
            }
            _ => {}
        }
    }

    /// The line above the list on Daily Balances: the lowest balance in what is left of this
    /// month, and beside it the balance on the last day of next month. Each is red when it is
    /// under "Warn below".
    fn draw_lowest(&self, ui: &mut egui::Ui, account_id: Option<&str>) {
        let account = account_id.and_then(|id| self.cfg.accounts.iter().find(|a| a.id == id));
        let what = if account.is_some() { "balance" } else { "total" };
        let lowest = crate::ledger::lowest_this_month(&self.cfg, account, self.today);
        let last = crate::ledger::last_next_month(&self.cfg, account, self.today);
        let shown: Vec<(String, Cents, CivilDate)> = [
            (format!("Lowest {what} this month"), lowest),
            (format!("Last {what} next month"), last),
        ]
        .into_iter()
        .filter_map(|(name, found)| found.ok().flatten().map(|(b, day)| (name, b, day)))
        .collect();
        if shown.is_empty() {
            return;
        }
        // In a narrow window the second one goes under the first.
        ui.horizontal_wrapped(|ui| {
            for (i, (name, balance, day)) in shown.into_iter().enumerate() {
                if i > 0 {
                    ui.add_space(24.0);
                }
                let when = if day == self.today { " (today)" } else { "" };
                let text = format!("{name}: {} on {}{when}", fmt_dollars(balance), day.fmt_ymd());
                let text = if balance < self.cfg.low_balance_threshold {
                    egui::RichText::new(format!("⚠ {text}")).color(pal::red())
                } else {
                    egui::RichText::new(text)
                };
                // Kept in one piece, instead of breaking in the middle.
                ui.add(egui::Label::new(text).extend());
            }
        });
        ui.separator();
    }

    fn render_multi_rows(
        &mut self,
        ui: &mut egui::Ui,
        rows: &[AccountDailyRow],
        accounts: &[(String, String)],
        threshold: Cents,
    ) {
        const W_DATE: f32 = 92.0;
        const W_MARKER: f32 = 60.0;
        const W_NET: f32 = 80.0;
        const W_BAL: f32 = 100.0;
        const ROW_H: f32 = 20.0;
        let highlight_color = pal::highlight();

        let show_all = self.cfg.show_every_day;
        let hide_past = self.cfg.hide_past_dates;
        let today = self.today;
        let highlight_from = self.highlight_from;
        let visible: Vec<&AccountDailyRow> = rows
            .iter()
            .filter(|r| !(hide_past && r.date < today))
            .filter(|r| show_all || r.is_today || !r.notes.is_empty())
            .collect();
        let fill_for = |date: CivilDate| -> egui::Color32 {
            if highlight_from.map_or(false, |h| date >= h) {
                highlight_color
            } else {
                egui::Color32::TRANSPARENT
            }
        };
        let mut clicked_date: Option<CivilDate> = None;
        let want_scroll_today = self.scroll_to_today;
        let mut did_scroll_today = false;
        let mut today_clicked = false;
        let w_day = day_col_width(ui);
        let show_net = !self.cfg.hide_net_column;

        // Two side-by-side scroll areas kept at the same vertical offset:
        //  - left: Day / Date / Marker / Net / Total (stays put while scrolling sideways)
        //  - right: one column per account + scheduled items (scrolls both ways)
        // "Hide Net" leaves the Net column out and narrows the left side to match.
        let spacing_x = ui.spacing().item_spacing.x;
        let left_w = if show_net {
            w_day + W_DATE + W_MARKER + W_NET + W_BAL + 4.0 * spacing_x + 6.0
        } else {
            w_day + W_DATE + W_MARKER + W_BAL + 3.0 * spacing_x + 6.0
        };
        let avail_h = ui.available_height().max(120.0);
        let right_w = (ui.available_width() - left_w - 12.0).max(160.0);
        let want_y = self.multi_scroll_y;
        let want_x = self.multi_scroll_x;
        let view_h = self.multi_view_h;
        let mut new_view_h = view_h;
        let content_w = self.multi_content_w;
        let mut left_y = want_y;
        let mut right_y = want_y;
        let mut right_x = want_x;
        let mut new_content_w = content_w;

        ui.horizontal_top(|ui| {
            // ── Left: pinned columns ──
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    // Frozen header (outside the scroll area).
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [w_day, ROW_H],
                            egui::Label::new(egui::RichText::new("Day").strong()),
                        );
                        ui.add_sized(
                            [W_DATE, ROW_H],
                            egui::Label::new(egui::RichText::new("Date").strong()),
                        );
                        ui.add_sized(
                            [W_MARKER, ROW_H],
                            egui::Label::new(egui::RichText::new("Marker").strong()),
                        );
                        if show_net {
                            ui.add_sized(
                                [W_NET, ROW_H],
                                egui::Label::new(egui::RichText::new("Net").strong()),
                            );
                        }
                        ui.add_sized(
                            [W_BAL, ROW_H],
                            egui::Label::new(egui::RichText::new("Total").strong()),
                        );
                    });
                    ui.separator();

                    let out = egui::ScrollArea::vertical()
                        .id_salt("multi_rows_left")
                        .max_height(view_h)
                        .auto_shrink([false, false])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .vertical_scroll_offset(want_y)
                        .show(ui, |ui| {
                            for row in &visible {
                                let below = row.total_balance < threshold;
                                egui::Frame::new().fill(fill_for(row.date)).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        day_cell(ui, row.date, w_day, ROW_H);
                                        let dr = ui.add_sized(
                                            [W_DATE, ROW_H],
                                            egui::Label::new(row.date.fmt_ymd())
                                                .sense(egui::Sense::click()),
                                        );
                                        if dr.clicked() {
                                            clicked_date = Some(row.date);
                                        }
                                        if dr.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if row.is_today {
                                            if want_scroll_today {
                                                dr.scroll_to_me(Some(egui::Align::Center));
                                                did_scroll_today = true;
                                            }
                                            if ui
                                                .add_sized(
                                                    [W_MARKER, ROW_H],
                                                    egui::Button::new("TODAY"),
                                                )
                                                .on_hover_text("Scroll to today")
                                                .clicked()
                                            {
                                                today_clicked = true;
                                            }
                                        } else {
                                            ui.add_sized([W_MARKER, ROW_H], egui::Label::new(""));
                                        }
                                        if show_net {
                                            ui.add_sized(
                                                [W_NET, ROW_H],
                                                egui::Label::new(fmt_signed(
                                                    row.total_net_change,
                                                )),
                                            );
                                        }
                                        let total_text = if below {
                                            egui::RichText::new(fmt_dollars(row.total_balance))
                                                .color(pal::red())
                                                .strong()
                                        } else {
                                            egui::RichText::new(fmt_dollars(row.total_balance))
                                        };
                                        ui.add_sized([W_BAL, ROW_H], egui::Label::new(total_text));
                                    });
                                });
                            }
                        });
                    left_y = out.state.offset.y;
                },
            );

            ui.add_space(8.0);

            // ── Right: per-account columns + scheduled items ──
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    // Frozen header: a horizontal-only scroll area slaved to the data's
                    // horizontal offset, so it follows sideways scrolling but never moves
                    // vertically.
                    egui::ScrollArea::horizontal()
                        .id_salt("multi_rows_right_hdr")
                        .auto_shrink([false, true])
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                        )
                        .horizontal_scroll_offset(want_x)
                        .show(ui, |ui| {
                            ui.set_min_width(content_w);
                            ui.horizontal(|ui| {
                                for (_, name) in accounts {
                                    ui.add_sized(
                                        [W_BAL, ROW_H],
                                        egui::Label::new(egui::RichText::new(name).strong())
                                            .truncate(),
                                    )
                                    .on_hover_text(name);
                                }
                                ui.strong("Scheduled Items");
                            });
                        });
                    ui.separator();

                    let out = egui::ScrollArea::both()
                        .id_salt("multi_rows_right")
                        .auto_shrink([false, false])
                        .horizontal_scroll_offset(want_x)
                        .vertical_scroll_offset(want_y)
                        .show(ui, |ui| {
                            for row in &visible {
                                egui::Frame::new().fill(fill_for(row.date)).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for bal in &row.account_balances {
                                            let txt = if *bal < threshold {
                                                egui::RichText::new(fmt_dollars(*bal))
                                                    .color(pal::red())
                                            } else {
                                                egui::RichText::new(fmt_dollars(*bal))
                                            };
                                            ui.add_sized([W_BAL, ROW_H], egui::Label::new(txt));
                                        }
                                        let events = day_items(&row.notes);
                                        ui.add(
                                            egui::Label::new(events)
                                                .wrap_mode(egui::TextWrapMode::Extend),
                                        );
                                    });
                                });
                            }
                        });
                    right_y = out.state.offset.y;
                    right_x = out.state.offset.x;
                    new_content_w = out.content_size.x;
                    new_view_h = out.inner_rect.height();
                },
            );
        });

        // Keep both halves at the same scroll position: follow whichever one moved.
        let new_y = if (right_y - want_y).abs() > 0.5 {
            right_y
        } else if (left_y - want_y).abs() > 0.5 {
            left_y
        } else {
            want_y
        };
        if (new_y - want_y).abs() > 0.5 {
            self.multi_scroll_y = new_y;
            ui.ctx().request_repaint();
        }

        if new_view_h != view_h {
            self.multi_view_h = new_view_h;
            ui.ctx().request_repaint();
        }

        // Header follows the data's horizontal position.
        if (right_x - want_x).abs() > 0.5 || (new_content_w - content_w).abs() > 0.5 {
            self.multi_scroll_x = right_x;
            self.multi_content_w = new_content_w;
            ui.ctx().request_repaint();
        }

        if want_scroll_today {
            // Done (or there is no today row inside the projection window).
            self.scroll_to_today = false;
            if did_scroll_today {
                ui.ctx().request_repaint();
            }
        }
        if today_clicked {
            self.scroll_to_today = true;
            ui.ctx().request_repaint();
        }

        if let Some(d) = clicked_date {
            self.highlight_from = if self.highlight_from == Some(d) {
                None
            } else {
                Some(d)
            };
        }
    }

    fn render_single_rows(&mut self, ui: &mut egui::Ui, rows: &[AccountDayEntry], threshold: Cents) {
        const W_DATE: f32 = 92.0;
        const W_MARKER: f32 = 60.0;
        const W_NET: f32 = 80.0;
        const W_BAL: f32 = 100.0;
        const ROW_H: f32 = 20.0;
        let highlight_color = pal::highlight();
        let want_scroll_today = self.scroll_to_today;
        let mut today_clicked = false;
        let w_day = day_col_width(ui);
        let show_net = !self.cfg.hide_net_column;

        // Frozen header (outside the scroll area).
        ui.horizontal(|ui| {
            ui.add_sized(
                [w_day, ROW_H],
                egui::Label::new(egui::RichText::new("Day").strong()),
            );
            ui.add_sized(
                [W_DATE, ROW_H],
                egui::Label::new(egui::RichText::new("Date").strong()),
            );
            ui.add_sized(
                [W_MARKER, ROW_H],
                egui::Label::new(egui::RichText::new("Marker").strong()),
            );
            if show_net {
                ui.add_sized(
                    [W_NET, ROW_H],
                    egui::Label::new(egui::RichText::new("Net").strong()),
                );
            }
            ui.add_sized(
                [W_BAL, ROW_H],
                egui::Label::new(egui::RichText::new("Balance").strong()),
            );
            ui.strong("Scheduled Items");
        });
        ui.separator();

        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            for row in rows {
                let has_events = !row.notes.is_empty();
                if !self.cfg.show_every_day && !row.is_today && !has_events {
                    continue;
                }
                if self.cfg.hide_past_dates && row.date < self.today {
                    continue;
                }
                let is_highlighted = self.highlight_from.map_or(false, |h| row.date >= h);
                let fill = if is_highlighted {
                    highlight_color
                } else {
                    egui::Color32::TRANSPARENT
                };
                let below = row.ending_balance < threshold;

                egui::Frame::new().fill(fill).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        day_cell(ui, row.date, w_day, ROW_H);
                        let dr = ui.add_sized(
                            [W_DATE, ROW_H],
                            egui::Label::new(row.date.fmt_ymd()).sense(egui::Sense::click()),
                        );
                        if dr.clicked() {
                            self.highlight_from = if self.highlight_from == Some(row.date) {
                                None
                            } else {
                                Some(row.date)
                            };
                        }
                        if dr.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if row.is_today {
                            if want_scroll_today {
                                dr.scroll_to_me(Some(egui::Align::Center));
                            }
                            if ui
                                .add_sized([W_MARKER, ROW_H], egui::Button::new("TODAY"))
                                .on_hover_text("Scroll to today")
                                .clicked()
                            {
                                today_clicked = true;
                            }
                        } else {
                            ui.add_sized([W_MARKER, ROW_H], egui::Label::new(""));
                        }
                        if show_net {
                            ui.add_sized(
                                [W_NET, ROW_H],
                                egui::Label::new(fmt_signed(row.net_change)),
                            );
                        }
                        let bal_text = if below {
                            egui::RichText::new(fmt_dollars(row.ending_balance))
                                .color(pal::red())
                                .strong()
                        } else {
                            egui::RichText::new(fmt_dollars(row.ending_balance))
                        };
                        ui.add_sized([W_BAL, ROW_H], egui::Label::new(bal_text));
                        let events = day_items(&row.notes);
                        ui.add(egui::Label::new(events).wrap());
                    });
                });
            }
        });

        if want_scroll_today {
            self.scroll_to_today = false;
        }
        if today_clicked {
            self.scroll_to_today = true;
            ui.ctx().request_repaint();
        }
    }

    /// Rows for the Transactions tab from `start` through `span` days later, after the
    /// account filter, search box and "Hide cleared" are applied:
    /// (date, account name, account id, label, amount, clear key, split).
    ///
    /// Also counts the rows that only the account filter leaves out, which are the ones
    /// choosing "All accounts" would add.
    fn transaction_rows(
        &self,
        start: CivilDate,
        span: i64,
    ) -> (Vec<(CivilDate, String, String, String, Cents, String, TxSplit)>, usize) {
        let cleared_set: std::collections::HashSet<&String> =
            self.cfg.cleared_transactions.iter().collect();
        let search_q = self.tx_search.trim().to_lowercase();
        // (date, account name, account id, label, amount, clear key, split)
        let mut tx_list: Vec<(CivilDate, String, String, String, Cents, String, TxSplit)> = Vec::new();
        let mut elsewhere = 0;
        for offset in 0..=span {
            let d = start.add_days(offset);
            {
                for (tagged, key) in crate::rules::keyed_transactions_on_date(&self.cfg, d) {
                    let mut counted = tagged.item.delta;
                    if !search_q.is_empty() {
                        let desc = match tagged.item.label.find("] ") {
                            Some(pos) => &tagged.item.label[pos + 2..],
                            None => &tagged.item.label[..],
                        };
                        let hit = |name: &str| name.to_lowercase().contains(&search_q);
                        match crate::rules::search_amount(desc, &tagged.item, hit) {
                            Some(amount) => counted = amount,
                            None => continue,
                        }
                    }
                    if self.tx_hide_cleared
                        && cleared_set.contains(&key)
                        && !self.tx_keep_visible.contains(&key)
                    {
                        continue;
                    }
                    if let Some(filter) = &self.transaction_filter_account_id {
                        if &tagged.account_id != filter {
                            elsewhere += 1;
                            continue;
                        }
                    }
                    let acc_name = account_name(&self.cfg, &tagged.account_id).to_string();
                    let split = TxSplit {
                        note: crate::rules::split_note(tagged.item.delta, &tagged.item.parts),
                        counted,
                    };
                    tx_list.push((
                        d,
                        acc_name,
                        tagged.account_id,
                        tagged.item.label,
                        tagged.item.delta,
                        key,
                        split,
                    ));
                }
            }
        }
        (tx_list, elsewhere)
    }

    /// A new day while Cashdays stays open. The date for a new one-off follows it, unless
    /// another date was typed there.
    fn set_today(&mut self, now: CivilDate) {
        if self.new_oneoff_date.trim() == self.today.fmt_ymd() {
            self.new_oneoff_date = now.fmt_ymd();
        }
        self.today = now;
    }

    /// Opens "Check with bank" with the list showing what isn't ticked through today, or closes
    /// it and puts the list back the way it was.
    fn toggle_bank_check(&mut self) {
        self.tx_keep_visible.clear();
        self.tx_selected.clear();
        if let Some(b) = self.bank.take() {
            (self.tx_from_buf, self.tx_to_buf, self.tx_search, self.tx_hide_cleared, self.transaction_filter_account_id) = b.list_before;
            return;
        }
        let account = self.transaction_filter_account_id.clone();
        let from = self.anchor_start().fmt_ymd();
        self.bank = Some(BankPanel {
            shows: String::new(),
            list_before: (
                std::mem::replace(&mut self.tx_from_buf, from),
                std::mem::replace(&mut self.tx_to_buf, self.today.fmt_ymd()),
                std::mem::take(&mut self.tx_search),
                std::mem::replace(&mut self.tx_hide_cleared, true),
                account.clone(),
            ),
            ticked: Vec::new(),
        });
        self.tx_from_calendar = false;
        self.transaction_filter_account_id = account.or_else(|| self.cfg.accounts.first().map(|a| a.id.clone()));
    }

    /// The bank check: what the bank shows is typed in, and compared with what is ticked. What
    /// is typed is never saved.
    fn draw_bank_check(&mut self, ui: &mut egui::Ui) {
        let Some(mut panel) = self.bank.take() else { return };
        let check = self
            .transaction_filter_account_id
            .as_ref()
            .and_then(|id| Some((account_name(&self.cfg, id).to_string(), finance_cal::bank::bank_check(&self.cfg, id, self.today)?)));
        ui.separator();
        let Some((name, check)) = check else {
            ui.colored_label(pal::warn(), "Choose one account above to check it with your bank.");
            self.bank = Some(panel);
            ui.separator();
            return;
        };
        let bank = crate::money::parse_dollars(&panel.shows);
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Your bank shows for {name}:"));
            ui.add_boxed(
                egui::TextEdit::singleline(&mut panel.shows).desired_width(110.0).hint_text("balance now"),
            )
            .on_hover_text(
                "Use the current or posted balance. The available balance can leave out payments \
                 the bank hasn't finished yet.",
            );
            ui.separator();
            ui.label(format!("Ticked here adds up to: {}", fmt_dollars(check.expected)))
                .on_hover_text("The starting balance and everything ticked for this account");
            ui.separator();
            match bank {
                Some(b) if b == check.expected => {
                    ui.colored_label(pal::green(), egui::RichText::new("Matches").strong());
                }
                Some(b) => {
                    let off = b - check.expected;
                    ui.colored_label(
                        pal::red(),
                        egui::RichText::new(format!(
                            "Off by {} (the bank has {})",
                            fmt_dollars(off.abs()),
                            if off > 0 { "more" } else { "less" }
                        ))
                        .strong(),
                    );
                }
                None if panel.shows.trim().is_empty() => {
                    ui.label("Type the balance to compare.");
                }
                None => {
                    ui.colored_label(pal::red(), "Type an amount, like 1234.56");
                }
            }
        });
        for line in bank.map(|b| finance_cal::bank::explain(&check, b)).unwrap_or_default() {
            ui.label(line);
        }
        // For the first time, when many old items were never ticked.
        let before = self.today.add_days(-10);
        let old: Vec<String> = check.not_ticked.iter().filter(|r| r.date < before).map(|r| r.key.clone()).collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(match check.not_ticked.len() {
                0 => "Everything through today is ticked.".to_string(),
                n => format!("Not ticked yet: {n}. Tick what the bank shows."),
            });
            if !old.is_empty()
                && ui
                    .button(format!("Tick the {} dated before {}", old.len(), before.fmt_ymd()))
                    .on_hover_text(
                        "For the first time you check an account. Only if the bank has all of them: \
                         ticking a deposit also adds it to your balance.",
                    )
                    .clicked()
            {
                for key in &old {
                    crate::rules::set_cleared(&mut self.cfg, key, true, self.today);
                }
                panel.ticked = old;
            }
            if !panel.ticked.is_empty() && ui.button(format!("Undo those {} ticks", panel.ticked.len())).clicked() {
                for key in panel.ticked.drain(..) {
                    crate::rules::set_cleared(&mut self.cfg, &key, false, self.today);
                }
            }
        });
        ui.separator();
        self.bank = Some(panel);
    }

    fn draw_transactions_tab(&mut self, ui: &mut egui::Ui) {
        let anchor = self.anchor_start();
        let default_from = self.today.add_days(-7);
        let default_to = self.today.add_days(self.cfg.days_ahead);
        let from_parsed = CivilDate::parse_ymd(self.tx_from_buf.trim());
        let to_parsed = CivilDate::parse_ymd(self.tx_to_buf.trim());
        let range_bad = from_parsed.is_err() || to_parsed.is_err();
        let start = from_parsed.unwrap_or(default_from);
        let end = to_parsed.unwrap_or(default_to);
        let span = ((end.to_days() - start.to_days()) as i64).min(3660);
        let accounts_snapshot: Vec<(String, String)> = self
            .cfg
            .accounts
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();

        ui.horizontal(|ui| {
            ui.strong("Transactions");
            ui.separator();
            ui.label("Account:");
            let selected = self
                .transaction_filter_account_id
                .as_ref()
                .and_then(|id| accounts_snapshot.iter().find(|(a, _)| a == id))
                .map(|(_, n)| n.as_str())
                .unwrap_or("All accounts");
            egui::ComboBox::from_id_salt("tx_account_filter")
                .selected_text(selected)
                .show_boxed(ui, |ui| {
                    if ui
                        .selectable_label(
                            self.transaction_filter_account_id.is_none(),
                            "All accounts",
                        )
                        .clicked()
                    {
                        self.transaction_filter_account_id = None;
                    }
                    for (id, name) in &accounts_snapshot {
                        let sel = self.transaction_filter_account_id.as_ref() == Some(id);
                        if ui.selectable_label(sel, name).clicked() {
                            self.transaction_filter_account_id = Some(id.clone());
                        }
                    }
                });
            ui.separator();
            if ui.button("Save All Changes").clicked() {
                self.save_config();
            }
            ui.separator();
            let label = if self.bank.is_some() { "Close bank check" } else { "Check with bank" };
            if ui
                .button(label)
                .on_hover_text("Compare what you have ticked with the balance your bank shows")
                .clicked()
            {
                self.toggle_bank_check();
            }
        });
        self.draw_bank_check(ui);

        if self.tx_from_calendar && self.tx_from_buf.trim() == self.tx_to_buf.trim() {
            let day = self.tx_from_buf.trim().to_string();
            ui.horizontal(|ui| {
                ui.strong(format!("Showing {day} from the Perpetual Calendar (all accounts)."));
                if ui.button("Back to Calendar").clicked() {
                    self.tab = Tab::Calendar;
                }
                if ui
                    .button("Default range")
                    .on_hover_text("7 days back through Days Ahead")
                    .clicked()
                {
                    self.tx_from_buf = self.today.add_days(-7).fmt_ymd();
                    self.tx_to_buf = self.today.add_days(self.cfg.days_ahead).fmt_ymd();
                    self.tx_from_calendar = false;
                }
            });
        }

        // ── Range + filter row ──
        let today = self.today;
        let days_ahead = self.cfg.days_ahead;
        let mut to_end_of_cleared = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("From:");
            ui.add_boxed(
                egui::TextEdit::singleline(&mut self.tx_from_buf)
                    .desired_width(95.0)
                    .hint_text("YYYY-MM-DD"),
            );
            ui.label("To:");
            ui.add_boxed(
                egui::TextEdit::singleline(&mut self.tx_to_buf)
                    .desired_width(95.0)
                    .hint_text("YYYY-MM-DD"),
            );
            if ui
                .button("Default")
                .on_hover_text("7 days back through Days Ahead")
                .clicked()
            {
                self.tx_from_buf = today.add_days(-7).fmt_ymd();
                self.tx_to_buf = today.add_days(days_ahead).fmt_ymd();
            }
            if ui.button("This month").clicked() {
                let first = CivilDate::new(today.year, today.month, 1).unwrap_or(today);
                let last = CivilDate::new(
                    today.year,
                    today.month,
                    days_in_month(today.year, today.month),
                )
                .unwrap_or(today);
                self.tx_from_buf = first.fmt_ymd();
                self.tx_to_buf = last.fmt_ymd();
            }
            if ui.button("Next 30 days").clicked() {
                self.tx_from_buf = today.fmt_ymd();
                self.tx_to_buf = today.add_days(30).fmt_ymd();
            }
            if ui
                .button("All")
                .on_hover_text("Anchor date through Days Ahead")
                .clicked()
            {
                self.tx_from_buf = anchor.fmt_ymd();
                self.tx_to_buf = today.add_days(days_ahead).fmt_ymd();
            }
            ui.separator();
            ui.label("Search:");
            ui.add_boxed(
                egui::TextEdit::singleline(&mut self.tx_search)
                    .desired_width(150.0)
                    .hint_text("description or part of one"),
            )
            .on_hover_text(
                "Shows only transactions whose description contains this text (not case \
                 sensitive) and totals them below.",
            );
            if !self.tx_search.is_empty() && ui.button("x").on_hover_text("Clear search").clicked()
            {
                self.tx_search.clear();
            }
            ui.separator();
            let mut hide = self.tx_hide_cleared;
            if ui
                .checkbox_boxed(&mut hide, "Hide cleared")
                .on_hover_text(
                    "Hide rows already marked cleared. Rows you clear right now stay visible \
                     until you toggle this.",
                )
                .changed()
            {
                self.tx_hide_cleared = hide;
                self.tx_keep_visible.clear();
            }
            to_end_of_cleared = ui
                .add_enabled(self.tx_has_cleared, egui::Button::new("End of Cleared"))
                .on_hover_text("Scroll to the latest cleared transaction in this list")
                .on_disabled_hover_text(if self.tx_hide_cleared {
                    "Cleared transactions are hidden. Untick \"Hide cleared\" to use this."
                } else {
                    "Nothing in this list is cleared. An earlier From date, or All, may show some."
                })
                .clicked();
            if range_bad {
                ui.colored_label(
                    pal::red(),
                    "invalid date (use YYYY-MM-DD) - showing default range",
                );
            } else if span < 0 {
                ui.colored_label(pal::red(), "\"To\" is before \"From\"");
            }
        });
        ui.separator();

        let search_q = self.tx_search.trim().to_lowercase();
        let (tx_list, elsewhere) = self.transaction_rows(start, span);
        // The cleared row furthest down the list, for "End of Cleared".
        let last_cleared = {
            let cleared: std::collections::HashSet<&String> = self.cfg.cleared_transactions.iter().collect();
            tx_list.iter().rposition(|row| cleared.contains(&row.5))
        };
        if self.tx_has_cleared != last_cleared.is_some() {
            // The button is above the list, so it turns gray or back on the next frame.
            self.tx_has_cleared = last_cleared.is_some();
            ui.ctx().request_repaint();
        }

        // ── Search totals: withdrawals, deposits and net of every matching row ──
        if !search_q.is_empty() {
            let mut match_dep: Cents = 0;
            let mut match_wd: Cents = 0;
            for (_, _, _, _, _, _, split) in &tx_list {
                if split.counted >= 0 {
                    match_dep += split.counted;
                } else {
                    match_wd += split.counted;
                }
            }
            let match_net = match_dep + match_wd;
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("Matches for \"{}\": {}", self.tx_search.trim(), tx_list.len()));
                ui.separator();
                ui.colored_label(
                    pal::red(),
                    format!("Withdrawals: -{}", fmt_dollars(match_wd.abs())),
                );
                ui.separator();
                ui.colored_label(
                    pal::green(),
                    format!("Deposits: +{}", fmt_dollars(match_dep)),
                );
                ui.separator();
                ui.strong(format!(
                    "Net: {}{}",
                    if match_net >= 0 { "+" } else { "-" },
                    fmt_dollars(match_net.abs())
                ));
                ui.label("(within the From/To range)");
            });
            if elsewhere > 0 {
                // Stands out the way the bill reminder does.
                egui::Frame::new()
                    .fill(pal::banner_bill())
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(format!("{elsewhere} more in other accounts"));
                            if ui
                                .button("Show all")
                                .on_hover_text("Switch Account to All accounts and keep the search")
                                .clicked()
                            {
                                self.transaction_filter_account_id = None;
                                ui.ctx().request_repaint();
                            }
                        });
                    });
            }
            ui.separator();
        }

        // ── Selection summary (drag across rows to sum amounts) ──
        let mut sel_count = 0usize;
        let mut sel_income: Cents = 0;
        let mut sel_expense: Cents = 0;
        for (_date, _acct, _account_id, _label, _delta, key, split) in &tx_list {
            if self.tx_selected.contains(key) {
                sel_count += 1;
                if split.counted >= 0 {
                    sel_income += split.counted;
                } else {
                    sel_expense += split.counted;
                }
            }
        }
        ui.horizontal(|ui| {
            if sel_count == 0 {
                ui.label(
                    "Drag across rows (or click one) to sum amounts; drag to the top or bottom edge to scroll. Ctrl+click adds/removes a row.",
                );
            } else {
                ui.strong(format!("Selected: {sel_count}"));
                ui.separator();
                ui.colored_label(
                    pal::green(),
                    format!("Income: +{}", fmt_dollars(sel_income)),
                );
                ui.separator();
                ui.colored_label(
                    pal::red(),
                    format!("Expenses: -{}", fmt_dollars(sel_expense.abs())),
                );
                ui.separator();
                let net = sel_income + sel_expense;
                ui.strong(format!(
                    "Net: {}{}",
                    if net >= 0 { "+" } else { "-" },
                    fmt_dollars(net.abs())
                ));
                if ui.button("Clear").clicked() {
                    self.tx_selected.clear();
                }
            }
        });
        ui.separator();

        let mut row_keys: Vec<String> = Vec::new();
        let mut row_rects: Vec<egui::Rect> = Vec::new();
        let mut drag_started_idx: Option<usize> = None;
        let mut clicked: Option<(usize, bool)> = None;
        // The visible part of the table body, for scrolling while drag-selecting.
        let mut body_clip: Option<egui::Rect> = None;
        let dragging = self.tx_drag_anchor.is_some();

        // Header is part of the table but stays fixed; only the body scrolls.
        let row_h = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body)) + 6.0;
        // The parts of a split one-off go on a second line.
        let split_row_h = row_h + ui.text_style_height(&egui::TextStyle::Small) + ui.spacing().item_spacing.y;
        let tx_empty = tx_list.is_empty();
        let mut table = egui_extras::TableBuilder::new(ui);
        if let Some(row) = last_cleared.filter(|_| to_end_of_cleared) {
            // In the middle, so what comes after it can be seen too.
            table = table.scroll_to_row(row, Some(egui::Align::Center));
        }
        table
            .striped(true)
            .column(egui_extras::Column::auto().at_least(60.0))
            .column(egui_extras::Column::auto().at_least(90.0))
            .column(egui_extras::Column::auto().at_least(90.0))
            .column(egui_extras::Column::remainder().at_least(120.0).clip(true))
            .column(egui_extras::Column::auto().at_least(90.0))
            .header(row_h, |mut header| {
                for title in ["Cleared", "Date", "Account", "Description", "Amount"] {
                    header.col(|ui| {
                        ui.strong(title);
                    });
                }
            })
            .body(|mut body| {
                if tx_empty {
                    body.row(row_h, |mut row| {
                        row.col(|_| {});
                        row.col(|ui| {
                            ui.label("-");
                        });
                        row.col(|ui| {
                            ui.label("-");
                        });
                        row.col(|ui| {
                            ui.label("No transactions to show in this range.");
                        });
                        row.col(|ui| {
                            ui.label("-");
                        });
                    });
                }

                for (idx, (date, acct, _account_id, label, delta, key, split)) in
                    tx_list.into_iter().enumerate()
                {
                    let date_str = date.fmt_ymd();
                    let mut is_cleared = self.cfg.cleared_transactions.contains(&key);
                    let is_sel = self.tx_selected.contains(&key);

                    let mut r_date: Option<egui::Response> = None;
                    let mut r_acct: Option<egui::Response> = None;
                    let mut r_desc: Option<egui::Response> = None;
                    let mut r_amt: Option<egui::Response> = None;

                    let height = if split.note.is_some() { split_row_h } else { row_h };
                    body.row(height, |mut row| {
                        row.col(|ui| {
                            ui.push_id(("tx_clear", idx, &key), |ui| {
                                if ui.checkbox_boxed(&mut is_cleared, "").changed() {
                                    crate::rules::set_cleared(&mut self.cfg, &key, is_cleared, self.today);
                                    if is_cleared {
                                        if crate::rules::early_day(&self.cfg, &key).is_some() {
                                            self.status_msg = format!(
                                                "Cleared before its date ({date_str}), so it counts from today. Untick it to put it back."
                                            );
                                        }
                                        // Keep the row on screen until "Hide cleared" is toggled.
                                        self.tx_keep_visible.insert(key.clone());
                                    }
                                    self.needs_save = true;
                                }
                            });
                        });
                        row.col(|ui| {
                            r_date = Some(tx_cell(ui, egui::RichText::new(date_str.clone()), is_sel));
                        });
                        row.col(|ui| {
                            r_acct = Some(tx_cell(ui, egui::RichText::new(acct.clone()), is_sel));
                        });
                        row.col(|ui| {
                            let clean = if let Some(pos) = label.find("] ") {
                                &label[pos + 2..]
                            } else {
                                &label[..]
                            };
                            let mut desc = egui::RichText::new(clean);
                            if is_cleared {
                                desc = desc.strikethrough();
                            }
                            if let Some(day) = crate::rules::early_day(&self.cfg, &key) {
                                // Not struck through, so it's easy to read.
                                desc = egui::RichText::new(format!(
                                    "{clean} (cleared early, counts {})",
                                    day.fmt_ymd()
                                ));
                            }
                            r_desc = Some(match &split.note {
                                None => tx_cell(ui, desc, is_sel),
                                Some(note) => {
                                    ui.vertical(|ui| {
                                        let name = tx_cell(ui, desc, is_sel);
                                        let parts = egui::RichText::new(note).small();
                                        // The whole line on hover, when the column is too narrow.
                                        name | tx_cell(ui, parts, is_sel).on_hover_text(note)
                                    })
                                    .inner
                                }
                            });
                        });
                        row.col(|ui| {
                            // When a search finds only a part, that part, and the total under it.
                            let sign = if delta >= 0 { "+" } else { "-" };
                            let amount_str = format!("{sign}{}", fmt_dollars(split.counted.abs()));
                            let color = if is_cleared {
                                pal::muted()
                            } else if delta >= 0 {
                                pal::green()
                            } else {
                                pal::red()
                            };
                            let amount = egui::RichText::new(amount_str).color(color);
                            r_amt = Some(if split.counted == delta {
                                tx_cell(ui, amount, is_sel)
                            } else {
                                let total = format!("of {}", fmt_dollars(delta.abs()));
                                let total = egui::RichText::new(total).color(color).small();
                                ui.vertical(|ui| tx_cell(ui, amount, is_sel) | tx_cell(ui, total, is_sel)).inner
                            });
                        });
                    });

                    if let (Some(r_date), Some(r_acct), Some(r_desc), Some(r_amt)) =
                        (r_date, r_acct, r_desc, r_amt)
                    {
                        row_keys.push(key.clone());
                        row_rects.push(r_date.rect.union(r_amt.rect));
                        for r in [&r_date, &r_acct, &r_desc, &r_amt] {
                            if r.drag_started() {
                                drag_started_idx = Some(idx);
                            }
                            if r.clicked() {
                                clicked = Some((idx, r.ctx.input(|i| i.modifiers.command)));
                            }
                        }
                    }
                }

                // While drag-selecting, holding the mouse near (or past) the top or bottom
                // edge of the list scrolls it, faster the further out the pointer is.
                let ui = body.ui_mut();
                let clip = ui.clip_rect();
                body_clip = Some(clip);
                if dragging {
                    let (pos, down, dt) = ui.input(|i| {
                        (i.pointer.interact_pos(), i.pointer.primary_down(), i.stable_dt)
                    });
                    if let (Some(pos), true) = (pos, down) {
                        let step = tx_drag_scroll_step(pos.y, clip, row_h, dt);
                        if step != 0.0 {
                            ui.scroll_with_delta_animation(
                                egui::vec2(0.0, step),
                                egui::style::ScrollAnimation::none(),
                            );
                            ui.ctx().request_repaint();
                        }
                    }
                }
            });

        // ── Apply click / drag selection ──
        if let Some((i, ctrl)) = clicked {
            if let Some(k) = row_keys.get(i) {
                if ctrl {
                    if !self.tx_selected.remove(k) {
                        self.tx_selected.insert(k.clone());
                    }
                } else if self.tx_selected.len() == 1 && self.tx_selected.contains(k) {
                    self.tx_selected.clear();
                } else {
                    self.tx_selected.clear();
                    self.tx_selected.insert(k.clone());
                }
            }
        }
        if let Some(i) = drag_started_idx {
            if let Some(k) = row_keys.get(i) {
                self.tx_drag_anchor = Some(i);
                self.tx_selected.clear();
                self.tx_selected.insert(k.clone());
            }
        }
        let (pointer_pos, primary_down) =
            ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
        if primary_down {
            if let (Some(anchor), Some(mut pos)) = (self.tx_drag_anchor, pointer_pos) {
                // Above or below the list, select up to the row at its edge (the list
                // scrolls to bring more rows in), not rows that are still out of sight.
                if let Some(clip) = body_clip {
                    pos.y = pos.y.clamp(clip.min.y + 1.0, (clip.max.y - 1.0).max(clip.min.y + 1.0));
                }
                if anchor < row_keys.len() && !row_rects.is_empty() {
                    let cur = if pos.y < row_rects[0].min.y {
                        0
                    } else if pos.y > row_rects[row_rects.len() - 1].max.y {
                        row_rects.len() - 1
                    } else {
                        row_rects
                            .iter()
                            .position(|r| pos.y >= r.min.y - 4.0 && pos.y <= r.max.y + 4.0)
                            .unwrap_or(anchor)
                    };
                    let (lo, hi) = (anchor.min(cur), anchor.max(cur));
                    self.tx_selected.clear();
                    for k in &row_keys[lo..=hi] {
                        self.tx_selected.insert(k.clone());
                    }
                    ui.ctx().request_repaint();
                }
            }
        } else {
            self.tx_drag_anchor = None;
        }
    }

    fn draw_calendar_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("< Prev").clicked() {
                self.shift_month(-1);
            }
            ui.label("Year:");
            ui.add_boxed(egui::DragValue::new(&mut self.cal_year).range(1900..=9999));
            ui.label("Month:");
            ui.add_boxed(egui::DragValue::new(&mut self.cal_month).range(1..=12));
            if ui.button("Next >").clicked() {
                self.shift_month(1);
            }
            if ui.button("Today").clicked() {
                self.cal_year = self.today.year;
                self.cal_month = self.today.month;
            }
            ui.separator();
            if ui
                .checkbox_boxed(&mut self.cfg.calendar_journal, "Journal view")
                .on_hover_text(
                    "Fill the page with this month's dates and list each day's bills and \
                     deposits for all accounts. Daily Balances switches to All accounts to match.",
                )
                .changed()
                && self.cfg.calendar_journal
            {
                // The journal lists every account, so show every account on Daily Balances
                // too, or bills on other accounts would seem to be missing there.
                self.balance_filter_account_id = None;
            }
            if self.cfg.calendar_journal {
                ui.checkbox_boxed(&mut self.cfg.journal_show_empty_dates, "Show empty dates")
                    .on_hover_text("Also list the dates with nothing scheduled");
            }
        });
        ui.separator();
        ui.heading(format!("{} {}", month_name(self.cal_month), self.cal_year));
        ui.add_space(6.0);

        if self.cfg.calendar_journal {
            if let Some(d) = self.draw_calendar_journal(ui) {
                self.show_day_on_transactions(d);
            }
            return;
        }

        let total_days = days_in_month(self.cal_year, self.cal_month);
        let first = CivilDate::new(self.cal_year, self.cal_month, 1).unwrap_or(self.today);
        let leading_blanks = first.weekday_sun0();
        let mut clicked_day: Option<CivilDate> = None;

        egui::Grid::new("perpetual_cal_grid")
            .num_columns(7)
            .spacing([16.0, 12.0])
            .show(ui, |ui| {
                for dow in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] {
                    ui.strong(dow);
                }
                ui.end_row();

                let mut col = 0;
                for _ in 0..leading_blanks {
                    ui.label("");
                    col += 1;
                }

                for d in 1..=total_days {
                    let dt = CivilDate::new(self.cal_year, self.cal_month, d).unwrap_or(self.today);
                    let items = all_items_on_date_lenient(&self.cfg, dt).0;
                    let has_event = !items.is_empty();
                    let is_today = self.today == dt;
                    let text = if is_today && has_event {
                        format!("[{d}*]")
                    } else if is_today {
                        format!("[{d}]")
                    } else if has_event {
                        format!("{d}*")
                    } else {
                        format!("{d}")
                    };
                    let rich = if is_today {
                        egui::RichText::new(text).color(pal::warn()).strong()
                    } else if has_event {
                        egui::RichText::new(text).color(pal::green())
                    } else {
                        egui::RichText::new(text)
                    };
                    let mut tip = format!("{}\n", dt.fmt_ymd());
                    if items.is_empty() {
                        tip.push_str("Nothing scheduled.\n");
                    }
                    for t in &items {
                        let amount = if t.item.delta >= 0 {
                            format!("+{}", fmt_dollars(t.item.delta))
                        } else {
                            format!("-{}", fmt_dollars(t.item.delta.abs()))
                        };
                        tip.push_str(&format!(
                            "{}  {amount}  ({})\n",
                            clean_label(&t.item.label),
                            account_name(&self.cfg, &t.account_id)
                        ));
                    }
                    tip.push_str("Click to see this day on the Transactions tab.");
                    let day = ui
                        .add(
                            egui::Label::new(rich)
                                .selectable(false)
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tip);
                    if day.clicked() {
                        clicked_day = Some(dt);
                    }
                    col += 1;
                    if col == 7 {
                        ui.end_row();
                        col = 0;
                    }
                }
                if col != 0 {
                    ui.end_row();
                }
            });
        ui.add_space(10.0);
        ui.label("[D] = Today   |   D* = Scheduled cash rule item   |   Click a day to see its bills and deposits");
        if let Some(d) = clicked_day {
            self.show_day_on_transactions(d);
        }
    }

    /// Every account's balance at the end of each day of the month shown, from the Anchor Date
    /// on. Worked out again only when the data, the day or the month changes, because a month
    /// years ahead means adding up everything since the Anchor Date. `Err` is a note to show.
    fn journal_balances(&mut self) -> Result<MonthBalances, String> {
        let (year, month) = (self.cal_year, self.cal_month);
        if let Some(c) = &self.journal_cache {
            if c.year == year && c.month == month && c.today == self.today && c.cfg == self.cfg {
                return c.result.clone();
            }
        }
        let start = self.anchor_start();
        let last = CivilDate::new(year, month, days_in_month(year, month))?;
        let result = if (last.to_days() - self.today.to_days()) as i64 > DAYS_AHEAD_MAX {
            Err("End-of-day balances are shown up to 10 years ahead.".to_string())
        } else {
            let days = (last.to_days() - start.to_days()) as i64;
            project_total_balances(&self.cfg, self.today, start, days)
                .map(|rows| {
                    rows.into_iter()
                        .filter(|r| r.date.year == year && r.date.month == month)
                        .map(|r| (r.date, r.account_balances))
                        .collect()
                })
                .map_err(|_| {
                    "A rule has a bad date, so end-of-day balances can't be shown until it's \
                     fixed."
                        .to_string()
                })
        };
        self.journal_cache = Some(JournalCache {
            year,
            month,
            today: self.today,
            cfg: self.cfg.clone(),
            result: result.clone(),
        });
        result
    }

    /// The Perpetual Calendar as a journal: one month, each date followed by its bills,
    /// deposits and transfers (description, amount, account) and the end-of-day balance of each
    /// account they belong to, wrapped to the window and scrolled when it
    /// doesn't fit. Returns the date that was clicked, if any.
    fn draw_calendar_journal(&mut self, ui: &mut egui::Ui) -> Option<CivilDate> {
        const ROW_H: f32 = 20.0;
        let total_days = days_in_month(self.cal_year, self.cal_month);
        let show_empty = self.cfg.journal_show_empty_dates;
        let today = self.today;

        let amount_text = |delta: Cents| -> String {
            if delta >= 0 {
                format!("+{}", fmt_dollars(delta))
            } else {
                format!("-{}", fmt_dollars(delta.abs()))
            }
        };
        let journal_balances = self.journal_balances();
        let has_account = |id: &str| self.cfg.accounts.iter().any(|a| a.id == id);

        let balances = match journal_balances {
            Ok(b) => b,
            Err(note) => {
                ui.label(egui::RichText::new(note).color(pal::muted()));
                Vec::new()
            }
        };
        let threshold = self.cfg.low_balance_threshold;

        let mut days: Vec<(CivilDate, Vec<JournalRow>)> = Vec::new();
        for d in 1..=total_days {
            let Ok(dt) = CivilDate::new(self.cal_year, self.cal_month, d) else {
                continue;
            };
            // The accounts with something on this date, for the balances under it.
            let mut touched: Vec<String> = Vec::new();
            let mut items: Vec<JournalRow> = Vec::new();
            for crate::rules::DayItem { tagged: t, key, due } in crate::rules::day_items(&self.cfg, dt) {
                let mut text = clean_label(&t.item.label).to_string();
                if due.is_none() && crate::rules::deposit_is_waiting(&self.cfg, dt, today, t.item.delta, &key) {
                    text.push_str(" (waiting to clear)");
                }
                items.push(JournalRow {
                    text,
                    amount: amount_text(t.item.delta),
                    account: account_name(&self.cfg, &t.account_id).to_string(),
                    kind: if t.item.delta >= 0 { JournalKind::Deposit } else { JournalKind::Other },
                });
                touched.push(t.account_id);
            }
            // Transfers move money between two accounts, so the amount has no + or -, and the
            // account column names both: "Main to Savings". Like Daily Balances, a transfer
            // whose account no longer exists is left out.
            for t in transfers_on_date(&self.cfg, dt) {
                if !has_account(&t.from_account) || !has_account(&t.to_account) {
                    continue;
                }
                let name = t.name.trim();
                items.push(JournalRow {
                    text: if name.is_empty() {
                        "Transfer".to_string()
                    } else {
                        format!("Transfer: {name}")
                    } + &crate::rules::transfer_early_note(t, dt),
                    amount: fmt_dollars(t.amount),
                    account: format!(
                        "{} to {}",
                        account_name(&self.cfg, &t.from_account),
                        account_name(&self.cfg, &t.to_account)
                    ),
                    kind: JournalKind::Other,
                });
                touched.push(t.from_account.clone());
                touched.push(t.to_account.clone());
            }
            // Then how much each of those accounts has at the end of the day, the same numbers
            // as Daily Balances. Dates before the Anchor Date have none.
            if let Some((_, day)) = balances.iter().find(|(d, _)| *d == dt) {
                for (acc, bal) in self.cfg.accounts.iter().zip(day) {
                    if touched.contains(&acc.id) {
                        items.push(JournalRow {
                            text: "End of day".to_string(),
                            amount: fmt_dollars(*bal),
                            account: acc.name.clone(),
                            kind: JournalKind::Balance { low: *bal < threshold },
                        });
                    }
                }
            }
            // Today is always listed, like on Daily Balances.
            if items.is_empty() && !show_empty && dt != today {
                continue;
            }
            days.push((dt, items));
        }

        // The amount column is as wide as the widest amount at the current text size.
        let font = egui::TextStyle::Body.resolve(ui.style());
        let w_amount = ui.fonts(|f| {
            days.iter()
                .flat_map(|(_, items)| items.iter())
                .map(|row| {
                    f.layout_no_wrap(row.amount.clone(), font.clone(), egui::Color32::WHITE)
                        .size()
                        .x
                })
                .fold(0.0_f32, f32::max)
        }) + 8.0;
        let w_day = day_col_width(ui);

        ui.label("Click a date to see it on the Transactions tab.");
        ui.add_space(4.0);

        let mut clicked: Option<CivilDate> = None;
        egui::ScrollArea::vertical()
            .id_salt(("calendar_journal", self.cal_year, self.cal_month))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if days.is_empty() {
                    ui.label(
                        egui::RichText::new("Nothing scheduled this month.").color(pal::muted()),
                    );
                    return;
                }
                for (dt, items) in &days {
                    let is_today = *dt == today;
                    ui.horizontal(|ui| {
                        day_cell(ui, *dt, w_day, ROW_H);
                        let mut date_text = egui::RichText::new(dt.fmt_ymd()).strong();
                        if is_today {
                            date_text = date_text.color(pal::warn());
                        }
                        let r = ui
                            .add(
                                egui::Label::new(date_text)
                                    .selectable(false)
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Click to see this day on the Transactions tab.");
                        if r.clicked() {
                            clicked = Some(*dt);
                        }
                        if is_today {
                            ui.label(egui::RichText::new("TODAY").color(pal::warn()).strong());
                        }
                    });
                    ui.indent(("journal_day", dt.fmt_ymd()), |ui| {
                        if items.is_empty() {
                            ui.label(
                                egui::RichText::new("Nothing scheduled").color(pal::muted()),
                            );
                        }
                        let gap = ui.spacing().item_spacing.x;
                        for (i, row) in items.iter().enumerate() {
                            let styled = |text: &str| {
                                let text = egui::RichText::new(text);
                                match row.kind {
                                    JournalKind::Balance { .. } => text.strong(),
                                    _ => text,
                                }
                            };
                            let avail = ui.available_width();
                            let w_account = (avail * 0.28).clamp(80.0, 260.0);
                            // Keep the three columns close together on a wide window, so
                            // each amount reads with its description.
                            let w_desc = (avail - w_amount - w_account - 2.0 * gap)
                                .clamp(80.0, 30.0 * font.size);
                            ui.push_id(i, |ui| {
                                ui.horizontal_top(|ui| {
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(w_desc, ROW_H),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(w_desc);
                                            ui.add(egui::Label::new(styled(&row.text)).wrap());
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(w_amount, ROW_H),
                                        egui::Layout::top_down(egui::Align::Max),
                                        |ui| {
                                            ui.set_width(w_amount);
                                            let text = styled(&row.amount);
                                            ui.label(match row.kind {
                                                JournalKind::Deposit => text.color(pal::green()),
                                                JournalKind::Balance { low: true } => {
                                                    text.color(pal::red())
                                                }
                                                _ => text,
                                            });
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(w_account, ROW_H),
                                        egui::Layout::top_down(egui::Align::Min),
                                        |ui| {
                                            ui.set_width(w_account);
                                            ui.add(egui::Label::new(styled(&row.account)).wrap());
                                        },
                                    );
                                });
                            });
                        }
                    });
                    ui.separator();
                }
            });
        clicked
    }

    /// Draws the open tab. Every change it makes to the data is saved: the data is compared
    /// before and after, so no edit box can be forgotten (typing in an Agenda rule used to
    /// wait for the next save).
    fn draw_tab(&mut self, ui: &mut egui::Ui) {
        if self.tab != Tab::RulesAndGuides {
            // Leaving the Agenda locks the starting balances again.
            self.unlocked_balance = None;
            self.confirm_unlock_balance = None;
        }
        if self.tab != Tab::Settings {
            // Leaving Settings locks the Anchor Date again.
            self.anchor_unlocked = false;
            self.confirm_unlock_anchor = false;
        }
        let before = self.cfg.clone();
        match self.tab {
            Tab::Balances => self.draw_balances_tab(ui),
            Tab::Calendar => self.draw_calendar_tab(ui),
            Tab::Transactions => self.draw_transactions_tab(ui),
            Tab::RulesAndGuides => self.draw_rules_and_guides_tab(ui),
            Tab::Settings => self.draw_settings_tab(ui),
            Tab::Features => self.draw_features_tab(ui),
        }
        if self.cfg != before {
            // An edited bill or paycheck keeps its cleared marks.
            self.mark_keeper.follow(&before, &mut self.cfg, self.today);
            self.needs_save = true;
        }
    }

    /// Settings tab: look, Daily Balances and bill reminder settings in one place.
    fn draw_settings_tab(&mut self, ui: &mut egui::Ui) {
        fn group(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
            ui.add_space(8.0);
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(egui::RichText::new(title).strong().size(
                        ui.text_style_height(&egui::TextStyle::Heading) * 0.85,
                    ));
                    ui.add_space(4.0);
                    body(ui);
                });
        }

        egui::ScrollArea::vertical()
            .id_salt("settings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width().min(900.0));
                ui.heading("Settings");
                ui.label("Changes are saved as soon as you make them.");

                group(ui, "Look", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Theme:");
                        egui::ComboBox::from_id_salt("theme_choice")
                            .selected_text(match self.cfg.theme {
                                ThemeChoice::Light => "Light",
                                ThemeChoice::Dark => "Dark",
                            })
                            .show_boxed(ui, |ui| {
                                ui.selectable_value(&mut self.cfg.theme, ThemeChoice::Light, "Light");
                                ui.selectable_value(&mut self.cfg.theme, ThemeChoice::Dark, "Dark");
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label("Text size:");
                        if ui.button("A-").clicked() {
                            self.font_smaller();
                        }
                        ui.add_boxed(
                            egui::DragValue::new(&mut self.cfg.font_scale)
                                .speed(0.05)
                                .range(FONT_SCALE_MIN..=FONT_SCALE_MAX)
                                .fixed_decimals(2)
                                .suffix("x"),
                        );
                        if ui.button("A+").clicked() {
                            self.font_bigger();
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "({FONT_SCALE_MIN:.2}x to {FONT_SCALE_MAX:.2}x)"
                            ))
                            .color(pal::muted()),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Text color, dark theme:");
                        ui.color_edit_button_srgb(&mut self.cfg.font_color);
                        ui.separator();
                        ui.label("light theme:");
                        ui.color_edit_button_srgb(&mut self.cfg.font_color_light);
                    });
                });

                group(ui, "Daily Balances", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Warn below:");
                        ui.add_boxed(
                            egui::DragValue::new(&mut self.cfg.low_balance_threshold)
                                .speed(500.0)
                                .custom_formatter(drag_fmt)
                                .custom_parser(drag_parse),
                        )
                        .on_hover_text(
                            "Balances under this amount are shown in red, and so is the lowest \
                             balance this month above the list",
                        );
                    });
                    ui.checkbox_boxed(&mut self.cfg.show_every_day, "Show every day")
                        .on_hover_text("List every date, not only days with something scheduled");
                    ui.add_space(4.0);
                    // Not set yet: nothing to protect, so it can be typed straight away (and
                    // stays open while it is being typed, even once the text is a valid date).
                    if self.cfg.anchor_date.is_none() {
                        self.anchor_unlocked = true;
                    }
                    ui.horizontal(|ui| {
                        if self.anchor_unlocked {
                            self.anchor_editor(ui);
                            if self.cfg.anchor_date.is_some()
                                && ui
                                    .button("Done")
                                    .on_hover_text("Lock the Anchor Date again")
                                    .clicked()
                            {
                                self.anchor_unlocked = false;
                            }
                        } else {
                            ui.label("Anchor date:");
                            ui.label(self.cfg.anchor_date.clone().unwrap_or_default());
                            if ui
                                .button("Edit")
                                .on_hover_text("Change the Anchor Date (asks first)")
                                .clicked()
                            {
                                self.confirm_unlock_anchor = true;
                            }
                        }
                    });
                    ui.label(
                        egui::RichText::new(
                            "The date your starting balances are true as of. Daily Balances begin \
                             on this date. Change it only when you re-base your starting balances \
                             (Agenda > Accounts).",
                        )
                        .color(pal::muted()),
                    );
                });

                if self.confirm_unlock_anchor {
                    let mut yes = false;
                    let mut no = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    egui::Window::new("Change Anchor Date?")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ui.ctx(), |ui| {
                            ui.label(egui::RichText::new("Change the Anchor Date?").strong());
                            ui.label(
                                "Daily Balances start on this date with each account's starting \
                                 balance. Moving it without also changing the starting balances \
                                 (Agenda > Accounts) makes every balance wrong. Usually you change \
                                 both together, for example once a year.",
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("Change it").clicked() {
                                    yes = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    no = true;
                                }
                            });
                        });
                    if yes {
                        self.anchor_buf = self.cfg.anchor_date.clone().unwrap_or_default();
                        self.anchor_unlocked = true;
                        self.confirm_unlock_anchor = false;
                    } else if no {
                        self.confirm_unlock_anchor = false;
                    }
                }

                group(ui, "Bill reminders", |ui| {
                    ui.checkbox_boxed(&mut self.cfg.bill_banner_enabled, "Banner")
                        .on_hover_text("Show the bill reminder banner at the top of the window");
                    ui.checkbox_boxed(&mut self.cfg.bill_notifications_enabled, "Notifications")
                        .on_hover_text("Send hourly desktop notifications while a bill is due");
                });

                group(ui, "Starting Cashdays", |ui| self.draw_autostart_setting(ui));
                group(ui, "Backups", |ui| self.draw_backups_setting(ui));
                group(ui, "Updates", |ui| self.draw_updates_setting(ui));
                ui.add_space(12.0);
            });
    }

    /// Settings > Updates: look for a newer version, then restart into it.
    fn draw_updates_setting(&mut self, ui: &mut egui::Ui) {
        use crate::updates::{version_line, Source, State};
        ui.label(version_line(env!("CARGO_PKG_VERSION"), option_env!("CASHDAYS_BUILD")));
        match &self.updater.source {
            Source::Online { branch } => {
                let what = if branch == "next" {
                    "This copy gets every improvement as soon as it is ready."
                } else {
                    "This copy gets finished releases."
                };
                ui.label(egui::RichText::new(what).color(pal::muted()));
            }
            Source::LocalFlatpak => {
                ui.label(
                    "This copy was built on this computer, so it can't update itself. The README \
                     tells how to install the one that can.",
                );
                return;
            }
            Source::NotFlatpak => {
                ui.label("Only the installed Flatpak can update itself.");
                return;
            }
        }
        let state = self.updater.state();
        ui.horizontal_wrapped(|ui| {
            let working = matches!(state, State::Working(_));
            if ui
                .add_enabled(!working, egui::Button::new("Check for updates"))
                .on_hover_text(
                    "Look for a newer Cashdays and install it. You can keep working; nothing \
                     changes until you restart Cashdays.",
                )
                .clicked()
            {
                let ctx = ui.ctx().clone();
                self.updater.check(move || ctx.request_repaint());
            }
            if state == State::Installed
                && ui
                    .button("Restart to update")
                    .on_hover_text("Save, back up your data, and open the new version")
                    .clicked()
            {
                self.restart_to_update(ui.ctx());
            }
        });
        let text = state.text();
        if matches!(state, State::Failed(_)) {
            ui.colored_label(pal::red(), text);
        } else if !text.is_empty() {
            ui.label(text);
        }
    }

    /// Saves and backs up. Err when the restart has to wait, with the reason.
    fn ready_to_restart(&mut self) -> Result<(), String> {
        if self.has_unsaved_edits() && self.file_problem.is_none() {
            self.save_config();
            if self.has_unsaved_edits() {
                return Err(format!("Not restarted. {}", self.status_msg));
            }
        }
        crate::backup::create_backup(
            &self.config_path,
            &crate::backup::now_stamp(),
            Some("before-update"),
        )
        .map(|_| ())
        .map_err(|e| format!("Not restarted, because the backup failed: {e}"))
    }

    fn restart_to_update(&mut self, ctx: &egui::Context) {
        let started = self.ready_to_restart().and_then(|()| {
            self.updater.start_new_version().map_err(|e| {
                format!("Couldn't start the new version ({e}). Quit Cashdays and open it again.")
            })
        });
        match started {
            Ok(()) => {
                self.refresh_phone_file();
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(why) => self.status_msg = why,
        }
    }

    /// Settings > Backups: back up now, and restore a backup from the backups folder.
    fn draw_backups_setting(&mut self, ui: &mut egui::Ui) {
        const SHOW_AT_MOST: usize = 15;
        let dir = crate::backup::backup_dir(&self.config_path);
        ui.label(
            "A backup is a copy of all your data: accounts, rules, one-off items and settings.",
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .button("Back up now")
                .on_hover_text("Save a copy of your data in the backups folder")
                .clicked()
            {
                // Back up what you see, including a change not saved yet.
                if self.needs_save {
                    self.save_config();
                }
                self.status_msg = match crate::backup::create_backup(
                    &self.config_path,
                    &crate::backup::now_stamp(),
                    None,
                ) {
                    Ok(p) => format!(
                        "Backed up to {}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    Err(e) => e,
                };
                self.backups = None;
            }
            if ui
                .button("Refresh")
                .on_hover_text("Read the backups folder again, after copying a backup into it")
                .clicked()
            {
                self.backups = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Backups folder:");
            ui.add(egui::Label::new(egui::RichText::new(dir.display().to_string()).monospace()));
            if ui.small_button("Copy path").clicked() {
                ui.ctx().copy_text(dir.display().to_string());
                self.status_msg = "Copied the backups folder path.".to_string();
            }
        });
        ui.label(
            egui::RichText::new(
                "To keep a backup somewhere else (a USB stick, another computer), copy files out \
                 of this folder. To restore one from somewhere else, copy it into this folder and \
                 click Refresh.",
            )
            .color(pal::muted()),
        );
        ui.add_space(4.0);
        if self.backups.is_none() {
            self.backups = Some(crate::backup::list_backups(&self.config_path));
        }
        let backups = self.backups.clone().unwrap_or_default();
        if backups.is_empty() {
            ui.label("No backups yet.");
            return;
        }
        let mut restore: Option<crate::backup::BackupFile> = None;
        for (i, b) in backups.iter().take(SHOW_AT_MOST).enumerate() {
            ui.push_id(("backup", i), |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("Restore")
                        .on_hover_text("Put this backup back as your data (asks first)")
                        .clicked()
                    {
                        restore = Some(b.clone());
                    }
                    ui.label(&b.name);
                    ui.label(
                        egui::RichText::new(format!("{:.1} KB", b.size as f64 / 1024.0))
                            .color(pal::muted()),
                    );
                });
            });
        }
        if backups.len() > SHOW_AT_MOST {
            ui.label(
                egui::RichText::new(format!(
                    "{} older backup(s) not shown. Delete old ones from the folder when you no \
                     longer need them.",
                    backups.len() - SHOW_AT_MOST
                ))
                .color(pal::muted()),
            );
        }
        if restore.is_some() {
            self.pending_restore = restore;
        }
    }

    /// Asks before a backup replaces the data, then restores it and reloads.
    fn draw_restore_dialog(&mut self, ctx: &egui::Context) {
        let Some(b) = self.pending_restore.clone() else {
            return;
        };
        let check = crate::backup::read_backup(&b.path);
        let mut confirm = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("restore_backup_dialog")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading("Restore backup?");
            ui.add_space(4.0);
            ui.label(format!("Restore \"{}\"?", b.name));
            match &check {
                Ok(cfg) => {
                    let names: Vec<&str> = cfg.accounts.iter().map(|a| a.name.as_str()).collect();
                    ui.label(format!("It has these accounts: {}.", names.join(", ")));
                    ui.add_space(4.0);
                    ui.label(
                        "All your current data is replaced by this backup. A backup of your \
                         current data is made first (its name ends in \"before-restore\"), so \
                         you can go back.",
                    );
                }
                Err(e) => {
                    ui.colored_label(pal::red(), "This file can't be restored:");
                    ui.label(e);
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(check.is_ok(), egui::Button::new("Restore"))
                    .clicked()
                {
                    confirm = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if modal.should_close() {
            cancel = true;
        }
        if confirm {
            self.pending_restore = None;
            match crate::backup::restore_backup(
                &self.config_path,
                &b.path,
                &crate::backup::now_stamp(),
            ) {
                Ok(kept) => {
                    self.reload_config();
                    self.status_msg = format!(
                        "Restored {}. Your data from before is kept as {}.",
                        b.name,
                        kept.file_name().unwrap_or_default().to_string_lossy()
                    );
                }
                Err(e) => self.status_msg = format!("Not restored: {e}"),
            }
            self.backups = None;
        } else if cancel {
            self.pending_restore = None;
        }
    }

    /// Settings > Starting Cashdays: start when the computer starts, or don't.
    fn draw_autostart_setting(&mut self, ui: &mut egui::Ui) {
        let Some(file) = self.autostart_file.clone() else {
            let mut off = false;
            ui.add_enabled(
                false,
                egui::Checkbox::new(&mut off, "Start Cashdays when the computer starts"),
            );
            ui.label(
                egui::RichText::new("Not available here: no autostart folder was found.")
                    .color(pal::muted()),
            );
            return;
        };
        let mut on = self.autostart_on;
        if ui
            .checkbox_boxed(&mut on, "Start Cashdays when the computer starts")
            .on_hover_text(
                "When you log in, Cashdays starts by itself, hidden in the system tray, \
                 so bill reminders and the phone file keep working.",
            )
            .changed()
        {
            self.set_autostart(&file, on);
        }
        ui.label(
            egui::RichText::new(
                "On: Cashdays starts by itself when you log in and waits in the system tray \
                 (click the tray icon to open it). Without a tray, the window opens instead. \
                 Off: Cashdays starts only when you open it.",
            )
            .color(pal::muted()),
        );
        if !self.autostart_note.is_empty() {
            let color = if self.autostart_note.starts_with("Could not") {
                pal::red()
            } else {
                pal::muted()
            };
            ui.colored_label(color, &self.autostart_note);
        }
    }

    /// Writes or removes the autostart file and reports what happened.
    fn set_autostart(&mut self, file: &std::path::Path, on: bool) {
        let result = crate::autostart::exec_for_this_program()
            .and_then(|exec| crate::autostart::set_enabled(file, on, &exec));
        match result {
            Ok(()) => {
                self.autostart_on = crate::autostart::is_enabled(file);
                self.autostart_note = if on {
                    format!("Cashdays will start when you log in ({}).", file.display())
                } else {
                    "Cashdays will not start by itself.".to_string()
                };
            }
            Err(e) => {
                self.autostart_on = crate::autostart::is_enabled(file);
                self.autostart_note = format!("Could not change it: {e}");
            }
        }
        self.status_msg = self.autostart_note.clone();
    }

    /// Hides the window to the tray (minimizes on Wayland, where apps can't hide themselves).
    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.hide_window(ctx, std::env::var_os("WAYLAND_DISPLAY").is_some());
    }

    fn hide_window(&mut self, ctx: &egui::Context, wayland: bool) {
        self.window_hidden = true;
        if wayland {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        } else {
            // A hidden window loses its maximized state: the window manager forgets it, and
            // the full-screen size becomes the size un-maximize goes back to. Remember both,
            // so `window_shown` can put them back.
            let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
            self.hidden_place = Some(HiddenPlace {
                maximized,
                normal: self.normal_place,
            });
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    /// The window came back from the tray. If it was maximized, the window manager (XFCE,
    /// for one) still knows it is maximized but has taken the full-screen size as the size
    /// to un-maximize to. Three steps fix that, a moment apart:
    /// 1. un-maximize (here): goes to that full-screen size, so nothing seems to change;
    /// 2. set the normal size: allowed now, because the window isn't maximized;
    /// 3. maximize again: the window manager now keeps the normal size to go back to.
    /// Steps 2 and 3 are done by `finish_window_restore`.
    fn window_shown(&mut self, ctx: &egui::Context, now: std::time::Instant) {
        self.window_hidden = false;
        let Some(place) = self.hidden_place.take() else { return };
        if !place.maximized {
            return;
        }
        let normal = place.normal.unwrap_or(WindowPlace {
            size: egui::Vec2::from(WINDOW_SIZE),
            pos: None,
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        self.restore = Some(Restore {
            normal,
            next: RestoreStep::SetNormalSize,
            at: now + RESTORE_STEP,
        });
        ctx.request_repaint_after(RESTORE_STEP);
    }

    /// Steps 2 and 3 of `window_shown`, each once its wait is over.
    fn finish_window_restore(&mut self, ctx: &egui::Context, now: std::time::Instant) {
        let Some(restore) = self.restore else { return };
        if now < restore.at {
            ctx.request_repaint_after(restore.at - now);
            return;
        }
        match restore.next {
            RestoreStep::SetNormalSize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(restore.normal.size));
                if let Some(pos) = restore.normal.pos {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                }
                self.restore = Some(Restore {
                    next: RestoreStep::Maximize,
                    at: now + RESTORE_STEP,
                    ..restore
                });
                ctx.request_repaint_after(RESTORE_STEP);
            }
            RestoreStep::Maximize => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                self.restore = None;
            }
        }
    }

    /// Remembers the window's size and position while it is shown normally (not maximized,
    /// minimized or hidden), for un-maximizing after the tray.
    fn track_window_place(&mut self, ctx: &egui::Context) {
        if self.window_hidden || self.restore.is_some() {
            return;
        }
        let (inner, outer, maximized, minimized) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized, v.minimized)
        });
        if maximized == Some(true) || minimized == Some(true) {
            return;
        }
        if let Some(inner) = inner {
            self.normal_place = Some(WindowPlace {
                size: inner.size(),
                pos: outer.map(|o| o.min),
            });
        }
    }

    /// Features tab: what is new in the latest release in a box at the top, then every
    /// feature grouped by tab. The text lives in `features.rs`.
    fn draw_features_tab(&mut self, ui: &mut egui::Ui) {
        use crate::features::{Feature, NEW_FEATURES, NEW_IN_VERSION, SECTIONS};

        fn show(ui: &mut egui::Ui, f: &Feature) {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(f.name).strong());
                ui.label(egui::RichText::new(format!("({})", f.place)).color(pal::muted()));
            });
            ui.label(f.text);
        }

        egui::ScrollArea::vertical()
            .id_salt("features_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Long lines are hard to read on a wide window.
                ui.set_max_width(ui.available_width().min(900.0));

                egui::Frame::group(ui.style())
                    .fill(ui.visuals().faint_bg_color)
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.heading(format!("New in Cashdays {NEW_IN_VERSION}"));
                        for f in NEW_FEATURES {
                            show(ui, f);
                        }
                    });

                ui.add_space(14.0);
                ui.heading("All features");
                ui.label("Everything Cashdays can do, grouped by where you find it.");
                for section in SECTIONS {
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(egui::RichText::new(section.title).strong())
                        .default_open(true)
                        .show(ui, |ui| {
                            for f in section.features {
                                show(ui, f);
                            }
                        });
                }
                ui.add_space(12.0);
            });
    }

    /// Opens the Transactions tab on one day: every bill, deposit and transfer of every
    /// account, cleared ones included, with the search box emptied.
    fn show_day_on_transactions(&mut self, date: CivilDate) {
        self.tx_from_buf = date.fmt_ymd();
        self.tx_to_buf = date.fmt_ymd();
        self.transaction_filter_account_id = None;
        self.tx_search.clear();
        self.tx_hide_cleared = false;
        self.tx_keep_visible.clear();
        self.tx_selected.clear();
        self.tx_from_calendar = true;
        self.bank = None;
        self.tab = Tab::Transactions;
    }

    fn draw_rules_and_guides_tab(&mut self, ui: &mut egui::Ui) {
        let accounts_snapshot: Vec<(String, String)> = self
            .cfg
            .accounts
            .iter()
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();
        let account_names: std::collections::HashMap<String, String> =
            accounts_snapshot.iter().cloned().collect();
        let resolve_name = |id: &str| {
            account_names
                .get(id)
                .cloned()
                .unwrap_or_else(|| "?".to_string())
        };

        ui.horizontal(|ui| {
            if ui.button("Save All Changes").clicked() {
                self.save_config();
            }
            ui.separator();
            ui.label("Adding new rules to:");
            let selected = account_names
                .get(&self.add_to_account_id)
                .cloned()
                .unwrap_or_else(|| "?".to_string());
            egui::ComboBox::from_id_salt("add_to_account")
                .selected_text(selected)
                .show_boxed(ui, |ui| {
                    for (id, name) in &accounts_snapshot {
                        if ui
                            .selectable_label(&self.add_to_account_id == id, name)
                            .clicked()
                        {
                            self.add_to_account_id = id.clone();
                        }
                    }
                });
        });
        ui.separator();

        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            // ─── Anchor Date ──────────────────────────────────────────
            ui.collapsing("Anchor Date", |ui| {
                ui.label("The Anchor Date is set in Settings > Daily Balances.");
                if ui.button("Open Settings").clicked() {
                    self.tab = Tab::Settings;
                }
            });

            // ─── Accounts ─────────────────────────────────────────────
            ui.collapsing("Accounts", |ui| {
                ui.label(
                    "Manage your financial accounts. Each account has its own starting balance.",
                );
                ui.horizontal(|ui| {
                    ui.label("New:");
                    ui.text_boxed(&mut self.new_account_name);
                    ui.label("Starting:");
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_account_starting)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    if ui.button("+ Add Account").clicked() {
                        let name = self.new_account_name.trim().to_string();
                        if name.is_empty() {
                            self.status_msg = "Account name required".to_string();
                        } else if self
                            .cfg
                            .accounts
                            .iter()
                            .any(|a| a.name.eq_ignore_ascii_case(&name))
                        {
                            self.status_msg = "Account name already exists".to_string();
                        } else {
                            let id = make_account_id(&self.cfg.accounts, &name);
                            self.cfg.accounts.push(AccountInfo {
                                id: id.clone(),
                                name: name.clone(),
                                starting_balance: self.new_account_starting,
                            });
                            self.new_account_name.clear();
                            self.new_account_starting = 0;
                            self.status_msg = format!("Added account '{}'", name);
                            self.needs_save = true;
                        }
                    }
                });
                ui.separator();
                ui.label("Newest accounts first.");
                let mut remove_id: Option<String> = None;
                let unlocked = self.unlocked_balance.clone();
                let mut ask_unlock: Option<String> = None;
                let mut relock = false;
                for acc in self.cfg.accounts.iter_mut().rev() {
                    ui.push_id(("account", &acc.id), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Name:");
                            if ui.text_boxed(&mut acc.name).changed() {
                                self.needs_save = true;
                            }
                            ui.label("Starting:");
                            if unlocked.as_deref() == Some(acc.id.as_str()) {
                                if ui
                                    .add_boxed(
                                        egui::DragValue::new(&mut acc.starting_balance)
                                            .speed(500.0)
                                            .custom_formatter(drag_fmt)
                                            .custom_parser(drag_parse),
                                    )
                                    .changed()
                                {
                                    self.needs_save = true;
                                }
                                if ui
                                    .button("Done")
                                    .on_hover_text("Lock the starting balance again")
                                    .clicked()
                                {
                                    relock = true;
                                }
                            } else {
                                ui.label(fmt_dollars(acc.starting_balance));
                                if ui
                                    .button("Edit")
                                    .on_hover_text("Change this starting balance (asks first)")
                                    .clicked()
                                {
                                    ask_unlock = Some(acc.id.clone());
                                }
                            }
                            if ui.button("Remove").clicked() {
                                remove_id = Some(acc.id.clone());
                            }
                        });
                    });
                }
                if relock {
                    self.unlocked_balance = None;
                }
                if let Some(id) = ask_unlock {
                    self.confirm_unlock_balance = Some(id);
                }
                if let Some(id) = remove_id {
                    // Nothing changes until the user picks what happens and confirms.
                    self.remove_move_to = None;
                    self.remove_choice_made = false;
                    self.pending_remove_account = Some(id);
                }

            });

            // ─── Transfers ────────────────────────────────────────────
            ui.collapsing("Transfers", |ui| {
                ui.label("Move money between accounts on a specific date. Transfers are net-zero for the total balance but affect individual account balances.");
                if self.cfg.accounts.len() < 2 {
                    ui.colored_label(
                        pal::warn(),
                        "Add at least 2 accounts to create transfers.",
                    );
                }
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_transfer_name);
                    egui::ComboBox::from_id_salt("new_tx_from")
                        .selected_text(resolve_name(&self.new_transfer_from))
                        .show_boxed(ui, |ui| {
                            for (id, name) in &accounts_snapshot {
                                ui.selectable_value(&mut self.new_transfer_from, id.clone(), name);
                            }
                        });
                    ui.label("to");
                    egui::ComboBox::from_id_salt("new_tx_to")
                        .selected_text(resolve_name(&self.new_transfer_to))
                        .show_boxed(ui, |ui| {
                            for (id, name) in &accounts_snapshot {
                                ui.selectable_value(&mut self.new_transfer_to, id.clone(), name);
                            }
                        });
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_transfer_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("on");
                    ui.text_boxed(&mut self.new_transfer_date);
                    if ui.button("+ Add").clicked() {
                        if self.new_transfer_from == self.new_transfer_to {
                            self.status_msg = "From and To must be different".to_string();
                        } else if CivilDate::parse_ymd(self.new_transfer_date.trim()).is_err() {
                            self.status_msg = "Invalid date".to_string();
                        } else {
                            let name = if self.new_transfer_name.trim().is_empty() {
                                "Transfer".to_string()
                            } else {
                                self.new_transfer_name.trim().to_string()
                            };
                            self.cfg.transfers.push(TransferRule {
                                name,
                                from_account: self.new_transfer_from.clone(),
                                to_account: self.new_transfer_to.clone(),
                                amount: self.new_transfer_amount.abs(),
                                date: self.new_transfer_date.trim().to_string(),
                            });
                            self.save_config();
                        }
                    }
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, t) in self.cfg.transfers.iter_mut().enumerate().rev() {
                    ui.push_id(("transfer", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Transfer]");
                            if ui.text_boxed(&mut t.name).changed() {
                                self.needs_save = true;
                            }
                            egui::ComboBox::from_id_salt(("from", idx))
                                .selected_text(resolve_name(&t.from_account))
                                .show_boxed(ui, |ui| {
                                    for (id, name) in &accounts_snapshot {
                                        if ui
                                            .selectable_value(
                                                &mut t.from_account,
                                                id.clone(),
                                                name,
                                            )
                                            .changed()
                                        {
                                            self.needs_save = true;
                                        }
                                    }
                                });
                            ui.label("to");
                            egui::ComboBox::from_id_salt(("to", idx))
                                .selected_text(resolve_name(&t.to_account))
                                .show_boxed(ui, |ui| {
                                    for (id, name) in &accounts_snapshot {
                                        if ui
                                            .selectable_value(&mut t.to_account, id.clone(), name)
                                            .changed()
                                        {
                                            self.needs_save = true;
                                        }
                                    }
                                });
                            if ui
                                .add_boxed(egui::DragValue::new(&mut t.amount).speed(500.0).custom_formatter(drag_fmt).custom_parser(drag_parse))
                                .changed()
                            {
                                self.needs_save = true;
                            }
                            ui.label("on");
                            if ui.text_boxed(&mut t.date).changed() {
                                self.needs_save = true;
                            }
                            Self::date_note(ui, &t.date, true);
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                    });
                }
                if let Some(idx) = remove_idx {
                    crate::marks::remove_transfer(&mut self.cfg, idx);
                    self.save_config();
                }
            });

            // ─── One-Off ──────────────────────────────────────────────
            ui.collapsing("One-Off Deposits & Withdrawals", |ui| {
                ui.label("A single deposit or withdrawal on a specific YYYY-MM-DD date.");
                ui.label(
                    "Type amounts without a plus or minus sign. Deposit or Withdrawal decides \
                     which way the money goes.",
                );
                ui.horizontal(|ui| {
                    ui.label("Item:");
                    ui.text_boxed(&mut self.new_oneoff_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_oneoff_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Date:");
                    ui.text_boxed(&mut self.new_oneoff_date);
                    if ui.button("+ Deposit").clicked() {
                        let d = self.new_oneoff_date.trim().to_string();
                        if CivilDate::parse_ymd(&d).is_err() {
                            self.status_msg = "Invalid date".to_string();
                        } else {
                            let name = if self.new_oneoff_name.trim().is_empty() {
                                "Deposit".to_string()
                            } else {
                                self.new_oneoff_name.trim().to_string()
                            };
                            self.cfg.one_off_items.push(OneOffItem {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_oneoff_amount.abs(),
                                date: d,
                                parts: Vec::new(),
                            });
                            self.new_oneoff_date = self.today.fmt_ymd();
                            self.save_config();
                        }
                    }
                    if ui.button("- Withdrawal").clicked() {
                        let d = self.new_oneoff_date.trim().to_string();
                        if CivilDate::parse_ymd(&d).is_err() {
                            self.status_msg = "Invalid date".to_string();
                        } else if self.new_oneoff_amount == 0 {
                            self.status_msg =
                                "Enter an amount for the withdrawal first".to_string();
                        } else {
                            let name = if self.new_oneoff_name.trim().is_empty() {
                                "Withdrawal".to_string()
                            } else {
                                self.new_oneoff_name.trim().to_string()
                            };
                            self.cfg.one_off_items.push(OneOffItem {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: -self.new_oneoff_amount.abs(),
                                date: d,
                                parts: Vec::new(),
                            });
                            self.new_oneoff_date = self.today.fmt_ymd();
                            self.save_config();
                        }
                    }
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.one_off_items.iter_mut().enumerate().rev() {
                    ui.push_id(("oneoff", idx), |ui| {
                        ui.horizontal(|ui| {
                            Self::oneoff_kind_dropdown(ui, idx, &mut item.amount);
                            Self::account_dropdown(
                                ui,
                                ("oneoff_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            Self::oneoff_amount_box(ui, &mut item.amount);
                            Self::split_button(ui, idx, item, &mut self.split_open);
                            ui.label("Date:");
                            // Just wide enough for a date, so the whole row fits in the window.
                            let width = ui.text_style_height(&egui::TextStyle::Body) * 5.5;
                            ui.add_boxed(egui::TextEdit::singleline(&mut item.date).desired_width(width));
                            Self::date_note(ui, &item.date, true);
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        if self.split_open == Some(idx) {
                            Self::split_editor(ui, item);
                        }
                    });
                }
                if let Some(idx) = remove_idx {
                    self.split_open = None;
                    self.cfg.one_off_items.remove(idx);
                    self.save_config();
                }
            });

            // ─── Monthly Income ───────────────────────────────────────
            ui.collapsing("Monthly Income", |ui| {
                ui.label("Recurring income once per calendar month.");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_monthly_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_monthly_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Day:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_monthly_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_monthly_from, "From");
                        let t = parse_opt_date(&self.new_monthly_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_monthly_name.trim().is_empty() {
                                "Monthly Income".to_string()
                            } else {
                                self.new_monthly_name.trim().to_string()
                            };
                            self.cfg.monthly_incomes.push(MonthlyIncomeRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_monthly_amount.abs(),
                                day_of_month: self.new_monthly_day,
                                from_date: f,
                                to_date: t,
                            });
                            self.save_config();
                        } else {
                            self.status_msg = "Invalid date".to_string();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_monthly_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_monthly_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.monthly_incomes.iter_mut().enumerate().rev() {
                    ui.push_id(("monthly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Monthly Income]");
                            Self::account_dropdown(
                                ui,
                                ("monthly_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Day:");
                            ui.add_boxed(egui::DragValue::new(&mut item.day_of_month).range(1..=31));
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.monthly_incomes.remove(idx);
                    self.save_config();
                }
            });

            // ─── Semimonthly Income ───────────────────────────────────
            ui.collapsing("Semimonthly Income (Twice a Month)", |ui| {
                ui.label("Two fixed days per month, both clamped to month-end.");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_semimonthly_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_semimonthly_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Days:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_semimonthly_day_a).range(1..=31));
                    ui.label("&");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_semimonthly_day_b).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_semimonthly_from, "From");
                        let t = parse_opt_date(&self.new_semimonthly_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_semimonthly_name.trim().is_empty() {
                                "Semimonthly".to_string()
                            } else {
                                self.new_semimonthly_name.trim().to_string()
                            };
                            self.cfg.semimonthly_incomes.push(SemimonthlyIncomeRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_semimonthly_amount.abs(),
                                day_of_month_a: self.new_semimonthly_day_a,
                                day_of_month_b: self.new_semimonthly_day_b,
                                from_date: f,
                                to_date: t,
                            });
                            self.save_config();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_semimonthly_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_semimonthly_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.semimonthly_incomes.iter_mut().enumerate().rev() {
                    ui.push_id(("semimonthly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Semimonthly]");
                            Self::account_dropdown(
                                ui,
                                ("semi_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Days:");
                            ui.add_boxed(egui::DragValue::new(&mut item.day_of_month_a).range(1..=31));
                            ui.label("&");
                            ui.add_boxed(egui::DragValue::new(&mut item.day_of_month_b).range(1..=31));
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.semimonthly_incomes.remove(idx);
                    self.save_config();
                }
            });

            // ─── Weekly Income ────────────────────────────────────────
            ui.collapsing("Weekly Income", |ui| {
                ui.label("Income every 7 days from a start date.");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_weekly_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_weekly_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Start:");
                    ui.text_boxed(&mut self.new_weekly_start);
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_weekly_from, "From");
                        let t = parse_opt_date(&self.new_weekly_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let d = self.new_weekly_start.trim().to_string();
                            if CivilDate::parse_ymd(&d).is_err() {
                                self.status_msg = "Invalid date".to_string();
                            } else {
                                let name = if self.new_weekly_name.trim().is_empty() {
                                    "Weekly".to_string()
                                } else {
                                    self.new_weekly_name.trim().to_string()
                                };
                                self.cfg.weekly_incomes.push(WeeklyIncomeRule {
                                    account_id: self.add_to_account_id.clone(),
                                    name,
                                    amount: self.new_weekly_amount.abs(),
                                    start_date: d,
                                    from_date: f,
                                    to_date: t,
                                });
                                self.save_config();
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_weekly_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_weekly_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.weekly_incomes.iter_mut().enumerate().rev() {
                    ui.push_id(("weekly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Weekly]");
                            Self::account_dropdown(
                                ui,
                                ("wk_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Start:");
                            ui.text_boxed(&mut item.start_date);
                            Self::date_note(ui, &item.start_date, true);
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.weekly_incomes.remove(idx);
                    self.save_config();
                }
            });

            // ─── Social Security ──────────────────────────────────────
            ui.collapsing("Social Security Income", |ui| {
                ui.label("Payment date derived from birth day-of-month. Birth day 1–10: 2nd Wed, 11–20: 3rd Wed, 21–31: 4th Wed.");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_ss_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_ss_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    if self.new_ss_override_enabled {
                        ui.label("Day:");
                        ui.add_boxed(egui::DragValue::new(&mut self.new_ss_override_day).range(1..=31));
                    } else {
                        ui.label("Birth day:");
                        ui.add_boxed(egui::DragValue::new(&mut self.new_ss_birth_day).range(1..=31));
                    }
                    ui.checkbox_boxed(&mut self.new_ss_override_enabled, "Fixed day");
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_ss_from, "From");
                        let t = parse_opt_date(&self.new_ss_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_ss_name.trim().is_empty() {
                                "Social Security".to_string()
                            } else {
                                self.new_ss_name.trim().to_string()
                            };
                            self.cfg.social_security_incomes.push(SocialSecurityRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_ss_amount.abs(),
                                birth_day: self.new_ss_birth_day.clamp(1, 31),
                                payment_day_override: if self.new_ss_override_enabled {
                                    Some(self.new_ss_override_day.clamp(1, 31))
                                } else {
                                    None
                                },
                                from_date: f,
                                to_date: t,
                            });
                            self.save_config();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_ss_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_ss_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.social_security_incomes.iter_mut().enumerate().rev() {
                    ui.push_id(("ss", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Social Security]");
                            Self::account_dropdown(
                                ui,
                                ("ss_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            match item.payment_day_override {
                                Some(day) => {
                                    ui.label("Fixed day:");
                                    let mut d = day;
                                    if ui
                                        .add_boxed(egui::DragValue::new(&mut d).range(1..=31))
                                        .changed()
                                    {
                                        item.payment_day_override = Some(d);
                                    }
                                }
                                None => {
                                    ui.label("Birth day:");
                                    ui.add_boxed(egui::DragValue::new(&mut item.birth_day).range(1..=31));
                                    ui.label(format!(
                                        "pays {} Wed",
                                        ss_ordinal_desc(ss_wednesday_ordinal(item.birth_day))
                                    ));
                                }
                            }
                            let mut has_override = item.payment_day_override.is_some();
                            if ui.checkbox_boxed(&mut has_override, "Fixed day").changed() {
                                item.payment_day_override = if has_override {
                                    Some(item.payment_day_override.unwrap_or(3))
                                } else {
                                    None
                                };
                            }
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.social_security_incomes.remove(idx);
                    self.save_config();
                }
            });

            // ─── Fixed Payments ───────────────────────────────────────
            ui.collapsing("Fixed Payments (Monthly Bills)", |ui| {
                ui.label("Recurring monthly bills.");
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_fixed_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_fixed_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Day:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_fixed_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_fixed_from, "From");
                        let t = parse_opt_date(&self.new_fixed_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_fixed_name.trim().is_empty() {
                                "Bill".to_string()
                            } else {
                                self.new_fixed_name.trim().to_string()
                            };
                            self.cfg.fixed_payments.push(FixedPaymentRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_fixed_amount.abs(),
                                day_of_month: self.new_fixed_day,
                                from_date: f,
                                to_date: t,
                                skip_dates: Vec::new(),
                            });
                            self.save_config();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_fixed_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_fixed_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.fixed_payments.iter_mut().enumerate().rev() {
                    ui.push_id(("fixed", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Fixed Payment]");
                            Self::account_dropdown(
                                ui,
                                ("fixed_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Day:");
                            ui.add_boxed(egui::DragValue::new(&mut item.day_of_month).range(1..=31));
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                        Self::skips_row(
                            ui,
                            FinanceConfig {
                                fixed_payments: vec![item.clone()],
                                ..Self::empty_config()
                            },
                            &item.account_id,
                            self.today,
                            &mut item.skip_dates,
                            &mut self.needs_save,
                            &mut self.status_msg,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.fixed_payments.remove(idx);
                    self.save_config();
                }
            });

            // ─── Yearly Payments ──────────────────────────────────────
            ui.collapsing("Yearly Payments", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_yearly_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_yearly_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Month:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_yearly_month).range(1..=12));
                    ui.label("Day:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_yearly_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_yearly_from, "From");
                        let t = parse_opt_date(&self.new_yearly_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_yearly_name.trim().is_empty() {
                                "Yearly".to_string()
                            } else {
                                self.new_yearly_name.trim().to_string()
                            };
                            self.cfg.yearly_payments.push(YearlyPaymentRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_yearly_amount.abs(),
                                month: self.new_yearly_month,
                                day: self.new_yearly_day,
                                from_date: f,
                                to_date: t,
                                skip_dates: Vec::new(),
                            });
                            self.save_config();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_yearly_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_yearly_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.yearly_payments.iter_mut().enumerate().rev() {
                    ui.push_id(("yearly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Yearly]");
                            Self::account_dropdown(
                                ui,
                                ("yr_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Month:");
                            ui.add_boxed(egui::DragValue::new(&mut item.month).range(1..=12));
                            ui.label("Day:");
                            ui.add_boxed(egui::DragValue::new(&mut item.day).range(1..=31));
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                        Self::skips_row(
                            ui,
                            FinanceConfig {
                                yearly_payments: vec![item.clone()],
                                ..Self::empty_config()
                            },
                            &item.account_id,
                            self.today,
                            &mut item.skip_dates,
                            &mut self.needs_save,
                            &mut self.status_msg,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.yearly_payments.remove(idx);
                    self.save_config();
                }
            });

            // ─── Semiannual ───────────────────────────────────────────
            ui.collapsing("Semiannual Payments (Twice a Year)", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_semiannual_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_semiannual_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Start Month:");
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_semiannual_start_month).range(1..=12),
                    );
                    ui.label("Day:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_semiannual_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_semiannual_from, "From");
                        let t = parse_opt_date(&self.new_semiannual_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_semiannual_name.trim().is_empty() {
                                "Semiannual".to_string()
                            } else {
                                self.new_semiannual_name.trim().to_string()
                            };
                            self.cfg.semiannual_payments.push(SemiannualPaymentRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_semiannual_amount.abs(),
                                start_month: self.new_semiannual_start_month.clamp(1, 12),
                                day: self.new_semiannual_day.clamp(1, 31),
                                from_date: f,
                                to_date: t,
                                skip_dates: Vec::new(),
                            });
                            self.save_config();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_semiannual_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_semiannual_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.semiannual_payments.iter_mut().enumerate().rev() {
                    ui.push_id(("semiannual", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Semiannual]");
                            Self::account_dropdown(
                                ui,
                                ("sa_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Start Month:");
                            ui.add_boxed(egui::DragValue::new(&mut item.start_month).range(1..=12));
                            ui.label("Day:");
                            ui.add_boxed(egui::DragValue::new(&mut item.day).range(1..=31));
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                        Self::skips_row(
                            ui,
                            FinanceConfig {
                                semiannual_payments: vec![item.clone()],
                                ..Self::empty_config()
                            },
                            &item.account_id,
                            self.today,
                            &mut item.skip_dates,
                            &mut self.needs_save,
                            &mut self.status_msg,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.semiannual_payments.remove(idx);
                    self.save_config();
                }
            });

            // ─── Quarterly ────────────────────────────────────────────
            ui.collapsing("Quarterly Payments", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_quarterly_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_quarterly_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Start Month:");
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_quarterly_start_month).range(1..=12),
                    );
                    ui.label("Day:");
                    ui.add_boxed(egui::DragValue::new(&mut self.new_quarterly_day).range(1..=31));
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_quarterly_from, "From");
                        let t = parse_opt_date(&self.new_quarterly_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let name = if self.new_quarterly_name.trim().is_empty() {
                                "Quarterly".to_string()
                            } else {
                                self.new_quarterly_name.trim().to_string()
                            };
                            self.cfg.quarterly_payments.push(QuarterlyPaymentRule {
                                account_id: self.add_to_account_id.clone(),
                                name,
                                amount: self.new_quarterly_amount.abs(),
                                start_month: self.new_quarterly_start_month.clamp(1, 12),
                                day: self.new_quarterly_day.clamp(1, 31),
                                from_date: f,
                                to_date: t,
                                skip_dates: Vec::new(),
                            });
                            self.save_config();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_quarterly_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_quarterly_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.quarterly_payments.iter_mut().enumerate().rev() {
                    ui.push_id(("quarterly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Quarterly]");
                            Self::account_dropdown(
                                ui,
                                ("q_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Start Month:");
                            ui.add_boxed(egui::DragValue::new(&mut item.start_month).range(1..=12));
                            ui.label("Day:");
                            ui.add_boxed(egui::DragValue::new(&mut item.day).range(1..=31));
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                        Self::skips_row(
                            ui,
                            FinanceConfig {
                                quarterly_payments: vec![item.clone()],
                                ..Self::empty_config()
                            },
                            &item.account_id,
                            self.today,
                            &mut item.skip_dates,
                            &mut self.needs_save,
                            &mut self.status_msg,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.quarterly_payments.remove(idx);
                    self.save_config();
                }
            });

            // ─── Biweekly Income ──────────────────────────────────────
            ui.collapsing("Biweekly Income", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_biweekly_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_biweekly_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Start:");
                    ui.text_boxed(&mut self.new_biweekly_start);
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_biweekly_from, "From");
                        let t = parse_opt_date(&self.new_biweekly_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let d = self.new_biweekly_start.trim().to_string();
                            if CivilDate::parse_ymd(&d).is_err() {
                                self.status_msg = "Invalid date".to_string();
                            } else {
                                let name = if self.new_biweekly_name.trim().is_empty() {
                                    "Biweekly".to_string()
                                } else {
                                    self.new_biweekly_name.trim().to_string()
                                };
                                self.cfg.biweekly_incomes.push(BiweeklyIncomeRule {
                                    account_id: self.add_to_account_id.clone(),
                                    name,
                                    amount: self.new_biweekly_amount.abs(),
                                    start_date: d,
                                    from_date: f,
                                    to_date: t,
                                });
                                self.save_config();
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_biweekly_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_biweekly_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.biweekly_incomes.iter_mut().enumerate().rev() {
                    ui.push_id(("biweekly", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Biweekly]");
                            Self::account_dropdown(
                                ui,
                                ("bw_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Start:");
                            ui.text_boxed(&mut item.start_date);
                            Self::date_note(ui, &item.start_date, true);
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.biweekly_incomes.remove(idx);
                    self.save_config();
                }
            });

            // ─── Biweekly Payments ────────────────────────────────────
            ui.collapsing("Biweekly Payments", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name:");
                    ui.text_boxed(&mut self.new_biweekly_payment_name);
                    ui.add_boxed(
                        egui::DragValue::new(&mut self.new_biweekly_payment_amount)
                            .speed(500.0)
                            .custom_formatter(drag_fmt)
                            .custom_parser(drag_parse),
                    );
                    ui.label("Start:");
                    ui.text_boxed(&mut self.new_biweekly_payment_start);
                    if ui.button("+ Add").clicked() {
                        let f = parse_opt_date(&self.new_biweekly_payment_from, "From");
                        let t = parse_opt_date(&self.new_biweekly_payment_to, "To");
                        if let (Ok(f), Ok(t)) = (f, t) {
                            let d = self.new_biweekly_payment_start.trim().to_string();
                            if CivilDate::parse_ymd(&d).is_err() {
                                self.status_msg = "Invalid date".to_string();
                            } else {
                                let name = if self.new_biweekly_payment_name.trim().is_empty() {
                                    "Biweekly Payment".to_string()
                                } else {
                                    self.new_biweekly_payment_name.trim().to_string()
                                };
                                self.cfg.biweekly_payments.push(BiweeklyPaymentRule {
                                    account_id: self.add_to_account_id.clone(),
                                    name,
                                    amount: self.new_biweekly_payment_amount.abs(),
                                    start_date: d,
                                    from_date: f,
                                    to_date: t,
                                    skip_dates: Vec::new(),
                                });
                                self.save_config();
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("From:");
                    ui.text_boxed(&mut self.new_biweekly_payment_from);
                    ui.label("To:");
                    ui.text_boxed(&mut self.new_biweekly_payment_to);
                });
                ui.separator();
                ui.label("Newest entries first.");
                let mut remove_idx: Option<usize> = None;
                for (idx, item) in self.cfg.biweekly_payments.iter_mut().enumerate().rev() {
                    ui.push_id(("bwp", idx), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("[Biweekly Payment]");
                            Self::account_dropdown(
                                ui,
                                ("bwp_acc", idx),
                                &accounts_snapshot,
                                &mut item.account_id,
                                &mut self.needs_save,
                            );
                            ui.text_boxed(&mut item.name);
                            ui.add_boxed(
                                egui::DragValue::new(&mut item.amount)
                                    .speed(500.0)
                                    .custom_formatter(drag_fmt)
                                    .custom_parser(drag_parse),
                            );
                            ui.label("Start:");
                            ui.text_boxed(&mut item.start_date);
                            Self::date_note(ui, &item.start_date, true);
                            if ui.button("Remove").clicked() {
                                remove_idx = Some(idx);
                            }
                        });
                        Self::from_to_row(
                            ui,
                            &mut item.from_date,
                            &mut item.to_date,
                            &mut self.needs_save,
                        );
                        Self::skips_row(
                            ui,
                            FinanceConfig {
                                biweekly_payments: vec![item.clone()],
                                ..Self::empty_config()
                            },
                            &item.account_id,
                            self.today,
                            &mut item.skip_dates,
                            &mut self.needs_save,
                            &mut self.status_msg,
                        );
                    });
                }
                if let Some(idx) = remove_idx {
                    self.cfg.biweekly_payments.remove(idx);
                    self.save_config();
                }
            });

            // ─── Quick Reference ──────────────────────────────────────
            ui.add_space(12.0);
            ui.separator();
            ui.collapsing("Quick References", |ui| {
                ui.label(
                    "All input areas have an Add or Remove button. Be sure to click Add when \
                     entering transactions.",
                );
                ui.add_space(4.0);
                ui.label("• Positive amounts are income; negative are withdrawals.");
                ui.label("• Day 31 clamps to month-end.");
                ui.label("• Semimonthly fires on two fixed days, set by client.");
                ui.label("• Weekly = every 7 days; Biweekly = every 14 days from start.");
                ui.label("• Semiannual = every 6 months; Quarterly = every 3 months from start_month.");
                ui.label("• Social Security: birth day 1–10: 2nd Wed, 11–20: 3rd Wed, 21–31: 4th Wed. Use \"Fixed day\" for SSI (1st) or pre-1997 (3rd).");
                ui.label("• Daily Balances shows the lowest balance from today to the end of this month, and beside it the balance on the last day of next month. Either one is red when it is under \"Warn below\" in Settings.");
                ui.label("• Click a date in Daily Balances to highlight it and every row after.");
                ui.label("• Click a day on the Perpetual Calendar to see that day's bills and deposits on the Transactions tab.");
                ui.label("• Perpetual Calendar > Journal view lists each date with its bills; Show empty dates adds the empty days. Under each date, End of day is the balance of every account with something that day.");
                ui.label("• Hide Net on Daily Balances leaves out the Net column.");
                ui.label("• Paid early: if a deposit or a bill goes through before its date, mark it cleared on the Transactions tab that day. It then counts from that day instead. Clear the check mark to put it back.");
                ui.label("• Deposits wait until cleared: once a deposit's date comes, it counts only after you mark it cleared on the Transactions tab (then it counts on its own date). Until then Daily Balances lists it as \"waiting to clear\". Bills always count.");
                ui.label("• In each Agenda section the New box is at the top and the newest rules are listed first.");
                ui.label("• The Features tab explains everything Cashdays can do, with the newest features at the top.");
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Effective Dates (From / To)").strong());
                ui.label("Enter a start date for a bill in From and an end date in To. Use for COLA updates, rent increases, subscriptions.");
                ui.label("To leave out one payment of any bill, type its due date beside Skips and click + Skip. Click x to put it back.");
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Multiple Accounts").strong());
                ui.label("Each rule (transaction whether One-Off, Fixed Payments or whichever) has an Account dropdown. Switch accounts per row, or use the top-of-tab 'Adding new rules to' selector.");
                ui.label("Transfers move money between two accounts on a specific date. They don't change your total balance (total of all accounts).");
                ui.label("There may be times you have to make corrections to an account with a One-Off Deposit or Withdrawal.");
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Variable bills").strong());
                ui.label("Enter the bill as a Fixed Payment using a conservative estimate. When the actual arrives, add a One-Off for the difference. Update the baseline once a year.");
                ui.add_space(4.0);
                ui.label(egui::RichText::new("Skipping a bill for one month").strong());
                ui.label("Under Fixed Payments, add the specific date to the Skips list and click + Skip.");
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Backups").strong());
                ui.label("In the window: Settings > Backups. Back up now saves a copy of all your data in the backups folder; Restore puts one back (it asks first, and backs up your current data before replacing it). Cashdays also makes a backup by itself before an account is removed.");
                ui.label("From the command line (Flatpak). Back up to your home folder, with today's date in the name:");
                ui.add(egui::Label::new(egui::RichText::new("cp ~/.var/app/io.github.Triqstr.Cashdays/data/cashdays/finance_config.json ~/cashdays-backup-$(date +%F).json").monospace()));
                ui.label("Restore: quit Cashdays first (closing the window only hides it in the tray), then copy the backup over the data file. Use your backup's real file name:");
                ui.add(egui::Label::new(egui::RichText::new("flatpak kill io.github.Triqstr.Cashdays").monospace()));
                ui.add(egui::Label::new(egui::RichText::new("cp ~/cashdays-backup-2026-12-14.json ~/.var/app/io.github.Triqstr.Cashdays/data/cashdays/finance_config.json").monospace()));
                ui.label("Without Flatpak the data file is ~/.local/share/cashdays/finance_config.json, and you quit Cashdays with: pkill -f finance_cal");
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Lowest-balance file for your phone").strong());
                ui.label("Cashdays writes lowest_balance.txt to the \"export\" folder next to your config file when it starts, after every save, when you open or close the window, once an hour while it runs (also in the tray), and right after midnight. It lists the lowest end-of-day balance of the account named Main for the rest of this month and for next month. Point Syncthing at that export folder only. In the Flatpak it is ~/.var/app/io.github.Triqstr.Cashdays/data/cashdays/export/. The file updates only while Cashdays runs on your computer; its \"Updated\" line shows the date and time it was last written.");
                ui.add_space(4.0);
                ui.collapsing("Syncing to your phone with Syncthing", |ui| {
                    let step = |ui: &mut egui::Ui, title: &str| {
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(title).strong());
                    };
                    step(ui, "1. Install and start Syncthing on your computer");
                    ui.label("Run: sudo apt install syncthing, then: syncthing. Its control page opens in your browser at http://127.0.0.1:8384. To start it at every login: systemctl --user enable --now syncthing.service");

                    step(ui, "2. Make sure the export folder exists");
                    ui.label("Start Cashdays once. Then check that lowest_balance.txt is in ~/.var/app/io.github.Triqstr.Cashdays/data/cashdays/export/ (without Flatpak: ~/.local/share/cashdays/export/).");

                    step(ui, "3. Pair the two devices (skip if already paired)");
                    ui.label("On the computer's Syncthing page choose Actions > Show ID. On the phone, in Syncthing-Fork, open the Devices tab, tap +, then scan the QR code or type the ID in and save. Back on the computer, click Add Device on the banner that appears.");

                    step(ui, "4. Share the export folder from the computer");
                    ui.label("Click Add Folder. Label: Cashdays export. Folder Path: the export folder from step 2 (type it in, it is hidden). On the Sharing tab tick your phone. On the Advanced tab set Folder Type to Send Only. Save. Share only this folder, so your config file is not synced.");

                    step(ui, "5. Accept it on the phone");
                    ui.label("Tap the notification offering the folder in Syncthing-Fork. Choose where to save it, for example Documents/Cashdays, and allow the storage permission if asked. Set the phone's folder type to Receive Only.");

                    step(ui, "6. Open the file on the phone");
                    ui.label("Open lowest_balance.txt in the Files app or any text app. Its \"Updated\" line shows when Cashdays last wrote it (date and time).");

                    step(ui, "If it does not sync");
                    ui.label("Both devices need Syncthing running. On the same Wi-Fi it syncs within seconds, otherwise it uses relays and is slower. In Syncthing-Fork check the Run conditions, since it may only run while charging or on Wi-Fi, and check that Android battery saver is not pausing it. Make sure the computer shows as connected on the phone's Devices tab.");
                });
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Light and dark theme").strong());
                ui.label("Use Theme in Settings to choose Light or Dark. Light uses the soft blue-green Snowblind Sunset colors. Settings has a text color for each theme, so dark and light mode each keep their own.");
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Bill reminders and the system tray").strong());
                ui.label("From the day before a bill is due, a red line appears at the top of Cashdays and stays there until you click Dismiss (or mark the bill cleared on the Transactions tab). While it is showing, Cashdays also sends a desktop notification right away and then every hour. Dismissing the line stops the notifications. Reminders cover all withdrawals: fixed, yearly, quarterly, semiannual and biweekly payments and One-Off withdrawals. Deposits and transfers never remind. Only bills from the day this feature first ran onward are included.");
                ui.add_space(4.0);
                ui.label(egui::RichText::new("When several bills are waiting").strong());
                ui.label("• The red line names the 3 oldest bills, then says \"+N more\". A newer bill can be counted in \"+N more\" without its name showing; click Transactions on the line to see them all.");
                ui.label("• A bill that joins the line while others are already showing does not get its own notification. It is included in the next hourly one.");
                ui.label("• Dismiss clears every bill on the line at once. To remove just one, mark it cleared on the Transactions tab.");
                ui.label("• A bill you never dismiss or clear leaves the line by itself 30 days after its due date.");
                ui.label("• If you change the name or amount of a bill you already dismissed, Cashdays treats it as a different bill and its reminder comes back.");
                ui.add_space(4.0);
                ui.label("Cashdays must be running to remind you. Closing the window hides it in the system tray when your desktop has a tray; right-click the tray icon for Show or Quit. Without a tray, closing the window quits as before.");
                ui.label("To have Cashdays running every day without thinking about it, tick Start Cashdays when the computer starts in Settings. It then starts in the tray each time you log in.");
                ui.collapsing("Which desktops are supported?", |ui| {
                    ui.label("Notifications work on any desktop that has a notification service, which is nearly all of them: XFCE, KDE Plasma, GNOME, Cinnamon, MATE, LXQt, LXDE, Budgie, Pantheon, Deepin, and window managers that run a notification daemon such as dunst, mako or xfce4-notifyd.");
                    ui.label("The tray icon needs a tray that supports the StatusNotifierItem standard. KDE Plasma, Cinnamon, MATE, LXQt, Budgie and Deepin have it built in. XFCE needs the \"Status Tray Plugin\" (or Notification Area) on a panel. GNOME needs the \"AppIndicator and KStatusNotifierItem Support\" extension. Window managers need a bar with a tray, such as waybar, polybar or tint2.");
                    ui.label("Hiding the window: on X11 sessions the window disappears completely. On Wayland sessions apps cannot hide themselves, so closing minimizes the window instead. With no tray at all, closing quits and no reminders are sent until you start Cashdays again.");
                    ui.label("Flatpak: the notification works through the standard portal. For the tray icon the Flatpak manifest needs: --talk-name=org.kde.StatusNotifierWatcher");
                });
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Yearly cleanup of One-Offs").strong());
                ui.label("Daily Balances start from each account's starting balance on the Anchor Date and add everything after it, including One-Offs. Deleting a One-Off dated after the anchor changes your balances.");
                ui.label("To tidy up once a year: 1) set each account's starting balance to your real bank balance, 2) in Settings, move the Anchor Date to that same date, 3) click \"Clear One-Off Entries Before Anchor Date\" at the bottom of Agenda. It removes only entries dated before the anchor, which no longer affect anything. Upcoming entries are kept.");
                ui.label("Do steps 1 and 2 first. Clearing old One-Offs before re-basing will throw your balances off by their total.");
                ui.label("\"Delete All Transactions\" removes every one-off and every transfer, including upcoming ones. It keeps your accounts, Social Security and all income and payment rules, shows each balance before and after, and makes a backup first. Do steps 1 and 2 first here too.");
            });

            // ─── Danger zone ──────────────────────────────────────────
            ui.add_space(16.0);
            ui.separator();
            ui.add_space(6.0);
            let n_oneoffs = self.cfg.one_off_items.len();
            let anchor_opt = self
                .cfg
                .anchor_date
                .as_deref()
                .and_then(|s| CivilDate::parse_ymd(s).ok());
            let n_past = match anchor_opt {
                Some(a) => self
                    .cfg
                    .one_off_items
                    .iter()
                    .filter(|i| CivilDate::parse_ymd(&i.date).map_or(false, |d| d < a))
                    .count(),
                None => 0,
            };
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        n_past > 0,
                        egui::Button::new("Clear One-Off Entries Before Anchor Date"),
                    )
                    .on_hover_text(
                        "Removes only one-off entries dated before the anchor date. They no \
                         longer affect any balance. Entries on or after the anchor date are kept.",
                    )
                    .clicked()
                {
                    self.confirm_clear_past_oneoffs = true;
                }
                match anchor_opt {
                    Some(a) => ui.label(format!("({n_past} dated before {})", a.fmt_ymd())),
                    None => ui.label("(set an Anchor Date first)"),
                };
            });
            ui.add_space(4.0);
            let n_transfers = self.cfg.transfers.len();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        n_oneoffs + n_transfers > 0,
                        egui::Button::new(
                            egui::RichText::new("Delete All Transactions").color(pal::red()),
                        ),
                    )
                    .on_hover_text(
                        "Deletes every one-off and every transfer. Accounts and all repeating \
                         income and payment rules are kept.",
                    )
                    .clicked()
                {
                    self.confirm_delete_transactions = true;
                }
                ui.label(format!(
                    "({}, {})",
                    count_of(n_oneoffs, "one-off"),
                    count_of(n_transfers, "transfer")
                ));
            });
            ui.add_space(8.0);
        });

        if let Some(id) = self.confirm_unlock_balance.clone() {
            let name = account_name(&self.cfg, &id).to_string();
            let mut yes = false;
            let mut no = ui.input(|i| i.key_pressed(egui::Key::Escape));
            egui::Window::new("Change starting balance?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui.ctx(), |ui| {
                    ui.label(egui::RichText::new(format!("Change the starting balance of {name}?")).strong());
                    ui.label(
                        "Every balance on Daily Balances is counted from this amount on the Anchor \
                         Date, so changing it changes them all. Usually you change it together with \
                         the Anchor Date (Settings > Daily Balances), for example once a year.",
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Change it").clicked() {
                            yes = true;
                        }
                        if ui.button("Cancel").clicked() {
                            no = true;
                        }
                    });
                });
            if yes {
                self.unlocked_balance = Some(id);
                self.confirm_unlock_balance = None;
            } else if no {
                self.confirm_unlock_balance = None;
            }
        }

        if self.confirm_clear_past_oneoffs {
            let anchor_opt = self
                .cfg
                .anchor_date
                .as_deref()
                .and_then(|s| CivilDate::parse_ymd(s).ok());
            let mut close = false;
            let mut wipe = false;
            match anchor_opt {
                None => close = true,
                Some(a) => {
                    let n = self
                        .cfg
                        .one_off_items
                        .iter()
                        .filter(|i| CivilDate::parse_ymd(&i.date).map_or(false, |d| d < a))
                        .count();
                    egui::Window::new("Clear old one-off entries?")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ui.ctx(), |ui| {
                            ui.colored_label(
                                pal::red(),
                                format!(
                                    "⚠ This will permanently delete {n} one-off entries dated \
                                     before {}. This cannot be undone.",
                                    a.fmt_ymd()
                                ),
                            );
                            ui.label(
                                "Safe only if your starting balances are already true as of the \
                                 anchor date. Entries on or after the anchor date are kept.",
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .button(
                                        egui::RichText::new("Yes, delete them")
                                            .color(pal::red()),
                                    )
                                    .clicked()
                                {
                                    wipe = true;
                                }
                                if ui.button("Cancel").clicked() {
                                    close = true;
                                }
                            });
                        });
                    if wipe {
                        let before = self.cfg.one_off_items.len();
                        self.cfg
                            .one_off_items
                            .retain(|i| !CivilDate::parse_ymd(&i.date).map_or(false, |d| d < a));
                        let removed = before - self.cfg.one_off_items.len();
                        // Drop the matching "cleared" check marks (keys start with the date).
                        self.cfg.cleared_transactions.retain(|k| {
                            let is_oneoff = k.contains("|[One-Off Deposit] ")
                                || k.contains("|[One-Off Withdrawal] ");
                            let old = k
                                .split('|')
                                .next()
                                .and_then(|d| CivilDate::parse_ymd(d).ok())
                                .map_or(false, |d| d < a);
                            !(is_oneoff && old)
                        });
                        crate::rules::prune_cleared_early(&mut self.cfg);
                        self.status_msg = format!(
                            "Deleted {removed} one-off entries dated before {}",
                            a.fmt_ymd()
                        );
                        self.save_config();
                        close = true;
                    }
                }
            }
            if close {
                self.confirm_clear_past_oneoffs = false;
            }
        }

        if self.confirm_delete_transactions {
            self.draw_delete_transactions_dialog(ui.ctx());
        }
    }

    /// Each account's balance at the end of today, in the order of `cfg.accounts`, or None when
    /// a bad date keeps the balances from being worked out.
    fn balances_today(&self, cfg: &FinanceConfig) -> Option<Vec<Cents>> {
        let start = self.anchor_start();
        let days = (self.today.to_days() - start.to_days()) as i64;
        if days < 0 {
            return Some(cfg.accounts.iter().map(|a| a.starting_balance).collect());
        }
        project_total_balances(cfg, self.today, start, days)
            .ok()?
            .pop()
            .map(|row| row.account_balances)
    }

    /// Asks before "Delete All Transactions", showing what it does to each balance.
    fn draw_delete_transactions_dialog(&mut self, ctx: &egui::Context) {
        let mut after_cfg = self.cfg.clone();
        let (oneoffs, transfers) = crate::rules::delete_all_transactions(&mut after_cfg);
        let before = self.balances_today(&self.cfg);
        let after = self.balances_today(&after_cfg);
        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut wipe = false;
        egui::Window::new("Delete all transactions?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.colored_label(
                    pal::red(),
                    format!(
                        "⚠ This deletes {} (deposits and withdrawals) and {}, past and upcoming.",
                        count_of(oneoffs, "one-off"),
                        count_of(transfers, "transfer")
                    ),
                );
                ui.label(
                    "Kept: your accounts, Social Security, and every income and payment rule, \
                     with their cleared marks.",
                );
                ui.add_space(8.0);
                if let (Some(before), Some(after)) = (&before, &after) {
                    egui::Grid::new("delete_transactions_balances")
                        .num_columns(3)
                        .spacing([24.0, 4.0])
                        .show(ui, |ui| {
                            ui.strong("Balance today");
                            ui.strong("Now");
                            ui.strong("After deleting");
                            ui.end_row();
                            for (i, acc) in self.cfg.accounts.iter().enumerate() {
                                ui.label(&acc.name);
                                ui.label(fmt_dollars(before[i]));
                                let text = egui::RichText::new(fmt_dollars(after[i]));
                                ui.label(if after[i] != before[i] {
                                    text.color(pal::red()).strong()
                                } else {
                                    text
                                });
                                ui.end_row();
                            }
                        });
                    if before != after {
                        ui.add_space(4.0);
                        ui.label(
                            "Balances change because everything since the Anchor Date counts. To \
                             keep them right, see Quick References > Yearly cleanup first.",
                        );
                    }
                } else {
                    ui.label("A rule has a bad date, so the balances can't be shown here.");
                }
                ui.add_space(4.0);
                ui.label("A backup of your data is kept first (Settings > Backups).");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .button(egui::RichText::new("Yes, delete them all").color(pal::red()))
                        .clicked()
                    {
                        wipe = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        if wipe {
            self.delete_all_transactions();
            close = true;
        }
        if close {
            self.confirm_delete_transactions = false;
        }
    }

    /// Backs up, then deletes every one-off and transfer. Nothing is deleted when the data
    /// can't be saved or backed up.
    fn delete_all_transactions(&mut self) {
        // Write what is on screen first, so the backup has it.
        self.save_config();
        if self.needs_save || self.external_change || self.file_problem.is_some() {
            self.status_msg = format!("Nothing was deleted. {}", self.status_msg);
            return;
        }
        let backup = match crate::backup::create_backup(
            &self.config_path,
            &crate::backup::now_stamp(),
            Some("before-delete-all"),
        ) {
            Ok(p) => p,
            Err(e) => {
                self.status_msg = format!("Nothing was deleted, because the backup failed. {e}");
                return;
            }
        };
        self.backups = None;
        let (oneoffs, transfers) = crate::rules::delete_all_transactions(&mut self.cfg);
        self.save_config();
        if !self.needs_save {
            let name = backup.file_name().unwrap_or_default().to_string_lossy().to_string();
            self.status_msg = format!(
                "Deleted {} and {}. Backup: {name}",
                count_of(oneoffs, "one-off"),
                count_of(transfers, "transfer")
            );
            self.done_msg = Some(self.status_msg.clone());
        }
    }

    /// "Deposit" or "Withdrawal" for a one-off already in the list. This is the only thing that
    /// decides which way its money goes; the amount box beside it can't change that.
    fn oneoff_kind_dropdown(ui: &mut egui::Ui, idx: usize, amount: &mut Cents) {
        let mut withdrawal = *amount < 0;
        egui::ComboBox::from_id_salt(("oneoff_kind", idx))
            .selected_text(if withdrawal { "Withdrawal" } else { "Deposit" })
            .show_boxed(ui, |ui| {
                ui.selectable_value(&mut withdrawal, false, "Deposit");
                ui.selectable_value(&mut withdrawal, true, "Withdrawal");
            });
        if withdrawal != (*amount < 0) {
            // The direction is stored as the sign, and zero has none, so a zero amount becomes
            // one cent when it is made a withdrawal.
            *amount = if withdrawal { -amount.abs().max(1) } else { amount.abs() };
        }
    }

    /// Amount box for a one-off already in the list. It shows and takes the plain amount, and
    /// keeps the item a deposit or a withdrawal whatever is typed, with or without a minus sign.
    fn oneoff_amount_box(ui: &mut egui::Ui, amount: &mut Cents) {
        let mut plain = amount.abs();
        let changed = ui
            .add_boxed(
                egui::DragValue::new(&mut plain)
                    .speed(500.0)
                    // Never down to zero: typing "0.50" passes through 0, which has no sign.
                    .range(1..=Cents::MAX)
                    .clamp_existing_to_range(false)
                    .custom_formatter(drag_fmt)
                    .custom_parser(|text| drag_parse(text).map(f64::abs)),
            )
            .on_hover_text("Just the amount. Deposit or Withdrawal decides the direction.")
            .changed();
        if changed {
            *amount = if *amount < 0 { -plain } else { plain };
        }
    }

    /// "Split", or "Split (2)" for a one-off with two parts. Opens and closes the parts below it,
    /// one one-off at a time. Red text beside it when the parts come to more than the total.
    fn split_button(ui: &mut egui::Ui, idx: usize, item: &mut OneOffItem, open: &mut Option<usize>) {
        let is_open = *open == Some(idx);
        if !is_open && item.parts.iter().any(SplitPart::is_blank) {
            // Left over from an empty line that was never filled in.
            item.parts.retain(|p| !p.is_blank());
        }
        let n = item.parts.iter().filter(|p| !p.is_blank()).count();
        let text = if n == 0 { "Split".to_string() } else { format!("Split ({n})") };
        let button = ui
            .add(egui::Button::new(text).selected(is_open))
            .on_hover_text("Say what this was for, when it covers several things. It stays one payment.");
        if button.clicked() {
            *open = (!is_open).then_some(idx);
            if !is_open && item.parts.is_empty() {
                item.parts.push(SplitPart::default());
            }
        }
        let left = not_split(item.amount, &item.parts);
        if left < 0 && !is_open {
            ui.colored_label(pal::red(), format!("Parts are {} too much", fmt_dollars(left.abs())));
        }
    }

    /// The parts of one one-off, and what is left of its amount.
    fn split_editor(ui: &mut egui::Ui, item: &mut OneOffItem) {
        ui.indent("split_parts", |ui| {
            let mut remove = None;
            for (i, part) in item.parts.iter_mut().enumerate() {
                ui.push_id(i, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Part:");
                        ui.add_boxed(
                            egui::TextEdit::singleline(&mut part.name)
                                .hint_text("Groceries, Household...")
                                .desired_width(200.0),
                        );
                        ui.add_boxed(
                            egui::DragValue::new(&mut part.amount)
                                .speed(100.0)
                                .range(0..=Cents::MAX)
                                .custom_formatter(drag_fmt)
                                .custom_parser(|text| drag_parse(text).map(f64::abs)),
                        );
                        if ui.button("x").on_hover_text("Take this part out").clicked() {
                            remove = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = remove {
                item.parts.remove(i);
            }
            ui.horizontal(|ui| {
                if ui.button("+ Part").clicked() {
                    item.parts.push(SplitPart::default());
                }
                let total = fmt_dollars(item.amount.abs());
                match not_split(item.amount, &item.parts) {
                    0 => ui.label(format!("All of {total} is split")),
                    left if left > 0 => ui.label(format!("Not split: {} of {total}", fmt_dollars(left))),
                    over => ui.colored_label(
                        pal::red(),
                        format!("Parts are {} more than {total}", fmt_dollars(over.abs())),
                    ),
                };
            });
        });
    }

    /// Shared account dropdown helper (mutates account_id in place, flips needs_save).
    fn account_dropdown(
        ui: &mut egui::Ui,
        id: impl std::hash::Hash,
        accounts: &[(String, String)],
        account_id: &mut String,
        needs_save: &mut bool,
    ) {
        let name = accounts
            .iter()
            .find(|(a, _)| a == account_id)
            .map(|(_, n)| n.as_str())
            .unwrap_or("?");
        let mut changed = false;
        egui::ComboBox::from_id_salt(id)
            .width(120.0)
            .selected_text(name)
            .show_boxed(ui, |ui| {
                for (aid, aname) in accounts {
                    if ui.selectable_value(account_id, aid.clone(), aname).changed() {
                        changed = true;
                    }
                }
            });
        if changed {
            *needs_save = true;
        }
    }

    /// Red note beside a date box whose text is not a valid YYYY-MM-DD date.
    fn date_note(ui: &mut egui::Ui, text: &str, required: bool) {
        let t = text.trim();
        if t.is_empty() && !required {
            return;
        }
        if CivilDate::parse_ymd(t).is_err() {
            ui.colored_label(pal::red(), "✖ invalid date (use YYYY-MM-DD)");
        }
    }

    /// Shared From/To row helper.
    fn from_to_row(
        ui: &mut egui::Ui,
        from: &mut Option<String>,
        to: &mut Option<String>,
        needs_save: &mut bool,
    ) {
        ui.horizontal(|ui| {
            ui.label("  From:");
            let mut fs = from.clone().unwrap_or_default();
            if ui.text_boxed(&mut fs).changed() {
                *from = if fs.trim().is_empty() {
                    None
                } else {
                    Some(fs.clone())
                };
                *needs_save = true;
            }
            Self::date_note(ui, &fs, false);
            ui.label("To:");
            let mut ts = to.clone().unwrap_or_default();
            if ui.text_boxed(&mut ts).changed() {
                *to = if ts.trim().is_empty() {
                    None
                } else {
                    Some(ts.clone())
                };
                *needs_save = true;
            }
            Self::date_note(ui, &ts, false);
        });
    }

    /// A file with no rules at all. (`Default` is the starter file, which has sample bills.)
    fn empty_config() -> FinanceConfig {
        FinanceConfig {
            monthly_incomes: Vec::new(),
            fixed_payments: Vec::new(),
            yearly_payments: Vec::new(),
            biweekly_incomes: Vec::new(),
            ..Default::default()
        }
    }

    /// The dates on which a bill is skipped, with a box to add one. `alone` is a file with only
    /// this bill, to see when it is due: a date it isn't due on is refused, because skipping it
    /// would do nothing.
    fn skips_row(
        ui: &mut egui::Ui,
        mut alone: FinanceConfig,
        account_id: &str,
        today: CivilDate,
        skip_dates: &mut Vec<String>,
        needs_save: &mut bool,
        status_msg: &mut String,
    ) {
        ui.horizontal(|ui| {
            ui.label("  Skips:");
            if skip_dates.is_empty() {
                ui.label("(none)");
            }
            let mut remove: Option<usize> = None;
            for (i, date) in skip_dates.iter().enumerate() {
                ui.push_id(("skip", i), |ui| {
                    ui.label(date);
                    if ui.small_button("x").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                skip_dates.remove(i);
                *needs_save = true;
            }
            let id = ui.make_persistent_id("new_skip");
            let mut buf = ui.memory(|m| m.data.get_temp::<String>(id).unwrap_or_default());
            ui.add_boxed(
                egui::TextEdit::singleline(&mut buf)
                    .desired_width(80.0)
                    .hint_text("YYYY-MM-DD"),
            );
            let msg_id = id.with("problem");
            let mut problem =
                ui.memory(|m| m.data.get_temp::<String>(msg_id).unwrap_or_default());
            if ui.small_button("+ Skip").clicked() {
                alone.fixed_payments.iter_mut().for_each(|r| r.skip_dates.clear());
                alone.yearly_payments.iter_mut().for_each(|r| r.skip_dates.clear());
                alone.semiannual_payments.iter_mut().for_each(|r| r.skip_dates.clear());
                alone.quarterly_payments.iter_mut().for_each(|r| r.skip_dates.clear());
                alone.biweekly_payments.iter_mut().for_each(|r| r.skip_dates.clear());
                let due = |d: CivilDate| {
                    items_for_account(&alone, account_id, d).is_ok_and(|i| !i.is_empty())
                };
                // A short year, like 27-01-01, means 2027.
                let typed = CivilDate::parse_ymd(buf.trim()).and_then(|d| {
                    let year = if (0..100).contains(&d.year) { d.year + 2000 } else { d.year };
                    CivilDate::new(year, d.month, d.day)
                });
                problem = match typed {
                    Ok(d) if due(d) => {
                        let date = d.fmt_ymd();
                        if !skip_dates.contains(&date) {
                            skip_dates.push(date);
                            *needs_save = true;
                        }
                        buf.clear();
                        String::new()
                    }
                    typed => {
                        let next: Vec<String> = (0..=1100)
                            .map(|n| today.add_days(n))
                            .filter(|d| due(*d))
                            .take(2)
                            .map(|d| d.fmt_ymd())
                            .collect();
                        let mut text = match typed {
                            Ok(d) => format!("Not due on {}.", d.fmt_ymd()),
                            Err(_) => "Type the date as YYYY-MM-DD.".to_string(),
                        };
                        if !next.is_empty() {
                            text += &format!(" Next due: {}", next.join(", "));
                        }
                        *status_msg = text.clone();
                        text
                    }
                };
            }
            if !problem.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &problem);
            }
            ui.memory_mut(|m| {
                m.data.insert_temp(id, buf);
                m.data.insert_temp(msg_id, problem);
            });
        });
    }

    /// Confirmation window for the Remove button on the Accounts list. The user picks what
    /// happens to the account's rules: move them to another account, or delete them.
    /// Asks what to do before an account is removed. Nothing is chosen for you: when rules or
    /// one-off items use the account, "Remove account" stays greyed out until you pick
    /// "Move them to ..." or "Delete them". The dialog blocks the rest of the window; Cancel,
    /// Escape or a click outside it leaves everything as it was.
    fn draw_remove_account_dialog(&mut self, ctx: &egui::Context) {
        let Some(id) = self.pending_remove_account.clone() else {
            return;
        };
        let Some(name) = self
            .cfg
            .accounts
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.name.clone())
        else {
            self.pending_remove_account = None;
            return;
        };
        let others: Vec<(String, String)> = self
            .cfg
            .accounts
            .iter()
            .filter(|a| a.id != id)
            .map(|a| (a.id.clone(), a.name.clone()))
            .collect();
        if others.is_empty() {
            self.pending_remove_account = None;
            return;
        }
        // Forget a choice that is no longer possible (for example if that account went away).
        if let Some(t) = &self.remove_move_to {
            if !others.iter().any(|(oid, _)| oid == t) {
                self.remove_move_to = None;
                self.remove_choice_made = false;
            }
        }
        let (rule_names, transfer_names) = crate::rules::account_item_names(&self.cfg, &id);
        let rules = rule_names.len();
        let transfers = transfer_names.len();
        let chosen = rules == 0 || self.remove_choice_made;
        let mut confirm = false;
        let mut cancel = false;
        const SHOW_AT_MOST: usize = 8;
        let list = |ui: &mut egui::Ui, names: &[String]| {
            for n in names.iter().take(SHOW_AT_MOST) {
                ui.label(format!("  • {n}"));
            }
            if names.len() > SHOW_AT_MOST {
                ui.label(format!("  … and {} more", names.len() - SHOW_AT_MOST));
            }
        };
        let modal = egui::Modal::new(egui::Id::new("remove_account_dialog")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.heading("Remove account?");
            ui.add_space(4.0);
            ui.label(format!("Remove the account \"{name}\"?"));
            ui.add_space(4.0);
            if rules == 0 {
                ui.label("No rules or one-off items use this account.");
            } else {
                ui.label(format!(
                    "{rules} rule(s) and one-off item(s) use this account:"
                ));
                list(ui, &rule_names);
                ui.add_space(4.0);
                ui.label(egui::RichText::new("What should happen to them?").strong());
                for (oid, oname) in &others {
                    if ui
                        .radio(
                            self.remove_choice_made && self.remove_move_to.as_deref() == Some(oid),
                            format!("Move them to {oname}"),
                        )
                        .clicked()
                    {
                        self.remove_move_to = Some(oid.clone());
                        self.remove_choice_made = true;
                    }
                }
                if ui
                    .radio(
                        self.remove_choice_made && self.remove_move_to.is_none(),
                        "Delete them with the account",
                    )
                    .clicked()
                {
                    self.remove_move_to = None;
                    self.remove_choice_made = true;
                }
                if !self.remove_choice_made {
                    ui.colored_label(pal::warn(), "Pick one to continue.");
                } else if self.remove_move_to.is_none() {
                    ui.colored_label(
                        pal::red(),
                        format!("{rules} rule(s)/item(s) will be permanently deleted."),
                    );
                } else {
                    ui.label("The account they move to will show them in its forecast.");
                }
            }
            ui.add_space(4.0);
            if transfers == 0 {
                ui.label("No transfers involve this account.");
            } else {
                ui.label(format!(
                    "{transfers} transfer(s) involving this account will be deleted:"
                ));
                list(ui, &transfer_names);
            }
            ui.add_space(4.0);
            ui.label(
                "The change is saved right away. A backup of your data is kept first \
                 (Settings > Backups).",
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(chosen, egui::Button::new("Remove account"))
                    .clicked()
                {
                    confirm = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if modal.should_close() {
            cancel = true;
        }
        if confirm && chosen {
            self.pending_remove_account = None;
            let backup = format!("{}.bak-before-account-removal", self.config_path);
            let _ = std::fs::copy(&self.config_path, backup);
            let _ = crate::backup::create_backup(
                &self.config_path,
                &crate::backup::now_stamp(),
                Some("before-account-removal"),
            );
            self.backups = None;
            let target = if rules == 0 { None } else { self.remove_move_to.clone() };
            self.remove_account(&id, target.as_deref());
        } else if cancel {
            self.pending_remove_account = None;
        }
    }

    fn remove_account(&mut self, acc_id: &str, move_to: Option<&str>) {
        let moved_name = move_to.and_then(|id| {
            self.cfg
                .accounts
                .iter()
                .find(|a| a.id == id)
                .map(|a| a.name.clone())
        });
        let report = match crate::rules::remove_account(&mut self.cfg, acc_id, move_to) {
            Ok(r) => r,
            Err(e) => {
                self.status_msg = e;
                return;
            }
        };
        let fallback = self.cfg.accounts[0].id.clone();
        if self.add_to_account_id == acc_id {
            self.add_to_account_id = fallback;
        }
        if self.balance_filter_account_id.as_deref() == Some(acc_id) {
            self.balance_filter_account_id = None;
        }
        if self.transaction_filter_account_id.as_deref() == Some(acc_id) {
            self.transaction_filter_account_id = None;
        }
        self.status_msg = match moved_name {
            Some(n) => format!(
                "Removed account; moved {} rules to '{n}'",
                report.rules_affected
            ),
            None => format!(
                "Removed account; deleted {} rules with it",
                report.rules_affected
            ),
        };
        self.save_config();
    }
}

impl eframe::App for FinanceGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        use std::sync::atomic::Ordering;
        self.apply_font_scale(ctx);

        // Keep the date current while the app stays open for days, and wake up periodically.
        if !self.today_fixed {
            let now = crate::calendar::local_today_date();
            if now != self.today {
                self.set_today(now);
                // New day: the phone file's months and "Updated" date move with it.
                self.refresh_phone_file();
            }
        }
        // Often enough that a change from the phone shows up soon.
        ctx.request_repaint_after(std::time::Duration::from_secs(5));

        // Tray: show / quit requests, and closing the window hides it while a tray icon exists.
        let now = std::time::Instant::now();
        if self.tray.show_requested.swap(false, Ordering::SeqCst) {
            self.window_shown(ctx, now);
            // Opening the window from the tray counts as opening Cashdays.
            self.refresh_phone_file();
        }
        if self.tray.quit_requested.load(Ordering::SeqCst) {
            if self.needs_save {
                self.save_config();
            }
            self.refresh_phone_file();
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.finish_window_restore(ctx, now);
        self.track_window_place(ctx);
        // Closing the window (to the tray or for real) saves anything not saved yet, and
        // refreshes the phone file.
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.needs_save {
                self.save_config();
            }
            self.refresh_phone_file();
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_close
            && self.tray.online.load(Ordering::SeqCst)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }
        // Started at login (--autostart): go to the tray once its icon is up. The tray may
        // start a few seconds after Cashdays, so keep checking for a while.
        if let Some(plan) = self.start_in_tray {
            let online = self.tray.online.load(Ordering::SeqCst);
            match plan.step(std::time::Instant::now(), online) {
                StartInTrayStep::Hide => {
                    self.start_in_tray = None;
                    self.hide_to_tray(ctx);
                }
                // No tray: keep the window, since closing it would quit.
                StartInTrayStep::GiveUp => self.start_in_tray = None,
                StartInTrayStep::Wait => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
            }
        }
        self.poll_external_change();
        // Never in the middle of a click or a drag: the row under the mouse could change.
        if !ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            self.load_outside_change(ctx.wants_keyboard_input());
        }
        let due_bills = crate::reminders::due_bills(&self.cfg, self.today);

        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            self.draw_top_bar(ui);
        });
        // Row two: Donate link + icon
        egui::TopBottomPanel::top("donate_bar").show(ctx, |ui| {
            self.draw_donate_bar(ui);
        });
        // The data file was changed outside this window, which has edits of its own: shown on
        // every tab until the user chooses.
        if self.external_change && self.has_unsaved_edits() {
            egui::TopBottomPanel::top("conflict_bar").show(ctx, |ui| {
                self.draw_conflict_bar(ui);
            });
        }
        // The data file is from a newer Cashdays: saving is off until that is sorted out.
        if self.file_problem.is_some() {
            egui::TopBottomPanel::top("newer_file_bar").show(ctx, |ui| {
                self.draw_newer_file_bar(ui);
            });
        }
        // Rules with an invalid date: shown until they are fixed. Never hidden by a dismiss.
        let warnings = config_warnings(&self.cfg);
        if !warnings.is_empty() {
            egui::TopBottomPanel::top("rule_problem_bar").show(ctx, |ui| {
                self.draw_warning_bar(ui, &warnings);
            });
        }
        // Row below the donate bar: new-year reminder, shown on every tab until dismissed.
        if self.cfg.bill_banner_enabled && !due_bills.is_empty() {
            egui::TopBottomPanel::top("bill_reminder_bar").show(ctx, |ui| {
                self.draw_bill_bar(ui, &due_bills);
            });
        }
        if self.new_year_reminder_due() {
            egui::TopBottomPanel::top("reminder_bar").show(ctx, |ui| {
                self.draw_reminder_bar(ui);
            });
        }
        self.draw_remove_account_dialog(ctx);
        self.draw_restore_dialog(ctx);
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.label(&self.status_msg);
        });
        egui::CentralPanel::default().show(ctx, |ui| self.draw_tab(ui));

        if self.needs_save && !ctx.input(|i| i.pointer.any_down()) {
            let done = self.done_msg.take();
            self.save_config();
            if let (Some(msg), false) = (done, self.needs_save) {
                self.status_msg = msg;
            }
        }
    }
}

/// The Cashdays icon (cashdays.png) for the window: the title bar's corner button, the
/// taskbar and Alt+Tab. Without it the window manager draws a blank placeholder there.
fn window_icon() -> Option<std::sync::Arc<egui::IconData>> {
    eframe::icon_data::from_png_bytes(include_bytes!("../cashdays.png"))
        .ok()
        .map(std::sync::Arc::new)
}

/// Size, icon and app id shared by the main window and the start-up error window.
/// The app id matches the .desktop file the Flatpak installs: Wayland desktops find the
/// window's icon through it, because Wayland ignores an icon set by the app itself.
fn window_setup(size: [f32; 2]) -> egui::ViewportBuilder {
    let setup = egui::ViewportBuilder::default()
        .with_inner_size(size)
        .with_app_id(crate::autostart::APP_ID);
    match window_icon() {
        Some(icon) => setup.with_icon(icon),
        None => setup,
    }
}

pub fn run_gui(
    config_path: String,
    cfg: FinanceConfig,
    today: CivilDate,
    today_fixed: bool,
    start_in_tray: bool,
    instance: Option<InstanceGuard>,
) -> Result<(), String> {
    crate::desktop_reminders::spawn_notifier(config_path.clone(), if today_fixed { Some(today) } else { None });
    // Answers Cashdays started again later (see single_instance.rs). `instance` itself
    // stays here until the window closes; dropping it then removes the socket file.
    #[cfg(unix)]
    let server = instance.as_ref().and_then(|g| g.server().ok());
    let options = eframe::NativeOptions {
        viewport: window_setup(WINDOW_SIZE),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Cashdays",
        options,
        Box::new(move |cc| {
            // Needed so egui::Image can load the embedded PNG.
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let mut app = FinanceGuiApp::new(config_path, cfg, today);
            app.today_fixed = today_fixed;
            if start_in_tray {
                app.start_in_tray = Some(StartInTray::new(std::time::Instant::now()));
            }
            crate::desktop_reminders::spawn_tray(cc.egui_ctx.clone(), app.tray.clone());
            #[cfg(unix)]
            if let Some(server) = server {
                let ctx = cc.egui_ctx.clone();
                let shared = app.tray.clone();
                server.serve(move |request| {
                    // Started from the menu: bring the window up. Started at login while
                    // already running: leave the window as it is.
                    if request == finance_cal::single_instance::Request::Show {
                        crate::desktop_reminders::show_window(&ctx, &shared);
                    }
                });
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| format!("GUI error: {e}"));
    drop(instance);
    result
}

/// What `main` passes in when this Cashdays is the only one running (see single_instance.rs).
#[cfg(unix)]
pub type InstanceGuard = finance_cal::single_instance::Guard;
#[cfg(not(unix))]
pub type InstanceGuard = ();

/// A small window for start-up problems when there is no terminal to print to (started from
/// the desktop menu or Flatpak). It shows the message and, for a file from a newer version,
/// the file path and both version numbers. It starts no tray and no notifier.
pub fn show_startup_error(error: &ConfigError) {
    let message = error.to_string();
    let (path, found, supported) = match error {
        ConfigError::TooNew(n) => (
            Some(n.path.clone()),
            Some(n.file_version),
            Some(n.supported_version),
        ),
        ConfigError::Other(_) => (None, None, None),
    };
    let mut details = format!("Cashdays {}\n{message}", env!("CARGO_PKG_VERSION"));
    if let (Some(p), Some(f), Some(s)) = (&path, found, supported) {
        details.push_str(&format!(
            "\nFile: {p}\nVersion in file: {f}\nHighest version this Cashdays understands: {s}"
        ));
    }
    let options = eframe::NativeOptions {
        viewport: window_setup([580.0, 320.0]).with_title("Cashdays can't open your data"),
        ..Default::default()
    };
    let _ = eframe::run_simple_native("Cashdays", options, move |ctx, _frame| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Cashdays can't open your data file");
            ui.add_space(6.0);
            ui.label(&message);
            ui.add_space(8.0);
            if let (Some(p), Some(f), Some(s)) = (&path, found, supported) {
                ui.label("File:");
                ui.add(egui::Label::new(egui::RichText::new(p.as_str()).monospace()).wrap());
                ui.label(format!("Version in file: {f}"));
                ui.label(format!("Highest version this Cashdays understands: {s}"));
            }
            ui.add_space(8.0);
            ui.label("Nothing was changed. Your file is exactly as it was.");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Copy details").clicked() {
                    ctx.copy_text(details.clone());
                }
                if ui.button("Close").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    });
}

#[cfg(test)]
mod export_tests {
    use super::*;

    #[test]
    fn writes_lowest_balance_file_for_main() {
        let dir = std::env::temp_dir().join(format!("cashdays_export_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("finance_config.json").to_string_lossy().into_owned();
        let today = CivilDate::new(2026, 12, 7).unwrap();
        // Default config: Main starts at $1,200.00 on the anchor/today.
        let app = FinanceGuiApp::new(cfg_path, FinanceConfig::default(), today);
        app.export_lowest_balance().unwrap();
        let text = std::fs::read_to_string(dir.join("export/lowest_balance.txt")).unwrap();
        // Dec 10 bill ($145) brings it to $1,055 before the Dec 11 paycheck.
        assert!(text.contains("$1055.00 on 2026-12-10"), "{text}");
        // January 1 pension is the lowest point of next month.
        assert!(text.contains("$4780.00 on 2027-01-01"), "{text}");
        assert!(text.contains("BALANCE TODAY: $1200.00"), "{text}");
        assert!(text.contains("Updated: 2026-12-07"), "{text}");
        println!("{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Tests for v0.1.7: calendar day click, Daily Balances on Main, newest-first Agenda lists.
/// They draw the real screens with egui in memory (no window) and click like a person would.
#[cfg(test)]
mod v017_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static N: AtomicUsize = AtomicUsize::new(0);
    const W: f32 = 1400.0;
    const H: f32 = 4000.0;

    pub(super) fn today() -> CivilDate {
        CivilDate::new(2026, 12, 7).unwrap()
    }

    pub(super) fn make_app(cfg: FinanceConfig) -> FinanceGuiApp {
        let dir = std::env::temp_dir().join(format!(
            "cashdays_v017_{}_{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("finance_config.json").to_string_lossy().into_owned();
        FinanceGuiApp::new(path, cfg, today())
    }

    /// One frame of one tab. Returns every piece of text drawn and where (its rectangle).
    pub(super) fn frame(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        events: Vec<egui::Event>,
        draw: fn(&mut FinanceGuiApp, &mut egui::Ui),
    ) -> Vec<(String, egui::Rect)> {
        frame_w(ctx, app, events, draw, W)
    }

    /// Like `frame`, with a chosen window width.
    fn frame_w(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        events: Vec<egui::Event>,
        draw: fn(&mut FinanceGuiApp, &mut egui::Ui),
        width: f32,
    ) -> Vec<(String, egui::Rect)> {
        frame_wh(ctx, app, events, draw, width, H)
    }

    /// Like `frame`, with a chosen window width and height.
    pub(super) fn frame_wh(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        events: Vec<egui::Event>,
        draw: fn(&mut FinanceGuiApp, &mut egui::Ui),
        width: f32,
        height: f32,
    ) -> Vec<(String, egui::Rect)> {
        // About 60 frames a second, so a press and release count as a click.
        let t = ctx.input(|i| i.time) + 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))),
            time: Some(t),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
        });
        fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Text(t) => out.push((
                    t.galley.text().to_string(),
                    // galley.rect, not just its size: right-aligned text is placed to the
                    // left of `pos`.
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for c in &out.shapes {
            collect(&c.shape, &mut texts);
        }
        texts
    }

    pub(super) fn find(texts: &[(String, egui::Rect)], text: &str) -> egui::Rect {
        texts
            .iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("\"{text}\" was not drawn"))
            .1
    }

    /// Moves the mouse to `pos`, presses and releases the left button (three frames).
    pub(super) fn click(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        pos: egui::Pos2,
        draw: fn(&mut FinanceGuiApp, &mut egui::Ui),
    ) {
        click_w(ctx, app, pos, draw, W);
    }

    /// Like `click`, with a chosen window width.
    fn click_w(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        pos: egui::Pos2,
        draw: fn(&mut FinanceGuiApp, &mut egui::Ui),
        width: f32,
    ) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame_w(ctx, app, vec![egui::Event::PointerMoved(pos)], draw, width);
        frame_w(ctx, app, vec![button(true)], draw, width);
        frame_w(ctx, app, vec![button(false)], draw, width);
    }

    pub(super) fn quiet_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.style_mut(|s| s.animation_time = 0.0);
        ctx
    }

    #[test]
    fn daily_balances_starts_on_main() {
        let app = make_app(FinanceConfig::default());
        println!("Accounts: Main. Daily Balances shows: {:?}", app.balance_filter_account_id);
        assert_eq!(app.balance_filter_account_id.as_deref(), Some("main"));
    }

    #[test]
    fn daily_balances_starts_on_all_when_there_is_no_main() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts[0].name = "Checking".to_string();
        let app = make_app(cfg);
        println!("Accounts: Checking. Daily Balances shows: {:?} (None = All accounts)", app.balance_filter_account_id);
        assert_eq!(app.balance_filter_account_id, None);
    }

    #[test]
    fn journal_view_switches_daily_balances_to_all_accounts() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "savings".into(),
            name: "Savings".into(),
            starting_balance: 50_000,
        });
        cfg.one_off_items.push(OneOffItem {
            account_id: "savings".into(),
            name: "Dentist".into(),
            amount: -8_000,
            date: "2026-12-16".into(),
            parts: Vec::new(),
        });
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;

        // Journal off: Daily Balances starts on Main, so the Savings bill isn't listed there.
        let mut app = make_app(cfg.clone());
        assert_eq!(app.balance_filter_account_id.as_deref(), Some("main"));
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(!texts.iter().any(|(t, _)| t.contains("Dentist")));
        println!("Journal off: Daily Balances shows Main, Savings' Dentist bill not listed");

        // Tick Journal view: Daily Balances switches to All accounts and lists it.
        app.tab = Tab::Calendar;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Journal view").center(), draw);
        assert!(app.cfg.calendar_journal);
        assert_eq!(app.balance_filter_account_id, None);
        app.tab = Tab::Balances;
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(texts.iter().any(|(t, _)| t.contains("Dentist")));
        println!("Ticked Journal view: Daily Balances shows {:?} (None = All accounts), Dentist listed", app.balance_filter_account_id);

        // You can still pick Main by hand afterwards.
        app.balance_filter_account_id = Some("main".into());
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(!texts.iter().any(|(t, _)| t.contains("Dentist")));
        println!("Picked Main by hand afterwards: allowed");

        // Unticking the journal leaves Daily Balances alone.
        app.tab = Tab::Calendar;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Journal view").center(), draw);
        assert!(!app.cfg.calendar_journal);
        assert_eq!(app.balance_filter_account_id.as_deref(), Some("main"));
        println!("Unticked Journal view: Daily Balances stays as chosen");

        // Journal view isn't saved: after a restart it's off and Daily Balances is on Main.
        app.tab = Tab::Calendar;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Journal view").center(), draw);
        assert!(app.cfg.calendar_journal);
        app.save_config();
        let saved = std::fs::read_to_string(&app.config_path).unwrap();
        let back = crate::rules::parse_config_text(&saved, "p").unwrap().cfg;
        let restarted = make_app(back);
        println!(
            "Saved with Journal view ticked, then restarted: Journal view {}, Daily Balances shows {:?}",
            restarted.cfg.calendar_journal, restarted.balance_filter_account_id
        );
        assert!(!restarted.cfg.calendar_journal);
        assert_eq!(restarted.balance_filter_account_id.as_deref(), Some("main"));
        let _ = cfg;
    }

    #[test]
    fn clicking_a_calendar_day_lists_its_bills_and_deposits_on_transactions() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "savings".into(),
            name: "Savings".into(),
            starting_balance: 0,
        });
        // A planned deposit into another account on the same day as the Dec 10 utility bill.
        cfg.one_off_items.push(OneOffItem {
            account_id: "savings".into(),
            name: "Birthday money".into(),
            amount: 5_000,
            date: "2026-12-10".into(),
            parts: Vec::new(),
        });
        let mut app = make_app(cfg);
        app.tab = Tab::Calendar;
        // Settings that would hide rows; the calendar click must show everything anyway.
        app.transaction_filter_account_id = Some("main".into());
        app.tx_search = "phone".into();
        app.tx_hide_cleared = true;
        let bill_key = keyed_items_on_date_lenient(&app.cfg, CivilDate::new(2026, 12, 10).unwrap())
            .0
            .into_iter()
            .find(|(t, _)| t.item.delta < 0)
            .unwrap()
            .1;
        app.cfg.cleared_transactions.push(bill_key);

        let ctx = quiet_ctx();
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_calendar_tab);
        let day10 = find(&texts, "10*");
        click(&ctx, &mut app, day10.center(), FinanceGuiApp::draw_calendar_tab);

        println!("Clicked \"10*\" on the December 2026 calendar.");
        println!("Tab now: {}", if app.tab == Tab::Transactions { "Transactions" } else { "other" });
        println!("From {} To {}", app.tx_from_buf, app.tx_to_buf);
        assert!(app.tab == Tab::Transactions);
        assert_eq!(app.tx_from_buf, "2026-12-10");
        assert_eq!(app.tx_to_buf, "2026-12-10");
        assert_eq!(app.transaction_filter_account_id, None);
        assert!(app.tx_search.is_empty());
        assert!(!app.tx_hide_cleared);

        // The Transactions tab itself, as drawn after the click.
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_transactions_tab);
        let (rows, _) = app.transaction_rows(CivilDate::new(2026, 12, 10).unwrap(), 0);
        for (d, acct, _, label, delta, _, _) in &rows {
            println!("  row: {}  {:<8} {:<28} {:>9}", d.fmt_ymd(), acct, clean_label(label), fmt_signed(*delta));
        }
        assert_eq!(rows.len(), 2, "one bill and one deposit");
        assert!(rows.iter().any(|r| r.4 == -14_500 && r.1 == "Main"));
        assert!(rows.iter().any(|r| r.4 == 5_000 && r.1 == "Savings"));
        find(&texts, "Utilities / Internet");
        find(&texts, "Birthday money");
        find(&texts, "Showing 2026-12-10 from the Perpetual Calendar (all accounts).");

        // "Back to Calendar" returns to the calendar.
        let back = find(&texts, "Back to Calendar");
        click(&ctx, &mut app, back.center(), FinanceGuiApp::draw_transactions_tab);
        assert!(app.tab == Tab::Calendar);
        println!("Back to Calendar: OK");
    }

    #[test]
    fn clicking_an_empty_day_opens_an_empty_list() {
        let mut app = make_app(FinanceConfig::default());
        let ctx = quiet_ctx();
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_calendar_tab);
        click(&ctx, &mut app, find(&texts, "3").center(), FinanceGuiApp::draw_calendar_tab);
        assert!(app.tab == Tab::Transactions);
        assert_eq!(app.tx_from_buf, "2026-12-03");
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_transactions_tab);
        find(&texts, "No transactions to show in this range.");
        println!("Clicked Dec 3 (nothing scheduled): Transactions says \"No transactions to show in this range.\"");
    }

    #[test]
    fn hide_net_leaves_out_the_net_column_and_is_saved() {
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        for (view, filter, bal_header) in
            [("Main", Some("main".to_string()), "Balance"), ("All accounts", None, "Total")]
        {
            let mut app = make_app(FinanceConfig::default());
            app.balance_filter_account_id = filter;
            app.needs_save = false;
            let texts = frame(&ctx, &mut app, vec![], draw);
            assert!(has(&texts, "Net") && has(&texts, "-145.00"), "{view}: Net shown at first");
            let bal_x_before = find(&texts, bal_header).min.x;
            let total_x_before = find(&texts, "$1055.00").min.x;

            click(&ctx, &mut app, find(&texts, "Hide Net").center(), draw);
            let texts = frame(&ctx, &mut app, vec![], draw);
            assert!(app.cfg.hide_net_column && app.needs_save);
            assert!(!has(&texts, "Net"), "{view}: Net header gone");
            assert!(!has(&texts, "-145.00") && !has(&texts, "+950.00"), "{view}: Net values gone");
            // Everything else is still there, moved left into the freed space.
            for kept in ["Day", "Date", "Marker", bal_header, "TODAY", "2026-12-10", "$1055.00"] {
                assert!(has(&texts, kept), "{view}: {kept} still shown");
            }
            let bal_x_after = find(&texts, bal_header).min.x;
            let total_x_after = find(&texts, "$1055.00").min.x;
            println!(
                "{view:<12}: Net hidden; \"{bal_header}\" header x {bal_x_before:.0} -> {bal_x_after:.0}, \
                 $1055.00 x {total_x_before:.0} -> {total_x_after:.0}"
            );
            assert!(bal_x_after < bal_x_before && total_x_after < total_x_before);
            // The balance still lines up under its header.
            assert!((total_x_after - bal_x_after).abs() < 60.0);
            assert!(has(&texts, "Scheduled Items"));
            if view == "Main" {
                // The scheduled items move left too.
                let items = texts.iter().find(|(t, _)| t.contains("Utilities / Internet")).unwrap();
                assert!(items.1.min.x > total_x_after, "items stay to the right of the balance");
            }

            app.save_config();
            let text = std::fs::read_to_string(&app.config_path).unwrap();
            assert!(text.contains("\"hide_net_column\": true"), "{text}");

            // Untick: Net comes back.
            click(&ctx, &mut app, find(&texts, "Hide Net").center(), draw);
            let texts = frame(&ctx, &mut app, vec![], draw);
            assert!(!app.cfg.hide_net_column && has(&texts, "Net") && has(&texts, "-145.00"));
            println!("{view:<12}: unticked, Net is back. Saved as \"hide_net_column\": true while ticked.");
        }
    }

    #[test]
    fn journal_view_lists_each_dates_bills_with_amount_and_account() {
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::Calendar;
        app.needs_save = false;
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "10*"), "the grid at first");
        assert!(!has(&texts, "Show empty dates"), "only offered in journal view");

        click(&ctx, &mut app, find(&texts, "Journal view").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(app.cfg.calendar_journal);
        assert!(!has(&texts, "10*"), "the grid is replaced");
        assert!(has(&texts, "December 2026"));

        // Dates with something scheduled, plus today (Dec 7), in order. No other dates.
        let dates: Vec<&str> = texts
            .iter()
            .map(|(t, _)| t.as_str())
            .filter(|t| t.starts_with("2026-12-"))
            .collect();
        println!("Journal, empty dates hidden: {dates:?}");
        assert_eq!(dates, ["2026-12-01", "2026-12-07", "2026-12-10", "2026-12-11", "2026-12-20", "2026-12-25"]);
        assert!(has(&texts, "TODAY"));

        // Each bill: description, then amount, then account, on one line under its date.
        let date = find(&texts, "2026-12-10");
        let desc = find(&texts, "Utilities / Internet");
        let amount = find(&texts, "-$145.00");
        let paycheck_date = find(&texts, "2026-12-11");
        let accounts: Vec<egui::Rect> =
            texts.iter().filter(|(t, _)| t == "Main").map(|(_, r)| *r).collect();
        let account = *accounts
            .iter()
            .find(|r| (r.center().y - desc.center().y).abs() < 4.0)
            .expect("Main on the same line as the bill");
        println!(
            "  2026-12-10 y={:.0}: \"Utilities / Internet\" x={:.0}, \"-$145.00\" x={:.0}, \"Main\" x={:.0}",
            desc.min.y, desc.min.x, amount.min.x, account.min.x
        );
        assert!(desc.min.y > date.min.y && desc.min.y < paycheck_date.min.y, "listed under its date");
        assert!((amount.center().y - desc.center().y).abs() < 4.0);
        assert!(desc.max.x < amount.min.x && amount.max.x < account.min.x, "description, amount, account");
        assert!(has(&texts, "+$950.00"), "deposits are listed too");
        // The journal uses the whole width of the window.
        assert!(account.min.x > 300.0, "spread across the page, account at x={:.0}", account.min.x);

        // Show empty dates: every date of the month, empty ones say so.
        click(&ctx, &mut app, find(&texts, "Show empty dates").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        let n = texts.iter().filter(|(t, _)| t.starts_with("2026-12-")).count();
        println!("Show empty dates ticked: {n} dates listed");
        assert_eq!(n, 31);
        assert!(has(&texts, "Nothing scheduled"));
        assert!(!texts.iter().any(|(t, _)| t.starts_with("2027-") || t.starts_with("2026-11-")), "one month only");

        // Next > shows January only.
        click(&ctx, &mut app, find(&texts, "Next >").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "January 2027") && has(&texts, "2027-01-01"));
        assert!(!texts.iter().any(|(t, _)| t.starts_with("2026-12-")));
        println!("Next >: January 2027 only.");

        app.save_config();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(text.contains("\"journal_show_empty_dates\": true"));
        assert!(!text.contains("calendar_journal"), "Journal view itself is never saved");
        println!("Saved: \"journal_show_empty_dates\": true (Journal view itself is not saved)");
    }

    #[test]
    fn journal_view_wraps_long_text_and_scrolls_inside_the_window() {
        let mut cfg = FinanceConfig::default();
        let long = "Car insurance six month premium for both cars, paid to the agent on Main Street \
                    after the renewal letter arrives";
        cfg.one_off_items.push(OneOffItem {
            account_id: "main".into(),
            name: long.into(),
            amount: -61_234,
            date: "2026-12-15".into(),
            parts: Vec::new(),
        });
        // Many bills on one day, more than fit in a short window.
        for i in 0..40 {
            cfg.one_off_items.push(OneOffItem {
                account_id: "main".into(),
                name: format!("Small bill {i}"),
                amount: -100,
                date: "2026-12-28".into(),
                parts: Vec::new(),
            });
        }
        let mut app = make_app(cfg);
        app.tab = Tab::Calendar;
        app.cfg.calendar_journal = true;
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        // A narrow, short window: 600 x 500.
        let texts = frame_wh(&ctx, &mut app, vec![], draw, 600.0, 500.0);
        let (_, desc) = texts.iter().find(|(t, _)| t == long).expect("long bill drawn");
        let one_line = find(&texts, "Utilities / Internet").height();
        let amount = find(&texts, "-$612.34");
        println!(
            "Window 600 wide: long description is {:.0} wide and {:.0} tall (one line is {one_line:.0}); amount at x={:.0}",
            desc.width(), desc.height(), amount.min.x
        );
        assert!(desc.height() > one_line * 1.5, "the long description wraps");
        assert!(desc.max.x <= amount.min.x + 1.0, "and stays left of its amount");
        assert!(amount.max.x <= 600.0, "amount inside the window");
        assert!(texts.iter().all(|(_, r)| r.max.x <= 600.0 + 1.0), "nothing runs off the right side");
        // The month doesn't fit in 500 points: the end is out of sight until you scroll.
        assert!(!has(&texts, "Small bill 39"), "last bill is below the bottom edge");
        assert!(has(&texts, "Next >"), "the month controls stay at the top");
        let mut texts = texts;
        for _ in 0..40 {
            let wheel = vec![
                egui::Event::PointerMoved(egui::pos2(300.0, 400.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -400.0),
                    modifiers: Default::default(),
                },
            ];
            texts = frame_wh(&ctx, &mut app, wheel, draw, 600.0, 500.0);
            if has(&texts, "Small bill 39") {
                break;
            }
        }
        let last = find(&texts, "Small bill 39");
        println!("After scrolling down: \"Small bill 39\" at y={:.0} (window is 500 tall)", last.min.y);
        assert!(last.max.y <= 500.0);
        assert!(has(&texts, "Next >") && has(&texts, "Journal view"), "controls still at the top after scrolling");
    }

    #[test]
    fn journal_view_lists_transfers_between_accounts() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "savings".into(),
            name: "Savings".into(),
            starting_balance: 0,
        });
        // A named transfer on a day with nothing else, an unnamed one, and one whose
        // account was removed (Daily Balances leaves that one out too).
        cfg.transfers.push(TransferRule {
            name: "Rainy day fund".into(),
            from_account: "main".into(),
            to_account: "savings".into(),
            amount: 5_000,
            date: "2026-12-14".into(),
        });
        cfg.transfers.push(TransferRule {
            name: String::new(),
            from_account: "savings".into(),
            to_account: "main".into(),
            amount: 2_500,
            date: "2026-12-10".into(),
        });
        cfg.transfers.push(TransferRule {
            name: "Old account".into(),
            from_account: "main".into(),
            to_account: "gone".into(),
            amount: 9_900,
            date: "2026-12-14".into(),
        });
        let mut app = make_app(cfg);
        app.tab = Tab::Calendar;
        app.cfg.calendar_journal = true;
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);

        // Dec 14 has only the transfer, and is listed even with empty dates hidden.
        let date = find(&texts, "2026-12-14");
        let desc = find(&texts, "Transfer: Rainy day fund");
        let amount = find(&texts, "$50.00");
        let accounts = find(&texts, "Main to Savings");
        println!(
            "2026-12-14: \"Transfer: Rainy day fund\" x={:.0}, \"$50.00\" x={:.0}, \"Main to Savings\" x={:.0}",
            desc.min.x, amount.min.x, accounts.min.x
        );
        assert!(desc.min.y > date.min.y);
        assert!((amount.center().y - desc.center().y).abs() < 4.0);
        assert!((accounts.center().y - desc.center().y).abs() < 4.0);
        assert!(desc.max.x < amount.min.x && amount.max.x < accounts.min.x);
        assert!(!has(&texts, "+$50.00") && !has(&texts, "-$50.00"), "no + or - on a transfer");

        // Dec 10: the unnamed transfer sits with that day's bill.
        let bill = find(&texts, "Utilities / Internet");
        let unnamed = find(&texts, "Transfer");
        let back = find(&texts, "Savings to Main");
        assert!(has(&texts, "$25.00"));
        assert!(unnamed.min.y > bill.min.y && (back.center().y - unnamed.center().y).abs() < 4.0);
        println!("2026-12-10: Utilities / Internet, then \"Transfer\" $25.00 Savings to Main");

        // The one to a removed account is left out.
        assert!(!texts.iter().any(|(t, _)| t.contains("Old account") || t.contains("$99.00")));
        println!("Transfer to a removed account: not listed");
    }

    fn cfg_with_test_account() -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "test".into(),
            name: "Test".into(),
            starting_balance: 10_000,
        });
        cfg.one_off_items.push(OneOffItem {
            account_id: "test".into(),
            name: "Test bill".into(),
            amount: -1_200,
            date: "2026-12-20".into(),
            parts: Vec::new(),
        });
        cfg.transfers.push(TransferRule {
            name: "Top up".into(),
            from_account: "main".into(),
            to_account: "test".into(),
            amount: 500,
            date: "2026-12-21".into(),
        });
        cfg
    }

    fn draw_with_dialogs(app: &mut FinanceGuiApp, ui: &mut egui::Ui) {
        app.draw_remove_account_dialog(ui.ctx());
        app.draw_restore_dialog(ui.ctx());
    }

    /// A dialog is laid out out of sight on the frame it first appears, so draw two frames.
    fn dialog_frame(ctx: &egui::Context, app: &mut FinanceGuiApp) -> Vec<(String, egui::Rect)> {
        frame(ctx, app, vec![], draw_with_dialogs);
        frame(ctx, app, vec![], draw_with_dialogs)
    }

    #[test]
    fn removing_an_account_asks_and_picks_nothing_for_you() {
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = draw_with_dialogs;
        let mut app = make_app(cfg_with_test_account());
        app.save_config();
        // What the Remove button on the Test account does.
        app.remove_move_to = None;
        app.remove_choice_made = false;
        app.pending_remove_account = Some("test".into());

        let texts = dialog_frame(&ctx, &mut app);
        for shown in [
            "Remove account?",
            "  • Test bill (One-Off)",
            "Move them to Main",
            "Delete them with the account",
            "Pick one to continue.",
            "  • Top up: Main to Test",
        ] {
            assert!(has(&texts, shown), "dialog shows {shown:?}");
        }
        println!("Dialog lists: Test bill (One-Off); transfer Top up: Main to Test; nothing chosen yet");

        // "Remove account" does nothing until a choice is made.
        click(&ctx, &mut app, find(&texts, "Remove account").center(), draw);
        assert!(app.cfg.accounts.iter().any(|a| a.id == "test"), "not removed");
        assert_eq!(app.pending_remove_account.as_deref(), Some("test"), "still asking");
        println!("Clicked Remove account with nothing chosen: nothing happened, still asking");

        // Pick "Move them to Main", then Remove account.
        let texts = dialog_frame(&ctx, &mut app);
        click(&ctx, &mut app, find(&texts, "Move them to Main").center(), draw);
        let texts = dialog_frame(&ctx, &mut app);
        assert!(!has(&texts, "Pick one to continue."));
        click(&ctx, &mut app, find(&texts, "Remove account").center(), draw);
        assert!(app.pending_remove_account.is_none());
        assert!(!app.cfg.accounts.iter().any(|a| a.id == "test"), "removed");
        let bill = app.cfg.one_off_items.iter().find(|o| o.name == "Test bill").unwrap();
        assert_eq!(bill.account_id, "main");
        assert!(app.cfg.transfers.is_empty());
        let backups = crate::backup::list_backups(&app.config_path);
        println!(
            "Chose Move them to Main: Test removed, Test bill now on {}, transfer deleted, backup made: {:?}",
            bill.account_id,
            backups.iter().map(|b| b.name.as_str()).collect::<Vec<_>>()
        );
        assert!(backups.iter().any(|b| b.name.contains("before-account-removal")));
        let kept = crate::backup::read_backup(&backups[0].path).unwrap();
        assert!(kept.accounts.iter().any(|a| a.id == "test"), "the backup still has Test");
    }

    #[test]
    fn removing_an_account_can_delete_its_rules_or_be_cancelled() {
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = draw_with_dialogs;

        // Cancel, Escape: nothing changes.
        let mut app = make_app(cfg_with_test_account());
        app.save_config();
        let before = app.cfg.clone();
        app.pending_remove_account = Some("test".into());
        let texts = dialog_frame(&ctx, &mut app);
        click(&ctx, &mut app, find(&texts, "Cancel").center(), draw);
        assert!(app.pending_remove_account.is_none() && app.cfg == before);
        app.pending_remove_account = Some("test".into());
        frame(&ctx, &mut app, vec![], draw);
        let esc = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&ctx, &mut app, vec![esc], draw);
        assert!(app.pending_remove_account.is_none() && app.cfg == before);
        println!("Cancel and Escape: dialog closed, nothing changed");

        // Delete them with the account.
        app.remove_choice_made = false;
        app.pending_remove_account = Some("test".into());
        let texts = dialog_frame(&ctx, &mut app);
        click(&ctx, &mut app, find(&texts, "Delete them with the account").center(), draw);
        let texts = dialog_frame(&ctx, &mut app);
        assert!(has(&texts, "1 rule(s)/item(s) will be permanently deleted."));
        click(&ctx, &mut app, find(&texts, "Remove account").center(), draw);
        assert!(!app.cfg.accounts.iter().any(|a| a.id == "test"));
        assert!(!app.cfg.one_off_items.iter().any(|o| o.name == "Test bill"));
        println!("Chose Delete them: Test and its Test bill are gone");

        // An account nothing uses: no choice needed.
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo { id: "empty".into(), name: "Empty".into(), starting_balance: 0 });
        let mut app = make_app(cfg);
        app.save_config();
        app.pending_remove_account = Some("empty".into());
        let texts = dialog_frame(&ctx, &mut app);
        assert!(has(&texts, "No rules or one-off items use this account."));
        click(&ctx, &mut app, find(&texts, "Remove account").center(), draw);
        assert!(!app.cfg.accounts.iter().any(|a| a.id == "empty"));
        println!("Account with nothing on it: removed after one click on Remove account");
    }

    #[test]
    fn settings_backups_back_up_now_and_restore() {
        let ctx = quiet_ctx();
        let settings: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_backups_setting;
        let dialogs: fn(&mut FinanceGuiApp, &mut egui::Ui) = draw_with_dialogs;
        let mut app = make_app(FinanceConfig::default());
        app.save_config();
        let texts = frame(&ctx, &mut app, vec![], settings);
        assert!(has(&texts, "No backups yet."));

        click(&ctx, &mut app, find(&texts, "Back up now").center(), settings);
        let texts = frame(&ctx, &mut app, vec![], settings);
        println!("Back up now: {}", app.status_msg);
        assert!(app.status_msg.starts_with("Backed up to finance_config-"));
        let restore_btn = find(&texts, "Restore");

        // Change the data after the backup: add an account.
        app.cfg.accounts.push(AccountInfo { id: "later".into(), name: "Later".into(), starting_balance: 0 });
        app.save_config();

        click(&ctx, &mut app, restore_btn.center(), settings);
        assert!(app.pending_restore.is_some());
        let texts = dialog_frame(&ctx, &mut app);
        assert!(has(&texts, "Restore backup?") && has(&texts, "It has these accounts: Main."));
        // The dialog's Restore button (not the list's): the one in the dialog.
        click(&ctx, &mut app, find(&texts, "Restore").center(), dialogs);
        println!("Restore: {}", app.status_msg);
        assert!(app.pending_restore.is_none());
        assert!(!app.cfg.accounts.iter().any(|a| a.id == "later"), "back to the backup");
        let names: Vec<String> =
            crate::backup::list_backups(&app.config_path).into_iter().map(|b| b.name).collect();
        println!("Backups now: {names:?}");
        let before = names.iter().find(|n| n.contains("before-restore")).expect("current data kept");
        let kept = crate::backup::read_backup(
            &crate::backup::backup_dir(&app.config_path).join(before),
        )
        .unwrap();
        assert!(kept.accounts.iter().any(|a| a.id == "later"), "the before-restore copy has Later");

        // A broken file can't be restored: the button is greyed out.
        let broken = crate::backup::backup_dir(&app.config_path).join("broken.json");
        std::fs::write(&broken, "not json").unwrap();
        app.pending_restore = Some(crate::backup::BackupFile { name: "broken.json".into(), path: broken, size: 8 });
        let texts = dialog_frame(&ctx, &mut app);
        assert!(has(&texts, "This file can't be restored:"));
        click(&ctx, &mut app, find(&texts, "Restore").center(), dialogs);
        assert!(app.pending_restore.is_some(), "Restore is greyed out");
        println!("broken.json: \"This file can't be restored\", Restore greyed out");
    }

    #[test]
    fn deposits_wait_until_cleared_on_daily_balances() {
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        // Opening a file from before the rule fills in today: older deposits keep counting.
        let app = make_app(FinanceConfig::default());
        println!("Opened an older file on {}: deposits wait from {:?}", app.today.fmt_ymd(), app.cfg.deposits_wait_since);
        assert_eq!(app.cfg.deposits_wait_since.as_deref(), Some("2026-12-07"));
        assert!(app.needs_save);

        // A file where it started Dec 1: the Dec 1 pension waits until cleared.
        let mut cfg = FinanceConfig::default();
        cfg.deposits_wait_since = Some("2026-12-01".into());
        cfg.anchor_date = Some("2026-12-01".into());
        let mut app = make_app(cfg);
        assert_eq!(app.cfg.deposits_wait_since.as_deref(), Some("2026-12-01"), "kept as it was");
        let texts = frame(&ctx, &mut app, vec![], draw);
        let pension = texts.iter().find(|(t, _)| t.contains("Monthly Pension")).unwrap();
        println!("Daily Balances, Dec 1: {}", pension.0);
        assert!(pension.0.contains("waiting to clear"));
        assert!(has(&texts, "$1200.00") && !has(&texts, "$3050.00"), "pension not counted");
        assert!(has(&texts, "$1055.00"), "the Dec 10 bill still counts");

        // Mark it cleared on Transactions: it counts on Dec 1.
        let key = crate::rules::keyed_items_on_date(&app.cfg, CivilDate::new(2026, 12, 1).unwrap())
            .unwrap()
            .into_iter()
            .find(|(t, _)| t.item.label.contains("Pension"))
            .unwrap()
            .1;
        app.cfg.cleared_transactions.push(key);
        let texts = frame(&ctx, &mut app, vec![], draw);
        let pension = texts.iter().find(|(t, _)| t.contains("Monthly Pension")).unwrap();
        println!("After clearing it: {} / $3050.00 shown: {}", pension.0, has(&texts, "$3050.00"));
        assert!(!pension.0.contains("waiting") && has(&texts, "$3050.00"));

        // No checkbox for it in Settings.
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_settings_tab);
        assert!(!texts.iter().any(|(t, _)| t.contains("Deposits wait")));
        println!("Settings has no checkbox for it");
    }

    #[test]
    fn drag_select_scrolls_near_the_edges() {
        let clip = egui::Rect::from_min_max(egui::pos2(0.0, 100.0), egui::pos2(800.0, 500.0));
        let row_h = 24.0;
        let dt = 1.0 / 60.0;
        let cases = [
            ("middle of the list", 300.0),
            ("two rows above the bottom", 452.0),
            ("one row above the bottom", 476.0),
            ("at the bottom edge", 499.0),
            ("well below the list", 700.0),
            ("just inside the top edge", 110.0),
            ("well above the list", -100.0),
        ];
        for (what, y) in cases {
            let step = tx_drag_scroll_step(y, clip, row_h, dt);
            println!("Pointer {what:<28} (y={y:>6}): scroll {step:>6.1} points this frame");
        }
        assert_eq!(tx_drag_scroll_step(300.0, clip, row_h, dt), 0.0);
        assert_eq!(tx_drag_scroll_step(300.0, clip, row_h, dt), 0.0);
        assert!(tx_drag_scroll_step(476.0, clip, row_h, dt) < 0.0, "down");
        assert!(tx_drag_scroll_step(110.0, clip, row_h, dt) > 0.0, "up");
        assert!(
            tx_drag_scroll_step(499.0, clip, row_h, dt).abs()
                > tx_drag_scroll_step(476.0, clip, row_h, dt).abs(),
            "faster closer to the edge"
        );
        assert!(tx_drag_scroll_step(5000.0, clip, row_h, dt).abs() <= 25.0 * row_h * dt + 0.01, "capped");
    }

    #[test]
    fn end_of_cleared_scrolls_to_the_latest_cleared_transaction() {
        // 120 one-off purchases, four a day, far more than fit in a 500-point-tall window.
        let mut cfg = FinanceConfig::default();
        cfg.one_off_items.clear();
        cfg.monthly_incomes.clear();
        cfg.biweekly_incomes.clear();
        cfg.fixed_payments.clear();
        for n in 0..120 {
            cfg.one_off_items.push(OneOffItem {
                account_id: "main".into(),
                name: format!("Shop {n:03}"),
                amount: -1_000,
                date: format!("2026-12-{:02}", 1 + n / 4),
                parts: Vec::new(),
            });
        }
        let mut app = make_app(cfg);
        app.tab = Tab::Transactions;
        app.tx_from_buf = "2026-12-01".into();
        app.tx_to_buf = "2026-12-31".into();
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let (w, h) = (W, 500.0);
        let press_button = |app: &mut FinanceGuiApp| {
            let mut texts = Vec::new();
            for _ in 0..3 {
                texts = frame_wh(&ctx, app, vec![], draw, w, h);
            }
            let pos = find(&texts, "End of Cleared").center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame_wh(&ctx, app, vec![egui::Event::PointerMoved(pos)], draw, w, h);
            frame_wh(&ctx, app, vec![button(true)], draw, w, h);
            frame_wh(&ctx, app, vec![button(false)], draw, w, h);
            // The list glides there; give it a second.
            for _ in 0..60 {
                texts = frame_wh(&ctx, app, vec![], draw, w, h);
            }
            texts
        };
        // Fully inside the window, not only drawn just past its edge.
        let on_screen = |texts: &[(String, egui::Rect)], name: &str| {
            texts.iter().any(|(t, r)| t == name && r.min.y > 0.0 && r.max.y < h)
        };
        let shown = |texts: &[(String, egui::Rect)]| {
            let v: Vec<String> = texts
                .iter()
                .filter(|(t, r)| t.starts_with("Shop ") && r.max.y < h)
                .map(|(t, _)| t.clone())
                .collect();
            format!("{} to {}", v.first().unwrap(), v.last().unwrap())
        };

        // Nothing cleared: the button is gray and the list stays put.
        let texts = press_button(&mut app);
        println!("Nothing cleared, clicked: list shows {}", shown(&texts));
        assert!(on_screen(&texts, "Shop 000"));

        // Cleared out of order, with gaps: the one furthest down the list counts.
        let (rows, _) = app.transaction_rows(CivilDate::new(2026, 12, 1).unwrap(), 30);
        assert_eq!(rows.len(), 120);
        let key = |name: &str| rows.iter().find(|r| r.3.ends_with(name)).unwrap().5.clone();
        for name in ["Shop 070", "Shop 000", "Shop 001", "Shop 040"] {
            app.cfg.cleared_transactions.push(key(name));
        }
        let texts = press_button(&mut app);
        println!("Cleared 000, 001, 040 and 070, clicked: list shows {}", shown(&texts));
        assert!(on_screen(&texts, "Shop 070"));
        assert!(on_screen(&texts, "Shop 071"), "what comes next is in sight too");
        assert!(!on_screen(&texts, "Shop 000"));

        // It also goes back up.
        app.cfg.cleared_transactions.retain(|k| *k != key("Shop 070") && *k != key("Shop 040"));
        let texts = press_button(&mut app);
        println!("Only 000 and 001 cleared, clicked: list shows {}", shown(&texts));
        assert!(on_screen(&texts, "Shop 001"));

        // The very last row.
        app.cfg.cleared_transactions.push(key("Shop 119"));
        let texts = press_button(&mut app);
        println!("Last one cleared, clicked: list shows {}", shown(&texts));
        assert!(on_screen(&texts, "Shop 119"));

        // Hidden cleared rows can't be scrolled to: gray, and the list stays where it is.
        app.tx_hide_cleared = true;
        let texts = press_button(&mut app);
        let was = shown(&texts);
        let texts = press_button(&mut app);
        println!("Hide cleared on, clicked: list stays at {}", shown(&texts));
        assert_eq!(was, shown(&texts));

        // It only scrolls: nothing is selected or changed, and nothing waits to be saved.
        app.tx_hide_cleared = false;
        app.needs_save = false;
        let before = serde_json::to_string(&app.cfg).unwrap();
        press_button(&mut app);
        assert!(app.tx_selected.is_empty() && !app.needs_save);
        assert_eq!(before, serde_json::to_string(&app.cfg).unwrap());
        println!("Your data after clicking: unchanged");
    }

    #[test]
    fn drag_selecting_on_transactions_scrolls_and_sums_every_row() {
        // 60 one-off purchases, more than fit in a 500-point-tall window.
        let mut cfg = FinanceConfig::default();
        cfg.one_off_items.clear();
        cfg.monthly_incomes.clear();
        cfg.biweekly_incomes.clear();
        cfg.fixed_payments.clear();
        for n in 0..60 {
            cfg.one_off_items.push(OneOffItem {
                account_id: "main".into(),
                name: format!("Kids {n:02}"),
                amount: -1_000,
                date: format!("2026-12-{:02}", 1 + n / 2),
                parts: Vec::new(),
            });
        }
        let mut app = make_app(cfg);
        app.tab = Tab::Transactions;
        app.tx_from_buf = "2026-12-01".into();
        app.tx_to_buf = "2026-12-31".into();
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let (w, h) = (W, 500.0);
        // The table settles its column widths over the first frames.
        for _ in 0..3 {
            frame_wh(&ctx, &mut app, vec![], draw, w, h);
        }
        let texts = frame_wh(&ctx, &mut app, vec![], draw, w, h);
        let visible = texts.iter().filter(|(t, r)| t.starts_with("Kids ") && r.max.y <= h).count();
        println!("Window {h} tall: {visible} of 60 purchases visible at once");
        assert!(visible < 40, "the list doesn't fit, so it has to scroll");

        // Press on the first purchase and drag down to below the bottom of the window.
        let first = find(&texts, "Kids 00");
        let start = first.center();
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame_wh(&ctx, &mut app, vec![egui::Event::PointerMoved(start)], draw, w, h);
        frame_wh(&ctx, &mut app, vec![button(start, true)], draw, w, h);
        for step in 1..=4 {
            let p = egui::pos2(start.x, start.y + 10.0 * step as f32);
            frame_wh(&ctx, &mut app, vec![egui::Event::PointerMoved(p)], draw, w, h);
        }
        // At the very bottom of the window, as with a maximized window.
        let below = egui::pos2(start.x, h - 1.0);
        let mut texts =
            frame_wh(&ctx, &mut app, vec![egui::Event::PointerMoved(below)], draw, w, h);
        let mut frames = 0;
        // Hold the button there: the list scrolls down by itself.
        while !has(&texts, "Kids 59") && frames < 600 {
            texts = frame_wh(&ctx, &mut app, vec![], draw, w, h);
            frames += 1;
        }
        let selected = app.tx_selected.len();
        println!(
            "Held the mouse at the bottom edge: scrolled to the last purchase in {frames} frames \
             (~{:.1} s); {selected} rows selected",
            frames as f32 / 60.0
        );
        assert!(has(&texts, "Kids 59"), "scrolled to the end");
        // Keep holding a moment so the last row is selected too.
        for _ in 0..30 {
            frame_wh(&ctx, &mut app, vec![], draw, w, h);
        }
        frame_wh(&ctx, &mut app, vec![button(below, false)], draw, w, h);
        let texts = frame_wh(&ctx, &mut app, vec![], draw, w, h);
        println!("Released: {} rows selected; sum shown: {}", app.tx_selected.len(), has(&texts, "Expenses: -$600.00"));
        assert_eq!(app.tx_selected.len(), 60, "every purchase selected");
        assert!(has(&texts, "Expenses: -$600.00"));
    }

    #[test]
    fn clicking_a_date_in_the_journal_opens_it_on_transactions() {
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::Calendar;
        app.cfg.calendar_journal = true;
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "2026-12-20").center(), draw);
        println!("Clicked 2026-12-20 in the journal: From {} To {}", app.tx_from_buf, app.tx_to_buf);
        assert!(app.tab == Tab::Transactions);
        assert_eq!((app.tx_from_buf.as_str(), app.tx_to_buf.as_str()), ("2026-12-20", "2026-12-20"));
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Back to Calendar").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(app.tab == Tab::Calendar && has(&texts, "Phone Plan"), "back to the journal");
        println!("Back to Calendar: the journal again.");
    }

    #[test]
    fn clicking_features_in_the_top_bar_opens_the_features_tab() {
        let mut app = make_app(FinanceConfig::default());
        let ctx = quiet_ctx();
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_top_bar);
        click(&ctx, &mut app, find(&texts, "Features").center(), FinanceGuiApp::draw_top_bar);
        println!("Clicked \"Features\" in the top bar. Tab is Features: {}", app.tab == Tab::Features);
        assert!(app.tab == Tab::Features);
    }

    #[test]
    fn top_bar_controls_never_cover_the_tab_buttons() {
        // The window opens 1100 wide and the default font is 1.35x. Before this fix the
        // Font / Color / Today controls were drawn over "Agenda" and hid "Features".
        let tabs = ["Daily Balances", "Perpetual Calendar", "Transactions", "Agenda", "Settings", "Features"];
        for (width, scale) in [(1100.0, 1.35), (1100.0, FONT_SCALE_MAX), (1400.0, FONT_SCALE_MIN), (1900.0, 1.35)] {
            let mut app = make_app(FinanceConfig::default());
            app.cfg.font_scale = scale;
            let ctx = quiet_ctx();
            app.apply_font_scale(&ctx);
            let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_top_bar;
            // First frame measures the right-hand group, second frame places it.
            frame_w(&ctx, &mut app, vec![], draw, width);
            let texts = frame_w(&ctx, &mut app, vec![], draw, width);
            let font = find(&texts, "Font:");
            let today = find(&texts, "Today: 2026-12-07");
            let same_line = (font.center().y - find(&texts, "Agenda").center().y).abs() < 5.0;
            println!(
                "width {width}, font {scale}x: Font/Color/Today {}",
                if same_line { "beside the tabs" } else { "on their own line" }
            );
            for tab in tabs {
                let r = find(&texts, tab);
                assert!(!r.intersects(font) && !r.intersects(today), "{tab} is covered at {width}/{scale}");
                assert!(r.max.x <= width, "{tab} is off the window at {width}/{scale}");
            }
            println!("  tabs end at x={:.0}, Font at x={:.0}..{:.0}, Today ends at x={:.0}", find(&texts, "Features").max.x, font.min.x, font.max.x, today.max.x);
            assert!(today.max.x <= width + 1.0);
            // And the Features button really works there.
            click_w(&ctx, &mut app, find(&texts, "Features").center(), draw, width);
            assert!(app.tab == Tab::Features, "Features click at {width}/{scale}");
        }
    }

    #[test]
    fn a_minus_and_a_plus_stop_at_1_00x_and_2_30x() {
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_top_bar;
        // (size before, button, clicks, size after)
        for (start, button, clicks, end) in [
            (2.25, "A+", 1, 2.3),
            (2.25, "A+", 3, 2.3),
            (1.35, "A+", 20, 2.3),
            (1.05, "A-", 1, 1.0),
            (1.35, "A-", 20, 1.0),
        ] {
            let mut app = make_app(FinanceConfig::default());
            app.cfg.font_scale = start;
            let ctx = quiet_ctx();
            frame(&ctx, &mut app, vec![], draw);
            for _ in 0..clicks {
                let texts = frame(&ctx, &mut app, vec![], draw);
                click(&ctx, &mut app, find(&texts, button).center(), draw);
            }
            println!("{start:.2}x, {button} clicked {clicks:>2} times: {:.2}x", app.cfg.font_scale);
            assert!((app.cfg.font_scale - end).abs() < 0.001, "{start} {button} x{clicks}");
            assert!(app.cfg.font_scale >= FONT_SCALE_MIN && app.cfg.font_scale <= FONT_SCALE_MAX);
        }
    }

    #[test]
    fn the_size_box_and_the_window_keep_an_old_size_inside_the_range() {
        // A size from the old 0.80x to 2.50x range, set directly as an old window would have.
        for (old, shown) in [(2.5, "2.30x"), (0.8, "1.00x")] {
            let mut app = make_app(FinanceConfig::default());
            app.cfg.font_scale = old;
            let ctx = quiet_ctx();
            app.apply_font_scale(&ctx);
            let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_settings_tab;
            let texts = frame(&ctx, &mut app, vec![], draw);
            find(&texts, shown);
            println!("old size {old:.2}x: the box shows {shown}, the window uses {:.2}x", app.cfg.font_scale);
            assert!(app.cfg.font_scale >= FONT_SCALE_MIN && app.cfg.font_scale <= FONT_SCALE_MAX);
            let body = ctx.style().text_styles[&egui::TextStyle::Body].size;
            assert!((body - 14.0 * app.cfg.font_scale).abs() < 0.01);
        }
    }

    /// Every symbol in the window's text must be in the fonts the window uses. A missing one
    /// is drawn as an empty box (that is what happened to the transfer arrows).
    #[test]
    fn every_symbol_in_the_window_text_can_be_drawn() {
        let ctx = quiet_ctx();
        let _ = ctx.run(Default::default(), |_| {});
        let sources = [
            ("gui.rs", include_str!("gui.rs")),
            ("features.rs", include_str!("features.rs")),
            ("ledger.rs", include_str!("ledger.rs")),
            ("reminders.rs", include_str!("reminders.rs")),
            ("rules.rs", include_str!("rules.rs")),
        ];
        let mut checked = std::collections::BTreeSet::new();
        let mut missing = Vec::new();
        for (file, text) in sources {
            for (n, line) in text.lines().enumerate() {
                let code = line.trim_start();
                // Comments never reach the screen.
                if code.starts_with("//") {
                    continue;
                }
                for c in code.chars().filter(|c| !c.is_ascii()) {
                    checked.insert(c);
                    let ok = ctx.fonts(|f| {
                        f.has_glyph(&egui::FontId::proportional(14.0), c)
                            && f.has_glyph(&egui::FontId::monospace(14.0), c)
                    });
                    if !ok {
                        missing.push(format!("{file}:{}: {c} (U+{:04X})", n + 1, c as u32));
                    }
                }
            }
        }
        let list: String = checked.iter().map(|c| format!("{c} U+{:04X}  ", *c as u32)).collect();
        println!("Symbols used in the window, all drawable: {list}");
        assert!(missing.is_empty(), "no glyph for:\n{}", missing.join("\n"));
    }

    #[test]
    fn transfers_on_daily_balances_and_in_the_agenda_use_words() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "savings".into(),
            name: "Savings".into(),
            starting_balance: 0,
        });
        cfg.transfers.push(TransferRule {
            name: "To savings".into(),
            from_account: "main".into(),
            to_account: "savings".into(),
            amount: 5_000,
            date: "2026-12-08".into(),
        });
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_balances_tab;
        let mut app = make_app(cfg.clone());
        let texts = frame(&ctx, &mut app, vec![], draw);
        let main_row = texts.iter().find(|(t, _)| t.contains("Transfer to ")).unwrap();
        println!("Daily Balances, Main:         {}", main_row.0);
        assert!(main_row.0.starts_with("Transfer to Savings (-50.00)"));
        app.balance_filter_account_id = Some("savings".into());
        let texts = frame(&ctx, &mut app, vec![], draw);
        let sav_row = texts.iter().find(|(t, _)| t.contains("Transfer from ")).unwrap();
        println!("Daily Balances, Savings:      {}", sav_row.0);
        assert!(sav_row.0.starts_with("Transfer from Main (+50.00)"));
        app.balance_filter_account_id = None;
        frame(&ctx, &mut app, vec![], draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        let all_row = texts.iter().find(|(t, _)| t.contains("Transfer Main")).unwrap();
        println!("Daily Balances, All accounts: {}", all_row.0);
        assert!(all_row.0.starts_with("Transfer Main to Savings (50.00)"));
        for (t, _) in &texts {
            assert!(!t.contains('\u{2192}') && !t.contains('\u{2190}'), "{t}");
        }

        // Agenda > Transfers: "From [Main] to [Savings]" between the two account boxes.
        let mut app = make_app(cfg);
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_rules_and_guides_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Transfers").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        let tos = texts.iter().filter(|(t, _)| t == "to").count();
        println!("Agenda > Transfers: \"to\" drawn {tos} times (New box + one rule)");
        assert_eq!(tos, 2);
    }

    pub(super) fn has(texts: &[(String, egui::Rect)], text: &str) -> bool {
        texts.iter().any(|(t, _)| t == text)
    }

    #[test]
    fn daily_balances_keeps_only_its_quick_controls() {
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_balances_tab;
        let mut app = make_app(FinanceConfig::default());
        let texts = frame(&ctx, &mut app, vec![], draw);
        for kept in ["Show:", "Days Ahead:", "Hide past dates", "Hide Net", "Today", "Anchor date:"] {
            assert!(has(&texts, kept), "{kept} is on Daily Balances");
        }
        for moved in ["Warn below:", "Show every day", "Save", "Change Anchor Date"] {
            assert!(!has(&texts, moved), "{moved} left Daily Balances");
        }
        assert!(!texts.iter().any(|(t, _)| t.starts_with("Starting balance")));
        println!("No anchor yet: Show, Days Ahead, Hide past dates, the anchor prompt and Today.");
        // Once an anchor is set, the prompt goes away (it lives in Settings from then on).
        app.cfg.anchor_date = Some("2026-12-01".into());
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(!has(&texts, "Anchor date:") && !texts.iter().any(|(t, _)| t.starts_with("Anchor:")));
        assert!(has(&texts, "Today"));
        println!("Anchor set: the prompt is gone, Today is still there.");
    }

    #[test]
    fn days_ahead_on_daily_balances_is_saved() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        app.needs_save = false;
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        // Click the Days Ahead box (it shows 45) and type 90.
        click(&ctx, &mut app, find(&texts, "45").center(), draw);
        frame(&ctx, &mut app, vec![egui::Event::Key {
            key: egui::Key::A, physical_key: None, pressed: true, repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        }], draw);
        frame(&ctx, &mut app, vec![egui::Event::Text("90".into())], draw);
        frame(&ctx, &mut app, vec![egui::Event::Key {
            key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false,
            modifiers: Default::default(),
        }], draw);
        println!("Typed 90 into Days Ahead: days_ahead {}, needs saving {}", app.cfg.days_ahead, app.needs_save);
        assert_eq!(app.cfg.days_ahead, 90);
        assert!(app.needs_save);
        app.save_config();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(text.contains("\"days_ahead\": 90"), "{text}");
        println!("Data file now has \"days_ahead\": 90");
    }

    #[test]
    fn top_rows_keep_a_minus_a_plus_today_quit_and_donate_only() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        let top = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_top_bar);
        for kept in ["A-", "A+", "Font:", "Today: 2026-12-07", "Settings"] {
            assert!(has(&top, kept), "{kept} is in the top row");
        }
        assert!(!has(&top, "Color:") && !has(&top, "1.35x"), "color and size box moved to Settings");
        let second = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_donate_bar);
        assert!(has(&second, "Donate>>>"));
        for moved in ["Theme:", "Bill Reminders:", "Banner", "Notifications"] {
            assert!(!has(&second, moved), "{moved} moved to Settings");
        }
        println!("Top row: Font: A- A+ | Today. Second row: Donate (and Quit when there is a tray).");
    }

    #[test]
    fn settings_tab_holds_the_moved_settings_and_saves_them() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::Settings;
        app.needs_save = false;
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        for s in [
            "Look", "Theme:", "Text size:", "1.35x", "Text color, dark theme:", "light theme:",
            "Daily Balances", "Warn below:", "Show every day", "Anchor date:",
            "Bill reminders", "Banner", "Notifications",
        ] {
            assert!(has(&texts, s), "Settings shows {s}");
        }
        click(&ctx, &mut app, find(&texts, "Show every day").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Notifications").center(), draw);
        println!(
            "Clicked Show every day and Notifications: show_every_day {}, notifications {}, needs saving {}",
            app.cfg.show_every_day, app.cfg.bill_notifications_enabled, app.needs_save
        );
        assert!(app.cfg.show_every_day && !app.cfg.bill_notifications_enabled && app.needs_save);
        // The Agenda's old Anchor Date section now sends you here.
        app.tab = Tab::RulesAndGuides;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Anchor Date").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Open Settings").center(), draw);
        assert!(app.tab == Tab::Settings);
        println!("Agenda > Anchor Date > Open Settings: opens Settings");
    }

    #[test]
    fn starting_balance_is_locked_until_confirmed() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::RulesAndGuides;
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Accounts").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "$1200.00") && has(&texts, "Edit") && !has(&texts, "Done"));
        println!("Accounts: Main shows $1200.00 as plain text with an Edit button");

        // Edit, then Cancel: still locked.
        click(&ctx, &mut app, find(&texts, "Edit").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "Change the starting balance of Main?"));
        click(&ctx, &mut app, find(&texts, "Cancel").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(!has(&texts, "Change the starting balance of Main?") && !has(&texts, "Done"));
        assert_eq!(app.unlocked_balance, None);
        println!("Edit then Cancel: the popup closes and the balance stays locked");

        // Edit, then Change it: the box can be edited until Done.
        click(&ctx, &mut app, find(&texts, "Edit").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Change it").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert_eq!(app.unlocked_balance.as_deref(), Some("main"));
        assert!(has(&texts, "Done") && !has(&texts, "Edit"));
        println!("Edit then Change it: the amount box and a Done button appear");
        click(&ctx, &mut app, find(&texts, "Done").center(), draw);
        assert_eq!(app.unlocked_balance, None);
        println!("Done: locked again");

        // Unlocked, then leaving the Agenda locks it again.
        app.unlocked_balance = Some("main".into());
        app.tab = Tab::Balances;
        frame(&ctx, &mut app, vec![], draw);
        assert_eq!(app.unlocked_balance, None);
        println!("Leaving the Agenda: locked again");
    }

    #[test]
    fn anchor_date_is_locked_until_confirmed() {
        let ctx = quiet_ctx();
        let mut cfg = FinanceConfig::default();
        cfg.anchor_date = Some("2026-12-01".into());
        let mut app = make_app(cfg);
        app.tab = Tab::Settings;
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "2026-12-01") && has(&texts, "Edit") && !has(&texts, "Done"));
        println!("Settings: Anchor date 2026-12-01 as plain text with an Edit button");

        click(&ctx, &mut app, find(&texts, "Edit").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "Change the Anchor Date?"));
        click(&ctx, &mut app, find(&texts, "Cancel").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(!has(&texts, "Change the Anchor Date?") && !app.anchor_unlocked);
        println!("Edit then Cancel: still locked");

        click(&ctx, &mut app, find(&texts, "Edit").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Change it").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(app.anchor_unlocked && has(&texts, "Done") && has(&texts, "Today"));
        println!("Edit then Change it: the date box, Today and Done appear");
        click(&ctx, &mut app, find(&texts, "Done").center(), draw);
        assert!(!app.anchor_unlocked);
        println!("Done: locked again");

        app.anchor_unlocked = true;
        app.tab = Tab::Balances;
        frame(&ctx, &mut app, vec![], draw);
        assert!(!app.anchor_unlocked);
        println!("Leaving Settings: locked again");
        assert_eq!(app.cfg.anchor_date.as_deref(), Some("2026-12-01"), "nothing changed it");
    }

    #[test]
    fn an_anchor_date_not_set_yet_can_be_typed_without_a_popup() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::Settings;
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(!has(&texts, "Edit"));
        click(&ctx, &mut app, find(&texts, "Today").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert_eq!(app.cfg.anchor_date.as_deref(), Some("2026-12-07"));
        // Still open after it became a valid date, so a typo can be fixed; Done locks it.
        assert!(app.anchor_unlocked && has(&texts, "Done"));
        println!("No anchor yet: set straight away (no popup), stays open until Done");
    }

    #[test]
    fn typing_in_an_existing_agenda_rule_is_saved() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::RulesAndGuides;
        app.save_config();
        assert!(!app.needs_save);
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Fixed Payments (Monthly Bills)").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        // Click into the name box of the existing "Phone Plan" bill and type.
        click(&ctx, &mut app, find(&texts, "Phone Plan").right_center(), draw);
        frame(&ctx, &mut app, vec![egui::Event::Key {
            key: egui::Key::End, physical_key: None, pressed: true, repeat: false,
            modifiers: Default::default(),
        }], draw);
        frame(&ctx, &mut app, vec![egui::Event::Text(" (family)".into())], draw);
        let name = app.cfg.fixed_payments[1].name.clone();
        println!("Typed into the bill's name: \"{name}\", needs saving: {}", app.needs_save);
        assert_eq!(name, "Phone Plan (family)");
        assert!(app.needs_save, "this used to stay unsaved until something else saved");
        app.save_config();
        let text = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(text.contains("Phone Plan (family)"));
        println!("Saved: the data file has \"Phone Plan (family)\"");
    }

    #[test]
    fn features_tab_lists_new_features_first_then_every_feature() {
        use crate::features::{NEW_FEATURES, NEW_IN_VERSION, SECTIONS};
        let mut app = make_app(FinanceConfig::default());
        app.tab = Tab::Features;
        let ctx = quiet_ctx();
        // A very tall window, so the whole list is drawn without scrolling.
        let texts = frame_wh(&ctx, &mut app, vec![], FinanceGuiApp::draw_features_tab, W, 8000.0);
        let all_y = |text: &str| -> Vec<f32> {
            texts.iter().filter(|(t, _)| t == text).map(|(_, r)| r.min.y).collect()
        };
        let new_y = find(&texts, &format!("New in Cashdays {NEW_IN_VERSION}")).min.y;
        let all_features_y = find(&texts, "All features").min.y;
        println!("\"New in Cashdays {NEW_IN_VERSION}\" y={new_y:.0}, \"All features\" y={all_features_y:.0}");
        assert!(new_y < all_features_y, "the new features come first");
        for f in NEW_FEATURES {
            let ys = all_y(f.name);
            println!("  new: {:<52} drawn at y={ys:.0?}", f.name);
            assert!(!ys.is_empty(), "\"{}\" was not drawn", f.name);
            assert!(ys[0] > new_y && ys[0] < all_features_y, "\"{}\" is in the New box", f.name);
            if f.name != "Features tab" {
                assert!(ys.iter().any(|y| *y > all_features_y), "\"{}\" is also in its section", f.name);
            }
        }
        let mut shown = 0;
        for s in SECTIONS {
            let sy = find(&texts, s.title).min.y;
            assert!(sy > all_features_y, "section \"{}\" is under All features", s.title);
            for f in s.features {
                assert!(all_y(f.name).iter().any(|y| *y > sy), "\"{}\" drawn under \"{}\"", f.name, s.title);
                find(&texts, f.text);
                shown += 1;
            }
        }
        println!("All {} sections and {shown} features were drawn with their explanations.", SECTIONS.len());
    }

    #[test]
    fn agenda_puts_the_new_box_on_top_and_newest_rules_first() {
        let mut cfg = FinanceConfig::default();
        cfg.accounts.push(AccountInfo {
            id: "savings".into(),
            name: "Savings".into(),
            starting_balance: 0,
        });
        for name in ["Older", "Newer"] {
            cfg.transfers.push(TransferRule {
                name: format!("{name} transfer"),
                from_account: "main".into(),
                to_account: "savings".into(),
                amount: 100,
                date: "2026-12-20".into(),
            });
            cfg.monthly_incomes.push(MonthlyIncomeRule {
                account_id: "main".into(),
                name: format!("{name} income"),
                amount: 100,
                day_of_month: 5,
                from_date: None,
                to_date: None,
            });
            cfg.fixed_payments.push(FixedPaymentRule {
                account_id: "main".into(),
                name: format!("{name} bill"),
                amount: 100,
                day_of_month: 5,
                from_date: None,
                to_date: None,
                skip_dates: Vec::new(),
            });
            cfg.biweekly_payments.push(BiweeklyPaymentRule {
                account_id: "main".into(),
                name: format!("{name} biweekly"),
                amount: 100,
                start_date: "2026-12-04".into(),
                from_date: None,
                to_date: None,
                skip_dates: Vec::new(),
            });
        }
        let mut app = make_app(cfg);
        let ctx = quiet_ctx();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_rules_and_guides_tab;
        // (section header, text in its New box, newer rule, older rule, oldest rule if any)
        let sections = [
            ("Transfers", "Transfer", "Newer transfer", "Older transfer", None),
            ("Monthly Income", "New Monthly Income", "Newer income", "Older income", Some("Monthly Pension / Stipend")),
            ("Fixed Payments (Monthly Bills)", "New Bill", "Newer bill", "Older bill", Some("Utilities / Internet")),
            ("Biweekly Payments", "New Biweekly Payment", "Newer biweekly", "Older biweekly", None),
        ];
        // Open each section by clicking its header, like a person would.
        for (header, ..) in sections {
            let texts = frame(&ctx, &mut app, vec![], draw);
            click(&ctx, &mut app, find(&texts, header).center(), draw);
        }
        let texts = frame(&ctx, &mut app, vec![], draw);
        let below = |text: &str, y: f32| -> f32 {
            texts
                .iter()
                .filter(|(t, r)| t == text && r.min.y > y)
                .map(|(_, r)| r.min.y)
                .fold(f32::INFINITY, f32::min)
        };
        for (header, new_box, newer, older, oldest) in sections {
            let h = find(&texts, header).min.y;
            let new_y = below(new_box, h);
            let note_y = below("Newest entries first.", h);
            let newer_y = below(newer, h);
            let older_y = below(older, h);
            println!(
                "{header}: header y={h:.0}, New box y={new_y:.0}, \"Newest entries first.\" y={note_y:.0}, \
                 {newer} y={newer_y:.0}, {older} y={older_y:.0}"
            );
            assert!(new_y < note_y, "{header}: New box must be above the list");
            assert!(note_y < newer_y, "{header}: list starts below the note");
            assert!(newer_y < older_y, "{header}: newest rule first");
            if let Some(o) = oldest {
                let oldest_y = below(o, h);
                println!("    {o} (oldest) y={oldest_y:.0}");
                assert!(older_y < oldest_y, "{header}: oldest rule last");
            }
        }
    }

    /// Draws Daily Balances once and returns the text pieces and the filled rectangles.
    fn balances_frame(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
    ) -> (Vec<(String, egui::Rect)>, Vec<(egui::Rect, egui::Color32)>) {
        let t = ctx.input(|i| i.time) + 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(W, H))),
            time: Some(t),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.draw_balances_tab(ui));
        });
        fn collect(
            shape: &egui::Shape,
            texts: &mut Vec<(String, egui::Rect)>,
            rects: &mut Vec<(egui::Rect, egui::Color32)>,
        ) {
            match shape {
                egui::Shape::Text(t) => texts.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Rect(r) => rects.push((r.rect, r.fill)),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, texts, rects)),
                _ => {}
            }
        }
        let (mut texts, mut rects) = (Vec::new(), Vec::new());
        for c in &out.shapes {
            collect(&c.shape, &mut texts, &mut rects);
        }
        (texts, rects)
    }

    /// The day name drawn on the same row as `date`, just left of it.
    fn day_beside(texts: &[(String, egui::Rect)], date: &str) -> (String, egui::Rect) {
        let d = find(texts, date);
        texts
            .iter()
            .filter(|(t, r)| t.len() == 3 && (r.center().y - d.center().y).abs() < 3.0 && r.max.x <= d.min.x)
            .max_by(|a, b| a.1.max.x.total_cmp(&b.1.max.x))
            .cloned()
            .unwrap_or_else(|| panic!("no day name beside {date}"))
    }

    #[test]
    fn day_column_names_every_date_and_marks_sundays() {
        let expect = [
            ("2026-12-07", "Mon"), ("2026-12-08", "Tue"), ("2026-12-09", "Wed"),
            ("2026-12-10", "Thu"), ("2026-12-11", "Fri"), ("2026-12-12", "Sat"),
            ("2026-12-13", "Sun"), ("2026-12-14", "Mon"), ("2026-12-20", "Sun"),
        ];
        // Both views (Main only, and All accounts) in both themes.
        for (view, theme) in [
            (Some("main"), ThemeChoice::Dark),
            (None, ThemeChoice::Dark),
            (Some("main"), ThemeChoice::Light),
            (None, ThemeChoice::Light),
        ] {
            let mut app = make_app(FinanceConfig::default());
            app.cfg.show_every_day = true;
            app.cfg.theme = theme;
            app.balance_filter_account_id = view.map(String::from);
            let ctx = quiet_ctx();
            app.apply_font_scale(&ctx);
            balances_frame(&ctx, &mut app);
            let (texts, rects) = balances_frame(&ctx, &mut app);
            let dark = theme == ThemeChoice::Dark;
            let sunday_bg = pal::sunday_colors(dark).0;
            let label = format!(
                "{} / {}",
                if view.is_some() { "Main" } else { "All accounts" },
                if dark { "dark" } else { "light" }
            );

            // Header: Day comes first, then Date.
            let day_h = find(&texts, "Day");
            let date_h = find(&texts, "Date");
            assert!(day_h.max.x <= date_h.min.x, "{label}: Day header is left of Date");

            for (date, name) in expect {
                let (got, r) = day_beside(&texts, date);
                assert_eq!(got, name, "{label}: {date}");
                assert!((r.center().x - day_h.center().x).abs() < 30.0, "{label}: {date} under Day");
                let badge = rects
                    .iter()
                    .any(|(rr, fill)| *fill == sunday_bg && rr.contains(r.center()));
                assert_eq!(badge, name == "Sun", "{label}: badge on {date} ({name})");
            }
            println!("{label}: Day column OK, Sunday badges on 2026-12-13 and 2026-12-20 only");
        }
    }

    #[test]
    fn sunday_badge_colors_are_easy_to_read() {
        // WCAG contrast ratio between the badge and its text, for both themes.
        fn lum(c: egui::Color32) -> f64 {
            let f = |v: u8| {
                let v = v as f64 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        }
        for dark in [true, false] {
            let (bg, fg) = pal::sunday_colors(dark);
            let (a, b) = (lum(bg), lum(fg));
            let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            println!("{} theme: Sunday badge contrast {ratio:.1}:1", if dark { "dark" } else { "light" });
            assert!(ratio >= 7.0, "contrast {ratio}");
        }
    }

    #[test]
    fn phone_file_follows_the_date_while_cashdays_keeps_running() {
        // Started on Dec 7 and left running in the tray. Two days later the file must say
        // Dec 9, not Dec 7 (the bug that left a 2-day-old file on the phone).
        let mut app = make_app(FinanceConfig::default());
        let file = crate::export::export_dir(&app.config_path).join(crate::export::FILE_NAME);
        let first = std::fs::read_to_string(&file).unwrap();
        assert!(first.contains("Updated: 2026-12-07"), "{first}");
        app.today = CivilDate::new(2026, 12, 9).unwrap();
        app.refresh_phone_file();
        let later = std::fs::read_to_string(&file).unwrap();
        println!("{later}");
        assert!(later.contains("Updated: 2026-12-09"), "{later}");
        assert!(later.contains("BALANCE TODAY"), "{later}");
    }

    #[test]
    fn quick_references_explain_what_happens_with_several_waiting_bills() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_rules_and_guides_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Quick References").center(), draw);
        let texts = frame(&ctx, &mut app, vec![], draw);
        let section = find(&texts, "Bill reminders and the system tray").min.y;
        let heading = find(&texts, "When several bills are waiting").min.y;
        let tray = texts
            .iter()
            .find(|(t, _)| t.starts_with("Cashdays must be running to remind you"))
            .expect("tray paragraph drawn")
            .1
            .min
            .y;
        assert!(section < heading && heading < tray, "the new part sits inside the reminders section");
        for start in [
            "• The red line names the 3 oldest bills",
            "• A bill that joins the line while others are already showing",
            "• Dismiss clears every bill on the line at once",
            "• A bill you never dismiss or clear leaves the line by itself 30 days",
            "• If you change the name or amount of a bill you already dismissed",
        ] {
            let (t, r) = texts
                .iter()
                .find(|(t, _)| t.starts_with(start))
                .unwrap_or_else(|| panic!("\"{start}\" was not drawn"));
            assert!(r.min.y > heading && r.min.y < tray, "\"{start}\" is under the heading");
            println!("{t}");
        }
        // The numbers in the text match the reminder code.
        assert_eq!(crate::reminders::summary_line(&[], app.today), "");
        let five: Vec<crate::reminders::DueBill> = (0..5)
            .map(|i| crate::reminders::DueBill {
                date: app.today,
                name: format!("Bill {i}"),
                amount: 100,
                key: format!("k{i}"),
            })
            .collect();
        let line = crate::reminders::summary_line(&five, app.today);
        assert!(line.contains("Bill 2") && !line.contains("Bill 3") && line.ends_with("+2 more"), "{line}");
        println!("Banner with 5 bills: {line}");
    }

    #[test]
    fn start_when_the_computer_starts_checkbox_writes_and_removes_the_autostart_file() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        // A scratch folder instead of the real ~/.config/autostart.
        let dir = std::env::temp_dir().join(format!("cashdays_gui_autostart_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("autostart").join("io.github.Triqstr.Cashdays.desktop");
        app.autostart_file = Some(file.clone());
        app.autostart_on = false;
        app.tab = Tab::Settings;
        let data_before = app.cfg.clone();
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "Starting Cashdays"));
        let label = "Start Cashdays when the computer starts";

        click(&ctx, &mut app, find(&texts, label).center(), draw);
        let text = std::fs::read_to_string(&file).unwrap();
        let exec = text.lines().find(|l| l.starts_with("Exec=")).unwrap().to_string();
        println!("Ticked it: on = {}, the autostart file has {exec}", app.autostart_on);
        assert!(app.autostart_on && exec.ends_with(" --autostart"));
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(texts.iter().any(|(t, _)| t.starts_with("Cashdays will start when you log in")));

        click(&ctx, &mut app, find(&texts, label).center(), draw);
        println!("Unticked it: on = {}, file still there: {}", app.autostart_on, file.exists());
        assert!(!app.autostart_on && !file.exists());
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(has(&texts, "Cashdays will not start by itself."));

        assert!(app.cfg == data_before, "the setting is the file, not the data file");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn start_when_the_computer_starts_shows_a_problem_instead_of_failing_quietly() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        // A plain file where the autostart folder should be: the write must fail.
        let dir = std::env::temp_dir().join(format!("cashdays_gui_autostart_bad_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("autostart"), "not a folder").unwrap();
        app.autostart_file = Some(dir.join("autostart").join("io.github.Triqstr.Cashdays.desktop"));
        app.autostart_on = false;
        app.tab = Tab::Settings;
        let draw: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;
        let texts = frame(&ctx, &mut app, vec![], draw);
        click(&ctx, &mut app, find(&texts, "Start Cashdays when the computer starts").center(), draw);
        println!("Folder can't be made: on = {}, note: {}", app.autostart_on, app.autostart_note);
        assert!(!app.autostart_on, "the box goes back to off");
        assert!(app.autostart_note.starts_with("Could not change it:"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_an_autostart_folder_the_setting_is_greyed_out() {
        let ctx = quiet_ctx();
        let mut app = make_app(FinanceConfig::default());
        app.autostart_file = None;
        let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_settings_tab);
        assert!(has(&texts, "Not available here: no autostart folder was found."));
        println!("No autostart folder: the box is greyed out with a note");
    }

    #[test]
    fn started_at_login_it_waits_for_the_window_to_be_shown_before_going_to_the_tray() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let plan = StartInTray::new(t0);
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // (milliseconds after start, tray icon up?, what happens)
        let cases = [
            (0, true, StartInTrayStep::Wait),      // first frame: eframe would show it again
            (500, true, StartInTrayStep::Wait),
            (1500, true, StartInTrayStep::Hide),   // settled, tray is up: go to the tray
            (1500, false, StartInTrayStep::Wait),  // tray not up yet (still logging in)
            (12_000, false, StartInTrayStep::Wait),
            (12_000, true, StartInTrayStep::Hide), // tray came up late: still goes to the tray
            (30_000, false, StartInTrayStep::GiveUp), // no tray at all: keep the window
        ];
        for (ms, online, want) in cases {
            let got = plan.step(at(ms), online);
            println!("{:>6} ms after start, tray up: {online:<5} -> {got:?}", ms);
            assert_eq!(got, want, "{ms} ms, tray {online}");
        }
    }
}

/// Tests for the window icon: the title bar's corner button, taskbar and Alt+Tab showed a
/// blank placeholder because the window never got the Cashdays icon.
#[cfg(test)]
mod window_icon_tests {
    use super::*;

    #[test]
    fn the_window_icon_is_the_cashdays_png() {
        let icon = window_icon().expect("cashdays.png must load as a window icon");
        println!("Window icon: {}x{} pixels, {} bytes of RGBA", icon.width, icon.height, icon.rgba.len());
        assert!(icon.width >= 32 && icon.height >= 32, "big enough to look sharp");
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
        // Not an empty, see-through picture.
        let visible = icon.rgba.chunks(4).filter(|p| p[3] > 0).count();
        println!("Visible pixels: {visible} of {}", icon.width * icon.height);
        assert!(visible > 0);
        // The same picture the tray icon and the Donate row use.
        let png = eframe::icon_data::from_png_bytes(include_bytes!("../cashdays.png")).unwrap();
        assert!(icon.rgba == png.rgba);
    }

    #[test]
    fn both_windows_get_the_icon_and_the_flatpak_app_id() {
        for (which, setup) in [
            ("main window", window_setup([1100.0, 750.0])),
            (
                "start-up error window",
                window_setup([580.0, 320.0]).with_title("Cashdays can't open your data"),
            ),
        ] {
            println!(
                "{which}: icon set {}, app id {:?}, size {:?}",
                setup.icon.is_some(),
                setup.app_id.as_deref(),
                setup.inner_size
            );
            assert!(setup.icon.is_some(), "{which} has no icon");
            assert_eq!(setup.app_id.as_deref(), Some("io.github.Triqstr.Cashdays"), "{which}");
        }
        // The size each window opened at before is unchanged.
        assert_eq!(window_setup([1100.0, 750.0]).inner_size, Some(egui::vec2(1100.0, 750.0)));
        assert_eq!(window_setup([580.0, 320.0]).inner_size, Some(egui::vec2(580.0, 320.0)));
    }
}

/// Tests for coming back from the tray maximized. After the tray, the window could not be
/// un-maximized: hiding it made the window manager forget it was maximized, and the
/// full-screen size became its "normal" size.
#[cfg(test)]
mod tray_window_tests {
    use super::*;
    use egui::ViewportCommand as Cmd;
    use std::time::{Duration, Instant};

    fn make_app() -> FinanceGuiApp {
        let dir = std::env::temp_dir().join(format!("cashdays_traywin_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("finance_config.json").to_string_lossy().into_owned();
        FinanceGuiApp::new(path, FinanceConfig::default(), CivilDate::new(2026, 12, 12).unwrap())
    }

    /// What the desktop reports about the window this frame.
    fn window(size: [f32; 2], pos: [f32; 2], maximized: bool) -> egui::ViewportInfo {
        let min = egui::pos2(pos[0], pos[1]);
        egui::ViewportInfo {
            inner_rect: Some(egui::Rect::from_min_size(min + egui::vec2(0.0, 30.0), size.into())),
            outer_rect: Some(egui::Rect::from_min_size(min, egui::vec2(size[0], size[1] + 30.0))),
            maximized: Some(maximized),
            minimized: Some(false),
            ..Default::default()
        }
    }

    /// Runs one frame with the window as `info` and returns the commands sent to it.
    fn frame(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        info: egui::ViewportInfo,
        mut body: impl FnMut(&mut FinanceGuiApp, &egui::Context),
    ) -> Vec<Cmd> {
        let mut input = egui::RawInput::default();
        input.viewports.insert(egui::ViewportId::ROOT, info);
        let out = ctx.run(input, |ctx| body(app, ctx));
        out.viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    fn describe(cmds: &[Cmd]) -> String {
        if cmds.is_empty() {
            return "(nothing)".into();
        }
        cmds.iter()
            .map(|c| match c {
                Cmd::Visible(v) => format!("{} window", if *v { "show" } else { "hide" }),
                Cmd::Minimized(m) => format!("minimize {m}"),
                Cmd::Maximized(m) => format!("maximize {m}"),
                Cmd::InnerSize(s) => format!("size {:.0}x{:.0}", s.x, s.y),
                Cmd::OuterPosition(p) => format!("move to {:.0},{:.0}", p.x, p.y),
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    #[test]
    fn a_maximized_window_comes_back_maximized_and_can_be_unmaximized() {
        let ctx = egui::Context::default();
        let mut app = make_app();
        let normal = window([900.0, 600.0], [50.0, 40.0], false);
        let full = window([1920.0, 1050.0], [0.0, 0.0], true);

        // Used at 900x600, then maximized.
        frame(&ctx, &mut app, normal.clone(), |a, c| a.track_window_place(c));
        frame(&ctx, &mut app, full.clone(), |a, c| a.track_window_place(c));
        println!("Normal size remembered while maximized: {:?}", app.normal_place);
        assert_eq!(app.normal_place.unwrap().size, egui::vec2(900.0, 600.0));

        // Closed to the tray while maximized (X11).
        let cmds = frame(&ctx, &mut app, full.clone(), |a, c| a.hide_window(c, false));
        println!("Close to tray (maximized):  {}", describe(&cmds));
        assert_eq!(cmds, vec![Cmd::Visible(false)]);

        // Shown again. As on XFCE, the window manager still says "maximized", but would
        // un-maximize to the full-screen size. Step 1: un-maximize.
        let t0 = Instant::now();
        let back = window([1920.0, 1050.0], [0.0, 0.0], true);
        let log = |ms: u64, cmds: &[Cmd]| println!("{ms:>4} ms after showing:  {}", describe(cmds));
        let cmds = frame(&ctx, &mut app, back.clone(), |a, c| {
            a.window_shown(c, t0);
            a.finish_window_restore(c, t0);
            a.track_window_place(c);
        });
        log(0, &cmds);
        assert_eq!(cmds, vec![Cmd::Maximized(false)]);

        // Not yet time for step 2. The window is full size and not maximized now, which
        // must not be taken as its normal size.
        let full_unmaximized = window([1920.0, 1050.0], [0.0, 0.0], false);
        let cmds = frame(&ctx, &mut app, full_unmaximized.clone(), |a, c| {
            a.finish_window_restore(c, t0 + Duration::from_millis(100));
            a.track_window_place(c);
        });
        log(100, &cmds);
        assert!(cmds.is_empty());
        assert_eq!(app.normal_place.unwrap().size, egui::vec2(900.0, 600.0), "full size not taken as normal");

        // Step 2: the normal size and place.
        let cmds = frame(&ctx, &mut app, full_unmaximized, |a, c| {
            a.finish_window_restore(c, t0 + RESTORE_STEP)
        });
        log(150, &cmds);
        assert_eq!(
            cmds,
            vec![Cmd::InnerSize(egui::vec2(900.0, 600.0)), Cmd::OuterPosition(egui::pos2(50.0, 40.0))]
        );

        // Step 3: maximize again. Un-maximize now goes back to 900x600.
        let t1 = t0 + RESTORE_STEP;
        let cmds = frame(&ctx, &mut app, normal.clone(), |a, c| {
            a.finish_window_restore(c, t1 + Duration::from_millis(100))
        });
        log(250, &cmds);
        assert!(cmds.is_empty());
        let cmds = frame(&ctx, &mut app, normal.clone(), |a, c| {
            a.finish_window_restore(c, t1 + RESTORE_STEP);
            a.track_window_place(c);
        });
        log(300, &cmds);
        assert_eq!(cmds, vec![Cmd::Maximized(true)]);
        assert!(app.restore.is_none() && !app.window_hidden);
        let cmds = frame(&ctx, &mut app, full, |a, c| a.finish_window_restore(c, t1 + Duration::from_secs(5)));
        assert!(cmds.is_empty(), "nothing more after that");
    }

    #[test]
    fn a_window_that_was_not_maximized_comes_back_unchanged() {
        let ctx = egui::Context::default();
        let mut app = make_app();
        let normal = window([900.0, 600.0], [50.0, 40.0], false);
        frame(&ctx, &mut app, normal.clone(), |a, c| a.track_window_place(c));
        let cmds = frame(&ctx, &mut app, normal.clone(), |a, c| a.hide_window(c, false));
        println!("Close to tray (not maximized): {}", describe(&cmds));
        let t0 = Instant::now();
        let cmds = frame(&ctx, &mut app, normal.clone(), |a, c| {
            a.window_shown(c, t0);
            a.finish_window_restore(c, t0 + Duration::from_secs(1));
        });
        println!("Shown again:                   {}", describe(&cmds));
        assert!(cmds.is_empty(), "nothing to fix");
    }

    #[test]
    fn maximized_before_any_normal_size_was_seen_unmaximizes_to_the_opening_size() {
        // For example started maximized by the window manager.
        let ctx = egui::Context::default();
        let mut app = make_app();
        let full = window([1920.0, 1050.0], [0.0, 0.0], true);
        frame(&ctx, &mut app, full.clone(), |a, c| a.track_window_place(c));
        frame(&ctx, &mut app, full.clone(), |a, c| a.hide_window(c, false));
        let t0 = Instant::now();
        frame(&ctx, &mut app, full.clone(), |a, c| a.window_shown(c, t0));
        let cmds = frame(&ctx, &mut app, full, |a, c| a.finish_window_restore(c, t0 + RESTORE_STEP));
        println!("Never seen un-maximized, step 2: {}", describe(&cmds));
        assert_eq!(cmds, vec![Cmd::InnerSize(egui::Vec2::from(WINDOW_SIZE))]);
    }

    #[test]
    fn on_wayland_the_window_is_minimized_as_before() {
        let ctx = egui::Context::default();
        let mut app = make_app();
        let full = window([1920.0, 1050.0], [0.0, 0.0], true);
        let cmds = frame(&ctx, &mut app, full, |a, c| a.hide_window(c, true));
        println!("Close to tray on Wayland: {}", describe(&cmds));
        assert_eq!(cmds, vec![Cmd::Minimized(true)]);
        let cmds = frame(&ctx, &mut app, window([1920.0, 1050.0], [0.0, 0.0], true), |a, c| {
            a.window_shown(c, Instant::now())
        });
        println!("Shown again on Wayland:   {}", describe(&cmds));
        assert!(cmds.is_empty());
    }
}

/// Tests for the six fixes made before v0.1.7: one-off direction, the low-balance warning,
/// Delete All Transactions, accounts newest first, scroll bars, and journal balances.
#[cfg(test)]
mod six_fixes_tests {
    use super::v017_tests::{click, find, frame, frame_wh, has, make_app, quiet_ctx, today};
    use super::*;

    type Draw = fn(&mut FinanceGuiApp, &mut egui::Ui);
    const AGENDA: Draw = FinanceGuiApp::draw_rules_and_guides_tab;

    fn oneoff(name: &str, amount: Cents, date: &str) -> OneOffItem {
        OneOffItem { account_id: "main".into(), name: name.into(), amount, date: date.into(), parts: Vec::new() }
    }

    /// Main $1,000 and Savings $500 from Dec 1. Today is Dec 7.
    fn two_accounts() -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.monthly_incomes.clear();
        cfg.fixed_payments.clear();
        cfg.biweekly_incomes.clear();
        cfg.one_off_items.clear();
        cfg.transfers.clear();
        cfg.low_balance_threshold = 0;
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.accounts[0].starting_balance = 100_000;
        cfg.accounts.push(AccountInfo {
            id: "savings".into(),
            name: "Savings".into(),
            starting_balance: 50_000,
        });
        cfg
    }

    /// Clicks an amount box, selects what is in it and types `text` one key at a time.
    fn type_amount(ctx: &egui::Context, app: &mut FinanceGuiApp, pos: egui::Pos2, text: &str) {
        click(ctx, app, pos, AGENDA);
        frame(ctx, app, vec![], AGENDA);
        frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            AGENDA,
        );
        for c in text.chars() {
            frame(ctx, app, vec![egui::Event::Text(c.to_string())], AGENDA);
        }
        frame(
            ctx,
            app,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            AGENDA,
        );
        frame(ctx, app, vec![], AGENDA);
    }

    fn open(ctx: &egui::Context, app: &mut FinanceGuiApp, section: &str) -> Vec<(String, egui::Rect)> {
        let texts = frame(ctx, app, vec![], AGENDA);
        click(ctx, app, find(&texts, section).center(), AGENDA);
        for _ in 0..30 {
            frame(ctx, app, vec![], AGENDA);
        }
        frame(ctx, app, vec![], AGENDA)
    }

    #[test]
    fn ticking_a_bill_or_deposit_early_counts_it_today() {
        // Today is Dec 7.
        let mut cfg = two_accounts();
        cfg.yearly_payments.clear();
        cfg.deposits_wait_since = Some("2026-12-01".into());
        cfg.one_off_items = vec![oneoff("Pay", 50_000, "2026-12-11"), oneoff("Rent", -30_000, "2026-12-12")];
        let mut app = make_app(cfg);
        app.cal_year = 2026;
        app.cal_month = 12;
        let ctx = quiet_ctx();
        let tx: Draw = FinanceGuiApp::draw_transactions_tab;
        let on = |app: &FinanceGuiApp, day: u32| {
            let rows = project_total_balances(&app.cfg, app.today, app.anchor_start(), 30).unwrap();
            rows[day as usize - 1].account_balances[0]
        };
        let tick = |app: &mut FinanceGuiApp, date: &str| {
            let row = find(&frame(&ctx, app, vec![], tx), date);
            let boxes = find(&frame(&ctx, app, vec![], tx), "Cleared");
            click(&ctx, app, egui::pos2(boxes.min.x + 8.0, row.center().y), tx);
            let texts = frame(&ctx, app, vec![], tx);
            println!("ticked {date}: {}", app.status_msg);
            texts.into_iter().map(|(t, _)| t).collect::<Vec<_>>()
        };
        assert_eq!((on(&app, 7), on(&app, 11), on(&app, 12)), (100_000, 150_000, 120_000));
        let texts = tick(&mut app, "2026-12-11");
        assert!(texts.iter().any(|t| t == "Pay (cleared early, counts 2026-12-07)"), "{texts:?}");
        assert!(app.status_msg.contains("it counts from today"));
        assert_eq!((on(&app, 6), on(&app, 7), on(&app, 11), on(&app, 12)), (100_000, 150_000, 150_000, 120_000));
        tick(&mut app, "2026-12-12");
        assert_eq!((on(&app, 7), on(&app, 11), on(&app, 12)), (120_000, 120_000, 120_000), "a bill the same way");

        app.cfg.calendar_journal = true;
        let texts: Vec<String> = frame_wh(&ctx, &mut app, vec![], FinanceGuiApp::draw_calendar_tab, 1200.0, 2000.0).into_iter().map(|(t, _)| t).collect();
        assert!(texts.iter().any(|t| t == "Pay (early, due 2026-12-11)"), "{texts:?}");
        assert_eq!(texts.iter().filter(|t| t.starts_with("Pay")).count(), 1, "on one day only");

        tick(&mut app, "2026-12-11");
        tick(&mut app, "2026-12-12");
        assert_eq!((on(&app, 7), on(&app, 11), on(&app, 12)), (100_000, 150_000, 120_000), "unticked: back on their dates");
        assert!(app.cfg.cleared_early.is_empty());
    }

    #[test]
    fn every_bill_section_can_skip_a_date() {
        for (section, kind) in [
            ("Fixed Payments (Monthly Bills)", "fixed_payments"),
            ("Yearly Payments", "yearly_payments"),
            ("Semiannual Payments (Twice a Year)", "semiannual_payments"),
            ("Quarterly Payments", "quarterly_payments"),
            ("Biweekly Payments", "biweekly_payments"),
        ] {
            let ctx = quiet_ctx();
            let mut value = serde_json::to_value(two_accounts()).unwrap();
            for list in ["fixed_payments", "yearly_payments", "semiannual_payments", "quarterly_payments", "biweekly_payments"] {
                value[list] = serde_json::json!([]);
            }
            let account = value["accounts"][0]["id"].clone();
            value[kind] = serde_json::json!([{ "account_id": account, "name": "Bill", "amount": 500, "day_of_month": 10,
                "month": 2, "day": 10, "start_month": 2, "start_date": "2027-01-27" }]);
            let mut app = make_app(serde_json::from_value(value).unwrap());
            let texts = open(&ctx, &mut app, section);
            let button = find(&texts, "+ Skip").center();
            let entry = egui::pos2(find(&texts, "+ Skip").min.x - 40.0, button.y);
            let skips = |app: &FinanceGuiApp| serde_json::to_value(&app.cfg).unwrap()[kind][0]["skip_dates"].as_array().map_or(0, Vec::len);
            // A day it isn't due, as when the year is typed wrong: refused, and says when it is due.
            click(&ctx, &mut app, entry, AGENDA);
            frame(&ctx, &mut app, vec![egui::Event::Text("12-01-01".into())], AGENDA);
            click(&ctx, &mut app, button, AGENDA);
            println!("{section}: 12-01-01 -> {}", app.status_msg);
            assert!(skips(&app) == 0 && app.status_msg.starts_with("Not due on 2012-01-01. Next due: "), "{section}: {}", app.status_msg);
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            assert!(texts.iter().any(|(t, _)| t.starts_with("Not due on 2012-01-01")), "{section}: shown beside the box");
            type_amount(&ctx, &mut app, entry, "27-2-10");   // a short year is the 2000s
            click(&ctx, &mut app, button, AGENDA);
            let saved = serde_json::to_value(&app.cfg).unwrap()[kind][0]["skip_dates"].clone();
            println!("{section}: skips {saved}");
            assert_eq!(saved, serde_json::json!(["2027-02-10"]), "{section}");
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            let shown = find(&texts, "2027-02-10");
            let x = texts.iter().find(|(t, r)| t == "x" && (r.center().y - shown.center().y).abs() < 6.0).expect("an x beside it").1.center();
            click(&ctx, &mut app, x, AGENDA);
            assert!(serde_json::to_value(&app.cfg).unwrap()[kind][0]["skip_dates"].as_array().is_none_or(Vec::is_empty), "{section}: x puts it back");
        }
    }

    #[test]
    fn fix_1_typing_an_amount_never_turns_a_withdrawal_into_a_deposit() {
        for (start, typed, want) in [
            (-5_000, "60", -6_000),
            (-5_000, "-60", -6_000),
            (-5_000, "0.50", -50),
            (-5_000, "1,234.56", -123_456),
            (5_000, "60", 6_000),
            (5_000, "-60", 6_000),
        ] {
            let ctx = quiet_ctx();
            let mut cfg = two_accounts();
            cfg.one_off_items.push(oneoff("Plumber", start, "2026-12-09"));
            let mut app = make_app(cfg);
            let texts = open(&ctx, &mut app, "One-Off Deposits & Withdrawals");
            // The plain amount is shown, with the direction as a choice beside it.
            let kind = if start < 0 { "Withdrawal" } else { "Deposit" };
            assert!(has(&texts, kind), "{kind} shown");
            type_amount(&ctx, &mut app, find(&texts, "$50.00").center(), typed);
            let got = app.cfg.one_off_items[0].amount;
            println!("{kind:<10} $50.00, typed {typed:>8}  ->  stored {}", fmt_signed(got));
            assert_eq!(got, want);
        }
    }

    #[test]
    fn fix_1_the_choice_changes_the_direction() {
        let ctx = quiet_ctx();
        let mut cfg = two_accounts();
        cfg.one_off_items.push(oneoff("Refund", 5_000, "2026-12-09"));
        let mut app = make_app(cfg);
        let texts = open(&ctx, &mut app, "One-Off Deposits & Withdrawals");
        click(&ctx, &mut app, find(&texts, "Deposit").center(), AGENDA);
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "Withdrawal").center(), AGENDA);
        println!("Deposit $50.00, picked Withdrawal  ->  {}", fmt_signed(app.cfg.one_off_items[0].amount));
        assert_eq!(app.cfg.one_off_items[0].amount, -5_000);

        // Adding a withdrawal of nothing is refused: it would have no direction.
        app.new_oneoff_amount = 0;
        app.new_oneoff_date = "2026-12-12".into();
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "- Withdrawal").center(), AGENDA);
        println!("Adding a $0.00 withdrawal: \"{}\"", app.status_msg);
        assert_eq!(app.cfg.one_off_items.len(), 1);
    }

    #[test]
    fn a_new_one_off_starts_on_today_and_goes_back_to_it() {
        // Today is Dec 7.
        let ctx = quiet_ctx();
        let mut app = make_app(two_accounts());
        app.new_oneoff_amount = 2_500;
        let texts = open(&ctx, &mut app, "One-Off Deposits & Withdrawals");
        find(&texts, "2026-12-07");
        println!("Opened on Dec 7             -> date box {}", app.new_oneoff_date);

        for (button, date) in [("+ Deposit", "2026-12-20"), ("- Withdrawal", "2026-12-24")] {
            app.new_oneoff_date = "2026-13-45".into();
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            let before = app.cfg.one_off_items.len();
            click(&ctx, &mut app, find(&texts, button).center(), AGENDA);
            println!("{button:<12} on 2026-13-45  -> {}, date box {}", app.status_msg, app.new_oneoff_date);
            assert_eq!(app.cfg.one_off_items.len(), before);
            assert_eq!(app.new_oneoff_date, "2026-13-45", "left there to be corrected");

            // Typed in the box, one key at a time.
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            type_amount(&ctx, &mut app, find(&texts, "2026-13-45").center(), date);
            assert_eq!(app.new_oneoff_date, date);
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            click(&ctx, &mut app, find(&texts, button).center(), AGENDA);
            println!("{button:<12} on {date}  -> added, date box {}", app.new_oneoff_date);
            assert_eq!(app.cfg.one_off_items.last().unwrap().date, date);
            assert_eq!(app.new_oneoff_date, "2026-12-07");
        }

        // Cashdays stays open in the tray past midnight.
        app.set_today(CivilDate::new(2026, 12, 8).unwrap());
        println!("Midnight, date not changed  -> date box {}", app.new_oneoff_date);
        assert_eq!(app.new_oneoff_date, "2026-12-08");
        app.new_oneoff_date = "2026-12-20".into();
        app.set_today(CivilDate::new(2026, 12, 9).unwrap());
        println!("Midnight, Dec 20 typed      -> date box {}", app.new_oneoff_date);
        assert_eq!(app.new_oneoff_date, "2026-12-20");
    }

    #[test]
    fn transfers_can_be_ticked_and_an_account_checked_with_the_bank() {
        const TAB: Draw = FinanceGuiApp::draw_tab;
        // Main $1,000 and Savings $500 from Oct 1. Today is Dec 7.
        let ctx = quiet_ctx();
        let mut cfg = two_accounts();
        cfg.yearly_payments.clear();
        cfg.anchor_date = Some("2026-10-01".into());
        cfg.one_off_items = vec![oneoff("Old bill", -10_000, "2026-10-20"), oneoff("Groceries", -4_210, "2026-12-05"), oneoff("Next week", -900, "2026-12-14")];
        cfg.transfers = vec![TransferRule {
            name: "Rainy day".into(), from_account: "main".into(), to_account: "savings".into(), amount: 20_000, date: "2026-12-04".into(),
        }];
        let mut app = make_app(cfg);
        app.tab = Tab::Transactions;
        let see = |app: &mut FinanceGuiApp| { frame(&ctx, app, vec![], TAB); frame(&ctx, app, vec![], TAB) };
        let press = |app: &mut FinanceGuiApp, text: &str| { let t = see(app); click(&ctx, app, find(&t, text).center(), TAB); see(app) };
        let tick = |app: &mut FinanceGuiApp, text: &str| {
            let t = see(app);
            let at = egui::pos2(find(&t, "Cleared").min.x + 8.0, find(&t, text).center().y);
            click(&ctx, app, at, TAB);
            see(app)
        };
        let line = |t: &[(String, egui::Rect)], with: &str| t.iter().find(|(s, _)| s.contains(with)).map(|(s, _)| s.clone()).unwrap_or_else(|| panic!("no {with:?} in {t:?}"));

        // All accounts lists both sides.
        let t = see(&mut app);
        find(&t, "Transfer to Savings: Rainy day");
        find(&t, "Transfer from Main: Rainy day");
        let list = (app.tx_from_buf.clone(), app.tx_to_buf.clone());

        let t = press(&mut app, "Check with bank");
        assert_eq!(app.transaction_filter_account_id.as_deref(), Some("main"));
        assert!(has(&t, "Old bill") && has(&t, "Transfer to Savings: Rainy day") && !has(&t, "Next week") && !has(&t, "Transfer from Main: Rainy day"));
        println!("Opened: {}", line(&t, "Not ticked yet"));
        let t = see(&mut app);
        click(&ctx, &mut app, find(&t, "balance now").center(), TAB);
        frame(&ctx, &mut app, vec![egui::Event::Text("657.90".into())], TAB);
        println!("  {} / {}", line(&see(&mut app), "Off by"), line(&see(&mut app), "adds up to exactly"));
        let t = press(&mut app, "Tick the 1 dated before 2026-11-27");
        println!("Ticked the old one: {}", line(&t, "Off by"));
        press(&mut app, "Undo those 1 ticks");
        assert!(app.cfg.cleared_transactions.is_empty());
        press(&mut app, "Tick the 1 dated before 2026-11-27");
        let t = tick(&mut app, "Transfer to Savings: Rainy day");
        assert!(app.needs_save);
        println!("Ticked the transfer: {}\n  {}", line(&t, "Off by"), line(&t, "exactly this amount"));
        assert_eq!(line(&t, "Off by"), "Off by $42.10 (the bank has less)");
        assert!(line(&t, "exactly this amount").contains("Groceries on 2026-12-05"));
        assert!(has(&t, "Transfer to Savings: Rainy day"), "a row ticked just now stays in the list");
        let t = tick(&mut app, "Groceries");
        println!("Ticked the groceries: {}", line(&t, "Matches"));
        find(&t, "Matches");
        find(&t, "Everything through today is ticked.");
        assert_eq!(app.cfg.cleared_transactions.len(), 3);

        press(&mut app, "Close bank check");
        assert_eq!((app.tx_from_buf.clone(), app.tx_to_buf.clone()), list, "the list is back as it was");
        assert!(!app.tx_hide_cleared && app.transaction_filter_account_id.is_none());
        let saved = serde_json::to_string(&app.cfg).unwrap();
        assert!(!saved.contains("65790") && !saved.contains("657.9"), "the bank's balance is never saved");
    }

    #[test]
    fn a_search_in_one_account_tells_of_matches_in_others() {
        const TX: Draw = FinanceGuiApp::draw_transactions_tab;
        let ctx = quiet_ctx();
        let mut cfg = two_accounts();
        cfg.one_off_items.push(oneoff("Phone bill", -4_000, "2026-12-09"));
        cfg.one_off_items.push(oneoff("Groceries", -6_000, "2026-12-09"));
        for (name, date) in [("Phone case", "2026-12-10"), ("New phone", "2026-12-12"), ("Dentist", "2026-12-12")] {
            cfg.one_off_items.push(OneOffItem { account_id: "savings".into(), ..oneoff(name, -1_000, date) });
        }
        let mut app = make_app(cfg);
        let look = |app: &mut FinanceGuiApp, what: &str, account: Option<&str>, search: &str| {
            app.transaction_filter_account_id = account.map(String::from);
            app.tx_search = search.into();
            frame(&ctx, app, vec![], TX);
            let texts = frame(&ctx, app, vec![], TX);
            let line = texts.iter().map(|(t, _)| t.clone()).find(|t| t.contains("more in other"));
            println!("{what:<36} -> {}", line.as_deref().unwrap_or("no line"));
            assert_eq!(line.is_some(), has(&texts, "Show all"));
            (line, texts)
        };
        assert_eq!(look(&mut app, "Main, no search", Some("main"), "").0, None);
        assert_eq!(look(&mut app, "Main, \"groceries\" (only in Main)", Some("main"), "groceries").0, None);
        assert_eq!(look(&mut app, "All accounts, \"phone\"", None, "phone").0, None);
        assert_eq!(look(&mut app, "Main, \"dentist\" (only in Savings)", Some("main"), "dentist").0.unwrap(), "1 more in other accounts");

        // A hidden cleared match isn't counted, because Show all wouldn't list it either.
        let keys: Vec<String> = keyed_items_on_date_lenient(&app.cfg, CivilDate::new(2026, 12, 10).unwrap())
            .0.into_iter().map(|(_, k)| k).collect();
        assert_eq!(keys.len(), 1);
        app.cfg.cleared_transactions.push(keys[0].clone());
        app.tx_hide_cleared = true;
        assert_eq!(look(&mut app, "Main, \"phone\", one cleared and hidden", Some("main"), "phone").0.unwrap(), "1 more in other accounts");
        app.tx_hide_cleared = false;

        // Only the From/To range counts.
        let to = std::mem::replace(&mut app.tx_to_buf, "2026-12-10".into());
        assert_eq!(look(&mut app, "Main, \"phone\", up to Dec 10", Some("main"), "phone").0.unwrap(), "1 more in other accounts");
        app.tx_to_buf = to;

        let (line, texts) = look(&mut app, "Main, \"phone\"", Some("main"), "phone");
        assert_eq!(line.unwrap(), "2 more in other accounts");
        assert!(has(&texts, "Phone bill") && !has(&texts, "New phone"));
        click(&ctx, &mut app, find(&texts, "Show all").center(), TX);
        let texts = frame(&ctx, &mut app, vec![], TX);
        assert_eq!(app.transaction_filter_account_id, None);
        assert_eq!(app.tx_search, "phone");
        for name in ["Phone bill", "Phone case", "New phone"] {
            find(&texts, name);
        }
        assert!(!has(&texts, "Show all") && !has(&texts, "Dentist"));
        println!("Clicked Show all: All accounts, search kept, all 3 phone rows listed");
    }

    #[test]
    fn settings_shows_the_update_buttons_only_when_they_work() {
        use crate::updates::{Source, State, Updater};
        const SETTINGS: Draw = FinanceGuiApp::draw_updates_setting;
        let ctx = quiet_ctx();
        let online = || Source::Online { branch: "next".into() };
        for (what, source, state, check, restart) in [
            ("cargo run", Source::NotFlatpak, State::Idle, false, false),
            ("Built on this computer", Source::LocalFlatpak, State::Idle, false, false),
            ("From the web", online(), State::Idle, true, false),
            ("Checking", online(), State::Working(0), true, false),
            ("Newest already", online(), State::UpToDate, true, false),
            ("New version installed", online(), State::Installed, true, true),
            ("No internet", online(), State::Failed("Couldn't reach it".into()), true, false),
        ] {
            let mut app = make_app(two_accounts());
            app.updater = Updater::new(source);
            app.updater.set(state);
            let texts = frame(&ctx, &mut app, vec![], SETTINGS);
            let got = (has(&texts, "Check for updates"), has(&texts, "Restart to update"));
            println!("{what:<24} -> Check button: {:<5} Restart button: {}", got.0, got.1);
            assert_eq!(got, (check, restart));
            assert!(texts.iter().any(|(t, _)| t.starts_with("Cashdays 0.")));
        }
    }

    #[test]
    fn restarting_saves_and_backs_up_first() {
        let mut app = make_app(two_accounts());
        let dir = std::env::temp_dir().join(format!("cashdays_restart_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        app.config_path = dir.join("finance_config.json").to_string_lossy().into_owned();
        app.write_config();
        let backups = || {
            std::fs::read_dir(crate::backup::backup_dir(&dir.join("finance_config.json").to_string_lossy()))
                .map(|d| d.flatten().map(|f| std::fs::read_to_string(f.path()).unwrap()).collect::<Vec<_>>())
                .unwrap_or_default()
        };

        app.cfg.one_off_items.push(oneoff("Typed just now", -1_000, "2026-12-09"));
        app.ready_to_restart().unwrap();
        let file = std::fs::read_to_string(&app.config_path).unwrap();
        println!("Unsaved edit: saved {}, in the backup {}", file.contains("Typed just now"), backups()[0].contains("Typed just now"));
        assert!(file.contains("Typed just now") && backups().len() == 1 && backups()[0].contains("Typed just now"));

        // The phone changed the file too, and there is an unsaved edit here: ask first.
        std::fs::write(&app.config_path, file.replace("Typed just now", "From the phone")).unwrap();
        app.cfg.one_off_items.push(oneoff("Another", -2_000, "2026-12-10"));
        let why = app.ready_to_restart().unwrap_err();
        println!("Changed in both places: {why}");
        assert!(why.starts_with("Not restarted.") && backups().len() == 1);
        assert!(std::fs::read_to_string(&app.config_path).unwrap().contains("From the phone"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn daily_balances_leaves_out_the_tags() {
        use crate::rules::{FixedPaymentRule, MonthlyIncomeRule};
        let mut cfg = two_accounts();
        cfg.fixed_payments.push(FixedPaymentRule {
            account_id: "main".into(), name: "Rent".into(), amount: 30_000, day_of_month: 10,
            from_date: None, to_date: None, skip_dates: vec![],
        });
        cfg.monthly_incomes.push(MonthlyIncomeRule {
            account_id: "main".into(), name: "Pension".into(), amount: 90_000, day_of_month: 10,
            from_date: None, to_date: None,
        });
        cfg.one_off_items.push(oneoff("Groceries [weekly]", -6_000, "2026-12-10"));
        cfg.one_off_items.push(oneoff("[Gift] Aunt May", 2_000, "2026-12-10"));
        cfg.transfers.push(TransferRule {
            name: "Save".into(), from_account: "main".into(), to_account: "savings".into(),
            amount: 5_000, date: "2026-12-10".into(),
        });
        let ctx = quiet_ctx();
        let mut app = make_app(cfg);
        for (show, want) in [
            (Some("main"), "Pension (+900.00); Rent (-300.00); Groceries [weekly] (-60.00); [Gift] Aunt May (+20.00); Transfer to Savings (-50.00)"),
            (Some("savings"), "Transfer from Main (+50.00)"),
            (None, "Pension [Main] (+900.00); Rent [Main] (-300.00); Groceries [weekly] [Main] (-60.00); [Gift] Aunt May [Main] (+20.00); Transfer Main to Savings (50.00)"),
        ] {
            app.balance_filter_account_id = show.map(String::from);
            frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_balances_tab);
            let texts = frame(&ctx, &mut app, vec![], FinanceGuiApp::draw_balances_tab);
            let squash = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
            let row = texts.iter().map(|(t, _)| squash(t)).find(|t| t.contains("Transfer ")).unwrap();
            println!("Dec 10, {:<12} -> {row}", show.unwrap_or("all accounts"));
            assert_eq!(row, want);
        }
    }

    #[test]
    fn daily_balances_shows_the_lowest_balance_this_month() {
        // The line and whether it is red.
        let line = |cfg: &FinanceConfig, all: bool| -> (String, bool) {
            let mut app = make_app(cfg.clone());
            if all {
                app.balance_filter_account_id = None;
            }
            let texts = frame(&quiet_ctx(), &mut app, vec![], FinanceGuiApp::draw_balances_tab);
            assert!(!texts.iter().any(|(t, _)| t.contains("drop below")));
            let found: Vec<String> =
                texts.into_iter().map(|(t, _)| t).filter(|t| t.contains("Lowest ")).collect();
            assert_eq!(found.len(), 1, "{found:?}");
            (found[0].trim_start_matches("⚠ ").to_string(), found[0].starts_with('⚠'))
        };
        // Today is Dec 7. Low on Dec 3 to Dec 4, which is over, then $700 from Dec 20.
        let mut cfg = two_accounts();
        cfg.one_off_items.push(oneoff("Repair", -90_000, "2026-12-03"));
        cfg.one_off_items.push(oneoff("Refund", 90_000, "2026-12-05"));
        let quiet = cfg.clone();
        cfg.one_off_items.push(oneoff("Tires", -30_000, "2026-12-20"));
        let mut short = cfg.clone();
        short.days_ahead = 3;
        let mut warn = cfg.clone();
        warn.low_balance_threshold = 80_000;
        let mut minus = cfg.clone();
        minus.one_off_items.push(oneoff("Roof", -80_000, "2026-12-28"));
        let mut january = cfg.clone();
        january.one_off_items.push(oneoff("Roof", -80_000, "2027-01-02"));
        for (what, cfg, all, want, red) in [
            ("Nothing ahead", &quiet, false, "Lowest balance this month: $1000.00 on 2026-12-07 (today)", false),
            ("$300 out on Dec 20", &cfg, false, "Lowest balance this month: $700.00 on 2026-12-20", false),
            ("The same, Days Ahead 3", &short, false, "Lowest balance this month: $700.00 on 2026-12-20", false),
            ("The same, Warn below $800", &warn, false, "Lowest balance this month: $700.00 on 2026-12-20", true),
            ("Overdrawn on Dec 28", &minus, false, "Lowest balance this month: -$100.00 on 2026-12-28", true),
            ("Lower in January", &january, false, "Lowest balance this month: $700.00 on 2026-12-20", false),
            ("All accounts", &cfg, true, "Lowest total this month: $1200.00 on 2026-12-20", false),
        ] {
            let (text, is_red) = line(cfg, all);
            println!("{what:<26} -> {text}{}", if is_red { "  [red]" } else { "" });
            assert_eq!((text.as_str(), is_red), (want, red));
        }
    }

    #[test]
    fn daily_balances_shows_the_last_balance_next_month_beside_the_lowest() {
        // Today is Dec 7. $700 from Dec 20, $-100 on Jan 2, then pay on Jan 15.
        let mut cfg = two_accounts();
        cfg.one_off_items.push(oneoff("Tires", -30_000, "2026-12-20"));
        cfg.one_off_items.push(oneoff("Roof", -80_000, "2027-01-02"));
        let mut paid = cfg.clone();
        paid.one_off_items.push(oneoff("Pay", 200_000, "2027-01-15"));
        paid.one_off_items.push(oneoff("February", -1_000, "2027-02-01"));
        let mut warn = paid.clone();
        warn.low_balance_threshold = 80_000;
        for (what, cfg, all, want) in [
            ("Main", &paid, false, ["Lowest balance this month: $700.00 on 2026-12-20", "Last balance next month: $1900.00 on 2027-01-31"]),
            ("All accounts", &paid, true, ["Lowest total this month: $1200.00 on 2026-12-20", "Last total next month: $2400.00 on 2027-01-31"]),
            ("Warn below $800", &warn, false, ["⚠ Lowest balance this month: $700.00 on 2026-12-20", "Last balance next month: $1900.00 on 2027-01-31"]),
            ("No pay in January", &cfg, false, ["Lowest balance this month: $700.00 on 2026-12-20", "⚠ Last balance next month: -$100.00 on 2027-01-31"]),
        ] {
            let mut app = make_app(cfg.clone());
            if all {
                app.balance_filter_account_id = None;
            }
            let texts = frame(&quiet_ctx(), &mut app, vec![], FinanceGuiApp::draw_balances_tab);
            let line: Vec<_> = texts.into_iter().filter(|(t, _)| t.contains(" this month: ") || t.contains(" next month: ")).collect();
            println!("{what:<18} -> {}", line.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join("   |   "));
            assert_eq!(line.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), want);
            assert!((line[0].1.min.y - line[1].1.min.y).abs() < 1.0, "on the same line: {line:?}");
            assert!(line[0].1.max.x < line[1].1.min.x, "beside each other: {line:?}");
        }
    }

    #[test]
    fn fix_3_delete_all_transactions_asks_backs_up_and_keeps_the_rules() {
        let ctx = quiet_ctx();
        let mut cfg = FinanceConfig::default();
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.accounts[0].starting_balance = 100_000;
        cfg.accounts.push(AccountInfo { id: "savings".into(), name: "Savings".into(), starting_balance: 50_000 });
        cfg.one_off_items = vec![
            oneoff("Repair", -20_000, "2026-12-03"),
            oneoff("Gift", 5_000, "2026-12-20"),
        ];
        cfg.transfers = vec![TransferRule {
            name: "Save".into(),
            from_account: "main".into(),
            to_account: "savings".into(),
            amount: 10_000,
            date: "2026-12-04".into(),
        }];
        cfg.social_security_incomes.push(SocialSecurityRule {
            account_id: "main".into(),
            name: "SSDI".into(),
            amount: 250_000,
            birth_day: 5,
            from_date: None,
            to_date: None,
            payment_day_override: None,
        });
        // The Dec 1 paycheck counts only because it is marked cleared.
        cfg.deposits_wait_since = Some("2026-12-01".into());
        let mut want_rules = cfg.clone();
        let d1 = CivilDate::new(2026, 12, 1).unwrap();
        for (_, key) in keyed_items_on_date_lenient(&cfg, d1).0 {
            cfg.cleared_transactions.push(key);
        }
        let d3 = CivilDate::new(2026, 12, 3).unwrap();
        for (_, key) in keyed_items_on_date_lenient(&cfg, d3).0 {
            cfg.cleared_transactions.push(key.clone());
            cfg.dismissed_reminders.push(key);
        }
        let rule_keys: Vec<String> =
            cfg.cleared_transactions.iter().filter(|k| !k.contains("[One-Off")).cloned().collect();
        assert!(!rule_keys.is_empty());

        let mut app = make_app(cfg.clone());
        app.save_config();
        let before = app.balances_today(&app.cfg).unwrap();
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        find(&texts, "(2 one-offs, 1 transfer)");
        click(&ctx, &mut app, find(&texts, "Delete All Transactions").center(), AGENDA);
        frame(&ctx, &mut app, vec![], AGENDA);
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        assert_eq!(app.cfg.one_off_items.len(), 2, "nothing is deleted before the answer");
        let main_now = fmt_dollars(before[0]);
        let main_after = fmt_dollars(before[0] + 30_000);
        println!("Dialog: Main now {main_now}, after deleting {main_after}; Savings $600.00 -> $500.00");
        for t in [main_now.as_str(), main_after.as_str(), "$600.00", "$500.00"] {
            assert!(has(&texts, t), "{t} shown");
        }

        // Cancel leaves everything.
        click(&ctx, &mut app, find(&texts, "Cancel").center(), AGENDA);
        assert_eq!((app.cfg.one_off_items.len(), app.cfg.transfers.len()), (2, 1));
        println!("Cancel: still 2 one-offs and 1 transfer");

        // Yes deletes them, and only them.
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "Delete All Transactions").center(), AGENDA);
        frame(&ctx, &mut app, vec![], AGENDA);
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "Yes, delete them all").center(), AGENDA);
        println!("Yes: {}", app.status_msg);
        assert_eq!(app.balances_today(&app.cfg).unwrap(), [before[0] + 30_000, 50_000]);
        want_rules.one_off_items.clear();
        want_rules.transfers.clear();
        want_rules.cleared_transactions = rule_keys;
        let mut got = app.cfg.clone();
        got.version = want_rules.version;
        got.reminders_since = want_rules.reminders_since.clone();
        got.reminder_dismissed_year = want_rules.reminder_dismissed_year;
        assert_eq!(got, want_rules, "accounts, rules, Social Security and their cleared marks stay");
        println!("Kept: 2 accounts, every rule, Social Security, the paycheck's cleared mark");

        let backups = crate::backup::list_backups(&app.config_path);
        let kept = crate::backup::read_backup(&backups[0].path).unwrap();
        assert_eq!((kept.one_off_items.len(), kept.transfers.len()), (2, 1));
        println!("Backup {} still has all 3", backups[0].name);
        let saved = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(!saved.contains("Repair"));
    }

    #[test]
    fn fix_3_nothing_is_deleted_when_the_backup_fails_or_saving_is_blocked() {
        let mut cfg = two_accounts();
        cfg.one_off_items.push(oneoff("Repair", -20_000, "2026-12-03"));
        // A file where the backups folder should be, so no backup can be made.
        let mut app = make_app(cfg.clone());
        app.save_config();
        std::fs::write(crate::backup::backup_dir(&app.config_path), "in the way").unwrap();
        app.delete_all_transactions();
        println!("Backup impossible: {}", app.status_msg);
        assert_eq!(app.cfg.one_off_items.len(), 1);
        assert!(app.status_msg.starts_with("Nothing was deleted"));

        let mut app = make_app(cfg);
        app.save_config();
        app.external_change = true;
        app.delete_all_transactions();
        println!("Changed by another window: {}", app.status_msg);
        assert_eq!(app.cfg.one_off_items.len(), 1);
        assert!(app.status_msg.starts_with("Nothing was deleted"));
    }

    #[test]
    fn fix_4_the_newest_account_is_at_the_top_under_the_new_box() {
        let ctx = quiet_ctx();
        let mut app = make_app(two_accounts());
        open(&ctx, &mut app, "Accounts");
        app.new_account_name = "Vacation".into();
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "+ Add Account").center(), AGENDA);
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        let y = |t: &str| find(&texts, t).min.y;
        println!(
            "Top to bottom: Add box y={:.0}, Vacation y={:.0}, Savings y={:.0}, Main y={:.0}",
            y("+ Add Account"), y("Vacation"), y("Savings"), y("Main")
        );
        assert!(y("+ Add Account") < y("Vacation") && y("Vacation") < y("Savings"));
        // "Main" is also in the "Adding new rules to" box at the top, so take the last one.
        let main = texts.iter().filter(|(t, _)| t == "Main").map(|(_, r)| r.min.y).fold(0.0, f32::max);
        assert!(y("Savings") < main);
        // The saved order, and with it the column order on Daily Balances, doesn't change.
        let names: Vec<&str> = app.cfg.accounts.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Main", "Savings", "Vacation"]);
    }

    #[test]
    fn fix_5_scroll_bars_stand_out_in_both_themes() {
        // WCAG contrast ratio of two colors. 3 is the usual minimum for controls.
        fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
            let lum = |c: egui::Color32| {
                let f = |v: u8| {
                    let v = v as f32 / 255.0;
                    if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
                };
                0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
            };
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        for (name, theme) in [("Dark", ThemeChoice::Dark), ("Light", ThemeChoice::Light)] {
            let mut cfg = two_accounts();
            cfg.theme = theme;
            let mut app = make_app(cfg);
            let ctx = quiet_ctx();
            for _ in 0..2 {
                frame(&ctx, &mut app, vec![], |app, ui| app.apply_font_scale(ui.ctx()));
            }
            let style = ctx.style();
            let (s, v) = (&style.spacing.scroll, &style.visuals);
            let handle = v.widgets.inactive.fg_stroke.color;
            let (on_page, on_strip) =
                (contrast(handle, v.panel_fill), contrast(handle, v.extreme_bg_color));
            println!(
                "{name:<5}: {} px wide, always shown: {}, contrast {on_page:.1} to 1 (3 is the minimum)",
                s.bar_width, !s.floating
            );
            assert!(!s.floating && s.foreground_color && s.bar_width >= 12.0);
            assert!(on_page >= 4.5 && on_strip >= 4.5);
        }
    }

    #[test]
    fn fix_5_all_accounts_still_scrolls_to_the_last_row_on_both_sides() {
        let mut cfg = two_accounts();
        for i in 0..8 {
            cfg.accounts.push(AccountInfo { id: format!("a{i}"), name: format!("Extra {i}"), starting_balance: 0 });
        }
        for d in 8..=31 {
            cfg.one_off_items.push(oneoff("Daily", -100, &format!("2026-12-{d:02}")));
        }
        let mut app = make_app(cfg);
        app.balance_filter_account_id = None;
        let ctx = quiet_ctx();
        ctx.style_mut(|s| s.spacing.scroll = scroll_bars());
        let draw: Draw = FinanceGuiApp::draw_balances_tab;
        for _ in 0..5 {
            frame_wh(&ctx, &mut app, vec![], draw, 900.0, 400.0);
        }
        let over = egui::Event::PointerMoved(egui::pos2(700.0, 250.0));
        for _ in 0..60 {
            let wheel = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -200.0),
                modifiers: egui::Modifiers::NONE,
            };
            frame_wh(&ctx, &mut app, vec![over.clone(), wheel], draw, 900.0, 400.0);
        }
        for _ in 0..20 {
            frame_wh(&ctx, &mut app, vec![], draw, 900.0, 400.0);
        }
        let texts = frame_wh(&ctx, &mut app, vec![], draw, 900.0, 400.0);
        let date = find(&texts, "2026-12-31").center().y;
        // Main's own balance that day: $1,000 less 24 daily dollars.
        let bal = find(&texts, "$976.00").center().y;
        println!("Scrolled to the end: the Dec 31 date is at y={date:.0}, Main's balance at y={bal:.0}");
        assert!((date - bal).abs() < 4.0, "both halves line up");
        assert!(date < 400.0, "the last row can be seen");
    }

    #[test]
    fn fix_6_the_journal_shows_the_end_of_day_balance_of_each_account_that_changed() {
        let ctx = quiet_ctx();
        let mut cfg = two_accounts();
        cfg.deposits_wait_since = Some("2026-12-01".into());
        cfg.one_off_items = vec![
            oneoff("Mortgage", -60_000, "2026-12-15"),
            oneoff("Check", 7_000, "2026-12-05"), // date has come, not cleared: waiting
            oneoff("Rent", -30_000, "2026-12-20"),
        ];
        cfg.transfers = vec![TransferRule {
            name: "Save".into(),
            from_account: "main".into(),
            to_account: "savings".into(),
            amount: 20_000,
            date: "2026-12-15".into(),
        }];
        cfg.low_balance_threshold = 5_000;
        let mut app = make_app(cfg);
        app.cfg.calendar_journal = true;
        let draw: Draw = FinanceGuiApp::draw_calendar_tab;

        // What the page shows, line by line.
        let lines = |texts: &[(String, egui::Rect)]| -> Vec<String> {
            let mut rows: Vec<(f32, Vec<(f32, String)>)> = Vec::new();
            for (t, r) in texts {
                let y = r.center().y;
                match rows.iter_mut().find(|(ry, _)| (*ry - y).abs() < 4.0) {
                    Some((_, v)) => v.push((r.min.x, t.clone())),
                    None => rows.push((y, vec![(r.min.x, t.clone())])),
                }
            }
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
            rows.into_iter()
                .map(|(_, mut v)| {
                    v.sort_by(|a, b| a.0.total_cmp(&b.0));
                    v.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join(" | ")
                })
                .collect()
        };
        let texts = frame(&ctx, &mut app, vec![], draw);
        let page = lines(&texts);
        page.iter().for_each(|l| println!("  {l}"));
        for want in [
            "Check (waiting to clear) | +$70.00 | Main",
            "End of day | $1000.00 | Main", // Dec 5: the waiting deposit isn't counted
            "End of day | $200.00 | Main",
            "End of day | $700.00 | Savings",
            "End of day | -$100.00 | Main",
        ] {
            assert!(page.iter().any(|l| l == want), "missing: {want}");
        }
        // Savings had nothing on Dec 20, so it isn't repeated there.
        assert_eq!(page.iter().filter(|l| l.contains("End of day")).count(), 4);

        // The same numbers as Daily Balances, for every day of the month.
        let rows = project_total_balances(&app.cfg, app.today, app.anchor_start(), 30).unwrap();
        let month = app.journal_balances().unwrap();
        assert_eq!(month.len(), 31);
        assert!(month.iter().zip(&rows).all(|((d, b), r)| *d == r.date && *b == r.account_balances));
        println!("All 31 days match Daily Balances");

        // Clearing the deposit counts it right away.
        let key = keyed_items_on_date_lenient(&app.cfg, CivilDate::new(2026, 12, 5).unwrap()).0[0].1.clone();
        app.cfg.cleared_transactions.push(key);
        let page = lines(&frame(&ctx, &mut app, vec![], draw));
        assert!(page.iter().any(|l| l == "End of day | $1070.00 | Main"));
        assert!(!page.iter().any(|l| l.contains("waiting to clear")));
        println!("Check marked cleared: Dec 5 ends at $1070.00");
        let _ = today();
    }

    #[test]
    fn fix_6_no_balances_before_the_anchor_date_or_with_a_bad_date() {
        let ctx = quiet_ctx();
        let draw: Draw = FinanceGuiApp::draw_calendar_tab;
        let mut cfg = two_accounts();
        cfg.anchor_date = Some("2026-12-10".into());
        cfg.one_off_items = vec![
            oneoff("Old", -1_000, "2026-12-05"),
            oneoff("New", -1_000, "2026-12-12"),
        ];
        let mut app = make_app(cfg);
        app.cfg.calendar_journal = true;
        let texts = frame(&ctx, &mut app, vec![], draw);
        let n = texts.iter().filter(|(t, _)| t == "End of day").count();
        println!("Anchor Date Dec 10: bills on Dec 5 and Dec 12, {n} balance shown");
        assert_eq!(n, 1);
        assert!(has(&texts, "$990.00") && has(&texts, "Old"));

        app.cfg.one_off_items[0].date = "2026-13-45".into();
        let texts = frame(&ctx, &mut app, vec![], draw);
        let note = texts.iter().find(|(t, _)| t.contains("bad date")).expect("a note");
        println!("Bad date: \"{}\"", note.0.replace('\n', " "));
        assert!(has(&texts, "New"), "the journal itself still works");
        assert!(!has(&texts, "End of day"));

        // Far months stay quick and say why there are none.
        app.cfg.one_off_items.clear();
        app.cal_year = 2126;
        let texts = frame(&ctx, &mut app, vec![], draw);
        assert!(texts.iter().any(|(t, _)| t.contains("up to 10 years ahead")));
        println!("Year 2126: says balances are shown up to 10 years ahead");
    }
}

/// The data file is also changed from outside, for example by a phone through Syncthing.
#[cfg(test)]
mod outside_change_tests {
    use super::v017_tests::make_app;
    use super::*;

    fn marks(path: &str) -> Vec<String> {
        let raw = std::fs::read_to_string(path).unwrap();
        crate::rules::parse_config_text(&raw, path).unwrap().cfg.cleared_transactions
    }

    /// Saves `cfg` with one more cleared mark, the way another program would.
    fn phone_clears(app: &FinanceGuiApp, mark: &str) {
        let raw = std::fs::read_to_string(&app.config_path).unwrap();
        let mut cfg = crate::rules::parse_config_text(&raw, "file").unwrap().cfg;
        cfg.cleared_transactions.push(mark.to_string());
        let text = serde_json::to_string_pretty(&cfg).unwrap();
        crate::storage::write_atomic(&app.config_path, &text).unwrap();
    }

    #[test]
    fn a_change_that_just_arrived_is_not_saved_over() {
        let mut app = make_app(FinanceConfig::default());
        app.save_config();
        // The window has just looked at the file, so its 2-second check won't look again yet.
        app.last_disk_check = std::time::Instant::now();
        phone_clears(&app, "from the phone");
        app.poll_external_change();
        assert!(!app.external_change, "the regular check is still waiting");

        app.cfg.cleared_transactions.push("from the desktop".into());
        app.needs_save = true;
        app.save_config();
        println!("Phone clears one, desktop clears another right after:");
        println!("  in the file: {:?}", marks(&app.config_path));
        println!("  desktop says: {}", app.status_msg);
        assert_eq!(marks(&app.config_path), ["from the phone"], "the phone's mark is still there");
        assert!(app.external_change && app.needs_save, "Reload / Keep mine is shown");

        app.reload_config();
        println!("  after Reload, the desktop has: {:?}", app.cfg.cleared_transactions);
        assert_eq!(app.cfg.cleared_transactions, ["from the phone"]);
        app.cfg.cleared_transactions.push("from the desktop".into());
        app.save_config();
        println!("  ticked again and saved: {:?}", marks(&app.config_path));
        assert_eq!(marks(&app.config_path), ["from the phone", "from the desktop"]);
    }

    #[test]
    fn with_nothing_unsaved_the_change_is_loaded_without_asking() {
        let mut app = make_app(FinanceConfig::default());
        app.save_config();
        app.cfg.calendar_journal = true;
        phone_clears(&app, "from the phone");
        app.look_for_external_change();
        assert!(app.external_change && !app.has_unsaved_edits());
        app.load_outside_change(false);
        println!("Phone clears one, nothing unsaved on the desktop: {}", app.status_msg);
        assert_eq!(app.cfg.cleared_transactions, ["from the phone"]);
        assert!(!app.external_change && !app.has_unsaved_edits());
        assert!(app.cfg.calendar_journal, "Journal view stays as it was");
        // And the window can save again right away.
        app.cfg.cleared_transactions.push("from the desktop".into());
        app.save_config();
        assert_eq!(marks(&app.config_path), ["from the phone", "from the desktop"]);
        println!("Then the desktop clears one: both are in the file");
    }

    #[test]
    fn edits_on_both_sides_still_ask() {
        let mut app = make_app(FinanceConfig::default());
        app.save_config();
        phone_clears(&app, "from the phone");
        // An edit that nothing has flagged as unsaved yet counts too.
        app.cfg.cleared_transactions.push("from the desktop".into());
        app.look_for_external_change();
        app.load_outside_change(false);
        println!("Both changed: nothing is loaded, Reload / Keep mine is shown");
        assert!(app.external_change && app.has_unsaved_edits());
        assert_eq!(app.cfg.cleared_transactions, ["from the desktop"]);
        assert_eq!(marks(&app.config_path), ["from the phone"]);
    }

    #[test]
    fn loading_waits_for_typing_and_open_questions_and_survives_a_half_written_file() {
        let mut app = make_app(FinanceConfig::default());
        app.save_config();
        phone_clears(&app, "from the phone");
        app.look_for_external_change();
        app.tab = Tab::RulesAndGuides;
        app.load_outside_change(true);
        assert!(app.external_change, "waits while a box in Agenda is being typed in");
        app.confirm_delete_transactions = true;
        app.load_outside_change(false);
        assert!(app.external_change, "waits while a question is open");
        app.confirm_delete_transactions = false;

        let whole = std::fs::read_to_string(&app.config_path).unwrap();
        std::fs::write(&app.config_path, &whole[..whole.len() / 2]).unwrap();
        app.load_outside_change(false);
        assert!(app.external_change && app.cfg.cleared_transactions.is_empty());
        app.cfg.cleared_transactions.push("not now".into());
        app.save_config();
        assert_eq!(std::fs::read_to_string(&app.config_path).unwrap().len(), whole.len() / 2);
        app.cfg.cleared_transactions.clear();
        std::fs::write(&app.config_path, &whole).unwrap();
        app.outside_load_failed = None;
        app.load_outside_change(false);
        assert_eq!(app.cfg.cleared_transactions, ["from the phone"]);
        println!("Waits while typing or answering; a half-written file is left alone, then loaded when whole");
    }

    #[test]
    fn the_windows_own_saves_never_ask() {
        let mut app = make_app(FinanceConfig::default());
        for i in 0..5 {
            app.cfg.cleared_transactions.push(format!("mark {i}"));
            app.save_config();
            assert!(!app.external_change);
        }
        assert_eq!(marks(&app.config_path).len(), 5);
        println!("5 saves in a row from the same window: no Reload / Keep mine, all 5 marks saved");
    }
}

/// Editing a paycheck in the Agenda keeps the past ones cleared, typed the way a person does.
#[cfg(test)]
mod edited_rule_tests {
    use super::v017_tests::{click, find, frame, make_app, quiet_ctx};
    use super::*;

    const TAB: fn(&mut FinanceGuiApp, &mut egui::Ui) = FinanceGuiApp::draw_tab;

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// Clicks a box, selects what is in it and types, one letter per frame. After every letter
    /// `check` looks at the app.
    fn retype(
        ctx: &egui::Context,
        app: &mut FinanceGuiApp,
        at: egui::Pos2,
        text: &str,
        check: impl Fn(&FinanceGuiApp, &str),
    ) {
        click(ctx, app, at, TAB);
        frame(ctx, app, vec![], TAB);
        frame(ctx, app, vec![key(egui::Key::A, egui::Modifiers::COMMAND)], TAB);
        for (i, c) in text.char_indices() {
            frame(ctx, app, vec![egui::Event::Text(c.to_string())], TAB);
            check(app, &text[..i + c.len_utf8()]);
        }
        frame(ctx, app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], TAB);
        frame(ctx, app, vec![], TAB);
    }

    #[test]
    fn retyping_a_paychecks_name_and_amount_never_drops_it_from_the_balance() {
        // Today is Dec 7. Main has $1,000 from Dec 1, and a $1,850 pension cleared on Dec 3.
        let mut cfg = FinanceConfig::default();
        cfg.monthly_incomes = vec![MonthlyIncomeRule {
            account_id: "main".into(),
            name: "Pension".into(),
            amount: 185_000,
            day_of_month: 3,
            from_date: None,
            to_date: None,
        }];
        cfg.fixed_payments.clear();
        cfg.biweekly_incomes.clear();
        cfg.one_off_items.clear();
        cfg.transfers.clear();
        cfg.accounts[0].starting_balance = 100_000;
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.deposits_wait_since = Some("2026-12-01".into());
        cfg.cleared_transactions = vec!["2026-12-03|main|[Monthly Income] Pension|185000".into()];
        let mut app = make_app(cfg);
        app.tab = Tab::RulesAndGuides;
        let balance = |app: &FinanceGuiApp| app.balances_today(&app.cfg).unwrap()[0];
        assert_eq!(balance(&app), 285_000);

        let ctx = quiet_ctx();
        let texts = frame(&ctx, &mut app, vec![], TAB);
        click(&ctx, &mut app, find(&texts, "Monthly Income").center(), TAB);
        for _ in 0..30 {
            frame(&ctx, &mut app, vec![], TAB);
        }
        let texts = frame(&ctx, &mut app, vec![], TAB);
        retype(&ctx, &mut app, find(&texts, "Pension").center(), "Teacher pension", |app, typed| {
            assert_eq!(balance(app), 285_000, "after typing {typed:?}");
        });
        assert_eq!(app.cfg.monthly_incomes[0].name, "Teacher pension");
        println!("Name retyped letter by letter: today's balance stayed at $2850.00");

        let texts = frame(&ctx, &mut app, vec![], TAB);
        retype(&ctx, &mut app, find(&texts, "$1850.00").center(), "1900", |_, _| {});
        assert_eq!(app.cfg.monthly_incomes[0].amount, 190_000);
        assert_eq!(balance(&app), 290_000, "the Dec 3 one still counts, at the new amount");
        assert_eq!(app.cfg.cleared_transactions, ["2026-12-03|main|[Monthly Income] Teacher pension|190000"]);
        println!("Amount changed to $1900.00: still cleared, today's balance is $2900.00");
    }
}

#[cfg(test)]
mod outlined_box_tests {
    use super::v017_tests::{frame, make_app, quiet_ctx};
    use super::*;

    fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
        let lum = |c: egui::Color32| {
            let f = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// (fill, line) of the biggest rectangle drawn by one widget.
    fn look(
        ctx: &egui::Context,
        draw: impl Fn(&mut egui::Ui),
    ) -> (egui::Color32, egui::Stroke) {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(Default::default(), |ctx| {
                egui::Area::new("one".into()).fade_in(false).show(ctx, |ui| draw(ui));
            }));
        }
        let rects = out.unwrap().shapes.into_iter().filter_map(|s| match s.shape {
            egui::Shape::Rect(r) => Some(r),
            _ => None,
        });
        let r = rects.max_by(|a, b| a.rect.area().total_cmp(&b.rect.area())).expect("no box drawn");
        (r.fill, r.stroke)
    }

    #[test]
    fn boxes_are_outlined_and_buttons_stay_filled_in_both_themes() {
        for (name, theme) in [("Dark", ThemeChoice::Dark), ("Light", ThemeChoice::Light)] {
            let cfg = FinanceConfig { theme, ..Default::default() };
            let mut app = make_app(cfg);
            let ctx = quiet_ctx();
            for _ in 0..2 {
                frame(&ctx, &mut app, vec![], |app, ui| app.apply_font_scale(ui.ctx()));
            }
            let page = ctx.style().visuals.panel_fill;
            let kinds: [(&str, fn(&mut egui::Ui)); 4] = [
                ("Amount box", |ui| {
                    ui.add_boxed(egui::DragValue::new(&mut 5));
                }),
                ("Text box", |ui| {
                    ui.text_boxed(&mut "Rent".to_string());
                }),
                ("Tick box", |ui| {
                    ui.checkbox_boxed(&mut false, "Hide Net");
                }),
                ("Dropdown", |ui| {
                    egui::ComboBox::from_id_salt("c").selected_text("Main").show_boxed(ui, |_| {});
                }),
            ];
            for (kind, draw) in kinds {
                let (fill, line) = look(&ctx, draw);
                let c = contrast(line.color, page);
                println!(
                    "{name:<5} {kind:<10}: filled: {}, line {} px, contrast {c:.1} to 1 (3 is the minimum)",
                    if fill.a() == 0 { "no" } else { "YES" }, line.width
                );
                assert_eq!(fill.a(), 0);
                assert!(line.width >= 1.0 && c >= 3.0);
            }
            // Drawn right after a box: the normal look must be back.
            let (fill, _) = look(&ctx, |ui| {
                ui.add_boxed(egui::DragValue::new(&mut 5));
                let _ = ui.button("Save All Changes");
            });
            println!("{name:<5} Button    : filled: {}", if fill.a() == 0 { "NO" } else { "yes" });
            assert_eq!(fill, ctx.style().visuals.widgets.inactive.weak_bg_fill);
            assert!(fill.a() > 0);
        }
    }
}

/// Tests for splitting one purchase into parts.
#[cfg(test)]
mod split_tests {
    use super::v017_tests::{click, find, frame, has, make_app, quiet_ctx};
    use super::*;

    type Draw = fn(&mut FinanceGuiApp, &mut egui::Ui);
    const AGENDA: Draw = FinanceGuiApp::draw_rules_and_guides_tab;
    const TX: Draw = FinanceGuiApp::draw_transactions_tab;

    fn part(name: &str, amount: Cents) -> SplitPart {
        SplitPart { name: name.into(), amount }
    }

    /// Main $1,000 from Dec 1, a Walmart trip of $100.00 and a farm stand of $20.00. Today is Dec 7.
    fn walmart(parts: Vec<SplitPart>) -> FinanceConfig {
        let mut cfg = FinanceConfig::default();
        cfg.monthly_incomes.clear();
        cfg.fixed_payments.clear();
        cfg.biweekly_incomes.clear();
        cfg.transfers.clear();
        cfg.anchor_date = Some("2026-12-01".into());
        cfg.accounts[0].starting_balance = 100_000;
        let item = |name: &str, amount, date: &str, parts| OneOffItem {
            account_id: "main".into(), name: name.into(), amount, date: date.into(), parts,
        };
        cfg.one_off_items = vec![
            item("Walmart", -10_000, "2026-12-05", parts),
            item("Farm stand groceries", -2_000, "2026-12-06", Vec::new()),
        ];
        cfg
    }

    fn key(name: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key { key: name, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// Clicks a box and types in it, one letter at a time, over what was there.
    fn type_in(ctx: &egui::Context, app: &mut FinanceGuiApp, pos: egui::Pos2, text: &str) {
        click(ctx, app, pos, AGENDA);
        frame(ctx, app, vec![], AGENDA);
        frame(ctx, app, vec![key(egui::Key::A, egui::Modifiers::COMMAND)], AGENDA);
        for c in text.chars() {
            frame(ctx, app, vec![egui::Event::Text(c.to_string())], AGENDA);
        }
        frame(ctx, app, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], AGENDA);
        frame(ctx, app, vec![], AGENDA);
    }

    #[test]
    fn a_purchase_is_split_in_agenda() {
        let ctx = quiet_ctx();
        let mut app = make_app(walmart(Vec::new()));
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "One-Off Deposits & Withdrawals").center(), AGENDA);
        for _ in 0..30 {
            frame(&ctx, &mut app, vec![], AGENDA);
        }
        // Newest first, so Walmart is the lower of the two.
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        let y = find(&texts, "$100.00").center().y;
        let split = texts.iter().find(|(t, r)| t == "Split" && (r.center().y - y).abs() < 6.0).unwrap().1.center();
        for name in ["Split", "Remove"] {
            for (_, r) in texts.iter().filter(|(t, _)| t == name) {
                assert!(r.max.x < 1100.0, "{name} is inside a window of the usual size");
            }
        }
        click(&ctx, &mut app, split, AGENDA);

        for (i, (name, amount, want)) in [
            ("Groceries", "62.10", "Not split: $37.90 of $100.00"),
            ("Household", "25.40", "Not split: $12.50 of $100.00"),
            ("Toys", "12.50", "All of $100.00 is split"),
            ("Socks", "5", "Parts are $5.00 more than $100.00"),
        ].into_iter().enumerate() {
            if i > 0 {
                let texts = frame(&ctx, &mut app, vec![], AGENDA);
                click(&ctx, &mut app, find(&texts, "+ Part").center(), AGENDA);
            }
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            let label = texts.iter().filter(|(t, _)| t == "Part:").last().unwrap().1;
            type_in(&ctx, &mut app, egui::pos2(label.max.x + 40.0, label.center().y), name);
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            let zero = texts.iter().find(|(t, r)| t == "$0.00" && (r.center().y - label.center().y).abs() < 6.0).unwrap().1;
            type_in(&ctx, &mut app, zero.center(), amount);
            let texts = frame(&ctx, &mut app, vec![], AGENDA);
            println!("Typed {name:<10} {amount:>6} -> {want}");
            assert!(has(&texts, want), "{texts:?}");
        }
        // Take the last one out again with its x.
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        let label = texts.iter().filter(|(t, _)| t == "Part:").last().unwrap().1;
        let x = texts.iter().find(|(t, r)| t == "x" && (r.center().y - label.center().y).abs() < 6.0).unwrap().1.center();
        click(&ctx, &mut app, x, AGENDA);
        assert_eq!(app.cfg.one_off_items[0].parts, [part("Groceries", 6_210), part("Household", 2_540), part("Toys", 1_250)]);
        assert_eq!(app.cfg.one_off_items[0].amount, -10_000, "the total is never changed by its parts");

        // An empty line goes away when the parts are closed.
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        click(&ctx, &mut app, find(&texts, "+ Part").center(), AGENDA);
        assert_eq!(app.cfg.one_off_items[0].parts.len(), 4);
        click(&ctx, &mut app, split, AGENDA);
        let texts = frame(&ctx, &mut app, vec![], AGENDA);
        println!("Closed: the button says Split (3)");
        assert!(has(&texts, "Split (3)") && !has(&texts, "+ Part"));
        assert_eq!(app.cfg.one_off_items[0].parts.len(), 3);
    }

    #[test]
    fn a_search_adds_up_only_the_matching_part() {
        let ctx = quiet_ctx();
        let mut app = make_app(walmart(vec![part("Groceries", 6_210), part("Household", 2_540)]));
        for (search, amount, total) in [
            ("", "-$100.00", None),
            ("groceries", "-$62.10", Some("Withdrawals: -$82.10")),
            ("household", "-$25.40", Some("Withdrawals: -$25.40")),
            ("walmart", "-$100.00", Some("Withdrawals: -$100.00")),
        ] {
            app.tx_search = search.into();
            frame(&ctx, &mut app, vec![], TX);
            let texts = frame(&ctx, &mut app, vec![], TX);
            println!("Search {search:<10?} -> Walmart shows {amount:<8} {}", total.unwrap_or("(no search total)"));
            assert!(has(&texts, amount), "{texts:?}");
            assert_eq!(has(&texts, "of $100.00"), amount != "-$100.00", "the total under it, when only a part counts");
            assert!(has(&texts, "Groceries $62.10, Household $25.40, Not split $12.50"));
            assert!(total.is_none_or(|t| has(&texts, t)), "{texts:?}");
        }
        // Clicking the row, on its second line too, adds up the same amount.
        app.tx_search = "groceries".into();
        let texts = frame(&ctx, &mut app, vec![], TX);
        click(&ctx, &mut app, find(&texts, "Groceries $62.10, Household $25.40, Not split $12.50").center(), TX);
        let texts = frame(&ctx, &mut app, vec![], TX);
        println!("Clicked the row          -> Selected: 1, Expenses: -$62.10");
        assert!(has(&texts, "Selected: 1") && has(&texts, "Expenses: -$62.10"), "{texts:?}");
    }
}
