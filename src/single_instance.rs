//! One Cashdays per data folder. The first Cashdays to start listens on a small socket file
//! (`cashdays.sock`) in the data folder. A Cashdays started later (from the app menu, say,
//! while the first one waits in the tray) asks the first one to show its window, then quits,
//! so two windows never edit the same data file.
//!
//! A socket file works inside the Flatpak too: every copy of the Flatpak sees the same data
//! folder, while the Flatpak's own network keeps other kinds of socket apart.
//!
//! If the check can't be made (the folder doesn't allow socket files, or the running copy
//! doesn't answer), Cashdays starts as it always did. The Reload / Keep mine bar still
//! protects the data file in that case.

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Name of the socket file in the data folder.
pub const SOCKET_NAME: &str = "cashdays.sock";

/// How long a new Cashdays waits for the running one to answer.
const ANSWER_WAIT: Duration = Duration::from_secs(3);

/// What a newly started Cashdays asks the running one to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// Opened by the person (app menu, terminal): show the window.
    Show,
    /// Started at login (`--autostart`): leave the window as it is.
    StayHidden,
}

impl Request {
    fn word(self) -> &'static str {
        match self {
            Request::Show => "show",
            Request::StayHidden => "stay-hidden",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        match word {
            "show" => Some(Request::Show),
            "stay-hidden" => Some(Request::StayHidden),
            _ => None,
        }
    }
}

/// The result of checking for a running Cashdays.
#[derive(Debug)]
pub enum Claim {
    /// No other Cashdays is running: start, and answer later starts with the `Guard`.
    First(Guard),
    /// Another Cashdays answered and got the request: this one should quit.
    AlreadyRunning,
    /// The check could not be made: start normally, as before.
    Unchecked,
}

/// Held by the running Cashdays. Dropping it removes the socket file.
#[derive(Debug)]
pub struct Guard {
    listener: UnixListener,
    path: PathBuf,
}

/// Answers later starts. Made from a `Guard`; can be moved to another thread.
#[derive(Debug)]
pub struct Server {
    listener: UnixListener,
}

/// Checks whether a Cashdays using `data_dir` is already running. If one is, sends it
/// `request` and returns `AlreadyRunning`.
pub fn claim(data_dir: &Path, request: Request) -> Claim {
    let path = data_dir.join(SOCKET_NAME);
    // Two tries: if another Cashdays starts at the very same moment and takes the socket
    // first, the second try asks that one instead.
    for _ in 0..2 {
        match UnixStream::connect(&path) {
            Ok(stream) => {
                return if ask(stream, request) {
                    Claim::AlreadyRunning
                } else {
                    Claim::Unchecked
                };
            }
            // Nobody listens: a Cashdays that ended without cleaning up left the file.
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
                let _ = std::fs::remove_file(&path);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => return Claim::Unchecked,
        }
        match UnixListener::bind(&path) {
            Ok(listener) => return Claim::First(Guard { listener, path }),
            Err(e) if e.kind() == ErrorKind::AddrInUse => continue,
            Err(_) => return Claim::Unchecked,
        }
    }
    Claim::Unchecked
}

/// Waits until no running Cashdays uses `data_dir`, for at most `longest`. Used after an
/// update, when the new version starts while the old one is still closing.
pub fn wait_until_closed(data_dir: &Path, longest: Duration) {
    let path = data_dir.join(SOCKET_NAME);
    let started = std::time::Instant::now();
    while UnixStream::connect(&path).is_ok() && started.elapsed() < longest {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Sends the request and waits for "ok".
fn ask(mut stream: UnixStream, request: Request) -> bool {
    let _ = stream.set_read_timeout(Some(ANSWER_WAIT));
    let _ = stream.set_write_timeout(Some(ANSWER_WAIT));
    if writeln!(stream, "{}", request.word()).is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).is_ok() && answer.trim() == "ok"
}

impl Guard {
    /// A `Server` for answering later starts, to be moved to the window's thread.
    pub fn server(&self) -> std::io::Result<Server> {
        Ok(Server {
            listener: self.listener.try_clone()?,
        })
    }

    /// Where the socket file is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

impl Server {
    /// Answers later starts on a background thread: each request is passed to `on_request`,
    /// then the new Cashdays is told "ok" so it can quit.
    pub fn serve(self, on_request: impl Fn(Request) + Send + 'static) {
        std::thread::spawn(move || {
            for stream in self.listener.incoming() {
                let Ok(stream) = stream else { continue };
                answer(stream, &on_request);
            }
        });
    }
}

fn answer(stream: UnixStream, on_request: &impl Fn(Request)) {
    let _ = stream.set_read_timeout(Some(ANSWER_WAIT));
    let _ = stream.set_write_timeout(Some(ANSWER_WAIT));
    let Ok(mut reply) = stream.try_clone() else { return };
    let mut line = String::new();
    if BufReader::new(stream).read_line(&mut line).is_err() {
        return;
    }
    if let Some(request) = Request::from_word(line.trim()) {
        on_request(request);
        let _ = writeln!(reply, "ok");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    static N: AtomicUsize = AtomicUsize::new(0);

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cashdays_single_{}_{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Plain words for test output.
    fn said(c: &Claim) -> &'static str {
        match c {
            Claim::First(_) => "starts as the only Cashdays",
            Claim::AlreadyRunning => "found the running Cashdays and quits",
            Claim::Unchecked => "could not check, starts normally",
        }
    }

    fn first(dir: &Path) -> Guard {
        match claim(dir, Request::Show) {
            Claim::First(g) => g,
            other => panic!("expected First, got {other:?}"),
        }
    }

    #[test]
    fn after_an_update_the_new_one_waits_for_the_old_one_to_close() {
        let dir = scratch();
        let old = first(&dir);
        old.server().unwrap().serve(|_| {});
        let t = std::time::Instant::now();
        wait_until_closed(&dir, Duration::from_millis(400));
        println!("Old one stays open: waited {:.1} s, then goes on", t.elapsed().as_secs_f32());
        assert!(t.elapsed() >= Duration::from_millis(400));
        println!("Nobody there:       {}", {
            let empty = scratch();
            let t = std::time::Instant::now();
            wait_until_closed(&empty, Duration::from_secs(5));
            assert!(t.elapsed() < Duration::from_secs(1));
            "no wait"
        });
    }

    #[test]
    fn a_second_start_shows_the_running_window_and_quits() {
        let dir = scratch();
        let guard = first(&dir);
        let (tx, rx) = mpsc::channel();
        guard.server().unwrap().serve(move |r| tx.send(r).unwrap());
        println!("First Cashdays: listening on {}", guard.path().display());

        let second = claim(&dir, Request::Show);
        let got = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        println!("Second Cashdays (from the menu): {}; the first one was asked to {got:?}", said(&second));
        assert!(matches!(second, Claim::AlreadyRunning));
        assert_eq!(got, Request::Show);

        let third = claim(&dir, Request::StayHidden);
        let got = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        println!("Third Cashdays (--autostart at login): {}; the first one was asked to {got:?}", said(&third));
        assert!(matches!(third, Claim::AlreadyRunning));
        assert_eq!(got, Request::StayHidden);
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_left_behind_by_a_crash_does_not_block_the_next_start() {
        let dir = scratch();
        // A socket file nobody listens on, as left by a Cashdays that was killed.
        drop(UnixListener::bind(dir.join(SOCKET_NAME)).unwrap());
        assert!(dir.join(SOCKET_NAME).exists());
        let claim = claim(&dir, Request::Show);
        println!("Left-over socket file: the next Cashdays {}", said(&claim));
        assert!(matches!(claim, Claim::First(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quitting_removes_the_socket_file() {
        let dir = scratch();
        let guard = first(&dir);
        assert!(dir.join(SOCKET_NAME).exists());
        drop(guard);
        println!("After quitting, socket file still there: {}", dir.join(SOCKET_NAME).exists());
        assert!(!dir.join(SOCKET_NAME).exists());
        assert!(matches!(claim(&dir, Request::Show), Claim::First(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_running_copy_that_does_not_answer_lets_the_new_one_start() {
        let dir = scratch();
        // Listening, but never answering (for example stuck showing an error).
        let _guard = first(&dir);
        let started = std::time::Instant::now();
        let claim = claim(&dir, Request::Show);
        println!("Running copy does not answer: the new one {} after {:.1} s", said(&claim), started.elapsed().as_secs_f32());
        assert!(matches!(claim, Claim::Unchecked));
        assert!(started.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_cannot_hold_the_socket_just_starts_normally() {
        let dir = scratch().join("does-not-exist");
        let claim = claim(&dir, Request::Show);
        println!("Missing data folder: Cashdays {}", said(&claim));
        assert!(matches!(claim, Claim::Unchecked));
    }

    #[test]
    fn different_data_folders_do_not_see_each_other() {
        // A test copy with XDG_DATA_HOME=/tmp/cdtest must not bring up your real Cashdays.
        let (real, test) = (scratch(), scratch());
        let _real = first(&real);
        let claim = claim(&test, Request::Show);
        println!("Real Cashdays running, test copy with its own data folder: the test copy {}", said(&claim));
        assert!(matches!(claim, Claim::First(_)));
        let _ = std::fs::remove_dir_all(&real);
        let _ = std::fs::remove_dir_all(&test);
    }
}
