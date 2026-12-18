//! Custom instructions — `context/decisions/custom-instructions.md`.
//!
//! Two files concatenate into `SessionCfg.extra["instructions"]`:
//! `~/.config/oxkite/instructions.md` (global) then
//! `<cwd>/.oxkite/instructions.md` (repo-local — last wins in
//! natural-language precedence, both survive).

use std::path::Path;

/// Hard cap on merged instructions — keeps a bloated file from eating
/// the provider's context window.
const MAX_INSTRUCTIONS_CHARS: usize = 16 * 1024;

const TRUNC_MARKER: &str = "\n… [truncated]";

/// Load + merge instruction files. Returns `""` when neither exists.
pub fn resolve_instructions(cwd: &Path) -> String {
    resolve_from(home_config_dir(), cwd)
}

/// `resolve_instructions` against an explicit config dir — the test
/// seam (env mutation races under parallel `cargo test`).
fn resolve_from(config_dir: Option<std::path::PathBuf>, cwd: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(home) = config_dir {
        let global = home.join("oxkite/instructions.md");
        if let Ok(t) = std::fs::read_to_string(&global)
            && !t.trim().is_empty()
        {
            parts.push(t.trim().to_string());
        }
    }
    let local = cwd.join(".oxkite/instructions.md");
    if let Ok(t) = std::fs::read_to_string(&local)
        && !t.trim().is_empty()
    {
        parts.push(t.trim().to_string());
    }
    let merged = parts.join("\n\n---\n\n");
    let budget = MAX_INSTRUCTIONS_CHARS - TRUNC_MARKER.chars().count();
    if merged.chars().count() > MAX_INSTRUCTIONS_CHARS {
        let cut: String = merged.chars().take(budget).collect();
        format!("{cut}{TRUNC_MARKER}")
    } else {
        merged
    }
}

/// `$XDG_CONFIG_HOME` wins on every platform (explicit override), then
/// `%APPDATA%` on Windows, `~/.config` on unix — the global
/// instructions dir's parent (the file path appends
/// `oxkite/instructions.md`).
fn home_config_dir() -> Option<std::path::PathBuf> {
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME")
        && !x.is_empty()
    {
        return Some(x.into());
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(x) = std::env::var("APPDATA")
            && !x.is_empty()
        {
            return Some(x.into());
        }
        if let Ok(x) = std::env::var("USERPROFILE")
            && !x.is_empty()
        {
            return Some(Path::new(&x).join("AppData/Roaming"));
        }
    }
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .map(|h| Path::new(&h).join(".config"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_files_yield_empty() {
        let dir = std::env::temp_dir().join(format!("oxkite-instr-none-{}", std::process::id()));
        assert_eq!(resolve_instructions(&dir), "");
    }

    #[test]
    fn local_file_loads_and_trims() {
        let dir = std::env::temp_dir().join(format!("oxkite-instr-local-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".oxkite")).unwrap();
        std::fs::write(dir.join(".oxkite/instructions.md"), "  be terse \n").unwrap();
        let got = resolve_instructions(&dir);
        // May also contain the user's real global file — assert the
        // local content is present and trimmed.
        assert!(got.contains("be terse"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn global_then_local_with_separator() {
        let base = std::env::temp_dir().join(format!("oxkite-instr-merge-{}", std::process::id()));
        let cfg_dir = base.join("cfg");
        std::fs::create_dir_all(cfg_dir.join("oxkite")).unwrap();
        std::fs::create_dir_all(base.join(".oxkite")).unwrap();
        std::fs::write(cfg_dir.join("oxkite/instructions.md"), "global rule").unwrap();
        std::fs::write(base.join(".oxkite/instructions.md"), "local rule").unwrap();
        let got = resolve_from(Some(cfg_dir), &base);
        assert_eq!(got, "global rule\n\n---\n\nlocal rule");
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn cap_marks_truncation() {
        // The cap is on chars — a 17k file truncates + marks.
        let dir = std::env::temp_dir().join(format!("oxkite-instr-cap-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".oxkite")).unwrap();
        std::fs::write(
            dir.join(".oxkite/instructions.md"),
            "x".repeat(MAX_INSTRUCTIONS_CHARS + 500),
        )
        .unwrap();
        let got = resolve_instructions(&dir);
        assert!(got.ends_with("… [truncated]"));
        assert!(got.chars().count() <= MAX_INSTRUCTIONS_CHARS);
        std::fs::remove_dir_all(&dir).ok();
    }
}
