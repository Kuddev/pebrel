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
motion_pid=
if [[ ${MOTION_PROVIDER:-} == standard ]]; then
  /usr/bin/python3 .github/qa/linux_motion_portal.py >"$out/portal.log" 2>&1 &
  motion_pid=$!
  gdbus wait --session --timeout 12 org.freedesktop.portal.Desktop
fi
openbox >"$out/openbox.log" 2>&1 &
wm=$!
weston_pid=
cleanup() {
  if [[ -n "$motion_pid" ]]; then kill "$motion_pid" 2>/dev/null || true; fi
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
export XDG_CURRENT_DESKTOP=GNOME
export XDG_CONFIG_HOME="$RUNNER_TEMP/config-$backend"
mkdir -p "$XDG_CONFIG_HOME/xdg-desktop-portal"
printf '[preferred]\ndefault=gtk\norg.freedesktop.impl.portal.FileChooser=gtk\n' > "$XDG_CONFIG_HOME/xdg-desktop-portal/portals.conf"
dbus-update-activation-environment XAUTHORITY XDG_CONFIG_HOME XDG_RUNTIME_DIR XDG_CURRENT_DESKTOP
if [[ "$backend" == wayland ]]; then
  dbus-update-activation-environment WAYLAND_DISPLAY
else
  dbus-update-activation-environment DISPLAY
fi
python .github/qa/linux_media_motion.py "$app" "$backend" "$out" "$@"
