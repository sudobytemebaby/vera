#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
ZERO_SHA=0000000000000000000000000000000000000000
CURRENT_SHA="${CURRENT_SHA:-HEAD}"

if [ "${EVENT_NAME:-}" = pull_request ]; then
  RANGE="${PR_BASE_SHA:?Missing PR base}..${PR_HEAD_SHA:?Missing PR head}"
elif [ -n "${PUSH_BEFORE_SHA:-}" ] && [ "$PUSH_BEFORE_SHA" != "$ZERO_SHA" ]; then
  RANGE="$PUSH_BEFORE_SHA..$CURRENT_SHA"
else
  # Initial push: include the root commit; CURRENT_SHA^ does not exist yet.
  RANGE="$CURRENT_SHA"
fi

SUBJECTS="$(git log --no-merges --format=%s "$RANGE")"
STATUS=0
while IFS= read -r SUBJECT; do
  [ -n "$SUBJECT" ] || continue
  if sh "$ROOT/scripts/check-commit-subject.sh" "$SUBJECT"; then
    printf 'OK: %s\n' "$SUBJECT"
  else
    STATUS=1
  fi
done <<< "$SUBJECTS"
exit "$STATUS"
