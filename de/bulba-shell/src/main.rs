use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use glib::prelude::ToValue;
use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4 as gtk;
use gtk4_layer_shell_sys as layer_shell;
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
.overview { background: @window_bg_color; color: @window_fg_color; padding: 24px; }
.ws-card { background: @card_bg_color; color: @card_fg_color; border: 1px solid @borders; border-radius: 14px; padding: 12px; min-width: 280px; min-height: 160px; }
.ws-card:hover { border-color: @accent_bg_color; }
.ws-card.selected { background: @view_bg_color; border-color: @accent_bg_color; }
.ws-title { color: @accent_color; }
.pinned-row { margin-top: 18px; padding: 10px; background: @card_bg_color; color: @card_fg_color; border: 1px solid @borders; border-radius: 14px; }
"#;

#[derive(Clone, Debug, PartialEq, Eq)]
struct AppEntry {
    /// Desktop file id (file name), stable across reloads.
    id: String,
    name: String,
    generic_name: Option<String>,
    keywords: Vec<String>,
    exec: String,
    icon: Option<String>,
}

fn split_semicolon_list(value: &str) -> Vec<String> {
    value
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse_app(text: &str) -> Option<AppEntry> {
    let mut in_entry = false;
    let mut name = None;
    let mut generic_name = None;
    let mut keywords = Vec::new();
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
        } else if let Some(value) = line.strip_prefix("GenericName=") {
            if !value.is_empty() {
                generic_name.get_or_insert_with(|| value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("Keywords=") {
            keywords = split_semicolon_list(value);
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
        id: String::new(),
        name: name?,
        generic_name,
        keywords,
        exec: exec?,
        icon,
    })
}

/// Application directories in XDG precedence order: the user's data home
/// first, then each data dir. A desktop file id in an earlier directory masks
/// the same id later, as the desktop entry spec requires.
fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match std::env::var_os("XDG_DATA_HOME").filter(|home| !home.is_empty()) {
        Some(home) => dirs.push(PathBuf::from(home).join("applications")),
        None => {
            if let Some(home) = std::env::var_os("HOME") {
                dirs.push(PathBuf::from(home).join(".local/share/applications"));
            }
        }
    }
    let data_dirs =
        std::env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(
        std::env::split_paths(&data_dirs)
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.join("applications")),
    );
    dirs
}

fn read_apps_from(dirs: &[PathBuf]) -> Vec<AppEntry> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let id = id.to_string();
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(mut app) = parse_app(&text) {
                app.id = id;
                apps.push(app);
            }
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|left, right| left.name == right.name && left.exec == right.exec);
    apps
}

/// Read the full application list. The shell keeps this list in a shared
/// model and re-reads it when an applications directory changes.
fn read_apps() -> Vec<AppEntry> {
    read_apps_from(&application_dirs())
}

/// The tooltip title for an app: its name plus GenericName when the desktop
/// entry has one ("Files (file manager)").
fn app_tooltip(app: &AppEntry) -> String {
    match app.generic_name.as_deref() {
        Some(generic) => format!("{} ({generic})", app.name),
        None => app.name.clone(),
    }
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

/// The single application launcher for the session (Super+Space and the
/// magnifier buttons all go through it).
fn spawn_launcher() {
    let _ = Command::new("bulba-launcher").spawn();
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

/// Shared workspace state: the active index plus every widget that mirrors
/// it (topbar dots and overview cards). One `apply` keeps all mirrors in sync,
/// so a workspace change can never leave a stale card behind.
#[derive(Clone)]
struct WorkspaceUi {
    active: Rc<Cell<usize>>,
    dots: Rc<RefCell<Vec<gtk::Button>>>,
    cards: Rc<RefCell<Vec<gtk::Box>>>,
}

impl WorkspaceUi {
    fn new() -> Self {
        Self {
            active: Rc::new(Cell::new(0)),
            dots: Rc::new(RefCell::new(Vec::new())),
            cards: Rc::new(RefCell::new(Vec::new())),
        }
    }

    fn active(&self) -> usize {
        self.active.get()
    }

    fn apply(&self, active: usize) {
        self.active.set(active);
        for (index, dot) in self.dots.borrow().iter().enumerate() {
            if index == active {
                dot.add_css_class("active");
            } else {
                dot.remove_css_class("active");
            }
        }
        for (index, card) in self.cards.borrow().iter().enumerate() {
            if index == active {
                card.add_css_class("selected");
            } else {
                card.remove_css_class("selected");
            }
        }
    }

    /// Re-read the compositor's workspace status and redraw every mirror.
    fn sync(&self) {
        if let Some(response) = comp_command("workspace") {
            if let Some((active, _)) = parse_workspace_status(&response) {
                self.apply(active);
            }
        }
    }

    fn switch(&self, index: usize) {
        if let Some(response) = comp_command(&format!("workspace {}", index + 1)) {
            if let Some((active, _)) = parse_workspace_status(&response) {
                self.apply(active);
            }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatteryState {
    Charging,
    PluggedIn,
    Discharging,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Battery {
    percent: u32,
    state: BatteryState,
}

fn battery_state_from_status(status: &str) -> BatteryState {
    match status.trim() {
        "Charging" => BatteryState::Charging,
        "Full" | "Not charging" => BatteryState::PluggedIn,
        _ => BatteryState::Discharging,
    }
}

fn battery_from(percent: u32, status: &str) -> Battery {
    Battery {
        percent: percent.min(100),
        state: battery_state_from_status(status),
    }
}

/// Percentage from a `capacity` file, falling back to energy/charge now over
/// full for drivers that do not expose one.
fn battery_percent(capacity: Option<&str>, now: Option<&str>, full: Option<&str>) -> Option<u32> {
    if let Some(capacity) = capacity {
        if let Ok(percent) = capacity.trim().parse::<u32>() {
            return Some(percent.min(100));
        }
    }
    let now: f64 = now?.trim().parse().ok()?;
    let full: f64 = full?.trim().parse().ok()?;
    (full > 0.0).then(|| ((now / full) * 100.0).round().clamp(0.0, 100.0) as u32)
}

fn battery_icon(percent: u32, state: BatteryState) -> String {
    let level = (percent.min(100) / 10) * 10;
    match state {
        BatteryState::Charging => format!("battery-level-{level}-charging-symbolic"),
        BatteryState::PluggedIn if level == 100 => "battery-level-100-charged-symbolic".to_string(),
        BatteryState::PluggedIn => format!("battery-level-{level}-plugged-in-symbolic"),
        BatteryState::Discharging => format!("battery-level-{level}-symbolic"),
    }
}

fn battery_tooltip(battery: Battery) -> String {
    let state = match battery.state {
        BatteryState::Charging => "charging",
        BatteryState::PluggedIn => "plugged in",
        BatteryState::Discharging => "on battery",
    };
    format!("{}% · {state}", battery.percent)
}

/// The sysfs root, overridable so a demo or test can point at a fixture.
fn power_supply_root() -> PathBuf {
    std::env::var_os("BULBA_POWER_SUPPLY")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/sys/class/power_supply"))
}

fn battery_from_dir(dir: &Path) -> Option<Battery> {
    let read = |name: &str| fs::read_to_string(dir.join(name)).ok();
    let capacity = read("capacity");
    let now = read("energy_now").or_else(|| read("charge_now"));
    let full = read("energy_full").or_else(|| read("charge_full"));
    let percent = battery_percent(capacity.as_deref(), now.as_deref(), full.as_deref())?;
    let status = read("status").unwrap_or_default();
    Some(battery_from(percent, &status))
}

fn battery_state() -> Option<Battery> {
    // First readable battery wins: one unreadable BAT* entry is skipped, not
    // fatal, so it cannot hide a working second battery.
    fs::read_dir(power_supply_root())
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("BAT"))
        .find_map(|entry| battery_from_dir(&entry.path()))
}

fn build_battery() -> Option<gtk::Button> {
    battery_state()?;
    let button = gtk::Button::new();
    button.add_css_class("battery-button");
    let refresh: Rc<dyn Fn()> = Rc::new({
        let button = button.clone();
        move || {
            let battery = battery_state();
            button.set_child(
                battery
                    .map(|b| symbolic_icon(&battery_icon(b.percent, b.state), 16))
                    .as_ref(),
            );
            button.set_tooltip_text(battery.map(battery_tooltip).as_deref());
            button.set_visible(battery.is_some());
        }
    });
    (refresh)();
    let refresh_for_tick = refresh.clone();
    glib::timeout_add_seconds_local(30, move || {
        (refresh_for_tick)();
        glib::ControlFlow::Continue
    });
    Some(button)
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
    // Weak: a strong panel here would make panel -> close -> closure -> panel
    // a GObject cycle that keeps the whole rebuilt tree alive.
    let panel_for_close = panel.downgrade();
    close.connect_clicked(move |_| {
        if let Some(panel) = panel_for_close.upgrade() {
            panel.set_visible(false);
        }
    });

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
        // Weak: the tabs vector owns this button, so a strong capture here
        // would be a button -> closure -> tabs -> button cycle.
        let stack_for_tab = stack.downgrade();
        let tabs_for_click = Rc::downgrade(&tabs);
        b.connect_clicked(move |button| {
            button.set_active(true);
            if let Some(tabs) = tabs_for_click.upgrade() {
                for tab in tabs.borrow().iter() {
                    if tab != button {
                        tab.set_active(false);
                    }
                }
            }
            if let Some(stack) = stack_for_tab.upgrade() {
                stack.set_visible_child_name(name);
            }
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

fn parse_bluetooth_powered(show: &str) -> bool {
    show.lines().any(|line| line.trim() == "Powered: yes")
}

/// Run work off the GTK thread and deliver its result back on the main
/// context, so a slow or hanging command can never freeze the shell.
fn background<T, F, G>(work: F, mut done: G)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    G: FnMut(T) + 'static,
{
    #[allow(deprecated)]
    let (sender, receiver) = glib::MainContext::channel(glib::Priority::DEFAULT);
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver.attach(None, move |value| {
        done(value);
        glib::ControlFlow::Break
    });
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
                // Query and power changes run off the GTK thread; the button
                // is only touched from the main-context callback. busy guards
                // against a programmatic set_active re-entering the handler
                // and against stacking power commands while one is running.
                let busy = Rc::new(Cell::new(false));
                let button = b.downgrade();
                let busy_for_show = busy.clone();
                background(
                    || Command::new("bluetoothctl").arg("show").output(),
                    move |output| {
                        let powered = output
                            .map(|output| {
                                parse_bluetooth_powered(&String::from_utf8_lossy(&output.stdout))
                            })
                            .unwrap_or(false);
                        if busy_for_show.get() {
                            return;
                        }
                        if let Some(button) = button.upgrade() {
                            busy_for_show.set(true);
                            button.set_active(powered);
                            busy_for_show.set(false);
                        }
                    },
                );
                b.connect_toggled(move |b| {
                    if busy.replace(true) {
                        return;
                    }
                    let arg = if b.is_active() { "on" } else { "off" };
                    let busy = busy.clone();
                    background(
                        move || Command::new("bluetoothctl").args(["power", arg]).status(),
                        move |_| busy.set(false),
                    );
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
        "Launcher: Super+Space",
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
    rebuild_on_show: bool,
}

impl Lazy {
    fn new(root: &gtk::Overlay, build: impl Fn() -> gtk::Box + 'static) -> Self {
        Self {
            root: root.clone(),
            slot: Rc::new(RefCell::new(None)),
            build: Rc::new(build),
            on_show: Rc::new(|_| {}),
            rebuild_on_show: false,
        }
    }

    fn on_show(self, f: impl Fn(bool) + 'static) -> Self {
        Self {
            on_show: Rc::new(f),
            ..self
        }
    }

    /// Rebuild the cached widget on every show instead of reusing the first
    /// build. Panels that display live state (Control Center toggles, volume,
    /// battery) use this so a reopen never shows stale values.
    fn rebuild_on_show(self) -> Self {
        Self {
            rebuild_on_show: true,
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
        if self.rebuild_on_show {
            if let Some(widget) = self.slot.borrow_mut().take() {
                self.root.remove_overlay(&widget);
            }
        }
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
}

#[derive(Clone)]
struct Panels {
    overview: Lazy,
    control: Lazy,
    calendar: Lazy,
}

impl Panels {
    fn lazy(&self, panel: Panel) -> &Lazy {
        match panel {
            Panel::Overview => &self.overview,
            Panel::Control => &self.control,
            Panel::Calendar => &self.calendar,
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
    }
}

fn build_topbar(clock: &gtk::Label, panels: &Panels, workspaces: &WorkspaceUi) -> gtk::CenterBox {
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
        if index == workspaces.active() {
            dot.add_css_class("active");
        }
        let workspaces_for_click = workspaces.clone();
        workspaces.dots.borrow_mut().push(dot.clone());
        dot.connect_clicked(move |_| workspaces_for_click.switch(index));
        workspace_dots.append(&dot);
    }
    left.append(&workspace_dots);
    let search = gtk::Button::new();
    search.add_css_class("logo-button");
    search.set_tooltip_text(Some("Search applications (Super+Space)"));
    search.set_child(Some(&symbolic_icon("system-search-symbolic", 24)));
    search.connect_clicked(|_| spawn_launcher());
    left.append(&search);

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
    if let Some(battery) = build_battery() {
        right.append(&battery);
    }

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

/// Dock slots by role, matched against the desktop id, name, GenericName,
/// Keywords and Exec of real entries. A missing role is skipped rather than
/// filled with an unrelated command (no "Files" button that opens a shell).
const DOCK_ROLES: &[&[&str]] = &[
    &["terminal", "console", "foot", "kgx", "ptyxis"],
    &["files", "nautilus", "file manager", "thunar", "dolphin"],
    &["settings", "preferences", "bulba-settings"],
];

fn app_matches(app: &AppEntry, hints: &[&str]) -> bool {
    let haystack = format!(
        "{} {} {} {} {}",
        app.id.to_lowercase(),
        app.name.to_lowercase(),
        app.generic_name
            .as_deref()
            .unwrap_or_default()
            .to_lowercase(),
        app.keywords.join(" ").to_lowercase(),
        app.exec.to_lowercase(),
    );
    hints.iter().any(|hint| haystack.contains(hint))
}

fn dock_apps(apps: &[AppEntry]) -> Vec<AppEntry> {
    let mut chosen: Vec<AppEntry> = Vec::new();
    for hints in DOCK_ROLES {
        if let Some(app) = apps
            .iter()
            .find(|app| app_matches(app, hints) && !chosen.iter().any(|c| c.id == app.id))
        {
            chosen.push(app.clone());
        }
    }
    chosen
}

/// Y coordinate where the auto-hide dock starts revealing: the bottom
/// `dock_height + margin` strip of the real shell height.
fn dock_hot_zone(shell_height: i32, dock_height: i32, margin: i32) -> f64 {
    (shell_height - dock_height - margin).max(0) as f64
}

/// Exclusive zone reserved for the top bar: its measured height while the
/// bar is shown, 0 while it is hidden.
fn exclusive_zone_height(bar_visible: bool, bar_height: i32) -> i32 {
    if bar_visible {
        bar_height.max(0)
    } else {
        0
    }
}

/// Clamp input-region rectangles to the surface and drop empty ones: a
/// Wayland region must never name pixels outside the wl_surface.
fn clipped_rects(surface: (i32, i32), rects: &[(i32, i32, i32, i32)]) -> Vec<(i32, i32, i32, i32)> {
    let (surface_width, surface_height) = surface;
    let mut clipped = Vec::new();
    for &(x, y, width, height) in rects {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + width).min(surface_width);
        let y1 = (y + height).min(surface_height);
        if x1 > x0 && y1 > y0 {
            clipped.push((x0, y0, x1 - x0, y1 - y0));
        }
    }
    clipped
}

/// Input-region rectangles of the shell surface: the whole surface while a
/// panel is open (it owns every click), otherwise only the bar, the dock and
/// (when the dock auto-hides) its reveal hot zone. Everything else is desktop
/// and must pass clicks through to the windows below.
fn input_region_rects(
    surface: (i32, i32),
    panels_open: bool,
    bar: Option<(i32, i32, i32, i32)>,
    dock: Option<(i32, i32, i32, i32)>,
    auto_strip: Option<i32>,
) -> Vec<(i32, i32, i32, i32)> {
    let (width, height) = surface;
    let rects = if panels_open {
        vec![(0, 0, width, height)]
    } else {
        let mut rects = Vec::new();
        if let Some(bar) = bar {
            rects.push(bar);
        }
        if let Some(dock) = dock {
            rects.push(dock);
        }
        if let Some(strip) = auto_strip {
            rects.push((0, height - strip, width, strip));
        }
        rects
    };
    clipped_rects(surface, &rects)
}

/// Whether `rects` differs from the region last sent to the surface.
/// `None` means nothing was sent yet: the surface's default input region is
/// the whole surface, so the first (even empty) region must be installed.
fn input_region_changed(
    last: &Option<Vec<(i32, i32, i32, i32)>>,
    rects: &[(i32, i32, i32, i32)],
) -> bool {
    last.as_deref() != Some(rects)
}

fn fill_dock(dock: &gtk::Box, apps: &[AppEntry]) {
    while let Some(child) = dock.first_child() {
        dock.remove(&child);
    }
    for app in dock_apps(apps) {
        let button = gtk::Button::new();
        button.add_css_class("dock-icon");
        button.set_tooltip_text(Some(&app_tooltip(&app)));
        button.set_child(Some(&app_icon(&app, 24)));
        let exec = app.exec.clone();
        button.connect_clicked(move |_| launch_exec(&exec));
        dock.append(&button);
    }
    let launcher = gtk::Button::new();
    launcher.add_css_class("dock-icon");
    launcher.set_tooltip_text(Some("Application launcher"));
    launcher.set_child(Some(&symbolic_icon("system-search-symbolic", 24)));
    launcher.connect_clicked(|_| spawn_launcher());
    dock.append(&launcher);
}

fn build_dock(apps: &[AppEntry]) -> gtk::Box {
    let dock = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    dock.add_css_class("dock");
    dock.set_halign(gtk::Align::Center);
    fill_dock(&dock, apps);
    dock
}

fn build_overview(
    apps: &Rc<RefCell<Vec<AppEntry>>>,
    pinned: &Rc<RefCell<Option<gtk::Box>>>,
    workspaces: &WorkspaceUi,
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
    row.set_vexpand(true);
    strip.set_child(Some(&row));
    panel.append(&strip);

    // The compositor IPC exposes workspace index/count and switching only:
    // there is no window-list command, so a card cannot show real window
    // titles. It shows the workspace number and mirrors the active workspace
    // from the IPC reply instead of inventing contents.
    for index in 0..4 {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("ws-card");
        let title = gtk::Label::new(Some(&format!("Workspace {}", index + 1)));
        title.add_css_class("ws-title");
        title.add_css_class("heading");
        title.set_halign(gtk::Align::Start);
        card.append(&title);
        if index == workspaces.active() {
            card.add_css_class("selected");
        }

        let click = gtk::GestureClick::new();
        let workspaces_for_click = workspaces.clone();
        click.connect_pressed(move |_, _, _, _| workspaces_for_click.switch(index));
        card.add_controller(click);

        let drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
        let workspaces_for_drop = workspaces.clone();
        let apps_for_drop = apps.clone();
        drop.connect_drop(move |_, value, _, _| {
            let Ok(name) = value.get::<String>() else {
                return false;
            };
            let exec = {
                let apps = apps_for_drop.borrow();
                apps.iter()
                    .find(|app| app.name == name)
                    .map(|app| app.exec.clone())
            };
            let Some(exec) = exec else {
                return false;
            };
            workspaces_for_drop.switch(index);
            launch_in_workspace(&exec, index);
            true
        });
        card.add_controller(drop);

        row.append(&card);
        workspaces.cards.borrow_mut().push(card);
    }

    let app_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    app_row.add_css_class("pinned-row");
    app_row.set_halign(gtk::Align::Center);
    fill_pinned_row(&app_row, &apps.borrow(), workspaces);
    *pinned.borrow_mut() = Some(app_row.clone());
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

fn fill_pinned_row(row: &gtk::Box, apps: &[AppEntry], workspaces: &WorkspaceUi) {
    while let Some(child) = row.first_child() {
        row.remove(&child);
    }
    for app in apps.iter().take(10) {
        let button = gtk::Button::new();
        button.add_css_class("dock-icon");
        button.set_tooltip_text(Some(&format!("{} — drag to a workspace", app_tooltip(app))));
        button.set_child(Some(&app_icon(app, 24)));

        let drag = gtk::DragSource::new();
        drag.set_actions(gdk::DragAction::COPY);
        let app_name = app.name.clone();
        drag.connect_prepare(move |_, _, _| {
            Some(gdk::ContentProvider::for_value(&app_name.to_value()))
        });
        button.add_controller(drag);

        let workspaces = workspaces.clone();
        let app_exec = app.exec.clone();
        button.connect_clicked(move |_| {
            let index = workspaces.active();
            workspaces.switch(index);
            launch_in_workspace(&app_exec, index);
        });
        row.append(&button);
    }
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

fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

fn contrast_ratio(a: f64, b: f64) -> f64 {
    let (lighter, darker) = if a > b { (a, b) } else { (b, a) };
    (lighter + 0.05) / (darker + 0.05)
}

fn accent_fg_color(accent: &str) -> &'static str {
    let rgb = |start: usize| u8::from_str_radix(accent.get(start..start + 2)?, 16).ok();
    let (Some(r), Some(g), Some(b)) = (rgb(0), rgb(2), rgb(4)) else {
        return "000000";
    };
    let background = relative_luminance(r, g, b);
    // WCAG contrast: whichever of black/white reads better on the accent.
    if contrast_ratio(0.0, background) >= contrast_ratio(1.0, background) {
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
    exclusive: &Rc<dyn Fn()>,
    overview: &Lazy,
) {
    let provider = provider.clone();
    let topbar = topbar.clone();
    let dock = dock.clone();
    let mode = mode.clone();
    let exclusive = exclusive.clone();
    let overview = overview.clone();
    let reload: Rc<dyn Fn()> = Rc::new(move || {
        let light = theme_is_light();
        apply_color_scheme(light);
        provider.load_from_data(&css_with_palette(light));
        topbar.set_reveal_child(topbar_enabled());
        let current = dock_mode();
        dock.set_reveal_child(current == "always" || overview.is_visible());
        *mode.borrow_mut() = current;
        // A CSS reload can change the bar height; measure once the frame
        // settles instead of applying a stale startup height.
        let exclusive = exclusive.clone();
        glib::idle_add_local_once(move || (exclusive)());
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

fn strip_worker_arg(mut args: Vec<OsString>) -> Vec<OsString> {
    // main() only treats argv[1] as the worker-mode switch, so only that
    // occurrence is stripped; a later "--worker" is an ordinary argument.
    if args.get(1).map(|arg| arg.as_os_str()) == Some(std::ffi::OsStr::new("--worker")) {
        args.remove(1);
    }
    args
}

/// Monitor the window is on: its surface's monitor once realized, else the
/// display's first monitor (GDK 4 has no primary-monitor concept).
fn monitor_at_window(window: &gtk::ApplicationWindow) -> Option<gdk::Monitor> {
    // ApplicationWindow is both a Widget and a Root; only WidgetExt::display
    // is meant here.
    let display = gtk::prelude::WidgetExt::display(window);
    if window.is_realized() {
        return display.monitor_at_surface(&window.surface());
    }
    display
        .monitors()
        .item(0)
        .and_then(|item| item.downcast().ok())
}

fn run_shell() -> glib::ExitCode {
    adw::init().expect("libadwaita init");
    let app = gtk::Application::builder()
        .application_id("org.bulbaos.Shell")
        .build();
    // `--worker` selects this branch in main(); GApplication would reject it as
    // an unknown option, so it must not reach the argument parser.
    let args: Vec<String> = strip_worker_arg(std::env::args_os().collect())
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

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
        // On a compositor with wlr-layer-shell the window becomes a top bar
        // layer surface: anchored to the top edge (stretched left/right) and
        // reserving its height in the exclusive zone. Without the protocol
        // (X11, GNOME) it stays a fullscreen toplevel.
        let layer_supported = layer_shell::is_supported();
        if layer_supported {
            layer_shell::init_for_window(&window);
            layer_shell::set_namespace(&window, "bulba-shell");
            for edge in [
                layer_shell::Edge::Top,
                layer_shell::Edge::Left,
                layer_shell::Edge::Right,
            ] {
                layer_shell::set_anchor(&window, edge, true);
            }
            // The bar's shortcuts (Super+Space, Super+Tab, ...) are handled
            // inside this window, so it takes keyboard focus on demand;
            // None would drop them and Exclusive would steal focus from apps.
            layer_shell::set_keyboard_mode(&window, layer_shell::KeyboardMode::OnDemand);
            // Cover the whole output: the dock sits at the bottom of this
            // surface, so its rows and the auto-hide hot zone must use the
            // output height, not the 720px window default. Left/Right
            // anchors stretch the width, so only the height is requested.
            if let Some(monitor) = monitor_at_window(&window) {
                let geometry = monitor.geometry();
                window.set_default_size(geometry.width(), geometry.height());
                // set_default_size alone is ignored while every shell child is
                // hidden: the natural size is 0, so gtk4-layer-shell sends
                // set_size(...,200) and the surface never grows to the output.
                // A size request is a minimum, so the surface keeps the
                // output height even when the content is empty.
                window.set_size_request(geometry.width(), geometry.height());
                layer_shell::set_monitor(&window, &monitor);
            }
        } else {
            eprintln!(
                "bulba-shell: warning: wlr-layer-shell unavailable, \
                 falling back to a fullscreen toplevel"
            );
            window.fullscreen();
        }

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
        // The app list is a shared model, not a startup snapshot: desktop
        // entry changes re-read it and refresh the dock and pinned row.
        let apps = Rc::new(RefCell::new(read_apps()));
        let workspaces = WorkspaceUi::new();
        let pinned: Rc<RefCell<Option<gtk::Box>>> = Rc::new(RefCell::new(None));

        let overview_lazy = Lazy::new(&root, {
            let apps = apps.clone();
            let pinned = pinned.clone();
            let workspaces = workspaces.clone();
            move || build_overview(&apps, &pinned, &workspaces)
        });
        let control = Lazy::new(&root, build_control_center).rebuild_on_show();
        let calendar = Lazy::new(&root, build_calendar);

        let dock_revealer = gtk::Revealer::new();
        dock_revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
        dock_revealer.set_transition_duration(180);
        let mode = Rc::new(RefCell::new(dock_mode()));
        dock_revealer.set_reveal_child(*mode.borrow() == "always");
        let dock_for_visibility = dock_revealer.clone();
        let mode_for_visibility = mode.clone();
        let workspaces_for_show = workspaces.clone();
        let apps_for_show = apps.clone();
        let pinned_for_show = pinned.clone();
        let overview = overview_lazy.on_show(move |open| {
            dock_for_visibility.set_reveal_child(open || *mode_for_visibility.borrow() == "always");
            if open {
                // Resync on open: workspace state and the app list may have
                // changed while the overview was hidden.
                workspaces_for_show.sync();
                let fresh = read_apps();
                let changed = *apps_for_show.borrow() != fresh;
                if changed {
                    *apps_for_show.borrow_mut() = fresh;
                }
                if changed {
                    let apps = apps_for_show.borrow();
                    if let Some(row) = pinned_for_show.borrow().as_ref() {
                        fill_pinned_row(row, &apps, &workspaces_for_show);
                    }
                }
            }
        });
        let panels = Panels {
            overview,
            control,
            calendar,
        };

        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let topbar_revealer = gtk::Revealer::new();
        topbar_revealer.set_reveal_child(topbar_enabled());
        let clock = gtk::Label::new(Some("--:--"));
        topbar_revealer.set_child(Some(&build_topbar(&clock, &panels, &workspaces)));
        // Exclusive zone follows the bar, not a startup snapshot: toggling
        // the bar or restyling it (theme, font) changes the reserved height.
        let apply_exclusive_zone: Rc<dyn Fn()> = Rc::new({
            let window = window.clone();
            let topbar = topbar_revealer.clone();
            move || {
                if !layer_supported {
                    return;
                }
                let bar_height = topbar.measure(gtk::Orientation::Vertical, -1).1;
                let zone = exclusive_zone_height(topbar.reveals_child(), bar_height);
                layer_shell::set_exclusive_zone(&window, zone);
            }
        });
        for signal in ["reveal-child", "child-revealed"] {
            let apply = apply_exclusive_zone.clone();
            topbar_revealer.connect_notify_local(Some(signal), move |_, _| (apply)());
        }
        (apply_exclusive_zone)();
        layout.append(&topbar_revealer);
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        layout.append(&spacer);
        // Paint one fully transparent pixel so the window always has a render
        // node. An idle shell with every child hidden would otherwise never
        // commit again after mapping, and the input region and the requested
        // output size are only sent with a commit.
        let force_paint = gtk::DrawingArea::new();
        force_paint.set_size_request(1, 1);
        force_paint.set_draw_func(|_, cr, _width, _height| {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.0);
            let _ = cr.paint();
        });
        layout.append(&force_paint);
        let dock = Rc::new(build_dock(&apps.borrow()));
        dock_revealer.set_child(Some(dock.as_ref()));
        layout.append(&dock_revealer);
        root.set_child(Some(&layout));

        // Output hotplug or geometry change: re-pin the monitor, re-request
        // the output height (gtk4-layer-shell listens to default-size changes
        // even when mapped, and the size request keeps an empty shell at the
        // output height) and recompute the exclusive zone.
        let reapply_output: Rc<dyn Fn()> = Rc::new({
            let window = window.clone();
            let apply = apply_exclusive_zone.clone();
            move || {
                if !layer_supported {
                    return;
                }
                if let Some(monitor) = monitor_at_window(&window) {
                    let geometry = monitor.geometry();
                    layer_shell::set_monitor(&window, &monitor);
                    window.set_default_size(geometry.width(), geometry.height());
                    window.set_size_request(geometry.width(), geometry.height());
                }
                (apply)();
            }
        });
        gtk::prelude::WidgetExt::display(&window)
            .monitors()
            .connect_items_changed({
                let reapply = reapply_output.clone();
                move |_, _, _, _| (reapply)()
            });

        // The layer surface covers the whole output, so its input region is
        // restricted to the shell's own pixels; the rest is desktop and must
        // pass clicks through. Recomputed on a timer because panels and
        // revealers change visibility without one shared signal.
        let last_input: Rc<RefCell<Option<Vec<(i32, i32, i32, i32)>>>> =
            Rc::new(RefCell::new(None));
        let sync_input = Rc::new({
            let window = window.clone();
            let topbar = topbar_revealer.clone();
            let dock_revealer = dock_revealer.clone();
            let dock = dock.clone();
            let panels = panels.clone();
            let mode = mode.clone();
            let last = last_input.clone();
            move || {
                if !layer_supported || !window.is_realized() {
                    return;
                }
                let surface = window.surface();
                let size = (surface.width(), surface.height());
                let panels_open = panels.overview.is_visible()
                    || panels.control.is_visible()
                    || panels.calendar.is_visible();
                let bar = topbar.reveals_child().then(|| {
                    let area = topbar.allocation();
                    (area.x(), area.y(), area.width(), area.height())
                });
                let dock_area = dock_revealer.reveals_child().then(|| {
                    let slot = dock_revealer.allocation();
                    let area = dock.allocation();
                    (area.x(), slot.y(), area.width(), slot.height())
                });
                // Keep the whole hot zone in the region while the dock animates:
                // shrinking it to the growing dock rect would push the pointer out
                // mid-reveal and the leave handler would hide it again.
                let auto_strip = (*mode.borrow() == "auto")
                    .then(|| dock.measure(gtk::Orientation::Vertical, -1).1 + 12);
                let rects = input_region_rects(size, panels_open, bar, dock_area, auto_strip);
                if !input_region_changed(&last.borrow(), &rects) {
                    return;
                }
                let region = gtk::cairo::Region::create();
                for &(x, y, width, height) in &rects {
                    let _ =
                        region.union_rectangle(&gtk::cairo::RectangleInt::new(x, y, width, height));
                }
                surface.set_input_region(&region);
                // The region only reaches the compositor with the next surface
                // commit; an idle shell may not draw again on its own.
                window.queue_draw();
                *last.borrow_mut() = Some(rects);
            }
        });
        glib::timeout_add_local(Duration::from_millis(100), {
            let sync = sync_input.clone();
            move || {
                (sync)();
                glib::ControlFlow::Continue
            }
        });

        // Live app list: a directory monitor re-reads the desktop entries and
        // refreshes both app surfaces; the dock exists even before the
        // overview is ever opened.
        let refresh_apps: Rc<dyn Fn()> = Rc::new({
            let apps = apps.clone();
            let dock = dock.clone();
            let pinned = pinned.clone();
            let workspaces = workspaces.clone();
            move || {
                let fresh = read_apps();
                if *apps.borrow() == fresh {
                    return;
                }
                fill_dock(&dock, &fresh);
                if let Some(row) = pinned.borrow().as_ref() {
                    fill_pinned_row(row, &fresh, &workspaces);
                }
                *apps.borrow_mut() = fresh;
            }
        });
        let mut monitors: Vec<gtk::gio::FileMonitor> = Vec::new();
        for directory in application_dirs() {
            if !directory.is_dir() {
                continue;
            }
            let Ok(monitor) = gtk::gio::File::for_path(&directory).monitor_directory(
                gtk::gio::FileMonitorFlags::NONE,
                None::<&gtk::gio::Cancellable>,
            ) else {
                continue;
            };
            monitor.set_rate_limit(200);
            let refresh = refresh_apps.clone();
            monitor.connect_changed(move |_, _, _, _| (refresh)());
            monitors.push(monitor);
        }
        window.connect_destroy(move |_| {
            for monitor in &monitors {
                monitor.cancel();
            }
        });

        let dock_for_motion = dock_revealer.clone();
        let mode_for_motion = mode.clone();
        let panels_for_motion = panels.clone();
        let root_for_motion = root.clone();
        let dock_widget_for_motion = dock.clone();
        let reveal_at = Rc::new(move |y: f64| {
            if *mode_for_motion.borrow() != "auto" {
                return;
            }
            let dock_height = dock_widget_for_motion
                .measure(gtk::Orientation::Vertical, -1)
                .1;
            let threshold = dock_hot_zone(root_for_motion.height(), dock_height, 12);
            dock_for_motion
                .set_reveal_child(y > threshold || panels_for_motion.overview.is_visible());
        });
        let motion = gtk::EventControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        let reveal_for_motion = reveal_at.clone();
        motion.connect_motion(move |_, _, y| (reveal_for_motion)(y));
        // A pointer that warps straight into the hot zone only sends enter
        // (with the position), no motion, so enter must reveal too.
        motion.connect_enter(move |_, _, y| (reveal_at)(y));
        let dock_for_leave = dock_revealer.clone();
        let mode_for_leave = mode.clone();
        motion.connect_leave(move |_| {
            if *mode_for_leave.borrow() == "auto" {
                dock_for_leave.set_reveal_child(false);
            }
        });
        root.add_controller(motion);

        let panels_for_key = panels.clone();
        let workspaces_for_key = workspaces.clone();
        let key = gtk::EventControllerKey::new();
        key.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window_for_key = window.clone();
        key.connect_key_pressed(move |_, keyval, _, modifiers| {
            if keyval == gdk::Key::space && modifiers.contains(gdk::ModifierType::SUPER_MASK) {
                spawn_launcher();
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
                let index = (workspaces_for_key.active() + offset) % 4;
                workspaces_for_key.switch(index);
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
        let workspaces_for_swipe = workspaces.clone();
        let gesture = gtk::GestureSwipe::new();
        gesture.connect_swipe(move |_, velocity_x, _| {
            if velocity_x.abs() > 150.0 {
                let offset = if velocity_x > 0.0 { 3 } else { 1 };
                let index = (workspaces_for_swipe.active() + offset) % 4;
                workspaces_for_swipe.switch(index);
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

        let workspaces_for_tick = workspaces.clone();
        glib::timeout_add_seconds_local(1, move || {
            workspaces_for_tick.sync();
            glib::ControlFlow::Continue
        });

        watch_config(
            &window,
            &provider,
            &topbar_revealer,
            &dock_revealer,
            &mode,
            &apply_exclusive_zone,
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

    app.run_with_args(&args)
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
    fn accent_fg_picks_best_contrast() {
        for (accent, expected) in [
            ("ffa62b", "000000"),
            ("ff8a00", "000000"),
            ("000000", "ffffff"),
            ("ffffff", "000000"),
            ("3f3f48", "ffffff"),
        ] {
            assert_eq!(accent_fg_color(accent), expected, "accent {accent}");
        }
        assert_eq!(accent_fg_color("not-hex"), "000000");
        // 767676 is the black/white crossover: both ratios are compared and
        // black wins only by a hair, so check the comparison, not just the pick.
        let boundary = relative_luminance(0x76, 0x76, 0x76);
        let (black, white) = (contrast_ratio(0.0, boundary), contrast_ratio(1.0, boundary));
        assert_eq!(accent_fg_color("767676"), "000000");
        assert!(black >= white);
        assert!((black - white).abs() < 0.1);
        assert_eq!(accent_fg_color("757575"), "ffffff");
    }

    #[test]
    fn invalid_palette_values_are_rejected() {
        assert!(parse_palette("[dark]\naccent=red\n", "dark").is_none());
        assert!(parse_palette("[dark]\naccent=ffa62b\n", "dark").is_some());
    }

    #[test]
    fn strip_worker_arg_removes_only_first_worker() {
        let args = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(
            strip_worker_arg(args(&["bulba-shell", "--worker"])),
            args(&["bulba-shell"])
        );
        assert_eq!(
            strip_worker_arg(args(&["bulba-shell", "--demo"])),
            args(&["bulba-shell", "--demo"])
        );
        assert_eq!(
            strip_worker_arg(args(&["bulba-shell", "--demo", "--worker"])),
            args(&["bulba-shell", "--demo", "--worker"])
        );
        assert_eq!(
            strip_worker_arg(args(&["bulba-shell", "--worker", "--worker"])),
            args(&["bulba-shell", "--worker"])
        );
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

    #[test]
    fn desktop_parser_reads_generic_name_and_keywords() {
        let app = parse_app(
            "[Desktop Entry]\nType=Application\nName=Files\nGenericName=File Manager\n\
             Keywords=files;manager;\nExec=nautilus --new-window\nIcon=system-file-manager\n",
        )
        .unwrap();
        assert_eq!(app.generic_name.as_deref(), Some("File Manager"));
        assert_eq!(app.keywords, ["files", "manager"]);
        assert_eq!(app_tooltip(&app), "Files (File Manager)");
        let bare = parse_app("[Desktop Entry]\nName=Foot\nExec=foot\n").unwrap();
        assert_eq!(app_tooltip(&bare), "Foot");
    }

    #[test]
    fn app_list_reload_sees_new_and_masked_entries() {
        let base = std::env::temp_dir().join(format!("bulba-shell-apps-{}", std::process::id()));
        let (user, system) = (base.join("user"), base.join("system"));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&system).unwrap();
        fs::write(
            system.join("alpha.desktop"),
            "[Desktop Entry]\nName=Alpha\nExec=alpha\nType=Application\n",
        )
        .unwrap();
        let first = read_apps_from(&[user.clone(), system.clone()]);
        assert_eq!(
            first
                .iter()
                .map(|app| app.name.as_str())
                .collect::<Vec<_>>(),
            ["Alpha"]
        );

        fs::write(
            user.join("alpha.desktop"),
            "[Desktop Entry]\nName=Alpha User\nExec=alpha-user\nType=Application\n",
        )
        .unwrap();
        fs::write(
            system.join("beta.desktop"),
            "[Desktop Entry]\nName=Beta\nExec=beta\nType=Application\n",
        )
        .unwrap();
        let reloaded = read_apps_from(&[user, system]);
        // The user copy masks the system one; the new file appears.
        assert_eq!(
            reloaded
                .iter()
                .map(|app| app.name.as_str())
                .collect::<Vec<_>>(),
            ["Alpha User", "Beta"]
        );
        let _ = fs::remove_dir_all(&base);
    }

    fn test_app(id: &str, name: &str, generic: &str, exec: &str, keywords: &[&str]) -> AppEntry {
        AppEntry {
            id: id.into(),
            name: name.into(),
            generic_name: (!generic.is_empty()).then(|| generic.into()),
            keywords: keywords.iter().map(|keyword| keyword.to_string()).collect(),
            exec: exec.into(),
            icon: None,
        }
    }

    #[test]
    fn dock_roles_use_real_entries_and_skip_missing() {
        let apps = vec![
            test_app(
                "org.gnome.Nautilus.desktop",
                "Files",
                "File Manager",
                "nautilus",
                &[],
            ),
            test_app("foot.desktop", "Foot", "Terminal", "foot", &["terminal"]),
            test_app("org.bulbaos.Hello.desktop", "Hello", "", "bulba-hello", &[]),
        ];
        let dock = dock_apps(&apps);
        assert_eq!(
            dock.iter().map(|app| app.name.as_str()).collect::<Vec<_>>(),
            ["Foot", "Files"]
        );
        // No settings entry: the slot is skipped, never faked.
        assert!(dock.iter().all(|app| app.name != "Settings"));
    }

    #[test]
    fn battery_parse_and_icon() {
        assert_eq!(
            battery_from(85, "Charging"),
            Battery {
                percent: 85,
                state: BatteryState::Charging
            }
        );
        assert_eq!(
            battery_from(150, "Discharging"),
            Battery {
                percent: 100,
                state: BatteryState::Discharging
            }
        );
        assert_eq!(battery_from(100, "Full").state, BatteryState::PluggedIn);
        assert_eq!(battery_percent(Some("nope"), None, None), None);
        assert_eq!(
            battery_icon(85, BatteryState::Charging),
            "battery-level-80-charging-symbolic"
        );
        assert_eq!(
            battery_icon(100, BatteryState::PluggedIn),
            "battery-level-100-charged-symbolic"
        );
        assert_eq!(
            battery_icon(42, BatteryState::Discharging),
            "battery-level-40-symbolic"
        );
        assert_eq!(battery_percent(None, Some("50"), Some("100")), Some(50));
        assert_eq!(battery_percent(None, Some("50"), Some("0")), None);
        assert_eq!(battery_percent(Some("37"), None, None), Some(37));
    }

    #[test]
    fn battery_skips_unreadable_entry_and_reads_next() {
        let base = std::env::temp_dir().join(format!("bulba-shell-battery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (bad, good) = (base.join("BAT0"), base.join("BAT1"));
        fs::create_dir_all(&bad).unwrap();
        fs::create_dir_all(&good).unwrap();
        fs::write(bad.join("capacity"), "nope").unwrap();
        fs::write(good.join("capacity"), "77").unwrap();
        fs::write(good.join("status"), "Discharging").unwrap();
        // Mirrors battery_state(): an unreadable first entry is skipped.
        let battery = [bad.clone(), good]
            .into_iter()
            .find_map(|dir| battery_from_dir(&dir));
        assert_eq!(
            battery,
            Some(Battery {
                percent: 77,
                state: BatteryState::Discharging
            })
        );
        assert!(battery_from_dir(&bad).is_none());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn bluetooth_power_state_is_parsed() {
        assert!(parse_bluetooth_powered(
            "Controller 00:11:22:33:44:55 (public)\n\tPowered: yes\n"
        ));
        assert!(!parse_bluetooth_powered(
            "Controller 00:11:22:33:44:55 (public)\n\tPowered: no\n"
        ));
        assert!(!parse_bluetooth_powered(""));
        assert!(!parse_bluetooth_powered("Powered:no"));
    }

    #[test]
    fn dock_hot_zone_follows_shell_height() {
        assert_eq!(dock_hot_zone(720, 60, 12), 648.0);
        // A dock taller than the shell never yields a negative zone.
        assert_eq!(dock_hot_zone(200, 260, 12), 0.0);
    }

    #[test]
    fn exclusive_zone_follows_bar_visibility() {
        assert_eq!(exclusive_zone_height(true, 56), 56);
        assert_eq!(exclusive_zone_height(false, 56), 0);
        // A not-yet-allocated bar reserves nothing rather than a negative zone.
        assert_eq!(exclusive_zone_height(true, -3), 0);
    }

    #[test]
    fn input_region_covers_only_shell_pixels() {
        let surface = (1280, 800);
        // An open panel covers the output and owns every click.
        assert_eq!(
            input_region_rects(surface, true, None, None, None),
            vec![(0, 0, 1280, 800)]
        );
        assert_eq!(
            input_region_rects(
                surface,
                false,
                Some((0, 0, 1280, 56)),
                Some((500, 740, 280, 60)),
                None
            ),
            vec![(0, 0, 1280, 56), (500, 740, 280, 60)]
        );
        // A hidden auto-hide dock keeps its reveal strip reachable, and the
        // strip stays while the dock animates in.
        assert_eq!(
            input_region_rects(surface, false, Some((0, 0, 1280, 56)), None, Some(72)),
            vec![(0, 0, 1280, 56), (0, 728, 1280, 72)]
        );
        assert_eq!(
            input_region_rects(surface, false, None, Some((500, 740, 280, 60)), Some(72)),
            vec![(500, 740, 280, 60), (0, 728, 1280, 72)]
        );
        // Nothing interactive: an empty region, every click passes through.
        assert!(input_region_rects(surface, false, None, None, None).is_empty());
        // Rectangles are clamped to the surface.
        assert_eq!(
            input_region_rects(surface, false, Some((-10, -10, 20, 20)), None, None),
            vec![(0, 0, 10, 10)]
        );
    }

    #[test]
    fn first_input_region_is_sent_even_when_empty() {
        let empty: Vec<(i32, i32, i32, i32)> = Vec::new();
        // Nothing sent yet: an empty region still has to be installed,
        // otherwise the default whole-surface region swallows clicks.
        assert!(input_region_changed(&None, &empty));
        assert!(!input_region_changed(&Some(empty.clone()), &empty));
        let bar = vec![(0, 0, 1280, 56)];
        assert!(input_region_changed(&Some(empty), &bar));
        assert!(!input_region_changed(&Some(bar.clone()), &bar));
    }
}
