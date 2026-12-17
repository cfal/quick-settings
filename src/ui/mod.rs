mod audio;
mod bluetooth;
mod brightness;
mod calendar;
mod cpu;
mod mobile;
mod power;
pub mod quick_settings;
mod radio;
mod tiles;
mod wifi;

use gtk4::{glib, prelude::*, Box, Button, Label, Orientation};

fn heading(name: &str, dot: Option<&Label>) -> (Box, Button) {
    let row = Box::new(Orientation::Horizontal, 8);
    let back = Button::from_icon_name("view-grid-symbolic");
    back.set_tooltip_text(Some("All quick settings"));
    row.append(&back);
    let title_group = Box::new(Orientation::Horizontal, 7);
    title_group.set_hexpand(true);
    let title = Label::builder()
        .label(name)
        .xalign(0.)
        .css_classes(["qs-title"])
        .build();
    title_group.append(&title);
    if let Some(dot) = dot {
        title_group.append(dot);
    }
    row.append(&title_group);
    add_close(&row);
    (row, back)
}

fn add_close(row: &Box) {
    let close = Button::from_icon_name("window-close-symbolic");
    close.set_tooltip_text(Some("Close (Esc)"));
    close.connect_clicked(|btn| {
        if let Some(win) = btn.root().and_downcast::<gtk4::Window>() {
            win.set_visible(false);
        }
    });
    row.append(&close);
}

fn refresh_while_mapped(root: &Box, seconds: u32, refresh: impl Fn() + 'static) {
    let refresh = std::rc::Rc::new(refresh);
    let initial = refresh.clone();
    root.connect_map(move |_| initial());
    let root = root.downgrade();
    glib::timeout_add_seconds_local(seconds, move || {
        let Some(root) = root.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if root.is_mapped() {
            refresh();
        }
        glib::ControlFlow::Continue
    });
}

fn error_label() -> Label {
    Label::builder()
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk4::pango::WrapMode::WordChar)
        .visible(false)
        .css_classes(["error"])
        .build()
}

fn show_error(label: &Label, msg: impl std::fmt::Display) {
    label.set_text(&msg.to_string());
    label.set_visible(true);
}
