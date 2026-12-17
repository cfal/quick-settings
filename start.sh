#!/usr/bin/env bash
# Run Quick Settings and its device daemon in the current graphical session.
set -euo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
bin_dir="$script_dir/target/release"
: "${XDG_RUNTIME_DIR:?Start Quick Settings from your graphical session}"

if [[ ! -x "$bin_dir/qs" || ! -x "$bin_dir/deviced" ]]; then
    echo "Build Quick Settings first with cargo build --release --locked." >&2
    exit 1
fi

umask 077
exec 9>"$XDG_RUNTIME_DIR/quick-settings-launch.lock"
if ! flock -n 9; then
    echo "Quick Settings is already running." >&2
    exit 1
fi

pids=()
cleanup() {
    if (( ${#pids[@]} )); then
        kill -- "${pids[@]}" 2>/dev/null || true
        wait "${pids[@]}" 2>/dev/null || true
    fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

"$bin_dir/deviced" 9>&- &
pids+=("$!")
"$bin_dir/qs" 9>&- &
pids+=("$!")
wait -n "${pids[@]}"
