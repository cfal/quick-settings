mod ui;

use anyhow::Result;
use gtk4::prelude::*;
use gtk4::{gio, glib, Application};
use qs::services;
use services::{device_client::DeviceClient, deviced::default_socket_path};
use std::sync::Arc;
use ui::quick_settings::QuickSettings;

fn main() -> Result<()> {
    let client = Arc::new(DeviceClient::new(default_socket_path()?));
    gtk4::init()?;
    let app = Application::builder()
        .application_id("com.niri.bar")
        .build();
    app.connect_startup(move |app| {
        let popup = QuickSettings::new(app, Arc::clone(&client));
        let panel = gio::SimpleAction::new(
            "panel",
            Some(&<(String, i32, String)>::static_variant_type()),
        );
        let target = popup.clone();
        panel.connect_activate(move |_, arg| {
            if let Some((page, x, outputs)) =
                arg.and_then(glib::Variant::get::<(String, i32, String)>)
            {
                target.toggle(&page, x, &outputs);
            }
        });
        app.add_action(&panel);
        let toggle = gio::SimpleAction::new("toggle", None);
        toggle.connect_activate(move |_, _| popup.toggle("main", -1, ""));
        app.add_action(&toggle);
    });
    // A cold start registers the actions and leaves the window hidden.
    app.connect_activate(|_| {});
    app.run();
    Ok(())
}
