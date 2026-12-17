# Quick Settings for Waybar

This local branch of [Quick Settings](https://github.com/parth-sarthi-code/quick-settings) provides independent GTK4 panels for a horizontal Waybar at the top of a Wayland display. The combined view is optional. A single window switches between pages, and each page refreshes its readings while visible.

## Use

| Page | Contents |
| --- | --- |
| `brightness` | Adjust the backlight by 20 percentage points at a time with a 1% floor. Only the buttons write brightness. |
| `wifi` | Toggle Wi-Fi, list nearby access points, join or disconnect. New personal WPA networks prompt for a password. Open Wi-Fi Settings for enterprise credentials. |
| `mobile` | Toggle mobile data and connect or disconnect saved mobile broadband profiles. Mobile Settings opens the GNOME modem panel. |
| `bluetooth` | Show devices known to BlueZ in connected, paired and unpaired order. Connect or disconnect here. Pairing and discovery open Blueman. |
| `audio` | Choose default input and output, adjust volume and mute each independently. |
| `cpu` | Total and per-CPU use, load averages and CPU temperature if available. |
| `power` | Battery, available power profiles and confirmed session actions. |
| `calendar` | Browse months and years, select a day or return to today. The calendar resets to today on opening. |
| `main` | Open the combined dashboard. |

Click again, press Escape or click the close button to dismiss. The grid button opens the dashboard. The window also hides when it loses keyboard focus.

Wi-Fi, Bluetooth and mobile data show the radio state next to each name on the dashboard and in the individual panels. Green means on, gray means off and a question mark means the state is unknown. A radio can be on without a connection.

The Waybar example binds the clock's left click to the calendar. Set `"format-alt-click": "click-right"` in the clock module to keep the time/date toggle on right-click.

```sh
./panel.sh bluetooth
./panel.sh brightness 900 eDP-1
./panel.sh close
```

The optional arguments are the x coordinate in logical pixels from the left of the display and the output connector. With no coordinates the panel opens at the top right of the first output. The GTK action is `com.niri.bar panel` with parameter type `(sis)`. The old `gapplication action com.niri.bar toggle` still opens the dashboard when the service is running.

## Build and install

Build with a current Rust toolchain, GTK4, gtk4-layer-shell, GTK3 development files, a C compiler and pkg-config. Runtime tools include systemd user services, gdbus, busctl, brightnessctl, pactl with PipeWire-Pulse, nmcli with NetworkManager, BlueZ and a compatible power-profiles D-Bus service such as tuned-ppd. Blueman and GNOME Settings handle the optional external dialogs.

```sh
cargo build --locked --release
./waybar/build.sh
install -Dm755 target/release/qs-anchors.so ~/.local/lib/waybar/qs-anchors.so
install -Dm644 quick-settings.service ~/.config/systemd/user/quick-settings.service
systemctl --user daemon-reload
```

The supplied systemd unit assumes a checkout at `~/scratch/quick-settings`. Adjust `ExecStart` if needed. The first click starts the unit. It runs the popup and its private device daemon as the logged-in user until stopped or the graphical session ends. Stop it with `systemctl --user stop quick-settings.service`. For development you can also run `./start.sh` in a terminal.

## Connect the bar

Merge the `cffi/qs-anchors` section of [waybar/config](waybar/config) into your existing Waybar config, set both absolute paths, then add `"cffi/qs-anchors"` once to the end of `modules-right`. Use `left-`, `middle-` or `right-` followed by the GTK widget name without the CSS hash. A custom network widget, for example, uses `left-custom-network`. Set the value to a page name. Keep the visible module in the bar and take it out of any click-to-reveal group using the same gesture.

The GTK3 helper takes no space. It attaches only to the configured event boxes, translates the local pointer position to the bar and passes the output's CSS classes as connector candidates. It launches a fixed executable with separate arguments. The GTK4 window respects the bar's exclusive zone and clamps its horizontal position to the output. This assumes a full-width top bar with no horizontal outer margin. Other clicks and scrolling stay with Waybar.

A normal Waybar `"on-click": "/absolute/path/panel.sh cpu"` also works without CFFI, with the top-right fallback. Waybar 0.16's [click implementation](https://github.com/Alexays/Waybar/blob/0.16.0/src/AModule.cpp#L244-L266) supplies percentages inside the module.

Reload Waybar for config changes. After rebuilding the CFFI library, replace the installed library atomically and restart Waybar to load the new code. After rebuilding Rust, restart the user service or stop it and click a module.

## Development and tests

Register a new widget in `src/ui/quick_settings.rs` and its name in `panel.sh`. Use `refresh_while_mapped` for read-only polling and explicit user gestures for writes. GTK styling lives in `src/ui/panel.css`. The Wi-Fi page hands new personal credentials directly to NetworkManager with [AddAndActivateConnection](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.html). NetworkManager manages saved profiles.

```sh
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
./waybar/test.sh
```

The GTK3 mock test needs a graphical session and uses an offscreen window. It checks click translation, other mouse buttons and cleanup without touching desktop settings.
