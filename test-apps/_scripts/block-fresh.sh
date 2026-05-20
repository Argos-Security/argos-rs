#!/bin/bash
# BLOCK test that uses a unique X-Forwarded-For IP per call.
#
# Why: the live backend has auto-block enabled. Once it sees an XSS from
# 127.0.0.1 (the localhost we hit from), it adds 127.0.0.1 to the dashboard
# blocklist. The NEXT request from the same IP gets blocked at the cheap
# `checkAccess` step BEFORE the new XSS payload is even inspected.
#
# That means the "BLOCK" we see on subsequent runs is the blocklist cache,
# NOT a fresh ingest verdict. To verify the middleware truly inspects body
# content, we need a fresh IP each time.
#
# Usage:  block-fresh.sh <port> <label>

set -u
PORT="${1:?port required}"
LABEL="${2:-test}"

# Use a unique RFC5737 documentation-range IP per call so we never collide
# with the host's real IP or with a previous test's IP.
FAKE_IP="198.51.100.$(( (RANDOM % 250) + 2 ))"

PAYLOAD='{"text":"<script>alert(1)</script>"}'

out=$(curl -s -o /dev/null --max-time 10 \
  -X POST "http://localhost:$PORT/api/todos" \
  -H 'content-type: application/json' \
  -H "x-forwarded-for: $FAKE_IP" \
  -H "x-user-id: attacker-smoke-test-$$" \
  -d "$PAYLOAD" \
  -w '%{http_code}|%header{x-argos-verdict}|%header{x-argos-reason}' 2>/dev/null)

status=${out%%|*}
rest=${out#*|}
verdict=${rest%%|*}
reason=${rest##*|}

ok="✓"; fail="✗"
if [[ "$status" = "403" ]] || [[ "${verdict^^}" = "BLOCK" ]]; then
  echo "[$LABEL] BLOCK=$ok status=$status verdict='${verdict:-<none>}' (ip=$FAKE_IP)"
  exit 0
else
  echo "[$LABEL] BLOCK=$fail status=$status verdict='${verdict:-<none>}' (ip=$FAKE_IP — XSS not blocked)"
  exit 1
fi
