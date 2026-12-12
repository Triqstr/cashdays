//! "Start Cashdays when the computer starts": a small file in the desktop's autostart folder
//! (~/.config/autostart/io.github.Triqstr.Cashdays.desktop). Every Linux desktop (XFCE, KDE,
//! GNOME, Cinnamon, MATE, LXQt, ...) starts the programs listed there when you log in.
//!
//! The file itself is the setting: if it is there, Cashdays starts at login; if not, it
//! doesn't. Nothing is stored in the data file, so the checkbox always shows what will
//! really happen, even if the file was removed in the desktop's own startup settings.
//!
//! The program in the file is started with `--autostart`, which makes Cashdays go straight
//! to the system tray instead of opening its window.

use std::path::{Path, PathBuf};

/// App id, also used as the file name.
pub const APP_ID: &str = "io.github.Triqstr.Cashdays";

/// The command-line word added to the autostart command.
pub const AUTOSTART_FLAG: &str = "--autostart";

/// Running inside the Flatpak sandbox?
pub fn sandboxed() -> bool {
    Path::new("/.flatpak-info").exists()
}

/// Where the autostart file goes. `env` looks up an environment variable (a parameter so the
/// tests can try every case without touching the real home folder).
///
/// Inside the Flatpak, XDG_CONFIG_HOME points into the sandbox, so the real
/// ~/.config/autostart is used instead (the Flatpak manifest allows writing to just that
/// folder). Flatpak tells the app the real config folder in HOST_XDG_CONFIG_HOME.
pub fn autostart_dir_from(env: impl Fn(&str) -> Option<String>, sandboxed: bool) -> Option<PathBuf> {
    let get = |k: &str| env(k).filter(|v| !v.trim().is_empty());
    let config = if sandboxed {
        get("HOST_XDG_CONFIG_HOME").map(PathBuf::from)
    } else {
        get("XDG_CONFIG_HOME").map(PathBuf::from)
    };
    let config = config.or_else(|| get("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("autostart"))
}

/// The autostart file for this computer, or None when there is no home folder.
pub fn autostart_file() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    autostart_dir_from(|k| std::env::var(k).ok(), sandboxed())
        .map(|d| d.join(format!("{APP_ID}.desktop")))
}

/// Puts one word of a command in double quotes when it needs them, following the desktop
/// entry rules (a path with a space in it, for example).
fn quote_arg(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+=:,@".contains(c));
    if plain {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    for c in arg.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    // In a .desktop file a backslash itself must be written twice.
    out.replace('\\', "\\\\")
}

/// The command the desktop runs at login.
/// Flatpak: `flatpak run io.github.Triqstr.Cashdays --autostart`.
/// Otherwise: this program's own path followed by `--autostart`.
pub fn exec_line(sandboxed: bool, flatpak_id: Option<&str>, exe: &Path) -> String {
    if sandboxed {
        let id = flatpak_id.filter(|s| !s.trim().is_empty()).unwrap_or(APP_ID);
        format!("flatpak run {} {AUTOSTART_FLAG}", quote_arg(id))
    } else {
        format!("{} {AUTOSTART_FLAG}", quote_arg(&exe.to_string_lossy()))
    }
}

/// The full text of the autostart file.
pub fn desktop_entry(exec: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Cashdays\n\
         Comment=Starts Cashdays in the system tray when you log in, for bill reminders\n\
         Exec={exec}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n\
         X-Cashdays-Autostart=true\n"
    )
}

/// True when the file is there and the desktop has not switched it off. Desktops switch an
/// entry off in their own startup settings by adding Hidden=true or
/// X-GNOME-Autostart-enabled=false instead of deleting the file.
pub fn is_enabled(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    !text.lines().any(|l| {
        let l: String = l.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
        l == "hidden=true" || l == "x-gnome-autostart-enabled=false"
    })
}

/// Turns starting at login on (writes the file) or off (removes it).
pub fn set_enabled(file: &Path, on: bool, exec: &str) -> Result<(), String> {
    if on {
        let dir = file.parent().ok_or("no folder for the autostart file")?;
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
        // Written to a temporary file first, then swapped in, like the data file.
        let tmp = file.with_extension("desktop.tmp");
        std::fs::write(&tmp, desktop_entry(exec))
            .map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, file).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("could not write {}: {e}", file.display())
        })
    } else {
        match std::fs::remove_file(file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("could not remove {}: {e}", file.display())),
        }
    }
}

/// `exec_line` for the program that is running now.
pub fn exec_for_this_program() -> Result<String, String> {
    let sandboxed = sandboxed();
    let exe = if sandboxed {
        PathBuf::new()
    } else {
        std::env::current_exe().map_err(|e| format!("could not find this program's path: {e}"))?
    };
    Ok(exec_line(sandboxed, std::env::var("FLATPAK_ID").ok().as_deref(), &exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    #[test]
    fn the_file_goes_in_the_real_autostart_folder() {
        let cases: [(&[(&str, &str)], bool, Option<&str>); 6] = [
            (&[("HOME", "/home/john")], false, Some("/home/john/.config/autostart")),
            (&[("HOME", "/home/john"), ("XDG_CONFIG_HOME", "/home/john/cfg")], false, Some("/home/john/cfg/autostart")),
            // Inside the Flatpak, XDG_CONFIG_HOME is the sandbox's: never use it.
            (&[("HOME", "/home/john"), ("XDG_CONFIG_HOME", "/home/john/.var/app/x/config")], true, Some("/home/john/.config/autostart")),
            (&[("HOME", "/home/john"), ("HOST_XDG_CONFIG_HOME", "/home/john/cfg")], true, Some("/home/john/cfg/autostart")),
            (&[("HOME", "/home/john"), ("XDG_CONFIG_HOME", "  ")], false, Some("/home/john/.config/autostart")),
            (&[], false, None),
        ];
        for (vars, sandboxed, want) in cases {
            let got = autostart_dir_from(env(vars), sandboxed);
            println!("{vars:?} flatpak={sandboxed}: {got:?}");
            assert_eq!(got, want.map(PathBuf::from));
        }
    }

    #[test]
    fn the_command_starts_cashdays_in_the_tray() {
        let cases = [
            (false, None, "/home/john/finance_cal/target/release/finance_cal",
             "/home/john/finance_cal/target/release/finance_cal --autostart"),
            (false, None, "/home/john/My Apps/finance_cal", "\"/home/john/My Apps/finance_cal\" --autostart"),
            (false, None, "/opt/a$b", "\"/opt/a\\\\$b\" --autostart"),
            (true, Some("io.github.Triqstr.Cashdays"), "", "flatpak run io.github.Triqstr.Cashdays --autostart"),
            (true, None, "", "flatpak run io.github.Triqstr.Cashdays --autostart"),
        ];
        for (sandboxed, id, exe, want) in cases {
            let got = exec_line(sandboxed, id, Path::new(exe));
            println!("Exec={got}");
            assert_eq!(got, want);
        }
    }

    #[test]
    fn switching_on_and_off_writes_and_removes_the_file() {
        let dir = std::env::temp_dir().join(format!("cashdays_autostart_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("autostart").join(format!("{APP_ID}.desktop"));
        assert!(!is_enabled(&file));
        println!("No file: off");

        set_enabled(&file, true, "/usr/bin/finance_cal --autostart").unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        println!("Switched on, the file says:\n{text}");
        assert!(is_enabled(&file));
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("\nExec=/usr/bin/finance_cal --autostart\n"));
        assert!(text.contains("\nType=Application\n"));
        assert!(!file.with_extension("desktop.tmp").exists(), "no temporary file left behind");

        // Switched off in the desktop's own startup settings: counts as off.
        for off in ["Hidden=true", "X-GNOME-Autostart-enabled=false"] {
            std::fs::write(&file, format!("{text}{off}\n")).unwrap();
            assert!(!is_enabled(&file), "{off}");
            println!("File with {off}: off");
        }
        // Switching on again writes a clean file.
        set_enabled(&file, true, "x --autostart").unwrap();
        assert!(is_enabled(&file));

        set_enabled(&file, false, "").unwrap();
        assert!(!file.exists() && !is_enabled(&file));
        println!("Switched off: the file is gone");
        // Off twice is fine.
        set_enabled(&file, false, "").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
