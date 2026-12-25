#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$DIR/../.." && pwd)"
BIN="/tmp/racepin_ex01_bank_race"
RACEPIN="${RACEPIN_BIN:-}"
if [ -z "$RACEPIN" ]; then
  if command -v racepin >/dev/null 2>&1; then
    RACEPIN="$(command -v racepin)"
  else
    RACEPIN="$REPO_ROOT/target/debug/racepin"
  fi
fi

g++ -std=c++17 -O0 -g -pthread "$DIR/bank_race.cpp" -o "$BIN"

echo "=== 1. Native runs (race stays hidden) ==="
for i in 1 2 3 4 5; do
  "$BIN"
  echo "native run $i: exit 0"
done

echo "=== 2. racepin barrier (deterministic reproduction) ==="
RECEIPT="$("$RACEPIN" barrier \
  --point-a before_deduct \
  --point-b concurrent_withdraw \
  --hold-ms 2000 \
  --release-order b-first \
  --gap-ms 25 \
  --json -- "$BIN")"
echo "$RECEIPT"

python3 - <<PY
import json, sys
r = json.loads("""$RECEIPT""")
assert r["verdict"] == "triggered", r
assert r["rendezvous_count"] >= 1, r
assert r["exit_code"] == 42, r
print("EXAMPLE_01_OK: overdraft reproduced deterministically (exit_code=42)")
PY
rm -f "$BIN"
