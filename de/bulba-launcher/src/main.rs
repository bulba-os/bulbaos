//! Bulba Launcher: a rofi-style application launcher in GTK4 + libadwaita.
//!
//! One process per invocation (rofi model): the window presents, and the
//! process exits when the window closes on Escape or loses focus.

use std::{cell::Cell, collections::HashSet, env, fs, path::PathBuf, process::Command, rc::Rc};

use gtk::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;

const APP_ID: &str = "org.bulbaos.Launcher";
const FALLBACK_ICON: &str = "application-x-executable-symbolic";

#[derive(Clone, Debug, PartialEq, Eq)]
struct DesktopEntry {
    /// Desktop file id, used for gio::DesktopAppInfo lookups.
    id: Option<String>,
    name: String,
    exec: String,
    icon: Option<String>,
    terminal: bool,
}

/// Parse the [Desktop Entry] group of a .desktop file. Returns None for
/// NoDisplay entries and for anything that is not an application (or has no
/// Name/Exec).
fn parse_desktop(text: &str) -> Option<DesktopEntry> {
    let mut in_entry = false;
    let mut name = None;
    let mut exec = None;
    let mut icon = None;
    let mut terminal = false;
    let mut no_display = false;
    let mut app_type = None;

    for raw in text.lines() {
        let line = raw.trim();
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
            app_type = Some(value.to_string());
        } else if let Some(value) = line.strip_prefix("NoDisplay=") {
            no_display = value.trim() == "true";
        } else if let Some(value) = line.strip_prefix("Terminal=") {
            terminal = value.trim() == "true";
        }
    }

    if no_display
        || app_type
            .as_deref()
            .is_some_and(|kind| kind != "Application")
    {
        return None;
    }

    Some(DesktopEntry {
        id: None,
        name: name?,
        exec: exec?,
        icon,
        terminal,
    })
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match env::var_os("XDG_DATA_HOME").filter(|home| !home.is_empty()) {
        Some(home) => dirs.push(PathBuf::from(home).join("applications")),
        None => {
            if let Some(home) = env::var_os("HOME") {
                dirs.push(PathBuf::from(home).join(".local/share/applications"));
            }
        }
    }
    let data_dirs =
        env::var_os("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(
        env::split_paths(&data_dirs)
            .filter(|dir| !dir.as_os_str().is_empty())
            .map(|dir| dir.join("applications")),
    );
    dirs
}

fn load_entries() -> Vec<DesktopEntry> {
    load_entries_from(&application_dirs())
}

fn load_entries_from(dirs: &[PathBuf]) -> Vec<DesktopEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for dir in dirs {
        let Ok(read_dir) = fs::read_dir(dir) else {
            continue;
        };
        for file in read_dir.flatten() {
            let path = file.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("desktop") {
                continue;
            }
            let Some(id) = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if seen.contains(&id) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(mut entry) = parse_desktop(&text) {
                entry.id = Some(id.clone());
                seen.insert(id);
                entries.push(entry);
            }
        }
    }
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Score {
    /// 0 = exact name prefix, 1 = subsequence.
    tier: u8,
    /// Smaller is better: extra name length or skipped characters.
    penalty: usize,
}

fn match_score(query: &str, name: &str) -> Option<Score> {
    if query.is_empty() {
        return Some(Score {
            tier: 0,
            penalty: 0,
        });
    }
    let query = query.to_lowercase();
    let name = name.to_lowercase();
    if name.starts_with(&query) {
        return Some(Score {
            tier: 0,
            penalty: name.chars().count(),
        });
    }
    let name_chars: Vec<char> = name.chars().collect();
    let mut position = 0;
    let mut penalty = 0;
    for wanted in query.chars() {
        let found = name_chars[position..].iter().position(|c| *c == wanted)?;
        penalty += found;
        position += found + 1;
    }
    Some(Score { tier: 1, penalty })
}

fn filter_entries(entries: &[DesktopEntry], query: &str) -> Vec<DesktopEntry> {
    let mut scored: Vec<(Score, &DesktopEntry)> = entries
        .iter()
        .filter_map(|entry| match_score(query, &entry.name).map(|score| (score, entry)))
        .collect();
    scored.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.name.to_lowercase().cmp(&right.1.name.to_lowercase()))
    });
    scored.into_iter().map(|(_, entry)| entry.clone()).collect()
}

/// Split an Exec line the simple way and drop the field codes the launcher
/// cannot fill in (%u/%f/%U/%F).
fn exec_argv(exec: &str) -> Vec<String> {
    exec.split_whitespace()
        .filter(|argument| !matches!(*argument, "%u" | "%f" | "%U" | "%F"))
        .map(str::to_string)
        .collect()
}

/// The fallback command to run, with Terminal=true wrapped in foot.
fn launch_command(entry: &DesktopEntry) -> Option<(String, Vec<String>)> {
    let argv = exec_argv(&entry.exec);
    let (program, arguments) = argv.split_first()?;
    if entry.terminal {
        let mut command = vec!["-e".to_string(), program.clone()];
        command.extend(arguments.iter().cloned());
        Some(("foot".to_string(), command))
    } else {
        Some((program.clone(), arguments.to_vec()))
    }
}

fn launch(entry: &DesktopEntry) {
    if let Some(id) = entry.id.as_deref() {
        if let Some(info) = gtk::gio::DesktopAppInfo::new(id) {
            if info
                .launch(&[], None::<&gtk::gio::AppLaunchContext>)
                .is_ok()
            {
                return;
            }
        }
    }
    let Some((program, arguments)) = launch_command(entry) else {
        return;
    };
    let _ = Command::new(program).args(arguments).spawn();
}

fn has_icon(name: &str) -> bool {
    gtk::gdk::Display::default()
        .is_some_and(|display| gtk::IconTheme::for_display(&display).has_icon(name))
}

fn app_icon(entry: &DesktopEntry, size: i32) -> gtk::Image {
    let name = entry
        .icon
        .as_deref()
        .filter(|name| has_icon(name))
        .unwrap_or(FALLBACK_ICON);
    let image = gtk::Image::from_icon_name(name);
    image.set_pixel_size(size);
    image
}

fn result_row(
    entry: &DesktopEntry,
    window: &gtk::ApplicationWindow,
    closing: &Rc<Cell<bool>>,
) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.set_margin_top(6);
    line.set_margin_bottom(6);
    line.set_margin_start(6);
    line.set_margin_end(6);
    line.append(&app_icon(entry, 24));
    let label = gtk::Label::new(Some(&entry.name));
    label.set_halign(gtk::Align::Start);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    line.append(&label);
    row.set_child(Some(&line));

    let entry = entry.clone();
    let window = window.clone();
    let closing = closing.clone();
    row.connect_activate(move |_| {
        launch(&entry);
        close_once(&window, &closing);
    });
    row
}

fn placeholder_row(text: &str) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_margin_top(18);
    label.set_margin_bottom(18);
    row.set_child(Some(&label));
    row
}

fn scroll_to_row(list: &gtk::ListBox, row: &gtk::ListBoxRow) {
    let Some(scroll) = list.parent().and_downcast::<gtk::ScrolledWindow>() else {
        return;
    };
    let adjustment = scroll.vadjustment();
    let allocation = row.allocation();
    let top = allocation.y() as f64;
    let bottom = top + allocation.height() as f64;
    if top < adjustment.value() {
        adjustment.set_value(top);
    } else if bottom > adjustment.value() + adjustment.page_size() {
        adjustment.set_value(bottom - adjustment.page_size());
    }
}

fn first_selectable(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    let mut child = list.first_child();
    while let Some(widget) = child {
        if let Ok(row) = widget.clone().downcast::<gtk::ListBoxRow>() {
            if row.is_selectable() {
                return Some(row);
            }
        }
        child = widget.next_sibling();
    }
    None
}

fn move_selection(list: &gtk::ListBox, delta: i32) {
    let Some(selected) = list.selected_row() else {
        if let Some(first) = first_selectable(list) {
            list.select_row(Some(&first));
            scroll_to_row(list, &first);
        }
        return;
    };
    let mut candidate = selected;
    loop {
        let next = if delta < 0 {
            candidate.prev_sibling()
        } else {
            candidate.next_sibling()
        };
        let Some(widget) = next else {
            return;
        };
        let Ok(row) = widget.downcast::<gtk::ListBoxRow>() else {
            return;
        };
        if row.is_selectable() {
            list.select_row(Some(&row));
            scroll_to_row(list, &row);
            return;
        }
        candidate = row;
    }
}

fn close_once(window: &gtk::ApplicationWindow, closing: &Cell<bool>) {
    if !closing.replace(true) {
        window.close();
    }
}

fn build_ui(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Bulba Launcher")
        .default_width(640)
        .default_height(460)
        .decorated(false)
        .build();

    let entries = Rc::new(load_entries());
    let closing = Rc::new(Cell::new(false));

    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.set_margin_top(16);
    root.set_margin_bottom(16);
    root.set_margin_start(16);
    root.set_margin_end(16);

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search applications"));
    search.set_hexpand(true);
    root.append(&search);

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_vexpand(true);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.add_css_class("navigation-sidebar");
    scrolled.set_child(Some(&list));
    root.append(&scrolled);
    window.set_child(Some(&root));

    let populate = {
        let list = list.clone();
        let entries = entries.clone();
        let window = window.clone();
        let closing = closing.clone();
        Rc::new(move |query: &str| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let matches = filter_entries(&entries, query);
            for entry in &matches {
                list.append(&result_row(entry, &window, &closing));
            }
            if matches.is_empty() {
                list.append(&placeholder_row("No results"));
                list.unselect_all();
            } else if let Some(first) = list.row_at_index(0) {
                list.select_row(Some(&first));
            }
        })
    };

    {
        let populate = populate.clone();
        search.connect_search_changed(move |search| populate(&search.text()));
    }

    {
        let list = list.clone();
        search.connect_activate(move |_| {
            if let Some(row) = list.selected_row().or_else(|| list.row_at_index(0)) {
                row.emit_activate();
            }
        });
    }

    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let list = list.clone();
        let window = window.clone();
        let closing = closing.clone();
        key.connect_key_pressed(move |_, keyval, _, _| match keyval {
            gtk::gdk::Key::Escape => {
                close_once(&window, &closing);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Up => {
                move_selection(&list, -1);
                glib::Propagation::Stop
            }
            gtk::gdk::Key::Down => {
                move_selection(&list, 1);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
    }
    window.add_controller(key);

    // Closes when another window takes focus (rofi model). The guard keeps a
    // headless/no-WM start from closing before the window was ever focused.
    let had_focus = Rc::new(Cell::new(false));
    let focus = gtk::EventControllerFocus::new();
    {
        let had_focus = had_focus.clone();
        focus.connect_enter(move |_| had_focus.set(true));
    }
    {
        let had_focus = had_focus.clone();
        let window = window.clone();
        let closing = closing.clone();
        focus.connect_leave(move |_| {
            if had_focus.get() {
                close_once(&window, &closing);
            }
        });
    }
    window.add_controller(focus);

    populate("");
    window.present();
    search.grab_focus();
}

fn main() -> glib::ExitCode {
    adw::init().expect("libadwaita init");
    // NON_UNIQUE: one process per invocation (rofi model). No
    // g_application_hold(): the process must exit when the window closes.
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(build_ui);
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> DesktopEntry {
        DesktopEntry {
            id: None,
            name: name.to_string(),
            exec: name.to_lowercase(),
            icon: None,
            terminal: false,
        }
    }

    #[test]
    fn desktop_entries_parse_the_main_group_only() {
        let entry = parse_desktop(
            "[Desktop Entry]\nType=Application\nName=Files\nExec=foot %U\nIcon=folder\nTerminal=true\n\
             [Desktop Action New]\nName=Wrong\nExec=wrong\nNoDisplay=true\n",
        )
        .unwrap();
        assert_eq!(entry.name, "Files");
        assert_eq!(entry.exec, "foot %U");
        assert_eq!(entry.icon.as_deref(), Some("folder"));
        assert!(entry.terminal);

        let plain =
            parse_desktop("[Desktop Entry]\nType=Application\nName=Term\nExec=foot\n").unwrap();
        assert!(!plain.terminal);
        assert_eq!(plain.icon, None);

        // NoDisplay hides the entry; non-application types are skipped.
        assert!(parse_desktop(
            "[Desktop Entry]\nType=Application\nName=X\nExec=x\nNoDisplay=true\n"
        )
        .is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Link\nName=X\nExec=x\n").is_none());
        // Name and Exec are required.
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nExec=x\n").is_none());
        assert!(parse_desktop("[Desktop Entry]\nType=Application\nName=X\n").is_none());
    }

    #[test]
    fn prefix_matches_rank_above_subsequence_matches() {
        let entries = vec![
            app("Text Editor"),
            app("Files"),
            app("Firefox"),
            app("Terminal"),
            app("Editor"),
        ];
        let names = |query: &str| -> Vec<String> {
            filter_entries(&entries, query)
                .into_iter()
                .map(|entry| entry.name)
                .collect()
        };

        // Both are prefixes of "fi"; ties fall back to the name.
        assert_eq!(names("fi"), ["Files", "Firefox"]);
        // All are subsequences of "tr"; earlier/shorter hits rank first.
        assert_eq!(names("tr"), ["Terminal", "Editor", "Text Editor"]);
        // A prefix match ("Editor") beats a subsequence match ("Text Editor").
        assert_eq!(names("edit"), ["Editor", "Text Editor"]);
        // Empty query lists everything by name.
        assert_eq!(
            names(""),
            ["Editor", "Files", "Firefox", "Terminal", "Text Editor"]
        );
        assert!(names("zzz").is_empty());
    }

    #[test]
    fn exec_split_drops_placeholders_and_terminal_wraps_in_foot() {
        assert_eq!(exec_argv("foot %U --hold"), ["foot", "--hold"]);
        assert_eq!(exec_argv("app %u %f %U %F"), ["app"]);
        assert!(exec_argv("   ").is_empty());

        let mut entry = app("Files");
        entry.exec = "files %U".to_string();
        assert_eq!(
            launch_command(&entry),
            Some(("files".to_string(), Vec::new()))
        );

        entry.terminal = true;
        assert_eq!(
            launch_command(&entry),
            Some((
                "foot".to_string(),
                vec!["-e".to_string(), "files".to_string()]
            ))
        );
    }
}
