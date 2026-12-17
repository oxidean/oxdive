//! Pure-resolution helpers shared by legs — selector matching over
//! `AxNode` trees and key-name mapping. Display-dependent and leg-facing
//! resolution lives in `mod.rs::resolve_target`.

#[cfg(target_os = "linux")]
use oxkite_core::action::{AxSelector, Rect};
#[cfg(target_os = "linux")]
use oxkite_core::computer::AxNode;

/// Does `node` match `sel`? Role must equal; `name` (when present) is a
/// case-insensitive substring match — providers send fuzzy names.
#[cfg(target_os = "linux")]
pub fn node_matches(node: &AxNode, sel: &AxSelector) -> bool {
    if !node.role.eq_ignore_ascii_case(&sel.role) {
        return false;
    }
    if let Some(want) = &sel.name {
        let have = node.name.as_deref().unwrap_or("");
        if !have.to_lowercase().contains(&want.to_lowercase()) {
            return false;
        }
    }
    true
}

/// DFS for the first matching node with known bounds. `path` (when
/// present) constrains ancestry: the match's ancestors from the root
/// must carry those roles in order (roles only — names optional).
#[cfg(target_os = "linux")]
pub fn find_in_tree(root: &AxNode, sel: &AxSelector) -> Option<Rect> {
    find_inner(root, sel, &mut Vec::new())
}

#[cfg(target_os = "linux")]
fn find_inner(node: &AxNode, sel: &AxSelector, ancestry: &mut Vec<String>) -> Option<Rect> {
    if node_matches(node, sel)
        && path_satisfies(ancestry, sel.path.as_deref())
        && let Some(b) = node.bounds
    {
        return Some(b);
    }
    ancestry.push(node.role.clone());
    for c in &node.children {
        if let Some(r) = find_inner(c, sel, ancestry) {
            return Some(r);
        }
    }
    ancestry.pop();
    None
}

/// `path` (root→parent order) must appear as a subsequence of the
/// node's ancestor roles — intermediate unspecified levels are allowed.
#[cfg(target_os = "linux")]
pub(crate) fn path_satisfies(ancestry: &[String], path: Option<&[String]>) -> bool {
    match path {
        None | Some([]) => true,
        Some(p) => {
            let mut it = ancestry.iter();
            p.iter()
                .all(|want| it.any(|a| a.eq_ignore_ascii_case(want)))
        }
    }
}

/// Normalize a provider key name to the backend-facing form — lowercases
/// and trims; the backend maps the result to its key enum.
pub fn normalize_key_name(key: &str) -> String {
    key.trim().to_lowercase()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn node(role: &str, name: Option<&str>, bounds: Option<Rect>, children: Vec<AxNode>) -> AxNode {
        AxNode {
            role: role.into(),
            name: name.map(Into::into),
            bounds,
            value: None,
            children,
        }
    }

    fn leaf(role: &str, name: Option<&str>, x: i32, y: i32) -> AxNode {
        node(role, name, Some(Rect { x, y, w: 10, h: 10 }), vec![])
    }

    #[test]
    fn role_case_insensitive() {
        let n = leaf("Button", None, 0, 0);
        assert!(node_matches(&n, &sel("button", None, None)));
    }

    #[test]
    fn name_substring_ci() {
        let n = leaf("button", Some("Save As…"), 0, 0);
        assert!(node_matches(&n, &sel("button", Some("save"), None)));
        assert!(!node_matches(&n, &sel("button", Some("open"), None)));
    }

    #[test]
    fn dfs_first_match_with_bounds() {
        let tree = node(
            "window",
            None,
            None,
            vec![
                node("panel", None, None, vec![leaf("button", Some("ok"), 5, 6)]),
                leaf("button", Some("ok"), 50, 60),
            ],
        );
        let r = find_in_tree(&tree, &sel("button", Some("ok"), None)).unwrap();
        assert_eq!((r.x, r.y), (5, 6));
    }

    #[test]
    fn path_constrains_ancestry() {
        let tree = node(
            "desktop",
            None,
            None,
            vec![
                node(
                    "window",
                    Some("a"),
                    None,
                    vec![node(
                        "panel",
                        None,
                        None,
                        vec![leaf("button", Some("x"), 1, 1)],
                    )],
                ),
                node(
                    "window",
                    Some("b"),
                    None,
                    vec![leaf("button", Some("x"), 9, 9)],
                ),
            ],
        );
        let s = sel("button", Some("x"), Some(vec!["desktop", "window"]));
        // first window/panel/button satisfies path -> first match wins
        assert_eq!(find_in_tree(&tree, &s).unwrap().x, 1);
        let bad = sel("button", Some("x"), Some(vec!["desktop", "menu"]));
        assert!(find_in_tree(&tree, &bad).is_none());
    }

    #[test]
    fn no_bounds_skips_node() {
        let tree = node(
            "window",
            None,
            None,
            vec![
                node("button", Some("x"), None, vec![]),
                leaf("button", Some("x"), 3, 3),
            ],
        );
        assert_eq!(
            find_in_tree(&tree, &sel("button", Some("x"), None))
                .unwrap()
                .x,
            3
        );
    }

    fn sel(role: &str, name: Option<&str>, path: Option<Vec<&str>>) -> AxSelector {
        AxSelector {
            role: role.into(),
            name: name.map(Into::into),
            path: path.map(|v| v.into_iter().map(Into::into).collect()),
            bounds_hint: None,
        }
    }
}
