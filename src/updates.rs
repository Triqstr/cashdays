//! "Check for updates" in Settings.
//!
//! Cashdays has no internet access of its own. It asks Flatpak (through its portal, a service
//! every Flatpak may talk to) to look for a newer version and install it. The running Cashdays
//! keeps working as it is; the new version starts when the person clicks "Restart to update".
//!
//! Updates come from the branch Cashdays was installed from: `stable` (finished releases) or
//! `next` (every improvement as soon as it is pushed). See .github/workflows/flatpak.yml.

use std::path::Path;
use std::sync::{Arc, Mutex};

/// Started this way by "Restart to update": wait for the old Cashdays to close first.
pub const AFTER_UPDATE_FLAG: &str = "--after-update";

/// Flatpak puts this file in the running (old) app once a newer version is installed.
const UPDATED_MARKER: &str = "/app/.updated";

/// Flatpak can't tell the app whether it was offline, so this must not promise more.
const NOTHING_NEWER: &str =
    "No newer version found. (Without internet Flatpak says this too, so check your connection \
     if you expected one.)";

/// The branches that get updates from the web.
const ONLINE_BRANCHES: [&str; 2] = ["stable", "next"];

/// Where this Cashdays came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Installed from the web page, so it can update itself.
    Online { branch: String },
    /// A Flatpak built on this computer.
    LocalFlatpak,
    /// Not a Flatpak (cargo run).
    NotFlatpak,
}

/// Works out the source from the text of `/.flatpak-info` (None when there is no such file).
pub fn source_from(info: Option<&str>) -> Source {
    let Some(info) = info else { return Source::NotFlatpak };
    let branch = info
        .lines()
        .skip_while(|l| l.trim() != "[Instance]")
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .find_map(|l| l.trim().strip_prefix("branch="));
    match branch {
        Some(b) if ONLINE_BRANCHES.contains(&b) => Source::Online { branch: b.to_string() },
        _ => Source::LocalFlatpak,
    }
}

/// "Cashdays 0.1.11, built 2026-12-17 14:50", in this computer's time zone. `built` is in
/// seconds since 1970 and only known for versions built by GitHub.
pub fn version_line(version: &str, built: Option<&str>) -> String {
    let when = built
        .and_then(|b| b.trim().parse::<i64>().ok())
        .and_then(finance_cal::calendar::local_stamp);
    match when {
        Some(w) => format!("Cashdays {version}, built {w}"),
        None => format!("Cashdays {version}"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    /// Looking, or downloading once the percentage is more than 0.
    Working(u32),
    UpToDate,
    /// The new version is installed and starts with the next start.
    Installed,
    Failed(String),
}

impl State {
    /// What to show beside the button.
    pub fn text(&self) -> String {
        match self {
            State::Idle => String::new(),
            State::Working(0) => {
                "Checking... If Flatpak asks whether Cashdays may update itself, click Update."
                    .to_string()
            }
            State::Working(p) => format!("Installing the new version... {p}%"),
            // Flatpak reports the same thing when it can't reach the update page.
            State::UpToDate => NOTHING_NEWER.to_string(),
            State::Installed => "A new version is installed. Restart Cashdays to use it.".to_string(),
            State::Failed(why) => why.clone(),
        }
    }
}

/// One "Progress" message from Flatpak.
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub status: u32,
    pub op: u32,
    pub n_ops: u32,
    pub percent: u32,
    pub error: String,
}

/// What a message means. `marker` is whether the `.updated` file is there. The bool is true
/// when no more messages will come.
pub fn after(p: &Progress, marker: bool) -> (State, bool) {
    match p.status {
        0 => {
            let ops = p.n_ops.max(1);
            let all = (p.op.min(ops - 1) * 100 + p.percent.min(100)) / ops;
            (State::Working(all.min(99)), false)
        }
        // 1: nothing to install. 2: done, but that can be for shared parts only. Either way
        // the marker tells whether a newer Cashdays than the running one is installed.
        1 | 2 if marker => (State::Installed, true),
        1 | 2 => (State::UpToDate, true),
        _ => (State::Failed(explain(&p.error)), true),
    }
}

/// Flatpak's reason in plain words, with the original after it.
fn explain(error: &str) -> String {
    let low = error.to_lowercase();
    let plain = if low.contains("new permissions") {
        "The new version needs a permission this one doesn't have, so it has to be installed \
         from a terminal: flatpak update io.github.Triqstr.Cashdays"
    } else if low.contains("not allowed") || low.contains("permission") {
        "Cashdays isn't allowed to update itself. This allows it: \
         flatpak permission-set flatpak updates io.github.Triqstr.Cashdays yes"
    } else if ["resolve", "connect", "network", "timed out", "timeout", "unreachable"]
        .iter()
        .any(|w| low.contains(w))
    {
        "Couldn't reach the update page. Check the internet connection and try again."
    } else {
        "Couldn't check for updates."
    };
    if error.trim().is_empty() {
        plain.to_string()
    } else {
        format!("{plain} (Flatpak said: {})", error.trim())
    }
}

/// Kept by the window. Cloning shares the same state.
#[derive(Clone)]
pub struct Updater {
    pub source: Source,
    state: Arc<Mutex<State>>,
}

impl Updater {
    pub fn new(source: Source) -> Self {
        Self { source, state: Arc::new(Mutex::new(State::Idle)) }
    }

    pub fn detect() -> Self {
        Self::new(source_from(std::fs::read_to_string("/.flatpak-info").ok().as_deref()))
    }

    pub fn state(&self) -> State {
        let now = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        // Also after an update made in a terminal or by the desktop's software app.
        match now {
            State::Working(_) => now,
            _ if matches!(self.source, Source::Online { .. })
                && Path::new(UPDATED_MARKER).exists() => State::Installed,
            _ => now,
        }
    }

    pub fn set(&self, state: State) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
    }

    /// Asks Flatpak, on a background thread. `changed` is called after every change.
    pub fn check(&self, changed: impl Fn() + Send + 'static) {
        if matches!(self.state(), State::Working(_)) {
            return;
        }
        self.set(State::Working(0));
        let me = self.clone();
        std::thread::spawn(move || {
            let result = portal::update(|p| {
                let (state, last) = after(&p, Path::new(UPDATED_MARKER).exists());
                me.set(state);
                changed();
                last
            });
            if let Err(e) = result {
                me.set(State::Failed(explain(&e)));
            }
            changed();
        });
    }

    /// Starts the newest installed Cashdays. It waits for this one to close.
    pub fn start_new_version(&self) -> Result<(), String> {
        portal::start_newest(&["cashdays", AFTER_UPDATE_FLAG])
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use super::Progress;
    use std::collections::HashMap;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{Fd, OwnedObjectPath, OwnedValue, Value};

    const SERVICE: &str = "org.freedesktop.portal.Flatpak";
    const PATH: &str = "/org/freedesktop/portal/Flatpak";
    const MONITOR: &str = "org.freedesktop.portal.Flatpak.UpdateMonitor";
    /// Start the newest installed version, not the one that is running.
    const LATEST_VERSION: u32 = 1 << 1;

    type Options<'a> = HashMap<&'a str, Value<'a>>;

    fn text(e: zbus::Error) -> String {
        match e {
            zbus::Error::MethodError(name, message, _) => message.unwrap_or_else(|| name.to_string()),
            other => other.to_string(),
        }
    }

    /// Looks for a newer version and installs it. `on` gets every message and returns true
    /// after the last one.
    pub fn update(mut on: impl FnMut(Progress) -> bool) -> Result<(), String> {
        let bus = Connection::session().map_err(text)?;
        let flatpak = Proxy::new(&bus, SERVICE, PATH, SERVICE).map_err(text)?;
        let path: OwnedObjectPath =
            flatpak.call("CreateUpdateMonitor", &(Options::new(),)).map_err(text)?;
        let monitor = Proxy::new(&bus, SERVICE, path, MONITOR).map_err(text)?;
        // Listen first, so that no message is missed.
        let messages = monitor.receive_signal("Progress").map_err(text)?;
        monitor.call::<_, _, ()>("Update", &("", Options::new())).map_err(text)?;
        let mut finished = false;
        for m in messages {
            let body = m.body();
            let info: HashMap<String, OwnedValue> = body.deserialize().map_err(text)?;
            let number = |k: &str| info.get(k).and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
            let word = |k: &str| {
                info.get(k).and_then(|v| <&str>::try_from(v).ok()).unwrap_or("").to_string()
            };
            finished = on(Progress {
                status: number("status"),
                op: number("op"),
                n_ops: number("n_ops"),
                percent: number("progress"),
                error: word("error_message"),
            });
            if finished {
                break;
            }
        }
        let _ = monitor.call::<_, _, ()>("Close", &());
        if finished { Ok(()) } else { Err("Flatpak stopped answering".to_string()) }
    }

    pub fn start_newest(command: &[&str]) -> Result<(), String> {
        fn bytes(s: &str) -> Vec<u8> {
            s.bytes().chain([0]).collect()
        }
        let bus = Connection::session().map_err(text)?;
        let flatpak = Proxy::new(&bus, SERVICE, PATH, SERVICE).map_err(text)?;
        let argv: Vec<Vec<u8>> = command.iter().map(|s| bytes(s)).collect();
        let _pid: u32 = flatpak
            .call(
                "Spawn",
                &(
                    bytes("/"),
                    argv,
                    HashMap::<u32, Fd>::new(),
                    HashMap::<&str, &str>::new(),
                    LATEST_VERSION,
                    Options::new(),
                ),
            )
            .map_err(text)?;
        Ok(())
    }
}

#[cfg(not(target_os = "linux"))]
mod portal {
    pub fn update(_: impl FnMut(super::Progress) -> bool) -> Result<(), String> {
        Err("Updates work only in the Linux Flatpak".to_string())
    }
    pub fn start_newest(_: &[&str]) -> Result<(), String> {
        Err("Updates work only in the Linux Flatpak".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_cashdays_came_from() {
        let info = |branch: &str| {
            format!("[Application]\nname=io.github.Triqstr.Cashdays\nbranch=no\n\n[Instance]\ninstance-id=1\nbranch={branch}\narch=x86_64\n\n[Context]\nshared=ipc;\n")
        };
        for (what, text, want) in [
            ("Installed from the web, next", Some(info("next")), Source::Online { branch: "next".into() }),
            ("Installed from the web, stable", Some(info("stable")), Source::Online { branch: "stable".into() }),
            ("Built on this computer", Some(info("master")), Source::LocalFlatpak),
            ("Unreadable info", Some("junk".to_string()), Source::LocalFlatpak),
            ("cargo run", None, Source::NotFlatpak),
        ] {
            let got = source_from(text.as_deref());
            println!("{what:<32} -> {got:?}");
            assert_eq!(got, want);
        }
    }

    #[test]
    fn flatpaks_messages_in_plain_words() {
        let p = |status, op, n_ops, percent, error: &str| Progress { status, op, n_ops, percent, error: error.into() };
        for (what, msg, marker, want, last) in [
            ("Looking", p(0, 0, 0, 0, ""), false, "Checking... If Flatpak asks whether Cashdays may update itself, click Update.", false),
            ("Halfway, one part", p(0, 0, 1, 50, ""), false, "Installing the new version... 50%", false),
            ("Second of two parts", p(0, 1, 2, 50, ""), false, "Installing the new version... 75%", false),
            ("Nothing newer", p(1, 0, 0, 0, ""), false, NOTHING_NEWER, true),
            ("Nothing newer, not restarted yet", p(1, 0, 0, 0, ""), true, "A new version is installed. Restart Cashdays to use it.", true),
            ("Done", p(2, 1, 1, 100, ""), true, "A new version is installed. Restart Cashdays to use it.", true),
            ("Only shared parts updated", p(2, 1, 1, 100, ""), false, NOTHING_NEWER, true),
        ] {
            let (state, done) = after(&msg, marker);
            println!("{what:<34} -> {}", state.text());
            assert_eq!((state.text().as_str(), done), (want, last));
        }
        for (error, start) in [
            ("While pulling: Could not resolve host: triqstr.github.io", "Couldn't reach the update page."),
            ("Application update not allowed", "Cashdays isn't allowed to update itself."),
            ("Self update not supported, new version requires new permissions", "The new version needs a permission"),
            ("GPG verification enabled, but no signatures found", "Couldn't check for updates. (Flatpak said: GPG"),
        ] {
            let (state, done) = after(&p(3, 0, 0, 0, error), false);
            println!("{}", state.text());
            assert!(done && state.text().starts_with(start), "{}", state.text());
        }
    }

    #[test]
    fn the_version_line_tells_when_it_was_built() {
        assert_eq!(version_line("0.1.11", None), "Cashdays 0.1.11");
        assert_eq!(version_line("0.1.11", Some(" ")), "Cashdays 0.1.11");
        // 1797540600 is 2026-12-17 20:50 in London and 14:50 in Chicago.
        let line = version_line("0.1.11", Some("1797540600\n"));
        println!("{line}");
        assert!(line.starts_with("Cashdays 0.1.11, built 2026-12-1") && line.len() == 39, "{line}");
    }
}
