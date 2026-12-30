//! XDG desktop integration, independent of GPUI. Failure to reach a session
//! bus never prevents the application from starting.
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn lock_path() -> Option<PathBuf> {
    dirs::runtime_dir().map(|p| p.join("thinkutils.lock"))
}

fn lock_is_ours(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.uid() == nix_getuid())
}

fn send_show(path: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(path)
        .and_then(|mut stream| stream.write_all(b"show"))
        .is_ok()
}

/// A Unix socket on the user's private runtime directory replaces Tauri's
/// second-instance plugin. The window need not be modal or steal focus to notify
/// the original process. `LinuxThinkpadMonitor` test instances can set a suffix.
pub fn claim_primary(args: &[String]) -> bool {
    let lock = static_socket();
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        return true;
    }
    let Some(path) = lock_path() else { return true };
    let _ = args;
    if let Ok(listener) = UnixListener::bind(&path) {
        listener.set_nonblocking(true).ok();
        std::thread::spawn(move || {
            while let Ok((mut stream, _)) = listener.accept() {
                let mut login = [0u8; 64];
                // A private socket directory isolates this listener from other users
                // on the same machine; same-UID processes are trusted desktop clients.
                if stream
                    .set_read_timeout(Some(std::time::Duration::from_millis(150)))
                    .is_ok()
                    && stream
                        .read(&mut login)
                        .is_ok_and(|n| &login[..n] == b"show")
                {
                    let _ = stream.write_all(b"show");
                    if let Some(track) = crate::desktop::global_track() {
                        let _ = track.0.send(crate::ui::TrayAction::Show);
                    }
                }
            }
        });
        *guard = Some(path);
        return true;
    }
    if send_show(&path) {
        return false;
    }
    // A prior process may have crashed, leaving the socket. Leave it alone if
    // somebody still answers; otherwise recover a socket we own.
    if lock_is_ours(&path) {
        std::fs::remove_file(&path).ok();
        if UnixListener::bind(&path).is_ok() {
            *guard = Some(path);
            return true;
        }
    }
    true
}

fn nix_getuid() -> u32 {
    // 64-bit Linux ABI: getuid(2) has no failure return.
    extern "C" {
        fn getuid() -> u32;
    }
    // SAFETY: getuid is async-signal-safe and takes no pointers.
    unsafe { getuid() }
}

fn static_socket() -> &'static Mutex<Option<PathBuf>> {
    static SOCKET: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    SOCKET.get_or_init(Mutex::default)
}

pub fn open_external(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

pub fn copy(text: &str) -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && wl_copy(text) {
        return true;
    }
    xclip_copy(text)
}

fn wl_copy(text: &str) -> bool {
    let Ok(mut child) = std::process::Command::new("wl-copy")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
    else {
        return false;
    };
    if child
        .stdin
        .take()
        .is_some_and(|mut p| p.write_all(text.as_bytes()).is_ok())
    {
        return child.wait().is_ok_and(|s| s.success());
    }
    false
}

static GLOBAL_TRACK: std::sync::Mutex<Option<crate::ui::Track>> = std::sync::Mutex::new(None);
pub fn set_global_track(tx: std::sync::mpsc::Sender<crate::ui::TrayAction>) {
    if let Ok(mut slot) = GLOBAL_TRACK.lock() {
        *slot = Some(crate::ui::Track(tx));
    }
}
pub fn global_track() -> Option<crate::ui::Track> {
    GLOBAL_TRACK.lock().ok()?.clone()
}

fn xclip_copy(text: &str) -> bool {
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("xclip")
        .args(["-selection", "clipboard", "-in"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let written = child
        .stdin
        .take()
        .is_some_and(|mut p| p.write_all(text.as_bytes()).is_ok());
    written && child.wait().is_ok_and(|status| status.success())
}
