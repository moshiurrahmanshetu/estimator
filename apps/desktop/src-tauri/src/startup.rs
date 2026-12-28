//! Startup resilience: a startup failure must never be silent.
//!
//! - Every startup error is appended to `startup.log` in the app-data dir.
//! - A native error dialog is shown (at most once per process).
//! - Before the Tauri runtime starts, orphaned `msedgewebview2.exe` processes
//!   that still hold this app's WebView2 user-data folder are terminated. A
//!   previously killed instance can leave those processes behind; while they
//!   live, WebView2 refuses to create a new webview for the same folder
//!   (`ERROR_BUSY` / `0x800700AA`) and the app exits without a window.

use std::fmt::Display;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Must match `identifier` in tauri.conf.json. Tauri stores the WebView2
/// user data folder at `%LOCALAPPDATA%\<identifier>\EBWebView` on Windows.
pub const BUNDLE_IDENTIFIER: &str = "com.estimator.desktop";

static DIALOG_SHOWN: AtomicBool = AtomicBool::new(false);

/// Directory Tauri uses for app data (`app.path().app_data_dir()`), resolved
/// from environment variables before the Tauri app exists.
pub fn app_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(BUNDLE_IDENTIFIER))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(|p| {
            PathBuf::from(p)
                .join(".local")
                .join("share")
                .join(BUNDLE_IDENTIFIER)
        })
    }
}

/// Append a line to `startup.log` inside `dir`. Returns false on any I/O
/// failure — logging must never crash startup.
fn append_log(dir: &Path, message: &str) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("startup.log"))
    {
        Ok(mut f) => writeln!(f, "[{stamp}] {message}").is_ok(),
        Err(_) => false,
    }
}

/// Log a startup-related message. Never fails loudly.
pub fn log_startup(message: &str) {
    if let Some(dir) = app_data_dir() {
        let _ = append_log(&dir, message);
    }
}

/// Show a native error dialog. Only the first call per process actually
/// displays, so a cascade of failures cannot spam dialogs.
fn show_error_dialog(title: &str, body: &str) {
    if DIALOG_SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(body)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

fn log_path_for_dialog() -> String {
    app_data_dir()
        .map(|d| d.join("startup.log").display().to_string())
        .unwrap_or_else(|| "startup.log".to_owned())
}

/// Log `detail`, show a native error dialog and exit. Used for handled
/// startup failures (database open, migrations, window creation).
pub fn fatal_startup_error(context: &str, detail: impl Display) -> ! {
    let detail = detail.to_string();
    log_startup(&format!("{context}: {detail}"));
    let body = format!(
        "{context}.\n\nThe application cannot continue.\nDetails were written to:\n{}",
        log_path_for_dialog()
    );
    show_error_dialog("Estimator could not start", &body);
    std::process::exit(1);
}

/// Install a panic hook that logs the panic payload and shows the error
/// dialog. The release build uses the `windows` subsystem (no console), so
/// without this a panic — e.g. Tauri failing to create the WebView2 — exits
/// silently.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_startup(&format!("panic: {info}"));
        show_error_dialog(
            "Estimator stopped unexpectedly",
            "The application encountered a fatal error.\n\nDetails were written to the application log.",
        );
        previous(info);
    }));
}

/// WebView2 user data folder used by this app on Windows.
fn webview_user_data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join(BUNDLE_IDENTIFIER).join("EBWebView"))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// True when `cmdline` references `dir`. Case-insensitive and tolerant of `/`
/// vs `\` separators, since the path may appear quoted or unquoted.
fn cmdline_references_dir(cmdline: &str, dir: &Path) -> bool {
    fn normalize(s: &str) -> String {
        s.to_lowercase().replace('/', "\\")
    }
    let needle = normalize(&dir.to_string_lossy());
    !needle.is_empty() && normalize(cmdline).contains(&needle)
}

/// True for a `msedgewebview2.exe` process whose command line points at this
/// app's WebView2 user data folder.
fn is_webview_orphan(name: &str, cmdline: &str, udf: &Path) -> bool {
    name.eq_ignore_ascii_case("msedgewebview2.exe") && cmdline_references_dir(cmdline, udf)
}

/// Terminate orphaned WebView2 processes holding this app's user-data folder.
///
/// Returns the number of processes killed. If any `estimator-desktop.exe`
/// process is already running, its WebView2 children are legitimate and
/// nothing is touched (a second launch is handled by the single-instance
/// plugin instead).
#[cfg(windows)]
pub fn cleanup_orphaned_webview_processes() -> usize {
    use sysinfo::{Pid, ProcessesToUpdate, System};

    let Some(udf) = webview_user_data_dir() else {
        return 0;
    };
    let own_pid = Pid::from_u32(std::process::id());

    let Ok(mut sys) = System::new_all() else {
        return 0;
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let app_running = sys.processes().values().any(|p| {
        p.pid() != own_pid
            && p.name()
                .to_string_lossy()
                .eq_ignore_ascii_case("estimator-desktop.exe")
    });
    if app_running {
        return 0;
    }

    let orphan_pids: Vec<Pid> = sys
        .processes()
        .values()
        .filter(|p| {
            let cmdline = p
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            is_webview_orphan(&p.name().to_string_lossy(), &cmdline, &udf)
        })
        .map(|p| p.pid())
        .collect();

    if orphan_pids.is_empty() {
        return 0;
    }

    for pid in &orphan_pids {
        if let Some(p) = sys.process(*pid) {
            let _ = p.kill();
        }
    }

    // Wait (bounded) for the killed processes to release the user-data lock.
    for _ in 0..30 {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let still_alive = orphan_pids.iter().any(|pid| sys.process(*pid).is_some());
        if !still_alive {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    orphan_pids.len()
}

/// Non-Windows builds have no WebView2 user-data lock to clean up.
#[cfg(not(windows))]
pub fn cleanup_orphaned_webview_processes() -> usize {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_append_creates_file_and_appends() {
        let dir = tempfile::tempdir().unwrap();
        assert!(append_log(dir.path(), "first"));
        assert!(append_log(dir.path(), "second"));
        let content = std::fs::read_to_string(dir.path().join("startup.log")).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("] first"));
        assert!(lines[1].ends_with("] second"));
    }

    #[test]
    fn log_append_reports_io_failure() {
        // A path that is a file, not a directory, cannot hold startup.log.
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("not-a-dir");
        std::fs::write(&file_path, b"x").unwrap();
        assert!(!append_log(&file_path, "boom"));
    }

    #[test]
    fn cmdline_matching_is_case_and_separator_insensitive() {
        let udf = Path::new(r"C:\Users\Test User\AppData\Local\com.estimator.desktop\EBWebView");
        assert!(cmdline_references_dir(
            r#""C:\Program Files\msedgewebview2.exe" --user-data-dir="C:\Users\Test User\AppData\Local\com.estimator.desktop\EBWebView""#,
            udf
        ));
        assert!(cmdline_references_dir(
            r#"--user-data-dir=C:/Users/Test User/AppData/Local/com.estimator.desktop/EBWebView/"#,
            udf
        ));
        assert!(!cmdline_references_dir(
            r#"--user-data-dir="C:\Users\Test User\AppData\Local\com.other.app\EBWebView""#,
            udf
        ));
        assert!(!cmdline_references_dir("", udf));
    }

    /// End-to-end check of the orphan cleanup: spawn processes named
    /// `msedgewebview2.exe` whose command lines reference this app's WebView2
    /// user-data dir (a renamed copy of powershell.exe acting as a stand-in),
    /// then verify cleanup terminates them. This is the real-world failure
    /// mode: a killed app leaves WebView2 children holding the UDF lock, and
    /// the next launch fails webview creation.
    #[cfg(windows)]
    #[test]
    fn cleanup_kills_orphaned_webview_processes() {
        let local_appdata = std::env::var_os("LOCALAPPDATA").expect("LOCALAPPDATA");
        let udf = PathBuf::from(&local_appdata)
            .join(BUNDLE_IDENTIFIER)
            .join("EBWebView");

        // A long-running process whose image name matches WebView2's.
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("msedgewebview2.exe");
        std::fs::copy(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            &fake,
        )
        .expect("copy powershell.exe");

        let mut children = Vec::new();
        for _ in 0..2 {
            children.push(
                std::process::Command::new(&fake)
                    .args([
                        "-NoProfile",
                        "-NonInteractive",
                        "-Command",
                        "Start-Sleep -Seconds 120",
                        &format!("# user-data-dir={}", udf.display()),
                    ])
                    .spawn()
                    .expect("spawn fake webview"),
            );
        }
        // Give the children a moment so they appear in process scans.
        std::thread::sleep(std::time::Duration::from_millis(500));

        let killed = cleanup_orphaned_webview_processes();
        assert!(
            killed >= 2,
            "expected orphans to be killed, killed={killed}"
        );

        for child in &mut children {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    #[test]
    fn orphan_predicate_requires_webview_name_and_our_udf() {
        let udf = Path::new(r"C:\udf\com.estimator.desktop\EBWebView");
        assert!(is_webview_orphan(
            "msedgewebview2.exe",
            r#"--user-data-dir="C:\udf\com.estimator.desktop\EBWebView""#,
            udf
        ));
        assert!(!is_webview_orphan(
            "msedgewebview2.exe",
            r#"--user-data-dir="C:\udf\com.other.app\EBWebView""#,
            udf
        ));
        assert!(!is_webview_orphan(
            "estimator-desktop.exe",
            r#"--user-data-dir="C:\udf\com.estimator.desktop\EBWebView""#,
            udf
        ));
    }
}
