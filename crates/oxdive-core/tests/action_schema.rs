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
fn remaining_variants_round_trip() {
    let cases = vec![
        Action::DoubleClick(PointerArgs {
            target: Target::Point {
                display_id: 0,
                x: 3,
                y: 4,
            },
            consequential: false,
        }),
        Action::MiddleClick(PointerArgs {
            target: Target::Ax(AxSelector {
                role: "link".into(),
                name: None,
                path: None,
                bounds_hint: None,
            }),
            consequential: false,
        }),
        Action::Move(PointerArgs {
            target: Target::Point {
                display_id: 2,
                x: 400,
                y: 300,
            },
            consequential: false,
        }),
        Action::Type(TypeArgs {
            text: "héllo → wörld".into(),
            consequential: true,
        }),
    ];
    assert!(cases[3].consequential());
    for a in &cases {
        assert_eq!(round_trip(a), *a);
    }
}

#[test]
fn merged_payload_prefers_ax_selector() {
    // A payload carrying both selector fields and stray x/y resolves to
    // the Ax target — the selector is the more specific signal.
    let v = serde_json::json!({
        "action": "left_click",
        "target": {"role": "button", "name": "Save", "x": 10, "y": 20}
    });
    let a: Action = serde_json::from_value(v).unwrap();
    match a {
        Action::LeftClick(p) => assert!(matches!(p.target, Target::Ax(_))),
        other => panic!("expected LeftClick, got {other:?}"),
    }
    // Coords-only still parses as Point.
    let v2 = serde_json::json!({
        "action": "left_click",
        "target": {"x": 10, "y": 20}
    });
    let a2: Action = serde_json::from_value(v2).unwrap();
    match a2 {
        Action::LeftClick(p) => assert_eq!(
            p.target,
            Target::Point {
                display_id: 0,
                x: 10,
                y: 20
            }
        ),
        other => panic!("expected LeftClick, got {other:?}"),
    }
}

#[test]
fn key_edge_cases() {
    // "+" alone is the literal plus key.
    let v = serde_json::json!({"action": "key", "key": "+"});
    match serde_json::from_value::<Action>(v).unwrap() {
        Action::Key(k) => {
            assert_eq!(k.key, "+");
            assert!(k.modifiers.is_empty());
        }
        other => panic!("expected Key, got {other:?}"),
    }
    // "ctrl+" stays a literal key, not an empty-key combo.
    let v2 = serde_json::json!({"action": "key", "key": "ctrl+"});
    match serde_json::from_value::<Action>(v2).unwrap() {
        Action::Key(k) => assert_eq!(k.key, "ctrl+"),
        other => panic!("expected Key, got {other:?}"),
    }
    // Empty key rejected.
    let v3 = serde_json::json!({"action": "key", "key": ""});
    assert!(serde_json::from_value::<Action>(v3).is_err());
}

#[test]
fn emitted_schema_requires_per_variant_fields() {
    let schema = schemars::schema_for!(Action);
    let v = serde_json::to_value(&schema).unwrap();
    let defs = &v["$defs"];
    let one_of = v.get("oneOf").or_else(|| v["$defs"]["Action"].get("oneOf"));
    let one_of = one_of.unwrap().as_array().unwrap();
    // Variant arm for `tag`, with its $ref resolved into the defs table.
    let arm_required = |tag: &str| -> Vec<String> {
        for arm in one_of {
            let props = &arm["properties"]["action"];
            if props["const"] == tag {
                let mut required: Vec<String> = arm["required"]
                    .as_array()
                    .map(|r| {
                        r.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                // Newtype-variant arms $ref the payload def — merge its required.
                if let Some(r) = arm["$ref"].as_str() {
                    let name = r.strip_prefix("#/$defs/").unwrap_or(r);
                    if let Some(req) = defs[name]["required"].as_array() {
                        required.extend(req.iter().filter_map(|x| x.as_str().map(String::from)));
                    }
                }
                return required;
            }
        }
        panic!("no arm for action {tag}");
    };
    assert!(arm_required("wait").contains(&"ms".to_string()));
    assert!(arm_required("key").contains(&"key".to_string()));
    assert!(arm_required("left_click").contains(&"target".to_string()));
    // WI-0020 (`done-wire-ergonomics` ADR): `summary` is wire-optional —
    // a bare `{"action":"done"}` is valid. Pin the inverse: it must NOT
    // appear in `required`, or strict-schema providers would reject the
    // bare form we deliberately accept.
    assert!(!arm_required("done").contains(&"summary".to_string()));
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

// WI-0007 S1 — SessionMode + actuation classifier/target accessor.

#[test]
fn session_mode_defaults_to_do_and_is_copy() {
    let m = oxdive_core::SessionMode::default();
    assert_eq!(m, oxdive_core::SessionMode::Do);
    let copied = m;
    assert_eq!(copied, oxdive_core::SessionMode::Do);
    let g = oxdive_core::SessionMode::Guide;
    assert_ne!(g, m);
}

#[test]
fn session_mode_serde_snake_case() {
    let g = serde_json::to_string(&oxdive_core::SessionMode::Guide).unwrap();
    assert_eq!(g, "\"guide\"");
    let back: oxdive_core::SessionMode = serde_json::from_str("\"do\"").unwrap();
    assert_eq!(back, oxdive_core::SessionMode::Do);
}

#[test]
fn is_actuation_partitions_variants() {
    use oxdive_core::action::*;
    let pt = Target::Point {
        display_id: 0,
        x: 1,
        y: 2,
    };
    let ptr = PointerArgs {
        target: pt.clone(),
        consequential: false,
    };
    for a in [
        Action::LeftClick(ptr.clone()),
        Action::RightClick(ptr.clone()),
        Action::DoubleClick(ptr.clone()),
        Action::MiddleClick(ptr.clone()),
        Action::Move(ptr.clone()),
        Action::Drag(DragArgs {
            from: pt.clone(),
            to: pt.clone(),
            path: None,
            consequential: false,
        }),
        Action::Scroll(ScrollArgs {
            target: Some(pt.clone()),
            dx: 0,
            dy: -3,
            consequential: false,
        }),
        Action::Type(TypeArgs {
            text: "hi".into(),
            consequential: false,
        }),
        Action::Key(KeyArgs {
            key: "enter".into(),
            modifiers: vec![],
            consequential: false,
        }),
    ] {
        assert!(a.is_actuation(), "{a:?} must be actuation");
    }
    for a in [
        Action::Annotate(AnnotateArgs {
            kind: AnnotateKind::Pointer,
            target: pt.clone(),
            ttl_ms: None,
            text: None,
        }),
        Action::ClearAnnotations,
        Action::PointerEmphasis(PointerArgs {
            target: pt.clone(),
            consequential: true,
        }),
        Action::AskUser {
            question: "q?".into(),
        },
        Action::RequestPermission { reason: "r".into() },
        Action::Done {
            summary: "s".into(),
        },
        Action::Screenshot,
        Action::CursorPosition,
        Action::Wait { ms: 5 },
        Action::Unknown,
    ] {
        assert!(!a.is_actuation(), "{a:?} must not be actuation");
    }
}

#[test]
fn target_accessor_covers_pointing_variants() {
    use oxdive_core::action::*;
    let pt = Target::Point {
        display_id: 0,
        x: 7,
        y: 9,
    };
    assert_eq!(
        Action::LeftClick(PointerArgs {
            target: pt.clone(),
            consequential: false
        })
        .target(),
        Some(&pt)
    );
    assert_eq!(
        Action::Move(PointerArgs {
            target: pt.clone(),
            consequential: false
        })
        .target(),
        Some(&pt)
    );
    assert_eq!(
        Action::PointerEmphasis(PointerArgs {
            target: pt.clone(),
            consequential: false
        })
        .target(),
        Some(&pt)
    );
    assert_eq!(
        Action::Annotate(AnnotateArgs {
            kind: AnnotateKind::Circle,
            target: pt.clone(),
            ttl_ms: None,
            text: None
        })
        .target(),
        Some(&pt)
    );
    // Drag anchors at its origin.
    assert_eq!(
        Action::Drag(DragArgs {
            from: pt.clone(),
            to: Target::Point {
                display_id: 0,
                x: 1,
                y: 1
            },
            path: None,
            consequential: false
        })
        .target(),
        Some(&pt)
    );
    // Scroll's optional target.
    assert_eq!(
        Action::Scroll(ScrollArgs {
            target: None,
            dx: 0,
            dy: 1,
            consequential: false
        })
        .target(),
        None
    );
    assert_eq!(
        Action::Scroll(ScrollArgs {
            target: Some(pt.clone()),
            dx: 0,
            dy: 1,
            consequential: false
        })
        .target(),
        Some(&pt)
    );
    // Untargeted variants.
    assert_eq!(
        Action::Type(TypeArgs {
            text: "x".into(),
            consequential: false
        })
        .target(),
        None
    );
    assert_eq!(
        Action::Key(KeyArgs {
            key: "a".into(),
            modifiers: vec![],
            consequential: false
        })
        .target(),
        None
    );
    assert_eq!(
        Action::Done {
            summary: String::new()
        }
        .target(),
        None
    );
    assert_eq!(Action::ClearAnnotations.target(), None);
}
