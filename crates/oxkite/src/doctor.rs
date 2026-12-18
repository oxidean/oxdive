//! `oxkite doctor` — permission + capability checklist (WI-0015).
//!
//! Renders one row per grant/capability with remediation guidance and an
//! exit code reflecting the *critical* set (spec contract 2). All probing
//! goes through the [`Probe`] trait and all pane-opening through [`Opener`]
//! so tests never touch OS APIs.

use std::fmt::Write as _;

/// A single checklist line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub state: RowState,
    /// Missing-and-critical flips the exit code to 1.
    pub critical: bool,
    /// Deep-link URL (macOS) or remediation note shown when not `Ok`.
    pub remediation: Option<String>,
    /// `--open` target — only ever a pane URL on macOS.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Ok,
    Missing,
    Warn,
    Info,
}

/// What the local install can see/do — injected in tests.
pub trait Probe {
    fn rows(&self) -> Vec<Row>;
    fn signing_identity(&self) -> String;
}

/// Rendered checklist.
pub struct Report {
    pub rows: Vec<Row>,
    pub identity: String,
}

impl Report {
    pub fn critical_missing(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.critical && r.state == RowState::Missing)
            .count()
    }

    pub fn exit_code(&self) -> i32 {
        if self.critical_missing() == 0 { 0 } else { 1 }
    }

    /// Deep-link URLs for missing rows that carry one (`--open` targets).
    pub fn open_urls(&self) -> Vec<String> {
        self.rows
            .iter()
            .filter(|r| matches!(r.state, RowState::Missing | RowState::Warn))
            .filter_map(|r| r.url.clone())
            .collect()
    }

    pub fn to_text(&self) -> String {
        let mut s = String::from("oxkite doctor\n");
        for r in &self.rows {
            let mark = match r.state {
                RowState::Ok => "[ok]",
                RowState::Missing => "[MISSING]",
                RowState::Warn => "[warn]",
                RowState::Info => "[info]",
            };
            let _ = writeln!(s, "  {mark:9} {}", r.name);
            if r.state != RowState::Ok
                && let Some(rem) = &r.remediation
            {
                let _ = writeln!(s, "             → {rem}");
            }
        }
        let _ = writeln!(s, "signature: {}", self.identity);
        let _ = writeln!(s, "critical missing: {}", self.critical_missing());
        s
    }
}

pub fn render(p: &dyn Probe) -> Report {
    Report {
        rows: p.rows(),
        identity: p.signing_identity(),
    }
}

/// macOS System Settings deep-links (spec contract 2).
#[cfg(target_os = "macos")]
pub mod panes {
    pub const SCREEN_CAPTURE: &str =
        "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
    pub const ACCESSIBILITY: &str =
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
    pub const LISTEN_EVENT: &str =
        "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent";
    pub const MICROPHONE: &str =
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";
}

/// Opens deep-link URLs — injected in tests so nothing actually opens.
pub trait Opener {
    fn open(&self, url: &str) -> std::io::Result<()>;
}

pub struct ProcessOpener;

impl Opener for ProcessOpener {
    fn open(&self, url: &str) -> std::io::Result<()> {
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open").arg(url).status()?;
        }
        #[cfg(target_os = "linux")]
        {
            std::process::Command::new("xdg-open").arg(url).status()?;
        }
        #[cfg(target_os = "windows")]
        {
            std::process::Command::new("cmd")
                .args(["/c", "start", "", url])
                .status()?;
        }
        Ok(())
    }
}

/// Real probe — binds `HostComputer::detect()` caps + macOS `GrantStatus`.
pub struct OsProbe;

impl Probe for OsProbe {
    fn rows(&self) -> Vec<Row> {
        rows_for_host(&crate::HostComputer::detect())
    }

    fn signing_identity(&self) -> String {
        signing_identity()
    }
}

/// Row construction split from the trait so tests can drive it without
/// constructing a real `HostComputer`.
#[cfg(target_os = "macos")]
fn rows_for_host(c: &crate::computer::MacComputer) -> Vec<Row> {
    use oxkite_core::computer::Computer;
    let g = c.probe();
    let mut rows = vec![
        grant_row(
            "Screen Recording",
            g.screen_recording,
            panes::SCREEN_CAPTURE,
            true,
        ),
        grant_row("Accessibility", g.accessibility, panes::ACCESSIBILITY, true),
        grant_row(
            "Input Monitoring",
            g.input_monitoring,
            panes::LISTEN_EVENT,
            false,
        ),
        Row {
            name: "Microphone".into(),
            state: RowState::Info,
            critical: false,
            remediation: Some(format!(
                "prompts on first voice use — pane: {}",
                panes::MICROPHONE
            )),
            url: None,
        },
    ];
    rows.extend(caps_rows(&c.capabilities()));
    rows
}

#[cfg(target_os = "macos")]
fn grant_row(name: &str, granted: bool, pane: &'static str, critical: bool) -> Row {
    Row {
        name: name.into(),
        state: if granted {
            RowState::Ok
        } else {
            RowState::Missing
        },
        critical,
        remediation: (!granted).then(|| format!("grant in System Settings: {pane}")),
        url: (!granted).then(|| pane.to_string()),
    }
}

#[cfg(not(target_os = "macos"))]
fn rows_for_host(c: &crate::HostComputer) -> Vec<Row> {
    use oxkite_core::computer::Computer;
    let mut rows = caps_rows(&c.capabilities());
    rows.push(platform_note_row());
    rows
}

/// Cap→row mapping shared by every OS's report (macOS appends its grants
/// ahead of these). capture+input are critical; the rest warn.
fn caps_rows(caps: &oxkite_core::computer::ComputerCaps) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut cap = |name: &str, ok: bool, critical: bool, note: &str| {
        rows.push(Row {
            name: name.into(),
            state: if ok {
                RowState::Ok
            } else if critical {
                RowState::Missing
            } else {
                RowState::Warn
            },
            critical,
            remediation: (!ok).then(|| note.to_string()),
            url: None,
        });
    };
    cap(
        "screen capture",
        caps.capture,
        true,
        "no capture backend — check display server",
    );
    cap(
        "pointer input",
        caps.input_pointer,
        true,
        "no pointer backend",
    );
    cap(
        "keyboard input",
        caps.input_keyboard,
        true,
        "no keyboard backend",
    );
    cap(
        "accessibility tree",
        caps.ax,
        false,
        "agent runs vision-only without AX",
    );
    cap(
        "overlay annotations",
        caps.overlay,
        false,
        "annotations disabled",
    );
    cap(
        "global hotkeys",
        caps.global_hotkey,
        false,
        "no summon/stop chords",
    );
    rows
}

#[cfg(target_os = "linux")]
fn platform_note_row() -> Row {
    Row {
        name: "wayland note".into(),
        state: RowState::Info,
        critical: false,
        remediation: Some(
            "X11: full support. Wayland: portal consent prompt on first capture/shortcut use"
                .into(),
        ),
        url: None,
    }
}

#[cfg(target_os = "windows")]
fn platform_note_row() -> Row {
    Row {
        name: "elevation note".into(),
        state: RowState::Info,
        critical: false,
        remediation: Some(
            "input to elevated windows needs a signed uiAccess build — inert on unsigned builds"
                .into(),
        ),
        url: None,
    }
}

/// Best-effort signing identity (spec contract 2 — "best-effort probe").
#[cfg(target_os = "macos")]
fn signing_identity() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "unknown".into();
    };
    match std::process::Command::new("codesign")
        .args(["-dv", &exe.to_string_lossy()])
        .output()
    {
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr);
            stderr
                .lines()
                .find(|l| l.starts_with("Signature=") || l.starts_with("CDHash="))
                .map(|l| l.trim_start_matches("Signature=").to_string())
                .unwrap_or_else(|| "unsigned".into())
        }
        Err(_) => "unknown".into(),
    }
}

#[cfg(not(target_os = "macos"))]
fn signing_identity() -> String {
    // Windows: Get-AuthenticodeSignature needs powershell — skip the spawn;
    // the release pipeline's gate step knows the truth. Linux: unsigned by design.
    #[cfg(target_os = "windows")]
    {
        "windows build — check `Get-AuthenticodeSignature` on the installed exe".into()
    }
    #[cfg(target_os = "linux")]
    {
        "n/a (linux packages unsigned)".into()
    }
}

/// Bar status hint (spec contract 6) — pure seam, testable on any OS.
/// Returns the hint text when critical grants are missing.
#[cfg(any(target_os = "macos", test))]
pub fn missing_hint(critical_missing: usize) -> Option<String> {
    (critical_missing > 0).then(|| "grants missing — run `oxkite doctor`".to_string())
}

#[cfg(target_os = "macos")]
pub fn grants_missing_hint(g: &crate::computer::GrantStatus) -> Option<String> {
    missing_hint((!g.screen_recording) as usize + (!g.accessibility) as usize)
}

/// `oxkite doctor [--open]` entry point.
pub fn cmd(args: &[String]) -> i32 {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "usage: oxkite doctor [--open]\n\
             \n\
             \x20 probe the OS substrate (display, input, permissions,\n\
             \x20 accessibility) and print a capability report\n\
             \x20 --open     follow remediation deep-links for anything\n\
             \x20            missing\n\
             \x20 exit 0 when everything needed is granted, 1 otherwise"
        );
        return 0;
    }
    let open = args.iter().any(|a| a == "--open");
    let report = render(&OsProbe);
    print!("{}", report.to_text());
    if open {
        open_report(&report, &ProcessOpener);
    }
    report.exit_code()
}

/// `--open` plumbing — split from `cmd` so tests drive an injected opener
/// end-to-end (spec contract AC4).
pub fn open_report(report: &Report, opener: &dyn Opener) {
    let urls = report.open_urls();
    if urls.is_empty() {
        println!("nothing to open — no missing grants with panes");
    }
    for url in urls {
        if let Err(e) = opener.open(&url) {
            eprintln!("open {url}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxkite_core::computer::ComputerCaps;
    use std::cell::RefCell;

    struct FakeProbe {
        rows: Vec<Row>,
    }
    impl Probe for FakeProbe {
        fn rows(&self) -> Vec<Row> {
            self.rows.clone()
        }
        fn signing_identity(&self) -> String {
            "adhoc".into()
        }
    }

    fn row(name: &str, state: RowState, critical: bool) -> Row {
        Row {
            name: name.into(),
            state,
            critical,
            remediation: (state != RowState::Ok).then(|| format!("fix {name}")),
            url: None,
        }
    }

    #[test]
    fn all_ok_exits_zero() {
        let p = FakeProbe {
            rows: vec![
                row("capture", RowState::Ok, true),
                row("ax", RowState::Ok, false),
            ],
        };
        let r = render(&p);
        assert_eq!(r.critical_missing(), 0);
        assert_eq!(r.exit_code(), 0);
        assert!(r.to_text().contains("signature: adhoc"));
    }

    #[test]
    fn missing_critical_exits_one() {
        let p = FakeProbe {
            rows: vec![
                row("Screen Recording", RowState::Missing, true),
                row("Input Monitoring", RowState::Missing, false),
            ],
        };
        let r = render(&p);
        assert_eq!(r.critical_missing(), 1);
        assert_eq!(r.exit_code(), 1);
        let text = r.to_text();
        assert!(text.contains("[MISSING] Screen Recording"));
        assert!(text.contains("→ fix Screen Recording"));
    }

    #[test]
    fn missing_noncritical_keeps_zero() {
        let p = FakeProbe {
            rows: vec![
                row("capture", RowState::Ok, true),
                row("overlay", RowState::Missing, false),
            ],
        };
        let r = render(&p);
        assert_eq!(r.exit_code(), 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn open_urls_only_collects_pane_links() {
        let p = FakeProbe {
            rows: vec![
                Row {
                    name: "Screen Recording".into(),
                    state: RowState::Missing,
                    critical: true,
                    remediation: Some("grant in System Settings".into()),
                    url: Some(panes::SCREEN_CAPTURE.into()),
                },
                Row {
                    name: "ax".into(),
                    state: RowState::Warn,
                    critical: false,
                    remediation: Some("just a note".into()),
                    url: None,
                },
            ],
        };
        let urls = render(&p).open_urls();
        assert_eq!(urls.len(), 1);
        assert!(urls[0].starts_with("x-apple.systempreferences:"));
        assert!(urls[0].contains("Privacy_ScreenCapture"));
    }

    #[test]
    fn hint_appears_only_on_critical_missing() {
        assert!(missing_hint(0).is_none());
        let h = missing_hint(1).unwrap();
        assert!(h.contains("oxkite doctor"));
        assert!(missing_hint(2).is_some());
    }

    #[test]
    fn open_report_drives_injected_opener() {
        struct Rec(RefCell<Vec<String>>);
        impl Opener for Rec {
            fn open(&self, url: &str) -> std::io::Result<()> {
                self.0.borrow_mut().push(url.to_string());
                Ok(())
            }
        }
        let p = FakeProbe {
            rows: vec![
                Row {
                    name: "Screen Recording".into(),
                    state: RowState::Missing,
                    critical: true,
                    remediation: Some("grant it".into()),
                    url: Some("x-apple.systempreferences:test".into()),
                },
                Row {
                    name: "ax".into(),
                    state: RowState::Ok,
                    critical: false,
                    remediation: None,
                    url: Some("x-apple.systempreferences:should-not-open".into()),
                },
            ],
        };
        let report = render(&p);
        let rec = Rec(RefCell::new(vec![]));
        open_report(&report, &rec);
        assert_eq!(
            rec.0.borrow().as_slice(),
            ["x-apple.systempreferences:test"]
        );
    }

    // ---- caps_rows — the real cap→row mapping every OS report uses ----

    fn caps(all: bool) -> ComputerCaps {
        ComputerCaps {
            capture: all,
            input_pointer: all,
            input_keyboard: all,
            ax: all,
            overlay: all,
            global_hotkey: all,
        }
    }

    #[test]
    fn caps_rows_all_ok() {
        let rows = caps_rows(&caps(true));
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|r| r.state == RowState::Ok));
        assert!(rows.iter().all(|r| r.remediation.is_none()));
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "screen capture",
                "pointer input",
                "keyboard input",
                "accessibility tree",
                "overlay annotations",
                "global hotkeys",
            ]
        );
    }

    #[test]
    fn caps_rows_missing_splits_critical_from_warn() {
        let rows = caps_rows(&caps(false));
        // capture + both input legs are critical → Missing;
        // ax/overlay/hotkey degrade → Warn.
        let by_name = |n: &str| rows.iter().find(|r| r.name == n).unwrap();
        for n in ["screen capture", "pointer input", "keyboard input"] {
            let r = by_name(n);
            assert_eq!(r.state, RowState::Missing, "{n}");
            assert!(r.critical, "{n} must be critical");
            assert!(r.remediation.is_some(), "{n} needs a hint");
        }
        for n in [
            "accessibility tree",
            "overlay annotations",
            "global hotkeys",
        ] {
            let r = by_name(n);
            assert_eq!(r.state, RowState::Warn, "{n}");
            assert!(!r.critical, "{n} must not be critical");
        }
    }

    #[test]
    fn caps_rows_partial_keeps_critical_count() {
        // Only the AX leg missing — doctor must still exit 0.
        let mut c = caps(true);
        c.ax = false;
        let report = Report {
            rows: caps_rows(&c),
            identity: "test".into(),
        };
        assert_eq!(report.critical_missing(), 0);
        assert_eq!(report.exit_code(), 0);
    }

    #[test]
    fn opener_trait_is_injectable() {
        struct Rec(RefCell<Vec<String>>);
        impl Opener for Rec {
            fn open(&self, url: &str) -> std::io::Result<()> {
                self.0.borrow_mut().push(url.to_string());
                Ok(())
            }
        }
        let r = Rec(RefCell::new(vec![]));
        r.open("x-apple.systempreferences:test").unwrap();
        assert_eq!(r.0.borrow().len(), 1);
    }
}
