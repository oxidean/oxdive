//! X11 legs: xcap capture (also covers Wayland via xcap's portal path —
//! one leg, xcap picks internally), enigo x11rb input, rdev input events.

use bytes::Bytes;
use oxdive_core::action::{Action, Modifier, ScrollArgs, Target};
use oxdive_core::computer::{DisplayInfo, Frame, FrameFormat};
use oxdive_core::{Error, Result};
use tokio::sync::mpsc;

use super::super::{ActKind, ActuationLog, Capture, Input, InputEvent, InputEvents};
use super::detect::SessionProbe;

/// xcap-backed capture — used on both session kinds (xcap internally
/// selects xcb on X11 and the ashpd portal on Wayland).
pub struct XcapCapture;

impl XcapCapture {
    /// Construction only fails on hard xcap errors; per-call failures
    /// (portal consent pending) surface as `Ok(None)` frames.
    pub fn new(_probe: &SessionProbe) -> Result<Self> {
        Ok(Self)
    }
}

pub(crate) fn displays() -> Result<Vec<(u32, xcap::Monitor)>> {
    let monitors =
        xcap::Monitor::all().map_err(|e| Error::Substrate(format!("xcap monitors: {e}")))?;
    Ok(monitors
        .into_iter()
        .enumerate()
        .map(|(i, m)| (i as u32, m))
        .collect())
}

#[async_trait::async_trait]
impl Capture for XcapCapture {
    fn displays(&self) -> Result<Vec<DisplayInfo>> {
        displays().map(|ms| {
            ms.into_iter()
                .filter_map(|(i, m)| {
                    Some(DisplayInfo {
                        id: i,
                        bounds: oxdive_core::action::Rect {
                            x: m.x().ok()?,
                            y: m.y().ok()?,
                            w: m.width().ok()?,
                            h: m.height().ok()?,
                        },
                        scale: m.scale_factor().unwrap_or(1.0),
                        primary: m.is_primary().unwrap_or(false),
                    })
                })
                .collect()
        })
    }

    async fn frame(&self, display_id: u32) -> Result<Option<Frame>> {
        let monitor = displays()?
            .into_iter()
            .find(|(i, _)| *i == display_id)
            .map(|(_, m)| m);
        let Some(monitor) = monitor else {
            return Err(Error::Substrate(format!("no display {display_id}")));
        };
        // xcap capture blocks on X11 round-trips / portal I/O.
        let img = tokio::task::spawn_blocking(move || monitor.capture_image())
            .await
            .map_err(|e| Error::Substrate(format!("capture join: {e}")))?
            .map_err(|e| Error::Substrate(format!("xcap capture: {e}")))?;
        Ok(Some(Frame {
            display_id,
            width: img.width(),
            height: img.height(),
            format: FrameFormat::Rgba,
            data: Bytes::from(img.into_raw()),
        }))
    }
}

/// enigo x11rb input (XTest) — the full-coverage X11 input leg.
pub struct X11Input {
    enigo: std::sync::Mutex<enigo::Enigo>,
    log: ActuationLog,
}

impl X11Input {
    /// `Enigo::new` fails without an X display → leg stays absent.
    pub fn new(log: ActuationLog) -> Result<Self> {
        Self::with_settings(
            enigo::Settings {
                linux_delay: 2,
                ..Default::default()
            },
            log,
        )
    }

    /// Wayland variant — steers enigo onto its `wayland` backend (wlr
    /// virtual-pointer/keyboard). Used by the wlroots leg.
    pub fn new_wayland(log: ActuationLog) -> Result<Self> {
        Self::with_settings(
            enigo::Settings {
                linux_delay: 2,
                wayland_display: std::env::var("WAYLAND_DISPLAY").ok(),
                ..Default::default()
            },
            log,
        )
    }

    fn with_settings(settings: enigo::Settings, log: ActuationLog) -> Result<Self> {
        let enigo = enigo::Enigo::new(&settings)
            .map_err(|e| Error::Substrate(format!("enigo connect: {e}")))?;
        Ok(Self {
            enigo: std::sync::Mutex::new(enigo),
            log,
        })
    }
}

/// Map our modifier set to enigo keys, in press order.
fn enigo_modifiers(mods: &[Modifier]) -> Vec<enigo::Key> {
    mods.iter()
        .map(|m| match m {
            Modifier::Ctrl => enigo::Key::Control,
            Modifier::Alt => enigo::Key::Alt,
            Modifier::Shift => enigo::Key::Shift,
            Modifier::Meta => enigo::Key::Meta,
        })
        .collect()
}

/// Normalize a canonical key name to an enigo `Key`. Single chars take
/// the Unicode path; named keys map to enum variants.
pub(crate) fn enigo_key(key: &str) -> Result<enigo::Key> {
    use enigo::Key;
    let k = super::super::resolve::normalize_key_name(key);
    Ok(match k.as_str() {
        "enter" | "return" => Key::Return,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "escape" | "esc" => Key::Escape,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "pgup" => Key::PageUp,
        "pagedown" | "pgdn" => Key::PageDown,
        "capslock" => Key::CapsLock,
        "ctrl" | "control" => Key::Control,
        "alt" => Key::Alt,
        "shift" => Key::Shift,
        "meta" | "super" | "cmd" | "win" => Key::Meta,
        s if s.len() == 1 => Key::Unicode(s.chars().next().unwrap()),
        s if s.starts_with('f') && s[1..].parse::<u8>().is_ok_and(|n| (1..=35).contains(&n)) => {
            fn_key(s)
        }
        _ => return Err(Error::Unsupported(format!("key name: {key}"))),
    })
}

fn fn_key(s: &str) -> enigo::Key {
    use enigo::Key;
    match s {
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        _ => Key::F13, // F13-F35 rare; clamp
    }
}

/// Map an enigo failure into the contract error type.
fn ie(e: enigo::InputError) -> Error {
    Error::Substrate(format!("enigo: {e}"))
}

/// Translate resolved point targets into enigo calls — the shared
/// actuation core, kept separate from the `Input` impl for testing.
/// Every synthesized event is recorded in `log` *before* dispatch so
/// the input-events listener can suppress its own echo.
fn act_with(
    enigo: &mut enigo::Enigo,
    log: &ActuationLog,
    resolve: impl Fn(&Target) -> Result<(i32, i32)>,
    action: &Action,
) -> Result<()> {
    use enigo::{Button, Coordinate, Direction, Keyboard, Mouse};
    let point = |t: &Target| resolve(t);
    match action {
        Action::Move(a) | Action::PointerEmphasis(a) => {
            let (x, y) = point(&a.target)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
        }
        Action::LeftClick(a) => {
            let (x, y) = point(&a.target)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            log.record(ActKind::Button);
            enigo.button(Button::Left, Direction::Click).map_err(ie)?;
        }
        Action::RightClick(a) => {
            let (x, y) = point(&a.target)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            log.record(ActKind::Button);
            enigo.button(Button::Right, Direction::Click).map_err(ie)?;
        }
        Action::MiddleClick(a) => {
            let (x, y) = point(&a.target)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            log.record(ActKind::Button);
            enigo.button(Button::Middle, Direction::Click).map_err(ie)?;
        }
        Action::DoubleClick(a) => {
            let (x, y) = point(&a.target)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            for _ in 0..2 {
                log.record(ActKind::Button);
                enigo.button(Button::Left, Direction::Click).map_err(ie)?;
            }
        }
        Action::Drag(a) => {
            let (x, y) = point(&a.from)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            log.record(ActKind::Button);
            enigo.button(Button::Left, Direction::Press).map_err(ie)?;
            for p in a.path.as_deref().unwrap_or(&[]) {
                let (x, y) = point(&Target::Point {
                    display_id: p.display_id,
                    x: p.x,
                    y: p.y,
                })?;
                log.record(ActKind::Move);
                enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            }
            let (x, y) = point(&a.to)?;
            log.record(ActKind::Move);
            enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
            log.record(ActKind::Button);
            enigo.button(Button::Left, Direction::Release).map_err(ie)?;
        }
        Action::Scroll(a) => scroll(enigo, log, a, &point)?,
        Action::Type(a) => {
            // enigo.text echoes per-char over ~5ms/char (2ms linux_delay
            // press+release + XTest) — one span entry covers the tail.
            let span = std::time::Duration::from_millis(a.text.chars().count() as u64 * 5 + 25);
            log.record_span(ActKind::Key, span);
            enigo.text(&a.text).map(|_| ()).map_err(ie)?;
        }
        Action::Key(a) => {
            let mods = enigo_modifiers(&a.modifiers);
            for m in &mods {
                log.record(ActKind::Key);
                enigo.key(*m, Direction::Press).map_err(ie)?;
            }
            log.record(ActKind::Key);
            let r = enigo.key(enigo_key(&a.key)?, Direction::Click);
            for m in mods.iter().rev() {
                log.record(ActKind::Key);
                enigo.key(*m, Direction::Release).map_err(ie)?;
            }
            r.map_err(ie)?;
        }
        Action::CursorPosition | Action::Screenshot | Action::Wait { .. } => {}
        _ => {
            return Err(Error::Unsupported(format!(
                "action {action:?} not an input action"
            )));
        }
    }
    Ok(())
}

fn scroll(
    enigo: &mut enigo::Enigo,
    log: &ActuationLog,
    a: &ScrollArgs,
    point: &dyn Fn(&Target) -> Result<(i32, i32)>,
) -> Result<()> {
    use enigo::{Axis, Coordinate, Mouse};
    if let Some(t) = &a.target {
        let (x, y) = point(t)?;
        log.record(ActKind::Move);
        enigo.move_mouse(x, y, Coordinate::Abs).map_err(ie)?;
    }
    // Canonical units: dy>0 scrolls down — enigo vertical positive = down.
    if a.dy != 0 {
        log.record(ActKind::Scroll);
        enigo.scroll(a.dy, Axis::Vertical).map_err(ie)?;
    }
    if a.dx != 0 {
        log.record(ActKind::Scroll);
        enigo.scroll(a.dx, Axis::Horizontal).map_err(ie)?;
    }
    Ok(())
}

#[async_trait::async_trait]
impl Input for X11Input {
    async fn act(&self, action: &Action) -> Result<()> {
        // X11Input never resolves itself — mod.rs::resolve_action already
        // rewrote every target to a global-coord Point; a residual Ax
        // target means the rewrite was skipped, which is an error.
        let resolve = |t: &Target| -> Result<(i32, i32)> {
            match t {
                Target::Point { x, y, .. } => Ok((*x, *y)),
                Target::Ax(sel) => sel
                    .bounds_hint
                    .map(|r| (r.x + r.w as i32 / 2, r.y + r.h as i32 / 2))
                    .ok_or_else(|| Error::Substrate("unresolved ax target reached input".into())),
            }
        };
        let mut enigo = self.enigo.lock().unwrap();
        let enigo = &mut *enigo;
        act_with(enigo, &self.log, resolve, action)
    }

    fn pointer_pos(&self) -> Option<(i32, i32)> {
        use enigo::Mouse;
        self.enigo.lock().unwrap().location().ok()
    }
}

/// rdev-backed global-listen leg — one listener serving the chord
/// tracker AND takeover detection (`takeover-detection` ADR). Default
/// chords (`wayland-legs`/SkyDive parity): `Ctrl+Alt+Space` summons
/// the bar (id 0), double-`Esc` stops (id 1).
pub struct RdevInputEvents {
    chords: Vec<Chord>,
    log: ActuationLog,
}

/// A chord spec the tracker fires on.
#[derive(Debug, Clone)]
pub struct Chord {
    /// Hotkey id emitted on match.
    pub id: u32,
    /// Trigger key name (normalized).
    pub trigger: String,
    /// Required held modifiers.
    pub modifiers: Vec<Modifier>,
    /// Required press count within the window (double-esc = 2).
    pub count: u8,
}

/// Pure chord tracker: feed rdev events, get fired ids. Hermetic —
/// `mod tests` cover the state machine.
pub struct ChordTracker {
    chords: Vec<Chord>,
    held_mods: Vec<Modifier>,
    last_esc: Option<std::time::Instant>,
}

impl ChordTracker {
    /// New tracker over chord specs.
    pub fn new(chords: Vec<Chord>) -> Self {
        Self {
            chords,
            held_mods: Vec::new(),
            last_esc: None,
        }
    }

    fn is_modifier(key: &rdev::Key) -> Option<Modifier> {
        Some(match key {
            rdev::Key::ControlLeft | rdev::Key::ControlRight => Modifier::Ctrl,
            rdev::Key::Alt | rdev::Key::AltGr => Modifier::Alt,
            rdev::Key::ShiftLeft | rdev::Key::ShiftRight => Modifier::Shift,
            rdev::Key::MetaLeft | rdev::Key::MetaRight => Modifier::Meta,
            _ => return None,
        })
    }

    fn key_name(key: &rdev::Key) -> String {
        format!("{key:?}").to_lowercase()
    }

    /// Feed one rdev event; `Some(id)` when a chord fires.
    pub fn feed(&mut self, ev: &rdev::Event) -> Option<u32> {
        match ev.event_type {
            rdev::EventType::KeyPress(k) => {
                if let Some(m) = Self::is_modifier(&k) {
                    if !self.held_mods.contains(&m) {
                        self.held_mods.push(m);
                    }
                    return None;
                }
                let name = Self::key_name(&k);
                for chord in &self.chords {
                    if Self::key_name(&k) == chord.trigger
                        && chord.modifiers.iter().all(|m| self.held_mods.contains(m))
                    {
                        if chord.count <= 1 {
                            return Some(chord.id);
                        }
                        // multi-press within 600ms window
                        let now = std::time::Instant::now();
                        let armed = self
                            .last_esc
                            .is_some_and(|t| now.duration_since(t).as_millis() < 600);
                        self.last_esc = Some(now);
                        if armed {
                            self.last_esc = None;
                            return Some(chord.id);
                        }
                        return None;
                    }
                    let _ = name;
                }
                None
            }
            rdev::EventType::KeyRelease(k) => {
                if let Some(m) = Self::is_modifier(&k) {
                    self.held_mods.retain(|h| *h != m);
                }
                None
            }
            _ => None,
        }
    }
}

/// Window a raw event may echo a synthesized one (`takeover-detection`
/// ADR — tunable; fail direction is toward pausing).
const SYNTH_WINDOW: std::time::Duration = std::time::Duration::from_millis(50);

/// Classify a raw rdev event for actuation-log correlation. Modifier
/// key events are `None` — a held modifier alone isn't takeover intent
/// (the tracker still needs them for chord state).
pub(crate) fn act_kind(et: &rdev::EventType) -> Option<ActKind> {
    Some(match et {
        rdev::EventType::KeyPress(k) | rdev::EventType::KeyRelease(k) => {
            if ChordTracker::is_modifier(k).is_some() {
                return None;
            }
            ActKind::Key
        }
        rdev::EventType::ButtonPress(_) | rdev::EventType::ButtonRelease(_) => ActKind::Button,
        rdev::EventType::MouseMove { .. } => ActKind::Move,
        rdev::EventType::Wheel { .. } => ActKind::Scroll,
    })
}

impl RdevInputEvents {
    /// Default chords over the shared `log`: id 0 = Ctrl+Alt+Space
    /// (summon), id 1 = Esc×2 (stop).
    pub fn new(log: ActuationLog) -> Result<Self> {
        Ok(Self {
            chords: vec![
                Chord {
                    id: 0,
                    trigger: "space".into(),
                    modifiers: vec![Modifier::Ctrl, Modifier::Alt],
                    count: 1,
                },
                Chord {
                    id: 1,
                    trigger: "escape".into(),
                    modifiers: vec![],
                    count: 2,
                },
                // WI-0012: mic toggle — Ctrl+Alt+V (press toggles;
                // the tracker is press-only so hold-to-speak would
                // need release events — voice-pipeline-shape ADR).
                // Trigger is rdev's normalized name: KeyV → "keyv".
                Chord {
                    id: 2,
                    trigger: "keyv".into(),
                    modifiers: vec![Modifier::Ctrl, Modifier::Alt],
                    count: 1,
                },
            ],
            log,
        })
    }
}

/// Per-event decision, extracted for hermetic testing: suppression
/// first — synthesized echoes never reach the tracker (an agent's own
/// Esc×2 must not fire the stop chord), then chords, then activity.
fn classify_event(
    ev: &rdev::Event,
    tracker: &mut ChordTracker,
    log: &ActuationLog,
) -> Option<InputEvent> {
    if let Some(kind) = act_kind(&ev.event_type)
        && log.is_synthesized(kind, SYNTH_WINDOW)
    {
        return None;
    }
    if let Some(id) = tracker.feed(ev) {
        return Some(InputEvent::Chord(id));
    }
    act_kind(&ev.event_type).map(|_| InputEvent::Activity)
}

impl InputEvents for RdevInputEvents {
    fn listen(&self) -> Result<mpsc::Receiver<InputEvent>> {
        let (tx, rx) = mpsc::channel(64);
        let mut tracker = ChordTracker::new(self.chords.clone());
        let log = self.log.clone();
        std::thread::spawn(move || {
            let r = rdev::listen(move |ev| {
                if let Some(iev) = classify_event(&ev, &mut tracker, &log) {
                    // Chords are sacred (blocking); Activity coalesces.
                    match iev {
                        InputEvent::Chord(_) => {
                            let _ = tx.blocking_send(iev);
                        }
                        InputEvent::Activity => {
                            let _ = tx.try_send(iev);
                        }
                    }
                }
            });
            if let Err(e) = r {
                tracing::warn!("rdev listen ended: {e:?}");
            }
        });
        Ok(rx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rdev::{EventType, Key};

    fn press(k: Key) -> rdev::Event {
        rdev::Event {
            time: std::time::SystemTime::now(),
            name: None,
            event_type: EventType::KeyPress(k),
        }
    }
    fn release(k: Key) -> rdev::Event {
        rdev::Event {
            time: std::time::SystemTime::now(),
            name: None,
            event_type: EventType::KeyRelease(k),
        }
    }

    #[test]
    fn chord_fires_on_trigger_with_mods() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            count: 1,
        }]);
        assert_eq!(t.feed(&press(Key::ControlLeft)), None);
        assert_eq!(t.feed(&press(Key::Alt)), None);
        assert_eq!(t.feed(&press(Key::Space)), Some(0));
    }

    #[test]
    fn chord_needs_all_mods() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            count: 1,
        }]);
        t.feed(&press(Key::ControlLeft));
        assert_eq!(t.feed(&press(Key::Space)), None);
    }

    #[test]
    fn release_clears_mod() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Ctrl],
            count: 1,
        }]);
        t.feed(&press(Key::ControlLeft));
        t.feed(&release(Key::ControlLeft));
        assert_eq!(t.feed(&press(Key::Space)), None);
    }

    #[test]
    fn double_esc_fires_on_second() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 1,
            trigger: "escape".into(),
            modifiers: vec![],
            count: 2,
        }]);
        assert_eq!(t.feed(&press(Key::Escape)), None);
        assert_eq!(t.feed(&press(Key::Escape)), Some(1));
    }

    #[test]
    fn mic_chord_fires_on_ctrl_alt_keyv() {
        // WI-0012 — rdev normalizes letters to KeyV → "keyv"; the
        // production spec pins that name (regression: "v" never
        // matched).
        assert_eq!(ChordTracker::key_name(&Key::KeyV), "keyv");
        let mut t = ChordTracker::new(vec![Chord {
            id: 2,
            trigger: "keyv".into(),
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            count: 1,
        }]);
        t.feed(&press(Key::ControlLeft));
        t.feed(&press(Key::Alt));
        assert_eq!(t.feed(&press(Key::KeyV)), Some(2));
    }

    #[test]
    fn act_kind_classifies() {
        assert_eq!(
            act_kind(&EventType::KeyPress(Key::KeyA)),
            Some(ActKind::Key)
        );
        assert_eq!(act_kind(&EventType::KeyPress(Key::ControlLeft)), None);
        assert_eq!(
            act_kind(&EventType::ButtonPress(rdev::Button::Left)),
            Some(ActKind::Button)
        );
        assert_eq!(
            act_kind(&EventType::MouseMove { x: 0.0, y: 0.0 }),
            Some(ActKind::Move)
        );
        assert_eq!(
            act_kind(&EventType::Wheel {
                delta_x: 0,
                delta_y: -1
            }),
            Some(ActKind::Scroll)
        );
    }

    #[test]
    fn raw_input_emits_activity() {
        let mut t = ChordTracker::new(vec![]);
        let log = ActuationLog::new();
        assert_eq!(
            classify_event(&press(Key::KeyA), &mut t, &log),
            Some(InputEvent::Activity)
        );
    }

    #[test]
    fn synthesized_echo_is_suppressed() {
        let mut t = ChordTracker::new(vec![]);
        let log = ActuationLog::new();
        log.record(ActKind::Key);
        assert_eq!(classify_event(&press(Key::KeyA), &mut t, &log), None);
        // A different kind still counts as user input.
        assert_eq!(
            classify_event(
                &rdev::Event {
                    time: std::time::SystemTime::now(),
                    name: None,
                    event_type: EventType::ButtonPress(rdev::Button::Left),
                },
                &mut t,
                &log
            ),
            Some(InputEvent::Activity)
        );
    }

    #[test]
    fn stale_log_entry_does_not_suppress() {
        let mut t = ChordTracker::new(vec![]);
        let log = ActuationLog::new();
        // Backdate an entry beyond the window.
        log.record(ActKind::Key);
        {
            let mut q = log.inner.lock().unwrap();
            for (t, _) in q.iter_mut() {
                *t = std::time::Instant::now() - std::time::Duration::from_millis(500);
            }
        }
        assert_eq!(
            classify_event(&press(Key::KeyA), &mut t, &log),
            Some(InputEvent::Activity)
        );
    }

    #[test]
    fn synthesized_esc_cannot_fire_stop_chord() {
        // The agent's own Esc presses are suppressed before the tracker
        // sees them — two synthetic escapes must NOT arm Chord(1).
        let mut t = ChordTracker::new(vec![Chord {
            id: 1,
            trigger: "escape".into(),
            modifiers: vec![],
            count: 2,
        }]);
        let log = ActuationLog::new();
        log.record(ActKind::Key);
        assert_eq!(classify_event(&press(Key::Escape), &mut t, &log), None);
        log.record(ActKind::Key);
        assert_eq!(classify_event(&press(Key::Escape), &mut t, &log), None);
        // And a real (unlogged) Esc pair still fires — no suppression.
        let log2 = ActuationLog::new();
        assert_eq!(
            classify_event(&press(Key::Escape), &mut t, &log2),
            Some(InputEvent::Activity)
        );
        assert_eq!(
            classify_event(&press(Key::Escape), &mut t, &log2),
            Some(InputEvent::Chord(1))
        );
    }

    #[test]
    fn record_span_covers_typed_text_tail() {
        // A Type action's echoes span chars×~5ms — the span entry must
        // suppress a Key echo arriving well past the 50ms base window.
        let mut t = ChordTracker::new(vec![]);
        let log = ActuationLog::new();
        log.record_span(ActKind::Key, std::time::Duration::from_millis(200));
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert_eq!(classify_event(&press(Key::KeyA), &mut t, &log), None);
    }

    #[test]
    fn chord_beats_activity_classification() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Ctrl],
            count: 1,
        }]);
        let log = ActuationLog::new();
        t.feed(&press(Key::ControlLeft));
        assert_eq!(
            classify_event(&press(Key::Space), &mut t, &log),
            Some(InputEvent::Chord(0))
        );
    }

    #[test]
    fn enigo_key_names() {
        assert_eq!(enigo_key("enter").unwrap(), enigo::Key::Return);
        assert_eq!(enigo_key("f4").unwrap(), enigo::Key::F4);
        assert_eq!(enigo_key("a").unwrap(), enigo::Key::Unicode('a'));
        assert!(enigo_key("bogus_key_name").is_err());
    }
}
