//! Bulba Center: system updates and the package store, both backed by `bulb`.
use libadwaita as adw;

use adw::prelude::*;
use gtk4 as gtk;
use std::process::Command;

const APP_ID: &str = "org.bulbaos.Center";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| load_css());
    app.connect_activate(build_ui);
    app.run()
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(".bulba-mono { font-family: monospace; font-size: 11px; }");
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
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

#[derive(Debug, PartialEq, Eq)]
struct SearchLine {
    name: String,
    #[allow(dead_code)] // parsed for correctness/tests; subtitle keeps full line
    version: String,
    installed: bool,
}

/// Parse one `bulb search` line: `[●] name version trust repo desc`.
/// Returns None for blank/header/malformed (fewer than name+version) lines.
fn parse_search_line(line: &str) -> Option<SearchLine> {
    let trimmed = line.trim();
    let installed = trimmed.starts_with('●');
    let rest = if installed {
        trimmed.trim_start_matches('●').trim_start()
    } else {
        trimmed
    };
    let mut parts = rest.split_whitespace();
    let name = parts.next()?;
    if name == "NAME" {
        return None;
    }
    let version = parts.next()?;
    Some(SearchLine {
        name: name.to_string(),
        version: version.to_string(),
        installed,
    })
}

fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Bulba Center")
        .default_width(880)
        .default_height(620)
        .build();

    let stack = adw::ViewStack::new();

    let updates = updates_page();
    let store = store_page();
    stack.add_titled(&updates, Some("updates"), "Updates");
    stack.add_titled(&store, Some("store"), "Apps");

    let switcher = adw::ViewSwitcher::builder()
        .policy(adw::ViewSwitcherPolicy::Wide)
        .stack(&stack)
        .build();

    let header = adw::HeaderBar::builder().title_widget(&switcher).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));

    window.set_content(Some(&toolbar));
    window.present();
}

fn updates_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title("System")
        .description(&os_version())
        .build();

    let status = adw::ActionRow::builder()
        .title("Status")
        .subtitle("Not checked yet")
        .build();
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

    let log = gtk::Label::new(None);
    log.add_css_class("bulba-mono");
    log.set_xalign(0.0);
    log.set_wrap(true);
    log.set_selectable(true);
    log.set_visible(false);
    group.add(&log);

    page.add(&group);

    {
        let status = status.clone();
        let apply = apply.clone();
        let apply_row = apply_row.clone();
        let log = log.clone();
        check.connect_clicked(move |button| {
            button.set_sensitive(false);
            status.set_subtitle("Checking…");
            let (ok, output) = run_bulb(&["upgrade", "--dry-run"]);
            let lines: Vec<&str> = output.lines().filter(|l| l.contains(" -> ")).collect();
            if !ok {
                apply.set_visible(false);
                status.set_subtitle("Check failed");
                log.set_text(&output);
                log.set_visible(true);
            } else if lines.is_empty() {
                apply.set_visible(false);
                status.set_subtitle("System is up to date");
                apply.set_sensitive(false);
                apply.set_visible(false);
                apply_row.set_subtitle("Nothing to install");
                log.set_visible(false);
            } else {
                status.set_subtitle(&format!("{} update(s) available", lines.len()));
                apply_row.set_subtitle(&lines.join("\n"));
                apply.set_visible(true);
                apply.set_sensitive(true);
                log.set_text(&output);
                log.set_visible(true);
            }
            button.set_sensitive(true);
        });
    }

    {
        let status = status.clone();
        let apply_row = apply_row.clone();
        let log = log.clone();
        apply.connect_clicked(move |button| {
            button.set_sensitive(false);
            status.set_subtitle("Installing…");
            let (ok, output) = run_bulb(&["upgrade"]);
            status.set_subtitle(if ok {
                "Updates installed"
            } else {
                "Install failed"
            });
            apply_row.set_subtitle("Restart applications to use new versions");
            log.set_text(&output);
            log.set_visible(true);
        });
    }

    page
}

fn store_page() -> gtk::Box {
    let container = gtk::Box::new(gtk::Orientation::Vertical, 12);
    container.set_margin_top(18);
    container.set_margin_bottom(18);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some("Search packages"));
    container.append(&search);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .child(&list)
        .build();
    container.append(&scroll);

    let note = gtk::Label::new(Some("Type a name to search the configured repositories"));
    note.add_css_class("dim-label");
    container.append(&note);

    {
        let list = list.clone();
        let note = note.clone();
        search.connect_search_changed(move |entry| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let query = entry.text().to_string();
            if query.trim().len() < 2 {
                return;
            }
            let (ok, output) = run_bulb(&["search", &query]);
            if !ok {
                note.set_text(&output);
                return;
            }
            let mut count = 0;
            for line in output.lines().take(50) {
                let Some(hit) = parse_search_line(line) else {
                    continue;
                };
                let row = adw::ActionRow::builder()
                    .title(hit.name.as_str())
                    .subtitle(line.trim())
                    .build();
                let button =
                    gtk::Button::with_label(if hit.installed { "Installed" } else { "Install" });
                if hit.installed {
                    button.set_sensitive(false);
                }
                button.add_css_class("pill");
                button.set_valign(gtk::Align::Center);
                let row_for_status = row.clone();
                let package = hit.name.clone();
                button.connect_clicked(move |button| {
                    button.set_sensitive(false);
                    row_for_status.set_subtitle("Installing…");
                    let (ok, output) = run_bulb(&["install", &package]);
                    if ok {
                        button.set_label("Installed");
                        row_for_status.set_subtitle("Installed");
                    } else {
                        button.set_label("Install");
                        row_for_status.set_subtitle(&output);
                    }
                    button.set_sensitive(true);
                });
                row.add_suffix(&button);
                list.append(&row);
                count += 1;
            }
            note.set_text(&if count == 0 {
                "No matches".to_string()
            } else {
                format!("{count} result(s)")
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
        let hit = parse_search_line("● firefox              130.0         trusted     repo  Web browser").unwrap();
        assert_eq!(hit.name, "firefox");
        assert_eq!(hit.version, "130.0");
        assert!(hit.installed);
    }

    #[test]
    fn uninstalled_line() {
        let hit = parse_search_line("  firefox              130.0         trusted     repo  Web browser").unwrap();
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
}
