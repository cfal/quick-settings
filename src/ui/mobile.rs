use crate::services::runtime;
use anyhow::{ensure, Result};
use gtk4::{glib, prelude::*, Box, Button, Label, Orientation};
use std::{cell::Cell, rc::Rc};
use tokio::process::Command;

#[derive(Debug, PartialEq)]
struct Profile {
    id: String,
    name: String,
    active: bool,
}

fn parse_profiles(data: &str) -> Vec<Profile> {
    let mut profiles: Vec<_> = data
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(4, ':');
            if !matches!(fields.next()?, "gsm" | "cdma") {
                return None;
            }
            let active = fields.next()? == "yes";
            let id = uuid::Uuid::parse_str(fields.next()?).ok()?.to_string();
            Some(Profile {
                active,
                id,
                name: fields.next()?.to_owned(),
            })
        })
        .collect();
    profiles.sort_by_cached_key(|p| (!p.active, p.name.to_lowercase()));
    profiles
}

async fn nmcli(args: &[&str]) -> Result<String> {
    let output = Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(["--wait", "25"])
        .args(args)
        .kill_on_drop(true)
        .output()
        .await?;
    ensure!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout)?)
}
enum Action {
    Refresh,
    Radio(bool),
    Connect(String, bool),
}

async fn run(action: Action) -> Result<(bool, Vec<Profile>)> {
    match action {
        Action::Radio(enable) => {
            nmcli(&["radio", "wwan", if enable { "on" } else { "off" }]).await?;
        }
        Action::Connect(id, enable) => {
            nmcli(&[
                "connection",
                if enable { "up" } else { "down" },
                "uuid",
                &id,
            ])
            .await?;
        }
        Action::Refresh => (),
    }
    let enabled = nmcli(&["radio", "wwan"]).await?.trim() == "enabled";
    let list = nmcli(&[
        "-t",
        "-e",
        "no",
        "-f",
        "TYPE,ACTIVE,UUID,NAME",
        "connection",
        "show",
    ])
    .await?;
    Ok((enabled, parse_profiles(&list)))
}

pub(super) async fn summary() -> Result<(bool, Option<String>)> {
    let (enabled, profiles) = run(Action::Refresh).await?;
    Ok((
        enabled,
        profiles
            .into_iter()
            .find(|profile| profile.active)
            .map(|p| p.name),
    ))
}

type MobileState = (bool, Vec<Profile>);

#[derive(Clone)]
struct View {
    dot: Label,
    row: Box,
    list: Box,
    error: Label,
    busy: Rc<Cell<bool>>,
    last: Rc<std::cell::RefCell<Option<MobileState>>>,
}
impl View {
    fn update(&self, action: Action) {
        if self.busy.replace(true) {
            return;
        }
        let manual = !matches!(action, Action::Refresh);
        if manual {
            self.list.set_sensitive(false);
            self.row.set_sensitive(false);
            self.error.set_visible(false);
        }
        let view = self.clone();
        glib::spawn_future_local(async move {
            let result = runtime::handle().spawn(run(action)).await;
            if !matches!(result, Ok(Ok(_))) {
                super::radio::set_dot(&view.dot, None);
            }
            match result {
                Ok(Ok(state)) => {
                    super::radio::set_dot(&view.dot, Some(state.0));
                    if view.last.borrow().as_ref() != Some(&state) {
                        view.render(state.0, &state.1);
                        *view.last.borrow_mut() = Some(state);
                        view.error.set_visible(false);
                    }
                }
                Ok(Err(e)) => super::show_error(&view.error, e),
                Err(e) => super::show_error(&view.error, e),
            }
            view.list.set_sensitive(true);
            view.row.set_sensitive(true);
            view.busy.set(false);
        });
    }

    fn render(&self, enabled: bool, profiles: &[Profile]) {
        for container in [&self.list, &self.row] {
            while let Some(child) = container.first_child() {
                container.remove(&child);
            }
        }
        let toggle = Button::with_label(if enabled { "Turn Off" } else { "Turn On" });
        let v = self.clone();
        toggle.connect_clicked(move |_| v.update(Action::Radio(!enabled)));
        self.row.append(&toggle);
        let settings = Button::with_label("Mobile Settings");
        let error = self.error.clone();
        settings.connect_clicked(move |btn| {
            super::radio::launch(
                btn,
                &error,
                &[
                    "env",
                    "XDG_CURRENT_DESKTOP=GNOME",
                    "gnome-control-center",
                    "wwan",
                ],
            )
        });
        self.row.append(&settings);
        if profiles.is_empty() {
            self.list
                .append(&Label::new(Some("No saved mobile profiles")));
        }
        for profile in profiles {
            let row = Box::new(Orientation::Horizontal, 8);
            let label = Label::builder()
                .label(&profile.name)
                .xalign(0.)
                .hexpand(true)
                .ellipsize(gtk4::pango::EllipsizeMode::End)
                .max_width_chars(22)
                .build();
            let active = profile.active;
            let button = Button::with_label(if active { "Disconnect" } else { "Connect" });
            button.set_sensitive(enabled);
            if active {
                label.add_css_class("connected");
            }
            let id = profile.id.clone();
            let v = self.clone();
            button.connect_clicked(move |_| v.update(Action::Connect(id.clone(), !active)));
            row.append(&label);
            row.append(&button);
            self.list.append(&row);
        }
    }
}

pub fn build(dot: Label) -> Box {
    let root = Box::new(Orientation::Vertical, 10);
    let view = View {
        dot,
        row: Box::new(Orientation::Horizontal, 6),
        list: Box::new(Orientation::Vertical, 6),
        error: super::error_label(),
        busy: Rc::default(),
        last: Rc::default(),
    };
    root.append(&view.row);
    root.append(
        &gtk4::ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(330)
            .child(&view.list)
            .build(),
    );
    root.append(&view.error);
    super::refresh_while_mapped(&root, 5, move || view.update(Action::Refresh));
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_mobile_profiles_and_preserves_colons() {
        let data="wifi:yes:9bb3c270-f0a0-4a43-8f93-23f5e4e9c712:home\ngsm:no:8bb3c270-f0a0-4a43-8f93-23f5e4e9c712:A\ngsm:yes:7bb3c270-f0a0-4a43-8f93-23f5e4e9c712:SIM: work";
        let p = parse_profiles(data);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].name, "SIM: work");
    }
}
