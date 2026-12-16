//! Tool-surface generation and tool_call → ActionBatch translation
//! (`context/decisions/compat-tool-surface.md`).

use oxdive_core::action::{
    Action, ActionBatch, AnnotateArgs, DragArgs, KeyArgs, PointerArgs, ScrollArgs, TypeArgs,
};
use oxdive_core::{Error, Result};
use schemars::{JsonSchema, schema_for};
use serde::Deserialize;
use serde_json::Value;

use super::wire::{ToolCall, ToolDef};

/// Batched primary surface — `{actions: [Action…]}`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ComputerArgs {
    /// Ordered actions to execute speculatively.
    pub actions: Vec<Action>,
}

/// The single `computer` tool — one tool_call = one ActionBatch.
pub fn computer_tool() -> ToolDef {
    ToolDef::function(
        "computer",
        "Execute an ordered batch of desktop actions (click, type, scroll, \
         annotate, wait, …). Each action is tagged by its `action` field. \
         Batch speculative steps; call again to observe results.",
        serde_json::to_value(schema_for!(ComputerArgs)).unwrap(),
    )
}

/// Flat per-action fallback surface for small models — one tool per
/// `Action` variant; each call wraps into a one-action batch.
pub fn per_action_tools() -> Vec<ToolDef> {
    fn def(name: &str, desc: &str, params: Value) -> ToolDef {
        ToolDef::function(name, desc, params)
    }
    fn schema<T: JsonSchema>() -> Value {
        serde_json::to_value(schema_for!(T)).unwrap()
    }
    #[derive(JsonSchema)]
    struct Empty {}
    vec![
        def(
            "screenshot",
            "Capture the current screen.",
            schema::<Empty>(),
        ),
        def(
            "cursor_position",
            "Report the pointer's position.",
            schema::<Empty>(),
        ),
        def(
            "wait",
            "Pause for `ms` milliseconds.",
            schema::<WaitToolArgs>(),
        ),
        def(
            "left_click",
            "Left-click the target.",
            schema::<PointerArgs>(),
        ),
        def(
            "right_click",
            "Right-click the target.",
            schema::<PointerArgs>(),
        ),
        def(
            "double_click",
            "Double-click the target.",
            schema::<PointerArgs>(),
        ),
        def(
            "middle_click",
            "Middle-click the target.",
            schema::<PointerArgs>(),
        ),
        def(
            "move",
            "Move the pointer without pressing.",
            schema::<PointerArgs>(),
        ),
        def(
            "drag",
            "Drag from one target to another.",
            schema::<DragArgs>(),
        ),
        def(
            "scroll",
            "Scroll at a target (or the pointer).",
            schema::<ScrollArgs>(),
        ),
        def("type_text", "Inject unicode text.", schema::<TypeArgs>()),
        def("key", "Press a key with modifiers.", schema::<KeyArgs>()),
        def(
            "annotate",
            "Draw an overlay annotation.",
            schema::<AnnotateArgs>(),
        ),
        def(
            "clear_annotations",
            "Remove all overlay annotations.",
            schema::<Empty>(),
        ),
        def(
            "pointer_emphasis",
            "Pulse the agent cursor at a target.",
            schema::<PointerArgs>(),
        ),
        def(
            "ask_user",
            "Ask the user a clarifying question.",
            schema::<AskToolArgs>(),
        ),
        def(
            "request_permission",
            "Request review before a consequential action.",
            schema::<ReasonToolArgs>(),
        ),
        def("done", "Report task completion.", schema::<DoneToolArgs>()),
    ]
}

#[derive(Debug, Deserialize, JsonSchema)]
struct WaitToolArgs {
    ms: u64,
}
#[derive(Debug, Deserialize, JsonSchema)]
struct AskToolArgs {
    question: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
struct ReasonToolArgs {
    reason: String,
}
#[derive(Debug, Deserialize, JsonSchema)]
struct DoneToolArgs {
    #[serde(default)]
    summary: String,
}

/// Adapter mode chosen by the capability probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `computer` batched tool.
    BatchedTools,
    /// Per-action flat tools.
    PerActionTools,
    /// No tools — model emits a JSON action array in content.
    JsonPrompt,
}

/// Translate a response's `tool_calls` into batches — one batch per call.
pub fn parse_tool_calls(mode: Mode, calls: &[ToolCall]) -> Result<Vec<ActionBatch>> {
    let mut out = Vec::with_capacity(calls.len());
    for call in calls {
        let v: Value = serde_json::from_str(&call.function.arguments)
            .map_err(|e| Error::Provider(format!("tool_call {} args not JSON: {e}", call.id)))?;
        let batch = match mode {
            Mode::BatchedTools => {
                if call.function.name != "computer" {
                    return Err(Error::Provider(format!(
                        "unexpected tool {}",
                        call.function.name
                    )));
                }
                let args: ComputerArgs = serde_json::from_value(v)
                    .map_err(|e| Error::Provider(format!("computer args invalid: {e}")))?;
                ActionBatch {
                    schema_version: oxdive_core::action::SCHEMA_VERSION,
                    actions: args.actions,
                }
            }
            Mode::PerActionTools => ActionBatch {
                schema_version: oxdive_core::action::SCHEMA_VERSION,
                actions: vec![per_action_from_call(&call.function.name, v)?],
            },
            Mode::JsonPrompt => {
                return Err(Error::Provider(
                    "tool_calls unexpected in json-prompt mode".to_string(),
                ));
            }
        };
        out.push(batch);
    }
    Ok(out)
}

fn per_action_from_call(name: &str, args: Value) -> Result<Action> {
    fn de<T: for<'a> Deserialize<'a>>(name: &str, v: Value) -> Result<T> {
        serde_json::from_value(v).map_err(|e| Error::Provider(format!("{name} args invalid: {e}")))
    }
    Ok(match name {
        "screenshot" => Action::Screenshot,
        "cursor_position" => Action::CursorPosition,
        "wait" => Action::Wait {
            ms: de::<WaitToolArgs>(name, args)?.ms,
        },
        "left_click" => Action::LeftClick(de(name, args)?),
        "right_click" => Action::RightClick(de(name, args)?),
        "double_click" => Action::DoubleClick(de(name, args)?),
        "middle_click" => Action::MiddleClick(de(name, args)?),
        "move" => Action::Move(de(name, args)?),
        "drag" => Action::Drag(de(name, args)?),
        "scroll" => Action::Scroll(de(name, args)?),
        "type_text" => Action::Type(de(name, args)?),
        "key" => Action::Key(de(name, args)?),
        "annotate" => Action::Annotate(de(name, args)?),
        "clear_annotations" => Action::ClearAnnotations,
        "pointer_emphasis" => Action::PointerEmphasis(de(name, args)?),
        "ask_user" => Action::AskUser {
            question: de::<AskToolArgs>(name, args)?.question,
        },
        "request_permission" => Action::RequestPermission {
            reason: de::<ReasonToolArgs>(name, args)?.reason,
        },
        "done" => Action::Done {
            summary: de::<DoneToolArgs>(name, args)?.summary,
        },
        other => return Err(Error::Provider(format!("unknown tool {other}"))),
    })
}

/// Extract a JSON action array from free-form model content (JsonPrompt
/// mode): first balanced `[…]` respecting strings/escapes, then strict
/// serde validation. `None` when no array is found.
pub fn extract_json_actions(content: &str) -> Option<Result<Vec<Action>>> {
    let bytes = content.as_bytes();
    let mut start = None;
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escape = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'[' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b']' => {
                depth = depth.saturating_sub(1);
                if depth == 0
                    && let Some(s) = start
                {
                    let cand = &content[s..=i];
                    // WI-0020: parse per-item so an Unknown variant
                    // names the rejected token — `#[serde(other)]`
                    // otherwise swallows it silently.
                    return Some(
                        serde_json::from_str::<Vec<Value>>(cand)
                            .map_err(|e| Error::Provider(format!("action JSON invalid: {e}")))
                            .and_then(|items| {
                                items
                                    .into_iter()
                                    .map(|v| match serde_json::from_value::<Action>(v.clone()) {
                                        Ok(Action::Unknown) => Err(Error::Provider(format!(
                                            "unknown action variant `{}`",
                                            v.get("action")
                                                .and_then(Value::as_str)
                                                .unwrap_or("<missing>")
                                        ))),
                                        other => other.map_err(|e| {
                                            Error::Provider(format!("action JSON invalid: {e}"))
                                        }),
                                    })
                                    .collect::<Result<Vec<Action>>>()
                            }),
                    );
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: &str) -> ToolCall {
        ToolCall {
            id: "c1".into(),
            kind: "function".into(),
            function: super::super::wire::FunctionCall {
                name: name.into(),
                arguments: args.into(),
            },
        }
    }

    #[test]
    fn batched_call_becomes_one_batch() {
        let batches = parse_tool_calls(
            Mode::BatchedTools,
            &[call(
                "computer",
                r#"{"actions":[{"action":"wait","ms":10},{"action":"done","summary":"ok"}]}"#,
            )],
        )
        .unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].actions.len(), 2);
        assert!(matches!(batches[0].actions[0], Action::Wait { ms: 10 }));
    }

    #[test]
    fn per_action_call_wraps_single_action() {
        let batches = parse_tool_calls(
            Mode::PerActionTools,
            &[call("type_text", r#"{"text":"hi","consequential":false}"#)],
        )
        .unwrap();
        assert_eq!(batches.len(), 1);
        assert!(matches!(&batches[0].actions[0], Action::Type(a) if a.text == "hi"));
    }

    #[test]
    fn malformed_args_error_not_panic() {
        assert!(parse_tool_calls(Mode::BatchedTools, &[call("computer", "{not json")]).is_err());
        assert!(parse_tool_calls(Mode::PerActionTools, &[call("bogus_tool", "{}")]).is_err());
    }

    #[test]
    fn per_action_multi_call_assembles_ordered_batches() {
        let batches = parse_tool_calls(
            Mode::PerActionTools,
            &[
                call(
                    "left_click",
                    r#"{"target":{"display_id":0,"x":1,"y":2},"consequential":false}"#,
                ),
                call("wait", r#"{"ms":50}"#),
                call("done", r#"{"summary":"fin"}"#),
            ],
        )
        .unwrap();
        assert_eq!(batches.len(), 3, "one batch per tool_call");
        assert!(matches!(batches[0].actions[0], Action::LeftClick(_)));
        assert!(matches!(batches[1].actions[0], Action::Wait { ms: 50 }));
        assert!(matches!(batches[2].actions[0], Action::Done { .. }));
    }

    #[test]
    fn json_extract_finds_first_balanced_array() {
        let text = r#"Sure! Here is the plan: [{"action":"wait","ms":5}] done."#;
        let actions = extract_json_actions(text).unwrap().unwrap();
        assert_eq!(actions.len(), 1);
        // strings containing brackets don't break balancing
        let tricky = r#"[{"action":"type","args":{"text":"a]b["}}]"#;
        let t = extract_json_actions(tricky);
        assert!(t.is_some());
        // no array → None; malformed array → Some(Err)
        assert!(extract_json_actions("no actions here").is_none());
        assert!(extract_json_actions("[{bad json}]").unwrap().is_err());
    }

    #[test]
    fn computer_tool_schema_has_actions_array() {
        let tool = computer_tool();
        assert_eq!(tool.function.name, "computer");
        let params = tool.function.parameters.unwrap();
        assert_eq!(params["properties"]["actions"]["type"], "array");
    }

    #[test]
    fn per_action_surface_covers_variants() {
        let tools = per_action_tools();
        assert_eq!(tools.len(), 18);
        assert!(tools.iter().any(|t| t.function.name == "type_text"));
        assert!(tools.iter().any(|t| t.function.name == "done"));
    }
}

#[cfg(test)]
mod wi0020_tests {
    use super::*;
    use oxdive_core::action::ACTION_VARIANTS;

    /// AC1 — every Action serde tag appears in ACTION_VARIANTS
    /// (schemars enumerates — a new variant fails this test).
    #[test]
    fn action_variants_covers_every_tag() {
        let schema = schemars::schema_for!(oxdive_core::action::Action);
        let root = serde_json::to_value(&schema).unwrap();
        let mut tags = Vec::new();
        // Collect every const value of the `action` field across
        // subschemas — snake_case serde tags.
        // Only `const` values under the discriminant key `action` are
        // variant tags (other consts are field-kind enums).
        fn walk(v: &serde_json::Value, tags: &mut Vec<String>) {
            if let serde_json::Value::Object(m) = v {
                for (k, val) in m {
                    if k == "action" {
                        if let serde_json::Value::Object(am) = val {
                            if let Some(serde_json::Value::String(tag)) = am.get("const") {
                                tags.push(tag.clone());
                            }
                        }
                    }
                    walk(val, tags);
                }
            } else if let serde_json::Value::Array(a) = v {
                for val in a {
                    walk(val, tags);
                }
            }
        }
        walk(&root, &mut tags);
        assert!(!tags.is_empty(), "no action tags found in schema");
        // `unknown` is the #[serde(other)] catch-all — not advertised.
        for tag in tags.iter().filter(|t| t.as_str() != "unknown") {
            assert!(
                ACTION_VARIANTS.contains(tag.as_str()),
                "ACTION_VARIANTS missing tag `{tag}`"
            );
        }
    }

    /// AC3 — bare {"action":"done"} parses (wire tolerance).
    #[test]
    fn bare_done_parses() {
        let out = extract_json_actions(r#"[{"action":"done"}]"#)
            .expect("array found")
            .expect("parses");
        assert!(matches!(
            out[0],
            oxdive_core::action::Action::Done { ref summary } if summary.is_empty()
        ));
    }

    /// AC4 — tool-call done with empty args parses.
    #[test]
    fn tool_done_empty_args_parses() {
        let a = per_action_from_call("done", serde_json::json!({})).expect("parses");
        assert!(matches!(
            a,
            oxdive_core::action::Action::Done { ref summary } if summary.is_empty()
        ));
    }

    /// AC5 — serde's unknown-variant error names the rejected token.
    #[test]
    fn unknown_variant_error_names_it() {
        let err = extract_json_actions(r#"[{"action":"mouse_move","dx":1,"dy":2}]"#)
            .expect("array found")
            .expect_err("must fail");
        let msg = err.to_string();
        assert!(msg.contains("mouse_move"), "{msg}");
    }
}
