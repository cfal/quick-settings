#!/usr/bin/env bash
# The popup can run alongside an already running Waybar.
exec "$(dirname -- "${BASH_SOURCE[0]}")/start.sh"
