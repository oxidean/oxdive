//! doubao/UI-TARS action-DSL → `Action` translation.
//!
//! Model output is `Thought: …` + `Action: op(...) [op(…)…]` — a
//! function-call DSL, NOT tool_calls. Strict parse: unknown ops and
//! malformed coords are `DslError` — the session feeds it back as a
//! corrective, nothing is ever guessed
//! (`context/decisions/gui-model-dsl-coord-space.md`).

use oxdive_core::action::{
    Action, DragArgs, KeyArgs, Modifier, PointerArgs, ScrollArgs, Target, TypeArgs,
};
use oxdive_core::{Error, Result};

/// What one assistant message parsed into.
#[derive(Debug, Default)]
pub struct Parsed {
    /// `Thought:` text → transcript chunk.
    pub thought: Option<String>,
    /// Executable actions (model-space coords ALREADY scaled to
    /// display pixels by the caller's `scale`).
    pub actions: Vec<Action>,
    /// `finished(content)` → Done summary.
    pub done: Option<String>,
    /// `call_user()` → agent requests human help.
    pub call_user: bool,
}

/// Coord scale applied to every point: `display_px / sent_image_px`.
/// The session resizes frames to `image_max_w`, so model space ==
/// sent-image space and the scale is a constant per turn.
pub fn scale_for(image_w: u32, display_w: u32) -> f64 {
    if image_w == 0 {
        return 1.0;
    }
    display_w as f64 / image_w as f64
}

fn point(x: f64, y: f64, scale: f64) -> Target {
    Target::Point {
        display_id: 0,
        x: (x * scale).round() as i32,
        y: (y * scale).round() as i32,
    }
}

/// Strip quotes/parens/point-tags and read two (or four) numbers.
/// Accepts `'<point>x y</point>'`, `'(x,y)'`, `'x,y'`, `'[x,y,x,y]'`.
fn read_point(raw: &str) -> Result<(f64, f64)> {
    let t = raw
        .replace("<point>", "")
        .replace("</point>", "")
        .replace(['(', ')', '[', ']'], " ")
        .replace(',', " ");
    let mut n = Vec::new();
    for tok in t.split_whitespace() {
        match tok.parse::<f64>() {
            Ok(v) if v.is_finite() => n.push(v),
            _ => return Err(Error::Provider(format!("bad coord token {tok:?}"))),
        }
    }
    if n.len() >= 4 {
        // box → center
        Ok(((n[0] + n[2]) / 2.0, (n[1] + n[3]) / 2.0))
    } else if n.len() >= 2 {
        Ok((n[0], n[1]))
    } else {
        Err(Error::Provider(format!("bad coords {raw:?}")))
    }
}

/// Split `key='ctrl c'` style values — last token is the key, the
/// rest are modifiers (lowercase enforced per doubao contract).
fn read_hotkey(raw: &str) -> Result<(String, Vec<Modifier>)> {
    let toks: Vec<&str> = raw.trim().split_whitespace().collect();
    let Some((key, mods)) = toks.split_last() else {
        return Err(Error::Provider("empty hotkey".into()));
    };
    let mut out = Vec::new();
    for m in mods {
        out.push(match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Modifier::Ctrl,
            "alt" | "option" => Modifier::Alt,
            "shift" => Modifier::Shift,
            "cmd" | "command" | "meta" | "win" | "super" => Modifier::Meta,
            other => return Err(Error::Provider(format!("bad modifier {other:?}"))),
        });
    }
    Ok((key.to_ascii_lowercase(), out))
}

/// Unescape the doubao content contract: `\\'`→`'`, `\\"`→`"`,
/// `\\\\`→`\`; literal `\n` stays a newline (Type path turns it into
/// Enter — same as the contract's "submit" intent).
fn unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut it = raw.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('\'') => out.push('\''),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// kwargs slice: `name='value'` pairs — value may span anything up to
/// the next `, name=` or the closing paren.
fn kwargs(s: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let eq = match s[i..].find('=') {
            Some(e) => i + e,
            None => break,
        };
        let name = s[i..eq].trim().trim_matches(',').trim().to_string();
        let mut j = eq + 1;
        if j >= b.len() {
            break;
        }
        let q = b[j] == b'\'' || b[j] == b'"';
        let val = if q {
            j += 1;
            let start = j;
            let mut esc = false;
            while j < b.len() {
                if b[j] == b'\\' && !esc {
                    esc = true;
                    j += 1;
                    continue;
                }
                if b[j] == s.as_bytes()[eq + 1] && !esc {
                    break;
                }
                esc = false;
                j += 1;
            }
            let v = s[start..j].to_string();
            j += 1;
            v
        } else {
            let end = s[j..].find(',').map(|e| j + e).unwrap_or(b.len());
            let v = s[j..end].trim().to_string();
            j = end;
            v
        };
        if !name.is_empty() {
            out.push((name, val));
        }
        i = j + 1;
    }
    Ok(out)
}

/// One `op(...)` call → Action (or terminal marker).
fn op_to_action(name: &str, args: &str, scale: f64) -> Result<Option<Action>> {
    let kw = kwargs(args)?;
    let get = |n: &str| kw.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone());
    let pt = |n: &str| -> Result<Option<Target>> {
        match get(n) {
            Some(v) => read_point(&v).map(|(x, y)| Some(point(x, y, scale))),
            None => Ok(None),
        }
    };
    let ptr = |t: Target| PointerArgs {
        target: t,
        consequential: false,
    };
    let a = match name {
        "click" => Action::LeftClick(ptr(pt("point")?
            .or(pt("start_box")?)
            .ok_or_else(|| Error::Provider("click missing point".into()))?)),
        "left_double" => Action::DoubleClick(ptr(pt("point")?
            .or(pt("start_box")?)
            .ok_or_else(|| Error::Provider("left_double missing point".into()))?)),
        "right_single" => Action::RightClick(ptr(pt("point")?
            .or(pt("start_box")?)
            .ok_or_else(|| Error::Provider("right_single missing point".into()))?)),
        "drag" => Action::Drag(DragArgs {
            from: pt("start_point")?
                .or(pt("start_box")?)
                .ok_or_else(|| Error::Provider("drag missing start".into()))?,
            to: pt("end_point")?
                .or(pt("end_box")?)
                .ok_or_else(|| Error::Provider("drag missing end".into()))?,
            path: None,
            consequential: false,
        }),
        "hotkey" => {
            let (key, modifiers) = read_hotkey(&get("key").unwrap_or_default())?;
            Action::Key(KeyArgs {
                key,
                modifiers,
                consequential: false,
            })
        }
        "type" => Action::Type(TypeArgs {
            text: unescape(&get("content").unwrap_or_default()),
            consequential: false,
        }),
        "scroll" => {
            let (dx, dy) = match get("direction").unwrap_or_default().as_str() {
                "down" => (0, 5),
                "up" => (0, -5),
                "right" => (5, 0),
                "left" => (-5, 0),
                d => return Err(Error::Provider(format!("scroll dir {d:?}"))),
            };
            Action::Scroll(ScrollArgs {
                target: pt("point")?.or(pt("start_box")?),
                dx,
                dy,
                consequential: false,
            })
        }
        "wait" => Action::Wait { ms: 5000 },
        _ => return Err(Error::Provider(format!("unknown op {name:?}"))),
    };
    Ok(Some(a))
}

/// Parse the assistant text → `Parsed`. Missing/empty `Action:` block
/// is an error — the corrective path handles it.
pub fn parse(text: &str, scale: f64) -> Result<Parsed> {
    let mut out = Parsed::default();
    if let Some(i) = text.find("Thought:") {
        let end = text[i + 8..]
            .find("Action:")
            .map(|e| i + 8 + e)
            .unwrap_or(text.len());
        let t = text[i + 8..end].trim();
        if !t.is_empty() {
            out.thought = Some(t.to_string());
        }
    }
    // First "Action:" opens the ops region — later "Action:" headers
    // inside it are section markers, not ops (multi-line output).
    let Some(ai) = text.find("Action:") else {
        return Err(Error::Provider("no Action: block".into()));
    };
    let body = text[ai + 7..].trim();
    if body.is_empty() {
        return Err(Error::Provider("empty Action: block".into()));
    }
    // Split into op(...) calls — an op starts at a letter and ends at
    // its matching close-paren.
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let name = &body[start..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        // "Action:" appearing mid-body is a section marker — skip it.
        if name == "Action" && i < b.len() && b[i] == b':' {
            i += 1;
            continue;
        }
        if i >= b.len() || b[i] != b'(' {
            // bare word — e.g. `finished` without parens still counts
            match name {
                "finished" => {
                    out.done = Some("done".into());
                }
                "call_user" => out.call_user = true,
                "wait" => out.actions.push(Action::Wait { ms: 5000 }),
                _ => return Err(Error::Provider(format!("bare token {name:?}"))),
            }
            continue;
        }
        // matching paren (strings may contain parens)
        let mut depth = 0;
        let mut in_str: Option<u8> = None;
        let mut esc = false;
        let arg_start = i + 1;
        while i < b.len() {
            let c = b[i];
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if let Some(q) = in_str {
                if c == q {
                    in_str = None;
                }
            } else if c == b'\'' || c == b'"' {
                in_str = Some(c);
            } else if c == b'(' {
                depth += 1;
            } else if c == b')' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            i += 1;
        }
        if i >= b.len() {
            return Err(Error::Provider(format!("unclosed call {name:?}")));
        }
        let args = &body[arg_start..i];
        i += 1;
        match name {
            "finished" => {
                let kw = kwargs(args)?;
                let c = kw
                    .iter()
                    .find(|(k, _)| k == "content")
                    .map(|(_, v)| unescape(v))
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| "done".into());
                out.done = Some(c);
            }
            "call_user" => out.call_user = true,
            other => {
                if let Some(a) = op_to_action(other, args, scale)? {
                    out.actions.push(a);
                }
            }
        }
    }
    if out.done.is_none() && !out.call_user && out.actions.is_empty() {
        return Err(Error::Provider("Action: parsed to nothing".into()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxdive_core::action::Action;

    fn pt_of(a: &Action) -> (i32, i32) {
        match a {
            Action::LeftClick(p) | Action::DoubleClick(p) | Action::RightClick(p) => match p.target
            {
                Target::Point { x, y, .. } => (x, y),
                _ => panic!("not a point"),
            },
            _ => panic!("not a pointer action: {a:?}"),
        }
    }

    #[test]
    fn parses_click_point_tag() {
        let p = parse(
            "Thought: open the menu\nAction: click(point='<point>500 300</point>')",
            1.0,
        )
        .unwrap();
        assert_eq!(p.thought.as_deref(), Some("open the menu"));
        assert_eq!(pt_of(&p.actions[0]), (500, 300));
    }

    #[test]
    fn paren_and_box_coords() {
        let a = parse("Action: click(point='(100,200)')", 1.0).unwrap();
        assert_eq!(pt_of(&a.actions[0]), (100, 200));
        let b = parse("Action: click(start_box='[0,0,200,100]')", 1.0).unwrap();
        assert_eq!(pt_of(&b.actions[0]), (100, 50)); // center
    }

    #[test]
    fn scales_to_display() {
        // model space 1000w → 1920 display
        let p = parse(
            "Action: click(point='<point>500 250</point>')",
            scale_for(1000, 1920),
        )
        .unwrap();
        assert_eq!(pt_of(&p.actions[0]), (960, 480));
    }

    #[test]
    fn hotkey_and_type() {
        let p = parse(
            "Action: hotkey(key='ctrl shift t')\ntype(content='it\\'s ok\\n')",
            1.0,
        )
        .unwrap();
        match &p.actions[0] {
            Action::Key(k) => {
                assert_eq!(k.key, "t");
                assert_eq!(k.modifiers, vec![Modifier::Ctrl, Modifier::Shift]);
            }
            a => panic!("{a:?}"),
        }
        match &p.actions[1] {
            Action::Type(t) => assert_eq!(t.text, "it's ok\n"),
            a => panic!("{a:?}"),
        }
    }

    #[test]
    fn terminal_ops() {
        let p = parse(
            "Action: finished(content='all done')\nAction: call_user()",
            1.0,
        )
        .unwrap();
        assert_eq!(p.done.as_deref(), Some("all done"));
        assert!(p.call_user);
        let w = parse("Action: wait()", 1.0).unwrap();
        assert!(matches!(w.actions[0], Action::Wait { ms: 5000 }));
    }

    #[test]
    fn unknown_op_and_garbage_reject() {
        assert!(parse("Action: press_home()", 1.0).is_err());
        assert!(parse("just text", 1.0).is_err());
        assert!(parse("Action: click(point='x')", 1.0).is_err());
    }

    #[test]
    fn rejects_nonfinite_and_garbage_coords() {
        assert!(parse("Action: click(point='<point>nan nan</point>')", 1.0).is_err());
        assert!(parse("Action: click(point='<point>inf 5</point>')", 1.0).is_err());
        assert!(parse("Action: click(point='see 5 7')", 1.0).is_err());
    }

    #[test]
    fn unterminated_string_rejects() {
        assert!(parse("Action: type(content='abc", 1.0).is_err());
    }

    #[test]
    fn multi_action_lines_preserve_order() {
        let p = parse(
            "Action: click(point='<point>10 10</point>')\ntype(content='hi')\nAction: click(point='<point>20 20</point>')",
            1.0,
        )
        .unwrap();
        assert_eq!(p.actions.len(), 3);
        assert_eq!(pt_of(&p.actions[0]), (10, 10));
        assert_eq!(pt_of(&p.actions[2]), (20, 20));
    }
}
