//! `AxSelector` → xa11y's selector-string DSL — `cfg(unix)` so the pure
//! mapping + its tests compile everywhere (the macOS `Ax` leg parses
//! the string via `xa11y::Selector::parse`; `macos-ax-leg` ADR).
//!
//! Grammar (xa11y `selector.rs`): `role[attr*=value]` segments joined
//! by ` ` (descendant) or `>` (child); `*=` is case-insensitive
//! Contains. Unknown roles pass through as platform names.

use oxdive_core::action::AxSelector;

/// `AxSelector` → a selector string for `xa11y::Selector::parse`.
///
/// `path` (root→parent roles) becomes descendant-joined ancestor
/// segments; `name` becomes a `name*=` Contains filter with `"` and
/// `\` escaped; `role` is emitted verbatim (xa11y resolves snake_case
/// or passes platform names through).
pub(crate) fn to_selector_string(sel: &AxSelector) -> String {
    let mut out = String::new();
    if let Some(path) = &sel.path {
        for r in path {
            if !r.is_empty() {
                out.push_str(r);
                out.push(' ');
            }
        }
    }
    out.push_str(&sel.role);
    if let Some(name) = &sel.name {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        out.push_str(&format!("[name*=\"{escaped}\"]"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel() -> AxSelector {
        AxSelector {
            role: "button".into(),
            name: None,
            path: None,
            bounds_hint: None,
        }
    }

    #[test]
    fn role_only_is_bare() {
        assert_eq!(to_selector_string(&sel()), "button");
    }

    #[test]
    fn name_becomes_contains_filter() {
        let mut s = sel();
        s.name = Some("Save".into());
        assert_eq!(to_selector_string(&s), "button[name*=\"Save\"]");
    }

    #[test]
    fn path_becomes_ancestor_segments() {
        let mut s = sel();
        s.path = Some(vec!["window".into(), "toolbar".into()]);
        assert_eq!(to_selector_string(&s), "window toolbar button");
    }

    #[test]
    fn quotes_and_backslashes_escape() {
        let mut s = sel();
        s.name = Some("say \"hi\" \\ done".into());
        assert_eq!(
            to_selector_string(&s),
            "button[name*=\"say \\\"hi\\\" \\\\ done\"]"
        );
    }

    #[test]
    fn platform_role_passes_through() {
        let mut s = sel();
        s.role = "AXButton".into();
        assert_eq!(to_selector_string(&s), "AXButton");
    }
}
