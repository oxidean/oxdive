# WI-0011 discovery — Computer substrate on Windows

## Verdict: fully unblocked — native build+run is available TODAY

The earlier "env-blocked" assessment is obsolete. Two verification paths now exist:

1. **Native Windows toolchain via WSL interop (primary).** The host has
   VS 2022 Community with MSVC (14.36/14.38/14.44) + Windows SDKs
   (10.0.19041/22621/26100); `vswhere -requires VC.Tools.x86.x64` confirms the
   workload. Rustup 1.29.3 was installed via `winget install Rustlang.Rustup`
   → `stable-x86_64-pc-windows-msvc` is the active default.
   `powershell.exe`/`cmd.exe` interop works from WSL, so
   `cargo.exe check|clippy|test|build` run natively on the host, and the
   resulting `oxdive.exe` can be executed on Jesse's live desktop (copy to
   `/mnt/c/...` first, or run via `\\wsl.localhost\` UNC). Real compile +
   real unit tests + non-invasive runtime smoke are all possible.
2. **`cargo-xwin` 0.25.0 installed in WSL (secondary).**
   `cargo xwin check|clippy|build --target x86_64-pc-windows-msvc` compiles
   the full workspace (incl. ring/gpui build scripts via bundled clang-cl +
   downloaded MSVC CRT/SDK) with nothing needed on the Windows side. Use for
   quick iteration; native host build is the gate.
3. **CI:** add a `windows-latest` job (native `cargo check`, `clippy`,
   unit tests — display-gated tests skip headless). SSH remote means
   workflow-file pushes are unrestricted. Upgrade the existing
   informational `check-windows` leg once the real runner lands.

## Leg decomposition (mirrors `computer/linux/`)

`WindowsComputer` composing optional legs behind `ComputerCaps`, same
shape as `LinuxComputer`:

| Leg | Crate | Surface verified in vendored source |
|---|---|---|
| Capture | `xcap 0.10.1` (`windows/` backend) | `impl_monitor.rs`: `Monitor::all()` via `EnumDisplayMonitors`, `capture_image()`/`capture_region()`; capture.rs dispatches `wgc` feature → `wgc::capture_monitor`, else DXGI+GDI. Our dep has default features (no `wgc`) → DXGI/GDI path, adequate. |
| Input | `enigo 0.6.1` (`win/` backend) | SendInput; same `Input` trait impl as x11rb leg — `act()` pattern reuses `resolve.rs` unchanged. |
| InputEvents | `rdev 0.5.3` (`windows/listen.rs`) | `WH_KEYBOARD_LL`+`WH_MOUSE_LL` hooks, same `listen(cb)` API → same `ChordTracker`+`RdevInputEvents` wrapper can be shared (see caveat below). |
| Ax | `uiautomation 0.26` (already target-dep) | `UIAutomation::new()`, `get_root_element`, `element_from_point`, `create_tree_walker`/`filter_tree_walker`, build-cache variants (batching exists — use `*_build_cache` to avoid IPC-slow naive walks per substrate research). `xa11y-windows 0.16.4` also exists as locator-style alternative — decision cluster. |

`diff.rs`/`resolve.rs`/`safety` are platform-agnostic — reused as-is.
`computer/mod.rs` already carries the `#[cfg(windows)] pub mod windows {}`
stub at the right seam (line 242).

## GPUI on Windows (bar + overlay parity)

`gpui_platform_windows 0.3.0`:
- `WindowKind::PopUp` → `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, `dwstyle = 0`
  (window.rs:501) — always-on-top unmanaged popup, the X11
  override_redirect analog. Bar + overlay windows port directly.
- `WindowBackgroundAppearance::Transparent` handled in
  `set_background_appearance` (window.rs:947) — overlay transparency works.
- **No `set_input_region` / click-through** → Win32 equivalent is
  `SetWindowLongPtrW(GWL_EXSTYLE)` with `WS_EX_LAYERED|WS_EX_TRANSPARENT`
  (+ `WS_EX_NOACTIVATE|WS_EX_TOOLWINDOW`) on the HWND from
  `HasWindowHandle`/`raw_window_handle()`. Small `windows::Win32` helper
  (`windows` crate already in tree via uiautomation).
- Bar shell code is `#[cfg(target_os = "linux")]`-gated throughout
  `main.rs`/`ui/` — ungating to `not(macos)` + platform-correct legs is the
  bulk of the UI work; `QuitMode::Explicit`, summon/activate, remove_window
  are cross-platform GPUI APIs.

## Constraint findings

- **Virtual-screen coords.** Windows monitors live in a virtual coordinate
  space where secondary displays can be **negative**. `Point { x: i32,
  y: i32, display_id: u32 }` already handles this — but `resolve.rs`
  containment checks must not clamp to `>= 0`, and `display_id` semantics
  (xcap monitor index) should match Linux behavior.
- **Injected events are indistinguishable.** rdev's LL hooks do NOT expose
  `LLKHF_INJECTED` — our own `SendInput` actuations arrive identically to
  user input. `ActuationLog` suppression (WI-0005, suppression precedes
  chord tracking) is load-bearing here; the Windows InputEvents leg must
  share the tracker+log design, not a fresh hook impl.
- **Integrity levels.** `SendInput` cannot inject into elevated windows
  unless `uiAccess=true` + Authenticode-signed + run from Program Files.
  Decision: document limitation, no uiAccess (signing story is WI-0015).
  UIA Invoke patterns reach some elevated-adjacent cases as fallback.
- **Permissions.** No prompts at same integrity — no TCC-style gating.
  SmartScreen reputation on unsigned releases → WI-0015 signing.
- **Display-gated tests.** Same `OXDIVE_TEST_DISPLAY` convention; on the
  host they execute on Jesse's live desktop — keep them non-invasive
  (capture/construct probes yes; real input injection = a deliberately
  separate env flag).

## Decision queue for brainstorm/ADR

1. **Ax leg impl** — raw `uiautomation` (recommended: dep already present,
   build-cache batching, full control over `AxSelector` semantics) vs
   `xa11y-windows` (locator API closer to our selector model, extra dep).
2. **Scope: bar+overlay un-gating in WI-0011** (recommended yes — the
   substrate alone leaves a non-runnable bin on Windows; GPUI PopUp path is
   verified) vs defer to a follow-on WI.
3. **Click-through mechanism** — exstyle helper via `windows` crate
   (recommended) vs GPUI upstream patch (slower, upstream risk).
4. **Verification gate** — native host build via interop as the ship gate
   (recommended) with cargo-xwin for iteration; `windows-latest` CI job
   added in this WI.
5. **InputEvents injection-blindness** — share ChordTracker via extracted
   common module (recommended) vs duplicate per-OS.

## Spec consulted

- `context/specs/computer-substrate-on-linux-x11-capture-input-ho.md`
  (the substrate contract this WI mirrors — legs, caps, probe pattern,
  env-gated tests)
- `context/specs/overlay-annotations-agent-cursor-indicator.md`
  (overlay windows are the click-through consumers)
- `context/specs/floating-bar-ui-summon-prompt-field-session-view.md`
  (bar shell topology; un-gating question rides on it)
