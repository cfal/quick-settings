#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
mkdir -p target
cc -Wall -Wextra -Werror -O2 -o target/anchors-test waybar/anchors-test.c $(pkg-config --cflags --libs gtk+-3.0)
# The mock module starts at 900 and the event is 30 pixels inside.
result=$(target/anchors-test /usr/bin/echo)
[[ $result == 'cpu 930 '*eDP-1* ]] || { printf 'Unexpected launch arguments: %s\n' "$result" >&2; exit 1; }
