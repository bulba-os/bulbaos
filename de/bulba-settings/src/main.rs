use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{Read, Write};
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

fn appearance_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title("Appearance");

    let theme = adw::ComboRow::new();
    theme.set_title("Style");
    theme.set_subtitle("Adwaita light or dark; Auto follows the wallpaper/sun position");
    theme.set_model(Some(&gtk::StringList::new(&["Auto", "Light", "Dark"])));
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let saved_theme = fs::read_to_string(format!("{home}/.config/bulba/theme")).unwrap_or_default();
    theme.set_selected(theme_selection(saved_theme.trim()));
    adw::StyleManager::default().set_color_scheme(theme_color_scheme(saved_theme.trim()));
    theme.connect_selected_notify(|row| {
        let mode = match row.selected() {
            1 => "light",
            2 => "dark",
            _ => "auto",
        };
        if write_user("theme", &format!("{mode}\n")) {
            adw::StyleManager::default().set_color_scheme(theme_color_scheme(mode));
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

    let accent = adw::ActionRow::new();
    accent.set_title("Accent");
    accent.set_subtitle("Derived from the wallpaper by bulba-palette; Adwaita controls every app");
    group.add(&accent);

    let font = adw::ActionRow::new();
    font.set_title("Font");
    font.set_subtitle("Cantarell 10 (GNOME Adwaita default)");
    group.add(&font);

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

    let overview = adw::ActionRow::new();
    overview.set_title("Overview");
    overview
        .set_subtitle("GNOME-like workspaces, main desktop + scrollable neighbours; no + button");
    group.add(&overview);
    page.add(&group);
    page
}

fn overview_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title("Overview");

    let workspaces = adw::ActionRow::new();
    workspaces.set_title("Four workspaces");
    workspaces.set_subtitle(
        "Click a workspace to switch; drag an app onto a workspace to launch it there",
    );
    group.add(&workspaces);

    let spotlight = adw::ActionRow::new();
    spotlight.set_title("Spotlight");
    spotlight.set_subtitle("Super+Space — search installed applications; no rofi");
    group.add(&spotlight);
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
    let runtime = std::env::var("XDG_RUNTIME_DIR")
        .map_err(|_| "XDG_RUNTIME_DIR is not set; cannot reach the compositor socket".to_string())?;
    let path = format!("{runtime}/bulba-comp.sock");
    let mut stream = UnixStream::connect(&path)
        .map_err(|err| format!("cannot connect to {path}: {err}"))?;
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
    row.info_row.set_title(&format!("{} {} {}", info.name, info.make, info.model));
    row.info_row.set_subtitle(&format!(
        "Current {} \u{b7} max {} \u{b7} scale {} \u{b7} VRR {} \u{b7} {} modes \u{b7} serial {}",
        info.current,
        info.max,
        info.scale,
        if info.vrr { "supported" } else { "not supported" },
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
    displays.add(&status);
    let refresh_row = adw::ActionRow::new();
    refresh_row.set_title("Outputs");
    refresh_row.set_subtitle("Refresh the list from the compositor socket");
    let refresh = gtk::Button::with_label("Refresh");
    refresh_row.add_suffix(&refresh);
    displays.add(&refresh_row);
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

    let sound = adw::PreferencesGroup::new();
    sound.set_title("Sound");
    let r = adw::ActionRow::new();
    r.set_title("PipeWire");
    r.set_subtitle("Low-latency profile; PulseAudio and JACK compatibility");
    sound.add(&r);
    page.add(&sound);

    let network = adw::PreferencesGroup::new();
    network.set_title("Network");
    let r = adw::ActionRow::new();
    r.set_title("Wi-Fi and Ethernet");
    r.set_subtitle("NetworkManager backend");
    network.add(&r);
    page.add(&network);

    let power = adw::PreferencesGroup::new();
    power.set_title("Power");
    let r = adw::ActionRow::new();
    r.set_title("Power profile");
    r.set_subtitle("Automatic AC/battery profile, suspend and hibernation");
    power.add(&r);
    page.add(&power);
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
    if on { "on" } else { "off" }
}

fn bluetooth_status_text(powered: bool) -> &'static str {
    if powered { "Bluetooth is on" } else { "Bluetooth is off" }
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
    let powered = snapshot.adapter.as_ref().map(|a| a.powered).unwrap_or(false);
    let display_name = snapshot.adapter.as_ref().map(|a| a.display_name().to_string());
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
        if let (Some(name), Some(address), Some(discoverable)) = (&display_name, &address, discoverable) {
            state.name_row.set_subtitle(name);
            state.address_row.set_subtitle(address);
            state.discoverable_row.set_subtitle(if discoverable { "yes" } else { "no" });
        }
        state.name_row.set_visible(present);
        state.address_row.set_visible(present);
        state.discoverable_row.set_visible(present);
        if !present {
            state.status.set_subtitle(error.as_deref().unwrap_or("No Bluetooth adapter found"));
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

fn about_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title("About BulbaOS");
    let r = adw::ActionRow::new();
    r.set_title("BulbaOS 0.1");
    r.set_subtitle("Source-built · Wayland · btrfs zstd:15 · systemd-boot + UKI");
    group.add(&r);
    let de = adw::ActionRow::new();
    de.set_title("Bulba DE");
    de.set_subtitle("Rust + Smithay compositor · GTK4 + libadwaita apps");
    group.add(&de);
    page.add(&group);
    page
}

fn category(title: &str, icon: &str) -> adw::ActionRow {
    let row = adw::ActionRow::new();
    row.set_title(title);
    row.set_activatable(true);
    let img = gtk::Image::from_icon_name(icon);
    row.add_prefix(&img);
    row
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

        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&adw::WindowTitle::new("Settings", "BulbaOS")));
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_decoration_layout(Some(":minimize,close"));
        }

        let sidebar = gtk::ListBox::new();
        sidebar.set_selection_mode(gtk::SelectionMode::Single);
        sidebar.add_css_class("navigation-sidebar");
        sidebar.set_width_request(240);
        for (title, icon) in [
            ("Appearance", "applications-graphics-symbolic"),
            ("Top bar and Dock", "view-grid-symbolic"),
            ("Overview", "view-fullscreen-symbolic"),
            ("Devices", "preferences-devices-symbolic"),
            ("Bluetooth", "bluetooth-symbolic"),
            ("About", "help-about-symbolic"),
        ] {
            let row = category(title, icon);
            sidebar.append(&row);
        }

        let stack = gtk::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.add_titled(&appearance_page(), Some("appearance"), "Appearance");
        stack.add_titled(&bar_page(), Some("bar"), "Top bar and Dock");
        stack.add_titled(&overview_page(), Some("overview"), "Overview");
        stack.add_titled(&devices_page(), Some("devices"), "Devices");
        stack.add_titled(&bluetooth_page(), Some("bluetooth"), "Bluetooth");
        stack.add_titled(&about_page(), Some("about"), "About");

        let split = adw::NavigationSplitView::new();
        let side_page = adw::NavigationPage::new(&sidebar, "Settings");
        let content_page = adw::NavigationPage::new(&stack, "Appearance");
        split.set_sidebar(Some(&side_page));
        split.set_content(Some(&content_page));

        let stack_for_rows = stack.clone();
        sidebar.connect_row_activated(move |_, row| {
            let idx = row.index().max(0) as u32;
            let name = match idx {
                0 => "appearance",
                1 => "bar",
                2 => "overview",
                3 => "devices",
                4 => "bluetooth",
                _ => "about",
            };
            stack_for_rows.set_visible_child_name(name);
        });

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
        let off = parse_bluetooth_show("Controller AA:BB:CC:DD:EE:FF (public)\n\tName: off-host\n\tPowered: no\n");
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
        let paired = BluetoothDevice { connected: false, ..connected.clone() };
        assert_eq!(
            bluetooth_device_subtitle(&paired),
            "00:11:22:33:44:55 \u{b7} Paired \u{b7} Not connected"
        );
        let discovered = BluetoothDevice { paired: false, ..paired };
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
}
