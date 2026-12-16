//! Cross-OS enigo input leg — the actuation core shared by X11
//! (x11rb), Wayland (wlr via enigo's wayland backend) and Windows
//! (SendInput). Only the `Settings` differ per backend; the action
//! dispatch is identical.
//!
//! Every synthesized event is recorded in the shared `ActuationLog`
//! *before* dispatch so the `InputEvents` listener can suppress its own
//! echo — on Windows `LLKHF_INJECTED` is invisible to rdev, so the log
//! is the ONLY self-event filter (`shared-rdev-inputevents` ADR).

use oxdive_core::action::{Action, Modifier, ScrollArgs, Target};
use oxdive_core::{Error, Result};

use super::{ActKind, ActuationLog, Input};

/// enigo input leg — receives already-resolved global coordinates
/// (`resolve_action` rewrites every target before dispatch).
pub struct EnigoInput {
    enigo: std::sync::Mutex<enigo::Enigo>,
    log: ActuationLog,
}

impl EnigoInput {
    /// Construct with backend-specific settings; `Enigo::new` fails
    /// without a usable backend → leg stays absent.
    pub fn new(settings: enigo::Settings, log: ActuationLog) -> Result<Self> {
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
    let k = super::resolve::normalize_key_name(key);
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
            // enigo.text echoes per-char (~delay/char) — one span entry
            // covers the tail; the listener filters by recency+kind.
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
        // Perception actions are intercepted at substrate act() —
        // a dispatch here is a misroute; they fall to Unsupported.
        Action::Wait { .. } => {}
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
impl Input for EnigoInput {
    async fn act(&self, action: &Action) -> Result<()> {
        // EnigoInput never resolves itself — resolve_action already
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enigo_key_names() {
        assert_eq!(enigo_key("enter").unwrap(), enigo::Key::Return);
        assert_eq!(enigo_key("f4").unwrap(), enigo::Key::F4);
        assert_eq!(enigo_key("a").unwrap(), enigo::Key::Unicode('a'));
        assert!(enigo_key("bogus_key_name").is_err());
    }
}
