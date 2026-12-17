//! oxkite contract crate.
//!
//! Carries the canonical action protocol (`action`), the desktop-substrate
//! contract (`computer`), the agent-provider SPI (`provider`), the action
//! dispatcher (`executor`), the annotation surface contract (`overlay`),
//! and test doubles (`fake`, behind `test-support`). Nothing in this crate
//! may depend on an OS-specific or UI library — see
//! `context/decisions/crate-topology.md`.

#![warn(missing_docs)]

/// The crate's error type — typed so implementers can match on failure
/// layers; `Other` preserves anyhow ergonomics via `#[from]`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Transport-level failure (HTTP, stdio, WebRTC, ...).
    #[error("transport: {0}")]
    Transport(String),
    /// Provider-side failure (model, session, auth).
    #[error("provider: {0}")]
    Provider(String),
    /// Substrate-side failure (capture, input, AX).
    #[error("substrate: {0}")]
    Substrate(String),
    /// The backend cannot perform the requested operation.
    #[error("unsupported: {0}")]
    Unsupported(String),
    /// Anything else.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

/// Convenience alias.
pub type Result<T> = std::result::Result<T, Error>;

pub mod action;
pub mod computer;
pub mod executor;
pub mod overlay;
pub mod provider;
pub mod safety;
pub mod session_mode;

pub use session_mode::SessionMode;

#[cfg(feature = "test-support")]
pub mod fake;
