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
    /// Resolved desktop file path: the one the XDG precedence picked, used
    /// for Gio lookups and the %k field code.
    path: Option<PathBuf>,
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
        path: None,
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
            // Mark the id seen before parsing: a NoDisplay or non-Application
            // file in a higher-priority directory masks the same id lower down.
            if !seen.insert(id) {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(mut entry) = parse_desktop(&text) {
                entry.path = Some(path);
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

/// Split an Exec value into arguments following the Desktop Entry spec:
/// double quotes group one argument, and inside them a backslash escapes
/// `"`, `` ` ``, `$` and `\`. Outside quotes a backslash escapes the next
/// character, matching the shell-style parsing Gio uses for Exec.
fn split_exec(exec: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut argument = String::new();
    let mut started = false;
    let mut quoted = false;
    let mut chars = exec.chars();
    while let Some(character) = chars.next() {
        if quoted {
            match character {
                '"' => quoted = false,
                '\\' => match chars.next() {
                    Some(escaped @ ('"' | '`' | '$' | '\\')) => argument.push(escaped),
                    Some(other) => {
                        argument.push('\\');
                        argument.push(other);
                    }
                    None => argument.push('\\'),
                },
                _ => argument.push(character),
            }
        } else {
            match character {
                ' ' | '\t' => {
                    if started {
                        arguments.push(std::mem::take(&mut argument));
                        started = false;
                    }
                }
                '"' => {
                    quoted = true;
                    started = true;
                }
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        argument.push(escaped);
                        started = true;
                    }
                }
                _ => {
                    argument.push(character);
                    started = true;
                }
            }
        }
    }
    if started {
        arguments.push(argument);
    }
    arguments
}

/// Expand one Exec argument's field codes per the Desktop Entry spec. `%%`
/// is a literal %, %f/%F/%u/%U carry the (absent) file list so they vanish,
/// %c is the application name, %k the desktop file path, and %i the icon as
/// `--icon <icon>` (only as a standalone argument: the spec defines %i as
/// expanding to two arguments). Unknown and deprecated codes are removed.
/// Quoting is undone before this runs, as the spec requires, so a code
/// embedded in an argument expands in place. An argument consisting only of
/// field codes that expand to nothing is dropped, but an explicitly quoted
/// empty argument (`""`) is kept as an empty argv element, matching GLib.
fn expand_field_codes(argument: &str, entry: &DesktopEntry) -> Vec<String> {
    if argument == "%i" {
        return entry
            .icon
            .as_ref()
            .map(|icon| vec!["--icon".to_string(), icon.clone()])
            .unwrap_or_default();
    }
    let mut expanded = String::new();
    let mut chars = argument.chars();
    while let Some(character) = chars.next() {
        if character != '%' {
            expanded.push(character);
            continue;
        }
        match chars.next() {
            Some('%') => expanded.push('%'),
            Some('c') => expanded.push_str(&entry.name),
            Some('k') => {
                if let Some(path) = entry.path.as_deref().and_then(|path| path.to_str()) {
                    expanded.push_str(path);
                }
            }
            // %f/%F/%u/%U have no file list, %i is handled above, and
            // deprecated or unknown codes are removed.
            Some(_) => {}
            None => expanded.push('%'),
        }
    }
    // An empty argument can only come from explicit quotes, which GLib keeps;
    // a nonempty argument that expanded to nothing was pure field codes.
    if expanded.is_empty() && !argument.is_empty() {
        Vec::new()
    } else {
        vec![expanded]
    }
}

/// The Exec arguments with quoting undone and field codes expanded.
fn exec_argv(exec: &str, entry: &DesktopEntry) -> Vec<String> {
    split_exec(exec)
        .iter()
        .flat_map(|argument| expand_field_codes(argument, entry))
        .collect()
}

/// Resolve the terminal for Terminal=true entries: $TERMINAL (the user's
/// explicit choice, used even when it is not on $PATH so its failure is
/// reported), then foot, then x-terminal-emulator. None means no terminal.
fn terminal_program() -> Option<String> {
    pick_terminal(env::var("TERMINAL").ok(), command_in_path)
}

fn pick_terminal(configured: Option<String>, in_path: impl Fn(&str) -> bool) -> Option<String> {
    if let Some(terminal) = configured.filter(|value| !value.trim().is_empty()) {
        return Some(terminal);
    }
    ["foot", "x-terminal-emulator"]
        .into_iter()
        .find(|candidate| in_path(candidate))
        .map(str::to_string)
}

fn command_in_path(program: &str) -> bool {
    env::var_os("PATH").is_some_and(|paths| {
        env::split_paths(&paths).any(|directory| directory.join(program).is_file())
    })
}

/// The fallback command to run: Exec expanded, Terminal=true wrapped in the
/// first available terminal.
fn launch_command(entry: &DesktopEntry) -> Result<(String, Vec<String>), String> {
    launch_command_with(entry, terminal_program())
}

fn launch_command_with(
    entry: &DesktopEntry,
    terminal: Option<String>,
) -> Result<(String, Vec<String>), String> {
    let argv = exec_argv(&entry.exec, entry);
    let (program, arguments) = argv
        .split_first()
        .ok_or_else(|| "the Exec line has no command".to_string())?;
    if entry.terminal {
        let terminal = terminal.ok_or_else(|| {
            "no terminal found (set $TERMINAL or install foot or x-terminal-emulator)".to_string()
        })?;
        let mut command = vec!["-e".to_string(), program.clone()];
        command.extend(arguments.iter().cloned());
        Ok((terminal, command))
    } else {
        Ok((program.clone(), arguments.to_vec()))
    }
}

/// Launch an entry: Gio first (on the exact desktop file the list resolved),
/// then the parsed Exec as a fallback. Returns a human-readable error so the
/// launcher can show it instead of closing silently.
fn launch(entry: &DesktopEntry) -> Result<(), String> {
    let mut gio_error = None;
    if let Some(path) = entry.path.as_deref() {
        if let Some(info) = gtk::gio::DesktopAppInfo::from_filename(path) {
            match info.launch(&[], None::<&gtk::gio::AppLaunchContext>) {
                Ok(()) => return Ok(()),
                Err(error) => gio_error = Some(error.to_string()),
            }
        }
    }
    let (program, arguments) = launch_command(entry)?;
    Command::new(&program)
        .args(&arguments)
        .spawn()
        .map(|_child| ())
        .map_err(|error| match &gio_error {
            Some(gio) => format!("{program}: {error} (Gio: {gio})"),
            None => format!("{program}: {error}"),
        })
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
    status: &gtk::Label,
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
    let status = status.clone();
    row.connect_activate(move |_| match launch(&entry) {
        Ok(()) => close_once(&window, &closing),
        Err(error) => {
            eprintln!("bulba-launcher: failed to launch {}: {error}", entry.name);
            status.set_text(&format!("Failed to launch {}: {error}", entry.name));
            status.set_visible(true);
        }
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

    // Footer for launch errors: the window stays open so the user sees the
    // message and can dismiss it with Escape.
    let status = gtk::Label::new(None);
    status.set_halign(gtk::Align::Start);
    status.set_wrap(true);
    status.set_visible(false);
    status.add_css_class("error");
    root.append(&status);
    window.set_child(Some(&root));

    let populate = {
        let list = list.clone();
        let entries = entries.clone();
        let window = window.clone();
        let closing = closing.clone();
        let status = status.clone();
        Rc::new(move |query: &str| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let matches = filter_entries(&entries, query);
            for entry in &matches {
                list.append(&result_row(entry, &window, &closing, &status));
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
            path: None,
            name: name.to_string(),
            exec: name.to_lowercase(),
            icon: None,
            terminal: false,
        }
    }

    fn fixture(name: &str) -> PathBuf {
        let dir =
            env::temp_dir().join(format!("bulba-launcher-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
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
    fn exec_parsing_follows_the_desktop_entry_spec() {
        let mut entry = app("Stub App");
        entry.icon = Some("stub-icon".to_string());
        entry.path = Some(PathBuf::from("/apps/stub.desktop"));

        // The v2 live probe: quotes group, %% unescapes, %u vanishes, %i
        // becomes --icon, %c is the name, and the embedded %f in --file=%f
        // expands in place. The spec forbids field codes inside arguments, so
        // the chosen GLib-compatible behaviour is: expand, keep the argument
        // if anything remains, drop it if it becomes empty.
        assert_eq!(
            exec_argv(
                r#"stub-app.sh one "two words" %% %u %i %c --file=%f"#,
                &entry
            ),
            [
                "stub-app.sh",
                "one",
                "two words",
                "%",
                "--icon",
                "stub-icon",
                "Stub App",
                "--file="
            ]
        );

        let cases = [
            ("app", vec!["app"]),
            (r#"app "two words""#, vec!["app", "two words"]),
            (r#"app "say \"hi\"""#, vec!["app", r#"say "hi""#]),
            (r#"app "a \\ b""#, vec!["app", r#"a \ b"#]),
            (r#"app "a \$ b `c`""#, vec!["app", "a $ b `c`"]),
            ("app %% %f %F %u %U", vec!["app", "%"]),
            ("app %c", vec!["app", "Stub App"]),
            ("app %k", vec!["app", "/apps/stub.desktop"]),
            ("app %i", vec!["app", "--icon", "stub-icon"]),
            ("app --file=%f", vec!["app", "--file="]),
            ("app %d %D %n %N %v %m", vec!["app"]),
            // A quoted empty argument survives; field codes that expand to
            // nothing do not, even next to one.
            (r#"app """#, vec!["app", ""]),
            ("app %f", vec!["app"]),
            (r#"app %f """#, vec!["app", ""]),
            (r#"app "" %u"#, vec!["app", ""]),
            ("   ", Vec::new()),
        ];
        for (exec, expected) in cases {
            assert_eq!(exec_argv(exec, &entry), expected, "{exec:?}");
        }

        // %i and %k expand to nothing when there is no icon or path.
        let bare = app("Bare");
        assert_eq!(exec_argv("%i", &bare), Vec::<String>::new());
        assert_eq!(exec_argv("%k", &bare), Vec::<String>::new());
    }

    #[test]
    fn terminal_entries_wrap_in_the_resolved_terminal() {
        let mut entry = app("Files");
        entry.exec = "files %U".to_string();
        assert_eq!(
            launch_command_with(&entry, None),
            Ok(("files".to_string(), Vec::new()))
        );

        entry.terminal = true;
        assert_eq!(
            launch_command_with(&entry, Some("foot".to_string())),
            Ok((
                "foot".to_string(),
                vec!["-e".to_string(), "files".to_string()]
            ))
        );
        let error = launch_command_with(&entry, None).unwrap_err();
        assert!(error.contains("no terminal"), "{error}");
    }

    #[test]
    fn terminal_resolution_prefers_terminal_then_foot_then_alternatives() {
        assert_eq!(
            pick_terminal(Some("kitty".to_string()), |_| false),
            Some("kitty".to_string())
        );
        assert_eq!(
            pick_terminal(None, |name| name == "foot"),
            Some("foot".to_string())
        );
        assert_eq!(
            pick_terminal(None, |name| name == "x-terminal-emulator"),
            Some("x-terminal-emulator".to_string())
        );
        assert_eq!(pick_terminal(Some("  ".to_string()), |_| false), None);
        assert_eq!(pick_terminal(None, |_| false), None);
    }

    #[test]
    fn launch_reports_failures_instead_of_swallowing_them() {
        let mut entry = app("Broken");
        entry.exec = String::new();
        assert!(launch(&entry).unwrap_err().contains("no command"));

        entry.exec = "/nonexistent/bulba-launcher-test-binary".to_string();
        let error = launch(&entry).unwrap_err();
        assert!(error.contains("bulba-launcher-test-binary"), "{error}");
    }

    #[test]
    fn a_higher_priority_file_masks_the_same_id_lower_down() {
        let high = fixture("high");
        let low = fixture("low");
        let hidden =
            "[Desktop Entry]\nType=Application\nName=Shadow High\nExec=high\nNoDisplay=true\n";
        let visible = "[Desktop Entry]\nType=Application\nName=Shadow Low\nExec=low\n";

        // A hidden higher-priority file hides the lower entry entirely.
        fs::write(high.join("shadow.desktop"), hidden).unwrap();
        fs::write(low.join("shadow.desktop"), visible).unwrap();
        assert!(load_entries_from(&[high.clone(), low.clone()]).is_empty());

        // A non-Application higher-priority file masks it too.
        fs::write(
            high.join("shadow.desktop"),
            "[Desktop Entry]\nType=Link\nName=Shadow High\nExec=high\n",
        )
        .unwrap();
        assert!(load_entries_from(&[high.clone(), low.clone()]).is_empty());

        // A visible higher-priority file wins and keeps its own path, so the
        // row shown and the file launched are the same one.
        fs::write(high.join("shadow.desktop"), visible).unwrap();
        let entries = load_entries_from(&[high.clone(), low.clone()]);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Shadow Low");
        assert_eq!(entries[0].path, Some(high.join("shadow.desktop")));

        fs::remove_dir_all(&high).unwrap();
        fs::remove_dir_all(&low).unwrap();
    }
}
