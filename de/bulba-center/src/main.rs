//! Bulba Center: system updates and the package store, both backed by `bulb`.
use libadwaita as adw;

use adw::prelude::*;
use gtk4 as gtk;
use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;
use std::thread;

const APP_ID: &str = "org.bulbaos.Center";
const GENERIC_ICON: &str = "application-x-executable-symbolic";
// Checkmark badge for the terminal installed state. object-select-symbolic ships
// in Adwaita; emblem-ok-symbolic does not (audit r14/adwaita-canon: absent from
// target overlay stock), so it must not be used here.
const INSTALLED_ICON: &str = "object-select-symbolic";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        load_css();
        apply_saved_theme();
    });
    app.connect_activate(build_ui);
    app.run()
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    // Caption-sized text comes from the Adwaita `caption` class where used;
    // this class only carries the monospace family, no custom font-size.
    let accent = load_palette_accent(palette_is_light(&saved_theme_mode()));
    let css = format!(
        "{}\n.bulba-mono {{ font-family: monospace; }}",
        palette_css(&accent)
    );
    provider.load_from_data(&css);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Bulba theme-file mapping, copied exactly from bulba-settings (`theme.conf`
/// read as `~/.config/bulba/theme`): light -> ForceLight, dark -> ForceDark,
/// anything else (incl. auto/missing) -> Default.
fn theme_color_scheme(mode: &str) -> adw::ColorScheme {
    match mode {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    }
}

fn saved_theme_mode() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    std::fs::read_to_string(format!("{home}/.config/bulba/theme"))
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn apply_saved_theme() {
    adw::StyleManager::default().set_color_scheme(theme_color_scheme(&saved_theme_mode()));
}

/// Palette section selection, same as bulba-installer: only an explicit
/// `light` theme reads `[light]`; auto/dark/missing read `[dark]`.
fn palette_is_light(mode: &str) -> bool {
    mode.trim() == "light"
}

fn valid_hex6(value: &str) -> bool {
    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `accent` from one `[section]` of a bulba palette file, 6-hex validated.
/// Same section/accent parsing as bulba-shell `parse_palette` (accent only).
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
            return valid_hex6(value).then(|| format!("#{value}"));
        }
    }
    None
}

/// `~/.config/bulba/palette` first, then `/etc/bulba/palette`; invalid or
/// missing accents fall through to the per-scheme default from bulba-shell.
fn load_palette_accent(light: bool) -> String {
    let section = if light { "light" } else { "dark" };
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    for path in [
        format!("{home}/.config/bulba/palette"),
        "/etc/bulba/palette".to_string(),
    ] {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Some(accent) = palette_accent(&text, section) {
                return accent;
            }
        }
    }
    if light { "#ff8a00" } else { "#ffa62b" }.to_string()
}

/// Readable foreground for an accent from its perceived luminance.
///
/// Rule: normalized luminance `(0.2126r + 0.7152g + 0.0722b) / 255 > 0.55`
/// -> black, else white; same rule as bulba-installer `accent_fg`.
///
/// bulba-shell picks by WCAG contrast ratio instead (accent-fg-unify is
/// merged, 9f44bfe), so mid-tone accents can differ between the shell and
/// this app. Center and installer still share the normalized-luminance 0.55
/// rule; aligning them with the shell needs a new task.
fn accent_fg(accent: &str) -> &'static str {
    let hex = accent.strip_prefix('#').unwrap_or(accent);
    let channel = |start: usize| {
        u8::from_str_radix(hex.get(start..start + 2).unwrap_or("00"), 16).unwrap_or(0) as f32
    };
    let luminance = (0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)) / 255.0;
    if luminance > 0.55 {
        "black"
    } else {
        "white"
    }
}

/// Adwaita named-color overrides so primary (`suggested-action`) buttons and
/// selected rows follow the palette accent instead of the stock blue.
fn palette_css(accent: &str) -> String {
    format!(
        "@define-color accent_bg_color {accent};\n\
         @define-color accent_color @accent_bg_color;\n\
         @define-color accent_fg_color {};\n\
         @define-color theme_selected_bg_color @accent_bg_color;\n\
         @define-color theme_selected_fg_color @accent_fg_color;\n",
        accent_fg(accent)
    )
}

fn os_version() -> String {
    std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("PRETTY_NAME=").map(str::to_string))
        })
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "BulbaOS".into())
}

fn run_bulb(args: &[&str]) -> (bool, String) {
    match Command::new("bulb").args(args).output() {
        Ok(out) => {
            let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
            text.push_str(&String::from_utf8_lossy(&out.stderr));
            (out.status.success(), text)
        }
        Err(error) => (false, format!("cannot run bulb: {error}")),
    }
}

fn run_bulb_owned(args: &[String]) -> (bool, String) {
    let refs: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    run_bulb(&refs)
}

/// Run `work` on a background thread, deliver its result on the main context.
/// Copied from bulba-oobe `background` (options:26 path, see
/// bulba-oobe/src/main.rs background/command_async).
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

/// Async bulb invocation with the same argv as the former synchronous calls:
/// `bulb upgrade --dry-run`, `bulb upgrade`, `bulb search <q>`, `bulb install <pkg>`.
fn bulb_async<F>(args: Vec<String>, done: F)
where
    F: FnMut((bool, String)) + 'static,
{
    background(move || run_bulb_owned(&args), done);
}

fn toast(overlay: &adw::ToastOverlay, title: &str) {
    overlay.add_toast(adw::Toast::new(title));
}

/// Show or hide a busy spinner without unmapping it. A GtkSpinner that is
/// unmapped and mapped again does not restart its CSS animation (verified
/// under Xvfb with GTK 4.24: the second run froze), so visibility is toggled
/// through opacity and the spinner stays mapped.
fn set_busy(spinner: &gtk::Spinner, busy: bool) {
    spinner.set_opacity(if busy { 1.0 } else { 0.0 });
    if busy {
        spinner.start();
    } else {
        spinner.stop();
    }
}

/// Bump the shared action generation and return the value the caller's
/// background callback must capture. Pure so the guard table is unit-tested.
fn bump_generation(generation: &Cell<u64>) -> u64 {
    let next = generation.get() + 1;
    generation.set(next);
    next
}

/// True when another action started after `captured`: the callback must not
/// touch widgets then.
fn generation_is_stale(generation: &Cell<u64>, captured: u64) -> bool {
    generation.get() != captured
}

#[derive(Debug, PartialEq, Eq)]
struct SearchLine {
    name: String,
    version: String,
    description: String,
    installed: bool,
    /// Store metadata appended by newer `bulb search` output; all optional.
    icon: Option<String>,
    summary: Option<String>,
    license: Option<String>,
    size: Option<u64>,
}

/// Parse one `bulb search` line: `[●] name version trust repo desc`.
/// Returns None for blank/header/malformed (fewer than name+version) lines.
///
/// Newer output appends store metadata as tab-separated `key=value` fields
/// (`icon=`, `summary=`, `license=`, `size=`). Lines without tabs are the old
/// format and parse unchanged; unknown keys and bad values are ignored.
fn parse_search_line(line: &str) -> Option<SearchLine> {
    let mut fields = line.split('\t');
    let trimmed = fields.next()?.trim();
    let installed = trimmed.starts_with('●');
    let rest = if installed {
        trimmed.trim_start_matches('●').trim_start()
    } else {
        trimmed
    };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let name = *parts.first()?;
    if name == "NAME" {
        return None;
    }
    let version = *parts.get(1)?;
    let description = if parts.len() > 4 {
        parts[4..].join(" ")
    } else {
        String::new()
    };
    let mut hit = SearchLine {
        name: name.to_string(),
        version: version.to_string(),
        description,
        installed,
        icon: None,
        summary: None,
        license: None,
        size: None,
    };
    for field in fields {
        let Some((key, value)) = field.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "icon" => hit.icon = Some(value.to_string()),
            "summary" => hit.summary = Some(value.to_string()),
            "license" => hit.license = Some(value.to_string()),
            "size" => hit.size = value.parse().ok(),
            _ => {}
        }
    }
    Some(hit)
}

/// Clean row subtitle: version plus the long summary (or short description),
/// then license and size when the index knows them.
fn subtitle_for(hit: &SearchLine) -> String {
    let text = hit
        .summary
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&hit.description);
    let mut subtitle = if text.is_empty() {
        format!("Version {}", hit.version)
    } else {
        format!("Version {} · {}", hit.version, text)
    };
    if let Some(license) = hit.license.as_deref().filter(|l| !l.is_empty()) {
        subtitle.push_str(" · ");
        subtitle.push_str(license);
    }
    if let Some(size) = hit.size {
        subtitle.push_str(" · ");
        subtitle.push_str(&fmt_size(size));
    }
    subtitle
}

/// Human-readable byte size, same binary units as `bulb`'s util::fmt_size.
fn fmt_size(n: u64) -> String {
    const K: f64 = 1024.0;
    let n = n as f64;
    if n >= K * K * K {
        format!("{:.1} GiB", n / K / K / K)
    } else if n >= K * K {
        format!("{:.1} MiB", n / K / K)
    } else if n >= K {
        format!("{:.1} KiB", n / K)
    } else {
        format!("{n:.0} B")
    }
}

fn parse_desktop_icon(content: &str) -> Option<String> {
    content.lines().find_map(|line| {
        line.strip_prefix("Icon=")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    })
}

/// `Icon=` from `<pkg>.desktop` under the XDG application dirs, if present.
fn desktop_icon(package: &str) -> Option<String> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    match std::env::var("XDG_DATA_HOME") {
        Ok(dir) if !dir.is_empty() => dirs.push(dir.into()),
        _ => {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
            dirs.push(format!("{home}/.local/share").into());
        }
    }
    match std::env::var("XDG_DATA_DIRS") {
        Ok(dirs_env) if !dirs_env.is_empty() => {
            dirs.extend(dirs_env.split(':').map(std::path::PathBuf::from));
        }
        _ => {
            dirs.push("/usr/local/share".into());
            dirs.push("/usr/share".into());
        }
    }
    dirs.iter().find_map(|dir| {
        std::fs::read_to_string(dir.join("applications").join(format!("{package}.desktop")))
            .ok()
            .and_then(|content| parse_desktop_icon(&content))
    })
}

/// Prefix icon for a result row: the .desktop `Icon=` when an entry exists,
/// otherwise the generic executable symbolic icon.
fn prefix_icon(package: &str) -> String {
    desktop_icon(package).unwrap_or_else(|| GENERIC_ICON.into())
}

/// Terminal installed state vs actionable state for a result row.
/// Installed is permanent: row insensitive, badge shown, button hidden and
/// insensitive (never re-sensitised, the old :279 bug).
#[derive(Debug, PartialEq, Eq)]
struct RowState {
    row_sensitive: bool,
    button_visible: bool,
    button_sensitive: bool,
    show_installed_icon: bool,
}

fn row_state(installed: bool) -> RowState {
    if installed {
        RowState {
            row_sensitive: false,
            button_visible: false,
            button_sensitive: false,
            show_installed_icon: true,
        }
    } else {
        RowState {
            row_sensitive: true,
            button_visible: true,
            button_sensitive: true,
            show_installed_icon: false,
        }
    }
}

fn apply_row_state(
    row: &adw::ActionRow,
    button: &gtk::Button,
    installed_icon: &gtk::Image,
    state: &RowState,
) {
    row.set_sensitive(state.row_sensitive);
    button.set_visible(state.button_visible);
    button.set_sensitive(state.button_sensitive);
    installed_icon.set_visible(state.show_installed_icon);
}

fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Bulba Center")
        .default_width(880)
        .default_height(620)
        .build();

    let stack = adw::ViewStack::new();
    let overlay = adw::ToastOverlay::new();

    let updates = updates_page(&overlay);
    let store = store_page(&overlay);
    stack.add_titled(&updates, Some("updates"), "Updates");
    stack.add_titled(&store, Some("store"), "Apps");

    let switcher = adw::ViewSwitcher::builder()
        .policy(adw::ViewSwitcherPolicy::Wide)
        .stack(&stack)
        .build();

    let header = adw::HeaderBar::builder().title_widget(&switcher).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    overlay.set_child(Some(&stack));
    toolbar.set_content(Some(&overlay));

    window.set_content(Some(&toolbar));
    window.present();
}

/// Last `max_lines` lines of bulb output for the transaction log, with a
/// count of what was folded away.
fn output_tail(text: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max_lines {
        return lines.join("\n");
    }
    format!(
        "… {} earlier line(s)\n{}",
        lines.len() - max_lines,
        lines[lines.len() - max_lines..].join("\n")
    )
}

fn updates_page(overlay: &adw::ToastOverlay) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title("System")
        .description(&os_version())
        .build();

    let status = adw::ActionRow::builder()
        .title("Status")
        .subtitle("Not checked yet")
        .build();
    let spinner = gtk::Spinner::new();
    spinner.set_opacity(0.0);
    spinner.set_valign(gtk::Align::Center);
    status.add_suffix(&spinner);
    group.add(&status);

    let check = gtk::Button::with_label("Check for updates");
    check.add_css_class("pill");
    check.set_valign(gtk::Align::Center);
    let check_row = adw::ActionRow::builder().title("Updates").build();
    check_row.add_suffix(&check);
    group.add(&check_row);

    let apply = gtk::Button::with_label("Install");
    apply.add_css_class("suggested-action");
    apply.add_css_class("pill");
    apply.set_valign(gtk::Align::Center);
    apply.set_sensitive(false);
    apply.set_visible(false);
    let apply_row = adw::ActionRow::builder()
        .title("Install updates")
        .subtitle("Nothing to install")
        .build();
    apply_row.add_suffix(&apply);
    group.add(&apply_row);

    let up_to_date = adw::ActionRow::builder()
        .title("Everything is up to date")
        .subtitle("No updates available")
        .build();
    up_to_date.set_visible(false);
    group.add(&up_to_date);

    let error_row = adw::ActionRow::builder()
        .title("Update error")
        .subtitle("")
        .subtitle_lines(0)
        .subtitle_selectable(true)
        .build();
    error_row.add_css_class("error");
    error_row.set_visible(false);
    group.add(&error_row);

    // Log inside an ExpanderRow (child is a row, so the boxed group stays
    // valid); completion itself is reported with a Toast, not by opening it.
    let log_row = adw::ActionRow::builder()
        .title("Output")
        .subtitle("")
        .subtitle_lines(0)
        .subtitle_selectable(true)
        .build();
    log_row.add_css_class("bulba-mono");
    log_row.add_css_class("caption");
    let log_expander = adw::ExpanderRow::builder()
        .title("Transaction log")
        .subtitle("Last 12 lines of bulb output")
        .build();
    log_expander.add_row(&log_row);
    log_expander.set_visible(false);
    group.add(&log_expander);

    // Package upgrades above are not A/B slot updates, so only claim the
    // rollback that `bulb os rollback` actually implements.
    let rollback_row = adw::ActionRow::builder()
        .title("System rollback")
        .subtitle("After an A/B system update, `bulb os rollback` returns to the previous slot")
        .build();
    rollback_row.add_css_class("caption");
    group.add(&rollback_row);

    page.add(&group);

    // One generation for the check/install pair: every action start bumps it,
    // and a background callback that captured an older value returns without
    // touching widgets, so a slow check can never overwrite a later install
    // result (or vice versa). Same guard as the store search below.
    let generation = Rc::new(Cell::new(0u64));

    {
        let status = status.clone();
        let spinner = spinner.clone();
        let apply = apply.clone();
        let apply_row = apply_row.clone();
        let up_to_date = up_to_date.clone();
        let error_row = error_row.clone();
        let log_row = log_row.clone();
        let log_expander = log_expander.clone();
        let overlay = overlay.clone();
        let generation = generation.clone();
        check.connect_clicked(move |button| {
            let generation_now = bump_generation(&generation);
            button.set_sensitive(false);
            // Install may not start while the check is in flight.
            apply.set_sensitive(false);
            set_busy(&spinner, true);
            status.set_subtitle("Checking…");
            error_row.set_visible(false);
            up_to_date.set_visible(false);
            let button = button.clone();
            let status = status.clone();
            let spinner = spinner.clone();
            let apply = apply.clone();
            let apply_row = apply_row.clone();
            let up_to_date = up_to_date.clone();
            let error_row = error_row.clone();
            let log_row = log_row.clone();
            let log_expander = log_expander.clone();
            let overlay = overlay.clone();
            let generation = generation.clone();
            bulb_async(
                vec!["upgrade".into(), "--dry-run".into()],
                move |(ok, output)| {
                    if generation_is_stale(&generation, generation_now) {
                        return; // a later action owns the widgets
                    }
                    set_busy(&spinner, false);
                    let lines: Vec<&str> = output.lines().filter(|l| l.contains(" -> ")).collect();
                    let tail = output_tail(&output, 12);
                    if !ok {
                        apply.set_visible(false);
                        status.set_subtitle("Check failed");
                        error_row.set_subtitle(&tail);
                        error_row.set_visible(true);
                        log_row.set_subtitle(&tail);
                        log_expander.set_visible(true);
                        log_expander.set_expanded(true);
                        toast(&overlay, "Check failed");
                    } else if lines.is_empty() {
                        apply.set_visible(false);
                        apply.set_sensitive(false);
                        status.set_subtitle("Everything is up to date");
                        apply_row.set_subtitle("Nothing to install");
                        up_to_date.set_visible(true);
                        log_expander.set_visible(false);
                        toast(&overlay, "Everything is up to date");
                    } else {
                        status.set_subtitle(&format!("{} update(s) available", lines.len()));
                        apply_row.set_subtitle(&lines.join("\n"));
                        apply.set_visible(true);
                        apply.set_sensitive(true);
                        log_row.set_subtitle(&tail);
                        log_expander.set_visible(true);
                        toast(&overlay, &format!("{} update(s) available", lines.len()));
                    }
                    button.set_sensitive(true);
                },
            );
        });
    }

    {
        let status = status.clone();
        let spinner = spinner.clone();
        let apply_row = apply_row.clone();
        let up_to_date = up_to_date.clone();
        let error_row = error_row.clone();
        let log_row = log_row.clone();
        let log_expander = log_expander.clone();
        let overlay = overlay.clone();
        let check = check.clone();
        let generation = generation.clone();
        apply.connect_clicked(move |button| {
            let generation_now = bump_generation(&generation);
            button.set_sensitive(false);
            // Check may not start while the install is in flight.
            check.set_sensitive(false);
            set_busy(&spinner, true);
            status.set_subtitle("Installing…");
            error_row.set_visible(false);
            up_to_date.set_visible(false);
            let status = status.clone();
            let spinner = spinner.clone();
            let apply_row = apply_row.clone();
            let error_row = error_row.clone();
            let log_row = log_row.clone();
            let log_expander = log_expander.clone();
            let overlay = overlay.clone();
            let button = button.clone();
            let check = check.clone();
            let generation = generation.clone();
            bulb_async(vec!["upgrade".into()], move |(ok, output)| {
                if generation_is_stale(&generation, generation_now) {
                    return; // a later action owns the widgets
                }
                set_busy(&spinner, false);
                let tail = output_tail(&output, 12);
                log_row.set_subtitle(&tail);
                log_expander.set_visible(!tail.is_empty());
                if ok {
                    status.set_subtitle("Updates installed");
                    apply_row.set_subtitle("Restart applications to use new versions");
                    button.set_visible(false);
                    toast(&overlay, "Updates installed");
                } else {
                    status.set_subtitle("Install failed");
                    error_row.set_subtitle(&tail);
                    error_row.set_visible(true);
                    log_expander.set_expanded(true);
                    button.set_sensitive(true);
                    toast(&overlay, "Install failed");
                }
                check.set_sensitive(true);
            });
        });
    }

    page
}

fn store_page(overlay: &adw::ToastOverlay) -> gtk::Box {
    // No manual margins: the PreferencesPage below supplies the same clamp
    // rhythm as the Updates tab, so switching tabs no longer jumps measure.
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);

    // ponytail: `AdwSearchBar` is not exposed by the libadwaita 0.5 bindings
    // this crate pins (checked crate source: no SearchBar/Spinner types), so
    // the GtkSearchBar equivalent is bound to the entry instead. Upgrade
    // path: bump libadwaita to >=0.6 and swap in AdwSearchBar/AdwSpinner.
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search packages"));
    let spinner = gtk::Spinner::new();
    spinner.set_opacity(0.0);
    spinner.set_valign(gtk::Align::Center);
    let search_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    search_box.append(&search);
    search_box.append(&spinner);
    let search_bar = gtk::SearchBar::new();
    search_bar.set_show_close_button(false);
    search_bar.set_search_mode(true);
    search_bar.set_child(Some(&search_box));
    search_bar.connect_entry(&search);
    container.append(&search_bar);

    let page = adw::PreferencesPage::new();
    page.set_vexpand(true);
    let group = adw::PreferencesGroup::builder().title("Packages").build();
    let status = adw::ActionRow::builder()
        .title("Results")
        .subtitle("Type a name to search the configured repositories")
        .build();
    status.add_css_class("caption");
    group.add(&status);
    let empty = adw::ActionRow::builder()
        .title("No packages found")
        .subtitle("Try a different name")
        .build();
    empty.set_visible(false);
    group.add(&empty);
    page.add(&group);
    container.append(&page);

    let results: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::new(RefCell::new(Vec::new()));
    let generation = Rc::new(Cell::new(0u64));

    {
        let group = group.clone();
        let status = status.clone();
        let empty = empty.clone();
        let spinner = spinner.clone();
        let results = results.clone();
        let generation = generation.clone();
        let overlay = overlay.clone();
        search.connect_search_changed(move |entry| {
            generation.set(generation.get() + 1);
            let generation_now = generation.get();
            for row in results.borrow_mut().drain(..) {
                group.remove(&row);
            }
            let query = entry.text().to_string();
            if query.trim().len() < 2 {
                set_busy(&spinner, false);
                empty.set_visible(false);
                status.set_subtitle("Type a name to search the configured repositories");
                return;
            }
            status.set_subtitle("Searching…");
            set_busy(&spinner, true);
            let group = group.clone();
            let status = status.clone();
            let empty = empty.clone();
            let spinner = spinner.clone();
            let results = results.clone();
            let generation = generation.clone();
            let overlay = overlay.clone();
            bulb_async(vec!["search".into(), query], move |(ok, output)| {
                if generation.get() != generation_now {
                    return; // stale keystroke result
                }
                set_busy(&spinner, false);
                if !ok {
                    empty.set_visible(false);
                    status.set_subtitle("Search failed");
                    toast(&overlay, "Search failed");
                    return;
                }
                let mut count = 0;
                for line in output.lines().take(50) {
                    let Some(hit) = parse_search_line(line) else {
                        continue;
                    };
                    let subtitle = subtitle_for(&hit);
                    let row = adw::ActionRow::builder()
                        .title(hit.name.as_str())
                        .subtitle(&subtitle)
                        .build();
                    let icon_name = hit.icon.clone().unwrap_or_else(|| prefix_icon(&hit.name));
                    let icon = if icon_name.contains('/') {
                        if std::path::Path::new(&icon_name).exists() {
                            gtk::Image::from_file(&icon_name)
                        } else {
                            gtk::Image::from_icon_name(GENERIC_ICON)
                        }
                    } else {
                        gtk::Image::from_icon_name(&icon_name)
                    };
                    icon.set_pixel_size(32);
                    row.add_prefix(&icon);

                    let button = gtk::Button::with_label(if hit.installed {
                        "Installed"
                    } else {
                        "Install"
                    });
                    button.add_css_class("pill");
                    button.set_valign(gtk::Align::Center);
                    let installed_icon = gtk::Image::from_icon_name(INSTALLED_ICON);
                    installed_icon.set_pixel_size(16);
                    installed_icon.set_valign(gtk::Align::Center);
                    row.add_suffix(&button);
                    row.add_suffix(&installed_icon);
                    apply_row_state(&row, &button, &installed_icon, &row_state(hit.installed));

                    if !hit.installed {
                        let row_for_status = row.clone();
                        let icon_for_status = installed_icon.clone();
                        let package = hit.name.clone();
                        let subtitle_for_status = subtitle.clone();
                        let overlay_for_status = overlay.clone();
                        button.connect_clicked(move |button| {
                            button.set_sensitive(false);
                            row_for_status.set_subtitle("Installing…");
                            let package = package.clone();
                            let subtitle = subtitle_for_status.clone();
                            let overlay = overlay_for_status.clone();
                            let row = row_for_status.clone();
                            let button = button.clone();
                            let installed_icon = icon_for_status.clone();
                            bulb_async(vec!["install".into(), package.clone()], move |(ok, _)| {
                                if ok {
                                    apply_row_state(
                                        &row,
                                        &button,
                                        &installed_icon,
                                        &row_state(true),
                                    );
                                    row.set_subtitle(&subtitle);
                                    toast(&overlay, &format!("Installed {package}"));
                                } else {
                                    apply_row_state(
                                        &row,
                                        &button,
                                        &installed_icon,
                                        &row_state(false),
                                    );
                                    row.set_subtitle(&format!("Install failed · {subtitle}"));
                                    toast(&overlay, &format!("Install failed: {package}"));
                                }
                            });
                        });
                    }

                    group.add(&row);
                    results.borrow_mut().push(row);
                    count += 1;
                }
                status.set_subtitle(&if count == 0 {
                    empty.set_visible(true);
                    "No packages found".to_string()
                } else {
                    empty.set_visible(false);
                    format!("{count} result(s)")
                });
            });
        });
    }

    container
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_line() {
        let hit =
            parse_search_line("● firefox              130.0         trusted     repo  Web browser")
                .unwrap();
        assert_eq!(hit.name, "firefox");
        assert_eq!(hit.version, "130.0");
        assert_eq!(hit.description, "Web browser");
        assert!(hit.installed);
        assert_eq!(hit.icon, None);
        assert_eq!(hit.summary, None);
        assert_eq!(hit.license, None);
        assert_eq!(hit.size, None);
    }

    #[test]
    fn extended_metadata_is_parsed_and_old_lines_stay_compatible() {
        let old = "firefox 130.0 trusted repo Web browser";
        let hit = parse_search_line(old).unwrap();
        assert_eq!(hit.summary, None);
        assert_eq!(subtitle_for(&hit), "Version 130.0 · Web browser");

        let extended = "● firefox 130.0 trusted repo Web browser\
            \ticon=/usr/share/icons/firefox.png\tsummary=Fast, private browsing\
            \tlicense=MPL-2.0\tsize=1572864\thomepage=https://mozilla.org";
        let hit = parse_search_line(extended).unwrap();
        assert_eq!(hit.description, "Web browser");
        assert_eq!(hit.icon.as_deref(), Some("/usr/share/icons/firefox.png"));
        assert_eq!(hit.summary.as_deref(), Some("Fast, private browsing"));
        assert_eq!(hit.license.as_deref(), Some("MPL-2.0"));
        assert_eq!(hit.size, Some(1_572_864));

        // Unknown keys, empty values and a bad size are ignored.
        let partial = parse_search_line("foo 1.0 r x d\ticon=\tbogus\tsize=huge");
        let partial = partial.unwrap();
        assert_eq!(partial.icon, None);
        assert_eq!(partial.size, None);
    }

    #[test]
    fn size_is_human_readable() {
        assert_eq!(fmt_size(0), "0 B");
        assert_eq!(fmt_size(512), "512 B");
        assert_eq!(fmt_size(1536), "1.5 KiB");
        assert_eq!(fmt_size(12 * 1024 * 1024), "12.0 MiB");
        assert_eq!(fmt_size(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }

    #[test]
    fn uninstalled_line() {
        let hit =
            parse_search_line("  firefox              130.0         trusted     repo  Web browser")
                .unwrap();
        assert_eq!(hit.name, "firefox");
        assert_eq!(hit.version, "130.0");
        assert!(!hit.installed);
    }

    #[test]
    fn malformed_lines() {
        assert!(parse_search_line("").is_none());
        assert!(parse_search_line("   ").is_none());
        assert!(parse_search_line("●").is_none());
        assert!(parse_search_line("●   ").is_none());
        assert!(parse_search_line("firefox").is_none());
        assert!(parse_search_line("NAME  VERSION TRUST REPO DESC").is_none());
    }

    #[test]
    fn subtitle_is_clean() {
        let hit = parse_search_line("● firefox 130.0 trusted repo Web browser").unwrap();
        assert_eq!(subtitle_for(&hit), "Version 130.0 · Web browser");
        assert!(!subtitle_for(&hit).contains('●'));
        assert!(!subtitle_for(&hit).contains("firefox"));
        let bare = parse_search_line("firefox 130.0 trusted repo").unwrap();
        assert_eq!(subtitle_for(&bare), "Version 130.0");
    }

    #[test]
    fn subtitle_prefers_summary_and_appends_license_and_size() {
        let hit = parse_search_line(
            "foo 1.0 r x short desc\tsummary=Long summary\tlicense=MIT\tsize=2048",
        )
        .unwrap();
        assert_eq!(
            subtitle_for(&hit),
            "Version 1.0 · Long summary · MIT · 2.0 KiB"
        );
        let desc_only = parse_search_line("foo 1.0 r x short desc\tsize=1").unwrap();
        assert_eq!(subtitle_for(&desc_only), "Version 1.0 · short desc · 1 B");
    }

    #[test]
    fn desktop_icon_parsed() {
        assert_eq!(
            parse_desktop_icon("[Desktop Entry]\nName=X\nIcon=firefox\nExec=x\n").as_deref(),
            Some("firefox")
        );
        assert_eq!(
            parse_desktop_icon("Icon=/usr/share/pixmaps/x.png\n").as_deref(),
            Some("/usr/share/pixmaps/x.png")
        );
        assert!(parse_desktop_icon("#Icon=off\nName=X\n").is_none());
        assert!(parse_desktop_icon("Icon=\n").is_none());
        assert_eq!(prefix_icon("bulba-nonexistent-package-xyz"), GENERIC_ICON);
    }

    #[test]
    fn installed_state_is_terminal() {
        assert_eq!(
            row_state(true),
            RowState {
                row_sensitive: false,
                button_visible: false,
                button_sensitive: false,
                show_installed_icon: true,
            }
        );
        assert_eq!(
            row_state(false),
            RowState {
                row_sensitive: true,
                button_visible: true,
                button_sensitive: true,
                show_installed_icon: false,
            }
        );
    }

    #[test]
    fn theme_mapping_matches_settings() {
        assert_eq!(theme_color_scheme("light"), adw::ColorScheme::ForceLight);
        assert_eq!(theme_color_scheme("dark"), adw::ColorScheme::ForceDark);
        assert_eq!(theme_color_scheme("auto"), adw::ColorScheme::Default);
        assert_eq!(theme_color_scheme(""), adw::ColorScheme::Default);
        assert_eq!(theme_color_scheme("weird"), adw::ColorScheme::Default);
    }

    #[test]
    fn palette_section_follows_saved_theme() {
        assert!(palette_is_light("light"));
        assert!(palette_is_light(" light \n"));
        assert!(!palette_is_light("dark"));
        assert!(!palette_is_light("auto"));
        assert!(!palette_is_light(""));
    }

    #[test]
    fn palette_accent_parsed_and_validated() {
        let text = "[dark]\naccent=ffa62b\nbg=000000\n[light]\naccent=ff8a00\n";
        assert_eq!(palette_accent(text, "dark").as_deref(), Some("#ffa62b"));
        assert_eq!(palette_accent(text, "light").as_deref(), Some("#ff8a00"));
        assert_eq!(palette_accent("[dark]\naccent=red\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\naccent=12345\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\naccent=gggggg\n", "dark"), None);
        assert_eq!(palette_accent("[light]\naccent=ff8a00\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\nbg=000000\n", "dark"), None);
        assert_eq!(palette_accent("accent=ffa62b\n", "dark"), None);
    }

    #[test]
    fn accent_foreground_uses_luminance() {
        assert_eq!(accent_fg("#ffa62b"), "black");
        assert_eq!(accent_fg("#ff8a00"), "black");
        assert_eq!(accent_fg("#ffffff"), "black");
        assert_eq!(accent_fg("#101010"), "white");
        assert_eq!(accent_fg("#000000"), "white");
        assert_eq!(accent_fg("bad"), "white");
    }

    #[test]
    fn accent_foreground_threshold_is_normalized_luminance() {
        // 140/255 = 0.549 -> white, 141/255 = 0.553 -> black: the cutoff is
        // 0.55 of the normalized weighted sum, not a raw >165 (0.647) sum.
        assert_eq!(accent_fg("#8c8c8c"), "white");
        assert_eq!(accent_fg("#8d8d8d"), "black");
    }

    #[test]
    fn palette_css_overrides_accent_and_selection() {
        let css = palette_css("#101010");
        assert!(css.contains("@define-color accent_bg_color #101010;"));
        assert!(css.contains("@define-color accent_fg_color white;"));
        assert!(css.contains("@define-color theme_selected_bg_color @accent_bg_color;"));
    }

    #[test]
    fn output_tail_keeps_last_lines() {
        assert_eq!(output_tail("a\nb\nc\n", 2), "… 1 earlier line(s)\nb\nc");
        assert_eq!(output_tail("a\nb\n", 2), "a\nb");
        assert_eq!(output_tail("", 2), "");
    }

    #[test]
    fn updates_generation_guard_table() {
        let generation = Cell::new(0u64);
        assert!(!generation_is_stale(&generation, 0));
        // check starts: its callback is current
        let check = bump_generation(&generation);
        assert_eq!(check, 1);
        assert!(!generation_is_stale(&generation, check));
        // install starts while the check is still in flight: check is stale
        let install = bump_generation(&generation);
        assert_eq!(install, 2);
        assert!(generation_is_stale(&generation, check));
        assert!(!generation_is_stale(&generation, install));
        // a later check makes the install callback stale too
        let check2 = bump_generation(&generation);
        assert!(generation_is_stale(&generation, install));
        assert!(!generation_is_stale(&generation, check2));
        // the newest callback always wins, however often it is replayed
        assert!(!generation_is_stale(&generation, check2));
        assert!(generation_is_stale(&generation, check));
    }
}
