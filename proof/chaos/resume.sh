#!/usr/bin/env bash
# Crash chaos harness: prove a durable workflow parked on a webhook wait
# survives kill -9 and resumes to completion on restart.
#
# Usage: proof/chaos/resume.sh [path-to-meltink-binary]
set -euo pipefail

BIN="${1:-./target/debug/meltink}"
PORT="${PORT:-4010}"
ROOT="$(mktemp -d)"
DB="$ROOT/state.db"
mkdir -p "$ROOT/workflows"
cp examples/durable-approval.meltink.yaml "$ROOT/workflows/durable-approval.meltink.yaml"

cleanup() { [[ -n "${SRV:-}" ]] && kill -9 "$SRV" 2>/dev/null || true; rm -rf "$ROOT"; }
trap cleanup EXIT

start_server() {
  ( cd "$ROOT" && "$OLDPWD/$BIN" serve --bind "127.0.0.1:$PORT" --db "$DB" \
      --plugins "$OLDPWD/plugins" >"$ROOT/srv.log" 2>&1 ) &
  SRV=$!
  for _ in $(seq 1 50); do
    curl -sf "http://127.0.0.1:$PORT/healthz" >/dev/null 2>&1 && return 0
    sleep 0.2
  done
  echo "server failed to start"; cat "$ROOT/srv.log"; exit 1
}

echo "== 1. start server, run durable workflow (parks on wait)"
start_server
RESP=$(curl -s -X POST "http://127.0.0.1:$PORT/api/workflows/durable-approval/run" \
  -H 'content-type: application/json' -d '{"payload":{"who":"ada"}}')
echo "run: $RESP"
EID=$(echo "$RESP" | jq -r .executionId)
TOKEN=$(echo "$RESP" | jq -r '.resumeToken // empty')
OUTCOME=$(echo "$RESP" | jq -r .outcome)
[[ "$OUTCOME" == "waiting" ]] || { echo "FAIL: expected waiting, got $OUTCOME"; exit 1; }
[[ -n "$TOKEN" ]] || { echo "FAIL: no resume token"; exit 1; }
echo "parked: exec=$EID token=${TOKEN:0:8}…"

echo "== 2. kill -9 the server mid-wait"
kill -9 "$SRV"; wait "$SRV" 2>/dev/null || true
SRV=""
echo "killed."

echo "== 3. restart server against the same SQLite DB"
start_server

echo "== 4. resume via capability URL"
RESUME=$(curl -s -X POST "http://127.0.0.1:$PORT/api/resume/$TOKEN" -d '{"approved":true}')
echo "resume: $RESUME"
STATUS=$(echo "$RESUME" | jq -r .status)
[[ "$STATUS" == "completed" ]] || { echo "FAIL: resume status=$STATUS"; exit 1; }

echo "== 5. assert execution completed and replay token is spent"
EXEC=$(curl -s "http://127.0.0.1:$PORT/api/executions/$EID")
echo "exec: $EXEC"
[[ "$(echo "$EXEC" | jq -r .status)" == "completed" ]] || { echo "FAIL: exec not completed"; exit 1; }
CODE=$(curl -s -o /dev/null -w '%{http_code}' -X POST "http://127.0.0.1:$PORT/api/resume/$TOKEN" -d '{}')
[[ "$CODE" == "409" ]] || { echo "FAIL: replay should be 409, got $CODE"; exit 1; }

echo "PASS: durable wait survived kill -9 and resumed to completion; token single-use."
