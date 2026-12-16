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
/// segments; `name` becomes a `name*=` Contains filter; `role` is
/// emitted verbatim (xa11y resolves snake_case or passes platform
/// names through).
///
/// xa11y's selector DSL has NO escape mechanism inside `[attr*=…]`
/// values, so a `name` containing `"` is wrapped in `'…'` (the DSL
/// accepts single-quoted values), and a name containing BOTH quote
/// types cannot be expressed — this returns `Err` rather than
/// silently emitting a mis-parsed selector. `\` is emitted verbatim.
pub(crate) fn to_selector_string(sel: &AxSelector) -> Result<String, ()> {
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
        if name.contains('"') && name.contains('\'') {
            return Err(()); // no escape mechanism — inexpressible
        }
        if name.contains('"') {
            out.push_str(&format!("[name*='{name}']"));
        } else {
            out.push_str(&format!("[name*=\"{name}\"]"));
        }
    }
    Ok(out)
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

    fn str_of(s: &AxSelector) -> String {
        to_selector_string(s).unwrap()
    }

    #[test]
    fn role_only_is_bare() {
        assert_eq!(str_of(&sel()), "button");
    }

    #[test]
    fn name_becomes_contains_filter() {
        let mut s = sel();
        s.name = Some("Save".into());
        assert_eq!(str_of(&s), "button[name*=\"Save\"]");
    }

    #[test]
    fn path_becomes_ancestor_segments() {
        let mut s = sel();
        s.path = Some(vec!["window".into(), "toolbar".into()]);
        assert_eq!(str_of(&s), "window toolbar button");
    }

    #[test]
    fn backslash_is_verbatim_no_escape_mechanism() {
        // The DSL has no escapes — `\` must not be doubled.
        let mut s = sel();
        s.name = Some("a\\b".into());
        assert_eq!(str_of(&s), "button[name*=\"a\\b\"]");
    }

    #[test]
    fn double_quote_wraps_in_single_quotes() {
        let mut s = sel();
        s.name = Some("say \"hi\"".into());
        assert_eq!(str_of(&s), "button[name*='say \"hi\"']");
    }

    #[test]
    fn both_quote_kinds_error_instead_of_misparsing() {
        let mut s = sel();
        s.name = Some("\"it's\"".into());
        assert!(to_selector_string(&s).is_err());
    }

    #[test]
    fn platform_role_passes_through() {
        let mut s = sel();
        s.role = "AXButton".into();
        assert_eq!(str_of(&s), "AXButton");
    }
}
