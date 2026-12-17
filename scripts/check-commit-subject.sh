#!/usr/bin/env sh
# Same Conventional Commits rule for the local hook and GitHub Actions.
set -eu

PATTERN='^(feat|fix|infra|refactor|test|docs|ci|style|chore)(\([a-z0-9-]+\))?: [[:graph:]].{0,99}$'
SUBJECT="${1:-}"
if ! printf '%s\n' "$SUBJECT" | grep -qE "$PATTERN"; then
  printf 'Invalid commit subject: %s\nExpected: type(scope): description (1-100 description characters)\n' "$SUBJECT" >&2
  exit 1
fi
