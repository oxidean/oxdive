//! WI-0004 floating bar — summonable prompt + session view.
//! `BarState`/`PromptDoc` are pure models; `BarUiSink` is the
//! `UiSink` bridge; `open_shell` wires the App-side pieces.

pub mod input;
pub mod sink;
pub mod state;

#[cfg(target_os = "linux")]
pub mod shell;
#[cfg(target_os = "linux")]
pub mod view;
