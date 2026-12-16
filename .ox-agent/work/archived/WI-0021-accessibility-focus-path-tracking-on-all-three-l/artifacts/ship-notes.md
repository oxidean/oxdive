# WI-0021 ship notes — accessibility focus-path tracking

## Release note
`AxTree.focus_path` is now populated on all three AX legs (AT-SPI,
UIA, macOS): the ancestor role chain from the accessible root down to
the focused element, in the same lowercase form `AxSelector.path`
consumes. Providers now emit the focused path through `ax_text()` with
zero wire changes.

## Rollout evidence
- AT-SPI: two-tier bounded query (per-app `get_state` scan + CollectionProxy
  `State::Focused` match + parent chain, all under IPC_TIMEOUT); 5 hermetic
  tests green.
- UIA: `get_focused_element` + bounded parent walk on the worker thread;
  `cargo xwin check` green.
- macOS: xa11y `focused_app()` + `[focused=true]` element tier + parent
  chain with `cap_with_app` normalize; syntax + grammar verified.
- Live degrade on WSLg: session completes with `focus_path: None`.
- Gates: test/clippy/fmt/deny all clean.

## Rollback
Revert `9ce3318` + `80f90c9`. `focus_path` returns to its prior
always-`None` state; no consumers exist yet, so rollback is zero-risk.
