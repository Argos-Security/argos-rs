#!/bin/bash
# Test that the Argos SDK actually blocks a malicious payload.
#
# Sends a known-blockable XSS payload at POST /api/todos and verifies the
# SDK returns 403 with the X-Argos-Verdict: BLOCK header.
#
# Usage:  block.sh <port> <label>

set -u
PORT="${1:?port required}"
LABEL="${2:-test}"

PAYLOAD='{"text":"<script>alert(1)</script>"}'

out=$(curl -s -o /dev/null --max-time 10 \
  -X POST "http://localhost:$PORT/api/todos" \
  -H 'content-type: application/json' \
  -H 'x-user-id: attacker-smoke-test' \
  -d "$PAYLOAD" \
  -w '%{http_code}|%header{x-argos-verdict}|%header{x-argos-reason}' 2>/dev/null)

status=${out%%|*}
rest=${out#*|}
verdict=${rest%%|*}
reason=${rest##*|}

ok="✓"; fail="✗"
if [[ "$status" = "403" ]] || [[ "${verdict^^}" = "BLOCK" ]]; then
  echo "[$LABEL] BLOCK=$ok status=$status verdict='${verdict:-<none>}'"
  exit 0
else
  echo "[$LABEL] BLOCK=$fail status=$status verdict='${verdict:-<none>}' (XSS not blocked — middleware not wired?)"
  exit 1
fi
