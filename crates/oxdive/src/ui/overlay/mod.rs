//! WI-0003 overlay surface — scene model (pure data), `GpuiOverlay`
//! channel handle, per-display windows.

pub mod handle;
pub mod scene;
#[cfg(target_os = "linux")]
pub mod window;

#[cfg(target_os = "linux")]
pub mod view;

pub use handle::GpuiOverlay;
