//! Executor dispatch + FakeComputer tests (WI-0001, spec §Executor).
//! Exercises batch ordering, stop-at-consequential, overlay routing,
//! and the fake's journal fidelity.

#![cfg(feature = "test-support")]

use oxdive_core::action::*;
use oxdive_core::executor::{ExecRecord, Executor};
use oxdive_core::fake::{FakeComputer, FakeOverlay};

fn click(x: i32, y: i32, consequential: bool) -> Action {
    Action::LeftClick(PointerArgs {
        target: Target::Point {
            display_id: 0,
            x,
            y,
        },
        consequential,
    })
}

fn batch(actions: Vec<Action>) -> ActionBatch {
    ActionBatch {
        schema_version: SCHEMA_VERSION,
        actions,
    }
}

#[tokio::test]
async fn batch_executes_in_order_and_journals() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        Action::Screenshot,
        click(10, 10, false),
        Action::Type(TypeArgs {
            text: "hi".into(),
            consequential: false,
        }),
    ]);
    let records = exec.run_batch(&b).await;
    assert!(
        records
            .iter()
            .all(|r| matches!(r, ExecRecord::Executed { ok: true, .. }))
    );
    let journal = computer.journal();
    assert_eq!(journal.len(), 3, "all actions journaled by fake computer");
    assert!(matches!(journal[1], Action::LeftClick(_)));
}

#[tokio::test]
async fn overlay_variants_route_to_overlay_not_computer() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        Action::Annotate(AnnotateArgs {
            kind: AnnotateKind::Circle,
            target: Target::Point {
                display_id: 0,
                x: 5,
                y: 5,
            },
            ttl_ms: None,
            text: None,
        }),
        click(1, 1, false),
        Action::ClearAnnotations,
    ]);
    exec.run_batch(&b).await;
    assert_eq!(overlay.calls(), vec!["annotate", "clear"]);
    let journal = computer.journal();
    assert_eq!(journal.len(), 1, "only the click reached the computer");
}

#[tokio::test]
async fn stops_at_first_consequential_action() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        click(0, 0, false),
        click(9, 9, true),  // consequential — index 1
        click(5, 5, false), // never executes
    ]);
    let records = exec.run_batch(&b).await;
    assert_eq!(records.len(), 3);
    assert!(matches!(records[0], ExecRecord::Executed { ok: true, .. }));
    assert!(matches!(
        records[1],
        ExecRecord::NeedsReview { index: 1, .. }
    ));
    assert!(matches!(
        records[2],
        ExecRecord::NeedsReview { index: 2, .. }
    ));
    assert_eq!(computer.journal().len(), 1, "tail never executed");
}

#[tokio::test]
async fn request_permission_is_always_consequential() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![Action::RequestPermission {
        reason: "sends".into(),
    }]);
    let records = exec.run_batch(&b).await;
    assert!(matches!(records[0], ExecRecord::NeedsReview { .. }));
    assert!(computer.journal().is_empty());
}

#[tokio::test]
async fn unknown_action_fails_safely() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![Action::Unknown]);
    let records = exec.run_batch(&b).await;
    assert!(matches!(records[0], ExecRecord::Executed { ok: false, .. }));
}

#[tokio::test]
async fn fake_reports_scripted_outcomes_and_errors() {
    let computer = FakeComputer::new();
    computer.push_act_error("simulated backend failure");
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![click(0, 0, false)]);
    let records = exec.run_batch(&b).await;
    match &records[0] {
        ExecRecord::Executed { ok, error, .. } => {
            assert!(!ok);
            assert_eq!(error.as_deref(), Some("simulated backend failure"));
        }
        other => panic!("expected Executed, got {other:?}"),
    }
}
