# Option cluster — validation scope

## Option A: reuse the existing e2e suite (4 tests + wiremock)
pointer_pos arm + cfg widen makes all current e2e tests runnable on
macOS with zero new test code. Grant preflight via doctor exit code.
+ real end-to-end coverage (session loop + frames + pointer + deny)
  for ~2 new arms of code
- heavier than a minimal probe; needs cargo test
## Option B: minimal dedicated smoke (capture frame + pointer delta)
A single tiny test/script doing just capture→assert + move→assert.
+ fast, low blast radius
- duplicates coverage already written; the session-loop test IS the
  meaningful granted-runtime check
## Recommendation: A — the whole point of the WI is running THE real
loop granted; a reduced smoke would under-validate.
