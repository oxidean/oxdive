//! Pure-data overlay scene model — the bridge ADR's testable core.
//! GPUI entities project this; `GpuiOverlay` feeds it through the op
//! channel. No gpui types here — everything is plain f32 geometry.
//!
//! Coordinate space: all stored geometry is **global physical px**.
//! `Target::Point` may arrive display-relative (annotate ops aren't
//! rewritten by `resolve_action`) or global (`PointerEmphasis` is) — the
//! disambiguator is `display_id` + bounds containment: a `Point` with
//! `display_id != 0` is treated as display-relative, `display_id == 0`
//! as already-global (the resolver clears it). Ax selectors anchor on
//! `bounds_hint` center (already global); the owning display is found by
//! containment.

use std::time::{Duration, Instant};

use oxkite_core::action::{AnnotateArgs, AnnotateKind, Rect, Target};
use oxkite_core::computer::DisplayInfo;

/// Transient emphasis pulse duration (ADR overlay-bridge).
pub const EMPHASIS_MS: u64 = 800;

/// One annotation on one display.
#[derive(Debug, Clone)]
pub struct Annotation {
    pub kind: AnnotateKind,
    /// Geometry in **global** physical px. Arrow/Circle/Text use
    /// `points[0]` as anchor; Draw uses the full polyline.
    pub points: Vec<(f32, f32)>,
    pub text: Option<String>,
    pub created: Instant,
    pub ttl: Option<Duration>,
    /// Display the annotation belongs to (`DisplayInfo.id`).
    pub display_id: u32,
}

/// Transient agent-pointer emphasis (no persistence).
#[derive(Debug, Clone, PartialEq)]
pub struct Emphasis {
    pub at: (f32, f32),
    pub display_id: u32,
    pub started: Instant,
    pub ttl: Duration,
}

/// The "agent is acting here" indicator bound to the real pointer's
/// actuation target (ADR agent-cursor-indicator — no virtual cursor).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Indicator {
    pub at: (f32, f32),
    pub display_id: u32,
}

/// Ops crossing the async→GPUI bridge (ADR overlay-bridge).
#[derive(Debug, Clone)]
pub enum OverlayOp {
    Annotate(Box<AnnotateArgs>),
    Clear,
    Emphasize(Target),
    /// SessionLoop forwards actuation state for the pointer indicator;
    /// `Some(target)` anchors the indicator, `None` clears it.
    Indicator(Option<Target>),
}

/// The scene: owned per GPUI app, projected per display window.
#[derive(Debug, Default)]
pub struct OverlayScene {
    annotations: Vec<Annotation>,
    emphasis: Option<Emphasis>,
    indicator: Option<Indicator>,
    displays: Vec<DisplayInfo>,
}

impl OverlayScene {
    pub fn new(displays: Vec<DisplayInfo>) -> Self {
        Self {
            displays,
            ..Self::default()
        }
    }

    /// Apply one op. `at` is the reference instant for TTL bookkeeping —
    /// injected so tests stay deterministic.
    pub fn apply(&mut self, op: OverlayOp, at: Instant) {
        match op {
            OverlayOp::Annotate(args) => {
                self.add(*args, at);
            }
            OverlayOp::Clear => self.clear(),
            OverlayOp::Emphasize(target) => {
                if let Some((pt, display_id)) = self.anchor(&target) {
                    self.emphasis = Some(Emphasis {
                        at: pt,
                        display_id,
                        started: at,
                        ttl: Duration::from_millis(EMPHASIS_MS),
                    });
                }
            }
            OverlayOp::Indicator(target) => {
                self.indicator = target
                    .and_then(|t| self.anchor(&t))
                    .map(|(at, display_id)| Indicator { at, display_id });
            }
        }
    }

    /// Append an annotation. Unresolvable targets (Ax without
    /// `bounds_hint`) drop — the overlay has no ax leg; degrade, never
    /// panic.
    pub fn add(&mut self, args: AnnotateArgs, at: Instant) {
        let Some((anchor, display_id)) = self.anchor(&args.target) else {
            return;
        };
        let points = vec![anchor];
        self.annotations.push(Annotation {
            kind: args.kind,
            points,
            text: args.text,
            created: at,
            ttl: args.ttl_ms.map(Duration::from_millis),
            display_id,
        });
    }

    pub fn clear(&mut self) {
        self.annotations.clear();
    }

    /// Whether a `sweep` at `now` would drop anything — lets the ticker
    /// skip no-op updates (an `update` always notifies window views).
    pub fn has_expirable(&self, now: Instant) -> bool {
        self.annotations
            .iter()
            .any(|a| a.ttl.is_some_and(|t| now.duration_since(a.created) >= t))
            || self
                .emphasis
                .as_ref()
                .is_some_and(|e| now.duration_since(e.started) >= e.ttl)
    }

    /// Drop expired annotations and emphasis. Called per frame/tick.
    pub fn sweep(&mut self, now: Instant) {
        self.annotations
            .retain(|a| a.ttl.is_none_or(|ttl| now.duration_since(a.created) < ttl));
        if self
            .emphasis
            .as_ref()
            .is_some_and(|e| now.duration_since(e.started) >= e.ttl)
        {
            self.emphasis = None;
        }
    }

    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn emphasis(&self) -> Option<&Emphasis> {
        self.emphasis.as_ref()
    }

    pub fn indicator(&self) -> Option<&Indicator> {
        self.indicator.as_ref()
    }

    /// Annotations belonging to a display — the per-window projection.
    pub fn for_display(&self, display_id: u32) -> impl Iterator<Item = &Annotation> {
        self.annotations
            .iter()
            .filter(move |a| a.display_id == display_id)
    }

    /// Anchor point (global px) + owning display for a target.
    fn anchor(&self, target: &Target) -> Option<((f32, f32), u32)> {
        match target {
            Target::Point { display_id, x, y } => {
                if *display_id == 0 {
                    // Already global (resolver clears display_id).
                    let g = (*x as f32, *y as f32);
                    Some((g, self.display_of(g)))
                } else {
                    // Display-relative → global via the display's bounds.
                    let d = self.display(*display_id)?;
                    let g = (*x as f32 + d.bounds.x as f32, *y as f32 + d.bounds.y as f32);
                    Some((g, *display_id))
                }
            }
            Target::Ax(sel) => {
                let r = sel.bounds_hint?;
                let g = ((r.x + r.w as i32 / 2) as f32, (r.y + r.h as i32 / 2) as f32);
                Some((g, self.display_of(g)))
            }
        }
    }

    fn display(&self, id: u32) -> Option<&DisplayInfo> {
        self.displays.iter().find(|d| d.id == id)
    }

    /// Display containing a global point; falls back to primary, then
    /// first — never panics on an off-screen coord.
    fn display_of(&self, global: (f32, f32)) -> u32 {
        self.displays
            .iter()
            .find(|d| contains(&d.bounds, global))
            .or_else(|| self.displays.iter().find(|d| d.primary))
            .or_else(|| self.displays.first())
            .map(|d| d.id)
            .unwrap_or(0)
    }
}

fn contains(r: &Rect, p: (f32, f32)) -> bool {
    p.0 >= r.x as f32
        && p.0 < (r.x + r.w as i32) as f32
        && p.1 >= r.y as f32
        && p.1 < (r.y + r.h as i32) as f32
}

/// Global physical px → display-local window coordinates.
/// `monitor` bounds are global physical px (`DisplayInfo.bounds`),
/// `scale` is the window's `scale_factor`.
pub fn to_window_local(global: (f32, f32), monitor: &Rect, scale: f32) -> (f32, f32) {
    (
        (global.0 - monitor.x as f32) / scale,
        (global.1 - monitor.y as f32) / scale,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxkite_core::action::AxSelector;

    /// Inverse of `to_window_local` — test-only roundtrip helper.
    fn to_global(local: (f32, f32), monitor: &Rect, scale: f32) -> (f32, f32) {
        (
            local.0 * scale + monitor.x as f32,
            local.1 * scale + monitor.y as f32,
        )
    }

    fn t() -> Instant {
        Instant::now()
    }

    fn displays() -> Vec<DisplayInfo> {
        vec![
            DisplayInfo {
                id: 0,
                bounds: Rect {
                    x: 0,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                scale: 1.0,
                primary: true,
            },
            DisplayInfo {
                id: 1,
                bounds: Rect {
                    x: 1920,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                scale: 2.0,
                primary: false,
            },
        ]
    }

    fn scene() -> OverlayScene {
        OverlayScene::new(displays())
    }

    fn annotate(kind: AnnotateKind, target: Target) -> AnnotateArgs {
        AnnotateArgs {
            kind,
            target,
            ttl_ms: None,
            text: None,
        }
    }

    #[test]
    fn add_and_clear() {
        let mut s = scene();
        s.apply(
            OverlayOp::Annotate(Box::new(annotate(
                AnnotateKind::Circle,
                Target::Point {
                    display_id: 0,
                    x: 10,
                    y: 20,
                },
            ))),
            t(),
        );
        assert_eq!(s.annotations().len(), 1);
        assert_eq!(s.annotations()[0].points[0], (10.0, 20.0));
        assert_eq!(s.annotations()[0].display_id, 0);
        s.apply(OverlayOp::Clear, t());
        assert!(s.annotations().is_empty());
    }

    #[test]
    fn display_relative_point_becomes_global() {
        let mut s = scene();
        // Point relative to display 1 (origin 1920,0) → global.
        s.apply(
            OverlayOp::Annotate(Box::new(annotate(
                AnnotateKind::Pointer,
                Target::Point {
                    display_id: 1,
                    x: 100,
                    y: 50,
                },
            ))),
            t(),
        );
        assert_eq!(s.annotations()[0].points[0], (2020.0, 50.0));
        assert_eq!(s.annotations()[0].display_id, 1);
    }

    #[test]
    fn global_point_finds_owning_display() {
        let mut s = scene();
        s.apply(
            OverlayOp::Annotate(Box::new(annotate(
                AnnotateKind::Circle,
                Target::Point {
                    display_id: 0,
                    x: 2500,
                    y: 100,
                },
            ))),
            t(),
        );
        assert_eq!(s.annotations()[0].display_id, 1, "x=2500 is on display 1");
    }

    #[test]
    fn ttl_expires_on_sweep() {
        let mut s = scene();
        let start = t();
        let mut a = annotate(
            AnnotateKind::Pointer,
            Target::Point {
                display_id: 0,
                x: 5,
                y: 5,
            },
        );
        a.ttl_ms = Some(500);
        s.add(a, start);
        s.sweep(start + Duration::from_millis(400));
        assert_eq!(s.annotations().len(), 1);
        s.sweep(start + Duration::from_millis(600));
        assert!(s.annotations().is_empty());
    }

    #[test]
    fn no_ttl_persists_until_clear() {
        let mut s = scene();
        s.add(
            annotate(
                AnnotateKind::Text,
                Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 1,
                },
            ),
            t(),
        );
        s.sweep(t() + Duration::from_secs(3600));
        assert_eq!(s.annotations().len(), 1);
    }

    #[test]
    fn emphasize_is_transient() {
        let mut s = scene();
        let start = t();
        s.apply(
            OverlayOp::Emphasize(Target::Point {
                display_id: 0,
                x: 7,
                y: 7,
            }),
            start,
        );
        assert!(s.emphasis().is_some());
        assert!(s.annotations().is_empty(), "emphasis must not persist");
        s.sweep(start + Duration::from_millis(EMPHASIS_MS + 50));
        assert!(s.emphasis().is_none());
    }

    #[test]
    fn emphasize_drops_on_unresolvable_target() {
        let mut s = scene();
        s.apply(
            OverlayOp::Emphasize(Target::Ax(AxSelector {
                role: "button".into(),
                name: None,
                path: None,
                bounds_hint: None,
            })),
            t(),
        );
        assert!(s.emphasis().is_none());
    }

    #[test]
    fn indicator_toggles_and_finds_display() {
        let mut s = scene();
        s.apply(
            OverlayOp::Indicator(Some(Target::Point {
                display_id: 0,
                x: 2500,
                y: 100,
            })),
            t(),
        );
        let ind = s.indicator().unwrap();
        assert_eq!(ind.at, (2500.0, 100.0));
        assert_eq!(ind.display_id, 1);
        s.apply(OverlayOp::Indicator(None), t());
        assert!(s.indicator().is_none());
    }

    #[test]
    fn ax_target_anchors_on_bounds_center() {
        let mut s = scene();
        s.add(
            annotate(
                AnnotateKind::Circle,
                Target::Ax(AxSelector {
                    role: "button".into(),
                    name: None,
                    path: None,
                    bounds_hint: Some(Rect {
                        x: 2000,
                        y: 50,
                        w: 40,
                        h: 20,
                    }),
                }),
            ),
            t(),
        );
        assert_eq!(s.annotations()[0].points[0], (2020.0, 60.0));
        assert_eq!(s.annotations()[0].display_id, 1);
    }

    #[test]
    fn ax_without_bounds_hint_drops() {
        let mut s = scene();
        s.add(
            annotate(
                AnnotateKind::Circle,
                Target::Ax(AxSelector {
                    role: "button".into(),
                    name: None,
                    path: None,
                    bounds_hint: None,
                }),
            ),
            t(),
        );
        assert!(s.annotations().is_empty());
    }

    #[test]
    fn for_display_filters() {
        let mut s = scene();
        s.add(
            annotate(
                AnnotateKind::Circle,
                Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 1,
                },
            ),
            t(),
        );
        s.add(
            annotate(
                AnnotateKind::Circle,
                Target::Point {
                    display_id: 0,
                    x: 2500,
                    y: 500,
                },
            ),
            t(),
        );
        assert_eq!(s.for_display(0).count(), 1);
        assert_eq!(s.for_display(1).count(), 1);
        assert_eq!(s.for_display(2).count(), 0);
    }

    #[test]
    fn translate_global_to_window_local() {
        let m = Rect {
            x: 1920,
            y: 0,
            w: 1920,
            h: 1080,
        };
        assert_eq!(to_window_local((2020.0, 100.0), &m, 2.0), (50.0, 50.0));
        let m0 = Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        };
        assert_eq!(to_window_local((100.0, 50.0), &m0, 1.0), (100.0, 50.0));
        let l = to_window_local((2000.0, 500.0), &m, 1.5);
        let g = to_global(l, &m, 1.5);
        assert!((g.0 - 2000.0).abs() < 0.01 && (g.1 - 500.0).abs() < 0.01);
        assert_eq!(to_window_local((150.0, 75.0), &m0, 1.5), (100.0, 50.0));
    }

    #[test]
    fn op_order_via_apply() {
        let mut s = scene();
        s.apply(
            OverlayOp::Annotate(Box::new(annotate(
                AnnotateKind::Text,
                Target::Point {
                    display_id: 0,
                    x: 0,
                    y: 0,
                },
            ))),
            t(),
        );
        s.apply(
            OverlayOp::Emphasize(Target::Point {
                display_id: 0,
                x: 9,
                y: 9,
            }),
            t(),
        );
        s.apply(OverlayOp::Clear, t());
        assert!(s.annotations().is_empty());
        assert!(
            s.emphasis().is_some(),
            "Clear clears annotations, not emphasis"
        );
    }
}
