use std::ffi::OsStr;
use std::sync::Arc;

use gtk4::prelude::*;
use gtk4::{gio, glib, Box, Button, Label, Orientation, Window};

use crate::services::{device_client::DeviceClient, deviced::Radio, runtime};

const CHECK_RADIO: &str = "Check Radio";

pub(super) fn dot() -> Label {
    let dot = Label::builder().css_classes(["radio-dot"]).build();
    set_dot(&dot, None);
    dot
}

pub(super) fn set_dot(dot: &Label, enabled: Option<bool>) {
    let (symbol, description) = match enabled {
        Some(true) => ("●", "On"),
        Some(false) => ("●", "Off"),
        None => ("?", "Radio state unknown"),
    };
    dot.set_text(symbol);
    dot.set_tooltip_text(Some(description));
    dot.update_property(&[gtk4::accessible::Property::Label(description)]);
    if enabled == Some(true) {
        dot.add_css_class("powered");
    } else {
        dot.remove_css_class("powered");
    }
}

pub(super) fn add_controls(view: &Box, client: &Arc<DeviceClient>, radio: Radio, dot: Label) {
    let row = Box::new(Orientation::Horizontal, 8);
    let toggle = Button::with_label("Checking radio…");
    toggle.set_sensitive(false);
    let (settings_label, settings_command): (&str, &[&str]) = match radio {
        Radio::Wifi => (
            "Wi-Fi Settings",
            &[
                "env",
                "XDG_CURRENT_DESKTOP=GNOME",
                "gnome-control-center",
                "wifi",
            ],
        ),
        Radio::Bluetooth => ("Pair Devices", &["blueman-manager"]),
    };
    let settings = Button::with_label(settings_label);
    let status = Label::new(None);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_visible(false);

    row.append(&toggle);
    row.append(&settings);
    view.append(&row);
    view.append(&status);

    {
        let client = Arc::clone(client);
        let status = status.clone();
        let toggle = toggle.clone();
        let dot = dot.clone();
        view.connect_map({
            let dot = dot.clone();
            let toggle = toggle.clone();
            let status = status.clone();
            let client = client.clone();
            move |_| update_button(&toggle, &dot, &status, Arc::clone(&client), radio, false)
        });
        let weak = view.downgrade();
        glib::timeout_add_seconds_local(5, move || {
            let Some(root) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if root.is_mapped() && toggle.is_sensitive() {
                update_button(&toggle, &dot, &status, Arc::clone(&client), radio, false);
            }
            glib::ControlFlow::Continue
        });
    }
    {
        let client = Arc::clone(client);
        let status = status.clone();
        toggle.connect_clicked(move |button| {
            let change_power = button.label().as_deref() != Some(CHECK_RADIO);
            update_button(
                button,
                &dot,
                &status,
                Arc::clone(&client),
                radio,
                change_power,
            );
        });
    }
    settings.connect_clicked(move |button| {
        launch(button, &status, settings_command);
    });
}

pub(super) fn launch(button: &Button, status: &Label, command: &[&str]) {
    let argv: Vec<_> = command.iter().map(OsStr::new).collect();
    match gio::Subprocess::newv(&argv, gio::SubprocessFlags::NONE) {
        Ok(_) => {
            if let Some(window) = button.root().and_downcast::<Window>() {
                window.set_visible(false);
            }
        }
        Err(error) => {
            status.set_text(&format!("Could not open settings: {error}"));
            status.set_visible(true);
        }
    }
}

fn update_button(
    button: &Button,
    dot: &Label,
    status: &Label,
    client: Arc<DeviceClient>,
    radio: Radio,
    toggle: bool,
) {
    button.set_sensitive(false);
    status.set_visible(false);
    let enable = button.label().as_deref() == Some("Turn On");
    let dot = dot.clone();
    let button = button.clone();
    let status = status.clone();
    glib::spawn_future_local(async move {
        let result = runtime::handle()
            .spawn(async move {
                if toggle {
                    client.set_radio(radio, enable).await
                } else {
                    client.radio_enabled(radio).await
                }
            })
            .await;
        match result {
            Ok(Ok(enabled)) => {
                set_dot(&dot, Some(enabled));
                button.set_label(if enabled { "Turn Off" } else { "Turn On" });
            }
            Ok(Err(error)) => {
                set_dot(&dot, None);
                button.set_label(CHECK_RADIO);
                status.set_text(&error.to_string());
                status.set_visible(true);
            }
            Err(error) => {
                set_dot(&dot, None);
                button.set_label(CHECK_RADIO);
                status.set_text(&error.to_string());
                status.set_visible(true);
            }
        }
        button.set_sensitive(true);
    });
}
