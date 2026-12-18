//! XDG-portal legs — RemoteDesktop input + GlobalShortcuts hotkey via
//! ashpd 0.13 (`wayland-legs` ADR). Best-effort: leg construction is lazy
//! (portal consent is a per-session dialog); presence means "the
//! mechanism exists", not that consent was granted.

use oxkite_core::action::{Action, Modifier, Target};
use oxkite_core::{Error, Result};
use tokio::sync::{Mutex, mpsc};

use ashpd::desktop::remote_desktop::{DeviceType, KeyState, RemoteDesktop, SelectDevicesOptions};
use ashpd::desktop::{CreateSessionOptions, PersistMode, Session};

use super::super::{Input, InputEvent, InputEvents};

/// RemoteDesktop portal input — for GNOME/KDE Wayland where neither
/// XTest nor wlr-virtual-input exists.
pub struct PortalInput {
    inner: Mutex<Option<PortalSession>>,
}

struct PortalSession {
    proxy: RemoteDesktop,
    session: Session<RemoteDesktop>,
}

impl PortalInput {
    /// Lazy — construction always succeeds; first `act` opens the
    /// portal session (and its consent dialog).
    pub fn new() -> Result<Self> {
        Ok(Self {
            inner: Mutex::new(None),
        })
    }

    async fn session(&self) -> Result<tokio::sync::MutexGuard<'_, Option<PortalSession>>> {
        let mut guard = self.inner.lock().await;
        if guard.is_none() {
            let proxy = RemoteDesktop::new()
                .await
                .map_err(|e| Error::Substrate(format!("portal proxy: {e}")))?;
            let session = proxy
                .create_session(CreateSessionOptions::default())
                .await
                .map_err(|e| Error::Substrate(format!("portal session: {e}")))?;
            let mut sel = SelectDevicesOptions::default()
                .set_devices(DeviceType::Keyboard | DeviceType::Pointer);
            sel = sel.set_persist_mode(PersistMode::ExplicitlyRevoked);
            proxy
                .select_devices(&session, sel)
                .await
                .map_err(|e| Error::Substrate(format!("portal select_devices: {e}")))?;
            // Consent dialog lives here — Request resolves on user answer.
            let req = proxy
                .start(&session, None, Default::default())
                .await
                .map_err(|e| Error::Substrate(format!("portal start: {e}")))?;
            let _selected = req
                .response()
                .map_err(|e| Error::Substrate(format!("portal start response: {e}")))?;
            *guard = Some(PortalSession { proxy, session });
        }
        Ok(guard)
    }
}

fn key_state(press: bool) -> KeyState {
    if press {
        KeyState::Pressed
    } else {
        KeyState::Released
    }
}

/// evdev button codes for portal NotifyPointerButton.
fn button_code(b: u8) -> i32 {
    match b {
        0 => 0x110, // BTN_LEFT
        1 => 0x112, // BTN_MIDDLE
        2 => 0x111, // BTN_RIGHT
        other => 0x110 + other as i32,
    }
}

/// Key name → evdev keycode for portal keycode notify. Minimal map —
/// covers modifiers + common keys; chars use keysym path instead.
fn evdev_keycode(key: &str) -> Option<i32> {
    Some(match key {
        "esc" | "escape" => 1,
        "enter" | "return" => 28,
        "tab" => 15,
        "space" => 57,
        "backspace" => 14,
        "delete" | "del" => 111,
        "ctrl" | "control" => 29,
        "shift" => 42,
        "alt" => 56,
        "meta" | "super" | "cmd" | "win" => 125,
        "up" => 103,
        "down" => 108,
        "left" => 105,
        "right" => 106,
        "home" => 102,
        "end" => 107,
        "pageup" | "pgup" => 104,
        "pagedown" | "pgdn" => 109,
        s if s.len() == 1 => return char_keycode(s.chars().next().unwrap()),
        _ => return None,
    })
}

/// US-layout evdev codes for printable chars (best-effort).
fn char_keycode(c: char) -> Option<i32> {
    Some(match c {
        'a' => 30,
        'b' => 48,
        'c' => 46,
        'd' => 32,
        'e' => 18,
        'f' => 33,
        'g' => 34,
        'h' => 35,
        'i' => 23,
        'j' => 36,
        'k' => 37,
        'l' => 38,
        'm' => 50,
        'n' => 49,
        'o' => 24,
        'p' => 25,
        'q' => 16,
        'r' => 19,
        's' => 31,
        't' => 20,
        'u' => 22,
        'v' => 47,
        'w' => 17,
        'x' => 45,
        'y' => 21,
        'z' => 44,
        '1' => 2,
        '2' => 3,
        '3' => 4,
        '4' => 5,
        '5' => 6,
        '6' => 7,
        '7' => 8,
        '8' => 9,
        '9' => 10,
        '0' => 11,
        '-' => 12,
        '=' => 13,
        '[' => 26,
        ']' => 27,
        ';' => 39,
        '\'' => 40,
        '`' => 41,
        '\\' => 43,
        ',' => 51,
        '.' => 52,
        '/' => 53,
        _ => return None,
    })
}

fn modifier_code(m: Modifier) -> i32 {
    match m {
        Modifier::Ctrl => 29,  // LEFTCTRL
        Modifier::Shift => 42, // LEFTSHIFT
        Modifier::Alt => 56,   // LEFTALT
        Modifier::Meta => 125, // LEFTMETA
    }
}

#[async_trait::async_trait]
impl Input for PortalInput {
    async fn act(&self, action: &Action) -> Result<()> {
        let mut guard = self.session().await?;
        let ps = guard.as_mut().unwrap();
        use ashpd::desktop::remote_desktop::{
            NotifyKeyboardKeycodeOptions, NotifyPointerAxisOptions, NotifyPointerButtonOptions,
            NotifyPointerMotionAbsoluteOptions,
        };
        let point = |t: &Target| -> Result<(i32, i32)> {
            match t {
                Target::Point { x, y, .. } => Ok((*x, *y)),
                Target::Ax(sel) => sel
                    .bounds_hint
                    .map(|r| (r.x + r.w as i32 / 2, r.y + r.h as i32 / 2))
                    .ok_or_else(|| Error::Substrate("unresolved ax target reached input".into())),
            }
        };
        let pe = |e: ashpd::Error| Error::Substrate(format!("portal: {e}"));
        let p = &ps.proxy;
        let s = &ps.session;
        match action {
            Action::Move(a) | Action::PointerEmphasis(a) => {
                let (x, y) = point(&a.target)?;
                p.notify_pointer_motion_absolute(
                    s,
                    0,
                    x as f64,
                    y as f64,
                    NotifyPointerMotionAbsoluteOptions::default(),
                )
                .await
                .map_err(pe)?;
            }
            Action::LeftClick(a)
            | Action::RightClick(a)
            | Action::MiddleClick(a)
            | Action::DoubleClick(a) => {
                let (x, y) = point(&a.target)?;
                let (btn, clicks) = match action {
                    Action::LeftClick(_) => (0u8, 1u8),
                    Action::RightClick(_) => (2, 1),
                    Action::MiddleClick(_) => (1, 1),
                    _ => (0, 2),
                };
                p.notify_pointer_motion_absolute(
                    s,
                    0,
                    x as f64,
                    y as f64,
                    NotifyPointerMotionAbsoluteOptions::default(),
                )
                .await
                .map_err(pe)?;
                for _ in 0..clicks {
                    p.notify_pointer_button(
                        s,
                        button_code(btn),
                        KeyState::Pressed,
                        NotifyPointerButtonOptions::default(),
                    )
                    .await
                    .map_err(pe)?;
                    p.notify_pointer_button(
                        s,
                        button_code(btn),
                        KeyState::Released,
                        NotifyPointerButtonOptions::default(),
                    )
                    .await
                    .map_err(pe)?;
                }
            }
            Action::Drag(a) => {
                let (x, y) = point(&a.from)?;
                p.notify_pointer_motion_absolute(
                    s,
                    0,
                    x as f64,
                    y as f64,
                    NotifyPointerMotionAbsoluteOptions::default(),
                )
                .await
                .map_err(pe)?;
                p.notify_pointer_button(
                    s,
                    button_code(0),
                    KeyState::Pressed,
                    NotifyPointerButtonOptions::default(),
                )
                .await
                .map_err(pe)?;
                for pt in a.path.as_deref().unwrap_or(&[]) {
                    let (x, y) = point(&Target::Point {
                        display_id: pt.display_id,
                        x: pt.x,
                        y: pt.y,
                    })?;
                    p.notify_pointer_motion_absolute(
                        s,
                        0,
                        x as f64,
                        y as f64,
                        NotifyPointerMotionAbsoluteOptions::default(),
                    )
                    .await
                    .map_err(pe)?;
                }
                let (x, y) = point(&a.to)?;
                p.notify_pointer_motion_absolute(
                    s,
                    0,
                    x as f64,
                    y as f64,
                    NotifyPointerMotionAbsoluteOptions::default(),
                )
                .await
                .map_err(pe)?;
                p.notify_pointer_button(
                    s,
                    button_code(0),
                    KeyState::Released,
                    NotifyPointerButtonOptions::default(),
                )
                .await
                .map_err(pe)?;
            }
            Action::Scroll(a) => {
                if let Some(t) = &a.target {
                    let (x, y) = point(t)?;
                    p.notify_pointer_motion_absolute(
                        s,
                        0,
                        x as f64,
                        y as f64,
                        NotifyPointerMotionAbsoluteOptions::default(),
                    )
                    .await
                    .map_err(pe)?;
                }
                p.notify_pointer_axis(
                    s,
                    a.dx as f64,
                    a.dy as f64,
                    NotifyPointerAxisOptions::default().set_finish(true),
                )
                .await
                .map_err(pe)?;
            }
            Action::Type(a) => {
                // keysym notify expects XKB keysyms — chars take the
                // unicode keysym form (0x01000000 | codepoint).
                for c in a.text.chars() {
                    let sym = 0x0100_0000i32 | c as i32;
                    p.notify_keyboard_keysym(s, sym, KeyState::Pressed, Default::default())
                        .await
                        .map_err(pe)?;
                    p.notify_keyboard_keysym(s, sym, KeyState::Released, Default::default())
                        .await
                        .map_err(pe)?;
                }
            }
            Action::Key(a) => {
                for m in &a.modifiers {
                    p.notify_keyboard_keycode(
                        s,
                        modifier_code(*m),
                        key_state(true),
                        NotifyKeyboardKeycodeOptions::default(),
                    )
                    .await
                    .map_err(pe)?;
                }
                let code = evdev_keycode(&a.key.to_lowercase())
                    .ok_or_else(|| Error::Unsupported(format!("key: {}", a.key)))?;
                p.notify_keyboard_keycode(
                    s,
                    code,
                    KeyState::Pressed,
                    NotifyKeyboardKeycodeOptions::default(),
                )
                .await
                .map_err(pe)?;
                p.notify_keyboard_keycode(
                    s,
                    code,
                    KeyState::Released,
                    NotifyKeyboardKeycodeOptions::default(),
                )
                .await
                .map_err(pe)?;
                for m in a.modifiers.iter().rev() {
                    p.notify_keyboard_keycode(
                        s,
                        modifier_code(*m),
                        key_state(false),
                        NotifyKeyboardKeycodeOptions::default(),
                    )
                    .await
                    .map_err(pe)?;
                }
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
}

/// GlobalShortcuts portal input-events leg — Chord events only (no raw input listening exists on Wayland) — KDE/GNOME expose it; absent portal
/// interface → leg absent.
pub struct PortalInputEvents {
    chords: Vec<super::super::rdev_events::Chord>,
}

impl PortalInputEvents {
    /// Construction is fallible only at proxy-creation time — lazily
    /// deferred to `listen()` so `detect()` stays sync.
    pub fn new() -> Result<Self> {
        Ok(Self {
            chords: vec![
                super::super::rdev_events::Chord {
                    id: 0,
                    trigger: "LOGO".into(), // placeholder — real binding set by portal
                    modifiers: vec![],
                    count: 1,
                    hold: false,
                },
                super::super::rdev_events::Chord {
                    id: 1,
                    trigger: "esc2".into(),
                    modifiers: vec![],
                    count: 2,
                    hold: false,
                },
                super::super::rdev_events::Chord {
                    id: 2,
                    trigger: "mic".into(), // portal shortcut id; binding is portal-side
                    modifiers: vec![],
                    count: 1,
                    hold: true,
                },
            ],
        })
    }
}

impl InputEvents for PortalInputEvents {
    fn listen(&self) -> Result<mpsc::Receiver<InputEvent>> {
        let (tx, rx) = mpsc::channel(64);
        // Releases only exist for hold chords (hold-to-speak-release
        // ADR) — pass the hold set so deactivated events for
        // non-hold shortcuts don't leak ChordRelease.
        let shortcuts: Vec<(u32, String, bool)> = self
            .chords
            .iter()
            .map(|c| (c.id, c.trigger.clone(), c.hold))
            .collect();
        // Own runtime on a dedicated thread — every caller reaches
        // listen() outside a Tokio context (probe, bar shell, session
        // thread); an ambient tokio::spawn would panic there.
        std::thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    tracing::warn!("portal hotkey runtime: {e}");
                    return;
                }
            };
            if let Err(e) = rt.block_on(portal_listen(shortcuts, tx)) {
                tracing::warn!("portal hotkey ended: {e}");
            }
        });
        Ok(rx)
    }
}

async fn portal_listen(
    shortcuts: Vec<(u32, String, bool)>,
    tx: mpsc::Sender<InputEvent>,
) -> Result<()> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use futures_util::StreamExt;

    let proxy = GlobalShortcuts::new()
        .await
        .map_err(|e| Error::Substrate(format!("global_shortcuts proxy: {e}")))?;
    let session = proxy
        .create_session(CreateSessionOptions::default())
        .await
        .map_err(|e| Error::Substrate(format!("gs session: {e}")))?;
    let news: Vec<NewShortcut> = shortcuts
        .iter()
        .map(|(id, name, _)| NewShortcut::new(id.to_string(), name.clone()))
        .collect();
    proxy
        .bind_shortcuts(&session, &news, None, Default::default())
        .await
        .map_err(|e| Error::Substrate(format!("bind_shortcuts: {e}")))?;
    let mut activated = proxy
        .receive_activated()
        .await
        .map_err(|e| Error::Substrate(format!("receive_activated: {e}")))?;
    // Hold-to-speak (hold-to-speak-release ADR): the deactivated
    // stream carries the release edge — absent implementations just
    // never send, degrading to today's toggle behavior.
    let mut deactivated = proxy
        .receive_deactivated()
        .await
        .map_err(|e| Error::Substrate(format!("receive_deactivated: {e}")))?;
    loop {
        tokio::select! {
            ev = activated.next() => match ev {
                Some(e) => {
                    if let Ok(id) = e.shortcut_id().parse::<u32>()
                        // Receiver dropped (session end / re-listen) —
                        // exit instead of leaking this thread + runtime.
                        && tx.send(InputEvent::Chord(id)).await.is_err()
                    {
                        break;
                    }
                }
                None => break,
            },
            ev = deactivated.next() => match ev {
                Some(e) => {
                    if let Ok(id) = e.shortcut_id().parse::<u32>()
                        && shortcuts.iter().any(|(cid, _, hold)| *cid == id && *hold)
                        && tx.send(InputEvent::ChordRelease(id)).await.is_err()
                    {
                        break;
                    }
                }
                None => break,
            },
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evdev_map_covers_common() {
        assert_eq!(evdev_keycode("enter"), Some(28));
        assert_eq!(evdev_keycode("a"), Some(30));
        assert_eq!(evdev_keycode("ctrl"), Some(29));
        assert_eq!(evdev_keycode("no_such_key"), None);
    }

    #[test]
    fn button_codes() {
        assert_eq!(button_code(0), 0x110);
        assert_eq!(button_code(2), 0x111);
    }
}
