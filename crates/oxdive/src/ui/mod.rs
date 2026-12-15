//! GPUI surface — the floating bar (WI-0004) and annotation overlay
//! (WI-0003) live here. Kept behind this module boundary so the rest of
//! the app never sees a `gpui` type (see `decisions/language-and-ui.md`).

use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, QuitMode, Render, Styled,
    TaskExt, Window, WindowBounds, WindowOptions, div, px, rgb, size,
};
use gpui_platform::application;

struct OxDiveBar;

impl Render for OxDiveBar {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgb(0x0d1117))
            .text_color(rgb(0xffffff))
            .child("OxDive")
    }
}

/// Run the summon-bar placeholder — smoke-tests the GPUI window path.
/// The real bar lands in WI-0004.
pub fn run_bar_placeholder() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(640.0), px(64.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| OxDiveBar),
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
