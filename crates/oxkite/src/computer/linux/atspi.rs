//! AT-SPI2 accessibility leg (`ax-resolution` ADR): tree walk for
//! `AxSelector`, `GetExtents` → screen-absolute bounds, snapshot into
//! `AxTree`. Lazy bus connection; per-call timeouts + an app blacklist
//! guard against hanging apps (lessons cribbed from `nimbusxr/axx`).

use std::collections::HashSet;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use oxkite_core::action::{AxSelector, Rect};
use oxkite_core::computer::{AxNode, AxTree};
use oxkite_core::{Error, Result};
use tokio::sync::Mutex;

/// Per-call timeout on AT-SPI IPC — misbehaving apps hang otherwise.
const IPC_TIMEOUT: Duration = Duration::from_millis(1500);
/// Max tree-walk depth — guards against pathological trees.
const MAX_DEPTH: usize = 32;
/// Max nodes per snapshot — caps token-blowing trees.
const MAX_NODES: usize = 512;

/// The AT-SPI leg. Connection is lazy — `new()` never fails; first use
/// connects (or reports the bus absent).
pub struct AtspiAx {
    conn: Mutex<Option<atspi::AccessibilityConnection>>,
    /// Apps that timed out this session — skipped on later walks.
    blacklist: StdMutex<HashSet<String>>,
}

impl AtspiAx {
    /// Always constructs — the bus may not exist yet.
    pub fn new() -> Self {
        Self {
            conn: Mutex::new(None),
            blacklist: StdMutex::new(HashSet::new()),
        }
    }

    async fn connection(&self) -> Result<atspi::AccessibilityConnection> {
        let mut guard = self.conn.lock().await;
        if let Some(c) = guard.as_ref() {
            return Ok(c.clone());
        }
        let c = tokio::time::timeout(IPC_TIMEOUT, atspi::AccessibilityConnection::new())
            .await
            .map_err(|_| Error::Substrate("atspi connect timed out".into()))?
            .map_err(|e| Error::Substrate(format!("atspi connect: {e}")))?;
        *guard = Some(c.clone());
        Ok(c)
    }
}

#[async_trait::async_trait]
impl super::super::Ax for AtspiAx {
    async fn resolve(&self, sel: &AxSelector) -> Result<Rect> {
        let tree = self.tree().await?;
        super::super::resolve::find_in_tree(&tree.root, sel)
            .ok_or_else(|| Error::Substrate(format!("no accessible matched selector {sel:?}")))
    }

    async fn tree(&self) -> Result<AxTree> {
        let conn = self.connection().await?;
        let root = conn
            .root_accessible_on_registry()
            .await
            .map_err(|e| Error::Substrate(format!("atspi registry root: {e}")))?;
        let mut budget = MAX_NODES;
        let root_node = self.walk(&conn, &root, 0, &mut budget).await?;
        let focus_path = self.focus_path(&conn, &root).await;
        Ok(AxTree {
            root: root_node,
            focus_path,
        })
    }

    /// The app whose subtree holds focus — its accessible `name`,
    /// lowercased (`focused-app-identity-form` ADR).
    async fn focused_app(&self) -> Option<String> {
        let conn = self.connection().await.ok()?;
        let root = conn.root_accessible_on_registry().await.ok()?;
        let (app, _hit) = self.focused_app_hit(&conn, &root).await?;
        tokio::time::timeout(IPC_TIMEOUT, app.name())
            .await
            .ok()?
            .ok()
            .filter(|n| !n.is_empty())
            .map(|n| n.to_lowercase())
    }
}

/// Recursively build an `AxNode` from an `AccessibleProxy`.
///
/// `depth == 1` children are applications — the blacklist applies there:
/// an app whose `get_children` timed out is skipped on later walks.
impl AtspiAx {
    async fn walk(
        &self,
        conn: &atspi::AccessibilityConnection,
        proxy: &atspi::proxy::accessible::AccessibleProxy<'_>,
        depth: usize,
        budget: &mut usize,
    ) -> Result<AxNode> {
        use atspi::proxy::accessible::ObjectRefExt;
        if depth > MAX_DEPTH || *budget == 0 {
            return Ok(AxNode {
                role: "truncated".into(),
                name: None,
                bounds: None,
                value: None,
                children: vec![],
            });
        }
        *budget -= 1;

        let role = tokio::time::timeout(IPC_TIMEOUT, proxy.get_role_name())
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or_else(|| "unknown".into());
        let name = tokio::time::timeout(IPC_TIMEOUT, proxy.name())
            .await
            .ok()
            .and_then(|r| r.ok())
            .filter(|n| !n.is_empty());
        let description = tokio::time::timeout(IPC_TIMEOUT, proxy.description())
            .await
            .ok()
            .and_then(|r| r.ok())
            .filter(|d| !d.is_empty());
        let bounds = component_extents(conn, proxy).await;

        let child_refs = match tokio::time::timeout(IPC_TIMEOUT, proxy.get_children()).await {
            Ok(Ok(refs)) => refs,
            Ok(Err(_)) | Err(_) => {
                // Timeout/IPC error at the app level → blacklist the app so
                // later walks don't stall on it again (axx lesson).
                if depth == 1 {
                    let key = proxy.inner().destination().to_string();
                    self.blacklist.lock().unwrap().insert(key.clone());
                    tracing::warn!("atspi: blacklisting unresponsive app {key}");
                }
                Vec::new()
            }
        };
        let mut children = Vec::with_capacity(child_refs.len());
        for r in child_refs {
            if *budget == 0 {
                break;
            }
            match r.clone().into_accessible_proxy(conn.connection()).await {
                Ok(child) => {
                    if depth == 0 {
                        // App-level node — skip blacklisted apps.
                        let key = child.inner().destination().to_string();
                        if self.blacklist.lock().unwrap().contains(&key) {
                            continue;
                        }
                    }
                    if let Ok(n) = Box::pin(self.walk(conn, &child, depth + 1, budget)).await {
                        children.push(n);
                    }
                }
                Err(e) => {
                    tracing::trace!("skip inaccessible child: {e}");
                }
            }
        }
        let value = if value_likely(&role) {
            node_value(proxy).await
        } else {
            None
        };
        Ok(AxNode {
            role,
            name: name.or(description),
            bounds,
            value,
            children,
        })
    }
}

/// Roles worth a Value-interface probe (`atspivalue-role-gate` ADR).
/// AT-SPI role names arrive hyphen- or space-separated depending on
/// the bridge — normalize before matching. Pure; test seam.
fn value_likely(role: &str) -> bool {
    matches!(
        role.to_ascii_lowercase().replace('-', " ").as_str(),
        "slider"
            | "progress bar"
            | "spin button"
            | "scroll bar"
            | "level bar"
            | "entry"
            | "password text"
            | "combo box"
            | "rating"
    )
}

/// Query org.a11y.atspi.Value for one node. Interface-membership-gated
/// (`atspivalue-ipc-gating` ADR): `proxies().value()` errs without IPC
/// on non-Value objects. Every read is IPC-bounded and independently
/// degrading; total failure yields `None` — never fails `walk`.
async fn node_value(proxy: &atspi::proxy::accessible::AccessibleProxy<'_>) -> Option<String> {
    use atspi::proxy::proxy_ext::ProxyExt;
    let vp = tokio::time::timeout(IPC_TIMEOUT, async { proxy.proxies().await?.value().await })
        .await
        .ok()?
        .ok()?;
    let text = tokio::time::timeout(IPC_TIMEOUT, vp.text())
        .await
        .ok()
        .and_then(|r| r.ok())
        .filter(|t| !t.is_empty());
    let cur = tokio::time::timeout(IPC_TIMEOUT, vp.current_value())
        .await
        .ok()
        .and_then(|r| r.ok());
    let min = tokio::time::timeout(IPC_TIMEOUT, vp.minimum_value())
        .await
        .ok()
        .and_then(|r| r.ok());
    let max = tokio::time::timeout(IPC_TIMEOUT, vp.maximum_value())
        .await
        .ok()
        .and_then(|r| r.ok());
    format_value(text, cur, min, max)
}

/// Flatten Value fields into the `AxNode.value` string
/// (`atspivalue-encoding` ADR): human text wins, else
/// `"cur [min-max]"`, else bare current. Pure; test seam.
fn format_value(
    text: Option<String>,
    cur: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
) -> Option<String> {
    if let Some(t) = text.filter(|t| !t.is_empty()) {
        return Some(t);
    }
    let cur = cur.filter(|v| v.is_finite())?;
    Some(
        match (min.filter(|v| v.is_finite()), max.filter(|v| v.is_finite())) {
            (Some(min), Some(max)) => {
                format!("{} [{}-{}]", trim_f(cur), trim_f(min), trim_f(max))
            }
            _ => trim_f(cur),
        },
    )
}

fn trim_f(v: f64) -> String {
    if v.fract() == 0.0 {
        // -0.0 renders "0" — no meaningful negative zero here.
        format!("{:.0}", v + 0.0)
    } else {
        v.to_string()
    }
}

/// Two-tier bounded focus query (`atspi-focus-strategy` ADR): per-app
/// `get_state` scan finds a `State::Active` carrier to try first, then
/// a `Collection::GetMatches` for `State::Focused` locates the element —
/// the app that yields a match IS the focused app (tools vary on where
/// `Active` lands, `Focused` is unambiguous). `None` when
/// undeterminable; per-call timeouts keep the whole query ≈ n_apps+2
/// IPC calls.
impl AtspiAx {
    async fn focus_path(
        &self,
        conn: &atspi::AccessibilityConnection,
        root: &atspi::proxy::accessible::AccessibleProxy<'_>,
    ) -> Option<Vec<String>> {
        let (_app, hit) = self.focused_app_hit(conn, root).await?;
        parent_role_path(conn, &hit, root).await
    }

    /// The focus query's shared locator (`focused-app-contract` ADR):
    /// the winning app proxy + its focused descendant. `focus_path`
    /// walks the hit's chain; `focused_app` reads the app's name —
    /// one bounded query serves both.
    async fn focused_app_hit<'a>(
        &self,
        conn: &'a atspi::AccessibilityConnection,
        root: &atspi::proxy::accessible::AccessibleProxy<'_>,
    ) -> Option<(
        atspi::proxy::accessible::AccessibleProxy<'a>,
        atspi::ObjectRefOwned,
    )> {
        use atspi::proxy::accessible::ObjectRefExt;
        let child_refs = tokio::time::timeout(IPC_TIMEOUT, root.get_children())
            .await
            .ok()?
            .ok()?;
        let mut apps = Vec::new();
        for r in child_refs {
            let Ok(p) = r.clone().into_accessible_proxy(conn.connection()).await else {
                continue;
            };
            let key = p.inner().destination().to_string();
            if self.blacklist.lock().unwrap().contains(&key) {
                continue;
            }
            apps.push(p);
        }
        // Tier (a): an app reporting State::Active is tried first.
        let mut order: Vec<usize> = (0..apps.len()).collect();
        for (i, p) in apps.iter().enumerate() {
            if matches!(
                tokio::time::timeout(IPC_TIMEOUT, p.get_state()).await,
                Ok(Ok(s)) if is_active(&s)
            ) {
                let v = order.remove(i);
                order.insert(0, v);
                break;
            }
        }
        self.focused_app_hit_ordered(conn, apps, order).await
    }

    /// Tier (b) over a pre-ordered app list — first app with a
    /// `State::Focused` descendant wins.
    async fn focused_app_hit_ordered<'a>(
        &self,
        conn: &atspi::AccessibilityConnection,
        apps: Vec<atspi::proxy::accessible::AccessibleProxy<'a>>,
        order: Vec<usize>,
    ) -> Option<(
        atspi::proxy::accessible::AccessibleProxy<'a>,
        atspi::ObjectRefOwned,
    )> {
        let rule = atspi::ObjectMatchRule::builder()
            .states([atspi::State::Focused], atspi::MatchType::All)
            .build();
        for i in order {
            let app = apps[i].clone();
            let Some(hit) = focused_descendant(conn, &app, &rule).await else {
                continue;
            };
            return Some((app, hit));
        }
        None
    }
}

/// `State::Active` marks the focused app/window.
fn is_active(states: &atspi::StateSet) -> bool {
    states.contains(atspi::State::Active)
}

/// First `State::Focused` descendant of `app` via the Collection iface
/// (implemented on the app accessible at the same address).
async fn focused_descendant(
    conn: &atspi::AccessibilityConnection,
    app: &atspi::proxy::accessible::AccessibleProxy<'_>,
    rule: &atspi::ObjectMatchRule,
) -> Option<atspi::ObjectRefOwned> {
    let collection = atspi::proxy::collection::CollectionProxy::builder(conn.connection())
        .destination(app.inner().destination().to_string())
        .ok()?
        .path(app.inner().path().to_string())
        .ok()?
        .build()
        .await
        .ok()?;
    let hits = tokio::time::timeout(
        IPC_TIMEOUT,
        collection.get_matches(rule.clone(), atspi::SortOrder::Canonical, 1, false),
    )
    .await
    .ok()?
    .ok()?;
    hits.into_iter().next()
}

/// Parent-walk `hit` up to (excluding) the registry root, collecting
/// lowercased roles → root→leaf order. `None` when the chain breaks.
/// The registry root's own role is excluded — it is the tree root, not
/// a path segment (`focus-path-encoding` ADR).
async fn parent_role_path(
    conn: &atspi::AccessibilityConnection,
    hit: &atspi::ObjectRefOwned,
    root: &atspi::proxy::accessible::AccessibleProxy<'_>,
) -> Option<Vec<String>> {
    use atspi::proxy::accessible::ObjectRefExt;
    let root_path = root.inner().path().to_string();
    let root_dest = root.inner().destination().to_string();
    let mut roles = Vec::new();
    let mut cur = hit.clone();
    // Depth cap: a parent cycle or pathological chain must not loop
    // forever — each iteration is a live IPC call that can succeed.
    for _ in 0..MAX_DEPTH {
        let p = cur
            .clone()
            .into_accessible_proxy(conn.connection())
            .await
            .ok()?;
        // Destination+path — paths alone can collide across bus names.
        if p.inner().path().to_string() == root_path
            && p.inner().destination().to_string() == root_dest
        {
            break;
        }
        let role = tokio::time::timeout(IPC_TIMEOUT, p.get_role_name())
            .await
            .ok()?
            .ok()
            .unwrap_or_else(|| "unknown".into());
        roles.push(role);
        cur = tokio::time::timeout(IPC_TIMEOUT, p.parent())
            .await
            .ok()?
            .ok()?;
    }
    if roles.is_empty() {
        return None;
    }
    Some(super::super::roles_to_path(roles))
}

/// `GetExtents` in screen coords → canonical `Rect`.
async fn component_extents(
    conn: &atspi::AccessibilityConnection,
    proxy: &atspi::proxy::accessible::AccessibleProxy<'_>,
) -> Option<Rect> {
    use atspi::CoordType;
    use atspi::proxy::component::ComponentProxy;
    // Same remote object, Component interface — rebuild a proxy at the
    // accessible's destination+path.
    let component = ComponentProxy::builder(conn.connection())
        .destination(proxy.inner().destination().to_string())
        .ok()?
        .path(proxy.inner().path().to_string())
        .ok()?
        .build()
        .await
        .ok()?;
    let (x, y, w, h) = tokio::time::timeout(IPC_TIMEOUT, component.get_extents(CoordType::Screen))
        .await
        .ok()
        .and_then(|r| r.ok())?;
    Some(Rect {
        x,
        y,
        w: w.max(0) as u32,
        h: h.max(0) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leg_constructs_without_bus() {
        // detect() must not fail when no a11y bus exists.
        let _ = AtspiAx::new();
    }

    #[test]
    fn is_active_detects_state() {
        let s = atspi::StateSet::new(atspi::State::Active | atspi::State::Focusable);
        assert!(is_active(&s));
        let s = atspi::StateSet::new(atspi::State::Focused);
        assert!(!is_active(&s));
    }

    #[test]
    fn roles_to_path_reverses_and_lowercases() {
        // leaf→root chain becomes root→leaf lowercase segments.
        let path = crate::computer::roles_to_path(vec![
            "Entry".into(),
            "Frame".into(),
            "Application".into(),
        ]);
        assert_eq!(path, ["application", "frame", "entry"]);
    }

    #[test]
    fn roles_to_path_matches_selector_path_form() {
        // Contract 2: a produced path must be valid `AxSelector.path`
        // input — feed a real tree through `find_in_tree` and prove the
        // path's ancestor subsequence matches (leaf segment excluded
        // from ancestors, per the matcher).
        let path = crate::computer::roles_to_path(vec![
            "Edit".into(),
            "Frame".into(),
            "Application".into(),
        ]);
        let tree = AxNode {
            role: "desktop".into(),
            name: None,
            bounds: None,
            value: None,
            children: vec![AxNode {
                role: "application".into(),
                name: None,
                bounds: None,
                value: None,
                children: vec![AxNode {
                    role: "frame".into(),
                    name: None,
                    bounds: None,
                    value: None,
                    children: vec![AxNode {
                        role: "edit".into(),
                        name: None,
                        bounds: Some(Rect {
                            x: 1,
                            y: 2,
                            w: 3,
                            h: 4,
                        }),
                        value: None,
                        children: vec![],
                    }],
                }],
            }],
        };
        // The parent of the focused leaf satisfies path minus its leaf
        // segment — that's the re-resolvable selector consumers build.
        let sel = AxSelector {
            role: "edit".into(),
            name: None,
            path: Some(path[..path.len() - 1].to_vec()),
            bounds_hint: None,
        };
        assert!(crate::computer::resolve::find_in_tree(&tree, &sel).is_some());
    }

    #[test]
    fn cap_with_app_supplies_prefix_when_element_tier_empty() {
        // Deepest-prefix degrade: element tier found nothing ⇒ the app
        // segment alone is still the honest answer.
        let mut chain: Vec<String> = Vec::new();
        crate::computer::cap_with_app(&mut chain, "application");
        assert_eq!(chain, ["application"]);
        // A full chain already ending at the app element isn't duped.
        let mut chain = vec!["entry".into(), "frame".into(), "application".into()];
        crate::computer::cap_with_app(&mut chain, "Application");
        assert_eq!(chain, ["entry", "frame", "application"]);
    }

    #[test]
    fn value_likely_covers_gate_set() {
        for r in [
            "slider",
            "progress-bar",
            "progress bar",
            "spin-button",
            "spin button",
            "scroll-bar",
            "scroll bar",
            "level-bar",
            "level bar",
            "entry",
            "password-text",
            "password text",
            "combo-box",
            "combo box",
            "rating",
        ] {
            assert!(value_likely(r), "{r} should be value-likely");
        }
        for r in ["frame", "unknown", "application", "push button", "text"] {
            assert!(!value_likely(r), "{r} should not be value-likely");
        }
    }

    #[test]
    fn format_value_prefers_text() {
        // Screen-reader human form wins over any numeric composition.
        assert_eq!(
            format_value(Some("45%".into()), Some(45.0), Some(0.0), Some(100.0)),
            Some("45%".to_string())
        );
        assert_eq!(
            format_value(Some("high".into()), None, None, None),
            Some("high".to_string())
        );
        // Empty text falls through to numeric forms.
        assert_eq!(
            format_value(Some(String::new()), Some(3.0), Some(1.0), Some(10.0)),
            Some("3 [1-10]".to_string())
        );
    }

    #[test]
    fn format_value_numeric_forms() {
        assert_eq!(
            format_value(None, Some(42.0), Some(0.0), Some(100.0)),
            Some("42 [0-100]".to_string())
        );
        assert_eq!(
            format_value(None, Some(42.5), Some(0.0), Some(100.0)),
            Some("42.5 [0-100]".to_string())
        );
        // Missing a bound -> current alone; none at all -> None.
        assert_eq!(
            format_value(None, Some(7.0), None, Some(10.0)),
            Some("7".to_string())
        );
        assert_eq!(
            format_value(None, Some(2.5), None, None),
            Some("2.5".to_string())
        );
        assert_eq!(format_value(None, None, Some(0.0), Some(1.0)), None);
        assert_eq!(format_value(None, None, None, None), None);
        // Non-finite inputs degrade rather than render "NaN"/"inf";
        // -0.0 normalizes to "0".
        assert_eq!(
            format_value(None, Some(f64::NAN), Some(0.0), Some(1.0)),
            None
        );
        assert_eq!(
            format_value(None, Some(3.0), Some(0.0), Some(f64::INFINITY)),
            Some("3".to_string())
        );
        assert_eq!(
            format_value(None, Some(-0.0), None, None),
            Some("0".to_string())
        );
    }
}
