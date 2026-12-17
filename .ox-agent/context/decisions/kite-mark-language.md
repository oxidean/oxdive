# Decision: OxKite mark — faceted kite diamond derived from the Oxidean octahedron

Status: decided (WI-0031 ADR, 2026-12-17)

## Context

The org mark is a faceted octahedron in oxide-orange facets. The product
needs an original mark that reads as family.

## Decision

- Mark = vertical kite silhouette sharing the octahedron's bounding
  geometry and facet seams: four panels, oxide gradient light top-left →
  dark bottom-right.
- A thin curved tail with two small bows from the bottom vertex makes it
  read "kite" rather than "diamond". Tail may be dropped below ~32px if it
  blurs; one SVG drives all rasters via `gen-icons.sh`.
- App icon sits on a charcoal rounded tile (`#16171a`); the bare mark stays
  transparent-bg for reuse (docs, README, site).

## Consequences

- The two marks (forge octahedron, oxkite) sit naturally side-by-side —
  "the same crystal, flown".
- Icon assets remain single-source-of-truth in `packaging/icon.svg`.
