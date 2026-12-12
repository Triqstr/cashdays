//! Desktop side of bill reminders: the notification sender, the background thread that polls
//! the config file, and the system-tray icon. The logic that decides which bills are due lives
//! in the engine (`finance_cal::reminders`).

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "linux")]
use std::sync::Arc;
use std::time::{Duration, Instant};

use finance_cal::calendar::{local_today_date, CivilDate};
use finance_cal::export::{write_report, RefreshClock};
use finance_cal::reminders::{due_bills, summary_line, HourlyGate, NOTIFY_INTERVAL};
use finance_cal::rules::FinanceConfig;

/// How often the background thread re-reads the config file.
const POLL_INTERVAL: Duration = Duration::from_secs(30);

/// Reads the config for the notifier. This only ever READS. A file from a newer version of
/// Cashdays (or any file that does not parse) gives `None`, so the notifier stays quiet
/// instead of acting on data it does not understand.
fn read_config(path: &str) -> Option<FinanceConfig> {
    let raw = std::fs::read_to_string(path).ok()?;
    crate::rules::parse_config_text(&raw, path).ok().map(|p| p.cfg)
}

#[cfg(target_os = "linux")]
fn send_notification(body: &str, count: usize) {
    let title = if count == 1 {
        "Cashdays: a bill is due"
    } else {
        "Cashdays: bills are due"
    };
    let _ = notify_rust::Notification::new()
        .appname("Cashdays")
        .summary(title)
        .body(body)
        .icon("io.github.Triqstr.Cashdays")
        .show();
}

#[cfg(not(target_os = "linux"))]
fn send_notification(_body: &str, _count: usize) {}

/// Background thread: every 30 seconds re-reads the config file (the app saves changes right
/// away, so a dismissal in the window is noticed here), and sends a desktop notification
/// every hour while any bill is still undismissed. It also rewrites the phone file
/// (`export/lowest_balance.txt`) once an hour and as soon as the date changes: Cashdays
/// usually stays in the tray for days, and the window does not run while it is hidden.
/// `fixed_today` is only set when the app was started with `--today`.
pub fn spawn_notifier(config_path: String, fixed_today: Option<CivilDate>) {
    std::thread::spawn(move || {
        let mut gate = HourlyGate::new(NOTIFY_INTERVAL);
        let mut phone_file = RefreshClock::new();
        loop {
            if let Some(cfg) = read_config(&config_path) {
                let today = fixed_today.unwrap_or_else(local_today_date);
                if phone_file.due(today, Instant::now())
                    && write_report(&config_path, &cfg, today).is_ok()
                {
                    phone_file.written(today, Instant::now());
                }
                let bills = due_bills(&cfg, today);
                // With notifications off the gate sees "no bills", so it resets and
                // notifies right away if they are switched back on.
                let want = cfg.bill_notifications_enabled && !bills.is_empty();
                if gate.due(Instant::now(), want) {
                    send_notification(&summary_line(&bills, today), bills.len());
                }
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    });
}

/// Flags shared between the tray thread and the window.
#[derive(Default)]
pub struct TrayShared {
    /// A tray icon is currently showing. Only then does closing the window hide it
    /// instead of quitting, so the app can never end up running with no way to reach it.
    pub online: AtomicBool,
    pub show_requested: AtomicBool,
    pub quit_requested: AtomicBool,
}

/// 64x64 ARGB32 (network byte order) tray icon made from the app icon.
#[cfg(target_os = "linux")]
fn tray_icon() -> Vec<ksni::Icon> {
    let Ok(img) = eframe::icon_data::from_png_bytes(include_bytes!("../cashdays.png")) else {
        return Vec::new();
    };
    const N: usize = 64;
    let (w, h) = (img.width as usize, img.height as usize);
    if w < N || h < N || img.rgba.len() < w * h * 4 {
        return Vec::new();
    }
    let mut data = Vec::with_capacity(N * N * 4);
    for ty in 0..N {
        for tx in 0..N {
            let (x0, x1) = (tx * w / N, ((tx + 1) * w / N).max(tx * w / N + 1));
            let (y0, y1) = (ty * h / N, ((ty + 1) * h / N).max(ty * h / N + 1));
            let (mut a, mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = (y * w + x) * 4;
                    let alpha = img.rgba[i + 3] as u32;
                    r += img.rgba[i] as u32 * alpha;
                    g += img.rgba[i + 1] as u32 * alpha;
                    b += img.rgba[i + 2] as u32 * alpha;
                    a += alpha;
                    n += 1;
                }
            }
            if a == 0 || n == 0 {
                data.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                data.extend_from_slice(&[(a / n) as u8, (r / a) as u8, (g / a) as u8, (b / a) as u8]);
            }
        }
    }
    vec![ksni::Icon {
        width: N as i32,
        height: N as i32,
        data,
    }]
}

#[cfg(target_os = "linux")]
struct CashdaysTray {
    shared: Arc<TrayShared>,
    ctx: eframe::egui::Context,
    icon: Vec<ksni::Icon>,
}

/// Brings the window back from the tray (or to the front). Used by the tray icon and when
/// Cashdays is started a second time.
pub fn show_window(ctx: &eframe::egui::Context, shared: &TrayShared) {
    shared.show_requested.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

#[cfg(target_os = "linux")]
impl CashdaysTray {
    fn request_show(&self) {
        show_window(&self.ctx, &self.shared);
    }

    fn request_quit(&self) {
        self.shared.quit_requested.store(true, Ordering::SeqCst);
        self.ctx.request_repaint();
        // If the window can't process the request, still quit.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(3));
            std::process::exit(0);
        });
    }
}

#[cfg(target_os = "linux")]
impl ksni::Tray for CashdaysTray {
    fn id(&self) -> String {
        "io.github.Triqstr.Cashdays".into()
    }
    fn title(&self) -> String {
        "Cashdays".into()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icon.clone()
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        self.request_show();
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::*;
        vec![
            StandardItem {
                label: "Show Cashdays".into(),
                activate: Box::new(|t: &mut Self| t.request_show()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|t: &mut Self| t.request_quit()),
                ..Default::default()
            }
            .into(),
        ]
    }
    fn watcher_online(&self) {
        self.shared.online.store(true, Ordering::SeqCst);
    }
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        self.shared.online.store(false, Ordering::SeqCst);
        true
    }
}

/// Starts the tray icon in the background. If the desktop has no tray (or it can't be
/// reached), nothing happens and closing the window quits the app as usual.
pub fn spawn_tray(ctx: eframe::egui::Context, shared: std::sync::Arc<TrayShared>) {
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        use ksni::blocking::TrayMethods;
        let tray = CashdaysTray {
            shared: shared.clone(),
            ctx: ctx.clone(),
            icon: tray_icon(),
        };
        // Inside a Flatpak the app may not own the usual D-Bus name.
        let sandboxed = std::path::Path::new("/.flatpak-info").exists();
        // At login Cashdays often starts before the panel's tray is ready, and then the tray
        // can't be reached yet. Keep trying (often at first, then now and then), so the icon
        // appears as soon as the tray does. Until then closing the window quits, as before.
        let mut tray = Some(tray);
        let started = Instant::now();
        loop {
            let Some(t) = tray.take() else { return };
            match t.disable_dbus_name(sandboxed).spawn() {
                Ok(handle) => {
                    shared.online.store(true, Ordering::SeqCst);
                    let _keep_alive = &handle;
                    loop {
                        std::thread::sleep(Duration::from_secs(3600));
                    }
                }
                Err(_) => {
                    std::thread::sleep(tray_retry_delay(started.elapsed()));
                    tray = Some(CashdaysTray {
                        shared: shared.clone(),
                        ctx: ctx.clone(),
                        icon: tray_icon(),
                    });
                }
            }
        }
    });
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (ctx, shared);
    }
}

/// How long to wait before trying the tray again: every 2 seconds for the first 2 minutes
/// after start (the panel is usually still loading at login), then every 30 seconds.
pub fn tray_retry_delay(since_start: Duration) -> Duration {
    if since_start < Duration::from_secs(120) {
        Duration::from_secs(2)
    } else {
        Duration::from_secs(30)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_is_tried_again_until_it_is_ready() {
        for (secs, want) in [(0, 2), (10, 2), (119, 2), (120, 30), (3600, 30)] {
            let got = tray_retry_delay(Duration::from_secs(secs)).as_secs();
            println!("{secs:>5} s after start: next try in {got} s");
            assert_eq!(got, want);
        }
    }
}
