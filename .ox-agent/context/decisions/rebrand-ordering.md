# Decision: rebrand ordering — code+brand PR first, repo rename last

Status: decided (WI-0031 ADR, 2026-12-17)

## Context

Renaming the GitHub repo before code lands forces every CI badge, URL, and
link to be correct against a moving target; renaming after means the repo
takes the product's name once it actually is the product.

## Decision

- Order: `rename/oxkite` branch → rename + brand implementation → PR →
  green CI → squash-merge → `gh repo rename oxkite` → local
  `git remote set-url` + dir `mv` → verify clean.
- GitHub's redirect keeps old URLs working for git ops, so post-merge
  rename carries no availability risk.
- `.ox-agent/work/archived/**`, `runtime/**`, `events.ndjson` and git
  history are preserved verbatim — they are provenance of "oxdive" and
  stay honest history.
- Deferred to follow-ups: oxidean.dev product page + docs bundle wiring
  (separate repo per the docs-manifest contract), crates.io reservation.

## Consequences

- CI evidence for the rename lands on `oxidean/oxdive`, then the repo
  becomes `oxidean/oxkite`; links in older docs/commits keep resolving via
  redirect.
