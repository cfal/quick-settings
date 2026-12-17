use gtk4::{
    gdk, glib, prelude::*, Application, ApplicationWindow, Box, Button, Grid, Label, Orientation,
    Stack,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use super::{
    audio, bluetooth::BluetoothView, brightness, calendar, cpu, mobile, power, radio, tiles,
    wifi::WifiView,
};
use crate::services::{device_client::DeviceClient, deviced::Radio, runtime};

const WIDTH: i32 = 380;
const GAP: i32 = 6;

#[derive(Clone)]
pub struct QuickSettings {
    window: ApplicationWindow,
    stack: Stack,
    blurred: Rc<Cell<Option<Instant>>>,
}

// Niri can deliver focus loss before Waybar finishes launching panel.sh.
// Consume that dismissal only for the same panel, once, on the same output.
fn should_close(visible: bool, same: bool, from_bar: bool, since_blur: Option<Duration>) -> bool {
    same && (visible
        || (from_bar && since_blur.is_some_and(|age| age < Duration::from_millis(200))))
}

fn left(x: i32, screen: i32, width: i32) -> i32 {
    let end = (screen - width - GAP).max(0);
    if x < 0 {
        end
    } else {
        (x - width / 2).clamp(GAP.min(end), end)
    }
}

impl QuickSettings {
    pub fn new(app: &Application, client: Arc<DeviceClient>) -> Self {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Quick Settings")
            .default_width(WIDTH)
            .resizable(false)
            .hide_on_close(true)
            .build();
        window.init_layer_shell();
        window.set_namespace("quick-settings");
        window.set_layer(Layer::Overlay);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        // Niri already removes the bar's exclusive zone from usable space.
        window.set_exclusive_zone(0);
        window.set_margin(Edge::Top, GAP);
        window.set_keyboard_mode(KeyboardMode::OnDemand);
        let css = gtk4::CssProvider::new();
        css.load_from_data(include_str!("panel.css"));
        gtk4::style_context_add_provider_for_display(
            &gtk4::prelude::RootExt::display(&window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let stack = Stack::builder()
            .hhomogeneous(true)
            .vhomogeneous(false)
            .build();
        stack.set_size_request(WIDTH, -1);
        let home = dashboard(&stack, &client);
        stack.add_named(&home, Some("main"));
        let wifi = WifiView::new(client.clone());
        let bt = BluetoothView::new(client.clone());
        let mobile_link = Button::with_label("Mobile data");
        navigate(&mobile_link, &stack, "mobile");
        if let Some(header) = wifi.root.first_child().and_downcast::<Box>() {
            header.insert_child_after(
                &mobile_link,
                header
                    .last_child()
                    .and_then(|close| close.prev_sibling())
                    .as_ref(),
            );
        }
        add_page(&stack, "wifi", &wifi.root, &wifi.back_btn);
        add_page(&stack, "bluetooth", &bt.root, &bt.back_btn);
        let mobile_dot = radio::dot();
        for (name, title, content) in [
            ("brightness", "Display", brightness::build_row()),
            ("cpu", "CPU", cpu::build()),
            ("power", "Power", power::build()),
            (
                "mobile",
                "Mobile broadband",
                mobile::build(mobile_dot.clone()),
            ),
            ("calendar", "Calendar", calendar::build()),
            ("audio", "Sound", audio::build()),
        ] {
            let root = Box::new(Orientation::Vertical, 12);
            let (header, back) = super::heading(title, (name == "mobile").then_some(&mobile_dot));
            if name == "mobile" {
                let wifi_link = Button::with_label("Wi-Fi");
                navigate(&wifi_link, &stack, "wifi");
                header.insert_child_after(
                    &wifi_link,
                    header
                        .last_child()
                        .and_then(|close| close.prev_sibling())
                        .as_ref(),
                );
            }
            root.append(&header);
            root.append(&content);
            add_page(&stack, name, &root, &back);
        }
        window.set_child(Some(&stack));
        let keys = gtk4::EventControllerKey::new();
        let weak = window.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(win) = weak.upgrade() {
                    win.set_visible(false);
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        let blurred = Rc::new(Cell::new(None));
        let recent = blurred.clone();
        window.connect_is_active_notify(move |win| {
            if !win.is_active() && win.is_visible() {
                recent.set(Some(Instant::now()));
                win.set_visible(false);
            }
        });
        Self {
            window,
            stack,
            blurred,
        }
    }

    pub fn toggle(&self, name: &str, x: i32, outputs: &str) {
        let since_blur = self.blurred.take().map(|when| when.elapsed());
        if name == "close" {
            self.window.set_visible(false);
            return;
        }
        if self.stack.child_by_name(name).is_none() {
            return;
        }
        let monitors = gtk4::prelude::RootExt::display(&self.window).monitors();
        let mut list = monitors.iter::<gdk::Monitor>().flatten();
        let monitor = list
            .find(|m| {
                m.connector()
                    .is_some_and(|id| outputs.split(',').any(|c| c == id))
            })
            .or_else(|| monitors.item(0)?.downcast::<gdk::Monitor>().ok());
        let Some(monitor) = monitor else {
            return;
        };
        let same = self.window.monitor().as_ref() == Some(&monitor)
            && self.stack.visible_child_name().as_deref() == Some(name);
        if should_close(self.window.is_visible(), same, x >= 0, since_blur) {
            self.window.set_visible(false);
            return;
        }
        if self.window.monitor().as_ref() != Some(&monitor) {
            self.window.set_visible(false);
            self.window.set_monitor(&monitor);
        }
        self.stack.set_visible_child_name(name);
        let width = self
            .window
            .measure(Orientation::Horizontal, -1)
            .1
            .max(WIDTH);
        let offset = left(x, monitor.geometry().width(), width);
        self.window.set_margin(Edge::Left, offset);
        self.window.present();
    }
}

fn navigate(button: &Button, stack: &Stack, name: &'static str) {
    let stack = stack.downgrade();
    button.connect_clicked(move |_| {
        if let Some(stack) = stack.upgrade() {
            stack.set_visible_child_name(name);
        }
    });
}

fn add_page(stack: &Stack, name: &str, root: &Box, back: &Button) {
    stack.add_named(root, Some(name));
    navigate(back, stack, "main");
}

fn dashboard(stack: &Stack, client: &Arc<DeviceClient>) -> Box {
    let root = Box::new(Orientation::Vertical, 10);
    let header = Box::new(Orientation::Horizontal, 8);
    let title = Label::builder()
        .label("Quick Settings")
        .xalign(0.)
        .hexpand(true)
        .css_classes(["qs-title"])
        .build();
    header.append(&title);
    let calendar = Button::from_icon_name("x-office-calendar-symbolic");
    calendar.set_tooltip_text(Some("Calendar"));
    navigate(&calendar, stack, "calendar");
    header.append(&calendar);
    super::add_close(&header);
    root.append(&header);
    let grid = Grid::builder()
        .column_spacing(8)
        .row_spacing(8)
        .column_homogeneous(true)
        .build();
    for (i, (key, icon, title, detail)) in [
        ("wifi", "network-wireless-symbolic", "Wi-Fi", "Checking…"),
        (
            "bluetooth",
            "bluetooth-active-symbolic",
            "Bluetooth",
            "Checking…",
        ),
        (
            "mobile",
            "network-cellular-signal-excellent-symbolic",
            "Mobile data",
            "Checking…",
        ),
        (
            "audio",
            "audio-volume-high-symbolic",
            "Sound",
            "Output and mic",
        ),
        (
            "cpu",
            "utilities-system-monitor-symbolic",
            "CPU",
            "Usage and heat",
        ),
        ("power", "battery-symbolic", "Power", "Battery and profile"),
    ]
    .into_iter()
    .enumerate()
    {
        let (btn, dot, subtitle) = tiles::tile_with_labels(icon, title, detail);
        navigate(&btn, stack, key);
        grid.attach(&btn, i as i32 % 2, i as i32 / 2, 1, 1);
        let radio = match key {
            "wifi" => Some(Radio::Wifi),
            "bluetooth" => Some(Radio::Bluetooth),
            "mobile" => None,
            _ => continue,
        };
        dot.set_visible(true);
        let client = client.clone();
        super::refresh_while_mapped(&root, 5, move || {
            let client = client.clone();
            let subtitle = subtitle.clone();
            let dot = dot.clone();
            glib::spawn_future_local(async move {
                let result = runtime::handle()
                    .spawn(async move {
                        let Some(radio) = radio else {
                            return mobile::summary().await;
                        };
                        let enabled = client.radio_enabled(radio).await?;
                        let device = if enabled {
                            match radio {
                                Radio::Wifi => {
                                    client.wifi_connected().await.ok().flatten().map(|w| w.ssid)
                                }
                                Radio::Bluetooth => client
                                    .bluetooth_connected()
                                    .await
                                    .ok()
                                    .flatten()
                                    .map(|b| b.name),
                            }
                        } else {
                            None
                        };
                        Ok((enabled, device))
                    })
                    .await;
                let state = result.ok().and_then(Result::ok);
                radio::set_dot(&dot, state.as_ref().map(|(enabled, _)| *enabled));
                let description = match &state {
                    Some((false, _)) => "Off",
                    Some((true, Some(device))) => device.as_str(),
                    Some((true, None)) => "Not connected",
                    None => "Unavailable",
                };
                subtitle.set_text(description);
                subtitle.set_tooltip_text(Some(description));
            });
        });
    }
    root.append(&grid);
    root.append(&brightness::build_row());
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bar_click_after_focus_loss_closes_only_the_same_panel() {
        let just_now = Some(Duration::from_millis(18));
        assert!(should_close(true, true, true, None));
        assert!(should_close(false, true, true, just_now));
        assert!(!should_close(false, false, true, just_now));
        assert!(!should_close(false, true, false, just_now));
        assert!(!should_close(
            false,
            true,
            true,
            Some(Duration::from_millis(300))
        ));
        assert!(!should_close(false, true, true, None));
    }
    #[test]
    fn click_placement() {
        assert_eq!(left(1200, 1800, 380), 1010);
        assert_eq!(left(5, 1800, 380), 6);
        assert_eq!(left(1798, 1800, 380), 1414);
        assert_eq!(left(-1, 1800, 380), 1414);
        assert_eq!(left(4, 320, 380), 0);
    }
}
