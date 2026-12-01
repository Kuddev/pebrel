#!/usr/bin/env bash
set -euo pipefail
cmd=(python .github/qa/profile_native_posix.py "$1/pebrel" "$1/pebrel-hook" "$2" "$RUNNER_TEMP/profile-observations/$2.json")
if [[ "$RUNNER_OS" == macOS ]]; then
  exec caffeinate -di "${cmd[@]}"
fi
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
trap 'rmdir "$XDG_RUNTIME_DIR" 2>/dev/null || true' EXIT
xvfb-run -a -s '-screen 0 1600x1000x24' bash -ec '
  openbox >/dev/null 2>&1 &
  for i in {1..60}; do wmctrl -m >/dev/null 2>&1 && break; sleep 0.1; done
  wmctrl -m >/dev/null
  "$@"
' -- "${cmd[@]}"
