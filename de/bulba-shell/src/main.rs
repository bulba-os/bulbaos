use std::cell::{Cell, RefCell};
use std::fs;
use std::process::Command;
use std::rc::Rc;

use glib::prelude::ToValue;
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;

const DARK_CSS: &str = r#"
* { font-family: "Cantarell", "Inter", "DejaVu Sans", sans-serif; }
window, .root { background: transparent; color: #ffffff; }
.topbar {
    margin: 10px 12px 0 12px;
    padding: 6px 12px;
    background: rgba(10,10,10,0.88);
    border: 1px solid #2a2a2a;
    border-radius: 14px;
    min-height: 30px;
}
.brand { color: #ffa62b; font-weight: 800; font-size: 14px; letter-spacing: 0.4px; }
.metric { color: #b8b8b8; font-size: 12px; padding: 2px 8px; }
.clock { color: #ffffff; font-weight: 600; font-size: 13px; }
.pill {
    background: #0d0d0d;
    border: 1px solid #2a2a2a;
    border-radius: 999px;
    padding: 5px 10px;
}
.activities { background: transparent; border: none; color: #d8d8d8; font-size: 12px; padding: 3px 8px; border-radius: 8px; }
.logo-button { background: transparent; border: none; padding: 1px 4px; border-radius: 8px; }
.bulba-button { background: transparent; border: none; padding: 2px 4px; border-radius: 8px; }
.clock-button { background: transparent; border: none; padding: 2px 8px; border-radius: 9px; }
.clock-button:hover { background: rgba(128,128,128,0.18); }
@keyframes cc-in { from { opacity: 0; transform: scale(0.97); } to { opacity: 1; transform: scale(1); } }
.volume-button { background: transparent; border: none; padding: 3px 4px; border-radius: 8px; min-width: 24px; }
.control-center { background: #0d0d0d; border: 1px solid #333333; border-radius: 16px; animation: cc-in 160ms ease-out; }
.control-center .cc-sidebar { background: #080808; border-right: 1px solid #222222; border-radius: 16px 0 0 16px; padding: 8px 6px; }
.control-center .cc-tab { background: transparent; border: none; border-radius: 8px; padding: 5px 3px; color: #888888; }
.control-center .cc-tab:checked { background: #1d1d1d; color: #ffa62b; }
.control-center .cc-tab-label { font-size: 8px; }
.control-center .cc-content { padding: 8px; }
.control-center .cc-brand { color: #ffa62b; font-weight: 800; font-size: 14px; }
.control-center .cc-page { padding: 4px; }
.control-center .cc-mono { font-family: "DejaVu Sans Mono", monospace; font-size: 11px; color: #b8b8b8; }
.calendar-panel { background: #0d0d0d; border: 1px solid #333333; border-radius: 16px; padding: 10px; animation: cc-in 160ms ease-out; }
.control-center .cc-title { color: #ffffff; font-size: 15px; font-weight: 700; }
.control-center .cc-row { background: #151515; border-radius: 8px; padding: 6px 8px; color: #e8e8e8; font-size: 12px; }
.control-center .cc-sub { color: #888888; font-size: 11px; }
.control-center .cc-icon { background: transparent; border: none; color: #b0b0b0; padding: 4px; border-radius: 7px; }
.control-center .cc-icon:hover { background: #252525; color: #ffffff; }
.control-center .cc-user-card { background: linear-gradient(140deg, #182335, #0b0d13 70%); border-radius: 10px; padding: 7px 10px; }
.control-center .cc-user-name { color: #ffffff; font-size: 16px; font-weight: 750; }
.control-center .cc-media { background: #151515; border-radius: 12px; padding: 10px; color: #ffffff; }
.control-center image, .dock image { -gtk-icon-style: symbolic; }
.control-center .cc-toggle { background: #151515; border: 1px solid #252525; border-radius: 8px; padding: 4px; color: #d8d8d8; }
.control-center .cc-toggle:hover { border-color: #555555; }
.control-center .cc-toggle:checked { background: #2b1d08; border-color: #ffa62b; color: #ffffff; }
.control-center .cc-toggle-label { font-size: 9px; }
.control-center .cc-clock { color: #ffa62b; font-size: 18px; font-weight: 700; padding-top: 2px; }
.volume-button:hover { background: rgba(128,128,128,0.18); }
.ws-dot { background: transparent; border: none; padding: 0 1px; font-size: 10px; color: #4a4a4a; }
.ws-dot.active { color: #e2a44a; }
.ws-dot:hover { color: #d0d0d0; }
.activities:hover { background: #1a1a1a; color: #ffffff; }
.dock {
    margin: 0 16px 10px 16px;
    padding: 4px 6px;
    background: rgba(10,10,10,0.42);
    border: 1px solid rgba(255,255,255,0.10);
    border-radius: 14px;
}
.dock button, .dock button.dock-icon {
    min-width: 30px; min-height: 30px; padding: 3px;
    background: #0d0d0d;
    border: 1px solid #2a2a2a;
    border-radius: 16px;
    padding: 8px 14px;
    color: #e8e8e8;
    font-size: 12px;
}
.dock button:hover { background: #171717; border-color: #555555; color: #ffffff; }
.spotlight {
    background: rgba(8,8,8,0.98);
    border: 1px solid #303030;
    border-radius: 22px;
    padding: 14px;
    margin: 120px 200px;
    box-shadow: 0 24px 80px rgba(0,0,0,0.85);
}
.spotlight entry {
    background: #111111;
    color: #ffffff;
    border: 1px solid #ffa62b;
    border-radius: 14px;
    padding: 10px 14px;
    font-size: 16px;
}
.result {
    background: transparent;
    border: none;
    border-radius: 10px;
    padding: 8px 10px;
    color: #d8d8d8;
}
.result:hover { background: #1a1a1a; color: #ffffff; }
.hint { color: #777777; font-size: 11px; }
"#;

const LIGHT_CSS: &str = r#"
* { font-family: "Cantarell", "Inter", "DejaVu Sans", sans-serif; }
window, .root { background: transparent; color: #000000; }
.topbar {
    margin: 10px 12px 0 12px;
    padding: 6px 12px;
    background: rgba(250,248,243,0.90);
    border: 1px solid #ddd8cc;
    border-radius: 14px;
    min-height: 30px;
}
.brand { color: #ff8a00; font-weight: 800; font-size: 14px; letter-spacing: 0.4px; }
.metric { color: #555555; font-size: 12px; padding: 2px 8px; }
.clock { color: #000000; font-weight: 600; font-size: 13px; }
.pill {
    background: #ffffff;
    border: 1px solid #ddd8cc;
    border-radius: 999px;
    padding: 5px 10px;
}
.activities { background: transparent; border: none; color: #333333; font-size: 12px; padding: 3px 8px; border-radius: 8px; }
.logo-button { background: transparent; border: none; padding: 1px 4px; border-radius: 8px; }
.bulba-button { background: transparent; border: none; padding: 2px 4px; border-radius: 8px; }
.clock-button { background: transparent; border: none; padding: 2px 8px; border-radius: 9px; }
.clock-button:hover { background: rgba(128,128,128,0.18); }
@keyframes cc-in { from { opacity: 0; transform: scale(0.97); } to { opacity: 1; transform: scale(1); } }
.volume-button { background: transparent; border: none; padding: 3px 4px; border-radius: 8px; min-width: 24px; }
.control-center { background: #0d0d0d; border: 1px solid #333333; border-radius: 16px; animation: cc-in 160ms ease-out; }
.control-center .cc-sidebar { background: #080808; border-right: 1px solid #222222; border-radius: 16px 0 0 16px; padding: 8px 6px; }
.control-center .cc-tab { background: transparent; border: none; border-radius: 8px; padding: 5px 3px; color: #888888; }
.control-center .cc-tab:checked { background: #1d1d1d; color: #ffa62b; }
.control-center .cc-tab-label { font-size: 8px; }
.control-center .cc-content { padding: 8px; }
.control-center .cc-brand { color: #ffa62b; font-weight: 800; font-size: 14px; }
.control-center .cc-page { padding: 4px; }
.control-center .cc-mono { font-family: "DejaVu Sans Mono", monospace; font-size: 11px; color: #b8b8b8; }
.calendar-panel { background: #0d0d0d; border: 1px solid #333333; border-radius: 16px; padding: 10px; animation: cc-in 160ms ease-out; }
.control-center .cc-title { color: #ffffff; font-size: 15px; font-weight: 700; }
.control-center .cc-row { background: #151515; border-radius: 8px; padding: 6px 8px; color: #e8e8e8; font-size: 12px; }
.control-center .cc-sub { color: #888888; font-size: 11px; }
.control-center .cc-icon { background: transparent; border: none; color: #b0b0b0; padding: 4px; border-radius: 7px; }
.control-center .cc-icon:hover { background: #252525; color: #ffffff; }
.control-center .cc-user-card { background: linear-gradient(140deg, #182335, #0b0d13 70%); border-radius: 10px; padding: 7px 10px; }
.control-center .cc-user-name { color: #ffffff; font-size: 16px; font-weight: 750; }
.control-center .cc-media { background: #151515; border-radius: 12px; padding: 10px; color: #ffffff; }
.control-center image, .dock image { -gtk-icon-style: symbolic; }
.control-center .cc-toggle { background: #151515; border: 1px solid #252525; border-radius: 8px; padding: 4px; color: #d8d8d8; }
.control-center .cc-toggle:hover { border-color: #555555; }
.control-center .cc-toggle:checked { background: #2b1d08; border-color: #ffa62b; color: #ffffff; }
.control-center .cc-toggle-label { font-size: 9px; }
.control-center .cc-clock { color: #ffa62b; font-size: 18px; font-weight: 700; padding-top: 2px; }
.volume-button:hover { background: rgba(128,128,128,0.18); }
.ws-dot { background: transparent; border: none; padding: 0 1px; font-size: 10px; color: #4a4a4a; }
.ws-dot.active { color: #e2a44a; }
.ws-dot:hover { color: #d0d0d0; }
.activities:hover { background: #f0eade; color: #000000; }
.dock {
    margin: 0 16px 10px 16px;
    padding: 4px 6px;
    background: rgba(255,255,255,0.42);
    border: 1px solid rgba(0,0,0,0.10);
    border-radius: 14px;
}
.dock button, .dock button.dock-icon {
    min-width: 30px; min-height: 30px; padding: 3px;
    background: #ffffff;
    border: 1px solid #ddd8cc;
    border-radius: 16px;
    padding: 8px 14px;
    color: #222222;
    font-size: 12px;
}
.dock button:hover { background: #f1ece2; border-color: #b9b3a6; }
.spotlight {
    background: #ffffff;
    border: 1px solid #ddd8cc;
    border-radius: 22px;
    padding: 14px;
    margin: 120px 200px;
    box-shadow: 0 24px 80px rgba(0,0,0,0.18);
}
.spotlight entry {
    background: #faf8f3;
    color: #000000;
    border: 1px solid #ff8a00;
    border-radius: 14px;
    padding: 10px 14px;
    font-size: 16px;
}
.result {
    background: transparent;
    border: none;
    border-radius: 10px;
    padding: 8px 10px;
    color: #333333;
}
.result:hover { background: #f4efe5; color: #000000; }
.hint { color: #777777; font-size: 11px; }
"#;

#[derive(Clone)]
struct AppEntry {
    name: String,
    exec: String,
}

fn read_apps() -> Vec<AppEntry> {
    let mut apps = Vec::new();
    for dir in ["/usr/share/applications", "/usr/local/share/applications"] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let mut name = None;
            let mut exec = None;
            let mut hidden = false;
            for line in text.lines() {
                if let Some(v) = line.strip_prefix("Name=") {
                    if name.is_none() {
                        name = Some(v.to_string());
                    }
                } else if let Some(v) = line.strip_prefix("Exec=") {
                    exec = Some(v.to_string());
                } else if line == "NoDisplay=true" || line == "Hidden=true" {
                    hidden = true;
                }
            }
            if hidden {
                continue;
            }
            if let (Some(name), Some(exec)) = (name, exec) {
                apps.push(AppEntry { name, exec });
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn launch_exec(exec: &str) {
    let cmd = exec
        .split_whitespace()
        .filter(|part| !part.starts_with('%'))
        .collect::<Vec<_>>()
        .join(" ");
    let _ = Command::new("sh").arg("-c").arg(cmd).spawn();
}

fn run_command(cmd: &str) {
    let _ = Command::new("sh").arg("-c").arg(cmd).spawn();
}

fn launch_in_workspace(exec: &str, workspace: usize) {
    let cmd = exec
        .split_whitespace()
        .filter(|part| !part.starts_with('%'))
        .collect::<Vec<_>>()
        .join(" ");
    if std::env::var_os("NIRI_SOCKET").is_some() {
        let idx = (workspace + 1).to_string();
        let _ = Command::new("niri")
            .args(["msg", "action", "focus-workspace", &idx])
            .status();
        let _ = Command::new("niri")
            .args(["msg", "action", "spawn-sh", "--", &cmd])
            .status();
        return;
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        let ws = format!("workspace number {}", workspace + 1);
        let _ = Command::new("swaymsg").arg(ws).status();
    }
    launch_exec(&cmd);
}

fn blur_enabled() -> bool {
    if let Ok(v) = std::env::var("BULBA_BLUR") {
        return v != "0" && v != "off";
    }
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(v) = fs::read_to_string(format!("{home}/.config/bulba/blur")) {
            return v.trim() != "off";
        }
    }
    true
}

fn theme_is_light() -> bool {
    if let Ok(v) = std::env::var("BULBA_THEME") {
        return v == "light";
    }
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(v) = fs::read_to_string(format!("{home}/.config/bulba/theme")) {
            match v.trim() {
                "light" => return true,
                "dark" => return false,
                _ => {}
            }
        }
    }
    if let Ok(v) = fs::read_to_string("/etc/bulba/theme") {
        return v.trim() == "light";
    }
    let hour = Command::new("date")
        .arg("+%H")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    (7..19).contains(&hour)
}

fn volume_state() -> (u32, bool) {
    let output = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .or_else(|_| {
            Command::new("pactl")
                .args(["get-sink-volume", "@DEFAULT_SINK@"])
                .output()
        });
    let Ok(output) = output else {
        return (50, false);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    if let Some(pos) = text.find("Volume:") {
        let rest = &text[pos + 7..];
        if let Some(token) = rest.split_whitespace().next() {
            if let Ok(v) = token.parse::<f64>() {
                return (
                    (v * 100.0).round().clamp(0.0, 100.0) as u32,
                    text.contains("MUTED"),
                );
            }
        }
    }
    (50, false)
}

fn volume_icon(volume: u32, muted: bool) -> gtk::Image {
    let name = if muted || volume == 0 {
        "audio-volume-muted-symbolic"
    } else if volume < 34 {
        "audio-volume-low-symbolic"
    } else if volume < 67 {
        "audio-volume-medium-symbolic"
    } else {
        "audio-volume-high-symbolic"
    };
    let img = gtk::Image::from_icon_name(name);
    img.set_pixel_size(16);
    img
}

fn change_volume(delta: &str) {
    let _ = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", delta])
        .status()
        .or_else(|_| {
            Command::new("pactl")
                .args(["set-sink-volume", "@DEFAULT_SINK@", delta])
                .status()
        });
}

fn toggle_mute() {
    let _ = Command::new("wpctl")
        .args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
        .status()
        .or_else(|_| {
            Command::new("pactl")
                .args(["set-sink-mute", "@DEFAULT_SINK@", "toggle"])
                .status()
        });
}

fn wifi_enabled() -> bool {
    Command::new("nmcli")
        .args(["radio", "wifi"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "enabled")
        .unwrap_or(false)
}

fn build_volume() -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("volume-button");
    let (vol, muted) = volume_state();
    button.set_child(Some(&volume_icon(vol, muted)));
    button.set_tooltip_text(Some(&format!(
        "Volume {vol}% — scroll to change, click to mute"
    )));

    let button_for_scroll = button.clone();
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll(move |_, _dx, dy| {
        if dy < 0.0 {
            change_volume("5%+");
        } else if dy > 0.0 {
            change_volume("5%-");
        }
        let (v, m) = volume_state();
        button_for_scroll.set_child(Some(&volume_icon(v, m)));
        button_for_scroll.set_tooltip_text(Some(&format!(
            "Volume {v}% — scroll to change, click to mute"
        )));
        glib::Propagation::Stop
    });
    button.add_controller(scroll);

    let button_for_click = button.clone();
    let click = gtk::GestureClick::new();
    click.connect_released(move |_, _, _, _| {
        toggle_mute();
        let (v, m) = volume_state();
        button_for_click.set_child(Some(&volume_icon(v, m)));
        button_for_click.set_tooltip_text(Some(&format!(
            "Volume {v}% — scroll to change, click to mute"
        )));
    });
    button.add_controller(click);

    let button_for_tick = button.clone();
    glib::timeout_add_seconds_local(2, move || {
        let (v, m) = volume_state();
        button_for_tick.set_child(Some(&volume_icon(v, m)));
        button_for_tick.set_tooltip_text(Some(&format!(
            "Volume {v}% — scroll to change, click to mute"
        )));
        glib::ControlFlow::Continue
    });
    button
}

fn page_header(title: &str) -> gtk::Box {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let t = gtk::Label::new(Some(title));
    t.add_css_class("cc-title");
    t.set_halign(gtk::Align::Start);
    h.append(&t);
    h
}

fn build_control_center() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    panel.add_css_class("control-center");
    panel.set_size_request(356, -1);
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::Start);
    panel.set_hexpand(false);
    panel.set_margin_top(56);
    panel.set_visible(false);

    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 2);
    sidebar.add_css_class("cc-sidebar");
    sidebar.set_size_request(58, -1);
    let logo = gtk::Image::from_icon_name("application-x-executable-symbolic");
    logo.set_pixel_size(22);
    let stack = gtk::Stack::new();
    stack.set_hexpand(false);
    stack.set_vexpand(true);
    stack.set_size_request(286, -1);
    let close = gtk::Button::with_label("✕");
    close.add_css_class("cc-icon");
    let panel_for_close = panel.clone();
    close.connect_clicked(move |_| panel_for_close.set_visible(false));

    let pages: Vec<(&str, &str, gtk::Widget)> = vec![
        ("home", "Home", build_cc_home()),
        ("calendar", "Calendar", {
            let page = gtk::Box::new(gtk::Orientation::Vertical, 6);
            page.add_css_class("cc-page");
            page.append(&page_header("Calendar"));
            let cal = gtk::Calendar::new();
            cal.set_hexpand(true);
            cal.set_vexpand(true);
            page.append(&cal);
            page.upcast()
        }),
        ("performance", "Performance", build_cc_perf()),
        ("overview", "Overview", build_cc_overview()),
        ("settings", "Settings", build_cc_settings()),
    ];
    for (name, label, page) in &pages {
        stack.add_titled(page, Some(*name), label);
    }
    let mut tabs = Vec::new();
    for (name, label, icon) in [
        ("home", "Home", "go-home-symbolic"),
        ("calendar", "Calendar", "x-office-calendar-symbolic"),
        ("performance", "Performance", "system-run-symbolic"),
        ("overview", "Overview", "view-grid-symbolic"),
        ("settings", "Settings", "preferences-system-symbolic"),
    ] {
        let b = gtk::ToggleButton::new();
        b.add_css_class("cc-tab");
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let img = gtk::Image::from_icon_name(icon);
        img.set_pixel_size(16);
        box_.append(&img);
        let l = gtk::Label::new(Some(label));
        l.add_css_class("cc-tab-label");
        box_.append(&l);
        b.set_child(Some(&box_));
        let stack_for_tab = stack.clone();
        if let Some(first) = tabs.first() {
            let _: &gtk::ToggleButton = first;
        }
        b.connect_clicked(move |_| {
            stack_for_tab.set_visible_child_name(name);
        });
        tabs.push(b.clone());
        sidebar.append(&b);
    }
    if let Some(first) = tabs.first() {
        first.set_active(true);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.add_css_class("cc-content");
    content.set_size_request(298, -1);
    content.set_hexpand(false);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let logo_label = gtk::Label::new(Some("BulbaOS"));
    logo_label.add_css_class("cc-brand");
    head.append(&logo_label);
    let sp = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    sp.set_hexpand(true);
    head.append(&sp);
    head.append(&close);
    content.append(&head);
    content.append(&stack);

    panel.append(&sidebar);
    panel.append(&content);
    panel
}

fn bluetooth_enabled() -> bool {
    Command::new("bluetoothctl")
        .arg("show")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("Powered: yes"))
        .unwrap_or(false)
}

fn caffeine_pidfile() -> String {
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "1000".into());
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| format!("/run/user/{uid}"));
    format!("{runtime}/bulba-caffeine.pid")
}

fn caffeine_enabled() -> bool {
    std::path::Path::new(&caffeine_pidfile()).is_file()
}

fn toggle_caffeine(on: bool) {
    let path = caffeine_pidfile();
    if on {
        if let Ok(child) = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=BulbaOS",
                "--why=Caffeine",
                "sleep",
                "infinity",
            ])
            .spawn()
        {
            let _ = std::fs::write(&path, child.id().to_string());
        }
    } else if let Ok(pid) = std::fs::read_to_string(&path) {
        let _ = Command::new("kill").arg(pid.trim()).status();
        let _ = std::fs::remove_file(&path);
    }
}

fn dnd_path() -> String {
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "1000".into());
    let runtime = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| format!("/run/user/{uid}"));
    format!("{runtime}/bulba-dnd")
}

fn dnd_enabled() -> bool {
    std::path::Path::new(&dnd_path()).is_file()
}

fn toggle_dnd(on: bool) {
    let path = dnd_path();
    if on {
        let _ = std::fs::write(&path, b"1\n");
    } else {
        let _ = std::fs::remove_file(&path);
    }
}

fn build_cc_home() -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.add_css_class("cc-page");
    page.append(&page_header("Control Center"));
    let user = std::env::var("USER").unwrap_or_else(|_| "bulba".into());
    let host = fs::read_to_string("/etc/hostname")
        .unwrap_or_else(|_| "bulba".into())
        .trim()
        .to_string();
    let card = gtk::Box::new(gtk::Orientation::Vertical, 2);
    card.add_css_class("cc-user-card");
    card.set_size_request(286, 62);
    let name = gtk::Label::new(Some(&user));
    name.add_css_class("cc-user-name");
    name.set_halign(gtk::Align::Start);
    card.append(&name);
    let hostline = gtk::Label::new(Some(&format!("{user}@{host} · BulbaOS 0.1")));
    hostline.add_css_class("cc-sub");
    hostline.set_halign(gtk::Align::Start);
    card.append(&hostline);
    page.append(&card);

    let quick = gtk::Grid::new();
    quick.set_row_spacing(6);
    quick.set_column_spacing(6);
    quick.set_column_homogeneous(true);
    for (i, (label, icon)) in [
        ("Wi-Fi", "network-wireless-symbolic"),
        ("Bluetooth", "bluetooth-symbolic"),
        ("Caffeine", "preferences-desktop-screensaver-symbolic"),
        ("Night Light", "night-light-symbolic"),
        ("Do Not Disturb", "notifications-disabled-symbolic"),
        ("Performance", "system-run-symbolic"),
    ]
    .iter()
    .enumerate()
    {
        let b = gtk::ToggleButton::new();
        b.add_css_class("cc-toggle");
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 3);
        let img = gtk::Image::from_icon_name(icon);
        img.set_pixel_size(16);
        box_.append(&img);
        let l = gtk::Label::new(Some(label));
        l.add_css_class("cc-toggle-label");
        box_.append(&l);
        b.set_child(Some(&box_));
        match *label {
            "Wi-Fi" => {
                b.set_active(wifi_enabled());
                b.connect_toggled(|b| {
                    let arg = if b.is_active() { "on" } else { "off" };
                    let _ = Command::new("nmcli").args(["radio", "wifi", arg]).status();
                });
            }
            "Bluetooth" => {
                b.set_active(bluetooth_enabled());
                b.connect_toggled(|b| {
                    let arg = if b.is_active() { "on" } else { "off" };
                    let _ = Command::new("bluetoothctl").args(["power", arg]).status();
                });
            }
            "Caffeine" => {
                b.set_active(caffeine_enabled());
                b.connect_toggled(|b| toggle_caffeine(b.is_active()));
            }
            "Do Not Disturb" => {
                b.set_active(dnd_enabled());
                b.connect_toggled(|b| toggle_dnd(b.is_active()));
            }
            _ => {}
        }
        quick.attach(&b, (i % 3) as i32, (i / 3) as i32, 1, 1);
    }
    page.append(&quick);

    let vol = gtk::Box::new(gtk::Orientation::Vertical, 3);
    vol.add_css_class("cc-row");
    let vol_title = gtk::Label::new(Some("Volume"));
    vol_title.set_halign(gtk::Align::Start);
    vol.append(&vol_title);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    scale.set_value(volume_state().0 as f64);
    scale.set_hexpand(true);
    scale.connect_value_changed(|scale| {
        let v = scale.value().round() as u32;
        let _ = Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{v}%")])
            .status();
    });
    vol.append(&scale);
    page.append(&vol);
    page.upcast()
}

fn build_cc_perf() -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.add_css_class("cc-page");
    page.append(&page_header("Performance"));
    let uptime = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mem = Command::new("free")
        .arg("-m")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    let text = format!("Load: {uptime}\n\n{mem}");
    let l = gtk::Label::new(Some(&text));
    l.add_css_class("cc-mono");
    l.set_halign(gtk::Align::Start);
    l.set_valign(gtk::Align::Start);
    l.set_wrap(true);
    l.set_max_width_chars(42);
    page.append(&l);
    page.upcast()
}

fn build_cc_overview() -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.add_css_class("cc-page");
    page.append(&page_header("Overview"));
    for text in [
        "Dynamic workspaces: main + scrollable neighbours",
        "Pinned apps: icons only, no labels",
        "Spotlight: Super+Space",
        "Overview: Super+Tab / F1",
    ] {
        let l = gtk::Label::new(Some(text));
        l.add_css_class("cc-row");
        l.set_halign(gtk::Align::Start);
        l.set_wrap(true);
        l.set_max_width_chars(42);
        page.append(&l);
    }
    page.upcast()
}

fn build_cc_settings() -> gtk::Widget {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page.add_css_class("cc-page");
    page.append(&page_header("Settings"));
    let b = gtk::Button::with_label("Open BulbaOS Settings…");
    b.add_css_class("cc-action");
    b.connect_clicked(|_| run_command("bulba-settings"));
    page.append(&b);
    page.upcast()
}

fn build_calendar() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
    panel.add_css_class("calendar-panel");
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::Start);
    panel.set_margin_top(56);
    panel.set_size_request(300, -1);
    panel.set_visible(false);
    let cal = gtk::Calendar::new();
    panel.append(&cal);
    panel
}

#[derive(Clone)]
struct Lazy {
    root: gtk::Overlay,
    slot: Rc<RefCell<Option<gtk::Box>>>,
    build: Rc<dyn Fn() -> gtk::Box>,
    on_show: Rc<dyn Fn(bool)>,
}

impl Lazy {
    fn new(root: &gtk::Overlay, build: impl Fn() -> gtk::Box + 'static) -> Self {
        Self {
            root: root.clone(),
            slot: Rc::new(RefCell::new(None)),
            build: Rc::new(build),
            on_show: Rc::new(|_| {}),
        }
    }

    fn on_show(self, f: impl Fn(bool) + 'static) -> Self {
        Self {
            on_show: Rc::new(f),
            ..self
        }
    }

    fn widget(&self) -> gtk::Box {
        if let Some(w) = self.slot.borrow().as_ref() {
            return w.clone();
        }
        let w = (self.build)();
        w.set_visible(false);
        self.root.add_overlay(&w);
        *self.slot.borrow_mut() = Some(w.clone());
        w
    }

    fn toggle(&self) {
        let w = self.widget();
        let next = !w.is_visible();
        w.set_visible(next);
        (self.on_show)(next);
    }

    fn show(&self) {
        self.widget().set_visible(true);
        (self.on_show)(true);
    }

    fn hide(&self) {
        if let Some(w) = self.slot.borrow().as_ref() {
            w.set_visible(false);
        }
        (self.on_show)(false);
    }
}

fn build_topbar(
    clock: &gtk::Label,
    overview: &Lazy,
    control: &Lazy,
    calendar: &Lazy,
) -> gtk::CenterBox {
    let bar = gtk::CenterBox::new();
    bar.add_css_class("topbar");

    let logo = gtk::Button::new();
    logo.add_css_class("logo-button");
    logo.set_tooltip_text(Some("Overview"));
    logo.set_child(Some(&image_icon(
        "logo",
        "application-x-executable-symbolic",
    )));
    let overview_for_click = overview.clone();
    logo.connect_clicked(move |_| overview_for_click.toggle());
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    left.append(&logo);
    let dots = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for i in 0..4 {
        let dot = gtk::Button::with_label("●");
        dot.add_css_class("ws-dot");
        if i == 0 {
            dot.add_css_class("active");
        }
        let overview_for_dot = overview.clone();
        dot.connect_clicked(move |_| overview_for_dot.toggle());
        dots.append(&dot);
    }
    left.append(&dots);

    clock.add_css_class("clock");
    let clock_button = gtk::Button::new();
    clock_button.add_css_class("clock-button");
    clock_button.set_child(Some(clock));
    let cal_for_clock = calendar.clone();
    clock_button.connect_clicked(move |_| cal_for_clock.toggle());
    let center = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    center.set_halign(gtk::Align::Center);
    center.append(&clock_button);

    let right = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    right.set_halign(gtk::Align::End);
    let bulba = gtk::Button::new();
    bulba.add_css_class("bulba-button");
    bulba.set_tooltip_text(Some("Control Center"));
    bulba.set_child(Some(&image_icon(
        "logo",
        "application-x-executable-symbolic",
    )));
    let control_for_bulba = control.clone();
    bulba.connect_clicked(move |_| control_for_bulba.toggle());
    right.append(&bulba);
    right.append(&build_volume());
    let menu = gtk::Button::with_label("⋯");
    menu.add_css_class("activities");
    right.append(&menu);

    bar.set_start_widget(Some(&left));
    bar.set_center_widget(Some(&center));
    bar.set_end_widget(Some(&right));
    bar
}

fn image_icon(name: &str, fallback: &str) -> gtk::Image {
    let bytes: Option<&[u8]> = match name {
        "terminal" => Some(include_bytes!("../../assets/icons/terminal.png")),
        "files" => Some(include_bytes!("../../assets/icons/files.png")),
        "settings" => Some(include_bytes!("../../assets/icons/settings.png")),
        "spotlight" => Some(include_bytes!("../../assets/icons/spotlight.png")),
        "overview" => Some(include_bytes!("../../assets/icons/overview.png")),
        "logo" => Some(include_bytes!("../../assets/icons/logo.png")),
        "app" => Some(include_bytes!("../../assets/icons/app.png")),
        _ => None,
    };
    if let Some(bytes) = bytes {
        if let Ok(pixbuf) = gtk::gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(bytes)) {
            let texture = gdk::Texture::for_pixbuf(&pixbuf);
            let img = gtk::Image::from_paintable(Some(&texture));
            img.set_pixel_size(24);
            return img;
        }
    }
    let img = gtk::Image::from_icon_name(fallback);
    img.set_pixel_size(24);
    img
}

fn symbolic_icon(name: &str) -> gtk::Image {
    let img = gtk::Image::from_icon_name(name);
    img.set_pixel_size(22);
    img
}

fn dock_mode() -> String {
    if let Ok(v) = std::env::var("BULBA_DOCK") {
        return v;
    }
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(v) = fs::read_to_string(format!("{home}/.config/bulba/dock")) {
            return v.trim().to_string();
        }
    }
    "overview".into()
}

fn build_dock(spotlight: &Lazy) -> gtk::Box {
    let dock = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    dock.add_css_class("dock");
    dock.set_halign(gtk::Align::Center);
    let apps = [
        ("Terminal", "foot", "terminal"),
        ("Files", "foot -e sh -c 'ls -la; exec sh'", "files"),
        ("Settings", "bulba-settings", "settings"),
        ("Spotlight", "", "spotlight"),
    ];
    for (tooltip, cmd, icon) in apps {
        let button = gtk::Button::new();
        button.add_css_class("dock-icon");
        button.set_tooltip_text(Some(tooltip));
        button.set_child(Some(&image_icon(icon, "application-x-executable-symbolic")));
        let cmd = cmd.to_string();
        let spotlight = spotlight.clone();
        button.connect_clicked(move |_| {
            if cmd.is_empty() {
                spotlight.toggle();
            } else {
                run_command(&cmd);
            }
        });
        dock.append(&button);
    }
    dock
}

fn build_spotlight(apps: Rc<Vec<AppEntry>>) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    panel.add_css_class("spotlight");
    panel.set_valign(gtk::Align::Start);
    panel.set_visible(false);

    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some("Spotlight — apps, settings, actions"));
    panel.append(&entry);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("results");
    panel.append(&list);

    let hint = gtk::Label::new(Some("Type to search · Enter to launch · Esc to close"));
    hint.add_css_class("hint");
    panel.append(&hint);

    let apps_for_search = apps.clone();
    let list_for_search = list.clone();
    let list_for_activate = list.clone();
    let panel_for_key = panel.clone();
    entry.connect_changed(move |entry| {
        while let Some(row) = list_for_search.first_child() {
            list_for_search.remove(&row);
        }
        let query = entry.text().to_string().to_lowercase();
        if query.is_empty() {
            return;
        }
        let mut shown = 0;
        for app in apps_for_search.iter() {
            if shown >= 8 {
                break;
            }
            if app.name.to_lowercase().contains(&query) {
                let row = gtk::ListBoxRow::new();
                let label = gtk::Label::new(Some(&app.name));
                label.set_halign(gtk::Align::Start);
                label.add_css_class("result");
                row.set_child(Some(&label));
                let exec = app.exec.clone();
                row.connect_activate(move |_| launch_exec(&exec));
                list_for_search.append(&row);
                shown += 1;
            }
        }
    });
    entry.connect_activate(move |_| {
        if let Some(row) = list_for_activate.row_at_index(0) {
            row.activate();
            panel_for_key.set_visible(false);
        }
    });
    panel
}

fn build_overview(apps: Rc<Vec<AppEntry>>) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 10);
    panel.add_css_class("overview");
    panel.set_valign(gtk::Align::Fill);
    panel.set_visible(false);

    let strip = gtk::ScrolledWindow::new();
    strip.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    strip.set_kinetic_scrolling(true);
    strip.set_hexpand(true);
    strip.set_vexpand(true);
    strip.set_overlay_scrolling(false);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.set_halign(gtk::Align::Center);
    row.set_valign(gtk::Align::Center);
    strip.set_child(Some(&row));
    panel.append(&strip);

    let cards: Rc<RefCell<Vec<gtk::Box>>> = Rc::new(RefCell::new(Vec::new()));
    let selected: Rc<Cell<usize>> = Rc::new(Cell::new(0));

    fn make_workspace(
        row: &gtk::Box,
        cards: &Rc<RefCell<Vec<gtk::Box>>>,
        selected: &Rc<Cell<usize>>,
        apps: &Rc<Vec<AppEntry>>,
        wide: bool,
    ) -> gtk::Box {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("ws-card");
        card.set_size_request(if wide { 720 } else { 320 }, 330);

        let click = gtk::GestureClick::new();
        let cards_c = cards.clone();
        let selected_c = selected.clone();
        let card_for_click = card.clone();
        click.connect_pressed(move |_, _, _, _| {
            let my = cards_c
                .borrow()
                .iter()
                .position(|c| c == &card_for_click)
                .unwrap_or(0);
            selected_c.set(my);
            for (i, c) in cards_c.borrow().iter().enumerate() {
                if i == my {
                    c.add_css_class("selected");
                } else {
                    c.remove_css_class("selected");
                }
            }
        });
        card.add_controller(click);

        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
        let cards_d = cards.clone();
        let selected_d = selected.clone();
        let row_d = row.clone();
        let apps_d = apps.clone();
        drop.connect_drop(move |_, value, _, _| {
            let Ok(name) = value.get::<String>() else {
                return false;
            };
            let Some(app) = apps_d.iter().find(|a| a.name == name).cloned() else {
                return false;
            };
            let idx = selected_d.get();
            let last = cards_d.borrow().len().saturating_sub(1);
            if let Some(card) = cards_d.borrow().get(idx) {
                let chip = gtk::Label::new(Some(&app.name));
                chip.add_css_class("window-chip");
                chip.set_halign(gtk::Align::Start);
                card.append(&chip);
                launch_in_workspace(&app.exec, idx);
                if idx == last {
                    make_workspace(&row_d, &cards_d, &selected_d, &apps_d, false);
                }
                true
            } else {
                false
            }
        });
        card.add_controller(drop);

        row.append(&card);
        cards.borrow_mut().push(card.clone());
        card
    }

    make_workspace(&row, &cards, &selected, &apps, true).add_css_class("selected");
    make_workspace(&row, &cards, &selected, &apps, false);

    let app_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    app_row.add_css_class("pinned-row");
    app_row.set_halign(gtk::Align::Center);
    for app in apps.iter().take(10) {
        let b = gtk::Button::new();
        b.add_css_class("dock-icon");
        b.set_tooltip_text(Some(&format!("{} — drag to a workspace", app.name)));
        b.set_child(Some(&symbolic_icon("application-x-executable-symbolic")));

        let drag = gtk::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        let app_name = app.name.clone();
        drag.connect_prepare(move |_, _, _| {
            let value = app_name.to_value();
            Some(gdk::ContentProvider::for_value(&value))
        });
        b.add_controller(drag);

        let cards_c = cards.clone();
        let selected_c = selected.clone();
        let app_name = app.name.clone();
        let app_exec = app.exec.clone();
        b.connect_clicked(move |_| {
            let idx = selected_c.get();
            if let Some(card) = cards_c.borrow().get(idx) {
                let chip = gtk::Label::new(Some(&app_name));
                chip.add_css_class("window-chip");
                chip.set_halign(gtk::Align::Start);
                card.append(&chip);
                launch_in_workspace(&app_exec, idx);
            }
        });
        app_row.append(&b);
    }
    panel.append(&app_row);

    let hint = gtk::Label::new(Some(
        "Drag an app onto a workspace to launch it there · swipe horizontally to switch",
    ));
    hint.add_css_class("hint");
    hint.set_halign(gtk::Align::Center);
    panel.append(&hint);
    panel
}

const OVERVIEW_DARK: &str = r#"
.overview { background: rgba(0,0,0,0.80); padding: 24px; }
.overview-title { color: #ffffff; font-size: 26px; font-weight: 750; }
.ws-card { background: rgba(13,13,13,0.96); border: 1px solid #262626; border-radius: 14px; padding: 12px; min-width: 300px; min-height: 150px; }
.ws-card:hover { border-color: #ffa62b; }
.ws-card.selected { background: #171717; border-color: #3d3d3d; }
.ws-title { color: #ffa62b; font-weight: 700; font-size: 12px; }
.window-chip { background: #171717; border-radius: 8px; padding: 6px 8px; color: #d0d0d0; font-size: 11px; }
.pinned-row { margin-top: 18px; padding: 10px; background: rgba(10,10,10,0.92); border: 1px solid #262626; border-radius: 14px; }
.pinned-title { color: #888888; font-size: 11px; }
"#;

const OVERVIEW_LIGHT: &str = r#"
.overview { background: rgba(255,255,255,0.82); padding: 24px; }
.overview-title { color: #000000; font-size: 26px; font-weight: 750; }
.ws-card { background: rgba(255,255,255,0.97); border: 1px solid #ddd8cc; border-radius: 14px; padding: 12px; min-width: 300px; min-height: 150px; }
.ws-card:hover { border-color: #ff8a00; }
.ws-card.selected { background: #fffdf8; border-color: #b9b3a6; }
.ws-title { color: #ff8a00; font-weight: 700; font-size: 12px; }
.window-chip { background: #f4efe5; border-radius: 8px; padding: 6px 8px; color: #333333; font-size: 11px; }
.pinned-row { margin-top: 18px; padding: 10px; background: rgba(250,248,243,0.96); border: 1px solid #ddd8cc; border-radius: 14px; }
.pinned-title { color: #777777; font-size: 11px; }
"#;

#[derive(Clone)]
struct Palette {
    bg: String,
    panel: String,
    panel2: String,
    border: String,
    fg: String,
    muted: String,
    accent: String,
}

fn fallback_palette(light: bool) -> Palette {
    if light {
        Palette {
            bg: "ffffff".into(),
            panel: "f4f1ea".into(),
            panel2: "ece8df".into(),
            border: "d7d1c5".into(),
            fg: "000000".into(),
            muted: "666666".into(),
            accent: "ff8a00".into(),
        }
    } else {
        Palette {
            bg: "000000".into(),
            panel: "0d0d0d".into(),
            panel2: "070707".into(),
            border: "2a2a2a".into(),
            fg: "ffffff".into(),
            muted: "9a9a9a".into(),
            accent: "ffa62b".into(),
        }
    }
}

fn parse_palette(text: &str, section: &str) -> Option<Palette> {
    let mut active = false;
    let mut p = fallback_palette(section == "light");
    let mut any = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            active = line == format!("[{section}]");
            continue;
        }
        if !active {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "bg" => p.bg = v.trim().into(),
            "panel" => p.panel = v.trim().into(),
            "panel2" => p.panel2 = v.trim().into(),
            "border" => p.border = v.trim().into(),
            "fg" => p.fg = v.trim().into(),
            "muted" => p.muted = v.trim().into(),
            "accent" => p.accent = v.trim().into(),
            _ => continue,
        }
        any = true;
    }
    any.then_some(p)
}

fn load_palette(light: bool) -> Palette {
    let section = if light { "light" } else { "dark" };
    for path in [
        std::env::var("HOME")
            .ok()
            .map(|h| format!("{h}/.config/bulba/palette")),
        Some("/etc/bulba/palette".to_string()),
    ]
    .into_iter()
    .flatten()
    {
        if let Ok(text) = fs::read_to_string(path) {
            if let Some(p) = parse_palette(&text, section) {
                return p;
            }
        }
    }
    fallback_palette(light)
}

fn css_with_palette(light: bool) -> String {
    let p = load_palette(light);
    let base = if light { LIGHT_CSS } else { DARK_CSS };
    let overview = if light { OVERVIEW_LIGHT } else { OVERVIEW_DARK };
    let mut css = format!("{base}{overview}");
    let pairs: Vec<(&str, String)> = if light {
        vec![
            ("#ffffff", p.bg.clone()),
            ("#faf8f3", p.panel.clone()),
            ("#f4f1ea", p.panel.clone()),
            ("#f4efe5", p.panel2.clone()),
            ("#ece8df", p.panel2.clone()),
            ("#fffdf8", p.bg.clone()),
            ("#ddd8cc", p.border.clone()),
            ("#d7d1c5", p.border.clone()),
            ("#000000", p.fg.clone()),
            ("#666666", p.muted.clone()),
            ("#777777", p.muted.clone()),
            ("#8a8a8a", p.muted.clone()),
            ("#ff8a00", p.accent.clone()),
        ]
    } else {
        vec![
            ("#000000", p.bg.clone()),
            ("#0d0d0d", p.panel.clone()),
            ("#070707", p.panel2.clone()),
            ("#171717", p.panel2.clone()),
            ("#1a1a1a", p.panel2.clone()),
            ("#2a2a2a", p.border.clone()),
            ("#3d3d3d", p.border.clone()),
            ("#4a4a4a", p.border.clone()),
            ("#ffffff", p.fg.clone()),
            ("#9a9a9a", p.muted.clone()),
            ("#ffa62b", p.accent.clone()),
            ("#e2a44a", p.accent.clone()),
        ]
    };
    for (from, to) in pairs {
        css = css.replace(from, &format!("#{to}"));
    }
    if !blur_enabled() {
        if light {
            css = css.replace("rgba(250,248,243,0.90)", &format!("#{}", p.panel));
            css = css.replace("rgba(250,248,243,0.96)", &format!("#{}", p.panel));
            css = css.replace("rgba(255,255,255,0.82)", &format!("#{}", p.panel));
        } else {
            css = css.replace("rgba(10,10,10,0.88)", &format!("#{}", p.panel));
            css = css.replace("rgba(10,10,10,0.94)", &format!("#{}", p.panel));
            css = css.replace("rgba(8,8,8,0.98)", &format!("#{}", p.panel));
            css = css.replace("rgba(0,0,0,0.80)", &format!("#{}", p.panel));
        }
    }
    css
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("org.bulbaos.Shell")
        .build();

    let overview_demo = std::env::var("BULBA_OVERVIEW").is_ok();
    app.connect_activate(move |app| {
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("BulbaOS Shell")
            .default_width(1280)
            .default_height(720)
            .decorated(false)
            .build();
        window.set_decorated(false);
        window.fullscreen();

        let light = theme_is_light();
        let provider = gtk::CssProvider::new();
        let css = css_with_palette(light);
        provider.load_from_data(&css);
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("display"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let root = gtk::Overlay::new();
        root.add_css_class("root");

        let apps = Rc::new(read_apps());
        // Overlays are built on first use. The old shell built every widget at
        // login, including the full control center, calendar and spotlight.
        let overview_lazy = Lazy::new(&root, {
            let apps = apps.clone();
            move || build_overview(apps.clone())
        });
        let control = Lazy::new(&root, build_control_center);
        let calendar = Lazy::new(&root, build_calendar);
        let spotlight_lazy = Lazy::new(&root, {
            let apps = apps.clone();
            move || build_spotlight(apps.clone())
        });

        let dock_revealer = gtk::Revealer::new();
        dock_revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        dock_revealer.set_transition_duration(180);
        let mode = dock_mode();
        dock_revealer.set_reveal_child(mode == "always");
        let dock_for_vis = dock_revealer.clone();
        let mode_for_vis = mode.clone();
        let overview = overview_lazy.on_show(move |open| {
            if open {
                dock_for_vis.set_reveal_child(true);
            } else if mode_for_vis != "always" {
                dock_for_vis.set_reveal_child(false);
            }
        });
        if overview_demo {
            overview.show();
        }
        if std::env::var("BULBA_CONTROL_CENTER").is_ok() {
            control.show();
        }

        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let clock = gtk::Label::new(Some("--:--"));
        layout.append(&build_topbar(&clock, &overview, &control, &calendar));
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        layout.append(&spacer);
        dock_revealer.set_child(Some(&build_dock(&spotlight_lazy)));
        layout.append(&dock_revealer);
        root.set_child(Some(&layout));

        if mode == "auto" {
            let dock_for_motion = dock_revealer.clone();
            let motion = gtk::EventControllerMotion::new();
            motion.connect_motion(move |_, _x, y| {
                let h = 720.0;
                if y > h - 90.0 {
                    dock_for_motion.set_reveal_child(true);
                } else {
                    dock_for_motion.set_reveal_child(false);
                }
            });
            root.add_controller(motion);
        }

        let spotlight_for_key = spotlight_lazy.clone();
        let overview_for_key = overview.clone();
        let key = gtk::EventControllerKey::new();
        key.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window_for_key = window.clone();
        key.connect_key_pressed(move |_, keyval, _, modifiers| {
            if (keyval == gdk::Key::space && modifiers.contains(gdk::ModifierType::SUPER_MASK))
                || keyval == gdk::Key::F1
            {
                spotlight_for_key.toggle();
                return glib::Propagation::Stop;
            }
            if keyval == gdk::Key::Tab && modifiers.contains(gdk::ModifierType::SUPER_MASK) {
                overview_for_key.toggle();
                return glib::Propagation::Stop;
            }
            if (keyval == gdk::Key::Left || keyval == gdk::Key::Right)
                && modifiers.contains(gdk::ModifierType::SUPER_MASK)
            {
                overview_for_key.show();
                return glib::Propagation::Stop;
            }
            if keyval == gdk::Key::Escape {
                spotlight_for_key.hide();
                overview_for_key.hide();
                return glib::Propagation::Stop;
            }
            if keyval == gdk::Key::q && modifiers.contains(gdk::ModifierType::SUPER_MASK) {
                window_for_key.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key);

        let overview_for_swipe = overview.clone();
        let gesture = gtk::GestureSwipe::new();
        gesture.connect_swipe(move |_, vx, _| {
            if vx.abs() > 150.0 {
                overview_for_swipe.show();
            }
        });
        root.add_controller(gesture);

        let clock_for_tick = clock.clone();
        glib::timeout_add_seconds_local(1, move || {
            if let Ok(out) = Command::new("date").arg("+%H:%M").output() {
                clock_for_tick.set_label(String::from_utf8_lossy(&out.stdout).trim());
            }
            glib::ControlFlow::Continue
        });

        window.set_child(Some(&root));
        window.present();
    });

    app.run()
}
