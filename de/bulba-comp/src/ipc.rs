//! Display IPC wire format, `display.conf` persistence, and the
//! boot-time initial-mode precedence table.
//!
//! Boot pick (udev backend, `pick_initial_mode`): saved
//! `display.conf` mode resolved by nearest advertised match
//! (`find_mode`, within tolerance) > CRTC-current mode (the
//! firmware GOP / kernel fbcon handoff mode; the fb0 size is the
//! fallback current when the CRTC reports none) > auto at the
//! EDID-preferred size (max refresh, progressive-first; the
//! `mode-selected` source is `auto`).
//! A saved hit applies the saved scale. A stale saved entry (no
//! advertised mode within tolerance) misses to current, then auto at
//! the preferred size, at scale 1.0: the saved scale is not applied
//! and the saved section is left untouched. The scale path is
//! code-read; a udev-side boot test is a follow-up after the
//! mode-pin change. Runtime `display-set`/`display-auto` (state.rs)
//! are a separate path and persist their result to `display.conf`.
//!
//! Commit-level history: c6b62a9 squashed earlier feature code; the
//! criterion amendment itself was comment-only per preserved edit
//! backups (see pipeline report).

use std::{
    fs::Permissions,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    path::PathBuf,
    time::Duration,
};

use smithay::output::{Mode as WlMode, Output};
use smithay::reexports::calloop::Interest;
use smithay::reexports::calloop::{LoopHandle, Mode, PostAction, generic::Generic};

use crate::{AnvilState, state::Backend, workspace::WORKSPACE_COUNT};

/// One advertised output mode: pixel size plus refresh in millihertz
/// (Smithay `output::Mode` units, so an interlaced mode's refresh is
/// the doubled value Smithay advertises in `wl_mode`). Parsed from /
/// formatted to `WxH@Hz`, with a trailing `i` for interlaced modes
/// (`WxH@Hz[i]`, e.g. `1920x1080@120i`).
///
/// The `interlaced` flag is read from the DRM mode flags before the
/// Smithay `WlMode` conversion (which drops it) and carried in the
/// output user data (`udev::DisplayModes::specs`); `from_wl` modes
/// (winit/x11 backends, which advertise no DRM flags) are progressive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSpec {
    pub width: i32,
    pub height: i32,
    pub refresh_mhz: i32,
    pub interlaced: bool,
}

impl ModeSpec {
    pub(crate) fn from_wl(mode: WlMode) -> Self {
        Self {
            width: mode.size.w,
            height: mode.size.h,
            refresh_mhz: mode.refresh,
            interlaced: false,
        }
    }

    pub(crate) fn to_wl(self) -> WlMode {
        WlMode {
            size: (self.width, self.height).into(),
            refresh: self.refresh_mhz,
        }
    }
}

/// Parses `WxH@Hz[i]` (Hz may be fractional, e.g. `2560x1440@59.94`;
/// a trailing `i` marks an interlaced mode, e.g. `1920x1080@120i` —
/// Hz is then the doubled wl_mode refresh). Used for the wire
/// (`display-set`), `display-list` mode lines, and display.conf.
pub(crate) fn parse_mode(text: &str) -> Option<ModeSpec> {
    let (size, hz) = text.trim().split_once('@')?;
    let (width, height) = size.split_once('x')?;
    let width: i32 = width.trim().parse().ok()?;
    let height: i32 = height.trim().parse().ok()?;
    let hz_text = hz.trim();
    let interlaced = hz_text.ends_with('i');
    let hz_text = hz_text.strip_suffix('i').unwrap_or(hz_text);
    let hz: f64 = hz_text.trim().parse().ok()?;
    if width <= 0 || height <= 0 || !hz.is_finite() || hz <= 0.0 {
        return None;
    }
    Some(ModeSpec {
        width,
        height,
        refresh_mhz: (hz * 1000.0).round() as i32,
        interlaced,
    })
}

/// Formats as `WxH@Hz[i]`, trimming trailing fractional zeros
/// (`60`, `59.94`); interlaced modes get a trailing `i`.
pub(crate) fn format_mode(mode: ModeSpec) -> String {
    let whole = mode.refresh_mhz.div_euclid(1000);
    let frac = mode.refresh_mhz.rem_euclid(1000);
    let mut text = if frac == 0 {
        format!("{}x{}@{}", mode.width, mode.height, whole)
    } else {
        let mut text = format!("{}x{}@{whole}.{:03}", mode.width, mode.height, frac);
        while text.ends_with('0') {
            text.pop();
        }
        text
    };
    if mode.interlaced {
        text.push('i');
    }
    text
}

fn format_decimal(value: f64) -> String {
    let mut text = format!("{value:.3}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text.is_empty() || text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

/// Wire-safe form of an EDID/output string: no whitespace (the list
/// protocol is space-separated key=value).
pub(crate) fn sanitize(text: &str) -> String {
    let cleaned: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_");
    if cleaned.is_empty() {
        "Unknown".to_string()
    } else {
        cleaned
    }
}

fn usable_serial(serial: &str) -> Option<String> {
    let serial = serial.trim();
    if serial.is_empty() || serial.eq_ignore_ascii_case("unknown") {
        None
    } else {
        Some(sanitize(serial))
    }
}

/// Stable per-output key (r21 keying): EDID serial when usable, else
/// `<make>-<model>-<name>` (connector name suffixed so identical
/// dummy-serial twins get distinct keys), else the output name.
pub(crate) fn display_key(make: &str, model: &str, serial: &str, name: &str) -> String {
    if let Some(serial) = usable_serial(serial) {
        return serial;
    }
    let make = sanitize(make);
    let model = sanitize(model);
    if make != "Unknown" || model != "Unknown" {
        return format!("{make}-{model}-{}", sanitize(name));
    }
    sanitize(name)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayEntry {
    pub name: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    pub key: String,
    pub current: Option<ModeSpec>,
    pub preferred: Option<ModeSpec>,
    pub modes: Vec<ModeSpec>,
    pub scale: f64,
    pub vrr_supported: bool,
}

impl DisplayEntry {
    /// Max refresh at the native (preferred, else largest) size.
    pub(crate) fn max_at_native(&self) -> Option<ModeSpec> {
        pick_auto(&self.modes, self.preferred)
    }
}

/// Like `entry_from_output`, but mode/current/preferred carry the
/// interlaced flags from DRM-derived `specs`. Current/preferred flags
/// are inferred by size+refresh match (first spec in connector order
/// wins if a progressive and an interlaced mode collide at the same
/// doubled refresh).
pub(crate) fn entry_from_output_with_modes(
    output: &Output,
    vrr_supported: bool,
    specs: &[ModeSpec],
) -> DisplayEntry {
    let mut entry = entry_from_output(output, vrr_supported);
    if !specs.is_empty() {
        entry.modes = specs.to_vec();
        let remap = |mode: WlMode| {
            specs
                .iter()
                .find(|s| s.width == mode.size.w && s.height == mode.size.h && s.refresh_mhz == mode.refresh)
                .copied()
        };
        entry.current = output.current_mode().and_then(remap);
        entry.preferred = output.preferred_mode().and_then(remap);
    }
    entry
}

pub(crate) fn entry_from_output(output: &Output, vrr_supported: bool) -> DisplayEntry {
    let props = output.physical_properties();
    DisplayEntry {
        name: output.name(),
        key: display_key(&props.make, &props.model, &props.serial_number, &output.name()),
        make: props.make,
        model: props.model,
        serial: props.serial_number,
        current: output.current_mode().map(ModeSpec::from_wl),
        preferred: output.preferred_mode().map(ModeSpec::from_wl),
        modes: output.modes().iter().map(|m| ModeSpec::from_wl(*m)).collect(),
        scale: output.current_scale().fractional_scale(),
        vrr_supported,
    }
}

/// A key matches an entry by serial, by the r21 composite keys
/// (`<make>-<model>-<serial>`, `<make>-<model>-<name>`), by
/// `<make>-<model>`, or by output name.
pub(crate) fn key_matches(entry: &DisplayEntry, key: &str) -> bool {
    let key = key.trim();
    let make_model = format!(
        "{}-{}",
        sanitize(&entry.make),
        sanitize(&entry.model)
    );
    let mut candidates = vec![
        entry.key.clone(),
        sanitize(&entry.name),
        make_model.clone(),
    ];
    if let Some(serial) = usable_serial(&entry.serial) {
        candidates.push(format!("{make_model}-{serial}"));
        candidates.push(serial);
    }
    candidates.push(format!("{make_model}-{}", sanitize(&entry.name)));
    candidates.iter().any(|candidate| candidate == key)
}

/// Finds the advertised mode for `spec`: exact size, refresh within
/// 1.5 Hz (advertised millihertz rarely lands on a round number,
/// `<=1500` mHz inclusive), nearest refresh wins.
///
/// Explicit interlaced requests (`i` suffix, doubled refresh) match
/// only interlaced modes. A progressive request prefers progressive
/// modes within tolerance, but may still select an interlaced mode
/// when no progressive mode is within tolerance (manual explicit
/// set may choose interlaced; only the auto picker drops it).
pub(crate) fn find_mode(modes: &[ModeSpec], spec: ModeSpec) -> Option<ModeSpec> {
    let within = |mode: &ModeSpec| {
        mode.width == spec.width
            && mode.height == spec.height
            && (mode.refresh_mhz - spec.refresh_mhz).abs() <= 1500
    };
    let pool: Vec<&ModeSpec> = if spec.interlaced {
        modes.iter().filter(|m| m.interlaced && within(m)).collect()
    } else {
        let progressive: Vec<&ModeSpec> = modes
            .iter()
            .filter(|m| !m.interlaced && within(m))
            .collect();
        if progressive.is_empty() {
            modes.iter().filter(|m| m.interlaced && within(m)).collect()
        } else {
            progressive
        }
    };
    pool.into_iter()
        .min_by_key(|mode| (mode.refresh_mhz - spec.refresh_mhz).abs())
        .copied()
}

/// Auto pick (r21): native size = preferred size, else largest area;
/// highest refresh at that size. Interlaced modes at the native size
/// are dropped when any progressive mode exists at that size (an
/// interlaced mode's doubled refresh must not beat a progressive
/// mode); if only interlaced modes exist at native size, the highest
/// of those wins. `None` when no modes are advertised.
pub(crate) fn pick_auto(modes: &[ModeSpec], preferred: Option<ModeSpec>) -> Option<ModeSpec> {
    if modes.is_empty() {
        return None;
    }
    let native = match preferred {
        Some(pref) if modes.iter().any(|m| m.width == pref.width && m.height == pref.height) => {
            (pref.width, pref.height)
        }
        _ => modes
            .iter()
            .max_by_key(|m| i64::from(m.width) * i64::from(m.height))
            .map(|m| (m.width, m.height))?,
    };
    let has_progressive = modes
        .iter()
        .any(|m| (m.width, m.height) == native && !m.interlaced);
    modes
        .iter()
        .filter(|m| (m.width, m.height) == native)
        .filter(|m| !has_progressive || !m.interlaced)
        .max_by_key(|m| m.refresh_mhz)
        .copied()
}

/// `display-list` wire format: one `output ...` line per output with
/// count/max/current/scale/vrr, then one `mode ...` line per
/// advertised mode. Modes use `WxH@Hz[i]` (`format_mode`): the `i`
/// suffix marks interlaced (doubled refresh), and `current=`/`max=`
/// carry it too when the selected mode is interlaced.
pub(crate) fn render_list(entries: &[DisplayEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        let current = entry.current.map(format_mode).unwrap_or_else(|| "none".into());
        let max = entry
            .max_at_native()
            .map(format_mode)
            .unwrap_or_else(|| "none".into());
        out.push_str(&format!(
            "output name={} key={} make={} model={} serial={} current={} scale={} vrr={} modes={} max={max}\n",
            sanitize(&entry.name),
            sanitize(&entry.key),
            sanitize(&entry.make),
            sanitize(&entry.model),
            sanitize(&entry.serial),
            current,
            format_decimal(entry.scale),
            entry.vrr_supported,
            entry.modes.len(),
        ));
        for mode in &entry.modes {
            out.push_str(&format!("mode {}\n", format_mode(*mode)));
        }
    }
    out
}

fn display_conf_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".config/bulba/display.conf"))
}

/// Replaces (or appends) the `[output <key>]` section, preserving all
/// other sections verbatim. Pure; the IO twin is `persist_display_conf`.
pub(crate) fn upsert_display_conf(
    content: &str,
    key: &str,
    mode: ModeSpec,
    scale: Option<f64>,
) -> String {
    let header = format!("[output {key}]");
    let mut kept = String::new();
    let mut skipping = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            skipping = trimmed == header;
            if skipping {
                continue;
            }
        }
        if !skipping {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    let mut section = format!("{header}\nmode={}\n", format_mode(mode));
    if let Some(scale) = scale {
        section.push_str(&format!("scale={}\n", format_decimal(scale)));
    }
    format!("{kept}{section}")
}

/// Reads the saved mode/scale for any of `keys` from display.conf text.
/// A saved scale that is present but not finite-and-positive (like
/// `scale=inf` from a hand edit; mirrors the `parse_command` guard)
/// invalidates the whole saved entry: `None`. A `None` here, or a
/// saved mode with no advertised match within tolerance (`find_mode`
/// miss at the udev call site), is a stale-saved miss: the boot
/// caller falls back to CRTC-current (fb0 size when the CRTC reports
/// none), then auto at the EDID-preferred size, at scale 1.0,
/// leaving this section untouched. See the module docs for the full
/// precedence table.
pub(crate) fn saved_display_mode_for(
    content: &str,
    keys: &[String],
) -> Option<(ModeSpec, Option<f64>)> {
    let mut current_key: Option<String> = None;
    let mut mode = None;
    let mut scale = None;
    let mut scale_valid = true;
    let matched = |key: &Option<String>| {
        key.as_deref().is_some_and(|k| keys.iter().any(|c| c == k))
    };
    for line in content.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("[output ") {
            if matched(&current_key) {
                if !scale_valid {
                    return None;
                }
                if let Some(mode) = mode {
                    return Some((mode, scale));
                }
            }
            current_key = rest.strip_suffix(']').map(str::to_string);
            mode = None;
            scale = None;
            scale_valid = true;
        } else if matched(&current_key) {
            if let Some(value) = line.strip_prefix("mode=") {
                mode = parse_mode(value);
            } else if let Some(value) = line.strip_prefix("scale=") {
                match value.trim().parse::<f64>() {
                    Ok(s) if s.is_finite() && s > 0.0 => {
                        scale = Some(s);
                        scale_valid = true;
                    }
                    _ => {
                        scale = None;
                        scale_valid = false;
                    }
                }
            }
        }
    }
    if matched(&current_key) && scale_valid {
        mode.map(|mode| (mode, scale))
    } else {
        None
    }
}

fn conf_keys(make: &str, model: &str, serial: &str, name: &str) -> Vec<String> {
    let mut keys = vec![display_key(make, model, serial, name)];
    let make_model = format!("{}-{}", sanitize(make), sanitize(model));
    if let Some(serial) = usable_serial(serial) {
        keys.push(format!("{make_model}-{serial}"));
    }
    // Plain make-model: legacy sections and first-match behaviour for
    // dummy-serial twins; the suffixed display_key above stays the
    // distinct per-connector key for new writes.
    keys.push(make_model.clone());
    keys.push(format!("{make_model}-{}", sanitize(name)));
    keys.push(sanitize(name));
    keys
}

/// Saved display.conf choice for a connector identity, if the file
/// exists and parses. Missing/unreadable file means no saved entry,
/// never an error: the boot caller then applies the module-doc
/// precedence (saved nearest match > current, fb0 fallback >
/// auto at the EDID-preferred size) at scale 1.0.
pub(crate) fn load_saved_display(
    make: &str,
    model: &str,
    serial: &str,
    name: &str,
) -> Option<(ModeSpec, Option<f64>)> {
    let content = std::fs::read_to_string(display_conf_path()?).ok()?;
    saved_display_mode_for(&content, &conf_keys(make, model, serial, name))
}

/// Scale to persist for a successful set/auto: an explicit scale
/// argument wins; otherwise the output's current scale (the one the
/// `scale=unchanged` reply keeps) is persisted, so a scaleless
/// set/auto never drops a previously saved scale from display.conf.
pub(crate) fn display_persist_scale(requested: Option<f64>, current: f64) -> f64 {
    requested.unwrap_or(current)
}

/// Persists a successful display-set/auto the same way bulba-settings
/// writes its files: temp file in the same directory, then rename.
/// Failure only warns; the live mode change already succeeded.
pub(crate) fn persist_display_conf(key: &str, mode: ModeSpec, scale: Option<f64>) {
    let Some(path) = display_conf_path() else {
        return;
    };
    let Some(dir) = path.parent() else { return };
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    let updated = upsert_display_conf(&content, &sanitize(key), mode, scale);
    let temporary = dir.join(format!(".display.conf.{}.tmp", std::process::id()));
    if std::fs::write(&temporary, updated).is_ok()
        && std::fs::rename(&temporary, &path).is_err()
    {
        let _ = std::fs::remove_file(temporary);
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Command {
    Workspace(usize),
    Query,
    CloseFocused,
    DisplayList,
    DisplaySet {
        key: String,
        mode: ModeSpec,
        scale: Option<f64>,
    },
    DisplayAuto {
        key: String,
    },
}

fn parse_command(line: &str) -> Option<Command> {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["workspace"] => Some(Command::Query),
        ["workspace", index] => {
            let index = index.parse::<usize>().ok()?.checked_sub(1)?;
            (index < WORKSPACE_COUNT).then_some(Command::Workspace(index))
        }
        ["close"] => Some(Command::CloseFocused),
        ["display-list"] => Some(Command::DisplayList),
        ["display-auto", key] => Some(Command::DisplayAuto {
            key: (*key).to_string(),
        }),
        ["display-set", key, mode] => Some(Command::DisplaySet {
            key: (*key).to_string(),
            mode: parse_mode(mode)?,
            scale: None,
        }),
        ["display-set", key, mode, scale] => {
            let scale: f64 = scale.parse().ok()?;
            if !scale.is_finite() || scale <= 0.0 {
                return None;
            }
            Some(Command::DisplaySet {
                key: (*key).to_string(),
                mode: parse_mode(mode)?,
                scale: Some(scale),
            })
        }
        _ => None,
    }
}

pub fn init<BackendData: Backend + 'static>(
    handle: LoopHandle<'static, AnvilState<BackendData>>,
) -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let path = PathBuf::from(runtime).join("bulba-comp.sock");

    if path.exists() {
        if std::os::unix::net::UnixStream::connect(&path).is_ok() {
            tracing::warn!(?path, "another compositor is already listening");
            return None;
        }
        let _ = std::fs::remove_file(&path);
    }

    let listener = UnixListener::bind(&path).ok()?;
    listener.set_nonblocking(true).ok()?;
    std::fs::set_permissions(&path, Permissions::from_mode(0o600)).ok()?;

    handle
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            |_, listener, state| {
                loop {
                    let Ok((mut stream, _)) = listener.accept() else {
                        break;
                    };
                    stream
                        .set_read_timeout(Some(Duration::from_millis(100)))
                        .ok();
                    let mut line = String::new();
                    let read = BufReader::new((&stream).take(128)).read_line(&mut line);
                    let response = match read.ok().and_then(|_| parse_command(line.trim())) {
                        Some(Command::Workspace(index)) => {
                            if state.switch_workspace(index) {
                                state.workspace_status()
                            } else {
                                "error\n".to_string()
                            }
                        }
                        Some(Command::Query) => state.workspace_status(),
                        Some(Command::CloseFocused) => {
                            state.close_focused_window();
                            state.workspace_status()
                        }
                        Some(Command::DisplayList) => render_list(&state.display_entries()),
                        Some(Command::DisplaySet { key, mode, scale }) => {
                            match state.display_set(&key, mode, scale) {
                                Ok(ok) => ok,
                                Err(err) => format!("error {err}\n"),
                            }
                        }
                        Some(Command::DisplayAuto { key }) => match state.display_auto(&key) {
                            Ok(ok) => ok,
                            Err(err) => format!("error {err}\n"),
                        },
                        None => "error\n".to_string(),
                    };
                    let _ = stream.write_all(response.as_bytes());
                }
                Ok(PostAction::Continue)
            },
        )
        .ok()?;

    tracing::info!(?path, "compositor control socket ready");
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(w: i32, h: i32, mhz: i32) -> ModeSpec {
        ModeSpec {
            width: w,
            height: h,
            refresh_mhz: mhz,
            interlaced: false,
        }
    }

    fn spec_i(w: i32, h: i32, mhz: i32) -> ModeSpec {
        ModeSpec {
            interlaced: true,
            ..spec(w, h, mhz)
        }
    }

    #[test]
    fn parses_only_workspace_commands() {
        assert_eq!(parse_command("workspace"), Some(Command::Query));
        assert_eq!(parse_command("workspace 1"), Some(Command::Workspace(0)));
        assert_eq!(
            parse_command(&format!("workspace {WORKSPACE_COUNT}")),
            Some(Command::Workspace(WORKSPACE_COUNT - 1))
        );
        assert_eq!(parse_command("close"), Some(Command::CloseFocused));
        assert_eq!(parse_command("workspace 0"), None);
        assert_eq!(parse_command("workspace 5"), None);
        assert_eq!(parse_command("workspace 1 extra"), None);
        assert_eq!(parse_command("spawn sh"), None);
    }

    #[test]
    fn parses_display_commands() {
        assert_eq!(parse_command("display-list"), Some(Command::DisplayList));
        assert_eq!(
            parse_command("display-auto Virtual-1"),
            Some(Command::DisplayAuto {
                key: "Virtual-1".into()
            })
        );
        assert_eq!(
            parse_command("display-set Virtual-1 1280x800@60"),
            Some(Command::DisplaySet {
                key: "Virtual-1".into(),
                mode: spec(1280, 800, 60000),
                scale: None,
            })
        );
        assert_eq!(
            parse_command("display-set ABC123 2560x1440@165 1.25"),
            Some(Command::DisplaySet {
                key: "ABC123".into(),
                mode: spec(2560, 1440, 165000),
                scale: Some(1.25),
            })
        );
        // Explicit interlaced set: `i` suffix carries the flag.
        assert_eq!(
            parse_command("display-set DP-1 1920x1080@120i"),
            Some(Command::DisplaySet {
                key: "DP-1".into(),
                mode: spec_i(1920, 1080, 120000),
                scale: None,
            })
        );
    }

    #[test]
    fn rejects_bad_display_commands() {
        assert_eq!(parse_command("display-list extra"), None);
        assert_eq!(parse_command("display-auto"), None);
        assert_eq!(parse_command("display-auto a b"), None);
        assert_eq!(parse_command("display-set Virtual-1"), None);
        assert_eq!(parse_command("display-set Virtual-1 1280x800"), None);
        assert_eq!(parse_command("display-set Virtual-1 1280x800@0"), None);
        assert_eq!(parse_command("display-set Virtual-1 1280x800@60 0"), None);
        assert_eq!(parse_command("display-set Virtual-1 1280x800@60 -1"), None);
        assert_eq!(parse_command("display-set Virtual-1 1280x800@60 x"), None);
        assert_eq!(parse_command("display-set Virtual-1 1280x800@60 1 extra"), None);
    }

    #[test]
    fn parses_and_formats_modes() {
        assert_eq!(parse_mode("1280x800@60"), Some(spec(1280, 800, 60000)));
        assert_eq!(
            parse_mode("2560x1440@59.94"),
            Some(spec(2560, 1440, 59940))
        );
        assert_eq!(parse_mode("0x800@60"), None);
        assert_eq!(parse_mode("1280x800@"), None);
        assert_eq!(parse_mode("1280x800"), None);
        assert_eq!(format_mode(spec(1280, 800, 60000)), "1280x800@60");
        assert_eq!(format_mode(spec(2560, 1440, 59940)), "2560x1440@59.94");
        assert_eq!(format_mode(spec(1920, 1080, 60027)), "1920x1080@60.027");
        assert_eq!(format_mode(spec(1920, 1080, 60500)), "1920x1080@60.5");
        // Interlaced: `i` suffix round-trips through parse/format.
        assert_eq!(parse_mode("1920x1080@60i"), Some(spec_i(1920, 1080, 60000)));
        assert_eq!(
            parse_mode("1920x1080@59.94i"),
            Some(spec_i(1920, 1080, 59940))
        );
        assert_eq!(format_mode(spec_i(1920, 1080, 120000)), "1920x1080@120i");
        assert_eq!(format_mode(spec_i(1920, 1080, 59940)), "1920x1080@59.94i");
        assert_eq!(parse_mode("1920x1080@60x"), None);
    }

    #[test]
    fn picks_max_refresh_at_native() {
        let modes = vec![
            spec(3840, 2160, 60000),
            spec(3840, 2160, 144000),
            spec(1920, 1080, 240000),
        ];
        // Preferred 4K60 must not hide 4K144; smaller-size 240 stays unused.
        assert_eq!(
            pick_auto(&modes, Some(spec(3840, 2160, 60000))),
            Some(spec(3840, 2160, 144000))
        );
        // No preferred: largest area is native.
        assert_eq!(pick_auto(&modes, None), Some(spec(3840, 2160, 144000)));
        assert_eq!(pick_auto(&[], None), None);
        // Preferred size not advertised: fall back to largest area.
        assert_eq!(
            pick_auto(&modes, Some(spec(1280, 720, 60000))),
            Some(spec(3840, 2160, 144000))
        );
    }

    #[test]
    fn finds_mode_within_tolerance_only() {
        let modes = vec![spec(1920, 1080, 60027), spec(1920, 1080, 144000)];
        assert_eq!(
            find_mode(&modes, spec(1920, 1080, 60000)),
            Some(spec(1920, 1080, 60027))
        );
        assert_eq!(find_mode(&modes, spec(1920, 1080, 62000)), None);
        assert_eq!(find_mode(&modes, spec(1280, 800, 60000)), None);
    }

    #[test]
    fn find_mode_tolerance_boundary_is_exact() {
        let modes = vec![spec(1920, 1080, 60000)];
        // Exactly 1500 mHz away accepts (inclusive), 1501 mHz rejects.
        assert_eq!(
            find_mode(&modes, spec(1920, 1080, 61500)),
            Some(spec(1920, 1080, 60000))
        );
        assert_eq!(
            find_mode(&modes, spec(1920, 1080, 58500)),
            Some(spec(1920, 1080, 60000))
        );
        assert_eq!(find_mode(&modes, spec(1920, 1080, 61501)), None);
        assert_eq!(find_mode(&modes, spec(1920, 1080, 58499)), None);
    }

    #[test]
    fn find_mode_explicit_interlaced_rules() {
        // 1080p120i advertises doubled refresh 120000.
        let modes = vec![spec(1920, 1080, 60000), spec_i(1920, 1080, 120000)];
        // Explicit `i` request matches the interlaced mode.
        assert_eq!(
            find_mode(&modes, spec_i(1920, 1080, 120000)),
            Some(spec_i(1920, 1080, 120000))
        );
        // Progressive request matching only the interlaced refresh
        // may still select it (manual explicit set).
        assert_eq!(
            find_mode(&modes, spec(1920, 1080, 120000)),
            Some(spec_i(1920, 1080, 120000))
        );
        // Progressive request prefers the progressive mode.
        assert_eq!(
            find_mode(&modes, spec(1920, 1080, 60000)),
            Some(spec(1920, 1080, 60000))
        );
        // Interlaced request never falls back to a progressive mode.
        assert_eq!(find_mode(&modes, spec_i(1920, 1080, 60000)), None);
    }

    #[test]
    fn auto_pick_drops_interlaced_at_native_size() {
        // r21 fixture: 1080p60 prog, 1080p120i (real 60, doubled
        // refresh 120000 advertised), 1080p144 prog -> auto picks 144p.
        let modes = vec![
            spec(1920, 1080, 60000),
            spec_i(1920, 1080, 120000),
            spec(1920, 1080, 144000),
        ];
        assert_eq!(
            pick_auto(&modes, Some(spec(1920, 1080, 60000))),
            Some(spec(1920, 1080, 144000))
        );
        // [1080p60p, 1080p120i] -> picks 60p, NOT 120i.
        let modes = vec![spec(1920, 1080, 60000), spec_i(1920, 1080, 120000)];
        assert_eq!(
            pick_auto(&modes, Some(spec(1920, 1080, 60000))),
            Some(spec(1920, 1080, 60000))
        );
        // Only interlaced at native size: still a usable pick.
        let modes = vec![spec_i(1920, 1080, 120000)];
        assert_eq!(
            pick_auto(&modes, Some(spec_i(1920, 1080, 120000))),
            Some(spec_i(1920, 1080, 120000))
        );
    }

    #[test]
    fn keys_follow_serial_then_make_model_then_name() {
        assert_eq!(display_key("Dell", "U2720Q", "ABC123", "DP-1"), "ABC123");
        // Dummy/Unknown serial: connector name suffix distinguishes twins.
        assert_eq!(
            display_key("Dell", "U2720Q", "Unknown", "DP-1"),
            "Dell-U2720Q-DP-1"
        );
        assert_eq!(display_key("Dell", "U2720Q", "", "DP-1"), "Dell-U2720Q-DP-1");
        assert_eq!(display_key("Unknown", "Unknown", "", "DP-1"), "DP-1");
        assert_eq!(
            display_key("QEMU", "Virtual", "", "Virtual-1"),
            "QEMU-Virtual-Virtual-1"
        );
    }

    #[test]
    fn dummy_serial_twins_get_distinct_keys_and_match() {
        let key1 = display_key("Dell", "U2720Q", "Unknown", "DP-1");
        let key2 = display_key("Dell", "U2720Q", "Unknown", "DP-2");
        assert_ne!(key1, key2);
        let twin = |name: &str, key: String| DisplayEntry {
            name: name.into(),
            make: "Dell".into(),
            model: "U2720Q".into(),
            serial: "Unknown".into(),
            key,
            current: Some(spec(3840, 2160, 60000)),
            preferred: Some(spec(3840, 2160, 60000)),
            modes: vec![spec(3840, 2160, 60000)],
            scale: 1.0,
            vrr_supported: false,
        };
        let (twin1, twin2) = (twin("DP-1", key1.clone()), twin("DP-2", key2.clone()));
        // Suffixed key hits only its own twin (second twin included).
        assert!(key_matches(&twin2, &key2));
        assert!(!key_matches(&twin1, &key2));
        assert!(key_matches(&twin1, &key1));
        assert!(!key_matches(&twin2, &key1));
        // Plain make-model still accepted (first twin wins by find()).
        assert!(key_matches(&twin1, "Dell-U2720Q"));
        assert!(key_matches(&twin2, "Dell-U2720Q"));
        assert!(key_matches(&twin2, "DP-2"));
        // display.conf: a DP-2 section loads for DP-2 only, not DP-1.
        let content = "[output Dell-U2720Q-DP-2]\nmode=3840x2160@144\nscale=1.25\n";
        assert_eq!(
            saved_display_mode_for(
                content,
                &conf_keys("Dell", "U2720Q", "Unknown", "DP-2")
            ),
            Some((spec(3840, 2160, 144000), Some(1.25)))
        );
        assert_eq!(
            saved_display_mode_for(
                content,
                &conf_keys("Dell", "U2720Q", "Unknown", "DP-1")
            ),
            None
        );
    }

    #[test]
    fn key_matching_accepts_all_key_forms() {
        let entry = DisplayEntry {
            name: "DP-1".into(),
            make: "Dell".into(),
            model: "U2720Q".into(),
            serial: "ABC123".into(),
            key: "ABC123".into(),
            current: Some(spec(3840, 2160, 60000)),
            preferred: Some(spec(3840, 2160, 60000)),
            modes: vec![spec(3840, 2160, 60000), spec(3840, 2160, 144000)],
            scale: 1.0,
            vrr_supported: true,
        };
        for key in ["ABC123", "Dell-U2720Q-ABC123", "Dell-U2720Q", "DP-1", "Dell-U2720Q-DP-1"] {
            assert!(key_matches(&entry, key), "{key}");
        }
        assert!(!key_matches(&entry, "HDMI-1"));
        assert!(!key_matches(&entry, ""));
    }

    #[test]
    fn renders_list_lines() {
        let entry = DisplayEntry {
            name: "Virtual-1".into(),
            make: "QEMU".into(),
            model: "Virtual".into(),
            serial: "Unknown".into(),
            key: "QEMU-Virtual-Virtual-1".into(),
            current: Some(spec(1280, 800, 60000)),
            preferred: Some(spec(1280, 800, 60000)),
            modes: vec![spec(1280, 800, 60000), spec_i(1920, 1080, 120000)],
            scale: 1.0,
            vrr_supported: false,
        };
        let rendered = render_list(&[entry]);
        assert!(rendered.contains("output name=Virtual-1"), "{rendered}");
        assert!(rendered.contains("key=QEMU-Virtual-Virtual-1"), "{rendered}");
        assert!(rendered.contains("current=1280x800@60"), "{rendered}");
        assert!(rendered.contains("scale=1 "), "{rendered}");
        assert!(rendered.contains("vrr=false"), "{rendered}");
        assert!(rendered.contains("modes=2"), "{rendered}");
        assert!(rendered.contains("max=1280x800@60"), "{rendered}");
        assert!(rendered.contains("mode 1280x800@60\n"), "{rendered}");
        assert!(rendered.contains("mode 1920x1080@120i\n"), "{rendered}");
    }

    #[test]
    fn display_conf_roundtrip_and_replace() {
        let first = upsert_display_conf("", "ABC123", spec(2560, 1440, 165000), Some(1.25));
        assert_eq!(
            saved_display_mode_for(&first, &["ABC123".into()]),
            Some((spec(2560, 1440, 165000), Some(1.25)))
        );
        let with_other = format!("{first}[output HDMI-9]\nmode=1920x1080@60\n");
        let replaced = upsert_display_conf(
            &with_other,
            "ABC123",
            spec(3840, 2160, 60000),
            None,
        );
        assert_eq!(replaced.matches("[output ABC123]").count(), 1);
        assert!(replaced.contains("[output HDMI-9]"));
        assert_eq!(
            saved_display_mode_for(&replaced, &["ABC123".into()]),
            Some((spec(3840, 2160, 60000), None))
        );
        assert_eq!(
            saved_display_mode_for(&replaced, &["HDMI-9".into()]),
            Some((spec(1920, 1080, 60000), None))
        );
        assert_eq!(saved_display_mode_for("garbage\n", &["ABC123".into()]), None);
        assert_eq!(saved_display_mode_for(&replaced, &["nope".into()]), None);
        // Interlaced saved mode round-trips with its `i` suffix.
        let interlaced = upsert_display_conf("", "ABC123", spec_i(1920, 1080, 120000), Some(1.0));
        assert!(interlaced.contains("mode=1920x1080@120i"), "{interlaced}");
        assert_eq!(
            saved_display_mode_for(&interlaced, &["ABC123".into()]),
            Some((spec_i(1920, 1080, 120000), Some(1.0)))
        );
        // Non-finite / non-positive saved scale invalidates the entry.
        for bad in ["scale=inf", "scale=-inf", "scale=NaN", "scale=0", "scale=-1.25", "scale=garbage"] {
            let content = format!("[output ABC123]\nmode=2560x1440@165\n{bad}\n");
            assert_eq!(
                saved_display_mode_for(&content, &["ABC123".into()]),
                None,
                "{bad}"
            );
        }
    }

    #[test]
    fn auto_without_scale_keeps_saved_scale() {
        // Set with scale=1.5, then display-auto (no scale arg): the
        // persisted scale stays 1.5 instead of being dropped.
        let set = upsert_display_conf("", "ABC123", spec(2560, 1440, 165000), Some(1.5));
        let auto = upsert_display_conf(
            &set,
            "ABC123",
            spec(3840, 2160, 144000),
            Some(display_persist_scale(None, 1.5)),
        );
        assert!(auto.contains("scale=1.5"), "{auto}");
        assert_eq!(
            saved_display_mode_for(&auto, &["ABC123".into()]),
            Some((spec(3840, 2160, 144000), Some(1.5)))
        );
        // Explicit scale still wins over the current scale.
        assert_eq!(display_persist_scale(Some(2.0), 1.5), 2.0);
        assert_eq!(display_persist_scale(None, 1.25), 1.25);
    }

    #[test]
    fn boot_saved_leg_nearest_match_and_stale_miss() {
        // Boot precedence (module docs): the saved leg owned here is
        // nearest-match resolution of the saved mode; a stale saved
        // mode misses (None) and the udev caller falls back to
        // CRTC-current (fb0 fallback), then auto at the preferred
        // size, at scale 1.0. That current/auto leg is asserted by
        // the udev.rs `initial_pick_*` tests (outside this file).
        let modes = vec![spec(1920, 1080, 60000), spec(1920, 1080, 59940)];
        let saved = saved_display_mode_for(
            "[output ABC123]\nmode=1920x1080@59.95\nscale=1.25\n",
            &["ABC123".into()],
        );
        assert_eq!(saved, Some((spec(1920, 1080, 59950), Some(1.25))));
        // Nearest advertised mode wins, not the first advertised.
        assert_eq!(
            saved.and_then(|(mode, _)| find_mode(&modes, mode)),
            Some(spec(1920, 1080, 59940))
        );
        // Stale saved mode (not advertised within tolerance): miss.
        let stale = saved_display_mode_for(
            "[output ABC123]\nmode=3840x2160@60\nscale=1.25\n",
            &["ABC123".into()],
        );
        assert_eq!(stale.and_then(|(mode, _)| find_mode(&modes, mode)), None);
    }
}
