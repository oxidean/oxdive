# WI-0025 plan

S1. `InputLeg` enum + `input_ladder` pure table in wayland_wlr.rs;
    `pick_input` walks it (Wlr → WlrInput::new, Portal → bus-guarded
    PortalInput::new); doc note on pointer_pos limit. Unit tests: all
    compositor×bus cells.
S2. mod.rs events arm: gate on `probe.has_session_bus` (warn + None).
    Unit test via from_probe? — from_probe is private; test the guard
    shape via capabilities on injected probe (computer() test helper
    exists in degrade_tests — replicate probe shape).
S3. Gates + commit.
