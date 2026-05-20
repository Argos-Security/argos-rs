#!/bin/bash
# Verify the SpecValidator is wired into the SDK.
#
# After the app has booted and served at least one request, the SDK's
# SpecValidator should have logged one of these phrases (regardless of
# whether the spec actually loaded successfully):
#
#   "OpenAPI spec loaded"                     ← happy path
#   "Spec validator will retry/initialize"    ← couldn't fetch, will retry
#   "Background spec refresh failed"          ← refresh attempt happened
#
# If none appear, the SpecValidator wasn't instantiated at all.
#
# Usage:  spec-probe.sh <logfile> <label>

set -u
LOG="${1:?logfile required}"
LABEL="${2:-test}"

ok="✓"; fail="✗"

if grep -qE "Argos.*[Ss]pec|sdk_validation|OpenAPI spec" "$LOG" 2>/dev/null; then
  hit=$(grep -E "Argos.*[Ss]pec|sdk_validation|OpenAPI spec" "$LOG" | head -1 | tr -s ' ' | cut -c1-80)
  echo "[$LABEL] spec=$ok ${hit:-(found)}"
  exit 0
else
  echo "[$LABEL] spec=$fail (no SpecValidator activity in logs)"
  exit 1
fi
