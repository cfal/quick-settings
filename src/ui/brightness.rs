use anyhow::{ensure, Result};
use gtk4::prelude::*;
use gtk4::{glib, Box, Button, Label, Orientation};
use tokio::process::Command;

pub(super) fn build_row() -> Box {
    let row = Box::new(Orientation::Horizontal, 8);
    row.append(&Label::new(Some("Brightness")));
    let value = Label::new(Some("—"));
    value.set_hexpand(true);
    value.set_xalign(1.0);
    row.append(&value);

    for (symbol, delta, tooltip) in [
        ("−", "20%-", "Decrease brightness by 20 percentage points"),
        ("+", "+20%", "Increase brightness by 20 percentage points"),
    ] {
        let button = Button::with_label(symbol);
        button.add_css_class("brightness-step");
        button.set_tooltip_text(Some(tooltip));
        row.append(&button);

        let row_weak = row.downgrade();
        let value = value.clone();
        button.connect_clicked(move |_| {
            let Some(row) = row_weak.upgrade() else {
                return;
            };
            row.set_sensitive(false);
            let value = value.clone();
            glib::spawn_future_local(async move {
                if let Err(error) = adjust(delta).await {
                    eprintln!("Could not adjust brightness: {error}");
                }
                refresh(&value).await;
                row.set_sensitive(true);
            });
        });
    }

    super::refresh_while_mapped(&row, 2, move || {
        let value = value.clone();
        glib::spawn_future_local(async move {
            refresh(&value).await;
        });
    });
    row
}

async fn refresh(label: &Label) {
    let result = crate::services::runtime::handle()
        .spawn(async {
            let percent = brightnessctl(&["--percentage", "get"]).await?;
            Ok::<_, anyhow::Error>(percent.trim().parse::<u32>()?)
        })
        .await;
    match result {
        Ok(Ok(percent)) => label.set_text(&format!("{percent}%")),
        _ => label.set_text("—"),
    }
}

async fn adjust(delta: &'static str) -> Result<()> {
    crate::services::runtime::handle()
        .spawn(async move {
            let max = brightnessctl(&["max"]).await?.trim().parse::<u32>()?;
            let minimum = max.div_ceil(100).max(1).to_string();
            brightnessctl(&["--quiet", "--min-value", &minimum, "set", delta]).await?;
            Ok(())
        })
        .await?
}

async fn brightnessctl(args: &[&str]) -> Result<String> {
    let output = Command::new("brightnessctl")
        .arg("--class=backlight")
        .args(args)
        .output()
        .await?;
    ensure!(
        output.status.success(),
        "brightnessctl failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout)?)
}
