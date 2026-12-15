//! Canonical action schema tests (WI-0001, spec §Action schema).
//! Red-first: these reference `oxdive_core::action` types.

use oxdive_core::action::*;

fn round_trip(a: &Action) -> Action {
    let json = serde_json::to_string(a).unwrap();
    serde_json::from_str(&json).unwrap()
}

#[test]
fn observation_actions_round_trip() {
    for a in [Action::Screenshot, Action::CursorPosition] {
        assert_eq!(round_trip(&a), a);
    }
    let w = Action::Wait { ms: 250 };
    assert_eq!(round_trip(&w), w);
}

#[test]
fn pointer_actions_carry_point_target() {
    let a = Action::LeftClick(PointerArgs {
        target: Target::Point {
            display_id: 0,
            x: 100,
            y: 200,
        },
        consequential: false,
    });
    let json = serde_json::to_value(&a).unwrap();
    assert_eq!(json["action"], "left_click");
    assert_eq!(json["target"]["x"], 100);
    assert_eq!(round_trip(&a), a);
}

#[test]
fn pointer_actions_carry_ax_target() {
    let a = Action::RightClick(PointerArgs {
        target: Target::Ax(AxSelector {
            role: "button".into(),
            name: Some("Save".into()),
            path: None,
            bounds_hint: None,
        }),
        consequential: true,
    });
    assert_eq!(round_trip(&a), a);
    assert!(a.consequential());
}

#[test]
fn drag_and_scroll_round_trip() {
    let d = Action::Drag(DragArgs {
        from: Target::Point {
            display_id: 0,
            x: 0,
            y: 0,
        },
        to: Target::Point {
            display_id: 0,
            x: 50,
            y: 50,
        },
        path: None,
        consequential: false,
    });
    let s = Action::Scroll(ScrollArgs {
        target: None,
        dx: 0,
        dy: -3,
        consequential: false,
    });
    assert_eq!(round_trip(&d), d);
    assert_eq!(round_trip(&s), s);
}

#[test]
fn key_accepts_combo_string() {
    // Tolerant form: "key" field containing a "+"-joined combo.
    let v = serde_json::json!({"action": "key", "key": "ctrl+shift+t"});
    let a: Action = serde_json::from_value(v).unwrap();
    match a {
        Action::Key(k) => {
            assert_eq!(k.key, "t");
            assert_eq!(k.modifiers, vec![Modifier::Ctrl, Modifier::Shift]);
        }
        other => panic!("expected Key, got {other:?}"),
    }
}

#[test]
fn key_explicit_modifiers_round_trip() {
    let a = Action::Key(KeyArgs {
        key: "enter".into(),
        modifiers: vec![Modifier::Meta],
        consequential: true,
    });
    assert_eq!(round_trip(&a), a);
    assert!(a.consequential());
}

#[test]
fn overlay_actions_round_trip() {
    let a = Action::Annotate(AnnotateArgs {
        kind: AnnotateKind::Circle,
        target: Target::Point {
            display_id: 0,
            x: 10,
            y: 20,
        },
        ttl_ms: Some(4000),
        text: Some("here".into()),
    });
    assert_eq!(round_trip(&a), a);
    assert!(!a.consequential());
    for b in [
        Action::ClearAnnotations,
        Action::PointerEmphasis(PointerArgs {
            target: Target::Point {
                display_id: 1,
                x: 5,
                y: 5,
            },
            consequential: false,
        }),
    ] {
        assert_eq!(round_trip(&b), b);
    }
}

#[test]
fn control_actions() {
    let ask = Action::AskUser {
        question: "which file?".into(),
    };
    let perm = Action::RequestPermission {
        reason: "sends email".into(),
    };
    let done = Action::Done {
        summary: "finished".into(),
    };
    assert_eq!(round_trip(&ask), ask);
    assert!(perm.consequential()); // always consequential per spec
    assert_eq!(round_trip(&done), done);
    assert!(!done.consequential());
}

#[test]
fn unknown_action_tolerated() {
    let v = serde_json::json!({"action": "teleport", "where": "mars"});
    let a: Action = serde_json::from_value(v).unwrap();
    assert_eq!(a, Action::Unknown);
}

#[test]
fn batch_envelope_round_trip() {
    let b = ActionBatch {
        schema_version: 1,
        actions: vec![
            Action::Screenshot,
            Action::LeftClick(PointerArgs {
                target: Target::Point {
                    display_id: 0,
                    x: 1,
                    y: 2,
                },
                consequential: false,
            }),
            Action::Done {
                summary: "ok".into(),
            },
        ],
    };
    let json = serde_json::to_string(&b).unwrap();
    let back: ActionBatch = serde_json::from_str(&json).unwrap();
    assert_eq!(back, b);
}

#[test]
fn emitted_json_schema_is_oneof_with_discriminator() {
    let schema = schemars::schema_for!(Action);
    let v = serde_json::to_value(&schema).unwrap();
    // Internally-tagged serde enums emit oneOf; every arm requires "action".
    let one_of = v.get("oneOf").or_else(|| v["$defs"]["Action"].get("oneOf"));
    let one_of = one_of.expect("schema must be oneOf").as_array().unwrap();
    assert!(
        one_of.len() >= 15,
        "expected >=15 variants, got {}",
        one_of.len()
    );
    for arm in one_of {
        let required = arm["required"].as_array().cloned().unwrap_or_default();
        assert!(
            required.iter().any(|r| r == "action"),
            "variant arm missing 'action' discriminator: {arm}"
        );
    }
}
