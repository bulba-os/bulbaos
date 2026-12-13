//! Bulba Welcome: a small first-stop window for new BulbaOS users.
//! Plain English strings for now; the bulba-i18n migration comes later.

use libadwaita as adw;

use adw::prelude::*;
use gtk4 as gtk;
use std::process::Command;

const APP_ID: &str = "org.bulbaos.Hello";
pub const DOCS_URL: &str = "https://bulba-os.github.io/";
pub const GITHUB_URL: &str = "https://github.com/bulba-os";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Program(&'static str),
    Url(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub icon: &'static str,
    pub kind: ActionKind,
}

/// The rows shown in the window, in display order.
pub const ACTIONS: &[Action] = &[
    Action {
        title: "Open Settings",
        subtitle: "Appearance, network, users and more",
        icon: "preferences-system-symbolic",
        kind: ActionKind::Program("bulba-settings"),
    },
    Action {
        title: "Open Bulba Center",
        subtitle: "Install apps and updates with bulb",
        icon: "system-software-install-symbolic",
        kind: ActionKind::Program("bulba-center"),
    },
    Action {
        title: "Open Terminal",
        subtitle: "Run commands in foot",
        icon: "utilities-terminal-symbolic",
        kind: ActionKind::Program("foot"),
    },
    Action {
        title: "Documentation",
        subtitle: "Guides and project information",
        icon: "help-browser-symbolic",
        kind: ActionKind::Url(DOCS_URL),
    },
    Action {
        title: "BulbaOS on GitHub",
        subtitle: "Source code and releases",
        icon: "help-about-symbolic",
        kind: ActionKind::Url(GITHUB_URL),
    },
];

pub fn program_of(action: &Action) -> Option<&'static str> {
    match action.kind {
        ActionKind::Program(program) => Some(program),
        ActionKind::Url(_) => None,
    }
}

pub fn url_of(action: &Action) -> Option<&'static str> {
    match action.kind {
        ActionKind::Program(_) => None,
        ActionKind::Url(url) => Some(url),
    }
}

/// Launch programs the same way bulba-shell does (plain `Command` spawn)
/// and open URLs through Gio's default-browser handling.
pub fn run_action(action: &Action) -> bool {
    match action.kind {
        ActionKind::Program(program) => Command::new(program).spawn().is_ok(),
        ActionKind::Url(url) => {
            gtk::gio::AppInfo::launch_default_for_uri(url, None::<&gtk::gio::AppLaunchContext>)
                .is_ok()
        }
    }
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| apply_saved_theme());
    app.connect_activate(build_ui);
    app.run()
}

/// Bulba theme-file mapping, copied exactly from bulba-settings/bulba-center.
fn theme_color_scheme(mode: &str) -> adw::ColorScheme {
    match mode {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    }
}

fn apply_saved_theme() {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let saved = std::fs::read_to_string(format!("{home}/.config/bulba/theme")).unwrap_or_default();
    adw::StyleManager::default().set_color_scheme(theme_color_scheme(saved.trim()));
}

fn hero_picture() -> gtk::Picture {
    let picture = gtk::Picture::new();
    let bytes = include_bytes!("../../assets/illustrations/welcome.svg");
    if let Ok(texture) = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)) {
        picture.set_paintable(Some(&texture));
    }
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(144, 72);
    picture.set_halign(gtk::Align::Center);
    picture
}

fn build_ui(app: &adw::Application) {
    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some("Welcome to BulbaOS"));
    window.set_default_size(720, 520);

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    toolbar.add_top_bar(&header);

    let heading = gtk::Label::new(Some("Welcome to BulbaOS"));
    heading.add_css_class("title-1");
    heading.set_wrap(true);
    heading.set_halign(gtk::Align::Center);

    let body = gtk::Label::new(Some(
        "BulbaOS is a small Linux system with its own package manager, bulb. \
         Install apps from Bulba Center, update everything in one place, and \
         tune the system in Settings.",
    ));
    body.add_css_class("dim-label");
    body.set_wrap(true);
    body.set_halign(gtk::Align::Center);

    let group = adw::PreferencesGroup::new();
    for action in ACTIONS {
        let row = adw::ActionRow::new();
        row.set_title(action.title);
        row.set_subtitle(action.subtitle);
        row.set_activatable(true);
        row.add_prefix(&gtk::Image::from_icon_name(action.icon));
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let action = *action;
        row.connect_activated(move |_| {
            run_action(&action);
        });
        group.add(&row);
    }

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.append(&hero_picture());
    content.append(&heading);
    content.append(&body);
    content.append(&group);

    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(620);
    clamp.set_child(Some(&content));

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_child(Some(&clamp));

    toolbar.set_content(Some(&scroll));
    window.set_content(Some(&toolbar));
    window.present();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_cover_settings_center_terminal_and_links() {
        let programs: Vec<&str> = ACTIONS.iter().filter_map(program_of).collect();
        assert_eq!(programs, ["bulba-settings", "bulba-center", "foot"]);

        let urls: Vec<&str> = ACTIONS.iter().filter_map(url_of).collect();
        assert_eq!(urls, [DOCS_URL, GITHUB_URL]);
        for url in &urls {
            assert!(url.starts_with("https://"), "url must be https: {url}");
        }
    }

    #[test]
    fn every_action_has_text_and_an_icon() {
        assert!(!ACTIONS.is_empty());
        for action in ACTIONS {
            assert!(!action.title.is_empty());
            assert!(!action.subtitle.is_empty());
            assert!(!action.icon.is_empty());
            // Exactly one of program/url is set per action.
            assert_ne!(program_of(action).is_some(), url_of(action).is_some());
        }
    }

    #[test]
    fn titles_are_unique() {
        for (index, action) in ACTIONS.iter().enumerate() {
            assert!(
                ACTIONS.iter().skip(index + 1).all(|other| other.title != action.title),
                "duplicate title: {}",
                action.title
            );
        }
    }
}
