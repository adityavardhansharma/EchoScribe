//! Settings → Advanced: what left this machine (every network call, never its content), the app
//! log, diagnostics, and settings export / import.

use rune::{Cx, El, TextStyle, col, el, row, text};

use super::kit::*;
use super::pages::title;
use super::{Page, Ui};
use crate::{applog, doctor, netlog};

pub const TABS: [&str; 4] = ["Network", "Log", "Diagnostics", "Data"];

pub fn open(s: &mut Ui) {
    super::go(s, Page::Advanced);
    refresh(s);
}

pub fn refresh(s: &mut Ui) {
    s.net = netlog::load(300);
    s.logs = applog::tail(400);
    s.checks = doctor::run();
}

fn panel(key: &str) -> El {
    glass(key, 0.0)
}

pub fn page(s: &Ui, cx: &Cx<Ui>) -> El {
    let head = col()
        .gap(24.0)
        .child(
            row()
                .gap(20.0)
                .items_end()
                .justify_between()
                .flex_wrap()
                .child(title("Advanced", "Under the hood.", "Every call that left this machine, what EchoScribe logged, and whether everything it needs is in place."))
                .child(row().gap(10.0).child(button("adv-refresh", "Refresh", |s: &mut Ui, _| refresh(s))).child(button("adv-back", "Back to Settings", |s: &mut Ui, _| super::go(s, Page::Settings)))),
        )
        .child(stops("adv-tab", &TABS, s.adv_tab, |s: &mut Ui, v: &str| {
            s.adv_tab = TABS.iter().copied().find(|t| *t == v).unwrap_or("Network");
        }));
    let body = match s.adv_tab {
        "Log" => log(s, cx),
        "Diagnostics" => diagnostics(s, cx),
        "Data" => data(s, cx),
        _ => network(s, cx),
    };
    col().gap(32.0).child(head).child(body)
}

fn network(s: &Ui, _cx: &Cx<Ui>) -> El {
    let today = crate::history::now().saturating_sub(86_400);
    let recent: Vec<&netlog::Call> = s.net.iter().filter(|c| c.at >= today).collect();
    let mut by_host: Vec<(String, usize)> = Vec::new();
    for c in &recent {
        match by_host.iter_mut().find(|(h, _)| *h == c.host) {
            Some(e) => e.1 += 1,
            None => by_host.push((c.host.clone(), 1)),
        }
    }
    by_host.sort_by_key(|h| std::cmp::Reverse(h.1));
    let failed = recent.iter().filter(|c| !c.ok).count();
    let with_ctx = recent.iter().filter(|c| !c.context.is_empty()).count();
    let readout = |k: &str, v: String| col().gap(4.0).child(label(k)).child(text(v).font(display(28.0)).color(ink()));
    let mut hosts = col().gap(6.0);
    for (h, n) in by_host.iter().take(6) {
        hosts = hosts.child(row().gap(10.0).child(text(h.clone()).font(mono(12.0)).color(ink2()).grow(1.0)).child(text(format!("{n}")).font(mono(12.0)).color(ink())));
    }
    if by_host.is_empty() {
        hosts = hosts.child(text("Nothing in the last 24 hours.").font(small()).color(ink3()));
    }
    let summary = panel("net-sum")
        .w_full()
        .padding(24.0)
        .child(
            row()
                .gap(40.0)
                .flex_wrap()
                .items_start()
                .child(readout("Calls, 24 h", recent.len().to_string()))
                .child(readout("Failed", failed.to_string()))
                .child(readout("With context", with_ctx.to_string()))
                .child(col().gap(8.0).grow(1.0).min_w(260.0).child(label("Where it went")).child(hosts)),
        );
    let mut table = panel("net-table").w_full().py(8.0).child(
        row()
            .px(22.0)
            .py(10.0)
            .gap(14.0)
            .child(label("When").w(96.0))
            .child(label("Where and why").w(0.0).grow(1.0))
            .child(label("What was sent").w(0.0).grow(1.2))
            .child(label("Time").w(64.0)),
    );
    for (i, c) in s.net.iter().take(150).enumerate() {
        let (day, time) = crate::history::when(c.at);
        let mut what = c.sent.clone();
        if !c.context.is_empty() {
            what.push_str(&format!(" · with {}", c.context.join(", ")));
        }
        table = table.child(rule()).child(
            row()
                .key(format!("net-{i}"))
                .px(22.0)
                .py(10.0)
                .gap(14.0)
                .items_center()
                .child(text(format!("{day} {time}")).font(mono(11.0)).color(faint()).w(96.0).max_lines(2).wrap())
                .child(
                    col()
                        .w(0.0)
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(3.0)
                        .child(row().gap(8.0).items_center().child(led(Some(if c.ok { ok() } else { bad() }))).child(text(c.host.clone()).font(mono(11.5)).color(ink2()).max_lines(1)))
                        .child(text(c.purpose.clone()).font(small()).color(ink()).max_lines(1)),
                )
                .child(text(if c.ok { what } else { format!("{what} · {}", c.error) }).font(small()).color(if c.ok { ink3() } else { bad() }).w(0.0).grow(1.2).min_w(0.0).max_lines(2).wrap())
                .child(text(if c.ms == 0 { "—".to_string() } else { format!("{} ms", c.ms) }).font(mono(11.0)).color(faint()).w(64.0)),
        );
    }
    if s.net.is_empty() {
        table = table.child(rule()).child(text("No calls recorded yet.").font(body()).color(ink3()).px(22.0).py(16.0));
    }
    col()
        .gap(20.0)
        .child(summary)
        .child(text("Only the kind and size of what was sent is recorded here — never the audio or the words. Window titles, names on screen and text before the cursor are listed when they rode along.").font(small()).color(ink3()).wrap())
        .child(table)
        .child(row().justify_end().child(danger("net-clear", "Clear network log", |s: &mut Ui, tx| {
            netlog::clear();
            s.net.clear();
            s.toast("Network log cleared", true, tx);
        })))
}

fn log(s: &Ui, _cx: &Cx<Ui>) -> El {
    let mut lines = col().gap(2.0);
    for l in s.logs.iter().rev().take(400) {
        let warn = l.contains(" warn ");
        lines = lines.child(text(l.clone()).font(mono(11.5)).color(if warn { c("#FFB070") } else { ink2() }).wrap().selectable(true));
    }
    if s.logs.is_empty() {
        lines = lines.child(text("The log is empty.").font(body()).color(ink3()));
    }
    col()
        .gap(16.0)
        .child(panel("log").w_full().padding(20.0).child(lines))
        .child(
            row()
                .gap(10.0)
                .justify_end()
                .child(button("log-open", "Open log file", |_: &mut Ui, _| {
                    let _ = std::process::Command::new("xdg-open").arg(applog::path()).spawn();
                }))
                .child(button("log-copy", "Copy for a bug report", |s: &mut Ui, tx| {
                    let mut report = String::from("EchoScribe diagnostics\n\n");
                    for c in &s.checks {
                        report.push_str(&format!("{} {}: {}\n", if c.ok == Some(false) { "FAIL" } else { "ok" }, c.name, c.detail));
                    }
                    report.push_str("\nLog:\n");
                    report.push_str(&s.logs.iter().rev().take(120).rev().cloned().collect::<Vec<_>>().join("\n"));
                    crate::output::copy(&report);
                    s.toast("Copied. Keys and dictated text are never in it.", true, tx);
                }))
                .child(danger("log-clear", "Clear log", |s: &mut Ui, _| {
                    applog::clear();
                    s.logs.clear();
                })),
        )
}

fn diagnostics(s: &Ui, _cx: &Cx<Ui>) -> El {
    let bad_n = s.checks.iter().filter(|c| c.ok == Some(false)).count();
    let mut list = panel("checks").w_full().py(8.0).child(
        row().px(22.0).py(12.0).justify_between().child(label(&format!("{} checks", s.checks.len()))).child(text(if bad_n == 0 { "All good".to_string() } else { format!("{bad_n} need attention") }).font(small()).color(if bad_n == 0 { ok() } else { bad() })),
    );
    for (i, c) in s.checks.iter().enumerate() {
        let colr = match c.ok {
            Some(true) => Some(ok()),
            Some(false) => Some(bad()),
            None => None,
        };
        list = list.child(rule()).child(
            row()
                .key(format!("chk-{i}"))
                .px(22.0)
                .py(14.0)
                .gap(14.0)
                .items_center()
                .child(led(colr))
                .child(text(c.name.clone()).font(TextStyle::new(14.0, 500.0)).color(ink()).w(200.0))
                .child(text(c.detail.clone()).font(small()).color(if c.ok == Some(false) { c_bad() } else { ink3() }).grow(1.0).min_w(0.0).wrap()),
        );
    }
    col().gap(16.0).child(list).child(text("The same checks run from a terminal with `echoscribe doctor`.").font(small()).color(ink3()))
}

fn c_bad() -> rune::Color {
    c("#FF8A8A")
}

fn data(s: &Ui, _cx: &Cx<Ui>) -> El {
    let cfg_text = toml::to_string_pretty(&s.cfg).unwrap_or_default();
    let open_dir = |key: &'static str, name: &'static str, dir: std::path::PathBuf| {
        button(key, name, move |_: &mut Ui, _| {
            let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
        })
    };
    col()
        .gap(20.0)
        .child(
            panel("data")
                .w_full()
                .padding(24.0)
                .gap(16.0)
                .child(label("Settings file"))
                .child(text("Keys are never in it: they live in your keyring.").font(small()).color(ink3()))
                .child(
                    row()
                        .gap(10.0)
                        .flex_wrap()
                        .child(open_dir("d-cfg", "Open settings folder", crate::config::config_dir()))
                        .child(open_dir("d-data", "Open data folder", crate::config::data_dir()))
                        .child(button("d-export", "Export settings", |s: &mut Ui, tx| {
                            let p = crate::config::data_dir().join(format!("echoscribe-settings-{}.toml", crate::history::now()));
                            match toml::to_string_pretty(&s.cfg).map_err(|e| e.to_string()).and_then(|t| std::fs::write(&p, t).map_err(|e| e.to_string())) {
                                Ok(()) => s.toast(format!("Saved {}", p.display()), true, tx),
                                Err(e) => s.toast(e, false, tx),
                            }
                        }))
                        .child(button("d-import", "Import from clipboard", |s: &mut Ui, tx| {
                            let t = crate::context::clipboard().unwrap_or_default();
                            match toml::from_str::<crate::config::Config>(&t) {
                                Ok(c) => {
                                    s.cfg = c;
                                    s.commit();
                                    s.toast("Settings imported", true, tx);
                                }
                                Err(e) => s.toast(format!("That isn't an EchoScribe settings file: {}", e.message()), false, tx),
                            }
                        })),
                ),
        )
        .child(panel("raw-cfg").w_full().padding(20.0).gap(10.0).child(label("Current settings")).child(text(cfg_text).font(mono(11.5)).color(ink2()).wrap().selectable(true)))
        .child(el().h(1.0))
}
