//! UIA accessibility leg — `uiautomation` on a dedicated worker thread
//! (`windows-ax-leg` ADR).
//!
//! Why a worker thread: UIA calls are COM IPC with no query timeout —
//! a wedged provider (Electron apps are notorious) hangs the call
//! forever. All `resolve`/`tree` work posts to one OS thread that owns
//! the `UIAutomation` object (COM apartment stays on that thread);
//! callers await a oneshot reply under a 2s timeout. A timeout poisons
//! the leg: subsequent calls fail fast `Unsupported` rather than pile
//! up behind a dead worker (the wedged COM call never returns — the
//! worker can't be safely recycled mid-call).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use oxkite_core::action::{AxSelector, Rect};
use oxkite_core::computer::{AxNode, AxTree};
use oxkite_core::{Error, Result};
use tokio::sync::{mpsc, oneshot};

use super::super::Ax;

/// Per-query timeout — matches the AT-SPI leg's policy scale.
const QUERY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
/// Depth cap for the tree walk — mirrors the AT-SPI digest.
const MAX_DEPTH: usize = 12;
/// Node cap — a runaway tree yields a truncated digest, not a hang.
const MAX_NODES: usize = 2_000;

enum Req {
    Resolve {
        sel: AxSelector,
        reply: oneshot::Sender<Result<Rect>>,
    },
    Tree {
        reply: oneshot::Sender<Result<AxTree>>,
    },
    /// Focused-app identity — `Ok(None)` when undeterminable; the
    /// reply is still `Result` so `request` covers it uniformly.
    FocusedApp {
        reply: oneshot::Sender<Result<Option<String>>>,
    },
}

/// UIA-backed `Ax` — all COM work on `worker`.
pub struct UiaAx {
    tx: mpsc::UnboundedSender<Req>,
    poisoned: Arc<AtomicBool>,
}

impl UiaAx {
    /// Spawn the worker thread; construction never fails (UIA init
    /// errors surface as query errors).
    pub fn new() -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<Req>();
        let poisoned = Arc::new(AtomicBool::new(false));
        let wpoisoned = poisoned.clone();
        std::thread::Builder::new()
            .name("oxkite-uia".into())
            .spawn(move || {
                let aut = match uiautomation::UIAutomation::new() {
                    Ok(a) => a,
                    Err(e) => {
                        tracing::warn!("uia init failed: {e}");
                        // Drain requests with an init error.
                        while let Some(req) = rx.blocking_recv() {
                            let err = Error::Substrate(format!("uia init: {e}"));
                            match req {
                                Req::Resolve { reply, .. } => {
                                    let _ = reply.send(Err(err));
                                }
                                Req::Tree { reply } => {
                                    let _ = reply.send(Err(err));
                                }
                                Req::FocusedApp { reply } => {
                                    let _ = reply.send(Err(err));
                                }
                            }
                        }
                        return;
                    }
                };
                while let Some(req) = rx.blocking_recv() {
                    match req {
                        Req::Resolve { sel, reply } => {
                            let _ = reply.send(resolve_in(&aut, &sel));
                        }
                        Req::Tree { reply } => {
                            let _ = reply.send(tree_in(&aut));
                        }
                        Req::FocusedApp { reply } => {
                            let _ = reply.send(Ok(focused_app_in(&aut)));
                        }
                    }
                }
                drop(wpoisoned);
            })
            .expect("spawn uia worker");
        Self { tx, poisoned }
    }

    async fn request<T: Send + 'static>(
        &self,
        mk: impl FnOnce(oneshot::Sender<Result<T>>) -> Req,
    ) -> Result<T> {
        if self.poisoned.load(Ordering::Relaxed) {
            return Err(Error::Unsupported(
                "uia leg poisoned after earlier timeout".into(),
            ));
        }
        let (rtx, rrx) = oneshot::channel();
        self.tx
            .send(mk(rtx))
            .map_err(|_| Error::Substrate("uia worker gone".into()))?;
        match tokio::time::timeout(QUERY_TIMEOUT, rrx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err(Error::Substrate("uia worker dropped reply".into())),
            Err(_) => {
                self.poisoned.store(true, Ordering::Relaxed);
                Err(Error::Substrate(
                    "uia query timed out — leg poisoned".into(),
                ))
            }
        }
    }
}

#[async_trait::async_trait]
impl Ax for UiaAx {
    async fn resolve(&self, selector: &AxSelector) -> Result<Rect> {
        self.request(|reply| Req::Resolve {
            sel: selector.clone(),
            reply,
        })
        .await
    }

    /// `GetFocusedElement` → `ProcessId` → process image name
    /// (`focused-app-identity-form` ADR). Poisoned/timeout/unknown all
    /// degrade to `None` — the contract is `Option`, not `Result`.
    async fn focused_app(&self) -> Option<String> {
        self.request(|reply| Req::FocusedApp { reply })
            .await
            .ok()
            .flatten()
    }

    async fn tree(&self) -> Result<AxTree> {
        self.request(|reply| Req::Tree { reply }).await
    }
}

/// ControlType i32 → canonical lowercase role name (debug name of the
/// variant is already PascalCase — lowercase it).
fn role_of(el: &uiautomation::UIElement) -> String {
    el.get_control_type()
        .map(|ct| format!("{ct:?}").to_lowercase())
        .unwrap_or_default()
}

fn bounds_of(el: &uiautomation::UIElement) -> Option<Rect> {
    let r = el.get_bounding_rectangle().ok()?;
    let w = r.get_right() - r.get_left();
    let h = r.get_bottom() - r.get_top();
    if w <= 0 || h <= 0 {
        return None;
    }
    Some(Rect {
        x: r.get_left(),
        y: r.get_top(),
        w: w as u32,
        h: h as u32,
    })
}

/// Selector match: role substring (case-insensitive, canonical
/// underscore/camel collapsed) + optional name substring CI.
fn matches(el: &uiautomation::UIElement, sel: &AxSelector) -> bool {
    let role = role_of(el);
    let want = sel.role.to_lowercase().replace(['_', '-'], "");
    let got = role.to_lowercase();
    if !(got.contains(&want) || want.contains(&got)) {
        return false;
    }
    if let Some(n) = &sel.name {
        let name = el.get_name().unwrap_or_default();
        if !name.to_lowercase().contains(&n.to_lowercase()) {
            return false;
        }
    }
    true
}

fn node_of(el: &uiautomation::UIElement) -> AxNode {
    AxNode {
        role: role_of(el),
        name: el.get_name().ok().filter(|s| !s.is_empty()),
        bounds: bounds_of(el),
        value: None,
        children: vec![],
    }
}

/// Bounded DFS over the control view — `walker` is the filtered
/// control-view walker. Ancestor roles accumulate into `path` for the
/// selector's `path` constraint.
fn walk(
    aut: &uiautomation::UIAutomation,
    el: &uiautomation::UIElement,
    depth: usize,
    budget: &mut usize,
    ancestors: &mut Vec<String>,
    out: &mut AxNode,
) {
    if depth > MAX_DEPTH || *budget == 0 {
        return;
    }
    *budget -= 1;
    let walker = match aut.get_control_view_walker() {
        Ok(w) => w,
        Err(_) => return,
    };
    let role = role_of(el);
    ancestors.push(role);
    let mut child = walker.get_first_child(el).ok();
    while let Some(c) = child {
        let mut n = node_of(&c);
        walk(aut, &c, depth + 1, budget, ancestors, &mut n);
        out.children.push(n);
        if *budget == 0 {
            break;
        }
        child = walker.get_next_sibling(&c).ok();
    }
    ancestors.pop();
}

/// Focused app identity for grant keying: focused element → its
/// process → image file name, lowercased (`focused-app-*` ADRs).
/// Runs on the worker thread like `tree_in` — a wedged provider just
/// yields `None`.
fn focused_app_in(aut: &uiautomation::UIAutomation) -> Option<String> {
    let focused = aut.get_focused_element().ok()?;
    let pid = focused.get_process_id().ok()?;
    process_name(pid)
}

/// `pid` → lowercased image file name ("firefox.exe"). `None` when
/// the process can't be opened/queried.
#[cfg(windows)]
fn process_name(pid: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = vec![0u16; 32767];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let file = path.rsplit(['\\', '/']).next()?;
        Some(file.to_lowercase())
    }
}

fn tree_in(aut: &uiautomation::UIAutomation) -> Result<AxTree> {
    let root_el = aut
        .get_root_element()
        .map_err(|e| Error::Substrate(format!("uia root: {e}")))?;
    let mut root = node_of(&root_el);
    if root.role.is_empty() {
        root.role = "root".into();
    }
    let mut budget = MAX_NODES;
    let mut ancestors = Vec::new();
    walk(aut, &root_el, 0, &mut budget, &mut ancestors, &mut root);
    let focus_path = focus_path_in(aut, &root_el);
    Ok(AxTree { root, focus_path })
}

/// `GetFocusedElement` → parent chain collecting roles (`focus-path`
/// ADRs). `None` when nothing is determinable — never errors out of
/// `tree()`. Chain stops at the root element (excluded — it is the
/// tree root, not a path segment).
fn focus_path_in(
    aut: &uiautomation::UIAutomation,
    root_el: &uiautomation::UIElement,
) -> Option<Vec<String>> {
    let focused = aut.get_focused_element().ok()?;
    let walker = aut.get_control_view_walker().ok()?;
    let mut leaf_first = Vec::new();
    let mut cur = focused;
    // Chain toward root; a wedged provider errors get_parent mid-way —
    // the partial prefix is still the honest answer (deepest-
    // determinable granularity). Depth cap: a cyclic provider must not
    // loop forever — every iteration is a live COM call that can
    // succeed.
    for _ in 0..64 {
        if aut.compare_elements(&cur, root_el).unwrap_or(false) {
            break;
        }
        leaf_first.push(role_of(&cur));
        match walker.get_parent(&cur) {
            Ok(p) => cur = p,
            Err(_) => break,
        }
    }
    if leaf_first.is_empty() {
        return None;
    }
    Some(super::super::roles_to_path(leaf_first))
}

/// DFS first-match-with-bounds honoring `path` as an ancestor-role
/// subsequence constraint (same semantics as `resolve.rs` on AT-SPI).
fn resolve_in(aut: &uiautomation::UIAutomation, sel: &AxSelector) -> Result<Rect> {
    let root_el = aut
        .get_root_element()
        .map_err(|e| Error::Substrate(format!("uia root: {e}")))?;
    let walker = aut
        .get_control_view_walker()
        .map_err(|e| Error::Substrate(format!("uia walker: {e}")))?;

    fn path_satisfies(sel_path: &[String], ancestors: &[String]) -> bool {
        // Ancestor roles (root→parent) must contain sel_path as a
        // subsequence — same rule as resolve.rs::path_satisfies.
        let mut it = ancestors.iter().map(|r| r.to_lowercase());
        sel_path.iter().all(|want| {
            let want = want.to_lowercase();
            it.by_ref().any(|a| a == want)
        })
    }

    fn dfs(
        walker: &uiautomation::UITreeWalker,
        el: &uiautomation::UIElement,
        sel: &AxSelector,
        ancestors: &mut Vec<String>,
        depth: usize,
        budget: &mut usize,
    ) -> Option<Rect> {
        if depth > MAX_DEPTH || *budget == 0 {
            return None;
        }
        *budget -= 1;
        let here_ok = sel
            .path
            .as_deref()
            .map(|p| path_satisfies(p, ancestors))
            .unwrap_or(true);
        if here_ok
            && matches(el, sel)
            && let Some(b) = bounds_of(el)
        {
            return Some(b);
        }
        ancestors.push(role_of(el));
        let mut child = walker.get_first_child(el).ok();
        while let Some(c) = child {
            if let Some(b) = dfs(walker, &c, sel, ancestors, depth + 1, budget) {
                return Some(b);
            }
            if *budget == 0 {
                break;
            }
            child = walker.get_next_sibling(&c).ok();
        }
        ancestors.pop();
        None
    }

    let mut ancestors = Vec::new();
    let mut budget = MAX_NODES;
    dfs(&walker, &root_el, sel, &mut ancestors, 0, &mut budget).ok_or_else(|| {
        Error::Substrate(format!(
            "uia: no element matching {} ({:?})",
            sel.role, sel.name
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poisoned_fails_fast() {
        let ax = UiaAx::new();
        ax.poisoned.store(true, Ordering::Relaxed);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let r = rt.block_on(ax.tree());
        assert!(matches!(r, Err(Error::Unsupported(_))));
    }

    #[test]
    fn focus_path_shape_when_tree_returns() {
        // WI-0021 tolerant leg — runs on windows-native CI: when
        // `tree()` succeeds and yields a `focus_path`, assert the
        // encoding contract (nonempty, lowercase). `None` is legal —
        // hosted runner focus is unreliable.
        let ax = UiaAx::new();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let Ok(tree) = rt.block_on(ax.tree()) else {
            return; // no UIA session — degrade is legal
        };
        if let Some(path) = &tree.focus_path {
            assert!(!path.is_empty());
            assert!(
                path.iter()
                    .all(|s| s.chars().all(|c| c.is_lowercase() || !c.is_alphabetic())),
                "focus_path entries must be lowercase roles: {path:?}"
            );
        }
    }
}
