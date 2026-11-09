//! The text around the cursor, through AT-SPI (the Linux accessibility bus): what comes just
//! before the caret (for spacing and capitals), whether the field is a password box, and the
//! text near the caret a few seconds after typing (to learn your corrections).
//!
//! A background thread follows focus changes; queries go to it over a channel and give up after
//! a short timeout, so an app that doesn't speak AT-SPI never slows a dictation down. GTK and Qt
//! apps answer out of the box; Chromium and Electron apps need accessibility turned on.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use atspi::events::object::StateChangedEvent;
use atspi::proxy::accessible::ObjectRefExt;
use atspi::proxy::proxy_ext::ProxyExt;
use atspi::{AccessibilityConnection, ObjectRefOwned, Role, State};
use futures_lite::StreamExt;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caret {
    /// Up to 300 characters before the caret.
    pub before: String,
    pub password: bool,
    /// Focus is on a whole window or the desktop, not a control: there's nowhere to type.
    pub nowhere: bool,
}

type Reply = Sender<Option<Caret>>;

static TX: OnceLock<Mutex<Sender<Reply>>> = OnceLock::new();

/// Starts the focus follower. Safe to call more than once.
pub fn start() {
    if TX.get().is_some() {
        return;
    }
    let (tx, rx) = channel::<Reply>();
    let _ = TX.set(Mutex::new(tx));
    std::thread::Builder::new()
        .name("echoscribe-a11y".into())
        .spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
            rt.block_on(async move {
                let _ = atspi::connection::set_session_accessibility(true).await;
                let Ok(conn) = AccessibilityConnection::new().await else { return };
                if conn.register_event::<StateChangedEvent>().await.is_err() {
                    return;
                }
                let focused: std::sync::Arc<Mutex<Option<ObjectRefOwned>>> = Default::default();
                let f2 = focused.clone();
                let events = conn.event_stream();
                let follow = async move {
                    let mut events = std::pin::pin!(events);
                    while let Some(ev) = events.next().await {
                        let Ok(ev) = ev else { continue };
                        if let Ok(e) = StateChangedEvent::try_from(ev) {
                            if e.state == State::Focused && e.enabled {
                                *f2.lock().unwrap() = Some(e.item);
                            }
                        }
                    }
                };
                let zconn = conn.connection().clone();
                let answer = async move {
                    loop {
                        // Poll the request channel without blocking the runtime.
                        let req = match rx.try_recv() {
                            Ok(r) => r,
                            Err(std::sync::mpsc::TryRecvError::Empty) => {
                                tokio::time::sleep(Duration::from_millis(15)).await;
                                continue;
                            }
                            Err(_) => return,
                        };
                        let item = focused.lock().unwrap().clone();
                        let result = match item {
                            Some(item) => tokio::time::timeout(Duration::from_millis(250), read(&zconn, &item)).await.ok().flatten(),
                            None => None,
                        };
                        let _ = req.send(result);
                    }
                };
                futures_lite::future::zip(follow, answer).await;
            });
        })
        .ok();
}

async fn read(conn: &atspi::zbus::Connection, item: &ObjectRefOwned) -> Option<Caret> {
    let acc = item.as_accessible_proxy(conn).await.ok()?;
    let role = acc.get_role().await.ok();
    if role == Some(Role::PasswordText) {
        return Some(Caret { before: String::new(), password: true, nowhere: false });
    }
    let container = matches!(role, Some(Role::Frame | Role::Window | Role::DesktopFrame | Role::Application));
    let Ok(text) = acc.proxies().await.ok()?.text().await else {
        return Some(Caret { before: String::new(), password: false, nowhere: container });
    };
    let off = text.caret_offset().await.ok()?;
    let start = (off - 300).max(0);
    let before = text.get_text(start, off).await.ok()?;
    Some(Caret { before, password: false, nowhere: false })
}

/// The caret's surroundings in the focused field, or `None` if the app doesn't say.
pub fn caret() -> Option<Caret> {
    let tx = TX.get()?.lock().ok()?.clone();
    let (rtx, rrx) = channel();
    tx.send(rtx).ok()?;
    rrx.recv_timeout(Duration::from_millis(350)).ok().flatten()
}

/// Adjusts the start of `text` to fit where it lands: a space after a word, a capital after a
/// sentence end (or at the very start), lowercase mid-sentence.
pub fn fit(text: &str, before: &str) -> String {
    let t = text.trim_start();
    if t.is_empty() {
        return text.to_string();
    }
    let last = before.chars().last();
    let trimmed = before.trim_end();
    let sentence_start = trimmed.is_empty() || trimmed.ends_with(['.', '!', '?', '\n', ':']) || before.ends_with('\n');
    let mut chars = t.chars();
    let first = chars.next().unwrap();
    let rest: String = chars.collect();
    let second_lower = rest.chars().next().is_none_or(char::is_lowercase);
    let first_word: String = t.split_whitespace().next().unwrap_or("").to_string();
    let keep_case = first_word == "I" || first_word.starts_with("I'") || first_word.chars().skip(1).any(char::is_uppercase);
    let first = if sentence_start {
        first.to_uppercase().collect::<String>()
    } else if second_lower && !keep_case {
        first.to_lowercase().collect::<String>()
    } else {
        first.to_string()
    };
    let lead = match last {
        Some(c) if !c.is_whitespace() && !"([{\"'/-".contains(c) && !t.starts_with([',', '.', '!', '?', ';', ':']) => " ",
        _ => "",
    };
    format!("{lead}{first}{rest}")
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn spacing_and_capitals() {
        assert_eq!(fit("Then we ship.", "We tested it"), " then we ship.");
        assert_eq!(fit("then we ship.", "Done. "), "Then we ship.");
        assert_eq!(fit("I think so", "and"), " I think so");
        assert_eq!(fit("hello", ""), "Hello");
        assert_eq!(fit(", right?", "ok"), ", right?");
    }
}
