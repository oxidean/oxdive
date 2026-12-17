//! Executor dispatch + FakeComputer tests (WI-0001, spec §Executor).
//! Exercises batch ordering, stop-at-consequential, overlay routing,
//! and the fake's journal fidelity.

#![cfg(feature = "test-support")]

use oxkite_core::action::*;
use oxkite_core::executor::{ExecRecord, Executor};
use oxkite_core::fake::{FakeComputer, FakeOverlay};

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
async fn interleaved_batch_preserves_order_and_indexes() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        Action::Annotate(AnnotateArgs {
            kind: AnnotateKind::Circle,
            target: Target::Point {
                display_id: 0,
                x: 0,
                y: 0,
            },
            ttl_ms: None,
            text: None,
        }),
        click(1, 1, false),
        Action::ClearAnnotations,
        click(2, 2, false),
    ]);
    let records = exec.run_batch(&b).await;
    // Every record answers its own batch index.
    for (i, r) in records.iter().enumerate() {
        assert_eq!(r.index(), i, "record {i} misattributed");
    }
    assert_eq!(overlay.calls(), vec!["annotate", "clear"]);
    // Order: annotate, click, clear, click — computer journal keeps
    // substrate order, overlay journal keeps overlay order.
    assert_eq!(computer.journal().len(), 2);
}

#[tokio::test]
async fn short_outcome_list_fails_safe_not_panics() {
    let computer = FakeComputer::new();
    // Script 1 outcome for a 2-action segment.
    computer.push_act_outcomes(vec![oxkite_core::computer::Outcome {
        index: 0,
        ok: true,
        error: None,
        diff: None,
        data: None,
    }]);
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![click(0, 0, false), click(1, 1, false)]);
    let records = exec.run_batch(&b).await;
    assert_eq!(records.len(), 2);
    assert!(matches!(records[0], ExecRecord::Executed { ok: true, .. }));
    match &records[1] {
        ExecRecord::Executed { ok, error, .. } => {
            assert!(!ok);
            assert!(error.as_deref().unwrap_or("").contains("no outcome"));
        }
        other => panic!("expected Executed, got {other:?}"),
    }
}

#[tokio::test]
async fn out_of_range_outcome_index_cannot_clobber() {
    let computer = FakeComputer::new();
    // Backend lies: reports index 99 then a bogus error for index 0.
    computer.push_act_outcomes(vec![
        oxkite_core::computer::Outcome {
            index: 99,
            ok: true,
            error: None,
            diff: None,
            data: None,
        },
        oxkite_core::computer::Outcome {
            index: 0,
            ok: false,
            error: Some("bogus".into()),
            diff: None,
            data: None,
        },
    ]);
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        Action::Annotate(AnnotateArgs {
            kind: AnnotateKind::Pointer,
            target: Target::Point {
                display_id: 0,
                x: 1,
                y: 1,
            },
            ttl_ms: None,
            text: None,
        }),
        click(7, 7, false),
    ]);
    let records = exec.run_batch(&b).await;
    // Positional mapping: outcome[0]→click regardless of its index:99.
    assert!(matches!(records[0], ExecRecord::Executed { ok: true, .. }));
    // outcome[1] is extra (only 1 substrate action) → dropped, click keeps
    // its real result — the bogus error lands on... wait: outcomes map
    // positionally to SUBMITTED actions; outcome[0] answers the click.
    // The bogus second outcome is dropped.
    assert!(matches!(records[1], ExecRecord::Executed { ok: true, .. }));
}

#[tokio::test]
async fn control_actions_never_reach_substrate() {
    let computer = FakeComputer::new();
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        click(0, 0, false),
        Action::AskUser {
            question: "which?".into(),
        },
        Action::Done {
            summary: "all set".into(),
        },
    ]);
    let records = exec.run_batch(&b).await;
    assert!(matches!(records[0], ExecRecord::Executed { ok: true, .. }));
    assert!(matches!(records[1], ExecRecord::Control { .. }));
    assert!(matches!(records[2], ExecRecord::Control { .. }));
    assert_eq!(
        computer.journal().len(),
        1,
        "only the click reached the substrate"
    );
}

#[tokio::test]
async fn substrate_error_maps_to_all_pending_slots() {
    let computer = FakeComputer::new();
    computer.push_act_error("backend exploded");
    let overlay = FakeOverlay::new();
    let exec = Executor::new(computer.clone(), overlay.clone());
    let b = batch(vec![
        click(0, 0, false),
        Action::ClearAnnotations,
        click(1, 1, false),
    ]);
    let records = exec.run_batch(&b).await;
    // First click's segment errored; annotate-clear succeeded; second click
    // is a separate segment AFTER the clear — its act call hits the
    // default scripted path (queue empty → Ok).
    assert!(matches!(records[0], ExecRecord::Executed { ok: false, .. }));
    assert!(matches!(records[1], ExecRecord::Executed { ok: true, .. }));
    assert!(matches!(records[2], ExecRecord::Executed { ok: true, .. }));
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
            assert_eq!(
                error.as_deref(),
                Some("substrate: simulated backend failure")
            );
        }
        other => panic!("expected Executed, got {other:?}"),
    }
}
