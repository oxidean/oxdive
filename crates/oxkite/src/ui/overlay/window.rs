//! Overlay window strategy per ADR `overlay-window-topology` +
//! `context/research/gpui-overlay-mechanics.md`:
//! - Wayland → `WindowKind::LayerShell` (Layer::Overlay, all anchors,
//!   no keyboard) + `set_input_region(Some(&[]))` = click-through.
//! - X11 → `WindowKind::PopUp` (override_redirect: topmost, undecorated)
//!   + `Transparent` + XShape empty input region on the raw XID.
//!
//! One window per `DisplayInfo` (mixed-DPI correctness). The shared
//! `OverlayScene` entity is the single source of truth; each window
//! projects `scene.for_display(id)` into local coordinates.

use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Bounds, Entity, Task, Window, WindowBounds, WindowKind, WindowOptions, point,
    px, size,
};
use oxkite_core::Result;
use oxkite_core::computer::DisplayInfo;

#[cfg(target_os = "linux")]
use crate::computer::linux::detect::SessionKind;

use super::scene::OverlayScene;
use super::view::OverlayView;

/// Which native window strategy the overlay uses — decided by the same
/// session probe as the substrate legs (never re-sniffs env vars).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayBackend {
    /// zwlr_layer_shell overlay surface (Wayland).
    #[cfg(target_os = "linux")]
    LayerShell,
    /// override_redirect popup + XShape input-region (X11).
    #[cfg(target_os = "linux")]
    X11Popup,
    /// WS_EX_TOPMOST popup + exstyle click-through (Windows).
    #[cfg(windows)]
    WinPopup,
    /// Nonactivating NSPanel at NSPopUpWindowLevel + ignoresMouseEvents
    /// (macOS — `macos-clickthrough` ADR).
    #[cfg(target_os = "macos")]
    MacPopup,
}

/// Backend choice from the session probe. `None` → no overlay strategy
/// for this session (degrade path).
#[cfg(target_os = "linux")]
pub fn backend_for(kind: &SessionKind) -> Option<OverlayBackend> {
    match kind {
        SessionKind::Wayland => Some(OverlayBackend::LayerShell),
        SessionKind::X11 => Some(OverlayBackend::X11Popup),
    }
}

/// Live overlay surface: keeps the drainer/ticker tasks + window handles
/// alive. Dropping it cancels the tasks (gpui `Task` drop = cancel);
/// `close_windows` removes the windows (session-end teardown).
pub struct OverlaySurface {
    pub scene: Entity<OverlayScene>,
    /// Per-display window handles (filled by the collector task) —
    /// for session-end teardown.
    pub windows: std::sync::Arc<std::sync::Mutex<Vec<gpui::AnyWindowHandle>>>,
    _drainer: Task<()>,
    _ticker: Task<()>,
    _collector: Task<()>,
}

impl OverlaySurface {
    /// Close every overlay window (called on session end — the App
    /// keeps running, only the surface goes away).
    pub fn close_windows(&self, cx: &mut App) {
        for h in self.windows.lock().unwrap().drain(..) {
            let _ = h.update(cx, |_, w, _| w.remove_window());
        }
    }
}

/// Open one overlay window per display and start the op drainer +
/// TTL ticker. Must run inside `App::run` on the main thread. The
/// caller creates the channel pair (`GpuiOverlay::channel()` works on
/// any thread) so the session loop can hold the sender already.
pub fn open_overlay(
    cx: &mut App,
    displays: Vec<DisplayInfo>,
    backend: OverlayBackend,
    rx: async_channel::Receiver<super::scene::OverlayOp>,
) -> Result<OverlaySurface> {
    let scene = cx.new(|_| OverlayScene::new(displays.clone()));

    // Op drainer: channel → scene. Ordering = send order.
    let drainer_scene = scene.clone();
    let drainer = {
        let scene = drainer_scene;
        cx.spawn(async move |cx| {
            while let Ok(op) = rx.recv().await {
                scene.update(cx, |s, _| s.apply(op, Instant::now()));
            }
        })
    };

    // TTL ticker: sweep expired annotations every 250ms. Skip the
    // update (and its view notify) when nothing would expire.
    let ticker = {
        let scene = scene.clone();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let expired = cx.update(|cx| scene.read(cx).has_expirable(Instant::now()));
                if expired {
                    scene.update(cx, |s, _| s.sweep(Instant::now()));
                }
            }
        })
    };

    let windows = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut open_tasks = Vec::new();
    for d in &displays {
        let opts = window_options(d, backend);
        let scene_view = scene.clone();
        let d2 = *d;
        open_tasks.push(cx.open_window(opts, move |window, cx| {
            apply_click_through(window, backend);
            cx.new(|cx| OverlayView::new(scene_view.clone(), d2, cx))
        }));
    }
    // open_window hands back Task<WindowHandle> — a held collector
    // awaits them into `windows` (dropping the task would cancel it).
    let collector = {
        let windows = windows.clone();
        cx.spawn(async move |_cx| {
            for t in open_tasks {
                match t.await {
                    Ok(h) => windows.lock().unwrap().push(h.into()),
                    Err(e) => {
                        eprintln!("oxkite: overlay window failed to open: {e:?}");
                        tracing::warn!("overlay window open failed: {e:?}");
                    }
                }
            }
        })
    };
    Ok(OverlaySurface {
        scene,
        windows,
        _drainer: drainer,
        _ticker: ticker,
        _collector: collector,
    })
}

/// `WindowOptions` covering one display per backend.
fn window_options(d: &DisplayInfo, backend: OverlayBackend) -> WindowOptions {
    // xcap bounds are physical px; window bounds are logical px.
    let s = d.scale.max(0.01);
    let bounds = Bounds {
        origin: point(px(d.bounds.x as f32 / s), px(d.bounds.y as f32 / s)),
        size: size(px(d.bounds.w as f32 / s), px(d.bounds.h as f32 / s)),
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: None,
        app_id: Some("oxidean.oxkite.overlay".into()),
        kind: match backend {
            // `gpui_platform` is always built with its `wayland` feature
            // in this crate, so `LayerShell` exists unconditionally here.
            #[cfg(target_os = "linux")]
            OverlayBackend::LayerShell => {
                WindowKind::LayerShell(gpui::layer_shell::LayerShellOptions {
                    namespace: "oxkite-overlay".into(),
                    layer: gpui::layer_shell::Layer::Overlay,
                    anchor: gpui::layer_shell::Anchor::TOP
                        | gpui::layer_shell::Anchor::BOTTOM
                        | gpui::layer_shell::Anchor::LEFT
                        | gpui::layer_shell::Anchor::RIGHT,
                    exclusive_zone: None,
                    exclusive_edge: None,
                    margin: None,
                    keyboard_interactivity: gpui::layer_shell::KeyboardInteractivity::None,
                })
            }
            #[cfg(target_os = "linux")]
            OverlayBackend::X11Popup => WindowKind::PopUp,
            #[cfg(windows)]
            OverlayBackend::WinPopup => WindowKind::PopUp,
            #[cfg(target_os = "macos")]
            OverlayBackend::MacPopup => WindowKind::PopUp,
        },
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..Default::default()
    }
}

/// Make the whole surface ignore pointer input.
#[cfg(target_os = "linux")]
fn apply_click_through(window: &mut Window, backend: OverlayBackend) {
    match backend {
        OverlayBackend::LayerShell => {
            // Empty input region = full click-through (wayland impl
            // commits immediately).
            window.set_input_region(Some(&[]));
        }
        OverlayBackend::X11Popup => {
            // GPUI's X11 backend has no set_input_region — set an empty
            // ShapeInput region on the raw XID via our own connection.
            use raw_window_handle::HasWindowHandle;
            match window.window_handle().map(|h| h.as_raw()) {
                Ok(raw_window_handle::RawWindowHandle::Xcb(h)) => {
                    xshape_empty_input(h.window.get());
                }
                Ok(raw_window_handle::RawWindowHandle::Xlib(h)) => {
                    xshape_empty_input(h.window as u32);
                }
                _ => {
                    tracing::warn!("overlay: no raw X11 handle — window stays clickable");
                }
            }
        }
    }
}

#[cfg(windows)]
fn apply_click_through(window: &mut Window, _backend: OverlayBackend) {
    // Windows click-through: WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_NOACTIVATE
    // on the HWND — the PopUp kind already gives topmost+toolwindow
    // (`windows-clickthrough` ADR).
    use raw_window_handle::HasWindowHandle;
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(raw_window_handle::RawWindowHandle::Win32(h)) => {
            win32_click_through(h.hwnd.get() as *mut core::ffi::c_void);
        }
        _ => tracing::warn!("overlay: no raw Win32 handle — window stays clickable"),
    }
}

#[cfg(target_os = "macos")]
fn apply_click_through(window: &mut Window, _backend: OverlayBackend) {
    // `PlatformWindow::set_input_region` is a trait no-op on macOS —
    // the real mechanism is `-[NSWindow setIgnoresMouseEvents:]`.
    // `HasWindowHandle` yields the NSView; climb to its NSWindow —
    // typed objc2-app-kit calls per `macos-clickthrough` ADR.
    use objc2_app_kit::NSView;
    use raw_window_handle::HasWindowHandle;
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(raw_window_handle::RawWindowHandle::AppKit(h)) => {
            // SAFETY: the raw handle is a live NSView* owned by winit.
            let view: &NSView = unsafe { &*h.ns_view.as_ptr().cast::<NSView>() };
            match view.window() {
                Some(win) => win.setIgnoresMouseEvents(true),
                None => tracing::warn!("overlay: NSView has no window — stays clickable"),
            }
        }
        _ => tracing::warn!("overlay: no AppKit handle — window stays clickable"),
    }
}

/// WS_EX_TRANSPARENT + WS_EX_LAYERED + WS_EX_NOACTIVATE → every pointer
/// event falls through and the window never steals focus.
#[cfg(windows)]
fn win32_click_through(hwnd: *mut core::ffi::c_void) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TRANSPARENT,
    };
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new = ex | (WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize;
        if SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new) == 0 {
            tracing::warn!("overlay exstyle: SetWindowLongPtrW failed");
        }
    }
}

/// XShape `ShapeInput` := empty → every pointer event falls through.
#[cfg(target_os = "linux")]
fn xshape_empty_input(xid: u32) {
    use x11rb::connection::Connection;
    use x11rb::protocol::shape::{SK, SO, rectangles};
    use x11rb::protocol::xproto::ClipOrdering;
    match x11rb::connect(None) {
        Ok((conn, _screen)) => {
            let cookie = rectangles(
                &conn,
                SO::SET,
                SK::INPUT,
                ClipOrdering::UNSORTED,
                xid,
                0,
                0,
                &[],
            );
            if let Err(e) = cookie {
                tracing::warn!("overlay xshape: {e}");
            } else {
                let _ = conn.flush();
            }
        }
        Err(e) => tracing::warn!("overlay xshape connect: {e}"),
    }
}

#[cfg(test)]
mod tests {
    //! Display-requiring overlay tests — `#[ignore]` behind
    //! `OXKITE_TEST_DISPLAY` per the substrate-testing ADR. CI runs them
    //! under `dbus-run-session xvfb-run`; a bare `cargo test` skips.
    //!
    //! What these assert: the overlay app opens a window per display,
    //! the click-through call path runs (Wayland `set_input_region` /
    //! X11 XShape — a failure would log, not panic), and ops cross the
    //! bridge into the scene (asserted via the scene entity).
    //! Transparency itself can't be proven under xvfb — visual only.

    fn display_on() -> bool {
        std::env::var_os("OXKITE_TEST_DISPLAY").is_some()
    }

    /// GPUI's Linux app needs the real main thread — spawning
    /// `application()` on a `cargo test` thread crashes natively. The
    /// gate therefore runs `oxkite overlay-probe` as a SUBPROCESS: it
    /// opens the overlay on thread 0, feeds annotate/emphasis/indicator
    /// ops, asserts the scene got them, and exits 0.
    #[test]
    #[ignore = "needs a real display — OXKITE_TEST_DISPLAY=1"]
    fn overlay_probe_subprocess() {
        if !display_on() {
            return;
        }
        let exe = std::env::current_exe().unwrap();
        // current_exe is .../deps/oxkite-<hash> (test runner); the real
        // binary is target/debug/oxkite.
        let bin = exe
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("oxkite"))
            .filter(|p| p.exists())
            .unwrap_or(exe);
        let out = std::process::Command::new(bin)
            .arg("overlay-probe")
            .env("OXKITE_TEST_DISPLAY", "1")
            .output()
            .expect("spawn overlay-probe");
        assert!(
            out.status.success(),
            "overlay-probe failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
