# WI-0023 plan — real focused-app identity for grants

## S1 — contract + session wiring (core + session.rs)
1. `Computer::focused_app()` default-None in computer.rs.
2. session.rs:449 — replace literal with
   `self.executor.computer().focused_app().await`; `unwrap_or("*")`
   for `process`; approve only when `Some` (single-use otherwise).
3. session.rs:645 `on_permission` — same sourcing + semantics.
4. Warn-line: prepend focused app to the review warn ("in {app}"/
   "in unknown application").
5. Pure test in safety_gate tests: decide_for("*") + no approve ⇒
   next decide NeedsUser (approve-once semantics).

## S2 — AT-SPI impl (atspi.rs + linux/mod.rs)
1. Extend the WI-0021 two-tier query: the app ObjectRef that yields
   the `State::Focused` collection match (or the Active-carrier
   fallback app) is the focused app — read its `name()` bounded,
   lowercase it.
2. Refactor focus query into a shared `focused_element()` returning
   (app_name, element) so focus_path + focused_app share one query
   path; `focused_app()` wraps it, returning `Option<String>`.
3. `LinuxComputer::focused_app()` → routes to atspi leg when ax caps
   available; `None` otherwise.
4. Hermetic tests: name normalization only (lowercase); the query
   itself isn't mockable.

## S3 — UIA impl (windows/uia.rs + windows/mod.rs)
1. In the worker thread: `get_focused_element` → `get_process_id` →
   process image name via `windows` crate
   (`Win32_System_Threading::OpenProcess` +
   `QueryFullProcessImageNameW`, or Toolhelp32 — pick at impl time;
   `windows` is already transitive at 0.62 — add as direct dep with
   minimal features). Lowercase the image file name.
2. `WindowsComputer::focused_app()` → worker roundtrip like `tree`.
3. `cargo xwin check` green.

## S4 — macOS impl (macos/ax.rs + macos/mod.rs)
1. `focused_app()` element → `el.name` → lowercase.
2. `MacComputer::focused_app()` wiring. rustfmt-parse verify.

## S5 — gates + smoke
Full test suite, clippy, fmt, deny, xwin, WSLg live degrade.

## Dependency note
Shares WI-0021's AT-SPI focus query internals — the two-tier query
becomes the shared focused-element locator. No other item overlap.
