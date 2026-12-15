//! Hand-rolled SSE framing + index-keyed tool_call delta reassembly
//! (`context/decisions/compat-transport.md`).

use super::wire::{FunctionCall, StreamChunk, ToolCall};

/// A decoded server-sent event.
#[derive(Debug)]
pub enum SseEvent {
    /// One `data: {...}` payload parsed as a stream chunk.
    Chunk(StreamChunk),
    /// Terminal `data: [DONE]`.
    Done,
}

/// Incremental SSE line-frame decoder. Feed response bytes; get events.
#[derive(Default)]
pub struct SseDecoder {
    buf: Vec<u8>,
}

impl SseDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed raw bytes; returns all events completed by them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        // SSE frames terminate on a blank line (\n\n or \r\n\r\n).
        while let Some(end) = find_frame_end(&self.buf) {
            let frame = self.buf[..end.0].to_vec();
            self.buf.drain(..end.1);
            let text = String::from_utf8_lossy(&frame);
            let mut data = String::new();
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("data:") {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
                }
                // comments (`:keepalive`), event:, id:, retry: ignored
            }
            if data.is_empty() {
                continue;
            }
            if data.trim() == "[DONE]" {
                out.push(SseEvent::Done);
                continue;
            }
            match serde_json::from_str::<StreamChunk>(&data) {
                Ok(chunk) => out.push(SseEvent::Chunk(chunk)),
                // Malformed payloads are skipped — the caller decides
                // whether the stream looked healthy overall.
                Err(_) => continue,
            }
        }
        out
    }
}

fn find_frame_end(buf: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i + 1 < buf.len() {
        if buf[i] == b'\n' && buf[i + 1] == b'\n' {
            return Some((i, i + 2));
        }
        if i + 3 < buf.len()
            && buf[i] == b'\r'
            && buf[i + 1] == b'\n'
            && buf[i + 2] == b'\r'
            && buf[i + 3] == b'\n'
        {
            return Some((i, i + 4));
        }
        i += 1;
    }
    None
}

/// Accumulates streamed deltas into a final assistant message
/// (content concat + index-keyed tool_call merge).
#[derive(Default)]
pub struct DeltaAssembler {
    content: String,
    calls: std::collections::BTreeMap<usize, (String, String, String)>, // id, name, args
}

impl DeltaAssembler {
    pub fn push<'a>(&mut self, chunk: &'a StreamChunk) -> Option<&'a str> {
        for choice in &chunk.choices {
            if let Some(c) = &choice.delta.content {
                self.content.push_str(c);
            }
            if let Some(deltas) = &choice.delta.tool_calls {
                for d in deltas {
                    let e = self.calls.entry(d.index).or_default();
                    if let Some(id) = &d.id {
                        e.0 = id.clone();
                    }
                    if let Some(f) = &d.function {
                        if let Some(n) = &f.name {
                            e.1 = n.clone();
                        }
                        if let Some(a) = &f.arguments {
                            e.2.push_str(a);
                        }
                    }
                }
            }
        }
        chunk
            .choices
            .iter()
            .find_map(|c| c.finish_reason.as_deref())
    }

    /// Final assembled content.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Final assembled tool calls, in index order.
    pub fn tool_calls(&self) -> Vec<ToolCall> {
        self.calls
            .values()
            .map(|(id, name, args)| ToolCall {
                id: id.clone(),
                kind: "function".into(),
                function: FunctionCall {
                    name: name.clone(),
                    arguments: args.clone(),
                },
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_single_frame() {
        let mut d = SseDecoder::new();
        let evs = d.feed(b"data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n");
        assert_eq!(evs.len(), 1);
        match &evs[0] {
            SseEvent::Chunk(c) => assert_eq!(c.choices[0].delta.content.as_deref(), Some("hi")),
            _ => panic!("expected chunk"),
        }
    }

    #[test]
    fn splits_across_feeds_and_handles_done() {
        let mut d = SseDecoder::new();
        assert!(d.feed(b"data: {\"choices\":").is_empty());
        let evs = d.feed(b"[{\"delta\":{}}]}\n\ndata: [DONE]\n\n");
        assert_eq!(evs.len(), 2);
        assert!(matches!(evs[1], SseEvent::Done));
    }

    #[test]
    fn skips_comments_and_crlf() {
        let mut d = SseDecoder::new();
        let evs = d.feed(b":keepalive\r\n\r\ndata: [DONE]\r\n\r\n");
        assert_eq!(evs.len(), 1);
        assert!(matches!(evs[0], SseEvent::Done));
    }

    #[test]
    fn assembler_merges_indexed_tool_deltas() {
        let mut a = DeltaAssembler::default();
        let mk = |json: &str| serde_json::from_str::<StreamChunk>(json).unwrap();
        a.push(&mk(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"computer","arguments":"{\"act"}}]}}]}"#));
        a.push(&mk(r#"{"choices":[{"delta":{"content":"thinking…"}}]}"#));
        a.push(&mk(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"ions\":[]}"}}]},"finish_reason":"tool_calls"}]}"#));
        let calls = a.tool_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "c1");
        assert_eq!(calls[0].function.arguments, r#"{"actions":[]}"#);
        assert_eq!(a.content(), "thinking…");
    }

    #[test]
    fn malformed_frame_skipped_not_fatal() {
        let mut d = SseDecoder::new();
        let evs = d.feed(b"data: {bad json}\n\ndata: [DONE]\n\n");
        assert_eq!(evs.len(), 1);
        assert!(matches!(evs[0], SseEvent::Done));
    }
}
