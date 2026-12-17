//! Per-display overlay view — projects `OverlayScene` into window-local
//! coordinates and paints the four `AnnotateKind` shapes, text labels,
//! emphasis pulse and the agent indicator.

use gpui::{
    Context, Entity, IntoElement, ParentElement, PathBuilder, Pixels, Render, Styled, Subscription,
    Window, canvas, div, point, px, rgb,
};
use oxkite_core::action::AnnotateKind;
use oxkite_core::computer::DisplayInfo;

use super::scene::{OverlayScene, to_window_local};

const ANNOTATION: u32 = 0xff7b4a; // oxide — annotations
const EMPHASIS: u32 = 0x2dd4bf; // teal — pointer emphasis pulse
const INDICATOR: u32 = 0xf85149; // oxide-red — agent-active indicator
const TEXT_FG: u32 = 0xf0f3f6;
const TEXT_BG: u32 = 0x1b1d21cc;

/// Ring radius (logical px) around an anchor for circle/emphasis marks.
const RING_R: f32 = 22.0;
/// Stroke width (logical px).
const STROKE: f32 = 3.0;

/// One window's view of the shared scene.
pub struct OverlayView {
    scene: Entity<OverlayScene>,
    display: DisplayInfo,
    _sub: Subscription,
}

impl OverlayView {
    pub fn new(scene: Entity<OverlayScene>, display: DisplayInfo, cx: &mut Context<Self>) -> Self {
        let sub = cx.observe(&scene, |_this, _scene, cx| cx.notify());
        Self {
            scene,
            display,
            _sub: sub,
        }
    }

    fn local(&self, g: (f32, f32), scale: f32) -> (f32, f32) {
        to_window_local(g, &self.display.bounds, scale)
    }
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        let display_id = self.display.id;
        let scene = self.scene.read(cx);

        // Collect shapes for this display, translated to window-local px.
        let mut paths: Vec<(AnnotateKind, Vec<(f32, f32)>)> = vec![];
        for a in scene.for_display(display_id) {
            paths.push((
                a.kind,
                a.points.iter().map(|p| self.local(*p, scale)).collect(),
            ));
        }
        let emphasis = scene
            .emphasis()
            .filter(|e| e.display_id == display_id)
            .map(|e| self.local(e.at, scale));
        let indicator = scene
            .indicator()
            .filter(|i| i.display_id == display_id)
            .map(|i| self.local(i.at, scale));

        // Text labels are real elements (font shaping); shapes are paths.
        let mut labels: Vec<(f32, f32, String)> = vec![];
        for a in scene.for_display(display_id) {
            if let Some(t) = &a.text {
                let p = self.local(a.points[0], scale);
                labels.push((p.0 + RING_R, p.1 - RING_R - 8.0, t.clone()));
            }
        }

        let mut root = div().size_full();
        for (kind, pts) in paths {
            let (first, pts) = match pts.split_first() {
                Some(v) => v,
                None => continue,
            };
            let (x, y) = *first;
            let pts = pts.to_vec();
            root = root.child(
                canvas(
                    move |_, _, _| (),
                    move |bounds, _, window, _| {
                        paint_shape(kind, x, y, &pts, bounds, window);
                    },
                )
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full(),
            );
        }
        if let Some((x, y)) = emphasis {
            root = root.child(
                canvas(
                    move |_, _, _| (),
                    move |_, _, window, _| {
                        ring(x, y, RING_R + 8.0, EMPHASIS, window);
                    },
                )
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full(),
            );
        }
        if let Some((x, y)) = indicator {
            root = root.child(
                canvas(
                    move |_, _, _| (),
                    move |_, _, window, _| {
                        ring(x, y, RING_R, INDICATOR, window);
                        dot(x, y, window);
                    },
                )
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full(),
            );
        }
        for (x, y, t) in labels {
            root = root.child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .px_2()
                    .py_1()
                    .bg(rgb(TEXT_BG))
                    .rounded(px(4.0))
                    .text_color(rgb(TEXT_FG))
                    .text_sm()
                    .child(t),
            );
        }
        root
    }
}

fn paint_shape(
    kind: AnnotateKind,
    x: f32,
    y: f32,
    pts: &[(f32, f32)],
    _bounds: gpui::Bounds<Pixels>,
    window: &mut Window,
) {
    match kind {
        AnnotateKind::Pointer => {
            // Arrow from up-left to the anchor + small head.
            let (ox, oy) = (x - 56.0, y - 56.0);
            let mut b = PathBuilder::stroke(px(STROKE));
            b.move_to(point(px(ox), px(oy)));
            b.line_to(point(px(x), px(y)));
            // Arrowhead: two short segments back at 45°.
            let (ux, uy) = ((ox - x) * 0.28 + x, (oy - y) * 0.28 + y);
            b.move_to(point(px(x), px(y)));
            b.line_to(point(px(ux - 4.0), px(y)));
            b.move_to(point(px(x), px(y)));
            b.line_to(point(px(x), px(uy - 4.0)));
            if let Ok(p) = b.build() {
                window.paint_path(p, rgb(ANNOTATION));
            }
        }
        AnnotateKind::Circle => ring(x, y, RING_R, ANNOTATION, window),
        AnnotateKind::Draw => {
            if pts.len() >= 2 {
                let mut b = PathBuilder::stroke(px(STROKE));
                b.move_to(point(px(pts[0].0), px(pts[0].1)));
                for p in &pts[1..] {
                    b.line_to(point(px(p.0), px(p.1)));
                }
                if let Ok(p) = b.build() {
                    window.paint_path(p, rgb(ANNOTATION));
                }
            } else {
                // `AnnotateArgs` carries no waypoints — degrade to the
                // caret so `draw` marks stay visible, never no-ops.
                caret(x, y, window);
            }
        }
        // The label div carries the text; a small caret marks the anchor.
        AnnotateKind::Text => caret(x, y, window),
    }
}

/// Small cross mark at an anchor.
fn caret(x: f32, y: f32, window: &mut Window) {
    let mut b = PathBuilder::stroke(px(STROKE - 0.5));
    b.move_to(point(px(x - 5.0), px(y)));
    b.line_to(point(px(x + 5.0), px(y)));
    b.move_to(point(px(x), px(y - 5.0)));
    b.line_to(point(px(x), px(y + 5.0)));
    if let Ok(p) = b.build() {
        window.paint_path(p, rgb(ANNOTATION));
    }
}

/// Stroke a circle of `r` logical px at window-local (x, y).
fn ring(x: f32, y: f32, r: f32, color: u32, window: &mut Window) {
    let mut b = PathBuilder::stroke(px(STROKE));
    const N: usize = 48;
    for i in 0..=N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        let p = point(px(x + r * a.cos()), px(y + r * a.sin()));
        if i == 0 {
            b.move_to(p);
        } else {
            b.line_to(p);
        }
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, rgb(color));
    }
}

/// Filled dot at the indicator anchor.
fn dot(x: f32, y: f32, window: &mut Window) {
    let mut b = PathBuilder::fill();
    const N: usize = 24;
    for i in 0..=N {
        let a = i as f32 / N as f32 * std::f32::consts::TAU;
        let p = point(px(x + 5.0 * a.cos()), px(y + 5.0 * a.sin()));
        if i == 0 {
            b.move_to(p);
        } else {
            b.line_to(p);
        }
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, rgb(INDICATOR));
    }
}
