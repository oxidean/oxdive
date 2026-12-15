//! OxDive contract crate.
//!
//! Carries the canonical action protocol (`action`), the desktop-substrate
//! contract (`computer`), the agent-provider SPI (`provider`), the action
//! dispatcher (`executor`), the annotation surface contract (`overlay`),
//! and test doubles (`fake`, behind `test-support`). Nothing in this crate
//! may depend on an OS-specific or UI library — see
//! `context/decisions/crate-topology.md`.

#![warn(missing_docs)]

pub mod action;
pub mod computer;
pub mod executor;
pub mod overlay;
pub mod provider;

#[cfg(feature = "test-support")]
pub mod fake;
