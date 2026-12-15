// OxDive — cross-platform desktop agent (provider-agnostic SkyDive).
// Wiring only: module map per `context/decisions/crate-topology.md`.

mod computer;
mod mcp;
mod provider;
mod session;
mod ui;

fn main() {
    ui::run_bar_placeholder();
}
