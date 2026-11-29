use std::fs;

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

fn write_user(path: &str, content: &str) -> bool {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let dir = format!("{home}/.config/bulba");
    let _ = fs::create_dir_all(&dir);
    fs::write(format!("{dir}/{path}"), content).is_ok()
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
    theme.set_selected(0);
    theme.connect_selected_notify(|row| {
        let mode = match row.selected() {
            1 => "light",
            2 => "dark",
            _ => "auto",
        };
        let _ = write_user("theme", &format!("{mode}\n"));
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
    bar.set_active(true);
    group.add(&bar);

    let dock = adw::ComboRow::new();
    dock.set_title("Dock visibility");
    dock.set_subtitle("App icons only; transparent; overview, always or auto-hide");
    dock.set_model(Some(&gtk::StringList::new(&[
        "Overview only",
        "Always visible",
        "Auto-hide",
    ])));
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    let current = fs::read_to_string(format!("{home}/.config/bulba/dock")).unwrap_or_default();
    dock.set_selected(match current.trim() {
        "always" => 1,
        "auto" => 2,
        _ => 0,
    });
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
    workspaces.set_title("Dynamic workspaces");
    workspaces.set_subtitle(
        "Grow when an app is dropped on the last workspace; drag an app to launch it there",
    );
    group.add(&workspaces);

    let spotlight = adw::ActionRow::new();
    spotlight.set_title("Spotlight");
    spotlight.set_subtitle("Super+Space — apps, files, actions; no rofi");
    group.add(&spotlight);
    page.add(&group);
    page
}

fn devices_page() -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let displays = adw::PreferencesGroup::new();
    displays.set_title("Displays");
    let r = adw::ActionRow::new();
    r.set_title("Resolution and refresh rate");
    r.set_subtitle("Fractional scaling and VRR are compositor settings");
    displays.add(&r);
    page.add(&displays);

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
        stack.add_titled(&about_page(), Some("about"), "About");

        let split = adw::NavigationSplitView::new();
        let side_page = adw::NavigationPage::new(&sidebar, "Settings");
        let content_page = adw::NavigationPage::new(&stack, "Appearance");
        split.set_sidebar(Some(&side_page));
        split.set_content(Some(&content_page));

        let sidebar_for_rows = sidebar.clone();
        let stack_for_rows = stack.clone();
        sidebar.connect_row_activated(move |_, row| {
            let idx = row.index().max(0) as u32;
            let name = match idx {
                0 => "appearance",
                1 => "bar",
                2 => "overview",
                3 => "devices",
                _ => "about",
            };
            stack_for_rows.set_visible_child_name(name);
            let _ = &sidebar_for_rows;
        });
        sidebar.connect_row_selected(|_, row| {
            if let Some(row) = row {
                let _ = row.index();
            }
        });

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&header);
        root.append(&split);
        window.set_content(Some(&root));
        window.present();
    });

    app.run()
}
