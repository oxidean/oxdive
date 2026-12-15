// OxDive — cross-platform desktop agent (provider-agnostic SkyDive).
// Wiring only: module map per `context/decisions/crate-topology.md`.

mod computer;
mod mcp;
mod provider;
mod session;
mod ui;

fn main() {
    // OXDIVE_PROBE=1 — print the detected substrate capabilities and
    // exit. Manual debugging aid until WI-0004 wires the real shell.
    #[cfg(target_os = "linux")]
    if std::env::var_os("OXDIVE_PROBE").is_some() {
        use oxdive_core::computer::Computer;
        let c = computer::LinuxComputer::detect();
        eprintln!("caps: {:?}", c.capabilities());
        eprintln!("pointer: {:?}", c.pointer_pos());
        eprintln!("input-events leg: {}", c.input_events().is_some());
        return;
    }
    ui::run_bar_placeholder();
}
