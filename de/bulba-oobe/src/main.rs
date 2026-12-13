use std::{
    cell::{Cell, RefCell},
    fs,
    path::Path,
    process::Output,
    rc::Rc,
    thread,
};

use adw::prelude::*;
use bulba_oobe::{
    i18n::{Key, Language},
    parse_wifi_networks, parse_wifi_radio, run_command, submit_request, validate_account,
    validate_welcome, OobeRequest, DONE_PATH, REQUEST_PATH,
};
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

const CSS: &str = r#"
@define-color accent_bg_color #ff8a1f;
@define-color accent_fg_color #201000;
@define-color accent_color #ffa44f;
@define-color accent_bg_hover_color #ffa04d;
@define-color accent_bg_active_color #ffb167;
@define-color theme_selected_bg_color @accent_bg_color;
@define-color theme_selected_fg_color @accent_fg_color;
"#;

type Rebuild = Rc<dyn Fn()>;
type RebuildSlot = Rc<RefCell<Option<Rebuild>>>;

struct OobeState {
    language: Language,
    timezone: String,
    keyboard: String,
}

impl Default for OobeState {
    fn default() -> Self {
        let timezone = fs::read_to_string("/etc/timezone")
            .map(|value| value.trim().to_string())
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Etc/UTC".into());
        Self {
            language: Language::from_system_locale(),
            timezone,
            keyboard: "us".into(),
        }
    }
}

#[derive(Clone)]
struct NetworkWidgets {
    language: Language,
    radio: adw::SwitchRow,
    refresh: gtk::Button,
    list: gtk::ListBox,
    status: gtk::Label,
    next: gtk::Button,
    connected: Rc<Cell<bool>>,
    updating_radio: Rc<Cell<bool>>,
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("org.bulbaos.Oobe")
        .build();

    app.connect_activate(|app| {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .default_width(920)
            .default_height(640)
            .build();
        // Sole window while setup is pending: no close button, and a
        // close request (titlebar, Super+Q via the compositor's xdg
        // close) is stopped until finish_page sets setup_complete.
        window.set_deletable(false);
        let setup_complete = Rc::new(Cell::new(false));
        {
            let complete = setup_complete.clone();
            window.connect_close_request(move |_| {
                if complete.get() {
                    glib::Propagation::Proceed
                } else {
                    glib::Propagation::Stop
                }
            });
        }

        let provider = gtk::CssProvider::new();
        provider.load_from_data(CSS);
        gtk::style_context_add_provider_for_display(
            &gtk::prelude::WidgetExt::display(&window),
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let nav = adw::NavigationView::new();
        let state = Rc::new(RefCell::new(OobeState::default()));
        let rebuild_slot: RebuildSlot = Rc::new(RefCell::new(None));
        let rebuild: Rebuild = {
            let app = app.clone();
            let window = window.clone();
            let nav = nav.clone();
            let state = state.clone();
            let rebuild_slot = Rc::downgrade(&rebuild_slot);
            let setup_complete = setup_complete.clone();
            Rc::new(move || {
                let language = state.borrow().language;
                window.set_title(Some(language.text(Key::WindowTitle)));

                let (finish, finish_ready) = finish_page(&window, &app, &setup_complete, language);
                let account = account_page(
                    &window,
                    &state,
                    &nav,
                    finish.clone(),
                    finish_ready,
                    language,
                );
                let network = network_page(&window, &nav, account.clone(), language);
                let keyboard = keyboard_page(&window, &state, &nav, network.clone(), language);
                let on_language_change: Rebuild = {
                    let rebuild_slot = rebuild_slot.clone();
                    Rc::new(move || {
                        if let Some(slot) = rebuild_slot.upgrade() {
                            if let Some(rebuild) = slot.borrow().as_ref() {
                                rebuild();
                            }
                        }
                    })
                };
                let welcome =
                    welcome_page(&state, &nav, keyboard.clone(), language, on_language_change);

                // replace() leaves the LAST page visible (Finish);
                // pop back so startup lands on Welcome.
                let pages = [welcome.clone(), keyboard, network, account, finish];
                nav.replace(&pages);
                nav.pop_to_page(&welcome);
            })
        };
        *rebuild_slot.borrow_mut() = Some(rebuild.clone());
        rebuild();

        window.set_content(Some(&nav));
        window.present();
    });

    app.run()
}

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

fn command_async<F>(
    program: &'static str,
    args: Vec<String>,
    stdin: Option<String>,
    language: Language,
    done: F,
) where
    F: FnMut(Result<Output, String>) + 'static,
{
    background(
        move || run_command(program, &args, stdin.as_deref(), language),
        done,
    );
}

fn show_error(window: &adw::ApplicationWindow, language: Language, title: &str, message: &str) {
    let dialog = adw::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .heading(title)
        .body(message)
        .close_response("close")
        .default_response("close")
        .build();
    dialog.add_response("close", language.text(Key::Ok));
    dialog.connect_response(None, |dialog, _| dialog.close());
    dialog.present();
}

fn hero_picture(bytes: &'static [u8]) -> gtk::Picture {
    let picture = gtk::Picture::new();
    if let Ok(texture) = gtk::gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)) {
        picture.set_paintable(Some(&texture));
    }
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_size_request(-1, 120);
    picture.set_halign(gtk::Align::End);
    picture.set_valign(gtk::Align::Center);
    picture
}

fn wizard_shell(
    title: &str,
    subtitle: &str,
    hero: Option<&'static [u8]>,
    body: impl IsA<gtk::Widget>,
    feedback: Option<gtk::Box>,
    primary: Option<gtk::Button>,
    secondary: Option<gtk::Button>,
) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_margin_top(24);
    root.set_margin_bottom(24);
    root.set_margin_start(32);
    root.set_margin_end(32);

    let heading = gtk::Label::new(Some(title));
    heading.add_css_class("title-1");
    heading.set_xalign(0.0);

    let description = gtk::Label::new(Some(subtitle));
    description.add_css_class("dim-label");
    description.set_wrap(true);
    description.set_xalign(0.0);

    let texts = gtk::Box::new(gtk::Orientation::Vertical, 6);
    texts.set_hexpand(true);
    texts.append(&heading);
    texts.append(&description);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    header.append(&texts);
    if let Some(bytes) = hero {
        header.append(&hero_picture(bytes));
    }
    root.append(&header);

    body.set_hexpand(true);
    body.set_vexpand(true);
    body.set_halign(gtk::Align::Fill);
    body.set_valign(gtk::Align::Fill);
    root.append(&body);

    if let Some(feedback) = feedback {
        root.append(&feedback);
    }

    if primary.is_some() || secondary.is_some() {
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        actions.set_hexpand(true);
        actions.set_halign(gtk::Align::End);
        if let Some(secondary) = secondary {
            actions.append(&secondary);
        }
        if let Some(primary) = primary {
            primary.add_css_class("suggested-action");
            actions.append(&primary);
        }
        root.append(&actions);
    }
    root
}

fn navigation_page(root: &impl IsA<gtk::Widget>, title: &str) -> adw::NavigationPage {
    let page = adw::NavigationPage::new(root, title);
    page.set_tag(Some(title));
    page
}

fn error_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class("error");
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_visible(false);
    label
}

fn welcome_page(
    state: &Rc<RefCell<OobeState>>,
    nav: &adw::NavigationView,
    keyboard: adw::NavigationPage,
    selected_language: Language,
    on_language_change: Rebuild,
) -> adw::NavigationPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title(selected_language.text(Key::RegionAndLanguage));
    group.set_description(Some(selected_language.text(Key::RegionDescription)));

    let language = adw::ComboRow::new();
    language.set_title(selected_language.text(Key::Language));
    language.set_subtitle(selected_language.text(Key::LanguageSubtitle));
    let names = Language::ALL.map(|item| item.native_name());
    language.set_model(Some(&gtk::StringList::new(&names)));
    language.set_selected(selected_language as u32);
    group.add(&language);

    let timezone = adw::EntryRow::new();
    timezone.set_title(selected_language.text(Key::Timezone));
    timezone.set_text(&state.borrow().timezone);
    group.add(&timezone);
    page.add(&group);

    let error = error_label();
    let feedback = gtk::Box::new(gtk::Orientation::Vertical, 6);
    feedback.append(&error);
    let next = gtk::Button::with_label(selected_language.text(Key::Continue));
    let root = wizard_shell(
        selected_language.text(Key::WindowTitle),
        selected_language.text(Key::WelcomeDescription),
        Some(include_bytes!("../../assets/illustrations/welcome.svg")),
        page,
        Some(feedback),
        Some(next.clone()),
        None,
    );

    let state_for_change = state.clone();
    let timezone_for_change = timezone.clone();
    language.connect_selected_notify(move |row| {
        let mut state = state_for_change.borrow_mut();
        state.language = Language::ALL
            .get(row.selected() as usize)
            .copied()
            .unwrap_or_default();
        state.timezone = timezone_for_change.text().trim().to_string();
        drop(state);
        on_language_change();
    });

    let nav_weak = nav.downgrade();
    let state = state.clone();
    next.connect_clicked(move |_| {
        let timezone_value = timezone.text().trim().to_string();
        if let Err(message) = validate_welcome(&timezone_value, selected_language) {
            error.set_text(&message);
            error.set_visible(true);
            return;
        }
        error.set_visible(false);
        let mut state = state.borrow_mut();
        state.timezone = timezone_value;
        drop(state);
        if let Some(nav) = nav_weak.upgrade() {
            nav.push(&keyboard);
        }
    });

    navigation_page(&root, selected_language.text(Key::Welcome))
}

fn keyboard_page(
    _window: &adw::ApplicationWindow,
    state: &Rc<RefCell<OobeState>>,
    nav: &adw::NavigationView,
    network: adw::NavigationPage,
    language: Language,
) -> adw::NavigationPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title(language.text(Key::Keyboard));
    group.set_description(Some(language.text(Key::KeyboardGroupDescription)));

    let layout = adw::ComboRow::new();
    layout.set_title(language.text(Key::Layout));
    layout.set_model(Some(&gtk::StringList::new(&[
        "US",
        language.text(Key::LayoutRussian),
        language.text(Key::LayoutGerman),
        language.text(Key::LayoutFrench),
        language.text(Key::LayoutSpanish),
        "Dvorak",
        "Colemak",
    ])));
    layout.set_selected(match state.borrow().keyboard.as_str() {
        "ru" => 1,
        "de" => 2,
        "fr" => 3,
        "es" => 4,
        "dvorak" => 5,
        "colemak" => 6,
        _ => 0,
    });
    group.add(&layout);
    page.add(&group);

    let next = gtk::Button::with_label(language.text(Key::Continue));
    let root = wizard_shell(
        language.text(Key::Keyboard),
        language.text(Key::KeyboardDescription),
        Some(include_bytes!("../../assets/illustrations/keyboard.svg")),
        page,
        None,
        Some(next.clone()),
        None,
    );

    let nav_weak = nav.downgrade();
    let state = state.clone();
    next.connect_clicked(move |_| {
        state.borrow_mut().keyboard = match layout.selected() {
            1 => "ru",
            2 => "de",
            3 => "fr",
            4 => "es",
            5 => "dvorak",
            6 => "colemak",
            _ => "us",
        }
        .into();
        if let Some(nav) = nav_weak.upgrade() {
            nav.push(&network);
        }
    });

    navigation_page(&root, language.text(Key::Keyboard))
}

fn network_page(
    window: &adw::ApplicationWindow,
    nav: &adw::NavigationView,
    account: adw::NavigationPage,
    language: Language,
) -> adw::NavigationPage {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);

    let radio_list = gtk::ListBox::new();
    radio_list.set_selection_mode(gtk::SelectionMode::None);
    radio_list.add_css_class("boxed-list");
    let radio = adw::SwitchRow::new();
    radio.set_title(language.text(Key::Wifi));
    radio.set_subtitle(language.text(Key::WifiSubtitle));
    radio.set_active(false);
    radio_list.append(&radio);
    body.append(&radio_list);

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let networks_title = gtk::Label::new(Some(language.text(Key::AvailableNetworks)));
    networks_title.add_css_class("heading");
    networks_title.set_xalign(0.0);
    networks_title.set_hexpand(true);
    toolbar.append(&networks_title);
    let refresh = gtk::Button::with_label(language.text(Key::ScanAgain));
    toolbar.append(&refresh);
    body.append(&toolbar);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("boxed-list");
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.set_height_request(220);
    scrolled.set_vexpand(true);
    scrolled.set_child(Some(&list));
    body.append(&scrolled);

    let status = gtk::Label::new(Some(language.text(Key::CheckingRadio)));
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    let skip = gtk::Button::with_label(language.text(Key::Skip));
    let next = gtk::Button::with_label(language.text(Key::Continue));
    next.set_sensitive(false);
    let root = wizard_shell(
        language.text(Key::Network),
        language.text(Key::NetworkDescription),
        Some(include_bytes!("../../assets/illustrations/network.svg")),
        body,
        None,
        Some(next.clone()),
        Some(skip.clone()),
    );

    let widgets = NetworkWidgets {
        language,
        radio: radio.clone(),
        refresh: refresh.clone(),
        list,
        status,
        next: next.clone(),
        connected: Rc::new(Cell::new(false)),
        updating_radio: Rc::new(Cell::new(false)),
    };

    let nav_weak = nav.downgrade();
    let next_connected = widgets.connected.clone();
    let next_nav_weak = nav_weak.clone();
    let next_account = account.clone();
    skip.connect_clicked(move |_| {
        if let Some(nav) = nav_weak.upgrade() {
            nav.push(&account);
        }
    });
    widgets.next.connect_clicked(move |_| {
        if next_connected.get() {
            if let Some(nav) = next_nav_weak.upgrade() {
                nav.push(&next_account);
            }
        }
    });

    let toggle_widgets = widgets.clone();
    let toggle_window = window.clone();
    radio.connect_active_notify(move |radio| {
        if toggle_widgets.updating_radio.get() {
            return;
        }
        let enabled = radio.is_active();
        toggle_widgets.refresh.set_sensitive(false);
        radio.set_sensitive(false);
        let setting = if enabled { "on" } else { "off" };
        let pending = toggle_widgets.clone();
        let window = toggle_window.clone();
        command_async(
            "nmcli",
            vec!["radio".into(), "wifi".into(), setting.into()],
            None,
            toggle_widgets.language,
            move |result| {
                pending.radio.set_sensitive(true);
                pending.refresh.set_sensitive(true);
                match result {
                    Ok(_) if enabled => scan_list(&window, &pending),
                    Ok(_) => {
                        pending.connected.set(false);
                        pending.next.set_sensitive(false);
                        clear_networks(&pending.list);
                        pending
                            .status
                            .set_text(pending.language.text(Key::WifiDisabled));
                    }
                    Err(error) => {
                        set_radio(&pending, !enabled);
                        pending
                            .status
                            .set_text(pending.language.text(Key::RadioChangeFailed));
                        show_error(
                            &window,
                            pending.language,
                            pending.language.text(Key::WifiRadioError),
                            &error,
                        );
                    }
                }
            },
        );
    });

    let refresh_widgets = widgets.clone();
    let refresh_window = window.clone();
    widgets
        .refresh
        .connect_clicked(move |_| scan_wifi(&refresh_window, &refresh_widgets));

    let map_widgets = widgets;
    let map_window = window.clone();
    root.connect_map(move |_| scan_wifi(&map_window, &map_widgets));
    navigation_page(&root, language.text(Key::Network))
}

fn set_radio(widgets: &NetworkWidgets, enabled: bool) {
    widgets.updating_radio.set(true);
    widgets.radio.set_active(enabled);
    widgets.updating_radio.set(false);
}

fn clear_networks(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn scan_wifi(window: &adw::ApplicationWindow, widgets: &NetworkWidgets) {
    widgets.refresh.set_sensitive(false);
    widgets.radio.set_sensitive(false);
    widgets
        .status
        .set_text(widgets.language.text(Key::CheckingRadio));
    let pending = widgets.clone();
    let window = window.clone();
    command_async(
        "nmcli",
        vec!["radio".into(), "wifi".into()],
        None,
        widgets.language,
        move |result| {
            pending.refresh.set_sensitive(true);
            pending.radio.set_sensitive(true);
            match result {
                Err(error) => {
                    pending
                        .status
                        .set_text(pending.language.text(Key::WifiUnavailable));
                    show_error(
                        &window,
                        pending.language,
                        pending.language.text(Key::WifiError),
                        &error,
                    );
                }
                Ok(output) => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    match parse_wifi_radio(&text, pending.language) {
                        Ok(true) => {
                            set_radio(&pending, true);
                            scan_list(&window, &pending);
                        }
                        Ok(false) => {
                            set_radio(&pending, false);
                            pending.connected.set(false);
                            pending.next.set_sensitive(false);
                            clear_networks(&pending.list);
                            pending
                                .status
                                .set_text(pending.language.text(Key::WifiDisabled));
                        }
                        Err(error) => {
                            pending
                                .status
                                .set_text(pending.language.text(Key::RadioStateFailed));
                            show_error(
                                &window,
                                pending.language,
                                pending.language.text(Key::WifiError),
                                &error,
                            );
                        }
                    }
                }
            }
        },
    );
}

fn scan_list(window: &adw::ApplicationWindow, widgets: &NetworkWidgets) {
    widgets.refresh.set_sensitive(false);
    widgets
        .status
        .set_text(widgets.language.text(Key::Scanning));
    let pending = widgets.clone();
    let window = window.clone();
    command_async(
        "nmcli",
        vec![
            "-t".into(),
            "-f".into(),
            "SSID,SIGNAL".into(),
            "dev".into(),
            "wifi".into(),
        ],
        None,
        widgets.language,
        move |result| {
            pending.refresh.set_sensitive(true);
            match result {
                Ok(output) => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let networks = parse_wifi_networks(&text);
                    populate_networks(&window, &pending, networks);
                    if pending.list.first_child().is_none() {
                        pending
                            .status
                            .set_text(pending.language.text(Key::NoNetworks));
                    } else {
                        pending
                            .status
                            .set_text(pending.language.text(Key::SelectNetwork));
                    }
                }
                Err(error) => {
                    pending
                        .status
                        .set_text(pending.language.text(Key::ScanFailed));
                    show_error(
                        &window,
                        pending.language,
                        pending.language.text(Key::WifiScanError),
                        &error,
                    );
                }
            }
        },
    );
}

fn signal_icon(signal: u8) -> &'static str {
    match signal {
        80..=100 => "network-wireless-signal-excellent-symbolic",
        60..=79 => "network-wireless-signal-good-symbolic",
        40..=59 => "network-wireless-signal-ok-symbolic",
        20..=39 => "network-wireless-signal-weak-symbolic",
        _ => "network-wireless-signal-none-symbolic",
    }
}

fn populate_networks(
    window: &adw::ApplicationWindow,
    widgets: &NetworkWidgets,
    networks: Vec<bulba_oobe::WifiNetwork>,
) {
    clear_networks(&widgets.list);
    for network in networks {
        let row = adw::ActionRow::new();
        row.set_title(&network.ssid);
        row.set_subtitle(&widgets.language.format(Key::Signal, &[&network.signal]));
        row.set_activatable(true);
        row.add_prefix(&gtk::Image::from_icon_name(signal_icon(network.signal)));
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));

        let ssid = network.ssid.clone();
        let pending = widgets.clone();
        let window = window.clone();
        row.connect_activated(move |_| {
            let window = window.clone();
            let pending = pending.clone();
            let ssid = ssid.clone();
            let dialog_window = window.clone();
            let dialog_ssid = ssid.clone();
            prompt_wifi_password(
                &dialog_window,
                &dialog_ssid,
                pending.language,
                move |password| connect_wifi(&window, &pending, ssid.clone(), password),
            );
        });
        widgets.list.append(&row);
    }
}

fn prompt_wifi_password<F>(
    window: &adw::ApplicationWindow,
    ssid: &str,
    language: Language,
    on_connect: F,
) where
    F: Fn(String) + 'static,
{
    let password = gtk::PasswordEntry::new();
    password.set_placeholder_text(Some(language.text(Key::WifiPasswordPlaceholder)));
    password.set_hexpand(true);
    let dialog = adw::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .heading(language.text(Key::ConnectWifiTitle))
        .body(language.format(Key::WifiPasswordBody, &[&ssid]))
        .extra_child(&password)
        .close_response("cancel")
        .default_response("connect")
        .build();
    dialog.add_response("cancel", language.text(Key::Cancel));
    dialog.add_response("connect", language.text(Key::Connect));
    dialog.set_response_appearance("connect", adw::ResponseAppearance::Suggested);
    let password_for_focus = password.clone();
    dialog.connect_response(None, move |dialog, response| {
        if response == "connect" {
            on_connect(password.text().to_string());
        }
        dialog.close();
    });
    dialog.present();
    password_for_focus.grab_focus();
}

fn connect_wifi(
    window: &adw::ApplicationWindow,
    widgets: &NetworkWidgets,
    ssid: String,
    password: String,
) {
    widgets.refresh.set_sensitive(false);
    widgets.radio.set_sensitive(false);
    widgets
        .status
        .set_text(&widgets.language.format(Key::ConnectingTo, &[&ssid]));
    let pending = widgets.clone();
    let window = window.clone();
    command_async(
        "nmcli",
        vec![
            "--ask".into(),
            "dev".into(),
            "wifi".into(),
            "connect".into(),
            "--".into(),
            ssid.clone(),
        ],
        Some(password),
        widgets.language,
        move |result| {
            pending.refresh.set_sensitive(true);
            pending.radio.set_sensitive(true);
            match result {
                Ok(_) => {
                    pending.connected.set(true);
                    pending.next.set_sensitive(true);
                    pending
                        .status
                        .set_text(&pending.language.format(Key::ConnectedTo, &[&ssid]));
                }
                Err(error) => {
                    pending
                        .status
                        .set_text(&pending.language.format(Key::ConnectFailed, &[&ssid]));
                    show_error(
                        &window,
                        pending.language,
                        pending.language.text(Key::WifiConnectionError),
                        &error,
                    );
                }
            }
        },
    );
}

fn account_page(
    window: &adw::ApplicationWindow,
    state: &Rc<RefCell<OobeState>>,
    nav: &adw::NavigationView,
    finish: adw::NavigationPage,
    finish_ready: gtk::Button,
    language: Language,
) -> adw::NavigationPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    group.set_title(language.text(Key::Account));
    group.set_description(Some(language.text(Key::AccountGroupDescription)));

    let full_name = adw::EntryRow::new();
    full_name.set_title(language.text(Key::FullName));
    full_name.set_input_purpose(gtk::InputPurpose::Name);
    group.add(&full_name);

    let username = adw::EntryRow::new();
    username.set_title(language.text(Key::Username));
    username.set_input_purpose(gtk::InputPurpose::Alpha);
    group.add(&username);

    let password = adw::PasswordEntryRow::new();
    password.set_title(language.text(Key::Password));
    group.add(&password);

    let confirm = adw::PasswordEntryRow::new();
    confirm.set_title(language.text(Key::ConfirmPassword));
    group.add(&confirm);
    page.add(&group);

    let error = error_label();
    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.add_css_class("dim-label");
    let feedback = gtk::Box::new(gtk::Orientation::Vertical, 6);
    feedback.append(&error);
    feedback.append(&status);
    let next = gtk::Button::with_label(language.text(Key::CreateAccount));
    let root = wizard_shell(
        language.text(Key::Account),
        language.text(Key::AccountDescription),
        Some(include_bytes!("../../assets/illustrations/account.svg")),
        page,
        Some(feedback),
        Some(next.clone()),
        None,
    );

    let nav_weak = nav.downgrade();
    let state = state.clone();
    let window = window.clone();
    next.clone().connect_clicked(move |_| {
        let full_name_value = full_name.text().trim().to_string();
        let username_value = username.text().trim().to_string();
        let password_value = password.text().to_string();
        let confirm_value = confirm.text().to_string();
        if let Err(message) = validate_account(
            &full_name_value,
            &username_value,
            &password_value,
            &confirm_value,
            language,
        ) {
            error.set_text(&message);
            error.set_visible(true);
            return;
        }
        error.set_visible(false);

        let current = state.borrow();
        let request = OobeRequest {
            language: current.language.code().into(),
            timezone: current.timezone.clone(),
            keyboard: current.keyboard.clone(),
            full_name: full_name_value,
            username: username_value,
            password: password_value,
        };
        drop(current);
        next.set_sensitive(false);
        status.set_text(language.text(Key::ApplyingSettings));
        let pending_window = window.clone();
        let pending_next = next.clone();
        let pending_status = status.clone();
        let pending_nav_weak = nav_weak.clone();
        let pending_finish = finish.clone();
        let pending_finish_ready = finish_ready.clone();
        background(
            move || submit_request(&request, REQUEST_PATH),
            move |result| {
                pending_next.set_sensitive(true);
                match result {
                    Ok(()) => {
                        pending_status.set_text(language.text(Key::SetupApplied));
                        pending_finish_ready.set_sensitive(true);
                        if let Some(nav) = pending_nav_weak.upgrade() {
                            nav.push(&pending_finish);
                        }
                    }
                    Err(message) => {
                        pending_status.set_text(language.text(Key::SetupFailedStatus));
                        show_error(
                            &pending_window,
                            language,
                            language.text(Key::SetupHelperFailed),
                            &message,
                        );
                    }
                }
            },
        );
    });

    navigation_page(&root, language.text(Key::Account))
}

fn finish_page(
    window: &adw::ApplicationWindow,
    app: &adw::Application,
    setup_complete: &Rc<Cell<bool>>,
    language: Language,
) -> (adw::NavigationPage, gtk::Button) {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let summary = gtk::Label::new(Some(language.text(Key::FinishSummary)));
    summary.set_wrap(true);
    summary.set_xalign(0.0);
    body.append(&summary);

    let status = gtk::Label::new(None);
    status.set_xalign(0.0);
    status.add_css_class("dim-label");
    body.append(&status);

    let finish = gtk::Button::with_label(language.text(Key::Finish));
    finish.set_sensitive(false);
    let root = wizard_shell(
        language.text(Key::Finish),
        language.text(Key::FinishDescription),
        Some(include_bytes!("../../assets/illustrations/finish.svg")),
        body,
        None,
        Some(finish.clone()),
        None,
    );

    let app_weak = app.downgrade();
    let window = window.clone();
    let setup_complete = setup_complete.clone();
    let pending_finish = finish.clone();
    finish.connect_clicked(move |_| {
        if !Path::new(DONE_PATH).exists() {
            status.set_text(language.text(Key::SetupNotCompleted));
            show_error(
                &window,
                language,
                language.text(Key::CouldNotFinish),
                language.text(Key::CompletionMarkerMissing),
            );
            return;
        }
        pending_finish.set_sensitive(false);
        status.set_text(language.text(Key::OnboardingComplete));
        setup_complete.set(true);
        window.set_deletable(true);
        if let Some(app) = app_weak.upgrade() {
            app.quit();
        }
    });

    (navigation_page(&root, language.text(Key::Finish)), finish)
}
