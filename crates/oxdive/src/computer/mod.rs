//! Desktop substrate backends — the [`oxdive_core::computer::Computer`]
//! implementations, cfg-gated per OS (`context/decisions/os-strategy.md`).
//!
//! Pre-shaped for promotion to an `oxdive-computer` crate if a second
//! consumer ever needs the substrate without the app.

// WI-0002: Linux backends — `x11` (xcap XCB + enigo XTest + atspi/xa11y)
// full support; `wayland` (wl-cast + ashpd portal) best-effort.
#[cfg(target_os = "linux")]
pub mod x11 {
    // WI-0002 lands the implementation.
}

/// Wayland backend — wlroots via `wl-cast`, GNOME/KDE via `ashpd` portals.
#[cfg(target_os = "linux")]
pub mod wayland {
    // WI-0002 lands the implementation.
}

// WI-0011: Windows backend — xcap DXGI/WGC + enigo SendInput + uiautomation.
#[cfg(windows)]
pub mod windows {
    // WI-0011 lands the implementation.
}

// WI-0014: macOS backend — ScreenCaptureKit + CGEvent + xa11y-macos.
#[cfg(target_os = "macos")]
pub mod macos {
    // WI-0014 lands the implementation.
}
