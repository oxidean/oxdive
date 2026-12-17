# Cluster: kite mark design

Oxidean mark = faceted octahedron, oxide-orange facets (light TL → dark BR),
sharp vertical symmetry, on/near charcoal. The kite should look like the
same forge cut it.

## Option A — faceted kite diamond + tail (recommended)
- Kite silhouette = the octahedron's vertical diamond with a longer lower
  panel (kite body geometry). Same facet seams: 4 panels, oxide gradient
  light-TL → dark-BR.
- Thin curved tail dropping from the bottom vertex with 2 small bows —
  what makes it read "kite" instead of "diamond".
- On charcoal rounded tile (#16171a, radius matching squircle feel).
- Pro: instant visual kinship with the org mark; "the same crystal, flown".
  Con: facet math needs care at 16px (tails blur — tail may drop at <32px,
  which gen-icons.sh handles since rasters come from one SVG; consider a
  small-size variant without tail later).

## Option B — flat geometric kite
- Single-tone oxide kite + cross-strut lines. Cleaner at tiny sizes, weaker
  family continuity.

## Option C — abstract wind/glyph mark
- Breaks the faceted-gem motif; rejected.

**Recommendation: A**, with the tail drawn thin enough to survive 32px and
the silhouette staying inside the octahedron's bounding geometry so the two
marks sit naturally side-by-side.
