#!/bin/sh
# A file dropped on the window from another program, in a private Xvfb
# (tests/drop.rs): the window takes it, fetches the list and opens it.
#
#   tests/drop.sh [DISPLAY_NUMBER]     (default 82)
set -eu
cd "$(dirname "$0")/.."
n=${1:-82}
i=0
while [ -e "/tmp/.X$n-lock" ] && [ $i -lt 50 ]; do sleep 0.1; i=$((i + 1)); done
[ ! -e "/tmp/.X$n-lock" ] || { echo "display :$n is in use" >&2; exit 1; }
Xvfb ":$n" -screen 0 1280x800x24 -nolisten tcp >/dev/null 2>&1 &
xvfb=$!
trap 'kill $xvfb 2>/dev/null; wait $xvfb 2>/dev/null || true' EXIT INT TERM
i=0
until xdpyinfo -display ":$n" >/dev/null 2>&1 || [ $i -ge 100 ]; do sleep 0.1; i=$((i + 1)); done
DISPLAY=":$n" NIRUEDITVIEW_XVFB=1 cargo test ${CARGO_ARGS:---locked} --test drop -- --test-threads=1 --nocapture
