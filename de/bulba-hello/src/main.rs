//! Bulba Welcome: a small first-stop window for new BulbaOS users.
//! Plain English strings for now; the bulba-i18n migration comes later.

use libadwaita as adw;

use adw::prelude::*;
use gtk4 as gtk;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_ID: &str = "org.bulbaos.Hello";
/// First-run contract: show once, and closing the window writes this marker.
/// Later launches exit silently, so a session autostart (owned by
/// bulba-session) runs at most once per user. `--force` shows the window
/// again; the marker is only rewritten when that window closes.
pub const MARKER_NAME: &str = "hello-seen";
pub const FORCE_FLAG: &str = "--force";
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

pub fn marker_path(home: &Path) -> PathBuf {
    home.join(".config").join("bulba").join(MARKER_NAME)
}

pub fn should_show(marker_exists: bool, args: &[String]) -> bool {
    !marker_exists || args.iter().any(|arg| arg == FORCE_FLAG)
}

/// Atomic marker write: create `~/.config/bulba` as 0700 when missing, then
/// rename a temp file into place so a crash cannot leave a half-written marker.
pub fn write_marker(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, b"")?;
    std::fs::rename(&tmp, path)
}

fn main() -> glib::ExitCode {
    let mut args: Vec<String> = std::env::args().collect();
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let marker = marker_path(Path::new(&home));
    if !should_show(marker.exists(), args.get(1..).unwrap_or(&[])) {
        return glib::ExitCode::SUCCESS;
    }
    // GApplication rejects unknown options, so consume our own flag first.
    args.retain(|arg| arg != FORCE_FLAG);
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| apply_saved_theme());
    app.connect_activate(move |app| build_ui(app, &marker));
    app.run_with_args(&args)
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

fn build_ui(app: &adw::Application, marker: &Path) {
    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some("Welcome to BulbaOS"));
    window.set_default_size(720, 520);

    let marker = marker.to_path_buf();
    window.connect_close_request(move |_| {
        // Dismiss/done: remember the visit so autostart is once-only.
        let _ = write_marker(&marker);
        glib::Propagation::Proceed
    });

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
    fn marker_path_lives_under_config_bulba() {
        assert_eq!(
            marker_path(Path::new("/home/tester")),
            PathBuf::from("/home/tester/.config/bulba/hello-seen")
        );
    }

    #[test]
    fn should_show_table() {
        let cases: &[(bool, &[&str], bool)] = &[
            (false, &[], true),
            (false, &[FORCE_FLAG], true),
            (true, &[], false),
            (true, &[FORCE_FLAG], true),
            (true, &["--gapplication-service"], false),
        ];
        for (marker_exists, args, expected) in cases {
            let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
            assert_eq!(
                should_show(*marker_exists, &args),
                *expected,
                "marker_exists={marker_exists} args={args:?}"
            );
        }
    }

    #[test]
    fn write_marker_creates_private_parent_and_is_idempotent() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!("bulba-hello-marker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let marker = marker_path(&root);
        assert!(!marker.exists());

        write_marker(&marker).expect("first write");
        assert!(marker.exists());
        let parent = marker.parent().expect("marker parent");
        let mode = std::fs::metadata(parent).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "marker directory must be private");

        write_marker(&marker).expect("second write");
        assert!(marker.exists());
        std::fs::remove_dir_all(&root).ok();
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
