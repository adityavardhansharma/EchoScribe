//! A Unix socket at `$XDG_RUNTIME_DIR/echoscribe/sock`. Hotkeys run `echoscribe start` etc.,
//! which connect, send one line and read one line back.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use crate::config::runtime_dir;

pub fn sock_path() -> PathBuf {
    runtime_dir().join("sock")
}

/// Sends one command line to a running daemon. `None` when none is running.
pub fn send(line: &str) -> Option<String> {
    let mut s = UnixStream::connect(sock_path()).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    writeln!(s, "{line}").ok()?;
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).ok()?;
    Some(reply.trim().to_string())
}

pub fn running() -> bool {
    send("ping").is_some()
}

/// Listens on a thread; `handle` gets each line and returns the reply. A connection whose
/// first line is `bridge` (EchoFiles, carrying the phone link) is answered `ok` and handed
/// to `bridge` to keep.
pub fn serve(handle: impl Fn(&str) -> String + Send + 'static, bridge: impl Fn(UnixStream) + Send + 'static) -> std::io::Result<()> {
    let path = sock_path();
    std::fs::create_dir_all(path.parent().unwrap())?;
    if path.exists() {
        if UnixStream::connect(&path).is_ok() {
            return Err(std::io::Error::other("another EchoScribe is already running"));
        }
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    std::thread::Builder::new().name("echoscribe-ipc".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let mut r = BufReader::new(&stream);
            if r.read_line(&mut line).is_ok() {
                if line.trim() == "bridge" {
                    if writeln!(&stream, "ok").is_ok() {
                        bridge(stream);
                    }
                    continue;
                }
                let reply = handle(line.trim());
                let _ = writeln!(&stream, "{reply}");
            }
        }
    })?;
    Ok(())
}
