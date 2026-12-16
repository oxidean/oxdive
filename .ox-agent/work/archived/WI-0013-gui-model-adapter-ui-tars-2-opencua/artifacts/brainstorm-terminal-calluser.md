# Cluster: call_user & other terminal ops

## call_user()
Model asks for human help (login, captcha, "I can't"). Options:
(a) Event::Chunk marker + Status(Paused) — parks session for steer,
    resume on next prompt; (b) Event::Done — drops session, loses
    context; (c) Event::Error — harsh, misclassifies a legit ask.
Lean: (a) — Paused already exists, steer completes the loop; matches
SkyDive's "agent asks user" semantics.

## finished()
→ Event::Done{summary: content}. If `content` empty → summary "done".

## wait()
→ Action Wait 5000 (model doc's own contract: "sleep 5s then
screenshot" — the next-turn frame IS the post-wait observation).

## Unknown/unsupported ops
press_home/back/enter (mobile ops) → parse error → corrective path;
never silently map to desktop guesses.

## open_app (mobile op)
UI-TARS mobile-only — same reject; desktop path is Start-menu typing,
not a first-class action in v1.
