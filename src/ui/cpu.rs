use gtk4::{prelude::*, Box, Grid, Label, Orientation, ProgressBar};
use std::{cell::RefCell, fs, path::PathBuf};

#[derive(Clone, Copy)]
struct Times {
    total: u64,
    idle: u64,
}

fn parse(line: &str) -> Option<Times> {
    let mut fields = line.split_whitespace();
    fields.next()?.strip_prefix("cpu")?;
    // guest and guest_nice are already included in user and nice.
    let nums: Vec<u64> = fields
        .take(8)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    Some(Times {
        total: nums.iter().sum(),
        idle: nums.get(3)? + nums.get(4).unwrap_or(&0),
    })
}

fn sample() -> Vec<Times> {
    fs::read_to_string("/proc/stat")
        .unwrap_or_default()
        .lines()
        .map_while(parse)
        .collect()
}
fn utilization(old: Times, new: Times) -> f64 {
    let elapsed = new.total.saturating_sub(old.total);
    let idle = new.idle.saturating_sub(old.idle);
    elapsed.saturating_sub(idle) as f64 / elapsed.max(1) as f64
}

fn sensor() -> Option<PathBuf> {
    for entry in fs::read_dir("/sys/class/hwmon").ok()?.flatten() {
        let dir = entry.path();
        let name = fs::read_to_string(dir.join("name")).unwrap_or_default();
        if matches!(name.trim(), "coretemp" | "k10temp" | "zenpower") {
            return Some(dir.join("temp1_input"));
        }
    }
    None
}

pub fn build() -> Box {
    let root = Box::new(Orientation::Vertical, 10);
    let overall = Label::builder()
        .xalign(0.)
        .css_classes(["qs-primary"])
        .build();
    let load = Label::builder()
        .xalign(0.)
        .css_classes(["qs-secondary"])
        .build();
    let grid = Grid::builder()
        .column_spacing(16)
        .row_spacing(8)
        .column_homogeneous(true)
        .css_classes(["card"])
        .build();
    root.append(&overall);
    let scroll = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(320)
        .child(&grid)
        .build();
    root.append(&scroll);
    root.append(&load);
    let previous = std::rc::Rc::new(RefCell::new(Vec::<Times>::new()));
    let bars = RefCell::new(Vec::<(Label, ProgressBar)>::new());
    let temp = sensor();

    let saved = previous.clone();
    super::refresh_while_mapped(&root, 1, move || {
        let now = sample();
        let old = saved.replace(now.clone());
        let mut bars = bars.borrow_mut();
        if now.is_empty() {
            overall.set_text("CPU counters unavailable");
            return;
        }
        if old.len() != now.len() {
            overall.set_text("Measuring CPU usage…");
            while let Some(child) = grid.first_child() {
                grid.remove(&child);
            }
            bars.clear();
            for i in 0..now.len() - 1 {
                let row = Box::new(Orientation::Horizontal, 6);
                let text = Label::builder()
                    .xalign(0.)
                    .width_chars(9)
                    .label(format!("#{i}"))
                    .build();
                let bar = ProgressBar::builder().hexpand(true).build();
                row.append(&text);
                row.append(&bar);
                grid.attach(&row, i as i32 % 2, i as i32 / 2, 1, 1);
                bars.push((text, bar));
            }
            return;
        }
        let thermal = temp
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<f64>().ok())
            .map(|v| format!("     {:.0} °C", v / 1000.))
            .unwrap_or_default();
        overall.set_text(&format!(
            "{:.0}% total     {} logical CPUs{thermal}",
            utilization(old[0], now[0]) * 100.,
            now.len() - 1
        ));
        for (i, (text, bar)) in bars.iter().enumerate() {
            let u = utilization(old[i + 1], now[i + 1]);
            text.set_text(&format!("#{i}   {:.0}%", u * 100.));
            bar.set_fraction(u);
        }
        let loads = fs::read_to_string("/proc/loadavg").unwrap_or_default();
        let values = loads
            .split_whitespace()
            .take(3)
            .collect::<Vec<_>>()
            .join("   ");
        load.set_text(&format!("Load (1 / 5 / 15 min)     {values}"));
    });
    root.connect_unmap(move |_| previous.borrow_mut().clear());
    root
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counters_do_not_duplicate_guests_or_count_iowait_as_busy() {
        let a = parse("cpu   100 0 0 100 0 0 0 0 0 0").unwrap();
        let b = parse("cpu   120 0 0 170 10 0 0 0 10 0").unwrap();
        assert_eq!(utilization(a, b), 0.2);
        assert_eq!(utilization(b, b), 0.);
        assert!(parse("intr 123").is_none());
    }
}
