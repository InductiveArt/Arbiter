#!/usr/bin/env bash
# Stop gate: the graph plane in seconds. A finding blocks the stop and names
# what to read; the full judgment stays `arbiter gate .`. The session may sit
# in any subfolder, so the repository root comes from the harness.
#
# A session is held once to each set of findings: stopping again before the
# findings change, it has been told them, and those that stood before it are
# the user's to decide. What it was told is kept outside the repository, by
# the session the harness names on stdin.
set -uo pipefail
cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
session=$(sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -1)
found=$(arbiter find . 2>/dev/null)
if [ -z "$found" ]; then
  exit 0
fi
told="${TMPDIR:-/tmp}/arbiter-stop/${session:-unnamed}"
seen=$(printf '%s' "$found" | cksum)
if [ -f "$told" ] && [ "$(cat "$told")" = "$seen" ]; then
  exit 0
fi
mkdir -p "$(dirname "$told")" && printf '%s' "$seen" > "$told"
{
  echo "arbiter find . is not empty; run arbiter gate --fix . and read .arbiter/last/report.md."
  echo "Fix what your change caused. A finding that stood before your session is reported to"
  echo "the user, never fixed unasked; stop again once told, and the same findings do not hold you."
  echo "First findings:"
  echo "$found" | head -5
} >&2
exit 2
