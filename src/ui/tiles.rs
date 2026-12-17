use gtk4::prelude::*;
use gtk4::{Align, Box, Button, Image, Label, Orientation};

/// Return the tile, its optional radio indicator and the description.
pub fn tile_with_labels(icon_name: &str, primary: &str, secondary: &str) -> (Button, Label, Label) {
    let button = Button::builder()
        .halign(Align::Fill)
        .valign(Align::Fill)
        .css_classes(["qs-tile"])
        .build();

    let outer = Box::new(Orientation::Horizontal, 12);
    outer.set_margin_start(12);
    outer.set_margin_end(12);
    outer.set_margin_top(12);
    outer.set_margin_bottom(12);
    outer.set_valign(Align::Center);
    outer.set_halign(Align::Fill);

    let icon = Image::from_icon_name(icon_name);
    icon.set_pixel_size(20);

    let text_box = Box::new(Orientation::Vertical, 4);
    let primary_label = Label::builder()
        .label(primary)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .xalign(0.0)
        .css_classes(vec!["qs-primary"])
        .build();
    let secondary_label = Label::builder()
        .label(secondary)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .max_width_chars(14)
        .xalign(0.0)
        .css_classes(vec!["qs-secondary"])
        .build();

    let heading = Box::new(Orientation::Horizontal, 6);
    let dot = super::radio::dot();
    dot.set_visible(false);
    heading.append(&primary_label);
    heading.append(&dot);
    text_box.append(&heading);
    text_box.append(&secondary_label);

    outer.append(&icon);
    outer.append(&text_box);
    button.set_child(Some(&outer));

    (button, dot, secondary_label)
}
