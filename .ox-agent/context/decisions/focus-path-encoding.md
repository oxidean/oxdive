# Decision: `focus_path` entries are bare roles (selector-compatible)

Status: accepted 2026-12-16 (WI-0021 brainstorming).

## Decision

`AxTree.focus_path` carries lowercased **role names only**,
root→focused — `["application","frame","edit"]` — matching
`AxSelector.path`'s ancestor-role-subsequence semantics
(`resolve.rs::path_satisfies`, `uia.rs::path_satisfies`).

## Rationale

- The field's doc says "selector path": only roles-only *is* one — a
  populated `focus_path` feeds directly back into
  `AxSelector{ path: Some(..) }` for re-resolution.
- App identity isn't lost: the focused app's name lives on its tree
  node's `name` field, indexed by the path's first segment.
- Roles are already collected during every walk — zero extra IPC.

## Rejected

- `role:name` composites — breaks selector compatibility for readability
  the tree already provides.
- Free-form breadcrumbs (`app=X@3`) — a second, incompatible selector
  dialect.

## Risks

- Role-only paths don't uniquely re-resolve (subsequence match hits the
  first candidate) — accepted: the field is informational first,
  re-resolution opportunistic.
