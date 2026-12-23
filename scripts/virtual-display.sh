#!/usr/bin/env bash
# Run a command on a virtual Wayland session (KWin): the same GTK backend as on a
# desktop, but nothing appears on your screen. Broadway is not enough: it does
# not lay the window out again without a browser connected.
set -euo pipefail
runtime=$(mktemp -d)
trap 'rm -rf "$runtime"' EXIT
export XDG_RUNTIME_DIR=$runtime GSETTINGS_BACKEND=memory GTK_A11Y=none
unset DISPLAY WAYLAND_DISPLAY

# A bus that starts no services: the desktop portals would only fail here
cat >"$runtime/bus.conf" <<'EOF'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF

dbus-run-session --config-file="$runtime/bus.conf" -- bash -c '
  kwin_wayland --virtual --no-lockscreen --socket lambda --width 1400 --height 900 \
    >"$XDG_RUNTIME_DIR/kwin.log" 2>&1 &
  trap "kill $!" EXIT
  for _ in {1..50}; do [ -S "$XDG_RUNTIME_DIR/lambda" ] && break; sleep 0.1; done
  GDK_BACKEND=wayland WAYLAND_DISPLAY=lambda LAMBDA_VIRTUAL_DISPLAY=1 "$@"
' bash "$@"
