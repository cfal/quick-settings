use crate::services::{
    device_client::DeviceClient,
    deviced::Radio,
    network::{Join, NetworkService, WifiNetwork},
    runtime,
};
use gtk4::{
    glib, prelude::*, Box, Button, Label, ListBox, Orientation, PasswordEntry, ScrolledWindow,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

pub struct WifiView {
    pub root: Box,
    pub back_btn: Button,
}

#[derive(Clone)]
struct View {
    list: ListBox,
    action: Button,
    password: PasswordEntry,
    status: Label,
    client: Arc<DeviceClient>,
    networks: Rc<RefCell<Vec<WifiNetwork>>>,
    busy: Rc<Cell<bool>>,
    reading: Rc<Cell<bool>>,
}

impl WifiView {
    pub fn new(client: Arc<DeviceClient>) -> Self {
        let root = Box::new(Orientation::Vertical, 10);
        let dot = super::radio::dot();
        let (header, back_btn) = super::heading("Wi-Fi", Some(&dot));
        root.append(&header);
        super::radio::add_controls(&root, &client, Radio::Wifi, dot);
        let list = ListBox::builder().css_classes(["qs-list"]).build();
        let scroll = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .min_content_height(210)
            .max_content_height(300)
            .propagate_natural_height(true)
            .child(&list)
            .build();
        root.append(&scroll);
        let status = super::error_label();
        let password = PasswordEntry::builder()
            .placeholder_text("Network password")
            .show_peek_icon(true)
            .visible(false)
            .build();
        let action = Button::builder()
            .label("Select a network")
            .sensitive(false)
            .build();
        root.append(&status);
        root.append(&password);
        root.append(&action);
        let view = View {
            list,
            action,
            password,
            status,
            client,
            networks: Rc::default(),
            busy: Rc::default(),
            reading: Rc::default(),
        };
        let v = view.clone();
        view.list.connect_row_selected(move |_, _| {
            v.clear_prompt();
            v.status.set_visible(false);
            v.sync_action();
        });
        let v = view.clone();
        view.action.connect_clicked(move |_| v.submit());
        let v = view.clone();
        view.password.connect_activate(move |_| v.submit());
        let v = view.clone();
        root.connect_unmap(move |_| {
            v.clear_prompt();
            v.status.set_visible(false);
            v.sync_action();
        });
        super::refresh_while_mapped(&root, 5, move || view.refresh());
        Self { root, back_btn }
    }
}

impl View {
    fn selected(&self) -> Option<WifiNetwork> {
        self.networks
            .borrow()
            .get(self.list.selected_row()?.index() as usize)
            .cloned()
    }
    fn clear_prompt(&self) {
        self.password.set_text("");
        self.password.set_visible(false);
    }
    fn sync_action(&self) {
        let net = self.selected();
        self.action.set_sensitive(net.is_some() && !self.busy.get());
        let text = match net {
            None => "Select a network".to_string(),
            Some(n) => format!(
                "{} {}",
                if n.connected {
                    "Disconnect from"
                } else {
                    "Connect to"
                },
                n.ssid.chars().take(23).collect::<String>()
            ),
        };
        self.action.set_label(&text);
    }
    fn submit(&self) {
        let Some(network) = self.selected() else {
            return;
        };
        if self.busy.replace(true) {
            return;
        }
        let password = self
            .password
            .is_visible()
            .then(|| self.password.text().to_string());
        self.clear_prompt();
        self.action.set_sensitive(false);
        self.action.set_label("Working…");
        self.list.set_sensitive(false);
        self.status.set_visible(false);
        let v = self.clone();
        let client = self.client.clone();
        glib::spawn_future_local(async move {
            let result = runtime::handle()
                .spawn(async move {
                    if network.connected {
                        client.wifi_disconnect().await?;
                        Ok(Join::Requested)
                    } else {
                        NetworkService::new()
                            .await?
                            .join(&network, password.as_deref())
                            .await
                    }
                })
                .await;
            v.busy.set(false);
            v.list.set_sensitive(true);
            v.sync_action();
            if !v.list.is_mapped() {
                return;
            }
            match result {
                Ok(Ok(Join::NeedsPassword)) => {
                    v.password.set_visible(true);
                    v.password.grab_focus();
                }
                Ok(Ok(Join::Requested)) => v.refresh(),
                Ok(Err(e)) => super::show_error(&v.status, e),
                Err(e) => super::show_error(&v.status, e),
            }
        });
    }
    fn refresh(&self) {
        if self.busy.get() || self.password.is_visible() || self.reading.replace(true) {
            return;
        }
        let v = self.clone();
        let c = self.client.clone();
        glib::spawn_future_local(async move {
            let result = runtime::handle()
                .spawn(async move { c.wifi_list().await })
                .await;
            v.reading.set(false);
            if v.busy.get() || v.password.is_visible() {
                return;
            }
            match result {
                Ok(Ok(nets)) => v.render(nets),
                Ok(Err(e)) => super::show_error(&v.status, e),
                Err(e) => super::show_error(&v.status, e),
            }
        });
    }
    fn render(&self, networks: Vec<WifiNetwork>) {
        if self.list.first_child().is_some() && *self.networks.borrow() == networks {
            return;
        }
        let previous = self.selected();
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        if networks.is_empty() {
            self.list
                .append(&Label::new(Some("No Wi-Fi networks available")));
        }
        for net in &networks {
            let row = Box::new(Orientation::Horizontal, 8);
            let name = Label::builder()
                .xalign(0.)
                .hexpand(true)
                .label(&net.ssid)
                .tooltip_text(&net.ssid)
                .max_width_chars(21)
                .ellipsize(gtk4::pango::EllipsizeMode::End)
                .build();
            if net.connected {
                name.add_css_class("connected");
            }
            row.append(&name);
            if net.secure {
                row.append(&gtk4::Image::from_icon_name(
                    "network-wireless-encrypted-symbolic",
                ));
            }
            let prefix = if net.connected { "✓  " } else { "" };
            row.append(&Label::new(Some(&format!("{prefix}{}%", net.strength))));
            self.list.append(&row);
        }
        let index = previous.and_then(|prev| {
            networks
                .iter()
                .position(|n| n.path == prev.path && n.ssid == prev.ssid && n.secure == prev.secure)
        });
        *self.networks.borrow_mut() = networks;
        if let Some(i) = index {
            self.list
                .select_row(self.list.row_at_index(i as i32).as_ref());
        }
        self.sync_action();
    }
}
