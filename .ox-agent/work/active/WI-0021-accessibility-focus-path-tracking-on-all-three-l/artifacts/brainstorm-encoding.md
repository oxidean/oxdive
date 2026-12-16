# Brainstorm — focus_path entry encoding

What does each `String` in `focus_path: Vec<String>` carry?

## Option A — roles only (recommended)

`["application", "frame", "edit"]` — bare role names, lowercased,
root→focused, matching `AxSelector.path`'s ancestor-role-subsequence
semantics exactly (`resolve.rs::path_satisfies`).

- A populated `focus_path` is a *valid selector path* — a consumer can
  feed it into `Ax { role: _, path: Some(focus_path) }` and re-resolve
  the focused element. Structural reuse is the point of the field.
- The focused *app name* isn't lost: it already lives on the app node's
  `name` — the model reads `root.children[i]` where the path's first
  segment indexes.
- Cheap: roles are already collected during every walk.

## Option B — role+name composite

`["application:Terminal", "frame:shell", "edit"]`.

- More self-describing in raw JSON dumps.
- Breaks selector-path compat (extra `:` parse + names aren't stable
  identifiers) for marginal readability gain the tree already provides.

## Option C — free-form breadcrumbs

`["app=Terminal", "window=shell", "widget=edit@3"]` (position hints).

- Disambiguates re-resolution (position index) but invents a second
  selector dialect — `path_satisfies` can't consume it, two grammars to
  maintain.

## Resolution direction

**A** — the field's doc says "selector path"; only option A is one.
