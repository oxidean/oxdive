# Brainstorm — Action::Unknown tolerance vs upfront honesty

Keep `Action::Unknown` tolerated (it's the unknown-variant
contract — deliberate). But once the model SEES the valid set, a
hallucinated variant becomes a visible model bug instead of our
gap: the corrective user message for Unknown should name the
variant it rejected so the model can self-correct — check whether
the existing Unknown path reports what it rejected (the parse error
text should name it; if not, append the variant list pointer).
