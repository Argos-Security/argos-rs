#!/bin/bash
# Smoke-test a single backend on a given port.
#
# Usage:  smoke.sh <port> <label>   (server must already be listening)

set -u
PORT="${1:?port required}"
LABEL="${2:-test}"

ok="✓"
fail="✗"

code() {
  curl -s -o /dev/null -w "%{http_code}" --max-time 5 "$1" 2>/dev/null || echo "000"
}
codepost() {
  curl -s -o /dev/null -w "%{http_code}" --max-time 5 -X POST \
    -H "content-type: application/json" -d "$2" "$1" 2>/dev/null || echo "000"
}

c1=$(code "http://localhost:$PORT/")
c2=$(code "http://localhost:$PORT/api/todos")
c3=$(codepost "http://localhost:$PORT/api/todos" '{"text":"hello"}')

mark() {
  case "$1" in
    2*) echo -n "$ok $1" ;;
    *)  echo -n "$fail $1" ;;
  esac
}

echo "[$LABEL]  /=$(mark $c1)  /api/todos=$(mark $c2)  POST=$(mark $c3)"

# Exit 0 only if all three were 2xx
[[ $c1 = 2* && $c2 = 2* && $c3 = 2* ]]
