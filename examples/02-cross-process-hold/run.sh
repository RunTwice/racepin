#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$DIR/../.." && pwd)"
BIN="/tmp/racepin_ex02_worker"
CTRL="/tmp/racepin_ex02_ctrl"
OUT="/tmp/racepin_ex02_receipt.json"
RACEPIN="${RACEPIN_BIN:-}"
if [ -z "$RACEPIN" ]; then
  if command -v racepin >/dev/null 2>&1; then
    RACEPIN="$(command -v racepin)"
  else
    RACEPIN="$REPO_ROOT/target/debug/racepin"
  fi
fi

rm -rf "$CTRL" "$OUT"
g++ -std=c++17 -O0 -g "$DIR/worker.cpp" -o "$BIN"

"$RACEPIN" hold \
  --point commit_prepare \
  --control-dir "$CTRL" \
  --hold-ms 5000 \
  --json -- "$BIN" > "$OUT" &
RP_PID=$!

for _ in $(seq 1 200); do
  if [ -f "$CTRL/ready.json" ]; then
    break
  fi
  sleep 0.01
done
test -f "$CTRL/ready.json"
echo "=== Coordinator saw worker paused at ready.json ==="
cat "$CTRL/ready.json"
# Perform colliding external action here, then release worker:
touch "$CTRL/release"

wait "$RP_PID"
cat "$OUT"
python3 - "$OUT" <<'PY'
import json, sys
r = json.load(open(sys.argv[1]))
assert r["verdict"] == "triggered", r
assert r["external_releases"] == 1, r
assert r["timeout_releases"] == 0, r
print("EXAMPLE_02_OK: external hold/release coordinated cleanly")
PY
rm -rf "$CTRL" "$OUT" "$BIN"
