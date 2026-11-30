#!/usr/bin/env bash
# Session gate: the graph plane in seconds. `start` records the findings that
# stand when a session begins; `stop` blocks on any finding not among them
# and names what to read, every time, so a session leaves nothing it caused
# and is never held by what stood before it. The full judgment stays
# `arbiter gate .`. A finding is known by all it says but its line, which an
# edit above it moves. The record is kept outside the repository, by the
# session the harness names on stdin, and is never taken again: a session
# resumed or compacted keeps the findings it began with. A session with no
# record began before this hook, and its first stop takes one.
set -uo pipefail
event=${1:-stop}
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
session=$(sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)
record="${TMPDIR:-/tmp}/arbiter-session/${session:-unnamed}"
found=$(arbiter find . 2>/dev/null)
unlined() { sed -E 's/"line":[0-9]+,?//'; }
if [ ! -f "$record" ]; then
  mkdir -p "$(dirname "$record")" && printf '%s\n' "$found" | unlined > "$record"
  exit 0
fi
if [ "$event" = start ] || [ -z "$found" ]; then
  exit 0
fi
new=$(printf '%s\n' "$found" | awk -v record="$record" '
  BEGIN { while ((getline known < record) > 0) seen[known] = 1 }
  { said = $0; sub(/"line":[0-9]+,?/, "", said); if (!(said in seen)) print }')
if [ -z "$new" ]; then
  exit 0
fi
{
  echo "arbiter find . names findings that did not stand when this session began; run"
  echo "arbiter gate --fix . and read .arbiter/last/report.md. Each is this session's to fix,"
  echo "unless another session editing the same tree caused it: then tell the user. New findings:"
  echo "$new" | head -5
} >&2
exit 2
