//! WI-0003 overlay surface — scene model (pure data), `GpuiOverlay`
//! channel handle, per-display windows.

pub mod handle;
pub mod scene;
#[cfg(not(target_os = "macos"))]
pub mod window;

#[cfg(not(target_os = "macos"))]
pub mod view;

pub use handle::GpuiOverlay;
