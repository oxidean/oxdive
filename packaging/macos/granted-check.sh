#!/usr/bin/env bash
# Granted-runtime validation harness for macOS (WI-0028).
# Runs on a Mac that ALREADY holds the three TCC grants (Screen
# Recording, Accessibility, Input Monitoring) — hosted CI cannot be
# granted under SIP, so this is the script a real operator or a
# self-hosted runner executes.
#
# Steps: doctor preflight (grant gate) -> serialized e2e suite
# (session loop on the real substrate) -> PASS/FAIL report.
#
# Usage:
#   granted-check.sh [--bin /path/to/oxdive]
#   granted-check.sh --help
# Binary resolution order:
#   1. --bin argument, 2. dist/Oxdive.app (codesign-verified),
#   3. cargo dev path (grants bind to the TERMINAL app).
set -euo pipefail

usage() {
  sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
}

BIN=""
while [ $# -gt 0 ]; do
  case "$1" in
    --bin) BIN="${2:?--bin needs a path}"; shift 2 ;;
    --help|-h) usage; exit 0 ;;
    *) echo "unknown arg: $1" >&2; usage; exit 2 ;;
  esac
done

# Resolve repo root against the CALLER's cwd before cd'ing anywhere
# (WI-0015 review lesson).
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

IDENTITY="terminal (cargo dev path)"
resolve_bin() {
  if [ -n "$BIN" ]; then
    if [ ! -x "$BIN" ]; then
      echo "FAIL: --bin $BIN is not executable" >&2; exit 2
    fi
    IDENTITY="explicit --bin ($BIN)"
    return
  fi
  local app_bin="dist/Oxdive.app/Contents/MacOS/oxdive"
  if [ -x "$app_bin" ] && codesign --verify "dist/Oxdive.app" >/dev/null 2>&1; then
    BIN="$app_bin"
    IDENTITY="signed .app (stable TCC identity)"
    return
  fi
  BIN=""   # cargo path — resolved lazily
}

echo "== oxdive granted-runtime check (macOS) =="
resolve_bin
echo "identity: $IDENTITY"
echo

echo "-- step 1/3: TCC preflight (oxdive doctor) --"
set +e
if [ -n "$BIN" ]; then
  DOCTOR_OUT=$("$BIN" doctor 2>&1)
else
  DOCTOR_OUT=$(cargo run -q -p oxdive -- doctor 2>&1)
fi
DOCTOR_RC=$?
set -e
echo "$DOCTOR_OUT"
if [ "$DOCTOR_RC" -ne 0 ]; then
  echo
  echo "FAIL: critical TCC grants missing (doctor exit $DOCTOR_RC)."
  echo "Grant Screen Recording + Accessibility + Input Monitoring to"
  echo "the identity above, then re-run. Details:"
  echo "docs/macos-granted-runtime.md"
  exit 1
fi
echo

echo "-- step 2/3: e2e suite on the real substrate --"
set +e
E2E_OUT=$(OXDIVE_TEST_DISPLAY=1 cargo test -p oxdive e2e_ -- --ignored --test-threads 1 2>&1)
E2E_RC=$?
set -e
echo "$E2E_OUT"
echo

echo "-- step 3/3: report --"
echo "preflight doctor:   rc=$DOCTOR_RC"
echo "e2e suite:          rc=$E2E_RC"
echo "identity:           $IDENTITY"
if [ "$E2E_RC" -ne 0 ]; then
  echo "RESULT: FAIL"
  exit 1
fi
echo "RESULT: PASS"
