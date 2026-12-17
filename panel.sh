#!/usr/bin/env bash
# Usage: panel.sh NAME [x in logical pixels] [comma-separated monitor candidates]
set -euo pipefail
panel=${1:-main}
x=${2:--1}
outputs=${3:-}
case "$panel" in
    main|wifi|bluetooth|cpu|brightness|power|audio|mobile|calendar|close) ;;
    *) echo "Unknown panel: $panel" >&2; exit 2 ;;
esac
[[ "$x" =~ ^(-1|[0-9]{1,6})$ && "$outputs" =~ ^[a-zA-Z0-9_.,-]*$ ]] || exit 2
if [[ "$(busctl --user call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus NameHasOwner s com.niri.bar)" != "b true" ]]; then
    [[ "$panel" != close ]] || exit 0
    systemctl --user start quick-settings.service
fi
exec gdbus call --session --dest com.niri.bar --object-path /com/niri/bar \
    --method org.gtk.Actions.Activate panel "[<('$panel', $x, '$outputs')>]" '{}' >/dev/null
