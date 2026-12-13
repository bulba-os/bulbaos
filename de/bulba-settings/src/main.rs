use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::thread;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

fn write_user(path: &str, content: &str) -> bool {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let dir = std::path::PathBuf::from(home).join(".config/bulba");
    if fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let temporary = dir.join(format!(".{path}.{}.tmp", std::process::id()));
    if fs::write(&temporary, content).is_err() {
        return false;
    }
    if fs::rename(&temporary, dir.join(path)).is_err() {
        let _ = fs::remove_file(temporary);
        return false;
    }
    true
}

fn theme_selection(mode: &str) -> u32 {
    match mode {
        "light" => 1,
        "dark" => 2,
        _ => 0,
    }
}

fn theme_color_scheme(mode: &str) -> adw::ColorScheme {
    match mode {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    }
}

fn dock_selection(mode: &str) -> u32 {
    match mode {
        "always" => 1,
        "auto" => 2,
        _ => 0,
    }
}

fn blur_on() -> bool {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    fs::read_to_string(format!("{home}/.config/bulba/blur"))
        .map(|s| s.trim() != "off")
        .unwrap_or(true)
}

/// BulbaOS accent used when no palette file provides a valid one.
const FALLBACK_ACCENT: &str = "ffa62b";

/// Palette section selection: only an explicit `light` theme reads
/// `[light]`; auto, dark and a missing theme read `[dark]`.
fn palette_is_light(mode: &str) -> bool {
    mode.trim() == "light"
}

fn valid_hex6(value: &str) -> bool {
    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `accent` from one `[section]` of a bulba palette file, 6-hex validated.
fn palette_accent(text: &str, section: &str) -> Option<String> {
    let mut active = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            active = line == format!("[{section}]");
            continue;
        }
        if !active {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "accent" {
            let value = value.trim();
            return valid_hex6(value).then(|| value.to_string());
        }
    }
    None
}

/// `~/.config/bulba/palette` first, then `/etc/bulba/palette`; a missing or
/// invalid accent falls back to the BulbaOS orange.
fn load_palette_accent(light: bool) -> String {
    let section = if light { "light" } else { "dark" };
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    for path in [
        format!("{home}/.config/bulba/palette"),
        "/etc/bulba/palette".to_string(),
    ] {
        if let Ok(text) = fs::read_to_string(&path) {
            if let Some(accent) = palette_accent(&text, section) {
                return accent;
            }
        }
    }
    FALLBACK_ACCENT.to_string()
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

/// WCAG contrast: whichever of black/white reads better on the accent.
fn accent_fg_color(accent: &str) -> &'static str {
    let rgb = |start: usize| u8::from_str_radix(accent.get(start..start + 2)?, 16).ok();
    let (Some(r), Some(g), Some(b)) = (rgb(0), rgb(2), rgb(4)) else {
        return "000000";
    };
    let background = relative_luminance(r, g, b);
    if contrast_ratio(0.0, background) >= contrast_ratio(1.0, background) {
        "000000"
    } else {
        "ffffff"
    }
}

/// Accent-only Adwaita named-color override: switches, checks and selection
/// pick it up; the rest of the theme stays stock.
fn palette_css(accent: &str) -> String {
    format!(
        "@define-color accent_color #{accent};\n\
         @define-color accent_bg_color #{accent};\n\
         @define-color accent_fg_color #{accent_fg};\n\
         @define-color theme_selected_bg_color @accent_bg_color;\n\
         @define-color theme_selected_fg_color @accent_fg_color;",
        accent_fg = accent_fg_color(accent),
    )
}

fn apply_palette(provider: &gtk::CssProvider, light: bool) {
    provider.load_from_data(&palette_css(&load_palette_accent(light)));
}

fn saved_theme_mode() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    fs::read_to_string(format!("{home}/.config/bulba/theme"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// One Settings page in sidebar order; the stack uses `id` as child name.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Page {
    id: &'static str,
    title: &'static str,
    icon: &'static str,
    keywords: &'static [&'static str],
}

const PAGES: &[Page] = &[
    Page {
        id: "appearance",
        title: "Appearance",
        icon: "applications-graphics-symbolic",
        keywords: &[
            "theme", "style", "dark", "light", "auto", "blur", "accent", "color",
        ],
    },
    Page {
        id: "bar",
        title: "Top bar and Dock",
        icon: "view-grid-symbolic",
        keywords: &["bar", "dock", "panel", "topbar", "visibility", "autohide"],
    },
    Page {
        id: "network",
        title: "Network",
        icon: "network-wireless-symbolic",
        keywords: &[
            "wifi",
            "wi-fi",
            "wlan",
            "wireless",
            "internet",
            "nmcli",
            "networkmanager",
        ],
    },
    Page {
        id: "devices",
        title: "Devices",
        icon: "preferences-devices-symbolic",
        keywords: &[
            "display",
            "displays",
            "monitor",
            "resolution",
            "refresh",
            "scale",
            "vrr",
        ],
    },
    Page {
        id: "bluetooth",
        title: "Bluetooth",
        icon: "bluetooth-symbolic",
        keywords: &["adapter", "pair", "devices", "wireless"],
    },
    Page {
        id: "sound",
        title: "Sound",
        icon: "audio-volume-high-symbolic",
        keywords: &[
            "audio",
            "volume",
            "mute",
            "microphone",
            "pipewire",
            "output",
            "input",
        ],
    },
    Page {
        id: "power",
        title: "Power",
        icon: "battery-symbolic",
        keywords: &["battery", "sleep", "suspend", "profile", "energy", "power"],
    },
    Page {
        id: "keyboard",
        title: "Keyboard",
        icon: "input-keyboard-symbolic",
        keywords: &["layout", "xkb", "keymap", "language", "input"],
    },
    Page {
        id: "accounts",
        title: "Accounts",
        icon: "avatar-default-symbolic",
        keywords: &["user", "password", "account", "login"],
    },
    Page {
        id: "datetime",
        title: "Date and Time",
        icon: "preferences-system-time-symbolic",
        keywords: &["date", "time", "timezone", "clock", "ntp", "calendar"],
    },
    Page {
        id: "about",
        title: "About",
        icon: "help-about-symbolic",
        keywords: &["version", "build", "kernel", "arch", "copyright", "system"],
    },
];

/// Case-insensitive match over a page title and its search keywords.
fn page_matches(query: &str, page: &Page) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || page.title.to_lowercase().contains(&query)
        || page
            .keywords
            .iter()
            .any(|keyword| keyword.to_lowercase().contains(&query))
}

fn filter_pages(query: &str, pages: &[Page]) -> Vec<usize> {
    pages
        .iter()
        .enumerate()
        .filter(|(_, page)| page_matches(query, page))
        .map(|(index, _)| index)
        .collect()
}

fn appearance_page(palette: &gtk::CssProvider) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title("Appearance");

    let theme = adw::ComboRow::new();
    theme.set_title("Style");
    theme.set_subtitle("Adwaita light or dark; Auto follows the wallpaper/sun position");
    theme.set_model(Some(&gtk::StringList::new(&["Auto", "Light", "Dark"])));
    let saved_theme = saved_theme_mode();
    theme.set_selected(theme_selection(&saved_theme));
    adw::StyleManager::default().set_color_scheme(theme_color_scheme(&saved_theme));
    let palette = palette.clone();
    theme.connect_selected_notify(move |row| {
        let mode = match row.selected() {
            1 => "light",
            2 => "dark",
            _ => "auto",
        };
        if write_user("theme", &format!("{mode}\n")) {
            adw::StyleManager::default().set_color_scheme(theme_color_scheme(mode));
            apply_palette(&palette, palette_is_light(mode));
        } else {
            eprintln!("bulba-settings: failed to write theme {mode}");
        }
    });
    group.add(&theme);

    let blur = adw::SwitchRow::new();
    blur.set_title("Blur");
    blur.set_subtitle(
        "Blur My Shell-style translucent panels for the top bar, dock and overview; on by default",
    );
    blur.set_active(blur_on());
    blur.connect_active_notify(|row| {
        let _ = write_user("blur", if row.is_active() { "on\n" } else { "off\n" });
    });
    group.add(&blur);

    page.add(&group);
    page
}

fn bar_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title("Top bar and Dock");

    let bar = adw::SwitchRow::new();
    bar.set_title("Top bar");
    bar.set_subtitle("Noctalia-style floating bar with logo, clock, workspace dots and status");
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let saved_topbar =
        fs::read_to_string(format!("{home}/.config/bulba/topbar")).unwrap_or_else(|_| "on".into());
    bar.set_active(saved_topbar.trim() != "off");
    bar.connect_active_notify(|row| {
        let _ = write_user("topbar", if row.is_active() { "on\n" } else { "off\n" });
    });
    group.add(&bar);

    let dock = adw::ComboRow::new();
    dock.set_title("Dock visibility");
    dock.set_subtitle("App icons only; transparent; overview, always or auto-hide");
    dock.set_model(Some(&gtk::StringList::new(&[
        "Overview only",
        "Always visible",
        "Auto-hide",
    ])));
    let current = fs::read_to_string(format!("{home}/.config/bulba/dock")).unwrap_or_default();
    dock.set_selected(dock_selection(current.trim()));
    dock.connect_selected_notify(|row| {
        let mode = match row.selected() {
            1 => "always",
            2 => "auto",
            _ => "overview",
        };
        let _ = write_user("dock", &format!("{mode}\n"));
    });
    group.add(&dock);
    page.add(&group);
    page
}

/// One output parsed from the compositor `display-list` reply.
#[derive(Debug, Clone, PartialEq)]
struct DisplayInfo {
    name: String,
    key: String,
    make: String,
    model: String,
    serial: String,
    current: String,
    scale: String,
    vrr: bool,
    max: String,
    modes: Vec<String>,
}

/// Parses `display-list` text: `output name=.. key=.. ..` lines each
/// followed by their `mode WxH@Hz` lines. An `error` reply is an Err.
fn parse_display_list(text: &str) -> Result<Vec<DisplayInfo>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("compositor returned no displays".into());
    }
    if trimmed == "error" || trimmed.starts_with("error ") {
        return Err(format!("compositor reply: {trimmed}"));
    }
    let mut outputs: Vec<DisplayInfo> = Vec::new();
    for line in trimmed.lines() {
        if let Some(rest) = line.strip_prefix("output ") {
            let mut info = DisplayInfo {
                name: String::new(),
                key: String::new(),
                make: String::new(),
                model: String::new(),
                serial: String::new(),
                current: String::new(),
                scale: String::new(),
                vrr: false,
                max: String::new(),
                modes: Vec::new(),
            };
            for token in rest.split_whitespace() {
                let Some((field, value)) = token.split_once('=') else {
                    continue;
                };
                match field {
                    "name" => info.name = value.into(),
                    "key" => info.key = value.into(),
                    "make" => info.make = value.into(),
                    "model" => info.model = value.into(),
                    "serial" => info.serial = value.into(),
                    "current" => info.current = value.into(),
                    "scale" => info.scale = value.into(),
                    "vrr" => info.vrr = value == "true",
                    "max" => info.max = value.into(),
                    _ => {}
                }
            }
            if info.key.is_empty() {
                info.key = info.name.clone();
            }
            outputs.push(info);
        } else if let Some(mode) = line.strip_prefix("mode ") {
            if let Some(last) = outputs.last_mut() {
                last.modes.push(mode.trim().to_string());
            }
        }
    }
    Ok(outputs)
}

/// One request/response round-trip on the compositor control socket.
fn comp_request(command: &str) -> Result<String, String> {
    let runtime = std::env::var("XDG_RUNTIME_DIR").map_err(|_| {
        "XDG_RUNTIME_DIR is not set; cannot reach the compositor socket".to_string()
    })?;
    let path = format!("{runtime}/bulba-comp.sock");
    let mut stream =
        UnixStream::connect(&path).map_err(|err| format!("cannot connect to {path}: {err}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    stream
        .write_all(format!("{command}\n").as_bytes())
        .map_err(|err| format!("cannot write to {path}: {err}"))?;
    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .map_err(|err| format!("cannot read reply from {path}: {err}"))?;
    if response.trim().is_empty() {
        return Err("compositor returned an empty reply".into());
    }
    Ok(response)
}

struct DisplayRowWidgets {
    key: Rc<RefCell<String>>,
    modes: Rc<RefCell<Vec<String>>>,
    info_row: adw::ActionRow,
    combo: adw::ComboRow,
}

struct DisplaysState {
    group: adw::PreferencesGroup,
    status: adw::ActionRow,
    rows: Vec<DisplayRowWidgets>,
}

fn set_display_status(state: &Rc<RefCell<DisplaysState>>, text: &str) {
    state.borrow().status.set_subtitle(text);
}

fn make_display_row(state: &Rc<RefCell<DisplaysState>>) -> DisplayRowWidgets {
    let key = Rc::new(RefCell::new(String::new()));
    let modes = Rc::new(RefCell::new(Vec::new()));
    let info_row = adw::ActionRow::new();
    let combo = adw::ComboRow::new();
    combo.set_title("Resolution and refresh rate");
    {
        let state = state.clone();
        let key = key.clone();
        let auto = gtk::Button::with_label("Auto");
        auto.connect_clicked(move |_| {
            let result = comp_request(&format!("display-auto {}", key.borrow()));
            match &result {
                Ok(reply) => set_display_status(&state, reply.trim()),
                Err(err) => set_display_status(&state, &format!("display-auto failed: {err}")),
            }
            refresh_displays(&state);
        });
        combo.add_suffix(&auto);
    }
    {
        let state = state.clone();
        let key = key.clone();
        let modes = modes.clone();
        let combo_ref = combo.clone();
        let apply = gtk::Button::with_label("Apply");
        apply.connect_clicked(move |_| {
            let Some(mode) = modes.borrow().get(combo_ref.selected() as usize).cloned() else {
                return;
            };
            let result = comp_request(&format!("display-set {} {mode}", key.borrow()));
            match &result {
                Ok(reply) => set_display_status(&state, reply.trim()),
                Err(err) => set_display_status(&state, &format!("display-set failed: {err}")),
            }
            refresh_displays(&state);
        });
        combo.add_suffix(&apply);
    }
    DisplayRowWidgets {
        key,
        modes,
        info_row,
        combo,
    }
}

fn update_display_row(row: &DisplayRowWidgets, info: &DisplayInfo) {
    *row.key.borrow_mut() = info.key.clone();
    *row.modes.borrow_mut() = info.modes.clone();
    row.info_row
        .set_title(&format!("{} {} {}", info.name, info.make, info.model));
    row.info_row.set_subtitle(&format!(
        "Current {} \u{b7} max {} \u{b7} scale {} \u{b7} VRR {} \u{b7} {} modes \u{b7} serial {}",
        info.current,
        info.max,
        info.scale,
        if info.vrr {
            "supported"
        } else {
            "not supported"
        },
        info.modes.len(),
        info.serial,
    ));
    row.info_row.set_visible(true);
    row.combo.set_visible(true);
    row.combo.set_model(Some(&gtk::StringList::new(
        &info.modes.iter().map(String::as_str).collect::<Vec<_>>(),
    )));
    if let Some(current) = info.modes.iter().position(|m| m == &info.current) {
        row.combo.set_selected(current as u32);
    }
}

fn refresh_displays(state: &Rc<RefCell<DisplaysState>>) {
    let outputs = match comp_request("display-list").and_then(|r| parse_display_list(&r)) {
        Ok(outputs) => outputs,
        Err(err) => {
            set_display_status(state, &format!("Compositor unreachable: {err}"));
            // Compositor died after a successful load: hide now-stale
            // rows instead of leaving actionable-looking stale data.
            for row in &state.borrow().rows {
                row.info_row.set_visible(false);
                row.combo.set_visible(false);
            }
            return;
        }
    };
    let state_rc = state.clone();
    let mut state = state.borrow_mut();
    state
        .status
        .set_subtitle("Live from the compositor; Apply saves the choice to display.conf");
    while state.rows.len() < outputs.len() {
        let row = make_display_row(&state_rc);
        state.group.add(&row.info_row);
        state.group.add(&row.combo);
        state.rows.push(row);
    }
    for (index, info) in outputs.iter().enumerate() {
        update_display_row(&state.rows[index], info);
    }
    for row in state.rows.iter().skip(outputs.len()) {
        row.info_row.set_visible(false);
        row.combo.set_visible(false);
    }
}

fn devices_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let displays = adw::PreferencesGroup::new();
    displays.set_title("Displays");
    let status = adw::ActionRow::new();
    status.set_title("Compositor");
    status.set_subtitle("Querying display-list...");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_valign(gtk::Align::Center);
    status.add_suffix(&refresh);
    displays.add(&status);
    page.add(&displays);

    let state = Rc::new(RefCell::new(DisplaysState {
        group: displays,
        status,
        rows: Vec::new(),
    }));
    {
        let state = state.clone();
        refresh.connect_clicked(move |_| refresh_displays(&state));
    }
    refresh_displays(&state);
    // Dropping this handle is fine: the button closures hold clones.
    page
}

/// Adapter info parsed from `bluetoothctl show`.
#[derive(Debug, Clone, PartialEq, Default)]
struct BluetoothAdapter {
    address: String,
    name: String,
    alias: String,
    powered: bool,
    discoverable: bool,
}

impl BluetoothAdapter {
    fn display_name(&self) -> &str {
        if !self.alias.is_empty() {
            &self.alias
        } else if !self.name.is_empty() {
            &self.name
        } else {
            &self.address
        }
    }
}

/// Parses `bluetoothctl show` output. `Err` only when no adapter is
/// present, so the page can show an empty state instead of fake controls.
fn parse_bluetooth_show(text: &str) -> Result<BluetoothAdapter, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains("No default controller available") {
        return Err("No Bluetooth adapter found".into());
    }
    let mut adapter = BluetoothAdapter::default();
    for line in trimmed.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Controller ") {
            if let Some(address) = rest.split_whitespace().next() {
                adapter.address = address.to_string();
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" => adapter.name = value.to_string(),
            "Alias" => adapter.alias = value.to_string(),
            "Powered" => adapter.powered = value == "yes",
            "Discoverable" => adapter.discoverable = value == "yes",
            _ => {}
        }
    }
    if adapter.address.is_empty() {
        return Err("No Bluetooth adapter found".into());
    }
    Ok(adapter)
}

/// One device parsed from `bluetoothctl devices` lines.
#[derive(Debug, Clone, PartialEq)]
struct BluetoothDevice {
    address: String,
    name: String,
    paired: bool,
    connected: bool,
}

/// Parses `Device AA:BB:.. some name` lines; malformed lines are skipped
/// and duplicate addresses keep the first name seen.
fn parse_bluetooth_devices(text: &str) -> Vec<BluetoothDevice> {
    let mut devices: Vec<BluetoothDevice> = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Device ") else {
            continue;
        };
        let mut parts = rest.splitn(2, char::is_whitespace);
        let Some(address) = parts.next().map(str::trim).filter(|a| a.contains(':')) else {
            continue;
        };
        if devices.iter().any(|d| d.address == address) {
            continue;
        }
        let name = parts.next().map(str::trim).unwrap_or_default();
        devices.push(BluetoothDevice {
            address: address.to_string(),
            name: if name.is_empty() {
                address.to_string()
            } else {
                name.to_string()
            },
            paired: false,
            connected: false,
        });
    }
    devices
}

/// Parses `Connected: yes` from `bluetoothctl info <addr>` output.
fn parse_bluetooth_info_connected(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        line.split_once(':')
            .map(|(key, value)| key.trim() == "Connected" && value.trim() == "yes")
            .unwrap_or(false)
    })
}

fn bluetooth_power_arg(on: bool) -> &'static str {
    if on {
        "on"
    } else {
        "off"
    }
}

fn bluetooth_status_text(powered: bool) -> &'static str {
    if powered {
        "Bluetooth is on"
    } else {
        "Bluetooth is off"
    }
}

fn bluetooth_device_subtitle(device: &BluetoothDevice) -> String {
    let state = if device.connected {
        "Connected"
    } else if device.paired {
        "Paired \u{b7} Not connected"
    } else {
        "Discovered \u{b7} Not paired"
    };
    format!("{} \u{b7} {state}", device.address)
}

/// Runs bluetoothctl on a background thread (see `background`).
/// Errors carry trimmed stderr, falling back to stdout/exit status.
fn run_bluetoothctl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("bluetoothctl")
        .args(args)
        .output()
        .map_err(|err| format!("bluetoothctl {} failed: {err}", args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!(
            "bluetoothctl {} exited {}",
            args.join(" "),
            output.status
        ))
    }
}

/// `scan on` with a 10 second cap, then `scan off`. Background thread only:
/// a real scan blocks until discovery is stopped.
fn run_bluetoothctl_scan() -> Result<(), String> {
    let mut child = Command::new("bluetoothctl")
        .args(["scan", "on"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("bluetoothctl scan on failed: {err}"))?;
    for _ in 0..100 {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(_) => break,
        }
    }
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
        let _ = child.wait();
    }
    let _ = run_bluetoothctl(&["scan", "off"]);
    Ok(())
}

struct BluetoothSnapshot {
    adapter: Option<BluetoothAdapter>,
    devices: Vec<BluetoothDevice>,
    error: Option<String>,
}

/// Whole Bluetooth state read. Background thread only; never call from a
/// GTK callback. Supplementary lookups (Connected list, per-device info,
/// plain `devices` after a scan) tolerate failure: the primary `show` /
/// `devices Paired` result drives the status row.
fn fetch_bluetooth_snapshot(scan: bool) -> BluetoothSnapshot {
    let mut error: Option<String> = None;
    if scan {
        if let Err(err) = run_bluetoothctl_scan() {
            error = Some(err);
        }
    }
    let adapter = match run_bluetoothctl(&["show"]).and_then(|out| parse_bluetooth_show(&out)) {
        Ok(adapter) => Some(adapter),
        Err(err) => {
            if error.is_none() {
                error = Some(err);
            }
            None
        }
    };
    let mut devices = match run_bluetoothctl(&["devices", "Paired"]) {
        Ok(out) => {
            let mut devices = parse_bluetooth_devices(&out);
            for device in &mut devices {
                device.paired = true;
            }
            devices
        }
        Err(err) => {
            if error.is_none() {
                error = Some(err);
            }
            Vec::new()
        }
    };
    if adapter.is_none() {
        // No adapter: never show stale-looking device rows.
        devices.clear();
    }
    if adapter.is_some() {
        let connected: Vec<String> = run_bluetoothctl(&["devices", "Connected"])
            .map(|out| {
                parse_bluetooth_devices(&out)
                    .into_iter()
                    .map(|d| d.address)
                    .collect()
            })
            .unwrap_or_default();
        if scan {
            if let Ok(out) = run_bluetoothctl(&["devices"]) {
                for device in parse_bluetooth_devices(&out) {
                    if !devices.iter().any(|d| d.address == device.address) {
                        devices.push(device);
                    }
                }
            }
        }
        for device in &mut devices {
            if connected.contains(&device.address) {
                device.connected = true;
            } else if let Ok(info) = run_bluetoothctl(&["info", &device.address]) {
                device.connected = parse_bluetooth_info_connected(&info);
            }
        }
    }
    BluetoothSnapshot {
        adapter,
        devices,
        error,
    }
}

/// Copy of the bulba-oobe background helper: run work off the GTK thread,
/// deliver the result back on the main context.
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

struct BluetoothState {
    power: adw::SwitchRow,
    status: adw::ActionRow,
    scan_row: adw::ActionRow,
    scan_button: gtk::Button,
    spinner: gtk::Spinner,
    no_adapter: adw::ActionRow,
    name_row: adw::ActionRow,
    address_row: adw::ActionRow,
    discoverable_row: adw::ActionRow,
    no_devices: adw::ActionRow,
    group: adw::PreferencesGroup,
    rows: Vec<adw::ActionRow>,
    applying: Rc<Cell<bool>>,
    busy: Rc<Cell<bool>>,
}

fn apply_bluetooth_snapshot(state: &Rc<RefCell<BluetoothState>>, snapshot: BluetoothSnapshot) {
    let present = snapshot.adapter.is_some();
    let powered = snapshot
        .adapter
        .as_ref()
        .map(|a| a.powered)
        .unwrap_or(false);
    let display_name = snapshot
        .adapter
        .as_ref()
        .map(|a| a.display_name().to_string());
    let address = snapshot.adapter.as_ref().map(|a| a.address.clone());
    let discoverable = snapshot.adapter.as_ref().map(|a| a.discoverable);
    let devices = snapshot.devices;
    let error = snapshot.error;
    {
        let mut state = state.borrow_mut();
        state.busy.set(false);
        state.spinner.stop();
        state.spinner.set_visible(false);
        state.scan_button.set_sensitive(present);
        state.scan_row.set_visible(present);
        state.power.set_sensitive(present);
        state.power.set_visible(present);
        state.applying.set(true);
        state.power.set_active(powered);
        state.applying.set(false);
        state.no_adapter.set_visible(!present);
        if let (Some(name), Some(address), Some(discoverable)) =
            (&display_name, &address, discoverable)
        {
            state.name_row.set_subtitle(name);
            state.address_row.set_subtitle(address);
            state
                .discoverable_row
                .set_subtitle(if discoverable { "yes" } else { "no" });
        }
        state.name_row.set_visible(present);
        state.address_row.set_visible(present);
        state.discoverable_row.set_visible(present);
        if !present {
            state
                .status
                .set_subtitle(error.as_deref().unwrap_or("No Bluetooth adapter found"));
        } else if let Some(error) = &error {
            state.status.set_subtitle(error);
        } else {
            state.status.set_subtitle(bluetooth_status_text(powered));
        }
        while state.rows.len() < devices.len() {
            let row = adw::ActionRow::new();
            state.group.add(&row);
            state.rows.push(row);
        }
        for (index, device) in devices.iter().enumerate() {
            let row = &state.rows[index];
            row.set_title(&device.name);
            row.set_subtitle(&bluetooth_device_subtitle(device));
            row.set_visible(true);
        }
        for row in state.rows.iter().skip(devices.len()) {
            row.set_visible(false);
        }
        state.no_devices.set_visible(devices.is_empty());
    }
}

fn refresh_bluetooth(state: &Rc<RefCell<BluetoothState>>, scan: bool) {
    {
        let state = state.borrow();
        if state.busy.get() {
            return;
        }
        state.busy.set(true);
        state.scan_button.set_sensitive(false);
        state.power.set_sensitive(false);
        state.status.set_subtitle(if scan {
            "Scanning for nearby devices (10 seconds)..."
        } else {
            "Loading..."
        });
        if scan {
            state.spinner.set_visible(true);
            state.spinner.start();
        }
    }
    let done_state = state.clone();
    background(
        move || fetch_bluetooth_snapshot(scan),
        move |snapshot| apply_bluetooth_snapshot(&done_state, snapshot),
    );
}

fn bluetooth_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let group = adw::PreferencesGroup::new();
    group.set_title("Bluetooth");
    let power = adw::SwitchRow::new();
    power.set_title("Bluetooth");
    power.set_subtitle("Turn Bluetooth on or off");
    power.set_sensitive(false);
    group.add(&power);
    // No AdwToastOverlay in the settings window (HeaderBar + split view),
    // so bluetoothctl errors land in this inline status row instead.
    let status = adw::ActionRow::new();
    status.set_title("Status");
    status.set_subtitle("Loading...");
    group.add(&status);
    let scan_row = adw::ActionRow::new();
    scan_row.set_title("Scan for devices");
    scan_row.set_subtitle("Looks for nearby Bluetooth devices for 10 seconds");
    let spinner = gtk::Spinner::new();
    spinner.set_visible(false);
    scan_row.add_suffix(&spinner);
    let scan_button = gtk::Button::with_label("Scan");
    scan_button.set_sensitive(false);
    scan_row.add_suffix(&scan_button);
    group.add(&scan_row);
    page.add(&group);

    let adapter_group = adw::PreferencesGroup::new();
    adapter_group.set_title("Adapter");
    let no_adapter = adw::ActionRow::new();
    no_adapter.set_title("No Bluetooth adapter found");
    no_adapter.set_subtitle("Connect a Bluetooth adapter to pair devices");
    no_adapter.set_visible(false);
    adapter_group.add(&no_adapter);
    let name_row = adw::ActionRow::new();
    name_row.set_title("Name");
    let address_row = adw::ActionRow::new();
    address_row.set_title("Address");
    let discoverable_row = adw::ActionRow::new();
    discoverable_row.set_title("Discoverable");
    adapter_group.add(&name_row);
    adapter_group.add(&address_row);
    adapter_group.add(&discoverable_row);
    page.add(&adapter_group);

    let devices_group = adw::PreferencesGroup::new();
    devices_group.set_title("Paired devices");
    let no_devices = adw::ActionRow::new();
    no_devices.set_title("No paired devices");
    no_devices.set_subtitle("Turn Bluetooth on, then scan to refresh the list");
    no_devices.set_visible(false);
    devices_group.add(&no_devices);
    page.add(&devices_group);

    let state = Rc::new(RefCell::new(BluetoothState {
        power: power.clone(),
        status,
        scan_row: scan_row.clone(),
        scan_button: scan_button.clone(),
        spinner,
        no_adapter,
        name_row,
        address_row,
        discoverable_row,
        no_devices,
        group: devices_group,
        rows: Vec::new(),
        applying: Rc::new(Cell::new(false)),
        busy: Rc::new(Cell::new(false)),
    }));
    {
        let state = state.clone();
        let applying = state.borrow().applying.clone();
        let busy = state.borrow().busy.clone();
        power.connect_active_notify(move |row| {
            if applying.get() {
                return;
            }
            let arg = bluetooth_power_arg(row.is_active());
            let on = row.is_active();
            {
                let state = state.borrow();
                if busy.get() {
                    return;
                }
                busy.set(true);
                state.power.set_sensitive(false);
                state.scan_button.set_sensitive(false);
                state.status.set_subtitle(if on {
                    "Turning Bluetooth on..."
                } else {
                    "Turning Bluetooth off..."
                });
            }
            let done_state = state.clone();
            background(
                move || {
                    let result = run_bluetoothctl(&["power", arg]);
                    let mut snapshot = fetch_bluetooth_snapshot(false);
                    if let Err(err) = result {
                        snapshot.error = Some(err);
                    }
                    snapshot
                },
                move |snapshot| apply_bluetooth_snapshot(&done_state, snapshot),
            );
        });
    }
    {
        let state = state.clone();
        scan_button.connect_clicked(move |_| refresh_bluetooth(&state, true));
    }
    refresh_bluetooth(&state, false);
    // Dropping this handle is fine: the closures hold clones and the
    // page groups hold the row widgets.
    page
}

/// One sink, source or stream node parsed from `wpctl status`.
#[derive(Debug, Clone, PartialEq)]
struct AudioNode {
    id: u32,
    name: String,
    volume: Option<f64>,
    default: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct WpctlStatus {
    /// True when the output actually had an Audio section.
    audio: bool,
    sinks: Vec<AudioNode>,
    sources: Vec<AudioNode>,
    streams: Vec<AudioNode>,
}

/// Parses the Audio section of `wpctl status`. Video Sinks/Sources and the
/// Settings block are ignored; rows look like `*   47. Name   [vol: 0.40]`.
fn parse_wpctl_status(text: &str) -> WpctlStatus {
    #[derive(Clone, Copy, PartialEq)]
    enum Section {
        Other,
        Audio,
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        None,
        Sinks,
        Sources,
        Streams,
    }
    let mut status = WpctlStatus::default();
    let mut section = Section::Other;
    let mut kind = Kind::None;
    let mut streams: Vec<(usize, AudioNode)> = Vec::new();
    for line in text.lines() {
        // Top-level headers (Audio, Video, Settings) start in column 0.
        let first = line.chars().next().unwrap_or(' ');
        if !matches!(first, ' ' | '\u{2502}' | '\u{251c}' | '\u{2514}') {
            section = match line.trim() {
                "Audio" => {
                    status.audio = true;
                    Section::Audio
                }
                _ => Section::Other,
            };
            kind = Kind::None;
            continue;
        }
        let content = line.trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, '\u{2502}' | '\u{251c}' | '\u{2514}' | '\u{2500}')
        });
        // Column of the row's first real character: tree glyphs and padding
        // put client containers shallower than their stream nodes.
        let column = line.find(content).unwrap_or(0);
        if let Some(heading) = content.strip_suffix(':') {
            kind = if section == Section::Audio {
                match heading {
                    "Sinks" => Kind::Sinks,
                    "Sources" => Kind::Sources,
                    "Streams" => Kind::Streams,
                    _ => Kind::None,
                }
            } else {
                Kind::None
            };
            continue;
        }
        let Some(node) = parse_wpctl_row(content) else {
            continue;
        };
        match kind {
            Kind::Sinks => status.sinks.push(node),
            Kind::Sources => status.sources.push(node),
            Kind::Streams => streams.push((column, node)),
            Kind::None => {}
        }
    }
    // The Streams list groups stream nodes under client containers. Only the
    // indented nodes are streams (real rows carry `> sink`/`< source` routes
    // and `[init]`/`[active]`, not `[vol:]`), so drop the shallowest column.
    let min = streams.iter().map(|(column, _)| *column).min();
    let max = streams.iter().map(|(column, _)| *column).max();
    for (column, mut node) in streams {
        if min != max && Some(column) == min {
            continue;
        }
        if let Some(pos) = node.name.find(['>', '<']) {
            node.name = node.name[..pos].trim().to_string();
        }
        status.streams.push(node);
    }
    status
}

fn parse_wpctl_row(line: &str) -> Option<AudioNode> {
    let line = line.trim();
    let (default, line) = match line.strip_prefix('*') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, line),
    };
    let (id, rest) = line.split_once('.')?;
    let id: u32 = id.trim().parse().ok()?;
    let rest = rest.trim();
    let (name, volume) = match rest.find("[vol:") {
        Some(pos) => (rest[..pos].trim(), parse_vol_annotation(&rest[pos..])),
        None => (rest, None),
    };
    if name.is_empty() {
        return None;
    }
    Some(AudioNode {
        id,
        name: name.to_string(),
        volume,
        default,
    })
}

fn parse_vol_annotation(text: &str) -> Option<f64> {
    let rest = text.strip_prefix("[vol:")?;
    rest.split(']')
        .next()?
        .split(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

/// `wpctl get-volume` output, e.g. `Volume: 0.65 [MUTED]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct VolumeState {
    volume: f64,
    muted: bool,
}

fn parse_volume_state(text: &str) -> Option<VolumeState> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let volume: f64 = rest.split_whitespace().next()?.parse().ok()?;
    Some(VolumeState {
        volume: volume.clamp(0.0, 1.0),
        muted: rest.contains("MUTED"),
    })
}

fn volume_percent(volume: f64) -> f64 {
    (volume * 100.0).clamp(0.0, 100.0)
}

fn audio_node_subtitle(node: &AudioNode) -> String {
    let volume = match node.volume {
        Some(volume) => format!("Volume {:.0}%", volume_percent(volume)),
        None => "Volume unknown".to_string(),
    };
    if node.default {
        format!("{volume} \u{b7} Default")
    } else {
        volume
    }
}

/// Status row text. A failed status read wins; an exit-0 status without an
/// Audio section is "No audio devices", never "Connected"; a failed
/// get-volume is surfaced instead of claiming a connection.
fn sound_status_text(server: bool, audio: bool, error: Option<&str>) -> &str {
    if !server {
        error.unwrap_or("No audio server")
    } else if !audio {
        "No audio devices"
    } else if let Some(error) = error {
        error
    } else {
        "Connected to PipeWire"
    }
}

/// Runs wpctl on a background thread (see `background`).
/// Errors carry trimmed stderr, falling back to stdout/exit status.
fn run_wpctl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("wpctl")
        .args(args)
        .output()
        .map_err(|err| format!("wpctl {} failed: {err}", args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() {
        return Ok(stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        Err(stderr)
    } else if !stdout.is_empty() {
        Err(stdout)
    } else {
        Err(format!("wpctl {} exited {}", args.join(" "), output.status))
    }
}

/// One `get-volume` read. A missing or garbled answer is an error the page
/// can explain, never silence.
fn read_volume(target: &str) -> Result<VolumeState, String> {
    let out = run_wpctl(&["get-volume", target])
        .map_err(|err| format!("wpctl get-volume failed: {err}"))?;
    parse_volume_output(&out)
}

fn parse_volume_output(out: &str) -> Result<VolumeState, String> {
    parse_volume_state(out)
        .ok_or_else(|| format!("wpctl get-volume could not parse {:?}", out.trim()))
}

#[derive(Default)]
struct SoundSnapshot {
    server: bool,
    error: Option<String>,
    output: Option<VolumeState>,
    input: Option<VolumeState>,
    status: WpctlStatus,
}

/// Whole audio state read. Background thread only; never call from a GTK
/// callback. `wpctl status` drives the server check and the device lists,
/// `get-volume` fills the default sink/source controls.
fn fetch_sound_snapshot() -> SoundSnapshot {
    let mut snapshot = SoundSnapshot::default();
    let status = match run_wpctl(&["status"]) {
        Ok(out) => out,
        Err(err) => {
            snapshot.error = Some(err);
            return snapshot;
        }
    };
    snapshot.server = true;
    snapshot.status = parse_wpctl_status(&status);
    match read_volume("@DEFAULT_AUDIO_SINK@") {
        Ok(volume) => snapshot.output = Some(volume),
        Err(err) => {
            snapshot.error.get_or_insert(err);
        }
    }
    match read_volume("@DEFAULT_AUDIO_SOURCE@") {
        Ok(volume) => snapshot.input = Some(volume),
        Err(err) => {
            snapshot.error.get_or_insert(err);
        }
    }
    snapshot
}

struct SoundState {
    status: adw::ActionRow,
    no_server: adw::ActionRow,
    output_name: adw::ActionRow,
    output_volume_row: adw::ActionRow,
    output_scale: gtk::Scale,
    output_mute: adw::SwitchRow,
    output_group: adw::PreferencesGroup,
    output_rows: Vec<adw::ActionRow>,
    input_scale: gtk::Scale,
    input_mute: adw::SwitchRow,
    input_group: adw::PreferencesGroup,
    input_rows: Vec<adw::ActionRow>,
    stream_group: adw::PreferencesGroup,
    stream_rows: Vec<adw::ActionRow>,
    no_streams: adw::ActionRow,
    applying: Rc<Cell<bool>>,
    busy: Rc<Cell<bool>>,
    /// Write error kept on screen across the automatic re-read.
    last_error: Option<String>,
    /// Last confirmed values, used to snap a control back after a failed write.
    output_last: Rc<Cell<VolumeState>>,
    input_last: Rc<Cell<VolumeState>>,
}

/// Reuses row widgets for a changing list, hiding the leftovers.
fn fill_rows(
    group: &adw::PreferencesGroup,
    rows: &mut Vec<adw::ActionRow>,
    entries: &[(String, String)],
) {
    while rows.len() < entries.len() {
        let row = adw::ActionRow::new();
        group.add(&row);
        rows.push(row);
    }
    for (index, (title, subtitle)) in entries.iter().enumerate() {
        let row = &rows[index];
        row.set_title(title);
        row.set_subtitle(subtitle);
        row.set_visible(true);
    }
    for row in rows.iter().skip(entries.len()) {
        row.set_visible(false);
    }
}

fn apply_sound_snapshot(state: &Rc<RefCell<SoundState>>, snapshot: SoundSnapshot) {
    let server = snapshot.server;
    let error = snapshot.error;
    let output = snapshot.output;
    let input = snapshot.input;
    let status = snapshot.status;
    let audio = status.audio;
    let default_sink = status
        .sinks
        .iter()
        .find(|node| node.default)
        .map(|node| node.name.clone());
    let sink_entries: Vec<(String, String)> = status
        .sinks
        .iter()
        .map(|node| (node.name.clone(), audio_node_subtitle(node)))
        .collect();
    let source_entries: Vec<(String, String)> = status
        .sources
        .iter()
        .map(|node| (node.name.clone(), audio_node_subtitle(node)))
        .collect();
    let stream_entries: Vec<(String, String)> = status
        .streams
        .iter()
        .map(|node| (node.name.clone(), audio_node_subtitle(node)))
        .collect();
    let no_streams = status.streams.is_empty();
    let mut state = state.borrow_mut();
    let state = &mut *state;
    state.busy.set(false);
    // Shown once: the re-read that follows a failed write keeps the error
    // visible, the next refresh clears it.
    let last_error = state.last_error.take();
    state.no_server.set_visible(!server);
    state.output_name.set_visible(server);
    state.output_volume_row.set_visible(server);
    state.output_mute.set_visible(server);
    state.input_group.set_visible(server);
    state.stream_group.set_visible(server);
    state.status.set_subtitle(sound_status_text(
        server,
        audio,
        error.as_deref().or(last_error.as_deref()),
    ));
    state.applying.set(true);
    if let Some(output) = output {
        state.output_scale.set_value(volume_percent(output.volume));
        state.output_mute.set_active(output.muted);
        state.output_last.set(output);
    }
    if let Some(input) = input {
        state.input_scale.set_value(volume_percent(input.volume));
        state.input_mute.set_active(input.muted);
        state.input_last.set(input);
    }
    state.applying.set(false);
    state.output_scale.set_sensitive(output.is_some());
    state.output_mute.set_sensitive(output.is_some());
    state.input_scale.set_sensitive(input.is_some());
    state.input_mute.set_sensitive(input.is_some());
    state
        .output_name
        .set_subtitle(default_sink.as_deref().unwrap_or("No output device"));
    fill_rows(&state.output_group, &mut state.output_rows, &sink_entries);
    fill_rows(&state.input_group, &mut state.input_rows, &source_entries);
    fill_rows(&state.stream_group, &mut state.stream_rows, &stream_entries);
    state.no_streams.set_visible(server && no_streams);
}

fn refresh_sound(state: &Rc<RefCell<SoundState>>) {
    {
        let state = state.borrow();
        if state.busy.get() {
            return;
        }
        state.busy.set(true);
        state.status.set_subtitle("Loading...");
    }
    let done_state = state.clone();
    background(fetch_sound_snapshot, move |snapshot| {
        apply_sound_snapshot(&done_state, snapshot)
    });
}

/// Debounced volume apply: one wpctl call per drag burst, off the UI thread.
/// A failed write snaps the scale back to the last confirmed value and re-reads
/// the snapshot so the page cannot keep showing a value the server rejected.
fn wire_volume(
    scale: &gtk::Scale,
    target: &'static str,
    status: &adw::ActionRow,
    applying: &Rc<Cell<bool>>,
    last: &Rc<Cell<VolumeState>>,
    state: &Rc<RefCell<SoundState>>,
) {
    let applying = applying.clone();
    let status = status.clone();
    let last = last.clone();
    let state = state.clone();
    let pending: Rc<Cell<Option<u32>>> = Rc::new(Cell::new(None));
    let scheduled = Rc::new(Cell::new(false));
    scale.connect_value_changed(move |scale| {
        if applying.get() {
            return;
        }
        pending.set(Some(scale.value().round().clamp(0.0, 100.0) as u32));
        if scheduled.get() {
            return;
        }
        scheduled.set(true);
        let pending = pending.clone();
        let scheduled = scheduled.clone();
        let status = status.clone();
        let applying = applying.clone();
        let last = last.clone();
        let state = state.clone();
        let scale = scale.clone();
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            scheduled.set(false);
            let Some(percent) = pending.take() else {
                return;
            };
            let status = status.clone();
            let applying = applying.clone();
            let last = last.clone();
            let state = state.clone();
            let scale = scale.clone();
            background(
                move || run_wpctl(&["set-volume", target, &format!("{percent}%")]),
                move |result| match result {
                    Ok(_) => last.set(VolumeState {
                        volume: f64::from(percent) / 100.0,
                        ..last.get()
                    }),
                    Err(err) => {
                        applying.set(true);
                        scale.set_value(volume_percent(last.get().volume));
                        applying.set(false);
                        status.set_subtitle(&err);
                        state.borrow_mut().last_error = Some(err);
                        refresh_sound(&state);
                    }
                },
            );
        });
    });
}

fn wire_mute(
    switch: &adw::SwitchRow,
    target: &'static str,
    status: &adw::ActionRow,
    applying: &Rc<Cell<bool>>,
    last: &Rc<Cell<VolumeState>>,
    state: &Rc<RefCell<SoundState>>,
) {
    let applying = applying.clone();
    let status = status.clone();
    let last = last.clone();
    let state = state.clone();
    switch.connect_active_notify(move |switch| {
        if applying.get() {
            return;
        }
        let active = switch.is_active();
        let arg = if active { "1" } else { "0" };
        let status = status.clone();
        let applying = applying.clone();
        let last = last.clone();
        let state = state.clone();
        let switch = switch.clone();
        background(
            move || run_wpctl(&["set-mute", target, arg]),
            move |result| match result {
                Ok(_) => last.set(VolumeState {
                    muted: active,
                    ..last.get()
                }),
                Err(err) => {
                    applying.set(true);
                    switch.set_active(last.get().muted);
                    applying.set(false);
                    status.set_subtitle(&err);
                    state.borrow_mut().last_error = Some(err);
                    refresh_sound(&state);
                }
            },
        );
    });
}

fn volume_row(scale: &gtk::Scale) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title("Volume");
    scale.set_value_pos(gtk::PositionType::Right);
    scale.set_hexpand(true);
    scale.set_width_request(220);
    scale.set_sensitive(false);
    row.add_suffix(scale);
    row
}

fn sound_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let output_group = adw::PreferencesGroup::new();
    output_group.set_title("Output");
    // No AdwToastOverlay in the settings window, so wpctl errors land in
    // this inline status row (same as Bluetooth).
    let status = adw::ActionRow::new();
    status.set_title("Status");
    status.set_subtitle("Loading...");
    output_group.add(&status);
    let no_server = adw::ActionRow::new();
    no_server.set_title("No audio server");
    no_server.set_subtitle("PipeWire is not running or wpctl is not installed");
    no_server.set_visible(false);
    output_group.add(&no_server);
    let output_name = adw::ActionRow::new();
    output_name.set_title("Default output");
    output_name.set_subtitle("Querying...");
    output_group.add(&output_name);
    let output_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 5.0);
    let output_volume_row = volume_row(&output_scale);
    output_group.add(&output_volume_row);
    let output_mute = adw::SwitchRow::new();
    output_mute.set_title("Mute");
    output_mute.set_sensitive(false);
    output_group.add(&output_mute);
    let refresh_row = adw::ActionRow::new();
    refresh_row.set_title("Refresh");
    refresh_row.set_subtitle("Re-read audio devices and volume");
    let refresh_button = gtk::Button::with_label("Refresh");
    refresh_button.set_valign(gtk::Align::Center);
    refresh_row.add_suffix(&refresh_button);
    output_group.add(&refresh_row);
    page.add(&output_group);

    let input_group = adw::PreferencesGroup::new();
    input_group.set_title("Input");
    let input_scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 5.0);
    let input_volume_row = volume_row(&input_scale);
    input_group.add(&input_volume_row);
    let input_mute = adw::SwitchRow::new();
    input_mute.set_title("Mute");
    input_mute.set_sensitive(false);
    input_group.add(&input_mute);
    page.add(&input_group);

    let stream_group = adw::PreferencesGroup::new();
    stream_group.set_title("Applications");
    let no_streams = adw::ActionRow::new();
    no_streams.set_title("No application streams");
    no_streams.set_subtitle("Audio from apps will appear here");
    no_streams.set_visible(false);
    stream_group.add(&no_streams);
    page.add(&stream_group);

    let state = Rc::new(RefCell::new(SoundState {
        status: status.clone(),
        no_server,
        output_name,
        output_volume_row,
        output_scale: output_scale.clone(),
        output_mute: output_mute.clone(),
        output_group: output_group.clone(),
        output_rows: Vec::new(),
        input_scale: input_scale.clone(),
        input_mute: input_mute.clone(),
        input_group,
        input_rows: Vec::new(),
        stream_group,
        stream_rows: Vec::new(),
        no_streams,
        applying: Rc::new(Cell::new(false)),
        busy: Rc::new(Cell::new(false)),
        last_error: None,
        output_last: Rc::new(Cell::new(VolumeState::default())),
        input_last: Rc::new(Cell::new(VolumeState::default())),
    }));
    {
        let state_ref = state.borrow();
        let applying = state_ref.applying.clone();
        let output_last = state_ref.output_last.clone();
        let input_last = state_ref.input_last.clone();
        drop(state_ref);
        wire_volume(
            &output_scale,
            "@DEFAULT_AUDIO_SINK@",
            &status,
            &applying,
            &output_last,
            &state,
        );
        wire_mute(
            &output_mute,
            "@DEFAULT_AUDIO_SINK@",
            &status,
            &applying,
            &output_last,
            &state,
        );
        wire_volume(
            &input_scale,
            "@DEFAULT_AUDIO_SOURCE@",
            &status,
            &applying,
            &input_last,
            &state,
        );
        wire_mute(
            &input_mute,
            "@DEFAULT_AUDIO_SOURCE@",
            &status,
            &applying,
            &input_last,
            &state,
        );
    }
    {
        let state = state.clone();
        refresh_button.connect_clicked(move |_| {
            state.borrow_mut().last_error = None;
            refresh_sound(&state);
        });
    }
    refresh_sound(&state);
    // The widget closures keep the state alive; the page groups hold the
    // row widgets for the window's lifetime.
    page
}

// ---------------------------------------------------------- system pages

/// `/etc/bulba`, or `$BULBA_ETC` for tests and screenshot fixtures.
fn etc_path(name: &str) -> std::path::PathBuf {
    let dir = std::env::var_os("BULBA_ETC")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/etc/bulba"));
    dir.join(name)
}

fn command_in_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}

fn run_command(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|err| format!("cannot run {program}: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr = stderr.trim();
        return Err(if stderr.is_empty() {
            format!("{program} exited with {}", output.status)
        } else {
            stderr.to_string()
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

fn run_command_with_input(program: &str, args: &[&str], input: &str) -> Result<String, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("cannot run {program}: {err}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input.as_bytes())
            .map_err(|err| format!("cannot write to {program}: {err}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| format!("{program} failed: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("{program} exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// KEY=VALUE lines from a shell-sourced config; comments and blanks skipped.
fn parse_key_values(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let (key, value) = line.split_once('=')?;
            Some((
                key.trim().to_string(),
                value.trim().trim_matches('"').to_string(),
            ))
        })
        .collect()
}

/// Read-only info row: a title plus a trailing value label.
struct ValueRow {
    row: adw::ActionRow,
    value: gtk::Label,
}

impl ValueRow {
    fn new(title: &str) -> Self {
        let row = adw::ActionRow::new();
        row.set_title(title);
        let value = gtk::Label::new(None);
        value.add_css_class("dim-label");
        value.set_ellipsize(gtk::pango::EllipsizeMode::End);
        value.set_max_width_chars(42);
        row.add_suffix(&value);
        Self { row, value }
    }

    fn set(&self, text: &str) {
        self.value.set_text(text);
        self.row.set_visible(!text.is_empty());
    }
}

// --------------------------------------------------------------- network

/// Split one `nmcli -t` line: `\:` and `\\` are escapes, `:` separates.
fn terse_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            field.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            ':' => fields.push(std::mem::take(&mut field)),
            _ => field.push(ch),
        }
    }
    fields.push(field);
    fields
}

#[derive(Debug, Clone, PartialEq)]
struct NmGeneral {
    wifi_enabled: bool,
    state: String,
}

/// `nmcli -t -f WIFI,STATE general` prints `enabled:connected`.
fn parse_nm_general(text: &str) -> Result<NmGeneral, String> {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .ok_or_else(|| "NetworkManager returned no state".to_string())?;
    let fields = terse_fields(line);
    let wifi = fields.first().map(String::as_str).unwrap_or_default();
    let state = fields.get(1).cloned().unwrap_or_default();
    if wifi.is_empty() || state.is_empty() {
        return Err(format!("unexpected NetworkManager reply: {}", line.trim()));
    }
    Ok(NmGeneral {
        wifi_enabled: wifi == "enabled",
        state,
    })
}

fn network_status_text(general: &NmGeneral) -> String {
    format!(
        "Wi-Fi {} \u{b7} NetworkManager {}",
        if general.wifi_enabled { "on" } else { "off" },
        general.state
    )
}

#[derive(Debug, Clone, PartialEq)]
struct WifiNetwork {
    ssid: String,
    signal: u8,
    security: String,
    in_use: bool,
}

/// `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY device wifi list`.
/// Duplicate SSIDs (one per BSSID) collapse to the strongest entry.
fn parse_wifi_list(text: &str) -> Vec<WifiNetwork> {
    let mut networks: Vec<WifiNetwork> = Vec::new();
    for line in text.lines() {
        let fields = terse_fields(line);
        if fields.len() < 4 {
            continue;
        }
        let ssid = fields[1].trim().to_string();
        if ssid.is_empty() {
            continue;
        }
        let network = WifiNetwork {
            ssid,
            signal: fields[2].trim().parse().unwrap_or(0),
            security: fields[3].trim().to_string(),
            in_use: fields[0].trim() == "*",
        };
        match networks.iter_mut().find(|known| known.ssid == network.ssid) {
            Some(known) => {
                known.in_use |= network.in_use;
                if network.signal > known.signal {
                    known.signal = network.signal;
                    known.security = network.security;
                }
            }
            None => networks.push(network),
        }
    }
    networks.sort_by(|a, b| {
        b.in_use
            .cmp(&a.in_use)
            .then(b.signal.cmp(&a.signal))
            .then(a.ssid.cmp(&b.ssid))
    });
    networks
}

fn wifi_network_subtitle(network: &WifiNetwork) -> String {
    let security = if network.security.is_empty() {
        "Open"
    } else {
        network.security.as_str()
    };
    let mut parts = vec![format!("Signal {}%", network.signal), security.to_string()];
    if network.in_use {
        parts.push("Connected".to_string());
    }
    parts.join(" \u{b7} ")
}

struct WifiRowWidgets {
    row: adw::ActionRow,
    button: gtk::Button,
    ssid: Rc<RefCell<String>>,
    secured: Rc<Cell<bool>>,
}

struct NetworkState {
    wifi: adw::SwitchRow,
    status: adw::ActionRow,
    list: adw::PreferencesGroup,
    empty: adw::ActionRow,
    rows: Vec<WifiRowWidgets>,
    applying: Rc<Cell<bool>>,
    last_error: Option<String>,
}

struct NetworkSnapshot {
    general: Result<NmGeneral, String>,
    networks: Vec<WifiNetwork>,
}

/// Background thread only: never call from a GTK callback.
fn fetch_network_snapshot() -> NetworkSnapshot {
    let general = run_command("nmcli", &["-t", "-f", "WIFI,STATE", "general"])
        .and_then(|text| parse_nm_general(&text));
    let networks = run_command(
        "nmcli",
        &[
            "-t",
            "-f",
            "IN-USE,SSID,SIGNAL,SECURITY",
            "device",
            "wifi",
            "list",
        ],
    )
    .map(|text| parse_wifi_list(&text))
    .unwrap_or_default();
    NetworkSnapshot { general, networks }
}

fn make_wifi_row(state: &Rc<RefCell<NetworkState>>) -> WifiRowWidgets {
    let row = adw::ActionRow::new();
    let button = gtk::Button::with_label("Connect");
    button.set_valign(gtk::Align::Center);
    let ssid = Rc::new(RefCell::new(String::new()));
    let secured = Rc::new(Cell::new(false));
    {
        let state = state.clone();
        let ssid = ssid.clone();
        let secured = secured.clone();
        button.connect_clicked(move |button| {
            let ssid = ssid.borrow().clone();
            if ssid.is_empty() {
                return;
            }
            if secured.get() {
                let window = button
                    .root()
                    .and_then(|root| root.downcast::<gtk::Window>().ok());
                prompt_wifi_password(&state, &ssid, window.as_ref());
            } else {
                connect_wifi(&state, &ssid, None);
            }
        });
    }
    row.add_suffix(&button);
    WifiRowWidgets {
        row,
        button,
        ssid,
        secured,
    }
}

fn prompt_wifi_password(
    state: &Rc<RefCell<NetworkState>>,
    ssid: &str,
    parent: Option<&gtk::Window>,
) {
    let dialog = adw::MessageDialog::new(
        parent,
        Some(&format!("Connect to {ssid}")),
        Some("Enter the Wi-Fi password."),
    );
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("connect", "Connect");
    dialog.set_response_appearance("connect", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("connect"));
    let entry = gtk::PasswordEntry::new();
    entry.set_activates_default(true);
    entry.set_margin_top(12);
    entry.set_margin_bottom(12);
    entry.set_margin_start(12);
    entry.set_margin_end(12);
    dialog.set_extra_child(Some(&entry));
    let state = state.clone();
    let ssid = ssid.to_string();
    dialog.connect_response(None, move |dialog, response| {
        if response == "connect" {
            let password = entry.text().to_string();
            if password.is_empty() {
                state
                    .borrow()
                    .status
                    .set_subtitle("Wi-Fi password is empty");
            } else {
                connect_wifi(&state, &ssid, Some(&password));
            }
        }
        dialog.close();
    });
    dialog.present();
}

fn connect_wifi(state: &Rc<RefCell<NetworkState>>, ssid: &str, password: Option<&str>) {
    let ssid = ssid.to_string();
    let password = password.map(str::to_string);
    state
        .borrow()
        .status
        .set_subtitle(&format!("Connecting to {ssid}..."));
    let state_done = state.clone();
    background(
        move || {
            let mut args: Vec<String> = vec![
                "device".to_string(),
                "wifi".to_string(),
                "connect".to_string(),
                ssid,
            ];
            if let Some(password) = password {
                args.push("password".to_string());
                args.push(password);
            }
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            run_command("nmcli", &args)
        },
        move |result| {
            if let Err(err) = result {
                state_done
                    .borrow_mut()
                    .last_error
                    .replace(format!("Wi-Fi connect failed: {err}"));
            }
            refresh_network(&state_done);
        },
    );
}

fn apply_network_snapshot(state: &Rc<RefCell<NetworkState>>, snapshot: NetworkSnapshot) {
    let NetworkSnapshot { general, networks } = snapshot;
    let state_rc = state.clone();
    let mut state = state.borrow_mut();
    let wifi_on = matches!(&general, Ok(general) if general.wifi_enabled);
    match &general {
        Ok(general) => {
            state.applying.set(true);
            state.wifi.set_active(general.wifi_enabled);
            state.applying.set(false);
            state.wifi.set_sensitive(true);
        }
        Err(_) => state.wifi.set_sensitive(false),
    }
    if let Some(error) = state.last_error.take() {
        state.status.set_subtitle(&error);
    } else {
        match &general {
            Ok(general) => state.status.set_subtitle(&network_status_text(general)),
            Err(err) => state
                .status
                .set_subtitle(&format!("NetworkManager unavailable: {err}")),
        }
    }
    while state.rows.len() < networks.len() {
        let widgets = make_wifi_row(&state_rc);
        state.list.add(&widgets.row);
        state.rows.push(widgets);
    }
    for (index, network) in networks.iter().enumerate() {
        let widgets = &state.rows[index];
        *widgets.ssid.borrow_mut() = network.ssid.clone();
        widgets.secured.set(!network.security.is_empty());
        widgets.row.set_title(&network.ssid);
        widgets.row.set_subtitle(&wifi_network_subtitle(network));
        widgets.row.set_visible(true);
        widgets.button.set_label(if network.in_use {
            "Connected"
        } else {
            "Connect"
        });
        widgets.button.set_sensitive(!network.in_use);
    }
    for widgets in state.rows.iter().skip(networks.len()) {
        widgets.row.set_visible(false);
    }
    state.empty.set_visible(networks.is_empty());
    state.empty.set_subtitle(if wifi_on {
        "No networks found; scan again"
    } else {
        "Wi-Fi is off; turn it on to list networks"
    });
}

fn refresh_network(state: &Rc<RefCell<NetworkState>>) {
    let state_done = state.clone();
    background(fetch_network_snapshot, move |snapshot| {
        apply_network_snapshot(&state_done, snapshot);
    });
}

fn network_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let wifi_group = adw::PreferencesGroup::new();
    wifi_group.set_title("Wi-Fi");
    let status = adw::ActionRow::new();
    status.set_title("Status");
    status.set_subtitle("Reading NetworkManager...");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_valign(gtk::Align::Center);
    status.add_suffix(&refresh);
    wifi_group.add(&status);

    let wifi = adw::SwitchRow::new();
    wifi.set_title("Wi-Fi");
    wifi.set_subtitle("Wireless radio; nearby networks are listed below when on");
    wifi.set_sensitive(false);
    wifi_group.add(&wifi);

    let empty = adw::ActionRow::new();
    empty.set_title("No Wi-Fi networks");
    empty.set_subtitle("Scan again when the radio is on");
    let scan = gtk::Button::with_label("Scan");
    scan.set_valign(gtk::Align::Center);
    empty.add_suffix(&scan);
    empty.set_visible(false);
    wifi_group.add(&empty);
    page.add(&wifi_group);

    let list = adw::PreferencesGroup::new();
    list.set_title("Available networks");
    page.add(&list);

    let state = Rc::new(RefCell::new(NetworkState {
        wifi: wifi.clone(),
        status,
        list,
        empty,
        rows: Vec::new(),
        applying: Rc::new(Cell::new(false)),
        last_error: None,
    }));

    {
        let applying = state.borrow().applying.clone();
        let state = state.clone();
        wifi.connect_active_notify(move |row| {
            if applying.get() {
                return;
            }
            let on = row.is_active();
            row.set_sensitive(false);
            let state_done = state.clone();
            background(
                move || run_command("nmcli", &["radio", "wifi", if on { "on" } else { "off" }]),
                move |result| {
                    if let Err(err) = result {
                        state_done
                            .borrow_mut()
                            .last_error
                            .replace(format!("Wi-Fi radio change failed: {err}"));
                    }
                    refresh_network(&state_done);
                },
            );
        });
    }
    {
        let state = state.clone();
        refresh.connect_clicked(move |_| refresh_network(&state));
    }
    {
        let state = state.clone();
        scan.connect_clicked(move |_| {
            let state_done = state.clone();
            background(
                || run_command("nmcli", &["device", "wifi", "rescan"]),
                move |result| {
                    if let Err(err) = result {
                        state_done
                            .borrow_mut()
                            .last_error
                            .replace(format!("Wi-Fi scan failed: {err}"));
                    }
                    refresh_network(&state_done);
                },
            );
        });
    }
    refresh_network(&state);
    page
}

// ----------------------------------------------------------------- power

#[derive(Debug, Clone, Default, PartialEq)]
struct BatteryInfo {
    present: bool,
    capacity: u8,
    status: String,
}

fn parse_battery(capacity: &str, status: &str) -> BatteryInfo {
    BatteryInfo {
        present: true,
        capacity: capacity
            .trim()
            .parse::<u8>()
            .map(|value| value.min(100))
            .unwrap_or(0),
        status: status.trim().to_string(),
    }
}

fn battery_summary(info: &BatteryInfo) -> String {
    if !info.present {
        return "No battery detected (desktop or AC power)".to_string();
    }
    let state = match info.status.as_str() {
        "Charging" => "charging",
        "Discharging" => "on battery",
        "Full" => "full",
        "Not charging" => "not charging",
        "" => "state unknown",
        other => other,
    };
    format!("{}% \u{b7} {state}", info.capacity)
}

fn battery_icon(info: &BatteryInfo) -> &'static str {
    if !info.present {
        return "battery-symbolic";
    }
    if info.status == "Charging" {
        return "battery-good-charging-symbolic";
    }
    match info.capacity {
        0..=10 => "battery-empty-symbolic",
        11..=30 => "battery-low-symbolic",
        31..=70 => "battery-good-symbolic",
        _ => "battery-full-symbolic",
    }
}

fn read_battery() -> BatteryInfo {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return BatteryInfo::default();
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("BAT") {
            continue;
        }
        let capacity = fs::read_to_string(entry.path().join("capacity")).unwrap_or_default();
        let status = fs::read_to_string(entry.path().join("status")).unwrap_or_default();
        return parse_battery(&capacity, &status);
    }
    BatteryInfo::default()
}

const POWER_PROFILES: [&str; 3] = ["performance", "balanced", "powersave"];

fn power_profile_label(profile: &str) -> &'static str {
    match profile {
        "performance" => "Performance",
        "balanced" => "Balanced",
        "powersave" => "Power Saver",
        _ => "Auto",
    }
}

fn power_profile_selection(profile: &str) -> u32 {
    match profile {
        "performance" => 0,
        "balanced" => 1,
        "powersave" => 2,
        _ => 1,
    }
}

/// `bulba-power` records the mode it applied in /run/bulba-power; power.conf
/// is the boot-time default. The script has no --status flag.
fn current_power_profile() -> String {
    if let Ok(mode) = fs::read_to_string("/run/bulba-power") {
        let mode = mode.trim();
        if !mode.is_empty() {
            return mode.to_string();
        }
    }
    if let Ok(text) = fs::read_to_string(etc_path("power.conf")) {
        if let Some((_, value)) = parse_key_values(&text)
            .into_iter()
            .find(|(key, _)| key == "PROFILE")
        {
            return value;
        }
    }
    "auto".to_string()
}

fn sleep_label(key: &str) -> &str {
    match key {
        "MEM_SLEEP" => "Suspend mode",
        "HIBERNATE_DELAY" => "Hibernate delay",
        other => other,
    }
}

struct PowerState {
    battery: adw::ActionRow,
    battery_icon: gtk::Image,
    combo: Option<adw::ComboRow>,
    profile_value: Option<gtk::Label>,
    status: adw::ActionRow,
    sleep_group: adw::PreferencesGroup,
    sleep_rows: Vec<ValueRow>,
}

fn set_sleep_entries(state: &mut PowerState, entries: &[(String, String)]) {
    while state.sleep_rows.len() < entries.len() {
        let row = ValueRow::new("");
        state.sleep_group.add(&row.row);
        state.sleep_rows.push(row);
    }
    for (index, (key, value)) in entries.iter().enumerate() {
        let row = &state.sleep_rows[index];
        row.row.set_title(sleep_label(key));
        row.set(value);
    }
    for row in state.sleep_rows.iter().skip(entries.len()) {
        row.row.set_visible(false);
    }
}

fn refresh_power(state: &Rc<RefCell<PowerState>>) {
    let battery = read_battery();
    let profile = current_power_profile();
    let sleep = fs::read_to_string(etc_path("sleep.conf"))
        .map(|text| parse_key_values(&text))
        .unwrap_or_default();
    let mut state = state.borrow_mut();
    state.battery.set_subtitle(&battery_summary(&battery));
    state
        .battery_icon
        .set_icon_name(Some(battery_icon(&battery)));
    state.status.set_subtitle(&format!(
        "Active profile: {}",
        power_profile_label(&profile)
    ));
    if let Some(combo) = &state.combo {
        combo.set_selected(power_profile_selection(&profile));
    }
    if let Some(value) = &state.profile_value {
        value.set_text(power_profile_label(&profile));
    }
    set_sleep_entries(&mut state, &sleep);
}

fn power_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let battery_group = adw::PreferencesGroup::new();
    battery_group.set_title("Battery");
    let battery = adw::ActionRow::new();
    battery.set_title("Battery");
    battery.set_subtitle("Reading...");
    let battery_icon = gtk::Image::from_icon_name("battery-symbolic");
    battery.add_suffix(&battery_icon);
    battery_group.add(&battery);
    page.add(&battery_group);

    let profile_group = adw::PreferencesGroup::new();
    profile_group.set_title("Power profile");
    let status = adw::ActionRow::new();
    status.set_title("Status");
    status.set_subtitle("Reading...");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_valign(gtk::Align::Center);
    status.add_suffix(&refresh);
    profile_group.add(&status);

    let mut apply_button = None;
    let (combo, profile_value) = if command_in_path("pkexec") {
        let combo = adw::ComboRow::new();
        combo.set_title("Profile");
        combo.set_subtitle("CPU governor, platform profile, PCIe ASPM and Wi-Fi/HDA power");
        combo.set_model(Some(&gtk::StringList::new(&[
            "Performance",
            "Balanced",
            "Power Saver",
        ])));
        let apply = gtk::Button::with_label("Apply");
        apply.set_valign(gtk::Align::Center);
        combo.add_suffix(&apply);
        profile_group.add(&combo);
        apply_button = Some(apply);
        (Some(combo), None)
    } else {
        let row = adw::ActionRow::new();
        row.set_title("Profile");
        row.set_subtitle(
            "Managed by bulba-power; no polkit agent in this session, so it cannot be changed here",
        );
        let value = gtk::Label::new(Some("Auto"));
        value.add_css_class("dim-label");
        row.add_suffix(&value);
        profile_group.add(&row);
        (None, Some(value))
    };
    page.add(&profile_group);

    let sleep_group = adw::PreferencesGroup::new();
    sleep_group.set_title("Sleep");
    let sleep_note = adw::ActionRow::new();
    sleep_note.set_title("Sleep policy");
    sleep_note.set_subtitle("Read from /etc/bulba/sleep.conf; applied by bulba-sleep at suspend");
    let read_only = gtk::Label::new(Some("Read-only"));
    read_only.add_css_class("dim-label");
    sleep_note.add_suffix(&read_only);
    sleep_group.add(&sleep_note);
    page.add(&sleep_group);

    let state = Rc::new(RefCell::new(PowerState {
        battery,
        battery_icon,
        combo: combo.clone(),
        profile_value,
        status,
        sleep_group,
        sleep_rows: Vec::new(),
    }));

    if let (Some(combo), Some(apply)) = (combo, apply_button) {
        let state = state.clone();
        apply.connect_clicked(move |_| {
            let Some(mode) = POWER_PROFILES.get(combo.selected() as usize).copied() else {
                return;
            };
            state
                .borrow()
                .status
                .set_subtitle(&format!("Applying {mode}..."));
            let state_done = state.clone();
            background(
                move || run_command("pkexec", &["bulba-power", mode]),
                move |result| match result {
                    Ok(_) => refresh_power(&state_done),
                    Err(err) => state_done
                        .borrow()
                        .status
                        .set_subtitle(&format!("bulba-power failed: {err}")),
                },
            );
        });
    }
    {
        let state = state.clone();
        refresh.connect_clicked(move |_| refresh_power(&state));
    }
    refresh_power(&state);
    page
}

// -------------------------------------------------------------- keyboard

/// Layouts from the `! layout` section of evdev.lst, first column, unique.
fn parse_evdev_layouts(text: &str) -> Vec<(String, String)> {
    let mut layouts: Vec<(String, String)> = Vec::new();
    let mut in_layout = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('!') {
            in_layout = trimmed == "! layout";
            continue;
        }
        if !in_layout || trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let code = parts.next().unwrap_or_default();
        let description = parts.next().unwrap_or("").trim();
        if code.is_empty() || layouts.iter().any(|(known, _)| known == code) {
            continue;
        }
        layouts.push((code.to_string(), description.to_string()));
    }
    layouts
}

/// The session sources /etc/bulba/keyboard.conf; accept the shell keys a
/// generated file may use for the layout.
fn parse_keyboard_conf(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'');
        if !value.is_empty() && matches!(key.trim(), "XKB_DEFAULT_LAYOUT" | "KEYMAP" | "LAYOUT") {
            return Some(value.to_string());
        }
    }
    None
}

const EVDEV_LST: &str = "/usr/share/X11/xkb/rules/evdev.lst";

fn read_evdev_layouts() -> Result<Vec<(String, String)>, String> {
    let text =
        fs::read_to_string(EVDEV_LST).map_err(|err| format!("cannot read {EVDEV_LST}: {err}"))?;
    let layouts = parse_evdev_layouts(&text);
    if layouts.is_empty() {
        return Err(format!("no layouts in {EVDEV_LST}"));
    }
    Ok(layouts)
}

fn read_keyboard_layout() -> Option<String> {
    fs::read_to_string(etc_path("keyboard.conf"))
        .ok()
        .and_then(|text| parse_keyboard_conf(&text))
}

struct KeyboardState {
    status: adw::ActionRow,
    combo: adw::ComboRow,
    layouts: Vec<String>,
}

fn save_keyboard_layout(state: &Rc<RefCell<KeyboardState>>) {
    let (index, layouts) = {
        let state = state.borrow();
        (state.combo.selected() as usize, state.layouts.clone())
    };
    let Some(layout) = layouts.get(index) else {
        state.borrow().status.set_subtitle("Select a layout first");
        return;
    };
    let layout = layout.clone();
    let content = format!("XKB_DEFAULT_LAYOUT={layout}\n");
    let path = etc_path("keyboard.conf");
    if command_in_path("pkexec") {
        state
            .borrow()
            .status
            .set_subtitle("Waiting for administrator authentication...");
        let path_arg = path.to_string_lossy().to_string();
        let state_done = state.clone();
        background(
            move || run_command_with_input("pkexec", &["tee", path_arg.as_str()], &content),
            move |result| {
                let state = state_done.borrow();
                match result {
                    Ok(_) => state
                        .status
                        .set_subtitle(&format!("Saved {layout}; applies at next login")),
                    Err(err) => state
                        .status
                        .set_subtitle(&format!("Cannot save keyboard layout: {err}")),
                }
            },
        );
    } else {
        let message = match fs::write(&path, &content) {
            Ok(()) => format!("Saved {layout}; applies at next login"),
            Err(err) => format!(
                "Cannot write {}: {err}; managed by root (no polkit agent)",
                path.display()
            ),
        };
        state.borrow().status.set_subtitle(&message);
    }
}

fn keyboard_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title("Keyboard layout");

    let status = adw::ActionRow::new();
    status.set_title("Status");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_valign(gtk::Align::Center);
    status.add_suffix(&refresh);
    group.add(&status);

    let combo = adw::ComboRow::new();
    combo.set_title("Layout");
    combo.set_subtitle("Session layout; bulba-session reads /etc/bulba/keyboard.conf at login");
    group.add(&combo);

    let apply = gtk::Button::with_label("Apply");
    apply.set_valign(gtk::Align::Center);
    combo.add_suffix(&apply);
    page.add(&group);

    let layouts = match read_evdev_layouts() {
        Ok(layouts) => {
            let labels: Vec<String> = layouts
                .iter()
                .map(|(code, description)| {
                    if description.is_empty() {
                        code.clone()
                    } else {
                        format!("{description} ({code})")
                    }
                })
                .collect();
            let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            combo.set_model(Some(&gtk::StringList::new(&refs)));
            let current = read_keyboard_layout();
            if let Some(index) = current
                .as_deref()
                .and_then(|current| layouts.iter().position(|(code, _)| code == current))
            {
                combo.set_selected(index as u32);
            } else {
                combo.set_selected(gtk::INVALID_LIST_POSITION);
            }
            status.set_subtitle(&match current {
                Some(layout) => format!("Current: {layout}; applies at next login"),
                None => "No /etc/bulba/keyboard.conf; the session default is in effect".to_string(),
            });
            apply.set_sensitive(true);
            layouts.into_iter().map(|(code, _)| code).collect()
        }
        Err(err) => {
            status.set_subtitle(&err);
            combo.set_sensitive(false);
            apply.set_sensitive(false);
            Vec::new()
        }
    };

    let state = Rc::new(RefCell::new(KeyboardState {
        status,
        combo,
        layouts,
    }));
    {
        let state = state.clone();
        apply.connect_clicked(move |_| save_keyboard_layout(&state));
    }
    {
        let state = state.clone();
        refresh.connect_clicked(move |_| {
            let state = state.borrow();
            let current = read_keyboard_layout();
            if let Some(index) = current
                .as_deref()
                .and_then(|current| state.layouts.iter().position(|code| code == current))
            {
                state.combo.set_selected(index as u32);
            }
            state.status.set_subtitle(&match current {
                Some(layout) => format!("Current: {layout}; applies at next login"),
                None => "No /etc/bulba/keyboard.conf; the session default is in effect".to_string(),
            });
        });
    }
    page
}

// -------------------------------------------------------------- accounts

#[derive(Debug, Clone, PartialEq)]
struct PasswdEntry {
    name: String,
    gecos: String,
    home: String,
    shell: String,
}

fn parse_passwd_entry(line: &str) -> Option<PasswdEntry> {
    let fields: Vec<&str> = line.trim().split(':').collect();
    if fields.len() < 7 || fields[0].is_empty() {
        return None;
    }
    Some(PasswdEntry {
        name: fields[0].to_string(),
        gecos: fields[4].to_string(),
        home: fields[5].to_string(),
        shell: fields[6].to_string(),
    })
}

/// `passwd -S`: `user P 2026-01-02 0 99999 7 -1`.
fn parse_passwd_status(text: &str) -> Option<String> {
    let mut fields = text.split_whitespace();
    let _user = fields.next()?;
    let status = fields.next()?.chars().next()?;
    let changed = fields.next().unwrap_or("-");
    let label = match status {
        'P' => "Set",
        'N' => "Empty",
        'L' => "Locked",
        _ => "Unknown",
    };
    Some(format!("{label} \u{b7} last changed {changed}"))
}

struct AccountSnapshot {
    user: String,
    entry: Option<PasswdEntry>,
    password: Option<String>,
    error: Option<String>,
}

/// Background thread only: never call from a GTK callback.
fn fetch_account_snapshot() -> AccountSnapshot {
    let user = match run_command("whoami", &[]) {
        Ok(user) => user.trim().to_string(),
        Err(_) => std::env::var("USER").unwrap_or_else(|_| "unknown".to_string()),
    };
    let mut snapshot = AccountSnapshot {
        user: user.clone(),
        entry: None,
        password: None,
        error: None,
    };
    match run_command("getent", &["passwd", user.as_str()]) {
        Ok(text) => snapshot.entry = parse_passwd_entry(text.lines().next().unwrap_or_default()),
        Err(err) => snapshot.error = Some(err),
    }
    match run_command("passwd", &["-S", user.as_str()]) {
        Ok(text) => snapshot.password = parse_passwd_status(&text),
        Err(err) => {
            snapshot.error.get_or_insert(err);
        }
    }
    snapshot
}

struct AccountState {
    status: adw::ActionRow,
    user: ValueRow,
    full_name: ValueRow,
    home: ValueRow,
    shell: ValueRow,
    password: ValueRow,
}

fn refresh_account(state: &Rc<RefCell<AccountState>>) {
    let state_done = state.clone();
    background(fetch_account_snapshot, move |snapshot| {
        let state = state_done.borrow();
        state.user.set(&snapshot.user);
        if let Some(entry) = &snapshot.entry {
            let full_name = entry.gecos.split(',').next().unwrap_or_default().trim();
            state
                .full_name
                .set(if full_name.is_empty() { "-" } else { full_name });
            state.home.set(&entry.home);
            state.shell.set(&entry.shell);
        }
        state
            .password
            .set(snapshot.password.as_deref().unwrap_or("Unknown"));
        state.status.set_subtitle(&match &snapshot.error {
            Some(err) => format!("Account information incomplete: {err}"),
            None => format!("Signed in as {}", snapshot.user),
        });
    });
}

fn accounts_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let account_group = adw::PreferencesGroup::new();
    account_group.set_title("Account");
    let status = adw::ActionRow::new();
    status.set_title("Status");
    status.set_subtitle("Reading account information...");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_valign(gtk::Align::Center);
    status.add_suffix(&refresh);
    account_group.add(&status);
    let user = ValueRow::new("User name");
    let full_name = ValueRow::new("Full name");
    let home = ValueRow::new("Home");
    let shell = ValueRow::new("Shell");
    for row in [&user, &full_name, &home, &shell] {
        account_group.add(&row.row);
    }
    page.add(&account_group);

    let password_group = adw::PreferencesGroup::new();
    password_group.set_title("Password");
    let password = ValueRow::new("Password");
    password_group.add(&password.row);
    let note = adw::ActionRow::new();
    note.set_title("Change password");
    note.set_subtitle("Handled by the first-run wizard (OOBE); this session has no polkit agent");
    let lock = gtk::Image::from_icon_name("system-lock-screen-symbolic");
    note.add_suffix(&lock);
    password_group.add(&note);
    page.add(&password_group);

    let state = Rc::new(RefCell::new(AccountState {
        status,
        user,
        full_name,
        home,
        shell,
        password,
    }));
    {
        let state = state.clone();
        refresh.connect_clicked(move |_| refresh_account(&state));
    }
    refresh_account(&state);
    page
}

// ----------------------------------------------------------- date & time

#[derive(Debug, Clone, Default, PartialEq)]
struct TimeStatus {
    local_time: String,
    time_zone: String,
    ntp_service: String,
    synchronized: String,
    rtc_local: String,
}

fn parse_timedatectl(text: &str) -> TimeStatus {
    let mut status = TimeStatus::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().to_string();
        match key.trim() {
            "Local time" => status.local_time = value,
            "Time zone" => status.time_zone = value,
            "NTP service" => status.ntp_service = value,
            "System clock synchronized" => status.synchronized = value,
            "RTC in local TZ" => status.rtc_local = value,
            _ => {}
        }
    }
    status
}

fn fetch_time_status() -> Result<TimeStatus, String> {
    let output = run_command("timedatectl", &["status"])?;
    let status = parse_timedatectl(&output);
    if status.local_time.is_empty() && status.time_zone.is_empty() {
        return Err(format!("unexpected timedatectl output: {}", output.trim()));
    }
    Ok(status)
}

struct TimeState {
    status: adw::ActionRow,
    local: ValueRow,
    zone: ValueRow,
    ntp: ValueRow,
    synchronized: ValueRow,
    rtc: ValueRow,
}

fn refresh_time(state: &Rc<RefCell<TimeState>>) {
    let state_done = state.clone();
    background(fetch_time_status, move |result| {
        let state = state_done.borrow();
        match result {
            Ok(status) => {
                state.status.set_subtitle("Live from timedatectl");
                state.local.set(&status.local_time);
                state.zone.set(&status.time_zone);
                state.ntp.set(&status.ntp_service);
                state.synchronized.set(&status.synchronized);
                state.rtc.set(&status.rtc_local);
            }
            Err(err) => state
                .status
                .set_subtitle(&format!("timedatectl unavailable: {err}")),
        }
    });
}

fn datetime_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let group = adw::PreferencesGroup::new();
    group.set_title("Date and Time");
    let status = adw::ActionRow::new();
    status.set_title("Status");
    status.set_subtitle("Reading timedatectl...");
    let refresh = gtk::Button::with_label("Refresh");
    refresh.set_valign(gtk::Align::Center);
    status.add_suffix(&refresh);
    group.add(&status);
    let local = ValueRow::new("Local time");
    let zone = ValueRow::new("Time zone");
    let ntp = ValueRow::new("NTP service");
    let synchronized = ValueRow::new("Clock synchronized");
    let rtc = ValueRow::new("RTC in local time zone");
    for row in [&local, &zone, &ntp, &synchronized, &rtc] {
        group.add(&row.row);
    }
    page.add(&group);

    let note_group = adw::PreferencesGroup::new();
    let note = adw::ActionRow::new();
    note.set_title("Changing date, time or time zone");
    note.set_subtitle(
        "Requires administrator authentication (polkit); this session has no polkit agent, so these values are read-only",
    );
    let lock = gtk::Image::from_icon_name("system-lock-screen-symbolic");
    note.add_suffix(&lock);
    note_group.add(&note);
    page.add(&note_group);

    let state = Rc::new(RefCell::new(TimeState {
        status,
        local,
        zone,
        ntp,
        synchronized,
        rtc,
    }));
    {
        let state = state.clone();
        refresh.connect_clicked(move |_| refresh_time(&state));
    }
    refresh_time(&state);
    page
}

#[derive(Debug, Clone, PartialEq, Default)]
struct OsInfo {
    name: String,
    version: String,
    build_id: String,
}

/// Parses os-release: NAME, VERSION (falling back to VERSION_ID) and
/// BUILD_ID; quotes are stripped and comments skipped.
fn parse_os_release(text: &str) -> OsInfo {
    let mut info = OsInfo {
        name: "BulbaOS".into(),
        ..OsInfo::default()
    };
    let mut version_id = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        match key.trim() {
            "NAME" => info.name = value,
            "VERSION" => info.version = value,
            "VERSION_ID" => version_id = value,
            "BUILD_ID" => info.build_id = value,
            _ => {}
        }
    }
    if info.version.is_empty() {
        info.version = version_id;
    }
    info
}

fn read_os_release() -> OsInfo {
    for path in ["/etc/os-release", "/usr/lib/os-release"] {
        if let Ok(text) = fs::read_to_string(path) {
            return parse_os_release(&text);
        }
    }
    OsInfo {
        name: "BulbaOS".into(),
        ..OsInfo::default()
    }
}

fn kernel_release() -> String {
    Command::new("uname")
        .arg("-r")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Read-only About facts: Version, Build, Kernel, Architecture, Copyright.
fn about_rows(info: &OsInfo, kernel: &str, arch: &str) -> [(&'static str, String); 5] {
    let or_unknown = |value: &str| {
        if value.trim().is_empty() {
            "Unknown".to_string()
        } else {
            value.trim().to_string()
        }
    };
    [
        ("Version", or_unknown(&info.version)),
        ("Build", or_unknown(&info.build_id)),
        ("Kernel", or_unknown(kernel)),
        ("Architecture", or_unknown(arch)),
        ("Copyright", "© 2026 BulbaOS contributors".to_string()),
    ]
}

fn logo() -> gtk::Image {
    let bytes = include_bytes!("../../assets/icons/logo.png");
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_read(Cursor::new(bytes))
        .expect("the embedded BulbaOS logo must decode");
    let image = gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)));
    // Source PNG is 128 square with an 82x66 glyph bbox; show at true size.
    image.set_pixel_size(128);
    image
}

fn about_page() -> gtk::ScrolledWindow {
    let info = read_os_release();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let hero = gtk::Box::new(gtk::Orientation::Vertical, 6);
    hero.set_halign(gtk::Align::Center);
    hero.set_margin_top(36);
    hero.set_margin_bottom(24);
    hero.append(&logo());
    let name = gtk::Label::new(Some(&info.name));
    name.add_css_class("title-1");
    hero.append(&name);
    let tagline = gtk::Label::new(Some(
        "Bulba DE · Rust + Smithay compositor · GTK4 + libadwaita",
    ));
    tagline.add_css_class("dim-label");
    tagline.set_wrap(true);
    tagline.set_max_width_chars(52);
    tagline.set_justify(gtk::Justification::Center);
    hero.append(&tagline);
    body.append(&hero);

    let group = adw::PreferencesGroup::new();
    group.set_title("System");
    for (title, subtitle) in about_rows(&info, &kernel_release(), std::env::consts::ARCH) {
        let row = adw::ActionRow::new();
        row.set_title(title);
        row.set_subtitle(&subtitle);
        group.add(&row);
    }
    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(560);
    clamp.set_margin_start(12);
    clamp.set_margin_end(12);
    clamp.set_margin_bottom(24);
    clamp.set_child(Some(&group));
    body.append(&clamp);

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_child(Some(&body));
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll
}

fn category(title: &str, icon: &str) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_activatable(true);
    let img = gtk::Image::from_icon_name(icon);
    row.add_prefix(&img);
    row
}

fn build_page(id: &str, palette: &gtk::CssProvider) -> gtk::Widget {
    match id {
        "appearance" => appearance_page(palette).upcast(),
        "network" => network_page().upcast(),
        "bar" => bar_page().upcast(),
        "devices" => devices_page().upcast(),
        "bluetooth" => bluetooth_page().upcast(),
        "sound" => sound_page().upcast(),
        "power" => power_page().upcast(),
        "keyboard" => keyboard_page().upcast(),
        "accounts" => accounts_page().upcast(),
        "datetime" => datetime_page().upcast(),
        _ => about_page().upcast(),
    }
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("org.bulbaos.Settings")
        .build();

    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Settings")
            .default_width(980)
            .default_height(720)
            .build();

        // Accent comes from the same palette contract as the shell; the
        // provider is reloaded when the style switches light/dark.
        let palette = gtk::CssProvider::new();
        apply_palette(&palette, palette_is_light(&saved_theme_mode()));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &palette,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&adw::WindowTitle::new("Settings", "BulbaOS")));
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_decoration_layout(Some(":close"));
        }

        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search Settings"));
        search.set_margin_top(6);
        search.set_margin_bottom(6);
        search.set_margin_start(6);
        search.set_margin_end(6);

        let sidebar = gtk::ListBox::new();
        sidebar.set_selection_mode(gtk::SelectionMode::Single);
        sidebar.add_css_class("navigation-sidebar");
        let rows: Rc<Vec<gtk::ListBoxRow>> = Rc::new(
            PAGES
                .iter()
                .map(|page| category(page.title, page.icon).upcast())
                .collect(),
        );
        for row in rows.iter() {
            sidebar.append(row);
        }

        let stack = gtk::Stack::new();
        // Request only the visible page's size; otherwise the tallest page
        // (Sound) sets a 685px minimum height for the whole window.
        stack.set_vhomogeneous(false);
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        for page in PAGES {
            stack.add_titled(&build_page(page.id, &palette), Some(page.id), page.title);
        }

        let sidebar_content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        sidebar_content.append(&search);
        // A growing page list scrolls instead of raising the window minimum.
        let sidebar_scroll = gtk::ScrolledWindow::new();
        sidebar_scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        sidebar_scroll.set_vexpand(true);
        sidebar_scroll.set_child(Some(&sidebar));
        sidebar_content.append(&sidebar_scroll);

        let split = adw::NavigationSplitView::new();
        // Fill the window height; with stack.set_vhomogeneous(false) the split
        // would otherwise shrink to the visible page's natural height.
        split.set_vexpand(true);
        let side_page = adw::NavigationPage::new(&sidebar_content, "Settings");
        let content_page = adw::NavigationPage::new(&stack, PAGES[0].title);
        split.set_sidebar(Some(&side_page));
        split.set_content(Some(&content_page));

        let show_page: Rc<dyn Fn(usize)> = {
            let stack = stack.clone();
            let content_page = content_page.clone();
            Rc::new(move |index| {
                if let Some(page) = PAGES.get(index) {
                    stack.set_visible_child_name(page.id);
                    content_page.set_title(page.title);
                }
            })
        };

        // Map a sidebar row back to its page without row.index(), which is
        // -1 while the list is filtered.
        let page_of_row = {
            let rows = rows.clone();
            move |row: &gtk::ListBoxRow| rows.iter().position(|candidate| candidate == row)
        };

        {
            let page_of_row = page_of_row.clone();
            let show_page = show_page.clone();
            sidebar.connect_row_activated(move |_, row| {
                if let Some(index) = page_of_row(row) {
                    show_page(index);
                }
            });
        }
        {
            let page_of_row = page_of_row.clone();
            let search = search.clone();
            sidebar.set_filter_func(move |row| {
                page_of_row(row).is_some_and(|index| page_matches(&search.text(), &PAGES[index]))
            });
        }
        {
            let rows = rows.clone();
            let sidebar = sidebar.clone();
            let page_of_row = page_of_row.clone();
            let show_page = show_page.clone();
            search.connect_search_changed(move |entry| {
                sidebar.invalidate_filter();
                let matches = filter_pages(&entry.text(), PAGES);
                let selected = sidebar.selected_row().and_then(|row| page_of_row(&row));
                if selected.is_some_and(|index| matches.contains(&index)) {
                    return;
                }
                if let Some(&index) = matches.first() {
                    if let Some(row) = rows.get(index) {
                        sidebar.select_row(Some(row));
                        show_page(index);
                    }
                }
            });
        }
        {
            let sidebar = sidebar.clone();
            let page_of_row = page_of_row.clone();
            let show_page = show_page.clone();
            search.connect_activate(move |_| {
                if let Some(index) = sidebar.selected_row().and_then(|row| page_of_row(&row)) {
                    show_page(index);
                }
            });
        }
        {
            let sidebar = sidebar.clone();
            search.connect_stop_search(move |entry| {
                entry.set_text("");
                sidebar.grab_focus();
            });
        }
        {
            let search = search.clone();
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(move |_, key, _, modifiers| {
                if key == gtk::gdk::Key::f
                    && modifiers.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                {
                    search.grab_focus();
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            });
            window.add_controller(keys);
        }

        sidebar.select_row(sidebar.row_at_index(0).as_ref());

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&header);
        root.append(&split);
        window.set_content(Some(&root));
        window.present();
    });

    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_saved_selections() {
        assert_eq!(theme_selection("auto"), 0);
        assert_eq!(theme_selection("light"), 1);
        assert_eq!(theme_selection("dark"), 2);
        assert_eq!(theme_selection("broken"), 0);
        assert_eq!(dock_selection("overview"), 0);
        assert_eq!(dock_selection("always"), 1);
        assert_eq!(dock_selection("auto"), 2);
        assert_eq!(dock_selection("broken"), 0);
    }

    #[test]
    fn parses_display_list_reply() {
        // Mode strings are passed through verbatim (incl. the `i`
        // interlaced suffix), so display-set sends them back as-is.
        let reply = "output name=Virtual-1 key=QEMU-Virtual-Virtual-1 make=QEMU model=Virtual serial=Unknown current=1280x800@60 scale=1 vrr=false modes=3 max=1280x800@60\nmode 1280x800@60\nmode 800x600@60\nmode 1920x1080@120i\noutput name=DP-1 key=ABC123 make=Dell model=U2720Q serial=ABC123 current=3840x2160@60 scale=1.25 vrr=true modes=1 max=3840x2160@144\nmode 3840x2160@60\n";
        let outputs = parse_display_list(reply).unwrap();
        assert_eq!(outputs.len(), 2);
        assert_eq!(outputs[0].name, "Virtual-1");
        assert_eq!(outputs[0].key, "QEMU-Virtual-Virtual-1");
        assert_eq!(outputs[0].current, "1280x800@60");
        assert_eq!(
            outputs[0].modes,
            vec!["1280x800@60", "800x600@60", "1920x1080@120i"]
        );
        assert!(!outputs[0].vrr);
        assert_eq!(outputs[1].key, "ABC123");
        assert_eq!(outputs[1].scale, "1.25");
        assert!(outputs[1].vrr);
        assert_eq!(outputs[1].max, "3840x2160@144");
        assert!(parse_display_list("error unknown output X\n").is_err());
        assert!(parse_display_list("error\n").is_err());
        assert!(parse_display_list("").is_err());
        assert_eq!(parse_display_list("mode 1280x800@60\n").unwrap().len(), 0);
    }

    #[test]
    fn parses_bluetooth_show_output() {
        let show = "Controller 00:1A:7D:DA:71:13 (public)\n\tName: bulba-host\n\tAlias: Kitchen Hub\n\tPowered: yes\n\tDiscoverable: no\n\tPairable: yes\n";
        let adapter = parse_bluetooth_show(show).unwrap();
        assert_eq!(adapter.address, "00:1A:7D:DA:71:13");
        assert_eq!(adapter.name, "bulba-host");
        assert_eq!(adapter.alias, "Kitchen Hub");
        assert_eq!(adapter.display_name(), "Kitchen Hub");
        assert!(adapter.powered);
        assert!(!adapter.discoverable);
        // No Alias line: falls back to the controller Name.
        let off = parse_bluetooth_show(
            "Controller AA:BB:CC:DD:EE:FF (public)\n\tName: off-host\n\tPowered: no\n",
        );
        let off = off.unwrap();
        assert_eq!(off.display_name(), "off-host");
        assert!(!off.powered);
        assert!(!off.discoverable);
    }

    #[test]
    fn bluetooth_show_without_adapter_is_an_error() {
        assert_eq!(
            parse_bluetooth_show("No default controller available\n").unwrap_err(),
            "No Bluetooth adapter found"
        );
        assert!(parse_bluetooth_show("").is_err());
        assert!(parse_bluetooth_show("garbage\n").is_err());
    }

    #[test]
    fn parses_bluetooth_devices_lines() {
        let text = "Device 00:11:22:33:44:55 Living Room Speaker\nDevice AA:BB:CC:DD:EE:FF\nDevice AA:BB:CC:DD:EE:FF Duplicate Name\nnot a device line\nDevice no-colon-address Bogus\n";
        let devices = parse_bluetooth_devices(text);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].address, "00:11:22:33:44:55");
        assert_eq!(devices[0].name, "Living Room Speaker");
        assert!(!devices[0].paired);
        assert!(!devices[0].connected);
        // Nameless lines fall back to the address; duplicates keep first.
        assert_eq!(devices[1].name, "AA:BB:CC:DD:EE:FF");
        assert!(parse_bluetooth_devices("").is_empty());
    }

    #[test]
    fn maps_bluetooth_state() {
        assert_eq!(bluetooth_power_arg(true), "on");
        assert_eq!(bluetooth_power_arg(false), "off");
        assert_eq!(bluetooth_status_text(true), "Bluetooth is on");
        assert_eq!(bluetooth_status_text(false), "Bluetooth is off");
        let connected = BluetoothDevice {
            address: "00:11:22:33:44:55".into(),
            name: "Speaker".into(),
            paired: true,
            connected: true,
        };
        assert_eq!(
            bluetooth_device_subtitle(&connected),
            "00:11:22:33:44:55 \u{b7} Connected"
        );
        let paired = BluetoothDevice {
            connected: false,
            ..connected.clone()
        };
        assert_eq!(
            bluetooth_device_subtitle(&paired),
            "00:11:22:33:44:55 \u{b7} Paired \u{b7} Not connected"
        );
        let discovered = BluetoothDevice {
            paired: false,
            ..paired
        };
        assert_eq!(
            bluetooth_device_subtitle(&discovered),
            "00:11:22:33:44:55 \u{b7} Discovered \u{b7} Not paired"
        );
        assert!(parse_bluetooth_info_connected("\tConnected: yes\n"));
        assert!(!parse_bluetooth_info_connected("\tConnected: no\n"));
    }

    #[test]
    fn maps_theme_modes_to_color_schemes() {
        assert_eq!(theme_color_scheme("auto"), adw::ColorScheme::Default);
        assert_eq!(theme_color_scheme("light"), adw::ColorScheme::ForceLight);
        assert_eq!(theme_color_scheme("dark"), adw::ColorScheme::ForceDark);
        assert_eq!(theme_color_scheme("broken"), adw::ColorScheme::Default);
    }

    const WPCTL_STATUS: &str = "\
PipeWire 'pipewire-0' [1.0.8, user@host, cookie:42]
 \u{2514}\u{2500} Clients:
        32. pipewire-pulse                      [1.0.8, user@host, pid: 900]
        33. WirePlumber                         [1.0.8, user@host, pid: 901]

Audio
 \u{251c}\u{2500} Devices:
 \u{2502}      46. Built-in Audio                      [alsa]
 \u{2502}  
 \u{251c}\u{2500} Sinks:
 \u{2502}  *   47. Built-in Audio Analog Stereo        [vol: 0.40]
 \u{2502}      55. USB Audio                           [vol: 0.65]
 \u{2502}  
 \u{251c}\u{2500} Sink endpoints:
 \u{2502}  
 \u{251c}\u{2500} Sources:
 \u{2502}  *   48. Built-in Audio Analog Stereo        [vol: 1.00]
 \u{2502}  
 \u{251c}\u{2500} Source endpoints:
 \u{2502}  
 \u{2514}\u{2500} Streams:
        60. Firefox                             
             61. Firefox output                [vol: 0.50]
             62. Firefox input                 [vol: 1.00]

Video
 \u{251c}\u{2500} Devices:
 \u{2502}      53. Integrated Camera                  [v4l2]
 \u{2502}  
 \u{251c}\u{2500} Sinks:
 \u{2502}      70. HDMI Video Sink                     [vol: 0.20]
 \u{2502}  
 \u{251c}\u{2500} Sources:
 \u{2502}      71. Video Source                       [vol: 0.10]
 \u{2502}  
 \u{2514}\u{2500} Streams:

Settings
 \u{2514}\u{2500} Default Configured Node Names:
         0. Audio/Sink    alsa_output.pci-0000_00_1f.3.analog-stereo
";

    #[test]
    fn parses_wpctl_status_sections() {
        let status = parse_wpctl_status(WPCTL_STATUS);
        assert!(status.audio);
        assert_eq!(status.sinks.len(), 2);
        assert_eq!(status.sinks[0].id, 47);
        assert_eq!(status.sinks[0].name, "Built-in Audio Analog Stereo");
        assert_eq!(status.sinks[0].volume, Some(0.40));
        assert!(status.sinks[0].default);
        assert_eq!(status.sinks[1].id, 55);
        assert_eq!(status.sinks[1].name, "USB Audio");
        assert!(!status.sinks[1].default);
        assert_eq!(status.sources.len(), 1);
        assert_eq!(status.sources[0].id, 48);
        assert!(status.sources[0].default);
        // The Firefox client container row is skipped, its children kept.
        assert_eq!(status.streams.len(), 2);
        assert_eq!(status.streams[0].name, "Firefox output");
        assert_eq!(status.streams[0].volume, Some(0.50));
        assert_eq!(status.streams[1].name, "Firefox input");
        // Video nodes and the Settings block are not mixed in.
        assert!(status
            .sinks
            .iter()
            .all(|node| node.name != "HDMI Video Sink"));
        assert!(status
            .sources
            .iter()
            .all(|node| node.name != "Video Source"));
    }

    #[test]
    fn wpctl_status_without_audio_is_empty() {
        let none = parse_wpctl_status("");
        assert!(!none.audio);
        assert!(none.sinks.is_empty() && none.sources.is_empty() && none.streams.is_empty());
        let video = parse_wpctl_status(
            "Video\n \u{2514}\u{2500} Sinks:\n \u{2502}      70. HDMI Video Sink  [vol: 0.20]\n",
        );
        assert!(!video.audio);
        assert!(video.sinks.is_empty());
    }

    /// Real wpctl 1.6.12 shape: Streams are client containers followed by
    /// indented stream nodes carrying routes and [init]/[active], not [vol:].
    const WPCTL_STATUS_REAL: &str = "\
PipeWire 'pipewire-0' [1.6.12, user@host, cookie:42]
 \u{2514}\u{2500} Clients:
        91. wpctl                              [1.6.12, user@host, pid: 3711904]

Audio
 \u{251c}\u{2500} Devices:
 \u{2502}      46. GB203 High Definition Audio Controller [alsa]
 \u{2502}  
 \u{251c}\u{2500} Sinks:
 \u{2502}      50. GB203 High Definition Audio Controller Digital Stereo (HDMI) [Mi Monitor] [vol: 0.40]
 \u{2502}  *   82. GAMING HEADSET B2 Analog Stereo     [vol: 0.80]
 \u{2502}  
 \u{251c}\u{2500} Sources:
 \u{2502}  *   57. FIFINE K658 Microphone Analog Stereo [vol: 0.72]
 \u{2502}  
 \u{251c}\u{2500} Filters:
 \u{2502}  
 \u{2514}\u{2500} Streams:
        54. Zen                                                         
             55. output_FR       > GAMING HEADSET B2:playback_FR\t[init]
             87. output_FL       > GAMING HEADSET B2:playback_FL\t[init]
        74. hex                                                         
             75. input_FL        < FIFINE K658 Microphone:capture_FL\t[active]
             76. input_FR        < FIFINE K658 Microphone:capture_FR\t[active]
             77. monitor_FL     
             78. monitor_FR     

Video
 \u{2514}\u{2500} Streams:

Settings
 \u{2514}\u{2500} Default Configured Devices:
         0. Audio/Sink    alsa_output.usb-Jieli_Technology
";

    #[test]
    fn parses_real_stream_rows() {
        let status = parse_wpctl_status(WPCTL_STATUS_REAL);
        assert!(status.audio);
        assert_eq!(status.sinks.len(), 2);
        // "[Mi Monitor]" is part of the sink name, only [vol:] is the volume.
        assert_eq!(
            status.sinks[0].name,
            "GB203 High Definition Audio Controller Digital Stereo (HDMI) [Mi Monitor]"
        );
        assert_eq!(status.sinks[0].volume, Some(0.40));
        assert!(status.sinks[1].default);
        // Client containers (Zen, hex) are dropped; stream nodes and monitor
        // rows are kept, and the route target is trimmed from the name.
        let names: Vec<&str> = status
            .streams
            .iter()
            .map(|node| node.name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "output_FR",
                "output_FL",
                "input_FL",
                "input_FR",
                "monitor_FL",
                "monitor_FR"
            ]
        );
        assert!(status.streams.iter().all(|node| node.volume.is_none()));
    }

    #[test]
    fn parses_wpctl_volume_and_mute() {
        assert_eq!(
            parse_volume_state("Volume: 0.65\n"),
            Some(VolumeState {
                volume: 0.65,
                muted: false
            })
        );
        assert_eq!(
            parse_volume_state("Volume: 0.30 [MUTED]\n"),
            Some(VolumeState {
                volume: 0.30,
                muted: true
            })
        );
        assert_eq!(volume_percent(0.655), 65.5);
        assert_eq!(parse_volume_state("garbage"), None);
        assert_eq!(parse_volume_state(""), None);
    }

    #[test]
    fn volume_read_errors_are_explained() {
        assert_eq!(
            parse_volume_output("Volume: 0.30 [MUTED]\n"),
            Ok(VolumeState {
                volume: 0.30,
                muted: true
            })
        );
        assert_eq!(
            parse_volume_output("Volume: garbage"),
            Err("wpctl get-volume could not parse \"Volume: garbage\"".to_string())
        );
        assert_eq!(
            parse_volume_output(""),
            Err("wpctl get-volume could not parse \"\"".to_string())
        );
    }

    #[test]
    fn sound_status_text_stays_honest() {
        assert_eq!(sound_status_text(false, false, None), "No audio server");
        assert_eq!(
            sound_status_text(false, false, Some("wpctl status failed")),
            "wpctl status failed"
        );
        assert_eq!(sound_status_text(true, false, None), "No audio devices");
        // A get-volume error cannot turn an empty status into "connected".
        assert_eq!(
            sound_status_text(true, false, Some("wpctl get-volume failed")),
            "No audio devices"
        );
        assert_eq!(
            sound_status_text(true, true, Some("wpctl get-volume failed")),
            "wpctl get-volume failed"
        );
        assert_eq!(sound_status_text(true, true, None), "Connected to PipeWire");
    }

    const OS_RELEASE: &str = "NAME=\"BulbaOS\"\nVERSION=\"0.2\"\nVERSION_ID=0.2\nBUILD_ID=20261213.1\nID=bulbaos\nPRETTY_NAME=\"BulbaOS 0.2\"\n";

    fn fixture_pages() -> Vec<Page> {
        vec![
            Page {
                id: "wifi",
                title: "Wi-Fi",
                icon: "network-wireless-symbolic",
                keywords: &["network"],
            },
            Page {
                id: "bluetooth",
                title: "Bluetooth",
                icon: "bluetooth-symbolic",
                keywords: &["devices"],
            },
            Page {
                id: "power",
                title: "Power",
                icon: "battery-symbolic",
                keywords: &["battery", "suspend"],
            },
            Page {
                id: "about",
                title: "About",
                icon: "help-about-symbolic",
                keywords: &["version"],
            },
        ]
    }

    #[test]
    fn search_finds_pages_in_two_keystrokes() {
        let pages = fixture_pages();
        assert_eq!(filter_pages("wi", &pages), vec![0]);
        assert_eq!(filter_pages("bl", &pages), vec![1]);
        assert_eq!(filter_pages("po", &pages), vec![2]);
        assert_eq!(filter_pages("WI-FI", &pages), vec![0]);
        assert_eq!(filter_pages("battery", &pages), vec![2]);
        assert_eq!(filter_pages("  ", &pages).len(), pages.len());
        assert!(filter_pages("zz", &pages).is_empty());
    }

    #[test]
    fn real_page_table_is_unique_and_prefix_searchable() {
        let ids: Vec<&str> = PAGES.iter().map(|page| page.id).collect();
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        for (index, page) in PAGES.iter().enumerate() {
            let prefix: String = page.title.chars().take(2).collect();
            assert!(
                filter_pages(&prefix, PAGES).contains(&index),
                "{} is not found by {prefix:?}",
                page.title
            );
        }
    }

    #[test]
    fn parses_os_release_and_builds_about_rows() {
        let info = parse_os_release(OS_RELEASE);
        assert_eq!(info.name, "BulbaOS");
        assert_eq!(info.version, "0.2");
        assert_eq!(info.build_id, "20261213.1");

        let rows = about_rows(&info, "6.12.3-bulba\n", "x86_64");
        let titles: Vec<&str> = rows.iter().map(|(title, _)| *title).collect();
        assert_eq!(
            titles,
            ["Version", "Build", "Kernel", "Architecture", "Copyright"]
        );
        assert_eq!(rows[0].1, "0.2");
        assert_eq!(rows[1].1, "20261213.1");
        assert_eq!(rows[2].1, "6.12.3-bulba");
        assert_eq!(rows[3].1, "x86_64");
        assert!(rows[4].1.contains("BulbaOS"));

        // VERSION_ID fills in a missing VERSION; empty facts stay honest.
        let bare = parse_os_release("NAME=BulbaOS\nVERSION_ID=0.3\n");
        assert_eq!(bare.version, "0.3");
        let bare_rows = about_rows(&bare, "", "");
        assert_eq!(bare_rows[0].1, "0.3");
        assert_eq!(bare_rows[1].1, "Unknown");
        assert_eq!(bare_rows[2].1, "Unknown");
        assert_eq!(bare_rows[3].1, "Unknown");
    }

    #[test]
    fn parses_palette_accent_and_contrast() {
        let text = "[dark]\nbg=010307\naccent=ffa62b\n[light]\naccent=2255aa\n";
        assert_eq!(palette_accent(text, "dark").as_deref(), Some("ffa62b"));
        assert_eq!(palette_accent(text, "light").as_deref(), Some("2255aa"));
        assert_eq!(palette_accent(text, "missing"), None);
        assert_eq!(palette_accent("[dark]\naccent=nothex\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\naccent=#112233\n", "dark"), None);
        assert!(palette_is_light("light"));
        assert!(!palette_is_light("dark"));
        assert!(!palette_is_light("auto"));
        assert_eq!(accent_fg_color("ffa62b"), "000000");
        assert_eq!(accent_fg_color("2255aa"), "ffffff");
        assert_eq!(accent_fg_color("000000"), "ffffff");
        assert_eq!(accent_fg_color("ffffff"), "000000");
        let css = palette_css("ffa62b");
        assert!(css.contains("@define-color accent_bg_color #ffa62b;"));
        assert!(css.contains("@define-color accent_fg_color #000000;"));
    }

    #[test]
    fn parses_nmcli_general_and_wifi_list() {
        let general = parse_nm_general("enabled:connected\n").unwrap();
        assert!(general.wifi_enabled);
        assert_eq!(general.state, "connected");
        assert_eq!(
            network_status_text(&general),
            "Wi-Fi on \u{b7} NetworkManager connected"
        );
        let off = parse_nm_general("disabled:disconnected\n").unwrap();
        assert!(!off.wifi_enabled);
        assert!(parse_nm_general("").is_err());
        assert!(parse_nm_general("enabled\n").is_err());

        let list = ":Cafe\\:Guest:72:WPA2\n*:HomeNet:91:WPA2\n:HomeNet:55:WPA2\n:OpenNet:30:\n";
        let networks = parse_wifi_list(list);
        assert_eq!(networks.len(), 3);
        assert_eq!(networks[0].ssid, "HomeNet");
        assert!(networks[0].in_use);
        assert_eq!(networks[0].signal, 91);
        assert_eq!(networks[1].ssid, "Cafe:Guest");
        assert_eq!(networks[1].signal, 72);
        assert_eq!(networks[2].security, "");
        assert_eq!(
            wifi_network_subtitle(&networks[2]),
            "Signal 30% \u{b7} Open"
        );
    }

    #[test]
    fn parses_battery_capacity_and_status() {
        let charging = parse_battery("87\n", "Charging\n");
        assert!(charging.present);
        assert_eq!(charging.capacity, 87);
        assert_eq!(battery_summary(&charging), "87% \u{b7} charging");
        assert_eq!(battery_icon(&charging), "battery-good-charging-symbolic");
        let discharging = parse_battery("42", "Discharging");
        assert_eq!(battery_summary(&discharging), "42% \u{b7} on battery");
        assert_eq!(parse_battery("140", "Full").capacity, 100);
        let bogus = parse_battery("n/a", "");
        assert_eq!(bogus.capacity, 0);
        assert_eq!(battery_summary(&bogus), "0% \u{b7} state unknown");
        assert_eq!(
            battery_summary(&BatteryInfo::default()),
            "No battery detected (desktop or AC power)"
        );
    }

    #[test]
    fn parses_evdev_layouts_unique() {
        let fixture = "! model\n  pc105           Generic 105-key PC\n! layout\n  us              English (US)\n  de              German\n  us              English (US)\n! variant\n  intl            International\n! layout\n  fr              French\n";
        let layouts = parse_evdev_layouts(fixture);
        assert_eq!(
            layouts,
            vec![
                ("us".to_string(), "English (US)".to_string()),
                ("de".to_string(), "German".to_string()),
                ("fr".to_string(), "French".to_string()),
            ]
        );
        assert!(parse_evdev_layouts("").is_empty());
    }

    #[test]
    fn parses_timedatectl_status() {
        let fixture = "               Local time: Sun 2026-12-13 22:51:14 +03\n           Universal time: Sun 2026-12-13 19:51:14 UTC\n                 RTC time: Sun 2026-12-13 19:51:14\n                Time zone: Europe/Minsk (+03, +0300)\nSystem clock synchronized: yes\n              NTP service: active\n          RTC in local TZ: no\n";
        let status = parse_timedatectl(fixture);
        assert_eq!(status.local_time, "Sun 2026-12-13 22:51:14 +03");
        assert_eq!(status.time_zone, "Europe/Minsk (+03, +0300)");
        assert_eq!(status.ntp_service, "active");
        assert_eq!(status.synchronized, "yes");
        assert_eq!(status.rtc_local, "no");
        assert_eq!(parse_timedatectl("garbage\n"), TimeStatus::default());
    }

    #[test]
    fn parses_bulba_config_and_account_files() {
        let sleep = "# defaults\nMEM_SLEEP=auto\nHIBERNATE_DELAY=3h\n";
        assert_eq!(
            parse_key_values(sleep),
            vec![
                ("MEM_SLEEP".to_string(), "auto".to_string()),
                ("HIBERNATE_DELAY".to_string(), "3h".to_string()),
            ]
        );
        assert_eq!(
            parse_keyboard_conf("# layout\nXKB_DEFAULT_LAYOUT=\"de\"\n"),
            Some("de".to_string())
        );
        assert_eq!(parse_keyboard_conf("XKB_DEFAULT_LAYOUT=\n"), None);
        let entry =
            parse_passwd_entry("sehaxe:x:1000:1000:Seha Xe:/home/sehaxe:/bin/bash").unwrap();
        assert_eq!(entry.name, "sehaxe");
        assert_eq!(entry.gecos, "Seha Xe");
        assert_eq!(entry.home, "/home/sehaxe");
        assert_eq!(entry.shell, "/bin/bash");
        assert!(parse_passwd_entry("broken:x:1").is_none());
        assert_eq!(
            parse_passwd_status("sehaxe P 2026-01-02 0 99999 7 -1"),
            Some("Set \u{b7} last changed 2026-01-02".to_string())
        );
    }
}
