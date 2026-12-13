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
    rest.split(']').next()?.split(',').next()?.trim().parse().ok()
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
        Err(format!(
            "wpctl {} exited {}",
            args.join(" "),
            output.status
        ))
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
    parse_volume_state(out).ok_or_else(|| {
        format!("wpctl get-volume could not parse {:?}", out.trim())
    })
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
    state.output_name.set_subtitle(
        default_sink
            .as_deref()
            .unwrap_or("No output device"),
    );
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
        wire_volume(&output_scale, "@DEFAULT_AUDIO_SINK@", &status, &applying, &output_last, &state);
        wire_mute(&output_mute, "@DEFAULT_AUDIO_SINK@", &status, &applying, &output_last, &state);
        wire_volume(&input_scale, "@DEFAULT_AUDIO_SOURCE@", &status, &applying, &input_last, &state);
        wire_mute(&input_mute, "@DEFAULT_AUDIO_SOURCE@", &status, &applying, &input_last, &state);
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
            ("Sound", "audio-volume-high-symbolic"),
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
        stack.add_titled(&sound_page(), Some("sound"), "Sound");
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
                5 => "sound",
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
        assert!(status.sinks.iter().all(|node| node.name != "HDMI Video Sink"));
        assert!(status.sources.iter().all(|node| node.name != "Video Source"));
    }

    #[test]
    fn wpctl_status_without_audio_is_empty() {
        let none = parse_wpctl_status("");
        assert!(!none.audio);
        assert!(none.sinks.is_empty() && none.sources.is_empty() && none.streams.is_empty());
        let video = parse_wpctl_status("Video\n \u{2514}\u{2500} Sinks:\n \u{2502}      70. HDMI Video Sink  [vol: 0.20]\n");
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
        let names: Vec<&str> = status.streams.iter().map(|node| node.name.as_str()).collect();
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
}
