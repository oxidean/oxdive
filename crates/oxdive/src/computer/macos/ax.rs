//! `xa11y`-backed accessibility leg (`macos-ax-leg` ADR). The unified
//! `xa11y::Provider` supplies the tree/resolve surface; the
//! `AXIsProcessTrusted` grant probe is a direct extern below
//! (`macos-permissions` ADR).

use async_trait::async_trait;
use oxdive_core::action::{AxSelector, Rect};
use oxdive_core::computer::{AxNode, AxTree};
use oxdive_core::{Error, Result};

use super::super::Ax;

/// Accessibility grant probe — direct `AXIsProcessTrusted` extern.
/// NOT `xa11y::create_provider().is_ok()`: xa11y-macos's ctor also
/// requires Screen Recording on macOS 26+ (conflating two grants),
/// and honors `XA11Y_ACCESSIBILITY_SOURCE` (an env override would
/// misreport this grant). This probes exactly Accessibility.
pub(crate) fn accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    // Carbon `Boolean` is `unsigned char`, not C99 `_Bool`.
    fn AXIsProcessTrusted() -> u8;
}

/// xa11y-backed AX leg. Construction requires Accessibility.
pub struct Xa11yAx {
    provider: std::sync::Arc<dyn xa11y::Provider>,
}

/// Node budget for `tree()` — caps a pathological app tree so observe
/// stays bounded (same contract as the AT-SPI leg's depth cap).
const TREE_BUDGET: usize = 400;

impl Xa11yAx {
    pub fn new() -> Result<Self> {
        let provider = xa11y::create_provider().map_err(|e| {
            Error::Unsupported(format!(
                "Accessibility not granted ({e}). {}",
                xa11y::accessibility_grant_instructions()
            ))
        })?;
        Ok(Self { provider })
    }
}

fn to_rect(b: xa11y::Rect) -> Rect {
    Rect {
        x: b.x,
        y: b.y,
        w: b.width,
        h: b.height,
    }
}

fn to_axnode(
    el: &xa11y::ElementData,
    provider: &dyn xa11y::Provider,
    depth: usize,
    budget: &mut usize,
) -> AxNode {
    let children = if depth >= 6 || *budget == 0 {
        Vec::new()
    } else {
        provider
            .get_children(Some(el))
            .unwrap_or_default()
            .iter()
            .take(32)
            .map(|c| {
                *budget = budget.saturating_sub(1);
                to_axnode(c, provider, depth + 1, budget)
            })
            .collect()
    };
    AxNode {
        role: el.role.to_snake_case().to_string(),
        name: el.name.clone(),
        bounds: el.bounds.map(to_rect),
        value: el.value.clone(),
        children,
    }
}

#[async_trait]
impl Ax for Xa11yAx {
    async fn resolve(&self, selector: &AxSelector) -> Result<Rect> {
        let provider = self.provider.clone();
        // Err(()) = name contains both quote kinds — the DSL has no
        // escape mechanism, so fail rather than emit a mis-parse.
        let sel_str = super::super::xa11y_select::to_selector_string(selector)
            .map_err(|_| Error::Unsupported("selector name contains both quote kinds".into()))?;
        let sel = xa11y::Selector::parse(&sel_str)
            .map_err(|e| Error::Unsupported(format!("bad selector: {e}")))?;
        let found = tokio::task::spawn_blocking(move || -> Result<Option<Rect>> {
            // find_elements needs an app root — search each app; first
            // match wins (root→parent path already disambiguates).
            let apps = provider
                .list_apps()
                .map_err(|e| Error::Substrate(format!("xa11y apps: {e}")))?;
            for app in &apps {
                let els = provider
                    .find_elements(app, &sel, Some(4), None)
                    .map_err(|e| Error::Substrate(format!("xa11y find: {e}")))?;
                // First match with bounds wins — a bounds-less top
                // hit shouldn't shadow a resolvable element below it.
                if let Some(b) = els.into_iter().find_map(|e| e.bounds) {
                    return Ok(Some(to_rect(b)));
                }
            }
            Ok(None)
        })
        .await
        .map_err(|e| Error::Substrate(format!("ax resolve join: {e}")))??;
        found.ok_or_else(|| Error::Substrate(format!("no ax element matching {selector:?}")))
    }

    async fn tree(&self) -> Result<AxTree> {
        let provider = self.provider.clone();
        tokio::task::spawn_blocking(move || {
            let mut budget = TREE_BUDGET;
            let apps = provider
                .list_apps()
                .map_err(|e| Error::Substrate(format!("xa11y apps: {e}")))?;
            let roots: Vec<AxNode> = apps
                .iter()
                .map(|a| {
                    budget = budget.saturating_sub(1);
                    to_axnode(a, provider.as_ref(), 0, &mut budget, true)
                })
                .collect();
            Ok(AxTree {
                root: AxNode {
                    role: "desktop".into(),
                    name: Some("macOS".into()),
                    bounds: None,
                    value: None,
                    children: roots,
                },
                focus_path: None, // focus tracking is a later refinement (parity)
            })
        })
        .await
        .map_err(|e| Error::Substrate(format!("ax tree join: {e}")))?
    }
}
