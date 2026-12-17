//! History compaction (`context/decisions/compat-transport.md`):
//! strip old images, cap turns, char-budget guardrail.

use super::wire::{ChatMessage, Content};

/// Compaction knobs from `SessionCfg.extra`.
#[derive(Debug, Clone, Copy)]
pub struct HistoryCfg {
    /// Keep at most this many conversation rounds (a round = assistant
    /// message + its tool results). System prompt and the initial user
    /// task are never dropped.
    pub max_turns: usize,
    /// Char-budget guardrail (~4 chars/token); exceeding triggers
    /// harder compaction, then Event::Error.
    pub max_context_chars: usize,
}

impl Default for HistoryCfg {
    fn default() -> Self {
        Self {
            max_turns: 40,
            max_context_chars: 200_000,
        }
    }
}

/// Compact `messages` in place per the ADR:
/// 1. strip `image_url` parts from every message but the last,
/// 2. drop oldest (assistant + tool-result) rounds beyond `max_turns`
///    — never a `system` message or index 0..=1 (system + first task),
/// 3. still over `max_context_chars` → caller emits Event::Error
///    (this fn reports the post-compact size).
pub fn compact(messages: &mut Vec<ChatMessage>, cfg: &HistoryCfg) -> usize {
    // 1 — strip stale images
    let last = messages.len().saturating_sub(1);
    for (i, m) in messages.iter_mut().enumerate() {
        if i == last {
            break;
        }
        if let Some(Content::Parts(parts)) = &mut m.content {
            parts.retain(|p| !matches!(p, super::wire::Part::ImageUrl { .. }));
        }
    }

    // 2 — cap rounds: count assistant-role messages; drop the oldest
    // (assistant + following tool messages), preserving index 0..=1.
    let assistant_count = messages.iter().filter(|m| m.role == "assistant").count();
    let mut to_drop = assistant_count.saturating_sub(cfg.max_turns);
    let mut i = 2;
    while to_drop > 0 && i < messages.len() {
        if messages[i].role == "assistant" {
            let start = i;
            let mut end = i + 1;
            while end < messages.len() && messages[end].role == "tool" {
                end += 1;
            }
            messages.drain(start..end);
            to_drop -= 1;
        } else {
            i += 1;
        }
    }

    messages.iter().map(total_chars).sum()
}

fn total_chars(m: &ChatMessage) -> usize {
    let mut n = 0;
    if let Some(c) = &m.content {
        n += match c {
            Content::Text(t) => t.len(),
            Content::Parts(ps) => ps
                .iter()
                .map(|p| match p {
                    super::wire::Part::Text { text } => text.len(),
                    super::wire::Part::ImageUrl { image_url } => image_url.url.len(),
                })
                .sum(),
        };
    }
    if let Some(calls) = &m.tool_calls {
        for c in calls {
            n += c.function.arguments.len() + c.function.name.len() + c.id.len();
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::compat::wire::{AssistantMessage, FunctionCall, Part, ToolCall};

    fn img_msg() -> ChatMessage {
        ChatMessage::user_parts(vec![
            Part::text("see".into()),
            Part::image("data:image/png;base64,XXXX".into()),
        ])
    }

    fn assistant_call(id: &str) -> ChatMessage {
        ChatMessage::assistant(AssistantMessage {
            content: None,
            tool_calls: Some(vec![ToolCall {
                id: id.into(),
                kind: "function".into(),
                function: FunctionCall {
                    name: "computer".into(),
                    arguments: "{}".into(),
                },
            }]),
        })
    }

    #[test]
    fn strips_all_but_newest_image() {
        let mut msgs = vec![
            ChatMessage::system("sys"),
            img_msg(),
            assistant_call("c1"),
            img_msg(), // newest keeps its image
        ];
        compact(&mut msgs, &HistoryCfg::default());
        match &msgs[1].content {
            Some(Content::Parts(ps)) => {
                assert_eq!(ps.len(), 1);
                assert!(matches!(ps[0], Part::Text { .. }));
            }
            _ => panic!("expected parts"),
        }
        match &msgs[3].content {
            Some(Content::Parts(ps)) => assert_eq!(ps.len(), 2),
            _ => panic!("expected parts"),
        }
    }

    #[test]
    fn drops_oldest_rounds_not_system_or_task() {
        let mut msgs = vec![
            ChatMessage::system("sys"),
            ChatMessage::user("do the thing"),
        ];
        for i in 0..50 {
            msgs.push(assistant_call(&format!("c{i}")));
            msgs.push(ChatMessage::tool_result(format!("c{i}"), "ok"));
        }
        let cfg = HistoryCfg {
            max_turns: 10,
            ..Default::default()
        };
        compact(&mut msgs, &cfg);
        assert_eq!(msgs[0].role, "system");
        assert!(msgs[1].content.is_some());
        assert_eq!(msgs.iter().filter(|m| m.role == "assistant").count(), 10);
        // newest round survives
        assert!(
            msgs.iter()
                .any(|m| m.tool_call_id.as_deref() == Some("c49"))
        );
    }

    #[test]
    fn reports_post_compact_size() {
        let mut msgs = vec![ChatMessage::system("x".repeat(100))];
        let n = compact(&mut msgs, &HistoryCfg::default());
        assert!(n >= 100);
    }
}
