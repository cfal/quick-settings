#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
mkdir -p target/release
# Replace the file atomically in case an earlier build is mapped into Waybar.
cc -Wall -Wextra -Werror -O2 -fPIC -shared waybar/anchors.c $(pkg-config --cflags --libs gtk+-3.0) -o target/release/qs-anchors.so.new
mv -f target/release/qs-anchors.so{.new,}
