//! AT-SPI2 accessibility leg (`ax-resolution` ADR): tree walk for
//! `AxSelector`, `GetExtents` → screen-absolute bounds, snapshot into
//! `AxTree`. Lazy bus connection; per-call timeouts + an app blacklist
//! guard against hanging apps (lessons cribbed from `nimbusxr/axx`).

use std::collections::HashSet;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use oxdive_core::action::{AxSelector, Rect};
use oxdive_core::computer::{AxNode, AxTree};
use oxdive_core::{Error, Result};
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
        Ok(AxTree {
            root: root_node,
            focus_path: None, // focus tracking is a later refinement
        })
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
        Ok(AxNode {
            role,
            name: name.or(description),
            bounds,
            value: None, // AtspiValue iface — later refinement
            children,
        })
    }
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
}
