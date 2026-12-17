// PipeWire's PulseAudio interface exposes microphones including WirePlumber's
// Bluetooth input proxies. Never open a recording stream to enumerate them.
use crate::services::runtime;
use anyhow::{ensure, Context, Result};
use gtk4::{glib, prelude::*, Box, Button, ComboBoxText, Label, Orientation, Scale};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

async fn pactl(args: &[&str]) -> Result<String> {
    let output = tokio::process::Command::new("pactl")
        .env("LC_ALL", "C")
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

#[derive(Debug, PartialEq)]
struct Device {
    name: String,
    label: String,
    volume: u32,
    muted: bool,
}
fn parse_device(item: &Value, current: &str) -> Option<Device> {
    let name = item["name"].as_str()?;
    if name.ends_with(".monitor") || item["properties"]["device.class"] == "monitor" {
        return None;
    }
    if name != current
        && item["ports"].as_array().is_some_and(|ports| {
            !ports.is_empty() && ports.iter().all(|p| p["availability"] == "not available")
        })
    {
        return None;
    }
    let label = item["properties"]["node.nick"]
        .as_str()
        .or_else(|| item["description"].as_str())
        .unwrap_or(name);
    let volume = item["volume"]
        .as_object()?
        .values()
        .filter_map(|v| v["value"].as_u64())
        .max()?;
    Some(Device {
        name: name.to_owned(),
        label: label.to_owned(),
        volume: ((volume * 100 + 32768) / 65536) as u32,
        muted: item["mute"].as_bool()?,
    })
}
async fn devices(kind: &str) -> Result<(String, Vec<Device>)> {
    let (current, data) = tokio::try_join!(
        async { pactl(&[&format!("get-default-{kind}")]).await },
        async { pactl(&["--format=json", "list", &format!("{kind}s")]).await }
    )?;
    let current = current.trim().to_owned();
    let items: Vec<Value> = serde_json::from_str(&data)?;
    let list = items
        .iter()
        .filter_map(|v| parse_device(v, &current))
        .collect();
    Ok((current, list))
}

#[derive(Clone)]
struct Channel {
    kind: &'static str,
    selector: ComboBoxText,
    volume: Scale,
    mute: Button,
    value: Label,
    error: Label,
    updating: Rc<Cell<bool>>,
    generation: Rc<Cell<u64>>,
    pending: Rc<RefCell<Option<glib::SourceId>>>,
    writes: Rc<tokio::sync::Mutex<()>>,
    writing: Rc<Cell<usize>>,
    names: Rc<RefCell<Vec<(String, String)>>>,
}

impl Channel {
    fn refresh(&self) {
        if self.pending.borrow().is_some() || self.writing.get() > 0 {
            return;
        }
        let generation = self.generation.get();
        let ch = self.clone();
        glib::spawn_future_local(async move {
            let result = runtime::handle().spawn(devices(ch.kind)).await;
            if generation != ch.generation.get() {
                return;
            }
            match result {
                Ok(Ok((current, list))) => {
                    ch.updating.set(true);
                    let items: Vec<_> = list
                        .iter()
                        .map(|d| (d.name.clone(), d.label.clone()))
                        .collect();
                    if *ch.names.borrow() != items {
                        ch.selector.remove_all();
                        for (id, label) in &items {
                            let mut text: String = label.chars().take(32).collect();
                            if text.len() < label.len() {
                                text.push('…');
                            }
                            ch.selector.append(Some(id), &text);
                        }
                        *ch.names.borrow_mut() = items;
                    }
                    let dev = list.iter().find(|d| d.name == current);
                    ch.selector.set_active_id(dev.map(|d| d.name.as_str()));
                    ch.selector.set_sensitive(!list.is_empty());
                    ch.mute.set_sensitive(dev.is_some());
                    ch.volume.set_sensitive(dev.is_some());
                    if let Some(d) = dev {
                        ch.volume.set_value(d.volume as f64);
                        ch.value.set_text(&format!("{}%", d.volume));
                        ch.mute.set_label(if d.muted { "Unmute" } else { "Mute" });
                        ch.selector.set_tooltip_text(Some(&d.label));
                    } else {
                        ch.value.set_text("—");
                        ch.selector.set_tooltip_text(Some("No default device"));
                    }
                    ch.updating.set(false);
                }
                Ok(Err(e)) => super::show_error(&ch.error, e),
                Err(e) => super::show_error(&ch.error, e),
            }
        });
    }
    fn write(&self, cmd: String, target: String, arg: Option<String>) {
        self.writing.set(self.writing.get() + 1);
        let queue = self.writes.clone();
        self.generation.set(self.generation.get() + 1);
        self.error.set_visible(false);
        let ch = self.clone();
        glib::spawn_future_local(async move {
            let _guard = queue.lock().await;
            let result = runtime::handle()
                .spawn(async move {
                    let mut args = vec![cmd.as_str(), target.as_str()];
                    if let Some(value) = arg.as_deref() {
                        args.push(value);
                    }
                    pactl(&args).await.context("Could not update audio")
                })
                .await;
            match result {
                Ok(Ok(_)) => (),
                Ok(Err(e)) => super::show_error(&ch.error, format!("{e:#}")),
                Err(e) => super::show_error(&ch.error, e),
            }
            ch.writing.set(ch.writing.get() - 1);
            ch.refresh();
        });
    }
}

fn channel(kind: &'static str, title: &str) -> Box {
    let root = Box::new(Orientation::Vertical, 6);
    root.add_css_class("card");
    let ch = Channel {
        kind,
        selector: ComboBoxText::new(),
        volume: Scale::with_range(Orientation::Horizontal, 0., 100., 1.),
        mute: Button::with_label("Mute"),
        value: Label::new(Some("—")),
        error: super::error_label(),
        updating: Rc::default(),
        generation: Rc::default(),
        pending: Rc::default(),
        writes: Rc::default(),
        writing: Rc::default(),
        names: Rc::default(),
    };
    let head = Box::new(Orientation::Horizontal, 6);
    head.append(
        &Label::builder()
            .xalign(0.)
            .hexpand(true)
            .label(title)
            .css_classes(["qs-primary"])
            .build(),
    );
    head.append(&ch.value);
    head.append(&ch.mute);
    ch.volume.set_sensitive(false);
    ch.selector.set_sensitive(false);
    ch.mute.set_sensitive(false);
    ch.volume.set_draw_value(false);
    root.append(&head);
    root.append(&ch.selector);
    root.append(&ch.volume);
    root.append(&ch.error);
    let v = ch.clone();
    ch.selector.connect_changed(move |sel| {
        if v.updating.get() {
            return;
        }
        if let Some(name) = sel.active_id() {
            v.write(format!("set-default-{kind}"), name.to_string(), None);
        }
    });
    let v = ch.clone();
    ch.mute.connect_clicked(move |_| {
        if let Some(name) = v.selector.active_id() {
            v.write(
                format!("set-{kind}-mute"),
                name.to_string(),
                Some("toggle".into()),
            );
        }
    });
    let v = ch.clone();
    ch.volume.connect_value_changed(move |slider| {
        if v.updating.get() {
            return;
        }
        let Some(name) = v.selector.active_id() else {
            return;
        };
        let value = format!("{:.0}%", slider.value());
        v.value.set_text(&value);
        v.generation.set(v.generation.get() + 1);
        if let Some(id) = v.pending.borrow_mut().take() {
            id.remove();
        }
        let c = v.clone();
        let timer = glib::timeout_add_local_once(std::time::Duration::from_millis(90), move || {
            c.pending.borrow_mut().take();
            c.write(format!("set-{kind}-volume"), name.to_string(), Some(value));
        });
        *v.pending.borrow_mut() = Some(timer);
    });
    super::refresh_while_mapped(&root, 3, move || ch.refresh());
    root
}

pub fn build() -> Box {
    let root = Box::new(Orientation::Vertical, 10);
    root.append(&channel("sink", "Output"));
    root.append(&channel("source", "Microphone"));
    let settings = Button::with_label("Sound Settings");
    let error = super::error_label();
    root.append(&settings);
    root.append(&error);
    settings.connect_clicked(move |btn| {
        let script = glib::home_dir().join(".config/waybar/open-sound-settings.sh");
        if script.is_file() {
            super::radio::launch(btn, &error, &[&script.to_string_lossy()]);
        } else {
            super::radio::launch(
                btn,
                &error,
                &[
                    "env",
                    "XDG_CURRENT_DESKTOP=GNOME",
                    "gnome-control-center",
                    "sound",
                ],
            );
        }
    });
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_input_from_monitor() {
        let mut v = serde_json::json!({"name":"bluez_input.headset","description":"Headset","mute":true,"volume":{"mono":{"value":32768}}});
        let d = parse_device(&v, "").unwrap();
        assert!(d.muted);
        assert_eq!(d.volume, 50);
        v["name"] = "headset.monitor".into();
        assert!(parse_device(&v, "").is_none());
    }
}
