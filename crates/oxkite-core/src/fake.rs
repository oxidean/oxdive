//! Test doubles — the seam for executor, gate, and provider-loop tests.
//! Feature `test-support` only; never in release builds.
//! See `context/decisions/executor-dispatch.md`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use crate::action::{Action, ActionBatch, AnnotateArgs, Target};
use crate::computer::{Computer, ComputerCaps, Observation, ObserveHint, Outcome};
use crate::overlay::Overlay;

/// Scripted-observation + journaled-act [`Computer`]. Clone-cheap
/// (`Arc` internals) so a test keeps a handle after handing one to the
/// executor.
#[derive(Clone, Default)]
pub struct FakeComputer {
    inner: Arc<FakeInner>,
}

#[derive(Default)]
struct FakeInner {
    caps: Mutex<ComputerCaps>,
    observations: Mutex<VecDeque<crate::Result<Observation>>>,
    journal: Mutex<Vec<Action>>,
    /// Each `act` call pops one scripted batch response; empty → per-action Ok.
    scripted_acts: Mutex<VecDeque<Result<Vec<Outcome>, String>>>,
    /// `focused_app` answer — `None` (unknown) unless a test sets one.
    focused_app: Mutex<Option<String>>,
}

impl FakeComputer {
    /// Empty fake — reports full capabilities by default so tests opt
    /// OUT of caps rather than opt in.
    pub fn new() -> Self {
        let f = Self::default();
        f.set_caps(ComputerCaps {
            capture: true,
            input_pointer: true,
            input_keyboard: true,
            ax: true,
            overlay: true,
            global_hotkey: true,
        });
        f
    }

    /// Override the capability set (Wayland-degradation tests).
    pub fn set_caps(&self, caps: ComputerCaps) {
        *self.inner.caps.lock().expect("fake mutex poisoned") = caps;
    }

    /// Queue an observation returned by the next `observe` call.
    pub fn push_observation(&self, obs: Observation) {
        self.inner
            .observations
            .lock()
            .expect("fake mutex poisoned")
            .push_back(Ok(obs));
    }

    /// Queue an observation error.
    pub fn push_observe_error(&self, msg: impl Into<String>) {
        self.inner
            .observations
            .lock()
            .unwrap()
            .push_back(Err(crate::Error::Substrate(msg.into())));
    }

    /// Make the next `act` call fail wholesale.
    pub fn push_act_error(&self, msg: impl Into<String>) {
        self.inner
            .scripted_acts
            .lock()
            .unwrap()
            .push_back(Err(msg.into()));
    }

    /// Queue a scripted per-batch outcome list for the next `act` call.
    pub fn push_act_outcomes(&self, outcomes: Vec<Outcome>) {
        self.inner
            .scripted_acts
            .lock()
            .unwrap()
            .push_back(Ok(outcomes));
    }

    /// Set the focused-app identity `focused_app()` reports — grant-
    /// keying tests set one; default `None` exercises the `*` degrade.
    pub fn set_focused_app(&self, app: Option<&str>) {
        *self.inner.focused_app.lock().expect("fake mutex poisoned") = app.map(str::to_string);
    }

    /// Every action the substrate was asked to execute, in order.
    pub fn journal(&self) -> Vec<Action> {
        self.inner
            .journal
            .lock()
            .expect("fake mutex poisoned")
            .clone()
    }
}

#[async_trait]
impl Computer for FakeComputer {
    async fn observe(&self, _hint: ObserveHint) -> crate::Result<Observation> {
        self.inner
            .observations
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                Ok(Observation {
                    frame: None,
                    ax: None,
                    displays: Vec::new(),
                    warnings: Vec::new(),
                })
            })
    }

    async fn focused_app(&self) -> Option<String> {
        self.inner
            .focused_app
            .lock()
            .expect("fake mutex poisoned")
            .clone()
    }

    async fn act(&self, batch: &ActionBatch) -> crate::Result<Vec<Outcome>> {
        self.inner
            .journal
            .lock()
            .unwrap()
            .extend(batch.actions.iter().cloned());
        match self
            .inner
            .scripted_acts
            .lock()
            .expect("fake mutex poisoned")
            .pop_front()
        {
            Some(Err(msg)) => Err(crate::Error::Substrate(msg)),
            Some(Ok(outcomes)) => Ok(outcomes),
            None => Ok(batch
                .actions
                .iter()
                .enumerate()
                .map(|(index, _)| Outcome {
                    index,
                    ok: true,
                    error: None,
                    diff: None,
                    data: None,
                })
                .collect()),
        }
    }

    fn capabilities(&self) -> ComputerCaps {
        *self.inner.caps.lock().expect("fake mutex poisoned")
    }
}

/// Journaling [`Overlay`] — records op names in call order.
#[derive(Clone, Default)]
pub struct FakeOverlay {
    calls: Arc<Mutex<Vec<&'static str>>>,
}

impl FakeOverlay {
    /// Empty fake.
    pub fn new() -> Self {
        Self::default()
    }

    /// Op names in call order ("annotate", "clear", "emphasize").
    pub fn calls(&self) -> Vec<&'static str> {
        self.calls.lock().expect("fake mutex poisoned").clone()
    }
}

#[async_trait]
impl Overlay for FakeOverlay {
    async fn annotate(&self, _args: &AnnotateArgs) -> crate::Result<()> {
        self.calls
            .lock()
            .expect("fake mutex poisoned")
            .push("annotate");
        Ok(())
    }
    async fn clear(&self) -> crate::Result<()> {
        self.calls
            .lock()
            .expect("fake mutex poisoned")
            .push("clear");
        Ok(())
    }
    async fn emphasize(&self, _target: &Target) -> crate::Result<()> {
        self.calls
            .lock()
            .expect("fake mutex poisoned")
            .push("emphasize");
        Ok(())
    }
}
