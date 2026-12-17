use gtk4::{glib, prelude::*, Box, Button, Calendar, Label, Orientation};

fn show_today(calendar: &Calendar) {
    if let Ok(now) = glib::DateTime::now_local() {
        calendar.select_day(&now);
    }
}

pub fn build() -> Box {
    let root = Box::new(Orientation::Vertical, 10);
    let calendar = Calendar::builder()
        .show_day_names(true)
        .show_heading(true)
        .build();
    let footer = Box::new(Orientation::Horizontal, 6);
    let selected = Label::builder()
        .xalign(0.)
        .hexpand(true)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .css_classes(["qs-primary"])
        .build();
    let today = Button::with_label("Today");
    footer.append(&selected);
    footer.append(&today);
    root.append(&calendar);
    root.append(&footer);
    let update = move |c: &Calendar| {
        if let Ok(day) = c.date().format("%A, %e %B %Y") {
            selected.set_text(&day);
        }
    };
    calendar.connect_day_selected(update.clone());
    calendar.connect_next_month(update.clone());
    calendar.connect_prev_month(update.clone());
    calendar.connect_next_year(update.clone());
    calendar.connect_prev_year(update.clone());
    // Moving to the same day number in another month need not emit
    // day-selected. Always refresh the caption on an explicit reset.
    let reset = move |c: &Calendar| {
        show_today(c);
        update(c);
    };
    calendar.connect_map(reset.clone());
    today.connect_clicked(move |_| reset(&calendar));
    root
}
