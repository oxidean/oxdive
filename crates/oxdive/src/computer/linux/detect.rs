//! Session/compositor probing — pure over env vars for hermetic tests.

/// Display-session kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKind {
    /// X11 (incl. XWayland clients on a Wayland desktop — the *session*
    /// kind still governs which protocols exist).
    X11,
    /// Wayland.
    Wayland,
}

/// Wayland compositor family — drives leg selection (`wayland-legs` ADR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compositor {
    /// wlroots-based (Sway, Hyprland, dwl, ...).
    Wlroots,
    /// GNOME/Mutter.
    Gnome,
    /// KDE/KWin.
    Kde,
    /// Anything else / unknown.
    Other,
    /// Not a Wayland session.
    NotWayland,
}

/// What the session probe learned.
#[derive(Debug, Clone, Copy)]
pub struct SessionProbe {
    /// Session kind.
    pub kind: SessionKind,
    /// Compositor family (NotWayland on X11).
    pub compositor: Compositor,
    /// Whether a portal-capable session bus seems present
    /// (`DBUS_SESSION_BUS_ADDRESS` set). Portal legs still best-effort.
    pub has_session_bus: bool,
}

/// Probe the real environment.
pub fn probe() -> SessionProbe {
    probe_env(|k| std::env::var(k).ok())
}

/// Probe over an injected env getter — the pure, testable core.
pub fn probe_env(get: impl Fn(&str) -> Option<String>) -> SessionProbe {
    let kind = match get("XDG_SESSION_TYPE").as_deref() {
        Some("wayland") => SessionKind::Wayland,
        Some("x11") => SessionKind::X11,
        _ => {
            if get("WAYLAND_DISPLAY").is_some() {
                SessionKind::Wayland
            } else {
                SessionKind::X11 // safest default on Linux
            }
        }
    };
    let desktop = get("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let compositor = if kind == SessionKind::X11 {
        Compositor::NotWayland
    } else if desktop.contains("sway")
        || desktop.contains("hyprland")
        || desktop.contains("wlroots")
        || desktop.contains("labwc")
        || desktop.contains("dwl")
    {
        Compositor::Wlroots
    } else if desktop.contains("gnome") {
        Compositor::Gnome
    } else if desktop.contains("kde") || desktop.contains("plasma") {
        Compositor::Kde
    } else {
        Compositor::Other
    };
    SessionProbe {
        kind,
        compositor,
        has_session_bus: get("DBUS_SESSION_BUS_ADDRESS").is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn x11_session() {
        let p = probe_env(env(&[("XDG_SESSION_TYPE", "x11")]));
        assert_eq!(p.kind, SessionKind::X11);
        assert_eq!(p.compositor, Compositor::NotWayland);
    }

    #[test]
    fn wayland_gnome() {
        let p = probe_env(env(&[
            ("XDG_SESSION_TYPE", "wayland"),
            ("XDG_CURRENT_DESKTOP", "GNOME"),
            ("WAYLAND_DISPLAY", "wayland-0"),
        ]));
        assert_eq!(p.kind, SessionKind::Wayland);
        assert_eq!(p.compositor, Compositor::Gnome);
    }

    #[test]
    fn wayland_sway_is_wlroots() {
        let p = probe_env(env(&[
            ("XDG_SESSION_TYPE", "wayland"),
            ("XDG_CURRENT_DESKTOP", "sway"),
        ]));
        assert_eq!(p.compositor, Compositor::Wlroots);
    }

    #[test]
    fn wayland_fallback_on_display() {
        let p = probe_env(env(&[("WAYLAND_DISPLAY", "wayland-1")]));
        assert_eq!(p.kind, SessionKind::Wayland);
        assert_eq!(p.compositor, Compositor::Other);
    }

    #[test]
    fn empty_env_defaults_x11() {
        let p = probe_env(env(&[]));
        assert_eq!(p.kind, SessionKind::X11);
    }

    #[test]
    fn kde_variants() {
        for d in ["KDE", "plasma"] {
            let p = probe_env(env(&[
                ("XDG_SESSION_TYPE", "wayland"),
                ("XDG_CURRENT_DESKTOP", d),
            ]));
            assert_eq!(p.compositor, Compositor::Kde);
        }
    }
}
