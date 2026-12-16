# Brainstorm — WI-0027 shape

- **A. Separate template + generator (`PKGBUILD.src.template`,
  `gen-pkgbuild-src.sh`), second AUR repo `oxdive.git`** — mirrors
  the -bin machinery one-for-one; both AUR packages coexist per
  convention (-bin + source). Recommended.
- B. One template with a mode flag — saves a file but entangles two
  distinct PKGBUILDs (different source/check/package bodies). Rejected.
- C. Publish only as release asset, no `oxdive.git` AUR push —
  half-delivers; the push is same-cost as -bin's (same AUR_KEY gate).
  Rejected.

Tag-tarball sha: fetched in-job (download+sha256sum) — can't precompute
(archive is generated when the tag lands).
