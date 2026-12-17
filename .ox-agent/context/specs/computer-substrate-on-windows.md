---
covers:
  - crates/oxkite/src/computer/mod.rs
  - crates/oxkite/src/computer/rdev_events.rs
  - crates/oxkite/src/computer/linux/x11.rs
  - crates/oxkite/src/computer/windows/**
  - crates/oxkite/src/ui/overlay/**
  - crates/oxkite/src/ui/bar/**
  - crates/oxkite/src/ui/mod.rs
  - crates/oxkite/src/voice/**
  - crates/oxkite/src/main.rs
  - crates/oxkite/Cargo.toml
  - .github/workflows/ci.yml
---

# Spec — Computer substrate on Windows (WI-0011)

## Intent

Port the vertical slice to Windows: a `WindowsComputer` composing the
same four optional legs behind `ComputerCaps`, plus un-gating the
bar/overlay/session-shell so `oxkite.exe` builds and runs on the host.
Mirrors the `computer-substrate-on-linux` spec of record; where this spec
and that one disagree, the differences are deliberate (documented below).

## Contracts

### 1. Shared `RdevInputEvents` (`shared-rdev-inputevents` ADR)

`computer/rdev_events.rs` (new, platform-agnostic) receives — moved
verbatim-semantics from `computer/linux/x11.rs`: `Chord { id, keys }`,
`ChordTracker`, `classify_event`, `RdevInputEvents { log, chords }`
implementing `InputEvents`. `linux/x11.rs` re-imports from the shared
module; `windows/` constructs it identically. Chord ids unchanged:
0 summon, 1 Esc×2, 2 voice toggle. `Ctrl+Alt+V` for voice on Windows
(`KeyV`→`"keyv"`, same lower-normalization).

Suppression-before-track ordering is unchanged: injected `SendInput`
echoes are invisible to rdev's Windows LL hooks (`LLKHF_INJECTED` not
exposed) so `ActuationLog` is the ONLY self-event filter — the shared
module's tests must cover this.

### 2. `computer/windows/` legs

- `capture.rs` — `XcapCapture` on `xcap::Monitor` (DXGI/GDI path;
  `wgc` feature not enabled). `displays()` enumerates monitors;
  virtual-screen coords may be negative — pass through unchanged.
  `frame(display_id)` → `Frame` RGBA; `Ok(None)` on transient failure.
- `input.rs` — `EnigoInput` on `enigo` win backend (SendInput).
  Same `Input` trait impl shape as `X11Input`; receives resolved
  global coords from `resolve_target` (already i32; negatives fine).
  Every synthesized event recorded in `ActuationLog` BEFORE emission
  (`record`/`record_span` for `Type` — N chars × delay).
- `uia.rs` — `UiaAx` on `uiautomation` 0.26. Dedicated worker thread;
  tree walk + resolve run inside it with a recv timeout (default 2s)
  and a per-process-name blacklist, mirroring the AT-SPI hung-provider
  policy. `resolve(sel)` → matching element's `BoundingRectangle` as a
  global `Rect`; `tree()` → `AxTree` with `role`/`name`/`bounds`/`children`,
  depth-capped and Control-view filtered (`get_control_view_walker` or
  `filter_tree_walker`). UIA calls never execute on tokio threads.
  Element proxies are not retained — bounds extracted eagerly.
- `mod.rs` — `WindowsComputer { capture, input, events, ax, last_frames,
  }`; `detect()`/`new()` never fails on a missing leg (None → lower cap);
  `observe(hint)` → `Observation { displays, frames, ax_tree }` with
  bbox `FrameDiff` per `frame-diff` ADR; `act(batch)` → segmented
  order-preserving dispatch via shared `resolve_action` + `Executor`
  semantics (the `Executor` itself is core and platform-free).

### 3. Overlay + bar un-gating (`windows-scope`, `windows-clickthrough` ADRs)

- `ui/overlay/window.rs` gains a `#[cfg(windows)]` backend:
  `WindowKind::PopUp` windows (topmost, transparent, unmanaged —
  verified `WS_EX_TOOLWINDOW|WS_EX_TOPMOST`, `dwstyle=0`), and
  click-through via `clickthrough.rs`:
  `raw_window_handle()` → `Win32 hwnd` →
  `SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED |
  WS_EX_TRANSPARENT | WS_EX_NOACTIVATE)`; `clear_clickthrough` inverse.
  `unsafe` bounded to that module.
- `ui/bar/**` + `ui/overlay/{handle,view,scene}` un-gate from
  `target_os = "linux"` to `not(target_os = "macos")`; only genuinely
  X11/Wayland bits stay linux-gated (xcb-shape helper, portal leg).
- `main.rs`: `run`, `bar`, `mcp-serve`, `overlay-probe`, `bar-probe`
  dispatch un-gated for Windows; substrate ctor picks
  `WindowsComputer::detect()`.
- Voice (`cpal` WASAPI) un-gates with the bar — it compiles as-is; the
  `keyv` chord ships in the Windows chord table.

### 4. Coordinate space

`Target::Point` stays display-relative (contract from WI-1);
`resolve_target`'s `point_in` check validates display-local coords and
adds `d.bounds.{x,y}` — negative virtual-screen origins work unchanged.
`Ax` resolutions return global (virtual-screen) rects directly. No
clamping of resolved globals to `>= 0` anywhere.

### 5. Verification (`windows-verification` ADR)

- `cargo xwin check --target x86_64-pc-windows-msvc` clean for the
  workspace; `cargo xwin clippy` zero warnings.
- Native gate on the host: `cargo.exe check`, `cargo.exe test`,
  `cargo.exe build` for the workspace via `powershell.exe` interop in a
  Windows-side checkout (`C:\Users\Jesse\oxkite-build`, robocopy-synced
  from the WSL worktree — UNC paths break build scripts).
- Display-gated tests reuse `OXKITE_TEST_DISPLAY`; the Windows run
  touches the live desktop so tests are non-invasive only
  (capture/construct/window probes). A separate `OXKITE_TEST_INJECT`
  flag gates any real input-injection test; not part of the default gate.
- `ci.yml`: new `windows-latest` job — `cargo check` + `clippy
  --workspace -- -D warnings` + `cargo test --workspace` (display-gated
  tests skip headless). Existing `check-windows` ubuntu cross-check leg
  stays for `oxkite-core`.

### 6. Deliberate deltas vs the Linux spec

- No session-detection probing (`SessionProbe`) — Windows has one
  session kind; `detect()` is `new()`.
- No portal/wlroots fallback legs — one leg per capability.
- `uiAccess`/elevated-target injection is out of scope (documented
  limitation; needs signing+Program Files, revisited under WI-0015).
- UIA timeout 2s default (vs AT-SPI's), blacklist by process name.

## Acceptance criteria

1. `cargo xwin check --workspace --target x86_64-pc-windows-msvc` exits 0.
2. Native `cargo.exe check`, `cargo.exe clippy -- -D warnings`,
   `cargo.exe test`, `cargo.exe build` all succeed on the host checkout.
3. `oxkite.exe mcp-serve` answers `initialize`/`tools/list`/`tools/call`
   over stdio on Windows.
4. `overlay-probe` + `bar-probe` subcommands run on the host desktop:
   overlay draws annotations + agent-cursor indicator, bar summons via
   `Chord(0)`, Esc×2 halts (verified by probe self-report, non-invasive).
5. `Chord(2)` toggles the mic indicator (voice compiles; mic capture
   smoke is manual-only on the host).
6. Display-gated tests pass with `OXKITE_TEST_DISPLAY=1` on the host;
   they pass-skipped headless on `windows-latest` CI.
7. All Linux gates stay green: `cargo fmt --check`, `clippy -D warnings`,
   `cargo test --workspace`, `cargo deny check`, `cargo doc` — moved
   code does not regress Linux tests.
8. `uiautomation`/`windows` deps appear only under `cfg(windows)`;
   no new unconditional deps.
9. `uiAccess` not enabled; elevated-window limitation documented in
   the WI artifacts and `context/standards/tech-stack.md` gotchas.
