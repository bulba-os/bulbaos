use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::Duration;

use glib::prelude::ToValue;
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use libadwaita as adw;

// Single Adwaita named-color stylesheet for light and dark. Surface and
// accent colors come from the @define-color values injected by
// css_with_palette() (palette file) or from the libadwaita stylesheet
// selected through StyleManager; no raw hex or alpha literals here.
// Panels are opaque: backdrop blur is a compositor feature, not a CSS
// alpha swap, so there is no blur claim to honor.
const SHELL_CSS: &str = r#"
* { font-family: "Cantarell", "Inter", "DejaVu Sans", sans-serif; }
window, .root { background: transparent; color: @window_fg_color; }
.topbar {
    margin: 10px 12px 0 12px;
    padding: 6px 12px;
    background: @headerbar_bg_color;
    color: @headerbar_fg_color;
    border: 1px solid @borders;
    border-radius: 14px;
    min-height: 30px;
}
.logo-button { background: transparent; border: none; padding: 1px 4px; border-radius: 8px; }
.bulba-button { background: transparent; border: none; padding: 2px 4px; border-radius: 8px; }
.clock-button { background: transparent; border: none; padding: 2px 8px; border-radius: 9px; }
.clock-button:hover { background: alpha(@headerbar_fg_color, 0.18); }
@keyframes cc-in { from { opacity: 0; transform: scale(0.97); } to { opacity: 1; transform: scale(1); } }
.volume-button { background: transparent; border: none; padding: 3px 4px; border-radius: 8px; min-width: 24px; }
.volume-button:hover { background: alpha(@headerbar_fg_color, 0.18); }
.control-center { background: @card_bg_color; color: @card_fg_color; border: 1px solid @borders; border-radius: 16px; animation: cc-in 160ms ease-out; }
.control-center .cc-sidebar { background: @sidebar_bg_color; color: @sidebar_fg_color; border-right: 1px solid @borders; border-radius: 16px 0 0 16px; padding: 8px 6px; min-width: 76px; }
.control-center .cc-tab { background: transparent; border: none; border-radius: 8px; padding: 5px 3px; color: @sidebar_fg_color; }
.control-center .cc-tab:checked { background: @accent_bg_color; color: @accent_fg_color; }
.control-center .cc-content { padding: 8px; min-width: 280px; }
.control-center .cc-brand { color: @accent_color; font-weight: 800; }
.control-center .cc-page { padding: 4px; }
.control-center .cc-mono { font-family: "DejaVu Sans Mono", monospace; color: @card_fg_color; }
.calendar-panel { background: @card_bg_color; color: @card_fg_color; border: 1px solid @borders; border-radius: 16px; padding: 10px; animation: cc-in 160ms ease-out; }
.control-center .cc-row { background: @view_bg_color; color: @view_fg_color; border-radius: 8px; padding: 6px 8px; }
.control-center .cc-icon { background: transparent; border: none; color: @card_fg_color; padding: 4px; border-radius: 7px; }
.control-center .cc-icon:hover { background: alpha(@card_fg_color, 0.14); }
.control-center .cc-user-card { background: @headerbar_bg_color; color: @headerbar_fg_color; border: 1px solid @borders; border-radius: 10px; padding: 7px 10px; }
.control-center image, .dock image { -gtk-icon-style: symbolic; }
.control-center .cc-toggle { background: @view_bg_color; border: 1px solid @borders; border-radius: 8px; padding: 4px; color: @view_fg_color; }
.control-center .cc-toggle:hover { border-color: @accent_bg_color; }
.control-center .cc-toggle:checked { background: @accent_bg_color; border-color: @accent_bg_color; color: @accent_fg_color; }
.ws-dot { background: transparent; border: none; padding: 4px 3px; }
.ws-dot .ws-pill { min-width: 8px; min-height: 8px; border-radius: 999px; background: alpha(@window_fg_color, 0.35); }
.ws-dot.active .ws-pill { background: @accent_bg_color; }
.ws-dot:hover .ws-pill { background: @accent_color; }
.dock {
    margin: 0 16px 10px 16px;
    padding: 4px 6px;
    background: @card_bg_color;
    color: @card_fg_color;
    border: 1px solid @borders;
    border-radius: 14px;
}
.dock button, .dock button.dock-icon {
    min-width: 30px; min-height: 30px; padding: 6px;
    background: @view_bg_color;
    border: 1px solid @borders;
    border-radius: 12px;
    color: @view_fg_color;
}
.dock button:hover { background: alpha(@view_fg_color, 0.12); border-color: @accent_bg_color; }
.spotlight {
    background: @popover_bg_color;
    color: @popover_fg_color;
    border: 1px solid @borders;
    border-radius: 22px;
    padding: 14px;
    min-width: 320px;
    box-shadow: 0 24px 80px alpha(@popover_fg_color, 0.25);
}
.result {
    background: transparent;
    border: none;
    border-radius: 10px;
    padding: 8px 10px;
    color: @popover_fg_color;
}
.result:hover { background: alpha(@popover_fg_color, 0.12); }
.result:selected { background: @accent_bg_color; color: @accent_fg_color; }
.overview { background: @window_bg_color; color: @window_fg_color; padding: 24px; }
.ws-card { background: @card_bg_color; color: @card_fg_color; border: 1px solid @borders; border-radius: 14px; padding: 12px; min-width: 280px; min-height: 160px; }
.ws-card:hover { border-color: @accent_bg_color; }
.ws-card.selected { background: @view_bg_color; border-color: @accent_bg_color; }
.ws-title { color: @accent_color; }
.pinned-row { margin-top: 18px; padding: 10px; background: @card_bg_color; color: @card_fg_color; border: 1px solid @borders; border-radius: 14px; }
"#;

#[derive(Clone)]
struct AppEntry {
    name: String,
    exec: String,
    icon: Option<String>,
}

fn parse_app(text: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let mut name = None;
    let mut exec = None;
    let mut app_type = None;
    let mut hidden = false;
    let mut icon = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| value.to_string());
        } else if let Some(value) = line.strip_prefix("Exec=") {
            exec.get_or_insert_with(|| value.to_string());
        } else if let Some(value) = line.strip_prefix("Icon=") {
            if !value.is_empty() {
                icon.get_or_insert_with(|| value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("Type=") {
            app_type = Some(value);
        } else if matches!(line, "Hidden=true" | "NoDisplay=true") {
            hidden = true;
        }
    }
    if hidden || app_type.is_some_and(|kind| kind != "Application") {
        return None;
    }
    Some(AppEntry {
        name: name?,
        exec: exec?,
        icon,
    })
}

fn read_apps() -> Vec<AppEntry> {
    let mut apps = Vec::new();
    for dir in ["/usr/share/applications", "/usr/local/share/applications"] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_app(&text) {
                apps.push(app);
            }
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|left, right| left.name == right.name && left.exec == right.exec);
    apps
}

fn exec_arguments(exec: &str) -> Option<Vec<OsString>> {
    let mut arguments = glib::shell_parse_argv(exec).ok()?;
    arguments.retain(|argument| {
        argument.to_str().is_none_or(|value| {
            if value == "%%" {
                return true;
            }
            value.len() != 2 || !value.starts_with('%') || !value.is_ascii()
        })
    });
    for argument in &mut arguments {
        if argument == "%%" {
            *argument = OsString::from("%");
        }
    }
    (!arguments.is_empty()).then_some(arguments)
}

fn launch_exec(exec: &str) {
    let Some(arguments) = exec_arguments(exec) else {
        return;
    };
    let _ = Command::new(&arguments[0]).args(&arguments[1..]).spawn();
}

fn run_command(cmd: &str) {
    let _ = Command::new("sh").arg("-c").arg(cmd).spawn();
}

fn comp_command(command: &str) -> Option<String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let mut stream = UnixStream::connect(PathBuf::from(runtime).join("bulba-comp.sock")).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_millis(200)))
        .ok()?;
    writeln!(stream, "{command}").ok()?;
    stream.shutdown(std::net::Shutdown::Write).ok()?;
    let mut response = String::new();
    stream.read_to_string(&mut response).ok()?;
    Some(response)
}

fn parse_workspace_status(response: &str) -> Option<(usize, usize)> {
    let mut words = response.split_whitespace();
    if words.next()? != "workspace" {
        return None;
    }
    let active = words.next()?.parse::<usize>().ok()?.checked_sub(1)?;
    let count = words.next()?.parse::<usize>().ok()?;
    (words.next().is_none() && count > 0 && active < count).then_some((active, count))
}

fn update_workspace_ui(
    active: &Rc<Cell<usize>>,
    dots: &Rc<RefCell<Vec<gtk::Button>>>,
    index: usize,
) {
    active.set(index);
    for (dot_index, dot) in dots.borrow().iter().enumerate() {
        if dot_index == index {
            dot.add_css_class("active");
        } else {
            dot.remove_css_class("active");
        }
    }
}

fn switch_workspace(index: usize, active: &Rc<Cell<usize>>, dots: &Rc<RefCell<Vec<gtk::Button>>>) {
    if let Some(response) = comp_command(&format!("workspace {}", index + 1)) {
        if let Some((current, _)) = parse_workspace_status(&response) {
            update_workspace_ui(active, dots, current);
        }
    }
}

fn launch_in_workspace(exec: &str, workspace: usize) {
    if PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_default())
        .join("bulba-comp.sock")
        .exists()
    {
        let _ = comp_command(&format!("workspace {}", workspace + 1));
    } else if std::env::var_os("NIRI_SOCKET").is_some() {
        let index = (workspace + 1).to_string();
        let _ = Command::new("niri")
            .args(["msg", "action", "focus-workspace", &index])
            .status();
    } else if std::env::var_os("SWAYSOCK").is_some() {
        let _ = Command::new("swaymsg")
            .arg(format!("workspace number {}", workspace + 1))
            .status();
    }
    launch_exec(exec);
}

fn user_config(name: &str) -> Option<String> {
    let home = std::env::var("HOME").ok()?;
    fs::read_to_string(PathBuf::from(home).join(".config/bulba").join(name))
        .ok()
        .map(|value| value.trim().to_string())
}

fn config_value(name: &str, environment: &str) -> Option<String> {
    std::env::var(environment)
        .ok()
        .or_else(|| user_config(name))
}

fn topbar_enabled() -> bool {
    config_value("topbar", "BULBA_TOPBAR")
        .map(|value| !matches!(value.as_str(), "0" | "off"))
        .unwrap_or(true)
}

fn theme_is_light() -> bool {
    if let Some(value) = config_value("theme", "BULBA_THEME") {
        match value.as_str() {
            "light" => return true,
            "dark" => return false,
            _ => {}
        }
    }
    if let Ok(v) = fs::read_to_string("/etc/bulba/theme") {
        return v.trim() == "light";
    }
    let hour = glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format("%H").ok())
        .and_then(|hour| hour.parse::<u32>().ok())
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

fn set_volume(volume: u32) {
    let percent = format!("{volume}%");
    let changed = Command::new("wpctl")
        .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &percent])
        .status()
        .is_ok_and(|status| status.success());
    if !changed {
        let _ = Command::new("pactl")
            .args(["set-sink-volume", "@DEFAULT_SINK@", &percent])
            .status();
    }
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
    t.add_css_class("title-2");
    t.set_halign(gtk::Align::Start);
    h.append(&t);
    h
}

fn build_control_center() -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    panel.add_css_class("control-center");
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::Start);
    panel.set_hexpand(false);
    panel.set_margin_top(56);
    panel.set_visible(false);

    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 2);
    sidebar.add_css_class("cc-sidebar");
    let stack = gtk::Stack::new();
    stack.set_hexpand(false);
    stack.set_vexpand(true);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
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
    let tabs: Rc<RefCell<Vec<gtk::ToggleButton>>> = Rc::new(RefCell::new(Vec::new()));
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
        l.add_css_class("caption");
        box_.append(&l);
        b.set_child(Some(&box_));
        let stack_for_tab = stack.clone();
        let tabs_for_click = tabs.clone();
        b.connect_clicked(move |button| {
            button.set_active(true);
            for tab in tabs_for_click.borrow().iter() {
                if tab != button {
                    tab.set_active(false);
                }
            }
            stack_for_tab.set_visible_child_name(name);
        });
        tabs.borrow_mut().push(b.clone());
        sidebar.append(&b);
    }
    if let Some(first) = tabs.borrow().first() {
        first.set_active(true);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.add_css_class("cc-content");
    content.set_hexpand(false);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let logo_label = gtk::Label::new(Some("BulbaOS"));
    logo_label.add_css_class("cc-brand");
    logo_label.add_css_class("title-3");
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
        if let Ok(pid) = pid.trim().parse::<u32>() {
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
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
    let name = gtk::Label::new(Some(&user));
    name.add_css_class("title-3");
    name.set_halign(gtk::Align::Start);
    card.append(&name);
    let hostline = gtk::Label::new(Some(&format!("{user}@{host} · BulbaOS 0.1")));
    hostline.add_css_class("caption");
    hostline.add_css_class("dim-label");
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
        l.add_css_class("caption");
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
            _ => {}
        }
        quick.attach(&b, (i % 2) as i32, (i / 2) as i32, 1, 1);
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
        set_volume(scale.value().round() as u32);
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
    l.add_css_class("caption");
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
        "Four workspaces: Super+1–4 or click a workspace card",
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
    b.add_css_class("suggested-action");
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

    fn is_visible(&self) -> bool {
        self.slot
            .borrow()
            .as_ref()
            .is_some_and(|widget| widget.is_visible())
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

#[derive(Clone, Copy)]
enum Panel {
    Overview,
    Control,
    Calendar,
    Spotlight,
}

#[derive(Clone)]
struct Panels {
    overview: Lazy,
    control: Lazy,
    calendar: Lazy,
    spotlight: Lazy,
}

impl Panels {
    fn lazy(&self, panel: Panel) -> &Lazy {
        match panel {
            Panel::Overview => &self.overview,
            Panel::Control => &self.control,
            Panel::Calendar => &self.calendar,
            Panel::Spotlight => &self.spotlight,
        }
    }

    fn toggle(&self, panel: Panel) {
        let show = !self.lazy(panel).is_visible();
        self.hide_all();
        if show {
            self.lazy(panel).show();
        }
    }

    fn show(&self, panel: Panel) {
        self.hide_all();
        self.lazy(panel).show();
    }

    fn hide_all(&self) {
        self.overview.hide();
        self.control.hide();
        self.calendar.hide();
        self.spotlight.hide();
    }
}

fn build_topbar(
    clock: &gtk::Label,
    panels: &Panels,
    active: &Rc<Cell<usize>>,
    dots: &Rc<RefCell<Vec<gtk::Button>>>,
) -> gtk::CenterBox {
    let bar = gtk::CenterBox::new();
    bar.add_css_class("topbar");

    let logo = gtk::Button::new();
    logo.add_css_class("logo-button");
    logo.set_tooltip_text(Some("Overview"));
    logo.set_child(Some(&symbolic_icon("view-grid-symbolic", 24)));
    let panels_for_click = panels.clone();
    logo.connect_clicked(move |_| panels_for_click.toggle(Panel::Overview));
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    left.append(&logo);
    let workspace_dots = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for index in 0..4 {
        let dot = gtk::Button::new();
        dot.add_css_class("ws-dot");
        let pill = gtk::Box::new(gtk::Orientation::Vertical, 0);
        pill.add_css_class("ws-pill");
        dot.set_child(Some(&pill));
        dot.set_tooltip_text(Some(&format!("Workspace {}", index + 1)));
        if index == active.get() {
            dot.add_css_class("active");
        }
        let active = active.clone();
        let dots = dots.clone();
        dots.borrow_mut().push(dot.clone());
        dot.connect_clicked(move |_| switch_workspace(index, &active, &dots));
        workspace_dots.append(&dot);
    }
    left.append(&workspace_dots);

    clock.add_css_class("heading");
    let clock_button = gtk::Button::new();
    clock_button.add_css_class("clock-button");
    clock_button.set_child(Some(clock));
    let panels_for_clock = panels.clone();
    clock_button.connect_clicked(move |_| panels_for_clock.toggle(Panel::Calendar));
    let center = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    center.set_halign(gtk::Align::Center);
    center.append(&clock_button);

    let right = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    right.set_halign(gtk::Align::End);
    let bulba = gtk::Button::new();
    bulba.add_css_class("bulba-button");
    bulba.set_tooltip_text(Some("Control Center"));
    bulba.set_child(Some(&symbolic_icon("preferences-system-symbolic", 24)));
    let panels_for_bulba = panels.clone();
    bulba.connect_clicked(move |_| panels_for_bulba.toggle(Panel::Control));
    right.append(&bulba);
    right.append(&build_volume());

    bar.set_start_widget(Some(&left));
    bar.set_center_widget(Some(&center));
    bar.set_end_widget(Some(&right));
    bar
}

fn symbolic_icon(name: &str, size: i32) -> gtk::Image {
    let img = gtk::Image::from_icon_name(name);
    img.set_pixel_size(size);
    img
}

#[derive(Debug, PartialEq, Eq)]
enum IconChoice {
    File(String),
    Themed(String),
    Symbolic,
}

fn icon_choice<F, H>(
    abs_path: Option<&str>,
    themed: Option<&str>,
    file_ok: F,
    has_icon: H,
) -> IconChoice
where
    F: Fn(&str) -> bool,
    H: Fn(&str) -> bool,
{
    if let Some(path) = abs_path {
        if file_ok(path) {
            return IconChoice::File(path.to_string());
        }
    }
    if let Some(name) = themed {
        if has_icon(name) {
            return IconChoice::Themed(name.to_string());
        }
    }
    IconChoice::Symbolic
}

fn app_icon(app: &AppEntry, size: i32) -> gtk::Image {
    let (abs_path, themed) = match app.icon.as_deref() {
        Some(icon) if icon.starts_with('/') => (Some(icon), None),
        Some(icon) => (None, Some(icon)),
        None => (None, None),
    };
    let img = match icon_choice(
        abs_path,
        themed,
        |p| {
            let path = Path::new(p);
            path.is_file() && gdk::Texture::from_filename(path).is_ok()
        },
        |name| {
            gdk::Display::default()
                .is_some_and(|display| gtk::IconTheme::for_display(&display).has_icon(name))
        },
    ) {
        IconChoice::File(path) => gtk::Image::from_file(path),
        IconChoice::Themed(name) => gtk::Image::from_icon_name(&name),
        IconChoice::Symbolic => {
            return symbolic_icon("application-x-executable-symbolic", size);
        }
    };
    img.set_pixel_size(size);
    img
}

fn dock_mode() -> String {
    match config_value("dock", "BULBA_DOCK").as_deref() {
        Some("always") => "always",
        Some("auto") => "auto",
        _ => "overview",
    }
    .into()
}

fn build_dock(panels: &Panels) -> gtk::Box {
    let dock = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    dock.add_css_class("dock");
    dock.set_halign(gtk::Align::Center);
    let apps = [
        ("Terminal", "foot", "utilities-terminal-symbolic"),
        (
            "Files",
            "foot -e sh -c 'ls -la; exec sh'",
            "folder-symbolic",
        ),
        ("Settings", "bulba-settings", "preferences-system-symbolic"),
        ("Spotlight", "", "system-search-symbolic"),
    ];
    for (tooltip, command, icon) in apps {
        let button = gtk::Button::new();
        button.add_css_class("dock-icon");
        button.set_tooltip_text(Some(tooltip));
        button.set_child(Some(&symbolic_icon(icon, 24)));
        let panels = panels.clone();
        button.connect_clicked(move |_| {
            if command.is_empty() {
                panels.toggle(Panel::Spotlight);
            } else {
                run_command(command);
            }
        });
        dock.append(&button);
    }
    dock
}

fn build_spotlight(
    apps: Rc<Vec<AppEntry>>,
    entry_slot: &Rc<RefCell<Option<gtk::SearchEntry>>>,
) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    panel.add_css_class("spotlight");
    panel.set_halign(gtk::Align::Center);
    panel.set_valign(gtk::Align::Start);
    panel.set_margin_top(56);
    panel.set_visible(false);

    let entry = gtk::SearchEntry::new();
    entry.set_placeholder_text(Some("Spotlight — search applications"));
    entry.set_hexpand(true);
    panel.append(&entry);
    *entry_slot.borrow_mut() = Some(entry.clone());

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    panel.append(&list);

    let hint = gtk::Label::new(Some("Type to search · Enter to launch · Esc to close"));
    hint.add_css_class("caption");
    hint.add_css_class("dim-label");
    hint.set_halign(gtk::Align::Start);
    panel.append(&hint);

    let apps_for_search = apps.clone();
    let list_for_search = list.clone();
    let list_for_activate = list.clone();
    let panel_for_key = panel.clone();
    entry.connect_search_changed(move |entry| {
        while let Some(row) = list_for_search.first_child() {
            list_for_search.remove(&row);
        }
        let query = entry.text().to_string().to_lowercase();
        if query.is_empty() {
            return;
        }
        let mut shown = 0;
        let mut first: Option<gtk::ListBoxRow> = None;
        for app in apps_for_search.iter() {
            if shown >= 8 {
                break;
            }
            if app.name.to_lowercase().contains(&query) {
                let row = gtk::ListBoxRow::new();
                row.add_css_class("result");
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                line.append(&app_icon(app, 16));
                let label = gtk::Label::new(Some(&app.name));
                label.set_halign(gtk::Align::Start);
                line.append(&label);
                row.set_child(Some(&line));
                let exec = app.exec.clone();
                row.connect_activate(move |_| launch_exec(&exec));
                if first.is_none() {
                    first = Some(row.clone());
                }
                list_for_search.append(&row);
                shown += 1;
            }
        }
        if let Some(row) = first {
            list_for_search.select_row(Some(&row));
        }
    });
    entry.connect_activate(move |_| {
        let row = list_for_activate
            .selected_row()
            .or_else(|| list_for_activate.row_at_index(0));
        if let Some(row) = row {
            row.activate();
            panel_for_key.set_visible(false);
        }
    });
    panel
}

fn build_overview(
    apps: Rc<Vec<AppEntry>>,
    active: &Rc<Cell<usize>>,
    dots: &Rc<RefCell<Vec<gtk::Button>>>,
) -> gtk::Box {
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
    let selected: Rc<Cell<usize>> = Rc::new(Cell::new(active.get()));

    fn make_workspace(
        row: &gtk::Box,
        cards: &Rc<RefCell<Vec<gtk::Box>>>,
        selected: &Rc<Cell<usize>>,
        apps: &Rc<Vec<AppEntry>>,
        active: &Rc<Cell<usize>>,
        dots: &Rc<RefCell<Vec<gtk::Button>>>,
        index: usize,
    ) -> gtk::Box {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("ws-card");
        let title = gtk::Label::new(Some(&format!("Workspace {}", index + 1)));
        title.add_css_class("ws-title");
        title.add_css_class("heading");
        title.set_halign(gtk::Align::Start);
        card.append(&title);
        if index == active.get() {
            card.add_css_class("selected");
        }

        let click = gtk::GestureClick::new();
        let cards_for_click = cards.clone();
        let selected_for_click = selected.clone();
        let active_for_click = active.clone();
        let dots_for_click = dots.clone();
        let card_for_click = card.clone();
        click.connect_pressed(move |_, _, _, _| {
            let Some(index) = cards_for_click
                .borrow()
                .iter()
                .position(|candidate| candidate == &card_for_click)
            else {
                return;
            };
            selected_for_click.set(index);
            for (card_index, candidate) in cards_for_click.borrow().iter().enumerate() {
                if card_index == index {
                    candidate.add_css_class("selected");
                } else {
                    candidate.remove_css_class("selected");
                }
            }
            switch_workspace(index, &active_for_click, &dots_for_click);
        });
        card.add_controller(click);

        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
        let active_for_drop = active.clone();
        let dots_for_drop = dots.clone();
        let apps_for_drop = apps.clone();
        drop.connect_drop(move |_, value, _, _| {
            let Ok(name) = value.get::<String>() else {
                return false;
            };
            let Some(app) = apps_for_drop.iter().find(|app| app.name == name) else {
                return false;
            };
            switch_workspace(index, &active_for_drop, &dots_for_drop);
            launch_in_workspace(&app.exec, index);
            true
        });
        card.add_controller(drop);

        row.append(&card);
        cards.borrow_mut().push(card.clone());
        card
    }

    for index in 0..4 {
        make_workspace(&row, &cards, &selected, &apps, active, dots, index);
    }

    let app_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    app_row.add_css_class("pinned-row");
    app_row.set_halign(gtk::Align::Center);
    for app in apps.iter().take(10) {
        let button = gtk::Button::new();
        button.add_css_class("dock-icon");
        button.set_tooltip_text(Some(&format!("{} — drag to a workspace", app.name)));
        button.set_child(Some(&app_icon(app, 24)));

        let drag = gtk::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        let app_name = app.name.clone();
        drag.connect_prepare(move |_, _, _| {
            Some(gdk::ContentProvider::for_value(&app_name.to_value()))
        });
        button.add_controller(drag);

        let selected = selected.clone();
        let active = active.clone();
        let dots = dots.clone();
        let app_exec = app.exec.clone();
        button.connect_clicked(move |_| {
            let index = selected.get();
            switch_workspace(index, &active, &dots);
            launch_in_workspace(&app_exec, index);
        });
        app_row.append(&button);
    }
    panel.append(&app_row);

    let hint = gtk::Label::new(Some(
        "Click a workspace to switch · drag an app onto a workspace to launch it there",
    ));
    hint.add_css_class("caption");
    hint.add_css_class("dim-label");
    hint.set_halign(gtk::Align::Center);
    panel.append(&hint);
    panel
}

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

fn valid_hex(value: &str) -> bool {
    value.len() == 6 && value.as_bytes().iter().all(|byte| byte.is_ascii_hexdigit())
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
    let valid = [
        &p.bg, &p.panel, &p.panel2, &p.border, &p.fg, &p.muted, &p.accent,
    ]
    .into_iter()
    .all(|value| valid_hex(value));
    (any && valid).then_some(p)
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

fn accent_fg_color(accent: &str) -> &'static str {
    let rgb = |start: usize| u8::from_str_radix(accent.get(start..start + 2)?, 16).ok();
    let (Some(r), Some(g), Some(b)) = (rgb(0), rgb(2), rgb(4)) else {
        return "000000";
    };
    let luminance = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
    if luminance > 165.0 {
        "000000"
    } else {
        "ffffff"
    }
}

fn apply_color_scheme(light: bool) {
    adw::StyleManager::default().set_color_scheme(if light {
        adw::ColorScheme::ForceLight
    } else {
        adw::ColorScheme::ForceDark
    });
}

// Palette contract (bulba-palette output, /etc/bulba/palette or
// ~/.config/bulba/palette): [dark]/[light] sections with 6-hex
// bg/panel/panel2/border/fg/muted/accent values. The values are
// injected once as @define-color overrides of the Adwaita named
// colors; SHELL_CSS itself contains no hex literals. Accent fg is
// derived from accent luminance so selected rows stay readable.
fn css_with_palette(light: bool) -> String {
    let p = load_palette(light);
    format!(
        "@define-color window_bg_color #{bg};\n\
         @define-color window_fg_color #{fg};\n\
         @define-color view_bg_color #{panel2};\n\
         @define-color view_fg_color #{fg};\n\
         @define-color card_bg_color #{panel};\n\
         @define-color card_fg_color #{fg};\n\
         @define-color headerbar_bg_color #{panel};\n\
         @define-color headerbar_fg_color #{fg};\n\
         @define-color sidebar_bg_color #{panel2};\n\
         @define-color sidebar_fg_color #{fg};\n\
         @define-color popover_bg_color #{panel};\n\
         @define-color popover_fg_color #{fg};\n\
         @define-color borders #{border};\n\
         @define-color accent_color #{accent};\n\
         @define-color accent_bg_color #{accent};\n\
         @define-color accent_fg_color #{accent_fg};\n\
         @define-color theme_selected_bg_color @accent_bg_color;\n\
         @define-color theme_selected_fg_color @accent_fg_color;\n\
         {SHELL_CSS}",
        bg = p.bg,
        fg = p.fg,
        panel = p.panel,
        panel2 = p.panel2,
        border = p.border,
        accent = p.accent,
        accent_fg = accent_fg_color(&p.accent),
    )
}

fn watch_config(
    window: &gtk::ApplicationWindow,
    provider: &gtk::CssProvider,
    topbar: &gtk::Revealer,
    dock: &gtk::Revealer,
    mode: &Rc<RefCell<String>>,
    overview: &Lazy,
) {
    let provider = provider.clone();
    let topbar = topbar.clone();
    let dock = dock.clone();
    let mode = mode.clone();
    let overview = overview.clone();
    let reload: Rc<dyn Fn()> = Rc::new(move || {
        let light = theme_is_light();
        apply_color_scheme(light);
        provider.load_from_data(&css_with_palette(light));
        topbar.set_reveal_child(topbar_enabled());
        let current = dock_mode();
        dock.set_reveal_child(current == "always" || overview.is_visible());
        *mode.borrow_mut() = current;
    });

    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let directory = PathBuf::from(home).join(".config/bulba");
    if fs::create_dir_all(&directory).is_err() {
        return;
    }
    let Ok(monitor) = gtk::gio::File::for_path(&directory).monitor_directory(
        gtk::gio::FileMonitorFlags::NONE,
        None::<&gtk::gio::Cancellable>,
    ) else {
        return;
    };
    monitor.set_rate_limit(100);
    monitor.connect_changed(move |_, _, _, _| (reload)());
    window.connect_destroy(move |_| {
        monitor.cancel();
    });
}

fn main() -> glib::ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--worker")) {
        return run_shell();
    }

    loop {
        let status = Command::new(
            std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("bulba-shell")),
        )
        .arg("--worker")
        .status();
        match status {
            Ok(status) if status.success() => return glib::ExitCode::SUCCESS,
            Ok(_) => std::thread::sleep(Duration::from_secs(1)),
            Err(_) => return glib::ExitCode::FAILURE,
        }
    }
}

fn run_shell() -> glib::ExitCode {
    adw::init().expect("libadwaita init");
    let app = gtk::Application::builder()
        .application_id("org.bulbaos.Shell")
        .build();

    let overview_demo = std::env::var_os("BULBA_OVERVIEW").is_some();
    app.connect_activate(move |app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }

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
        apply_color_scheme(light);
        let provider = gtk::CssProvider::new();
        provider.load_from_data(&css_with_palette(light));
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().expect("display"),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let root = gtk::Overlay::new();
        root.add_css_class("root");
        let apps = Rc::new(read_apps());
        let active = Rc::new(Cell::new(0usize));
        let dots = Rc::new(RefCell::new(Vec::new()));

        let overview_lazy = Lazy::new(&root, {
            let apps = apps.clone();
            let active = active.clone();
            let dots = dots.clone();
            move || build_overview(apps.clone(), &active, &dots)
        });
        let control = Lazy::new(&root, build_control_center);
        let calendar = Lazy::new(&root, build_calendar);
        let spotlight_entry: Rc<RefCell<Option<gtk::SearchEntry>>> = Rc::new(RefCell::new(None));
        let spotlight = Lazy::new(&root, {
            let apps = apps.clone();
            let entry_slot = spotlight_entry.clone();
            move || build_spotlight(apps.clone(), &entry_slot)
        })
        .on_show({
            let entry_slot = spotlight_entry.clone();
            move |open| {
                if open {
                    if let Some(entry) = entry_slot.borrow().as_ref() {
                        entry.grab_focus();
                    }
                }
            }
        });

        let dock_revealer = gtk::Revealer::new();
        dock_revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        dock_revealer.set_transition_duration(180);
        let mode = Rc::new(RefCell::new(dock_mode()));
        dock_revealer.set_reveal_child(*mode.borrow() == "always");
        let dock_for_visibility = dock_revealer.clone();
        let mode_for_visibility = mode.clone();
        let overview = overview_lazy.on_show(move |open| {
            dock_for_visibility.set_reveal_child(open || *mode_for_visibility.borrow() == "always");
        });
        let panels = Panels {
            overview,
            control,
            calendar,
            spotlight,
        };

        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let topbar_revealer = gtk::Revealer::new();
        topbar_revealer.set_reveal_child(topbar_enabled());
        let clock = gtk::Label::new(Some("--:--"));
        topbar_revealer.set_child(Some(&build_topbar(&clock, &panels, &active, &dots)));
        layout.append(&topbar_revealer);
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        layout.append(&spacer);
        dock_revealer.set_child(Some(&build_dock(&panels)));
        layout.append(&dock_revealer);
        root.set_child(Some(&layout));

        let dock_for_motion = dock_revealer.clone();
        let mode_for_motion = mode.clone();
        let panels_for_motion = panels.clone();
        let root_for_motion = root.clone();
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(move |_, _, y| {
            if *mode_for_motion.borrow() != "auto" {
                return;
            }
            let height = root_for_motion.height().max(1) as f64;
            dock_for_motion
                .set_reveal_child(y > height - 90.0 || panels_for_motion.overview.is_visible());
        });
        root.add_controller(motion);

        let panels_for_key = panels.clone();
        let active_for_key = active.clone();
        let dots_for_key = dots.clone();
        let key = gtk::EventControllerKey::new();
        key.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window_for_key = window.clone();
        key.connect_key_pressed(move |_, keyval, _, modifiers| {
            if keyval == gdk::Key::space && modifiers.contains(gdk::ModifierType::SUPER_MASK) {
                panels_for_key.toggle(Panel::Spotlight);
                return glib::Propagation::Stop;
            }
            if keyval == gdk::Key::F1
                || (keyval == gdk::Key::Tab && modifiers.contains(gdk::ModifierType::SUPER_MASK))
            {
                panels_for_key.toggle(Panel::Overview);
                return glib::Propagation::Stop;
            }
            if (keyval == gdk::Key::Left || keyval == gdk::Key::Right)
                && modifiers.contains(gdk::ModifierType::SUPER_MASK)
            {
                let offset = if keyval == gdk::Key::Right { 1 } else { 3 };
                let index = (active_for_key.get() + offset) % 4;
                switch_workspace(index, &active_for_key, &dots_for_key);
                panels_for_key.show(Panel::Overview);
                return glib::Propagation::Stop;
            }
            if keyval == gdk::Key::Escape {
                panels_for_key.hide_all();
                return glib::Propagation::Stop;
            }
            if keyval == gdk::Key::q && modifiers.contains(gdk::ModifierType::SUPER_MASK) {
                window_for_key.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key);

        let panels_for_swipe = panels.clone();
        let active_for_swipe = active.clone();
        let dots_for_swipe = dots.clone();
        let gesture = gtk::GestureSwipe::new();
        gesture.connect_swipe(move |_, velocity_x, _| {
            if velocity_x.abs() > 150.0 {
                let offset = if velocity_x > 0.0 { 3 } else { 1 };
                let index = (active_for_swipe.get() + offset) % 4;
                switch_workspace(index, &active_for_swipe, &dots_for_swipe);
                panels_for_swipe.show(Panel::Overview);
            }
        });
        root.add_controller(gesture);

        let clock_for_tick = clock.clone();
        let update_clock: Rc<dyn Fn()> = Rc::new(move || {
            if let Ok(now) = glib::DateTime::now_local() {
                if let Ok(formatted) = now.format("%H:%M") {
                    clock_for_tick.set_label(&formatted);
                }
            }
        });
        (update_clock)();
        glib::timeout_add_seconds_local(1, move || {
            (update_clock)();
            glib::ControlFlow::Continue
        });

        let active_for_workspace_tick = active.clone();
        let dots_for_workspace_tick = dots.clone();
        glib::timeout_add_seconds_local(1, move || {
            if let Some(response) = comp_command("workspace") {
                if let Some((index, _)) = parse_workspace_status(&response) {
                    update_workspace_ui(
                        &active_for_workspace_tick,
                        &dots_for_workspace_tick,
                        index,
                    );
                }
            }
            glib::ControlFlow::Continue
        });

        watch_config(
            &window,
            &provider,
            &topbar_revealer,
            &dock_revealer,
            &mode,
            &panels.overview,
        );
        if overview_demo {
            panels.show(Panel::Overview);
        }
        if std::env::var_os("BULBA_CONTROL_CENTER").is_some() {
            panels.show(Panel::Control);
        }

        window.set_child(Some(&root));
        window.present();
    });

    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_parser_ignores_action_sections() {
        let entry = parse_app(
            "[Desktop Entry]\nType=Application\nName=Files\nExec=foot %U\n\
             [Desktop Action New]\nName=Wrong\nExec=wrong\nHidden=true\n",
        );
        let entry = entry.unwrap();
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.exec, "foot %U");
        assert_eq!(entry.icon, None);
        let icon_entry =
            parse_app("[Desktop Entry]\nName=Files\nExec=foot\nIcon=folder-symbolic\n").unwrap();
        assert_eq!(icon_entry.icon.as_deref(), Some("folder-symbolic"));
        assert!(
            parse_app("[Desktop Entry]\nType=Application\nHidden=true\nName=X\nExec=x\n").is_none()
        );
    }

    #[test]
    fn exec_arguments_preserve_quoting_and_drop_field_codes() {
        let arguments = exec_arguments("foot --title \"Two Words\" %U").unwrap();
        let arguments: Vec<_> = arguments
            .iter()
            .map(|argument| argument.to_string_lossy())
            .collect();
        assert_eq!(arguments, ["foot", "--title", "Two Words"]);
        let percent = exec_arguments("foot %%").unwrap();
        assert_eq!(percent[1], "%");
    }

    #[test]
    fn workspace_status_is_validated() {
        assert_eq!(parse_workspace_status("workspace 2 4\n"), Some((1, 4)));
        assert_eq!(parse_workspace_status("workspace 0 4\n"), None);
        assert_eq!(parse_workspace_status("workspace 5 4\n"), None);
        assert_eq!(parse_workspace_status("workspace 1 4 extra\n"), None);
        assert_eq!(parse_workspace_status("error\n"), None);
    }

    #[test]
    fn palette_css_defines_named_colors_without_raw_sizes() {
        let css = css_with_palette(false);
        assert!(css.contains("@define-color accent_bg_color #ffa62b"));
        assert!(css.contains("@define-color window_bg_color"));
        assert!(css.contains("@card_bg_color"));
        assert!(!css.contains("font-size"));
        assert!(!css.contains("letter-spacing"));
        assert!(!css.contains("rgba("));
        assert_eq!(css.matches("font-size").count(), 0);
    }

    #[test]
    fn accent_fg_follows_luminance() {
        assert_eq!(accent_fg_color("ffa62b"), "000000");
        assert_eq!(accent_fg_color("000000"), "ffffff");
        assert_eq!(accent_fg_color("not-hex"), "000000");
    }

    #[test]
    fn invalid_palette_values_are_rejected() {
        assert!(parse_palette("[dark]\naccent=red\n", "dark").is_none());
        assert!(parse_palette("[dark]\naccent=ffa62b\n", "dark").is_some());
    }

    #[test]
    fn icon_choice_fallback_chain() {
        // Absent Icon= → symbolic.
        assert_eq!(
            icon_choice(None, None, |_| true, |_| true),
            IconChoice::Symbolic
        );
        // Absolute path passing the probe → file wins over themed.
        assert_eq!(
            icon_choice(
                Some("/usr/share/pixmaps/foot.png"),
                Some("foot"),
                |_| true,
                |_| true
            ),
            IconChoice::File("/usr/share/pixmaps/foot.png".into())
        );
        // Absolute path missing → themed.
        assert_eq!(
            icon_choice(Some("/missing.png"), Some("foot"), |_| false, |_| true),
            IconChoice::Themed("foot".into())
        );
        // Absolute path corrupt (probe fail) → themed.
        assert_eq!(
            icon_choice(Some("/corrupt.png"), Some("foot"), |_| false, |_| true),
            IconChoice::Themed("foot".into())
        );
        // Absolute path missing + themed unknown → symbolic.
        assert_eq!(
            icon_choice(Some("/missing.png"), Some("nope"), |_| false, |_| false),
            IconChoice::Symbolic
        );
        // Themed unknown → symbolic.
        assert_eq!(
            icon_choice(None, Some("nope"), |_| false, |_| false),
            IconChoice::Symbolic
        );
        // Themed known → themed.
        assert_eq!(
            icon_choice(None, Some("foot"), |_| false, |_| true),
            IconChoice::Themed("foot".into())
        );
    }
}
