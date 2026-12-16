//! Session-loop e2e under a real display — `#[ignore]` +
//! `OXDIVE_TEST_DISPLAY` per the substrate-testing ADR and the
//! e2e-ci-layout ADR (serialized via `--test-threads 1` in CI: one
//! virtual display cannot host parallel pointer tests).
//!
//! WSLg cannot run these — XWayland's root has no real framebuffer for
//! capture, which is the exact blindness this suite exists to cover.
//! CI's xvfb leg has a real framebuffer; hosted Windows runners have
//! interactive desktops; hosted macOS runners run the degrade contract
//! (no TCC grants under SIP) — a granted Mac (manual or self-hosted)
//! runs the full suite via packaging/macos/granted-check.sh.

#[cfg(target_os = "linux")]
use std::process::Command;

use oxdive_core::SessionMode;
use oxdive_core::action::{Action, PointerArgs, Target};
use oxdive_core::computer::{Computer, ObserveHint};
use oxdive_core::fake::FakeOverlay;
use oxdive_core::provider::SessionStatus;
use tokio::sync::mpsc;

use crate::HostComputer;
use crate::session::{SessionInput, SessionLoop};
use crate::testkit::{ScriptedSession, ScriptedUi, batch};

fn display_on() -> bool {
    std::env::var_os("OXDIVE_TEST_DISPLAY").is_some()
}

/// Physical pointer position — out-of-process on linux (xdotool is in
/// the CI dep list; a second tool can't share a bug with the move
/// path), enigo's `GetCursorPos` query on windows (different API from
/// the SendInput write path).
#[cfg(target_os = "linux")]
fn pointer_pos() -> (i32, i32) {
    let out = Command::new("xdotool")
        .args(["getmouselocation", "--shell"])
        .output()
        .expect("xdotool must exist — it is in the CI dep list");
    let s = String::from_utf8_lossy(&out.stdout);
    let (mut x, mut y) = (0i32, 0i32);
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("X=") {
            x = v.parse().expect("xdotool X");
        } else if let Some(v) = line.strip_prefix("Y=") {
            y = v.parse().expect("xdotool Y");
        }
    }
    (x, y)
}

/// Windows: `GetCursorPos` via enigo — read path independent of the
/// SendInput write path.
#[cfg(target_os = "windows")]
fn pointer_pos() -> (i32, i32) {
    use enigo::{Enigo, Mouse, Settings};
    let e = Enigo::new(&Settings::default()).expect("enigo on windows");
    e.location().expect("GetCursorPos")
}

/// macOS: direct `CGEventGetLocation` equivalent — a freshly created
/// CGEvent carries the current cursor position. Kept off the enigo
/// write path per the out-of-band probe principle.
#[cfg(target_os = "macos")]
fn pointer_pos() -> (i32, i32) {
    use core_graphics::event::CGEvent;
    use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
    let src = CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
        .expect("CGEventSource on macos");
    let event = CGEvent::new(src).expect("CGEvent::new on macos");
    let p = event.location();
    (p.x as i32, p.y as i32)
}

/// Pick a point a quarter into the primary display. `display_id` carries
/// the display-relative coords; `gx`/`gy` are the resolved globals for
/// the pointer assertion.
fn quarter_point_on(displays: &[oxdive_core::computer::DisplayInfo]) -> (u32, i32, i32, i32, i32) {
    let d = displays
        .iter()
        .find(|d| d.primary)
        .or_else(|| displays.first())
        .expect("at least one display");
    let rx = d.bounds.w as i32 / 4;
    let ry = d.bounds.h as i32 / 4;
    (d.id, rx, ry, d.bounds.x + rx, d.bounds.y + ry)
}

/// The load-bearing test: a scripted wave drives the real loop against
/// the real substrate — gate hold → review → actuation → Done — with
/// real frame bytes journaled and a physical pointer delta.
#[tokio::test]
#[ignore = "needs a real display — OXDIVE_TEST_DISPLAY=1"]
async fn e2e_scripted_session_moves_pointer_with_real_frames() {
    if !display_on() {
        return;
    }
    let computer = HostComputer::detect();
    let caps = computer.capabilities();
    if !(caps.capture && caps.input_pointer) {
        eprintln!("skipping — caps too thin for this e2e: {caps:?}");
        return;
    }
    // Display bounds before the computer moves into the loop.
    let obs = computer
        .observe(ObserveHint {
            frame: false,
            ax: false,
        })
        .await
        .expect("pre-observe for display bounds");
    let (display_id, rx, ry, gx, gy) = quarter_point_on(&obs.displays);

    let (sess, j) = ScriptedSession::new(vec![vec![batch(vec![
        Action::Move(PointerArgs {
            target: Target::Point {
                display_id,
                x: rx,
                y: ry,
            },
            consequential: true,
        }),
        Action::Done {
            summary: "moved".into(),
        },
    ])]]);
    let (ui, uj) = ScriptedUi::approving();
    let mut lp = SessionLoop::new(
        computer,
        FakeOverlay::new(),
        Box::new(sess),
        SessionInput::none(),
        ui,
        true, // vision — the real-frame assert needs it
        SessionMode::Do,
    )
    .expect("loop constructs on full caps");
    let status = lp
        .run("move the pointer a quarter across the primary display")
        .await
        .expect("session ran");
    assert_eq!(status, SessionStatus::Done);

    // Real frames flowed — impossible on WSLg, proven under xvfb.
    {
        let obs_facts = j.observations.lock().unwrap();
        assert!(!obs_facts.is_empty(), "loop never prompted");
        let f0 = obs_facts[0];
        assert!(
            f0.has_frame,
            "expected real frame bytes in the prompt's observation"
        );
        assert!(f0.frame_w > 0 && f0.frame_h > 0);
    }

    // The gate held the Move for review before it ran.
    {
        let reviews = uj.reviews.lock().unwrap();
        assert!(
            reviews.iter().any(|r| matches!(r.action, Action::Move(_))),
            "gate never reviewed the move: {reviews:?}"
        );
    }

    // The pointer physically moved to the resolved global point.
    let after = pointer_pos();
    assert!(
        (after.0 - gx).abs() <= 2 && (after.1 - gy).abs() <= 2,
        "pointer at {after:?}, expected ~({gx},{gy})"
    );
}

/// A scripted denial must block actuation but not the session — the
/// drop rides the batch result and Done still lands.
#[tokio::test]
#[ignore = "needs a real display — OXDIVE_TEST_DISPLAY=1"]
async fn e2e_review_denial_blocks_actuation() {
    if !display_on() {
        return;
    }
    let computer = HostComputer::detect();
    let caps = computer.capabilities();
    if !(caps.capture && caps.input_pointer) {
        eprintln!("skipping — caps too thin for this e2e: {caps:?}");
        return;
    }
    let obs = computer
        .observe(ObserveHint {
            frame: false,
            ax: false,
        })
        .await
        .expect("pre-observe for display bounds");
    let (display_id, rx, ry, ..) = quarter_point_on(&obs.displays);
    let before = pointer_pos();

    // Two waves: the denied Move drops its pending tail (the loop's
    // documented deny semantics — later actions in the held batch drop),
    // so `done` must arrive on the results re-prompt like a real model.
    let (sess, _j) = ScriptedSession::new(vec![
        vec![batch(vec![Action::Move(PointerArgs {
            target: Target::Point {
                display_id,
                x: rx,
                y: ry,
            },
            consequential: true,
        })])],
        vec![batch(vec![Action::Done {
            summary: "denied move, still done".into(),
        }])],
    ]);
    let (ui, uj) = ScriptedUi::denying();
    let mut lp = SessionLoop::new(
        computer,
        FakeOverlay::new(),
        Box::new(sess),
        SessionInput::none(),
        ui,
        false,
        SessionMode::Do,
    )
    .expect("loop constructs");
    let status = lp.run("try to move").await.expect("session ran");
    assert_eq!(status, SessionStatus::Done);

    let reviews = uj.reviews.lock().unwrap();
    assert!(
        reviews.iter().any(|r| matches!(r.action, Action::Move(_))),
        "gate never asked about the denied move"
    );
    drop(reviews);
    let after = pointer_pos();
    assert_eq!(
        before, after,
        "denied move still moved the pointer: {before:?} -> {after:?}"
    );
}

thread_local! {
    /// `caps.ax` captured before the computer moves into the loop — the
    /// ax assert needs it after `computer` is consumed.
    static CAPS_AX: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `vision: false` must keep frames out of the observation — and the
/// ax-leg answer stays whatever the bus gave (independent of WI-0018's
/// observe-degrade fix).
#[tokio::test]
#[ignore = "needs a real display — OXDIVE_TEST_DISPLAY=1"]
async fn e2e_ax_only_observation() {
    if !display_on() {
        return;
    }
    let computer = HostComputer::detect();
    if !computer.capabilities().input_pointer && !computer.capabilities().input_keyboard {
        eprintln!("skipping — no input leg");
        return;
    }
    CAPS_AX.with(|c| c.set(computer.capabilities().ax));
    let (sess, j) = ScriptedSession::new(vec![vec![batch(vec![Action::Done {
        summary: "observed".into(),
    }])]]);
    let (ui, _uj) = ScriptedUi::approving();
    let mut lp = SessionLoop::new(
        computer,
        FakeOverlay::new(),
        Box::new(sess),
        SessionInput::none(),
        ui,
        false, // vision off
        SessionMode::Do,
    )
    .expect("loop constructs");
    let status = lp.run("observe without frames").await.expect("session ran");
    assert_eq!(status, SessionStatus::Done);

    let obs_facts = j.observations.lock().unwrap();
    assert!(!obs_facts.is_empty());
    let caps_ax = CAPS_AX.with(|c| c.get());
    for f in obs_facts.iter() {
        assert!(!f.has_frame, "vision:false still carried a frame");
        // `has_ax` can't be hard-asserted — a live at-spi bus may still
        // return an empty tree (ax_leg_reports_tree_or_clean_error). The
        // enforceable direction: an ax tree implies the leg existed.
        assert!(
            !f.has_ax || caps_ax,
            "ax tree arrived without the ax cap — hint not honored"
        );
    }
}

/// A mid-run steer text reaches the provider session through the texts
/// channel while a timed wave is still in flight.
#[tokio::test]
#[ignore = "needs a real display — OXDIVE_TEST_DISPLAY=1"]
async fn e2e_steer_mid_run() {
    if !display_on() {
        return;
    }
    let computer = HostComputer::detect();
    if !computer.capabilities().input_pointer && !computer.capabilities().input_keyboard {
        eprintln!("skipping — no input leg");
        return;
    }
    // Done lands at 250ms; the steer text is buffered before run() — the
    // select loop drains it while waiting on the wave.
    let (sess, j) = ScriptedSession::timed(vec![(
        250,
        vec![batch(vec![Action::Done {
            summary: "steered".into(),
        }])],
    )]);
    let (ui, _uj) = ScriptedUi::approving();
    let (tx_text, rx_text) = mpsc::channel(8);
    let mut lp = SessionLoop::new(
        computer,
        FakeOverlay::new(),
        Box::new(sess),
        SessionInput {
            events: None,
            texts: Some(rx_text),
        },
        ui,
        false,
        SessionMode::Do,
    )
    .expect("loop constructs");
    tx_text.send("go faster".to_string()).await.unwrap();
    let status = lp
        .run("a task that outlives the steer")
        .await
        .expect("session ran");
    assert_eq!(status, SessionStatus::Done);
    assert_eq!(
        j.steers.lock().unwrap().as_slice(),
        &["go faster".to_string()],
        "steer text never reached the session"
    );
}
