//! `BarView` — the bar window's render: transcript, status chip,
//! pending review/ask card, prompt row (PromptInput + handle_input).

use gpui::{
    App, Context, ElementInputHandler, Entity, InteractiveElement, IntoElement, KeyContext,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div,
    prelude::FluentBuilder, px, rgb,
};
use oxkite_core::provider::SessionStatus;

use super::input::{PromptInput, byte_to_utf16};
use super::shell::Shell;
use super::state::{BarMode, BarState, LineKind, Pending};

use gpui::actions;

actions!(
    bar,
    [
        SubmitPrompt,
        HideBar,
        BackspaceKey,
        DeleteKey,
        LeftKey,
        RightKey,
        HomeKey,
        EndKey,
        SelectAll,
    ]
);

const BG: u32 = 0x121212;
const PANEL: u32 = 0x1b1d21;
const BORDER: u32 = 0x3f434c;
const FG: u32 = 0xf0f3f6;
const DIM: u32 = 0x9da7b3;
const WARN: u32 = 0xd29922;
const USER: u32 = 0xff7b4a;
const CARET: u32 = 0xff7b4a;
const RED: u32 = 0xf85149;

/// Register the bar's key bindings — call once inside `App::run`.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("enter", SubmitPrompt, Some("Bar")),
        gpui::KeyBinding::new("escape", HideBar, Some("Bar")),
        gpui::KeyBinding::new("backspace", BackspaceKey, Some("Bar")),
        gpui::KeyBinding::new("delete", DeleteKey, Some("Bar")),
        gpui::KeyBinding::new("left", LeftKey, Some("Bar")),
        gpui::KeyBinding::new("right", RightKey, Some("Bar")),
        gpui::KeyBinding::new("home", HomeKey, Some("Bar")),
        gpui::KeyBinding::new("end", EndKey, Some("Bar")),
        gpui::KeyBinding::new("ctrl-a", SelectAll, Some("Bar")),
    ]);
}

/// The bar window's view.
pub struct BarView {
    state: Entity<BarState>,
    prompt: Entity<PromptInput>,
    shell: Entity<Shell>,
    _sub: Subscription,
    _sub_prompt: Subscription,
}

impl BarView {
    pub fn new(
        state: Entity<BarState>,
        prompt: Entity<PromptInput>,
        shell: Entity<Shell>,
        cx: &mut Context<Self>,
    ) -> Self {
        let sub = cx.observe(&state, |_this, _s, cx| cx.notify());
        let sub_prompt = cx.observe(&prompt, |_this, _p, cx| cx.notify());
        Self {
            state,
            prompt,
            shell,
            _sub: sub,
            _sub_prompt: sub_prompt,
        }
    }
}

/// Route one key action into the prompt doc + notify the IME layer.
fn prompt_edit(
    prompt: &Entity<PromptInput>,
    f: impl FnOnce(&mut super::input::PromptDoc),
    w: &mut Window,
    cx: &mut App,
) {
    prompt.update(cx, |p, cx| {
        f(&mut p.doc);
        w.notify_text_input_changed(&p.focus);
        cx.notify();
    });
}

impl Render for BarView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let running = state.mode == BarMode::Running;
        let status_color = match state.status {
            SessionStatus::Done => DIM,
            SessionStatus::Failed => RED,
            SessionStatus::Paused => WARN,
            _ => USER,
        };

        // Header: name + status + stop.
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().text_color(rgb(FG)).child("oxkite"))
                    .child(div().text_xs().text_color(rgb(DIM)).child("the kite"))
                    .child(
                        div()
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(PANEL))
                            .text_color(rgb(status_color))
                            .text_xs()
                            .child(format!("{:?}", state.status)),
                    )
                    .when(state.mic_active, |d| d.child(div().text_xs().child("🎙"))),
            );
        if running {
            let shell = self.shell.clone();
            header = header.child(
                div()
                    .id("stop")
                    .px_2()
                    .py_1()
                    .rounded(px(4.0))
                    .bg(rgb(PANEL))
                    .text_color(rgb(RED))
                    .text_xs()
                    .child("stop")
                    .on_click(move |_, _, cx| {
                        shell.update(cx, |s, cx| s.stop_session(cx));
                    }),
            );
        }

        // Transcript.
        let mut transcript = div()
            .id("transcript")
            .flex_1()
            .flex()
            .flex_col()
            .gap_1()
            .overflow_y_scroll()
            .py_2();
        for line in &state.transcript {
            let color = match line.kind {
                LineKind::Agent => FG,
                LineKind::Warn => WARN,
                LineKind::Status => DIM,
                LineKind::User => USER,
            };
            transcript = transcript.child(
                div()
                    .text_sm()
                    .text_color(rgb(color))
                    .child(line.text.clone()),
            );
        }

        // Pending review/ask card.
        let mut card_row = div().flex().flex_row().gap_2();
        let mut has_card = false;
        if let Some(p) = &state.pending {
            has_card = true;
            card_row = match p {
                Pending::Review { index, .. } => card_row
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(WARN))
                            .child(format!("approve action #{index}?")),
                    )
                    .child(
                        div()
                            .id("approve")
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(0xff7b4a))
                            .text_color(rgb(0x1a0a04))
                            .text_xs()
                            .child("approve")
                            .on_click({
                                let st = self.state.clone();
                                move |_, _, cx| {
                                    st.update(cx, |s, _| s.resolve_review(true));
                                }
                            }),
                    )
                    .child(
                        div()
                            .id("reject")
                            .px_2()
                            .py_1()
                            .rounded(px(4.0))
                            .bg(rgb(PANEL))
                            .text_color(rgb(RED))
                            .text_xs()
                            .child("reject")
                            .on_click({
                                let st = self.state.clone();
                                move |_, _, cx| {
                                    st.update(cx, |s, _| s.resolve_review(false));
                                }
                            }),
                    ),
                Pending::Ask { question, .. } => card_row.child(
                    div()
                        .text_sm()
                        .text_color(rgb(WARN))
                        .child(format!("agent asks: {question} — type the answer below")),
                ),
            };
        }

        // Prompt row: text + caret canvas registering the input handler.
        let prompt_text = self.prompt.read(cx).doc.doc.clone();
        let caret_u16 = byte_to_utf16(
            &self.prompt.read(cx).doc.doc,
            self.prompt.read(cx).doc.selection.end,
        );
        let focus = self.prompt.read(cx).focus.clone();
        let canvas_focus = focus.clone();
        let prompt_entity = self.prompt.clone();
        let placeholder = if state.mode == BarMode::Running {
            "answer the agent…"
        } else {
            "ask oxkite…"
        };
        let prompt_row = div()
            .flex()
            .flex_row()
            .items_center()
            .px_2()
            .py_1()
            .rounded(px(6.0))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(if prompt_text.is_empty() { DIM } else { FG }))
                    .child(if prompt_text.is_empty() {
                        placeholder.to_string()
                    } else {
                        prompt_text.clone()
                    }),
            )
            .child(
                canvas(
                    move |_, _, _| (),
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &canvas_focus,
                            ElementInputHandler::new(bounds, prompt_entity.clone()),
                            cx,
                        );
                        // Approximate caret (matches bounds_for_range's
                        // 8px/char estimate) — enough for a bar prompt.
                        let x = bounds.origin.x + px(caret_u16 as f32 * 8.0 + 2.0);
                        let mut b = gpui::PathBuilder::fill();
                        b.move_to(gpui::point(x, bounds.origin.y + px(4.0)));
                        b.line_to(gpui::point(x + px(1.5), bounds.origin.y + px(4.0)));
                        b.line_to(gpui::point(
                            x + px(1.5),
                            bounds.origin.y + bounds.size.height - px(4.0),
                        ));
                        b.line_to(gpui::point(
                            x,
                            bounds.origin.y + bounds.size.height - px(4.0),
                        ));
                        if let Ok(p) = b.build() {
                            window.paint_path(p, rgb(CARET));
                        }
                    },
                )
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .size_full(),
            )
            .relative();

        let mut key_ctx = KeyContext::default();
        key_ctx.add("Bar");
        let prompt = self.prompt.clone();
        let state_e = self.state.clone();
        let shell_e = self.shell.clone();
        div()
            .key_context(key_ctx)
            .track_focus(&focus)
            .on_action({
                let prompt = prompt.clone();
                let state = state_e.clone();
                let shell = shell_e.clone();
                move |_: &SubmitPrompt, _w, cx| {
                    let text = prompt.update(cx, |p, cx| {
                        let t = p.doc.submit();
                        cx.notify();
                        t
                    });
                    let Some(text) = text else { return };
                    // A live Ask card consumes the input as its answer.
                    let answered = state.update(cx, |s, _| s.resolve_ask(text.clone()));
                    if !answered {
                        shell.update(cx, |s, cx| s.submit_prompt(&text, cx));
                    }
                }
            })
            .on_action({
                let shell = shell_e.clone();
                move |_: &HideBar, _w, cx| shell.update(cx, |s, cx| s.hide_bar(cx))
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &BackspaceKey, w, cx| prompt_edit(&prompt, |d| d.backspace(), w, cx)
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &DeleteKey, w, cx| prompt_edit(&prompt, |d| d.delete(), w, cx)
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &LeftKey, w, cx| prompt_edit(&prompt, |d| d.move_left(), w, cx)
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &RightKey, w, cx| prompt_edit(&prompt, |d| d.move_right(), w, cx)
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &HomeKey, w, cx| prompt_edit(&prompt, |d| d.move_home(), w, cx)
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &EndKey, w, cx| prompt_edit(&prompt, |d| d.move_end(), w, cx)
            })
            .on_action({
                let prompt = prompt.clone();
                move |_: &SelectAll, w, cx| prompt_edit(&prompt, |d| d.select_all(), w, cx)
            })
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .child(header)
            .child(transcript)
            .when(has_card, |d| d.child(card_row))
            .child(prompt_row)
    }
}
