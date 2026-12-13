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
/// BulbaOS accent used when no palette file provides a valid one.
pub const FALLBACK_ACCENT: &str = "ffa62b";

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

/// One line of the "Quick tips" group. Every key combination here is a real
/// binding in bulba-comp `input_handler.rs` `process_keyboard_shortcut`:
/// Super+Space runs bulba-launcher, Super+Q closes the focused window and
/// Super+Return runs foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tip {
    pub text: &'static str,
    pub icon: &'static str,
}

pub const TIPS: &[Tip] = &[
    Tip {
        text: "Super+Space opens the launcher",
        icon: "system-search-symbolic",
    },
    Tip {
        text: "Super+Q closes the window",
        icon: "window-close-symbolic",
    },
    Tip {
        text: "Super+Return opens the terminal",
        icon: "input-keyboard-symbolic",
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
    app.connect_startup(|_| {
        apply_saved_theme();
        apply_accent();
    });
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

/// Palette section selection: only an explicit `light` theme reads
/// `[light]`; auto, dark and a missing theme read `[dark]`.
fn palette_is_light(mode: &str) -> bool {
    mode.trim() == "light"
}

fn valid_hex6(value: &str) -> bool {
    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// `accent` from one `[section]` of a bulba palette file, 6-hex validated.
/// Same section/accent parsing as bulba-settings `palette_accent`.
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
        if let Ok(text) = std::fs::read_to_string(&path) {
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

/// Accent-only Adwaita override plus the hover tint used by the action rows.
fn palette_css(accent: &str) -> String {
    format!(
        "@define-color accent_bg_color #{accent};\n\
         @define-color accent_fg_color #{accent_fg};\n\
         .bulba-action:hover {{ background-color: alpha(@accent_bg_color, 0.12); }}",
        accent_fg = accent_fg_color(accent),
    )
}

fn apply_accent() {
    let light = palette_is_light(&saved_theme_mode());
    let provider = gtk::CssProvider::new();
    provider.load_from_data(&palette_css(&load_palette_accent(light)));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn hero_picture() -> gtk::Picture {
    let picture = gtk::Picture::new();
    let bytes = include_bytes!("../../assets/illustrations/welcome.svg");
    if let Ok(texture) = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)) {
        picture.set_paintable(Some(&texture));
    }
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_can_shrink(true);
    picture.set_size_request(144, 72);
    picture.set_halign(gtk::Align::Center);
    picture
}

/// Version facts from os-release, used for the footer line.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OsRelease {
    pub version_id: String,
    pub pretty_name: String,
}

/// Parses VERSION_ID and PRETTY_NAME; quotes are stripped and comments skipped.
pub fn parse_os_release(text: &str) -> OsRelease {
    let mut info = OsRelease::default();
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
            "VERSION_ID" => info.version_id = value,
            "PRETTY_NAME" => info.pretty_name = value,
            _ => {}
        }
    }
    info
}

/// Footer text: "BulbaOS <version> · <kernel>". VERSION_ID wins, PRETTY_NAME is
/// the fallback, and unknown facts are left out (minimum "BulbaOS").
pub fn version_line(os_release: &str, kernel: &str) -> String {
    let info = parse_os_release(os_release);
    let mut version = if info.version_id.trim().is_empty() {
        info.pretty_name.trim().to_string()
    } else {
        info.version_id.trim().to_string()
    };
    if let Some(rest) = version.strip_prefix("BulbaOS") {
        version = rest.trim().to_string();
    }
    let mut line = String::from("BulbaOS");
    if !version.is_empty() {
        line.push(' ');
        line.push_str(&version);
    }
    let kernel = kernel.trim();
    if !kernel.is_empty() {
        line.push_str(" · ");
        line.push_str(kernel);
    }
    line
}

fn read_version_line() -> String {
    let os_release = ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    version_line(&os_release, &kernel)
}

fn build_ui(app: &adw::Application, marker: &Path) {
    let window = adw::ApplicationWindow::new(app);
    window.set_title(Some("Welcome to BulbaOS"));
    window.set_default_size(720, 520);
    window.set_size_request(400, 320);

    let marker = marker.to_path_buf();
    window.connect_close_request(move |_| {
        // Dismiss/done: remember the visit so autostart is once-only.
        let _ = write_marker(&marker);
        glib::Propagation::Proceed
    });

    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    // Suggested action picks up accent_bg_color/accent_fg_color from palette_css.
    let done = gtk::Button::with_label("Done");
    done.add_css_class("suggested-action");
    let window_for_done = window.clone();
    done.connect_clicked(move |_| window_for_done.close());
    header.pack_end(&done);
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
    body.set_justify(gtk::Justification::Center);
    body.set_max_width_chars(56);

    let tips = adw::PreferencesGroup::new();
    tips.set_title("Quick tips");
    for tip in TIPS {
        let row = adw::ActionRow::new();
        row.set_title(tip.text);
        row.set_activatable(false);
        let icon = gtk::Image::from_icon_name(tip.icon);
        icon.set_pixel_size(16);
        row.add_prefix(&icon);
        tips.add(&row);
    }

    let group = adw::PreferencesGroup::new();
    group.set_title("Get started");
    for action in ACTIONS {
        let row = adw::ActionRow::new();
        row.set_title(action.title);
        row.set_subtitle(action.subtitle);
        row.set_activatable(true);
        row.add_css_class("bulba-action");
        let icon = gtk::Image::from_icon_name(action.icon);
        icon.set_pixel_size(16);
        row.add_prefix(&icon);
        let chevron = gtk::Image::from_icon_name("go-next-symbolic");
        chevron.add_css_class("dim-label");
        row.add_suffix(&chevron);
        let action = *action;
        row.connect_activated(move |_| {
            run_action(&action);
        });
        group.add(&row);
    }

    let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(12);
    content.set_margin_end(12);
    content.append(&hero_picture());
    content.append(&heading);
    content.append(&body);
    group.set_margin_top(12);
    content.append(&group);
    tips.set_margin_top(12);
    content.append(&tips);

    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(640);
    clamp.set_tightening_threshold(480);
    clamp.set_child(Some(&content));

    let scroll = gtk::ScrolledWindow::new();
    scroll.set_vexpand(true);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroll.set_child(Some(&clamp));

    let footer = gtk::Label::new(Some(&read_version_line()));
    footer.add_css_class("dim-label");
    footer.add_css_class("caption");
    footer.set_halign(gtk::Align::Center);
    footer.set_margin_top(6);
    footer.set_margin_bottom(6);
    toolbar.add_bottom_bar(&footer);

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
                ACTIONS
                    .iter()
                    .skip(index + 1)
                    .all(|other| other.title != action.title),
                "duplicate title: {}",
                action.title
            );
        }
    }

    #[test]
    fn palette_accent_reads_only_the_requested_section() {
        let text = "[dark]\naccent=ffa62b\n[light]\naccent=123456\n";
        assert_eq!(palette_accent(text, "dark").as_deref(), Some("ffa62b"));
        assert_eq!(palette_accent(text, "light").as_deref(), Some("123456"));
        assert_eq!(palette_accent(text, "other"), None);
    }

    #[test]
    fn palette_accent_rejects_malformed_hex() {
        assert_eq!(palette_accent("[dark]\naccent=#ffa62b\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\naccent=xyz123\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\naccent=abc\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\naccent=ffa62bb\n", "dark"), None);
        assert_eq!(palette_accent("[dark]\nbg=000000\n", "dark"), None);
    }

    #[test]
    fn accent_foreground_is_the_readable_wcag_choice() {
        assert_eq!(accent_fg_color("ffa62b"), "000000");
        assert_eq!(accent_fg_color("000000"), "ffffff");
        assert_eq!(accent_fg_color("ffffff"), "000000");
        assert_eq!(accent_fg_color("zzzzzz"), "000000");
        for accent in ["ffa62b", "123456", "7f7f7f", "000000", "ffffff"] {
            let channel = |start: usize| u8::from_str_radix(&accent[start..start + 2], 16).unwrap();
            let background = relative_luminance(channel(0), channel(2), channel(4));
            let foreground = if accent_fg_color(accent) == "000000" {
                0.0
            } else {
                1.0
            };
            assert!(
                contrast_ratio(foreground, background) >= 4.5,
                "accent {accent} needs a readable foreground"
            );
        }
    }

    #[test]
    fn palette_css_defines_accent_and_hover() {
        let css = palette_css("ffa62b");
        assert!(css.contains("@define-color accent_bg_color #ffa62b;"));
        assert!(css.contains("@define-color accent_fg_color #000000;"));
        assert!(css.contains(".bulba-action:hover"));
    }

    #[test]
    fn version_line_uses_version_id_then_pretty_name_and_kernel() {
        assert_eq!(
            version_line("VERSION_ID=0.2\nPRETTY_NAME=\"BulbaOS 0.2\"\n", "6.6.1"),
            "BulbaOS 0.2 · 6.6.1"
        );
        assert_eq!(
            version_line("PRETTY_NAME=\"BulbaOS 0.3\"\n", ""),
            "BulbaOS 0.3"
        );
        assert_eq!(
            version_line("VERSION_ID=1.0\n", "6.6.1"),
            "BulbaOS 1.0 · 6.6.1"
        );
    }

    #[test]
    fn version_line_degrades_to_bulbaos_when_facts_are_missing() {
        assert_eq!(version_line("", ""), "BulbaOS");
        assert_eq!(version_line("NAME=BulbaOS\n", ""), "BulbaOS");
        assert_eq!(version_line("", "6.6.1"), "BulbaOS · 6.6.1");
        assert_eq!(version_line("VERSION_ID=\"\"\n", ""), "BulbaOS");
    }

    #[test]
    fn tips_are_three_short_distinct_shortcuts() {
        assert_eq!(TIPS.len(), 3);
        for (index, tip) in TIPS.iter().enumerate() {
            assert!(
                tip.text.starts_with("Super+"),
                "tip must name a real modifier: {}",
                tip.text
            );
            assert!(tip.text.len() <= 40, "tip too long: {}", tip.text);
            assert!(!tip.icon.is_empty());
            assert!(
                TIPS.iter()
                    .skip(index + 1)
                    .all(|other| other.text != tip.text),
                "duplicate tip: {}",
                tip.text
            );
        }
    }
}
