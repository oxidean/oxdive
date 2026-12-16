//! Cross-OS rdev-backed global-listen leg — one listener serving the
//! chord tracker AND takeover detection (`takeover-detection` ADR;
//! shared across Linux+Windows per `shared-rdev-inputevents` ADR).
//!
//! Injection-blindness: neither X11's rdev backend nor Windows' LL hooks
//! expose an injected flag (`LLKHF_INJECTED`), so the `ActuationLog` is
//! the ONLY self-event filter — suppression runs BEFORE chord tracking
//! (an agent's own Esc×2 must not fire the stop chord).
//!
//! Default chords (SkyDive parity): `Ctrl+Alt+Space` summons (id 0),
//! double-`Esc` stops (id 1), `Ctrl+Alt+V` toggles mic (id 2).

use oxdive_core::Result;
use oxdive_core::action::Modifier;
use tokio::sync::mpsc;

use super::{ActKind, ActuationLog, InputEvent, InputEvents};

/// rdev-backed listener — emits [`InputEvent::Chord`] for registered
/// chords and [`InputEvent::Activity`] for unsuppressed raw input.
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
    /// Hold-to-speak: emit `ChordRelease` when the trigger or a
    /// required modifier releases while held (`hold-to-speak-release`
    /// ADR). Non-hold chords stay press-only.
    pub hold: bool,
}

/// Pure chord tracker: feed rdev events, get fired ids. Hermetic —
/// `mod tests` cover the state machine.
pub struct ChordTracker {
    chords: Vec<Chord>,
    held_mods: Vec<Modifier>,
    last_esc: Option<std::time::Instant>,
    /// Live hold — set when a `hold` chord's press fires; cleared
    /// (emitting `ChordRelease`) when the trigger or a required
    /// modifier releases. `Some` only for hold chords.
    active_hold: Option<u32>,
}

impl ChordTracker {
    /// New tracker over chord specs.
    pub fn new(chords: Vec<Chord>) -> Self {
        Self {
            chords,
            held_mods: Vec::new(),
            last_esc: None,
            active_hold: None,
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

    /// Feed one rdev event; `Some` when a chord fires or a hold
    /// ends. `Chord` on press-match; `ChordRelease` when a live
    /// hold's trigger or required modifier releases.
    pub fn feed(&mut self, ev: &rdev::Event) -> Option<InputEvent> {
        match ev.event_type {
            rdev::EventType::KeyPress(k) => {
                if let Some(m) = Self::is_modifier(&k) {
                    if !self.held_mods.contains(&m) {
                        self.held_mods.push(m);
                    }
                    return None;
                }
                for chord in &self.chords {
                    if Self::key_name(&k) == chord.trigger
                        && chord.modifiers.iter().all(|m| self.held_mods.contains(m))
                    {
                        // Held-chord auto-repeat: a second press while
                        // the hold is live must not re-fire (and thus
                        // re-toggle) — the hold ends only on release.
                        if chord.hold && self.active_hold == Some(chord.id) {
                            return None;
                        }
                        if chord.count <= 1 {
                            if chord.hold {
                                self.active_hold = Some(chord.id);
                            }
                            return Some(InputEvent::Chord(chord.id));
                        }
                        // multi-press within 600ms window
                        let now = std::time::Instant::now();
                        let armed = self
                            .last_esc
                            .is_some_and(|t| now.duration_since(t).as_millis() < 600);
                        self.last_esc = Some(now);
                        if armed {
                            self.last_esc = None;
                            if chord.hold {
                                self.active_hold = Some(chord.id);
                            }
                            return Some(InputEvent::Chord(chord.id));
                        }
                        return None;
                    }
                }
                None
            }
            rdev::EventType::KeyRelease(k) => {
                if let Some(id) = self.active_hold {
                    let chord = self.chords.iter().find(|c| c.id == id);
                    let ends = chord.is_some_and(|c| {
                        Self::key_name(&k) == c.trigger
                            || Self::is_modifier(&k).is_some_and(|m| c.modifiers.contains(&m))
                    });
                    if ends {
                        self.active_hold = None;
                        if let Some(m) = Self::is_modifier(&k) {
                            self.held_mods.retain(|h| *h != m);
                        }
                        return Some(InputEvent::ChordRelease(id));
                    }
                }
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
    /// Explicit-chords constructor — platforms pick their own modifier
    /// table (macos-chords ADR: Cmd replaces Ctrl on macOS).
    #[cfg(target_os = "macos")]
    pub fn new_with_chords(chords: Vec<Chord>, log: ActuationLog) -> Result<Self> {
        Ok(Self { chords, log })
    }

    /// macOS chord table: Cmd+Alt+Space summon (id 0), Esc×2 stop (id 1),
    /// Cmd+Alt+V voice (id 2) — Cmd avoids the Cmd+Space/Spotlight
    /// collision a bare-Cmd chord would hit (macos-chords ADR).
    #[cfg(target_os = "macos")]
    pub fn new_macos(log: ActuationLog) -> Result<Self> {
        Self::new_with_chords(macos_chords(), log)
    }

    /// Input Monitoring probe — attempts a synchronous `CGEventTap`
    /// creation; `Err` = grant absent (`macos-permissions` ADR). The
    /// probe tap is dropped immediately; no runloop needed. Caveat:
    /// this measures tap *creation*, not event delivery — a tap can
    /// create but deliver nothing in rare post-grant states.
    #[cfg(target_os = "macos")]
    pub fn macos_tap_available() -> bool {
        use core_graphics::event::{
            CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
        };
        CGEventTap::new(
            CGEventTapLocation::HID,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            vec![CGEventType::KeyDown],
            |_, _, _| core_graphics::event::CallbackResult::Keep,
        )
        .is_ok()
    }

    /// Default chords over the shared `log`: id 0 = Ctrl+Alt+Space
    /// (summon), id 1 = Esc×2 (stop), id 2 = Ctrl+Alt+V (mic).
    #[cfg(any(target_os = "linux", windows))]
    pub fn new(log: ActuationLog) -> Result<Self> {
        Ok(Self {
            chords: vec![
                Chord {
                    id: 0,
                    trigger: "space".into(),
                    modifiers: vec![Modifier::Ctrl, Modifier::Alt],
                    count: 1,
                    hold: false,
                },
                Chord {
                    id: 1,
                    trigger: "escape".into(),
                    modifiers: vec![],
                    count: 2,
                    hold: false,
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
                    hold: true,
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
    if let Some(iev) = tracker.feed(ev) {
        return Some(iev);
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
                        InputEvent::Chord(_) | InputEvent::ChordRelease(_) => {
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
            hold: false,
        }]);
        assert_eq!(t.feed(&press(Key::ControlLeft)), None);
        assert_eq!(t.feed(&press(Key::Alt)), None);
        assert_eq!(t.feed(&press(Key::Space)), Some(InputEvent::Chord(0)));
    }

    #[test]
    fn chord_needs_all_mods() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            count: 1,
            hold: false,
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
            hold: false,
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
            hold: false,
        }]);
        assert_eq!(t.feed(&press(Key::Escape)), None);
        assert_eq!(t.feed(&press(Key::Escape)), Some(InputEvent::Chord(1)));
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
            hold: false,
        }]);
        t.feed(&press(Key::ControlLeft));
        t.feed(&press(Key::Alt));
        assert_eq!(t.feed(&press(Key::KeyV)), Some(InputEvent::Chord(2)));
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
            hold: false,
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
            hold: false,
        }]);
        let log = ActuationLog::new();
        t.feed(&press(Key::ControlLeft));
        assert_eq!(
            classify_event(&press(Key::Space), &mut t, &log),
            Some(InputEvent::Chord(0))
        );
    }
}

/// The macOS chord table (`macos-chords` ADR) — Cmd-modifier variants
/// of the default Ctrl chords, same ids.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn macos_chords() -> Vec<Chord> {
    vec![
        Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Meta, Modifier::Alt],
            count: 1,
            hold: false,
        },
        Chord {
            id: 1,
            trigger: "escape".into(),
            modifiers: vec![],
            count: 2,
            hold: false,
        },
        Chord {
            id: 2,
            trigger: "keyv".into(),
            modifiers: vec![Modifier::Meta, Modifier::Alt],
            count: 1,
            hold: true,
        },
    ]
}

#[cfg(test)]
mod macos_tests {
    use super::*;
    use rdev::{EventType, Key};

    fn ev(k: Key) -> rdev::Event {
        rdev::Event {
            time: std::time::SystemTime::now(),
            name: None,
            event_type: EventType::KeyPress(k),
        }
    }

    #[test]
    fn macos_chords_use_meta_modifier() {
        let chords = macos_chords();
        assert_eq!(chords.len(), 3);
        // Cmd+Alt+Space fires id 0 through the real tracker.
        let mut t = ChordTracker::new(chords);
        assert_eq!(t.feed(&ev(Key::MetaLeft)), None);
        assert_eq!(t.feed(&ev(Key::Alt)), None);
        assert_eq!(t.feed(&ev(Key::Space)), Some(InputEvent::Chord(0)));
    }

    #[test]
    fn macos_ctrl_chord_does_not_fire_summon() {
        // Ctrl+Alt+Space must NOT fire the macOS table — Cmd is required.
        let mut t = ChordTracker::new(macos_chords());
        assert_eq!(t.feed(&ev(Key::ControlLeft)), None);
        assert_eq!(t.feed(&ev(Key::Alt)), None);
        assert_eq!(t.feed(&ev(Key::Space)), None);
    }
}

#[cfg(test)]
mod hold_tests {
    //! WI-0026 — hold-to-speak release semantics.
    use super::*;
    use rdev::{EventType, Key};

    fn ev(t: EventType) -> rdev::Event {
        rdev::Event {
            time: std::time::SystemTime::now(),
            name: None,
            event_type: t,
        }
    }

    fn mic_chord() -> Chord {
        Chord {
            id: 2,
            trigger: "keyv".into(),
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            count: 1,
            hold: true,
        }
    }

    #[test]
    fn hold_chord_release_on_trigger() {
        let mut t = ChordTracker::new(vec![mic_chord()]);
        t.feed(&ev(EventType::KeyPress(Key::ControlLeft)));
        t.feed(&ev(EventType::KeyPress(Key::Alt)));
        assert_eq!(
            t.feed(&ev(EventType::KeyPress(Key::KeyV))),
            Some(InputEvent::Chord(2))
        );
        assert_eq!(
            t.feed(&ev(EventType::KeyRelease(Key::KeyV))),
            Some(InputEvent::ChordRelease(2))
        );
    }

    #[test]
    fn hold_chord_release_on_required_mod() {
        // Releasing Ctrl while V is still held ends the hold too.
        let mut t = ChordTracker::new(vec![mic_chord()]);
        t.feed(&ev(EventType::KeyPress(Key::ControlLeft)));
        t.feed(&ev(EventType::KeyPress(Key::Alt)));
        t.feed(&ev(EventType::KeyPress(Key::KeyV)));
        assert_eq!(
            t.feed(&ev(EventType::KeyRelease(Key::ControlLeft))),
            Some(InputEvent::ChordRelease(2))
        );
        // Already cleared — V's own release emits nothing further.
        assert_eq!(t.feed(&ev(EventType::KeyRelease(Key::KeyV))), None);
    }

    #[test]
    fn non_hold_chord_never_releases() {
        let mut t = ChordTracker::new(vec![Chord {
            id: 0,
            trigger: "space".into(),
            modifiers: vec![Modifier::Ctrl],
            count: 1,
            hold: false,
        }]);
        t.feed(&ev(EventType::KeyPress(Key::ControlLeft)));
        assert_eq!(
            t.feed(&ev(EventType::KeyPress(Key::Space))),
            Some(InputEvent::Chord(0))
        );
        assert_eq!(t.feed(&ev(EventType::KeyRelease(Key::Space))), None);
    }

    #[test]
    fn release_without_active_hold_is_none() {
        let mut t = ChordTracker::new(vec![mic_chord()]);
        assert_eq!(t.feed(&ev(EventType::KeyRelease(Key::KeyV))), None);
    }
}

#[cfg(test)]
mod hold_repeat_tests {
    use super::*;
    use rdev::{EventType, Key};

    fn ev(t: EventType) -> rdev::Event {
        rdev::Event {
            time: std::time::SystemTime::now(),
            name: None,
            event_type: t,
        }
    }

    #[test]
    fn held_chord_repeat_press_does_not_refire() {
        // Auto-repeat KeyV while the hold is live must not re-fire
        // Chord(2) — that would re-toggle the mic mid-hold.
        let mut t = ChordTracker::new(vec![Chord {
            id: 2,
            trigger: "keyv".into(),
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            count: 1,
            hold: true,
        }]);
        t.feed(&ev(EventType::KeyPress(Key::ControlLeft)));
        t.feed(&ev(EventType::KeyPress(Key::Alt)));
        assert_eq!(
            t.feed(&ev(EventType::KeyPress(Key::KeyV))),
            Some(InputEvent::Chord(2))
        );
        // Repeated presses: nothing until the release.
        assert_eq!(t.feed(&ev(EventType::KeyPress(Key::KeyV))), None);
        assert_eq!(t.feed(&ev(EventType::KeyPress(Key::KeyV))), None);
        assert_eq!(
            t.feed(&ev(EventType::KeyRelease(Key::KeyV))),
            Some(InputEvent::ChordRelease(2))
        );
    }
}
