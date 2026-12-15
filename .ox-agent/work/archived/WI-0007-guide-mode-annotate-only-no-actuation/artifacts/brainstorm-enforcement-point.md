# Option analysis — where Guide-mode enforcement lives

## A. Prompt-only enforcement

Inject "guide mode: never emit actuation actions, only annotate and explain"
into the provider system preamble; the loop executes whatever comes back.

- Pros: zero loop code; provider naturally speaks in guide register.
- Cons: no real guarantee — a model emitting `left_click` still actuates.
  Safety-relevant claim backed by a prompt suggestion is exactly the failure
  pattern the gate was built to avoid.
- Verdict: insufficient alone.

## B. Loop-filter enforcement

`SessionLoop` carries `mode`; `on_batch` partitions each batch into
actuation vs non-actuation before `run_batch`. Actuation actions never reach
the executor regardless of what the model emitted.

- Pros: hard guarantee at the single dispatch seam; testable with
  `FakeComputer` (assert zero `act` calls); no trust in model compliance.
- Cons: if silent, the provider can't learn actuation was dropped — needs a
  result-channel signal (that's decision 2, not this one).
- Verdict: required.

## C. Defense in depth (prompt + loop filter) — RECOMMENDED

Prompt preamble sets the register so a well-behaved model stays annotate-only
(fewer wasted turns); the loop filter makes it a guarantee. The two layers
fail independently: prompt drift degrades to dropped actuation (safe), and
the filter alone still contains a hostile/confused model.

- Cons: prompt text is a second place the mode must be threaded (minor).
