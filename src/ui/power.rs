use crate::services::runtime;
use anyhow::{ensure, Result};
use gtk4::{glib, prelude::*, Box, Button, Label, Orientation};
use std::{collections::HashMap, fs};
use zbus::{zvariant::OwnedValue, Connection, Proxy};

const PROFILES: [(&str, &str); 3] = [
    ("power-saver", "Saver"),
    ("balanced", "Balanced"),
    ("performance", "Performance"),
];

async fn profiles(change: Option<&str>) -> Result<(String, Vec<String>)> {
    let conn = Connection::system().await?;
    let mut failure = None;
    for (name, path) in [
        (
            "org.freedesktop.UPower.PowerProfiles",
            "/org/freedesktop/UPower/PowerProfiles",
        ),
        ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
    ] {
        let proxy = Proxy::new(&conn, name, path, name).await?;
        let items: Vec<HashMap<String, OwnedValue>> = match proxy.get_property("Profiles").await {
            Ok(items) => items,
            Err(e) => {
                failure = Some(e);
                continue;
            }
        };
        let available: Vec<String> = items
            .into_iter()
            .filter_map(|mut item| String::try_from(item.remove("Profile")?).ok())
            .collect();
        if let Some(profile) = change {
            ensure!(
                available.iter().any(|s| s == profile),
                "This profile is unavailable"
            );
            proxy.set_property("ActiveProfile", profile).await?;
        }
        let current = proxy.get_property("ActiveProfile").await?;
        return Ok((current, available));
    }
    Err(failure
        .map(anyhow::Error::from)
        .unwrap_or_else(|| anyhow::anyhow!("No power profiles service")))
}

pub fn build() -> Box {
    let root = Box::new(Orientation::Vertical, 10);
    let battery = Label::builder()
        .xalign(0.)
        .css_classes(["qs-primary"])
        .build();
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_homogeneous(true);
    let errors = super::error_label();
    root.append(&battery);
    root.append(&row);
    root.append(&errors);
    root.append(&session_actions());
    let buttons = PROFILES.map(|(_, text)| {
        let btn = Button::with_label(text);
        btn.set_sensitive(false);
        row.append(&btn);
        btn
    });
    let row_weak = row.downgrade();
    let update = std::rc::Rc::new(move |change: Option<&'static str>| {
        let Some(row) = row_weak.upgrade() else {
            return;
        };
        if !row.is_sensitive() {
            return;
        }
        row.set_sensitive(false);
        let errors = errors.clone();
        let battery = battery.clone();
        glib::spawn_future_local(async move {
            let result = runtime::handle()
                .spawn(async move { profiles(change).await })
                .await;
            let read = |attr: &str| {
                fs::read_to_string(format!("/sys/class/power_supply/BAT0/{attr}"))
                    .ok()
                    .map(|s| s.trim().to_owned())
            };
            if let Some(level) = read("capacity") {
                battery.set_text(&format!(
                    "Battery    {level}%     {}",
                    read("status").unwrap_or_default()
                ));
            } else {
                battery.set_text("Power profile");
            }
            match result {
                Ok(Ok((active, available))) => {
                    let mut child = row.first_child();
                    for (id, _) in PROFILES {
                        if let Some(widget) = child {
                            widget.set_sensitive(available.iter().any(|p| p == id));
                            if active == id {
                                widget.add_css_class("active");
                            } else {
                                widget.remove_css_class("active");
                            }
                            child = widget.next_sibling();
                        }
                    }
                    errors.set_visible(false);
                }
                Ok(Err(e)) => super::show_error(&errors, e),
                Err(e) => super::show_error(&errors, e),
            }
            row.set_sensitive(true);
        });
    });
    for ((id, _), btn) in PROFILES.into_iter().zip(buttons) {
        let update = update.clone();
        btn.connect_clicked(move |_| update(Some(id)));
    }
    super::refresh_while_mapped(&root, 5, move || update(None));
    root
}

// Preserve the original session menu, with confirmation before disruptive actions.
fn session_actions() -> Box {
    let root = Box::new(Orientation::Vertical, 6);
    let row = Box::new(Orientation::Horizontal, 4);
    row.set_homogeneous(true);
    root.append(&row);
    let confirm = Box::new(Orientation::Horizontal, 6);
    confirm.set_visible(false);
    root.append(&confirm);
    let cancel = Button::with_label("Cancel");
    let execute = Button::new();
    execute.add_css_class("destructive-action");
    execute.set_hexpand(true);
    confirm.append(&cancel);
    confirm.append(&execute);
    let selected = std::rc::Rc::new(std::cell::Cell::new(None));
    // Use Niri's own exit request when running from a systemd user unit.
    for (title, args) in [
        (
            "Log out",
            &["niri", "msg", "action", "quit", "--skip-confirmation"][..],
        ),
        ("Restart", &["systemctl", "reboot"][..]),
        ("Shut down", &["systemctl", "poweroff"][..]),
    ] {
        let button = Button::with_label(title);
        row.append(&button);
        let confirm = confirm.clone();
        let execute = execute.clone();
        let selected = selected.clone();
        button.connect_clicked(move |_| {
            selected.set(Some(args));
            execute.set_label(&format!("Confirm {title}"));
            confirm.set_visible(true);
        });
    }
    let weak = confirm.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(c) = weak.upgrade() {
            c.set_visible(false);
        }
    });
    root.connect_unmap(move |_| confirm.set_visible(false));
    let error = super::error_label();
    root.append(&error);
    execute.connect_clicked(move |btn| {
        if let Some(args) = selected.take() {
            super::radio::launch(btn, &error, args);
        }
    });
    root
}
