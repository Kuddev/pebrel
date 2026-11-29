#!/usr/bin/env bash
set -euo pipefail
app=$1
backend=$2
shift 2
export CAPTURE_DISPLAY="$DISPLAY"
out="$GITHUB_WORKSPACE/observations/${PACKAGE_KIND:-tar}/$backend"
mkdir -p "$out"
export XDG_RUNTIME_DIR="$RUNNER_TEMP/media-$backend"
install -d -m 0700 "$XDG_RUNTIME_DIR"
openbox >"$out/openbox.log" 2>&1 &
wm=$!
weston_pid=
cleanup() {
  if [[ -n "$weston_pid" ]]; then kill "$weston_pid" 2>/dev/null || true; fi
  kill "$wm" 2>/dev/null || true
}
trap cleanup EXIT
for attempt in $(seq 1 100); do
  if xprop -root _NET_SUPPORTING_WM_CHECK | grep -q 'window id'; then break; fi
  sleep .1
done
if [[ "$backend" == wayland ]]; then
  weston --backend=x11-backend.so --use-pixman --no-config --shell=kiosk-shell.so \
    --socket=wayland-pebrel --width=1280 --height=800 --idle-time=0 --log="$out/weston.log" &
  weston_pid=$!
  for attempt in $(seq 1 100); do
    [[ ! -S "$XDG_RUNTIME_DIR/wayland-pebrel" ]] || break
    kill -0 "$weston_pid"
    sleep .1
  done
  test -S "$XDG_RUNTIME_DIR/wayland-pebrel"
  export WAYLAND_DISPLAY=wayland-pebrel
  unset DISPLAY
else
  unset WAYLAND_DISPLAY
fi
python .github/qa/linux_media_pixels.py "$app" "$backend" "$out" "$@"
