use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;
use gtk4 as gtk;
use libadwaita as adw;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Disk {
    device: String,
    model: String,
    size: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bootloader {
    SystemdBoot,
    Refind,
    BulbaBoot,
}

impl Bootloader {
    fn name(self) -> &'static str {
        match self {
            Self::SystemdBoot => "systemd-boot",
            Self::Refind => "refind",
            Self::BulbaBoot => "bulba-boot",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Welcome,
    Confirm,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Confirm => "confirm",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::Confirm => "Confirm",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Welcome => Self::Confirm,
            Self::Confirm => Self::Confirm,
        }
    }

    fn previous(self) -> Self {
        match self {
            Self::Welcome => Self::Welcome,
            Self::Confirm => Self::Welcome,
        }
    }
}

struct InstallResult {
    succeeded: bool,
    output: String,
}

fn parse_disks(output: &str) -> Vec<Disk> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let device = parts.next()?;
            let mut fields: Vec<_> = parts.collect();
            if fields.len() < 2 {
                return None;
            }
            let kind = fields.pop()?;
            if kind != "disk" {
                return None;
            }
            let size = fields.pop()?;
            let name = device.rsplit('/').next().unwrap_or_default();
            if ["zram", "loop", "sr"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
            {
                return None;
            }
            let model = if fields.is_empty() {
                "Disk".to_string()
            } else {
                fields.join(" ")
            };
            Some(Disk {
                device: device.to_string(),
                model,
                size: size.to_string(),
            })
        })
        .collect()
}

fn disks() -> Vec<Disk> {
    let output = Command::new("lsblk")
        .args(["-dpno", "NAME,MODEL,SIZE,TYPE"])
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    parse_disks(&output)
}

fn is_vm() -> bool {
    std::fs::read_to_string("/sys/class/dmi/id/product_name")
        .map(|product| {
            let product = product.to_lowercase();
            ["qemu", "kvm", "virtualbox", "vmware"]
                .iter()
                .any(|name| product.contains(name))
        })
        .unwrap_or(false)
}

/// The disk row to preselect. Exactly one physical disk is the only case
/// where the choice is unambiguous, so Continue works with zero input.
/// Several disks stay an explicit choice; none disables Continue.
fn preselect_disk(found: &[Disk]) -> Option<usize> {
    (found.len() == 1).then_some(0)
}

/// How long the destructive Confirm action stays disarmed after the page
/// switches to it: a double click or a held Return would otherwise land its
/// next activation on the same footer button, now labelled Erase & Install.
const CONFIRM_ARM_DELAY: Duration = Duration::from_millis(400);

/// Whether a primary-button activation that arrived `elapsed` after the last
/// page switch is a new press (true) or the tail of the one that switched
/// the page (false). No recorded switch means nothing to disarm.
fn confirm_armed(elapsed: Option<Duration>) -> bool {
    match elapsed {
        Some(elapsed) => elapsed >= CONFIRM_ARM_DELAY,
        None => true,
    }
}

/// The row an arrow key enters the list on when nothing is selected yet: the
/// first row for Down, the last for Up. GtkListBox's own first Down lands on
/// the second row, so the entry row is decided here instead.
fn entry_row(key: gtk::gdk::Key, count: usize) -> Option<usize> {
    match key {
        gtk::gdk::Key::Down => (count > 0).then_some(0),
        gtk::gdk::Key::Up => count.checked_sub(1),
        _ => None,
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Click {
    SelectDisk,
    Continue,
    Install,
}

/// Pointer clicks from launch to the install starting, one entry per click.
/// A sole disk is already selected, so it costs no click; several disks need
/// one explicit choice first. Zero disks cannot start. No step takes typed
/// text, so the flow always needs zero typed characters.
#[cfg(test)]
fn clicks_to_install(disk_count: usize) -> Vec<Click> {
    match disk_count {
        0 => Vec::new(),
        1 => vec![Click::Continue, Click::Install],
        _ => vec![Click::SelectDisk, Click::Continue, Click::Install],
    }
}

fn installer_command(disk: &str, bootloader: Bootloader) -> Command {
    let mut command = Command::new("bulba-install");
    command.args(["--disk", disk, "--yes", "--bootloader", bootloader.name()]);
    command
}

fn install(disk: &str, bootloader: Bootloader) -> InstallResult {
    let output = match installer_command(disk, bootloader).output() {
        Ok(output) => output,
        Err(error) => {
            return InstallResult {
                succeeded: false,
                output: format!("Could not start bulba-install: {error}"),
            };
        }
    };
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if text.trim().is_empty() {
        text = if output.status.success() {
            "Installation finished.".to_string()
        } else {
            format!("bulba-install exited with {}.", output.status)
        };
    }
    InstallResult {
        succeeded: output.status.success(),
        output: text,
    }
}

fn logo() -> gtk::Image {
    let bytes = include_bytes!("../../assets/icons/logo.png");
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_read(Cursor::new(bytes))
        .expect("the embedded BulbaOS logo must decode");
    let image = gtk::Image::from_paintable(Some(&gtk::gdk::Texture::for_pixbuf(&pixbuf)));
    // Source PNG is 128 square with an 82x66 glyph bbox; show at true size.
    image.set_pixel_size(128);
    image
}

fn theme_color_scheme(mode: &str) -> adw::ColorScheme {
    match mode.trim() {
        "light" => adw::ColorScheme::ForceLight,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    }
}

fn saved_theme_mode() -> String {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    for path in [format!("{home}/.config/bulba/theme"), "/etc/bulba/theme".to_string()] {
        if let Ok(mode) = std::fs::read_to_string(&path) {
            let mode = mode.trim();
            if !mode.is_empty() {
                return mode.to_string();
            }
        }
    }
    String::new()
}

fn valid_hex6(value: &str) -> bool {
    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

// Same section/accent parsing as bulba-shell load_palette, accent only.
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
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "accent" {
                let value = value.trim();
                return valid_hex6(value).then(|| format!("#{value}"));
            }
        }
    }
    None
}

fn load_palette_accent(light: bool) -> String {
    let section = if light { "light" } else { "dark" };
    let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
    for path in [format!("{home}/.config/bulba/palette"), "/etc/bulba/palette".to_string()] {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Some(accent) = palette_accent(&text, section) {
                return accent;
            }
        }
    }
    "#ffa62b".to_string()
}

fn accent_fg(accent: &str) -> &'static str {
    let hex = accent.strip_prefix('#').unwrap_or(accent);
    let channel = |start: usize| u8::from_str_radix(hex.get(start..start + 2).unwrap_or("00"), 16).unwrap_or(0) as f32;
    let luminance = (0.2126 * channel(0) + 0.7152 * channel(2) + 0.0722 * channel(4)) / 255.0;
    if luminance > 0.55 { "black" } else { "white" }
}

fn primary_action(page: Page, has_disk: bool, complete: bool) -> (&'static str, bool) {
    if complete {
        return ("Close", true);
    }
    match page {
        Page::Confirm => ("Erase & Install", has_disk),
        Page::Welcome => ("Continue", has_disk),
    }
}

fn update_footer(
    page: Page,
    has_disk: bool,
    complete: bool,
    back: &gtk::Button,
    primary: &gtk::Button,
) {
    back.set_visible(page != Page::Welcome && !complete);
    let (label, sensitive) = primary_action(page, has_disk, complete);
    primary.set_label(label);
    primary.set_sensitive(sensitive);
}

/// Maps BULBA_INSTALLER_PAGE to a page. 1 was the old Disk page, now merged
/// into Welcome, so 0 and 1 land on Welcome and 2+ on Confirm.
fn page_from_env(value: Option<&str>) -> Page {
    match value.and_then(|value| value.parse::<usize>().ok()).unwrap_or(0) {
        2.. => Page::Confirm,
        _ => Page::Welcome,
    }
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("org.bulbaos.Installer")
        .build();

    app.connect_activate(|app| {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Install BulbaOS")
            .default_width(820)
            .default_height(620)
            .build();

        let theme_mode = saved_theme_mode();
        adw::StyleManager::default().set_color_scheme(theme_color_scheme(&theme_mode));
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_decoration_layout(Some(":close"));
        }
        // Surfaces and buttons keep Adwaita defaults (@window_bg_color,
        // @card_bg_color, @headerbar_bg_color); only accent/error are themed.
        // The focus rules keep keyboard focus visible on buttons and rows.
        let accent = load_palette_accent(theme_mode.trim() == "light");
        let css = gtk::CssProvider::new();
        css.load_from_data(&format!(
            "@define-color accent_bg_color {};\n@define-color accent_color @accent_bg_color;\n@define-color accent_fg_color {};\n.error {{ color: @error_color; }}\n.bulba-warning > revealer > widget {{ background-color: @error_bg_color; color: @error_fg_color; }}\nbutton:focus, row:focus {{ outline-color: @accent_bg_color; outline-style: solid; outline-width: 2px; outline-offset: -2px; }}\n",
            accent,
            accent_fg(&accent)
        ));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        let window_title = adw::WindowTitle::new("Install BulbaOS", "Welcome");
        header.set_title_widget(Some(&window_title));
        let bootloader = Rc::new(Cell::new(Bootloader::SystemdBoot));
        let advanced = gtk::Button::from_icon_name("preferences-system-symbolic");
        advanced.set_tooltip_text(Some("Advanced"));
        header.pack_end(&advanced);
        toolbar.add_top_bar(&header);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        toolbar.set_content(Some(&stack));

        let selected = Rc::new(RefCell::new(None::<Disk>));
        let page = Rc::new(Cell::new(Page::Welcome));
        let complete = Rc::new(Cell::new(false));
        let busy = Rc::new(Cell::new(false));
        let advanced_window = adw::PreferencesWindow::builder()
            .title("Advanced")
            .default_width(520)
            .default_height(320)
            .build();
        let advanced_page = adw::PreferencesPage::new();
        let advanced_group = adw::PreferencesGroup::new();
        advanced_group.set_title("Boot loader");
        advanced_group.set_description(Some("systemd-boot is the verified recommended default. Warning: rEFInd is EXPERIMENTAL and may not boot the installed system (root= does not reliably reach the kernel, a known issue). bulba-boot (the BulbaOS boot manager) is EXPERIMENTAL too."));
        let bootloader_row = adw::ComboRow::new();
        bootloader_row.set_title("Boot loader");
        bootloader_row.set_model(Some(&gtk::StringList::new(&[
            "systemd-boot",
            "rEFInd (EXPERIMENTAL)",
            "bulba-boot (EXPERIMENTAL)",
        ])));
        advanced_group.add(&bootloader_row);
        advanced_page.add(&advanced_group);
        advanced_window.add(&advanced_page);
        let advanced_bootloader = bootloader.clone();
        bootloader_row.connect_selected_notify(move |row| {
            advanced_bootloader.set(match row.selected() {
                1 => Bootloader::Refind,
                2 => Bootloader::BulbaBoot,
                _ => Bootloader::SystemdBoot,
            });
        });
        let advanced_parent = window.clone();
        advanced.connect_clicked(move |_| {
            advanced_window.set_transient_for(Some(&advanced_parent));
            advanced_window.present();
        });

        // The confirmation page names the disk and is the only consent: its
        // single Erase & Install button is the destructive action itself.
        let confirm_group = adw::PreferencesGroup::new();
        confirm_group.set_title("Confirm installation");
        confirm_group.set_description(Some("Go back and choose a disk to continue."));
        let whole_disk_row = adw::ActionRow::builder()
            .title("Whole disk only")
            .subtitle("BulbaOS cannot shrink a disk or install next to another OS. The entire disk is erased.")
            .build();
        whole_disk_row.add_prefix(&gtk::Image::from_icon_name("dialog-warning-symbolic"));
        confirm_group.add(&whole_disk_row);
        let error_label = gtk::Label::new(None);
        error_label.add_css_class("error");
        error_label.set_wrap(true);
        error_label.set_xalign(0.0);
        error_label.set_selectable(true);
        error_label.set_visible(false);

        let back = gtk::Button::with_label("Back");
        let primary = gtk::Button::with_label("Continue");
        primary.add_css_class("suggested-action");

        let disk_group = adw::PreferencesGroup::new();
        disk_group.set_title("Choose a disk");
        disk_group.set_description(Some(
            "BulbaOS installs on one whole disk. The selected disk will be erased; other disks stay untouched.",
        ));
        let found = Rc::new(disks());
        let disk_list = Rc::new(RefCell::new(None::<gtk::ListBox>));
        // Armed while a programmatic focus grab may select a row: focusing a
        // single-selection ListBox selects its focused row, which is not the
        // user's choice. Shared with the Back handler, which re-grabs focus.
        let suppress_focus_selection = Rc::new(Cell::new(preselect_disk(&found).is_none()));
        if found.is_empty() {
            let empty = adw::ActionRow::new();
            empty.set_title("No physical disks found");
            empty.set_subtitle("Connect a disk and restart the installer.");
            empty.add_prefix(&gtk::Image::from_icon_name("drive-harddisk-symbolic"));
            disk_group.add(&empty);
        } else {
            let list = gtk::ListBox::new();
            *disk_list.borrow_mut() = Some(list.clone());
            list.set_selection_mode(gtk::SelectionMode::Single);
            list.add_css_class("boxed-list");
            for disk in found.iter() {
                let row = adw::ActionRow::new();
                row.set_title(&disk.model);
                row.set_subtitle(&format!("{}  {}", disk.size, disk.device));
                row.add_prefix(&gtk::Image::from_icon_name("drive-harddisk-symbolic"));
                list.append(&row);
            }
            let selected_row = selected.clone();
            let found_row = found.clone();
            let confirm_group_row = confirm_group.clone();
            let back_row = back.clone();
            let primary_row = primary.clone();
            let page_row = page.clone();
            let complete_row = complete.clone();
            let primary_activate = primary.clone();
            // Several disks are an explicit choice, so the one selection
            // that focus causes is discarded; later selections from clicks
            // or keys are the user's.
            list.connect_row_activated(move |_, _| primary_activate.emit_clicked());
            let row_suppress = suppress_focus_selection.clone();
            list.connect_row_selected(move |list, row| {
                if row.is_some() && row_suppress.replace(false) {
                    list.unselect_all();
                    *selected_row.borrow_mut() = None;
                    update_footer(
                        page_row.get(),
                        false,
                        complete_row.get(),
                        &back_row,
                        &primary_row,
                    );
                    return;
                }
                let Some(row) = row else {
                    *selected_row.borrow_mut() = None;
                    update_footer(
                        page_row.get(),
                        false,
                        complete_row.get(),
                        &back_row,
                        &primary_row,
                    );
                    return;
                };
                let Some(disk) = found_row.get(row.index() as usize).cloned() else {
                    return;
                };
                confirm_group_row.set_title(&format!("Erase {}?", disk.device));
                confirm_group_row.set_description(Some(&format!(
                    "{} · {}. This erases the entire disk, including any other operating system and all personal files on it.",
                    disk.model, disk.size
                )));
                *selected_row.borrow_mut() = Some(disk);
                update_footer(
                    page_row.get(),
                    true,
                    complete_row.get(),
                    &back_row,
                    &primary_row,
                );
            });
            // With nothing selected, the first arrow enters the list at the
            // edge it points from; GtkListBox alone would start at row 1.
            let entry_keys = gtk::EventControllerKey::new();
            entry_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let entry_list = list.clone();
            let entry_count = found.len();
            entry_keys.connect_key_pressed(move |_, key, _, _| {
                if entry_list.selected_row().is_some() {
                    return glib::Propagation::Proceed;
                }
                let Some(index) = entry_row(key, entry_count) else {
                    return glib::Propagation::Proceed;
                };
                let row = entry_list.row_at_index(index as i32);
                entry_list.select_row(row.as_ref());
                if let Some(row) = row {
                    row.grab_focus();
                }
                glib::Propagation::Stop
            });
            list.add_controller(entry_keys);
            if let Some(index) = preselect_disk(&found) {
                list.select_row(list.row_at_index(index as i32).as_ref());
            }
            disk_group.add(&list);
        }

        let welcome = gtk::Box::new(gtk::Orientation::Vertical, 18);
        welcome.set_valign(gtk::Align::Center);
        welcome.set_margin_start(24);
        welcome.set_margin_end(24);
        welcome.set_margin_top(24);
        welcome.set_margin_bottom(24);
        let hero = gtk::Box::new(gtk::Orientation::Vertical, 6);
        hero.set_halign(gtk::Align::Center);
        let welcome_title = gtk::Label::new(Some("Welcome to BulbaOS"));
        welcome_title.add_css_class("title-1");
        let welcome_text = gtk::Label::new(Some(
            "Pick the disk to install on, then confirm the erase. Setup continues on first boot.",
        ));
        welcome_text.add_css_class("dim-label");
        welcome_text.set_wrap(true);
        welcome_text.set_max_width_chars(48);
        welcome_text.set_justify(gtk::Justification::Center);
        hero.append(&logo());
        hero.append(&welcome_title);
        hero.append(&welcome_text);
        if is_vm() {
            let vm = gtk::Label::new(Some("Virtual machine detected. Try BulbaOS on real hardware, too."));
            vm.add_css_class("dim-label");
            vm.set_wrap(true);
            vm.set_max_width_chars(48);
            vm.set_justify(gtk::Justification::Center);
            hero.append(&vm);
        }
        welcome.append(&hero);
        let disk_clamp = adw::Clamp::new();
        disk_clamp.set_maximum_size(560);
        disk_clamp.set_child(Some(&disk_group));
        welcome.append(&disk_clamp);
        stack.add_titled(&welcome, Some("welcome"), "Welcome");

        let warning = adw::Banner::new(
            "The entire disk will be erased, including any other operating system and all personal files. This cannot be undone.",
        );
        warning.add_css_class("bulba-warning");
        warning.set_revealed(true);
        let confirm_page = adw::PreferencesPage::new();
        confirm_page.set_vexpand(true);
        confirm_page.add(&confirm_group);
        // PreferencesPage::add only takes groups, so Banner and the
        // error label sit in a box around the page instead.
        let error_clamp = adw::Clamp::new();
        error_clamp.set_maximum_size(600);
        error_clamp.set_child(Some(&error_label));
        let confirm_content = gtk::Box::new(gtk::Orientation::Vertical, 12);
        confirm_content.append(&warning);
        confirm_content.append(&confirm_page);
        confirm_content.append(&error_clamp);

        let progress = adw::StatusPage::new();
        progress.set_title("Installing BulbaOS");
        progress.set_description(Some(
            "Partitioning the disk, copying the system and installing the boot loader.",
        ));
        progress.set_icon_name(Some("system-software-install-symbolic"));
        let spinner = gtk::Spinner::new();
        spinner.set_size_request(36, 36);
        let progress_log = gtk::Label::new(None);
        progress_log.add_css_class("dim-label");
        progress_log.set_wrap(true);
        progress_log.set_max_width_chars(64);
        let progress_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
        progress_box.set_halign(gtk::Align::Center);
        progress_box.append(&spinner);
        progress_box.append(&progress_log);
        progress.set_child(Some(&progress_box));

        let finished = adw::StatusPage::new();
        finished.set_title("Installation complete");
        finished.set_description(Some("Close the installer and restart your computer."));
        // Previous finished icon name is absent from target Adwaita
        // stock; checkbox-checked-symbolic is present (symbolic/ui).
        finished.set_icon_name(Some("checkbox-checked-symbolic"));
        let finished_log = gtk::Label::new(None);
        finished_log.add_css_class("dim-label");
        finished_log.set_wrap(true);
        finished_log.set_max_width_chars(64);
        finished.set_child(Some(&finished_log));

        let confirm_stack = gtk::Stack::new();
        confirm_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        confirm_stack.add_named(&confirm_content, Some("confirm"));
        confirm_stack.add_named(&progress, Some("progress"));
        confirm_stack.add_named(&finished, Some("finished"));
        confirm_stack.set_visible_child_name("confirm");
        stack.add_titled(&confirm_stack, Some("confirm"), "Confirm");

        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        buttons.set_homogeneous(true);
        buttons.append(&back);
        buttons.append(&primary);
        let footer_spacer = gtk::Label::new(None);
        footer_spacer.set_hexpand(true);
        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        footer.set_margin_top(12);
        footer.set_margin_bottom(12);
        footer.set_margin_start(12);
        footer.set_margin_end(12);
        footer.append(&footer_spacer);
        footer.append(&buttons);
        toolbar.add_bottom_bar(&footer);
        window.set_content(Some(&toolbar));
        // Enter activates the visible default action on every page.
        window.set_default_widget(Some(&primary));

        let go_back: Rc<dyn Fn()> = Rc::new({
            let back_page = page.clone();
            let back_stack = stack.clone();
            let back_title = window_title.clone();
            let back_selected = selected.clone();
            let back_complete = complete.clone();
            let back_button = back.clone();
            let back_primary = primary.clone();
            let back_disk_list = disk_list.clone();
            let back_error = error_label.clone();
            let back_suppress = suppress_focus_selection.clone();
            move || {
                if back_page.get() == Page::Welcome {
                    return;
                }
                let previous = back_page.get().previous();
                back_page.set(previous);
                back_stack.set_visible_child_name(previous.name());
                back_title.set_subtitle(previous.title());
                update_footer(
                    previous,
                    back_selected.borrow().is_some(),
                    back_complete.get(),
                    &back_button,
                    &back_primary,
                );
                // A failed install's error belongs to the Confirm visit that
                // produced it; never carry it into the next one.
                back_error.set_visible(false);
                match (back_disk_list.borrow().as_ref(), back_selected.borrow().is_some()) {
                    (Some(list), false) => {
                        // The stack switch re-runs the focus chain, so grab
                        // once the page is mapped. Any selection the grab
                        // causes is discarded; the next click or key is not.
                        let list = list.clone();
                        let suppress = back_suppress.clone();
                        glib::idle_add_local_once(move || {
                            // A click that landed between Back and this idle
                            // is the user's choice; never discard it.
                            if list.selected_row().is_some() {
                                return;
                            }
                            suppress.set(true);
                            // Focus a row, not the list: a list with focus but no
                            // focused row ignores arrow keys. Focusing the row
                            // selects it; that selection is discarded here.
                            match list.row_at_index(0) {
                                Some(row) => {
                                    row.grab_focus();
                                }
                                None => {
                                    list.grab_focus();
                                }
                            }
                            suppress.set(false);
                            list.unselect_all();
                        });
                    }
                    _ => {
                        back_primary.grab_focus();
                    }
                }
            }
        });
        let back_click = go_back.clone();
        back.connect_clicked(move |_| back_click());

        let escape = gtk::EventControllerKey::new();
        let escape_page = page.clone();
        let escape_complete = complete.clone();
        let escape_busy = busy.clone();
        let escape_back = go_back.clone();
        let escape_window = window.clone();
        escape.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Escape {
                return glib::Propagation::Proceed;
            }
            if escape_busy.get() {
                return glib::Propagation::Stop;
            }
            if escape_complete.get() || escape_page.get() == Page::Welcome {
                escape_window.close();
            } else {
                escape_back();
            }
            glib::Propagation::Stop
        });
        window.add_controller(escape);

        // Holding Return auto-repeats it; a repeat must not consent on the
        // page the first press switched to.
        let return_down = Rc::new(Cell::new(false));
        let repeat_keys = gtk::EventControllerKey::new();
        repeat_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let repeat_pressed = return_down.clone();
        repeat_keys.connect_key_pressed(move |_, key, _, _| {
            if key != gtk::gdk::Key::Return && key != gtk::gdk::Key::KP_Enter {
                return glib::Propagation::Proceed;
            }
            if repeat_pressed.replace(true) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        repeat_keys.connect_key_released(move |_, key, _, _| {
            if key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter {
                return_down.set(false);
            }
        });
        window.add_controller(repeat_keys);

        let primary_armed_at = Rc::new(Cell::new(None::<Instant>));
        let primary_page = page.clone();
        let primary_stack = stack.clone();
        let primary_title = window_title.clone();
        let primary_selected = selected.clone();
        let primary_complete = complete.clone();
        let primary_busy = busy.clone();
        let primary_confirm_stack = confirm_stack.clone();
        let primary_spinner = spinner.clone();
        let primary_progress_log = progress_log.clone();
        let primary_finished_log = finished_log.clone();
        let primary_error = error_label.clone();
        let primary_back = back.clone();
        let primary_button = primary.clone();
        let primary_window = window.clone();
        let primary_bootloader = bootloader.clone();
        primary.connect_clicked(move |_| {
            if primary_complete.get() {
                primary_window.close();
                return;
            }
            match primary_page.get() {
                Page::Welcome => {
                    if primary_selected.borrow().is_none() {
                        return;
                    }
                    primary_error.set_visible(false);
                    let next = primary_page.get().next();
                    primary_page.set(next);
                    primary_stack.set_visible_child_name(next.name());
                    primary_title.set_subtitle(next.title());
                    // The click that switched pages must not also consent on
                    // the page it switched to.
                    primary_armed_at.set(Some(Instant::now()));
                    update_footer(
                        next,
                        true,
                        primary_complete.get(),
                        &primary_back,
                        &primary_button,
                    );
                    // The stack switch re-runs the page focus chain, so grab
                    // focus once it has settled.
                    let focus_button = primary_button.clone();
                    glib::idle_add_local_once(move || {
                        focus_button.grab_focus();
                    });
                }
                Page::Confirm => {
                    if !confirm_armed(primary_armed_at.get().map(|at| at.elapsed())) {
                        return;
                    }
                    let Some(disk) = primary_selected.borrow().clone() else {
                        return;
                    };
                    primary_busy.set(true);
                    primary_error.set_visible(false);
                    primary_confirm_stack.set_visible_child_name("progress");
                    primary_spinner.start();
                    primary_back.set_visible(false);
                    primary_button.set_label("Installing...");
                    primary_button.set_sensitive(false);
                    let (sender, receiver) = mpsc::channel();
                    let bootloader = primary_bootloader.get();
                    thread::spawn(move || {
                        let _ = sender.send(install(&disk.device, bootloader));
                    });
                    let result_stack = primary_confirm_stack.clone();
                    let result_spinner = primary_spinner.clone();
                    let result_progress_log = primary_progress_log.clone();
                    let result_finished_log = primary_finished_log.clone();
                    let result_error = primary_error.clone();
                    let result_complete = primary_complete.clone();
                    let result_busy = primary_busy.clone();
                    let result_selected = primary_selected.clone();
                    let result_page = primary_page.clone();
                    let result_back = primary_back.clone();
                    let result_button = primary_button.clone();
                    glib::timeout_add_local(Duration::from_millis(100), move || {
                        let result = match receiver.try_recv() {
                            Ok(result) => result,
                            Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                            Err(mpsc::TryRecvError::Disconnected) => InstallResult {
                                succeeded: false,
                                output: "The installer stopped unexpectedly.".to_string(),
                            },
                        };
                        result_busy.set(false);
                        result_spinner.stop();
                        result_progress_log.set_text(&result.output);
                        if result.succeeded {
                            result_finished_log.set_text(&result.output);
                            result_stack.set_visible_child_name("finished");
                            result_complete.set(true);
                        } else {
                            result_stack.set_visible_child_name("confirm");
                            result_error.set_text(&result.output);
                            result_error.set_visible(true);
                        }
                        update_footer(
                            result_page.get(),
                            result_selected.borrow().is_some(),
                            result_complete.get(),
                            &result_back,
                            &result_button,
                        );
                        result_button.grab_focus();
                        glib::ControlFlow::Break
                    });
                }
            }
        });

        let initial_page = page_from_env(std::env::var("BULBA_INSTALLER_PAGE").ok().as_deref());
        page.set(initial_page);
        stack.set_visible_child_name(initial_page.name());
        window_title.set_subtitle(initial_page.title());
        update_footer(
            initial_page,
            selected.borrow().is_some(),
            complete.get(),
            &back,
            &primary,
        );

        window.present();
        match initial_page {
            Page::Welcome => match (disk_list.borrow().as_ref(), selected.borrow().is_some()) {
                (Some(list), false) => {
                    list.grab_focus();
                }
                _ => {
                    primary.grab_focus();
                }
            },
            Page::Confirm => {
                primary.grab_focus();
            }
        }
    });
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_listing_keeps_only_physical_disks() {
        let disks = parse_disks(
            "/dev/sda ST2000DM008-2FR102 1.8T disk\n\
             /dev/nvme0n1 Samsung SSD 970 EVO Plus 465.8G disk\n\
             /dev/zram0 62.7G disk\n\
             /dev/loop0 64G disk\n\
             /dev/sr0 1024M disk\n\
             /dev/sda1 1.8T part\n\
             /dev/mmcblk0 32G disk\n",
        );
        assert_eq!(
            disks,
            vec![
                Disk {
                    device: "/dev/sda".into(),
                    model: "ST2000DM008-2FR102".into(),
                    size: "1.8T".into(),
                },
                Disk {
                    device: "/dev/nvme0n1".into(),
                    model: "Samsung SSD 970 EVO Plus".into(),
                    size: "465.8G".into(),
                },
                Disk {
                    device: "/dev/mmcblk0".into(),
                    model: "Disk".into(),
                    size: "32G".into(),
                },
            ]
        );
    }

    #[test]
    fn sole_physical_disk_is_preselected() {
        let single = parse_disks("/dev/vda QEMU HARDDISK 20G disk\n");
        assert_eq!(single.len(), 1);
        assert_eq!(preselect_disk(&single), Some(0));

        // zram, loop and optical devices are filtered, so nothing is left.
        let virtual_only =
            parse_disks("/dev/zram0 62.7G disk\n/dev/loop0 64G disk\n/dev/sr0 1024M disk\n");
        assert!(virtual_only.is_empty());
        assert_eq!(preselect_disk(&virtual_only), None);

        let multiple = parse_disks("/dev/sda A 1T disk\n/dev/nvme0n1 B 2T disk\n");
        assert_eq!(multiple.len(), 2);
        assert_eq!(preselect_disk(&multiple), None);
        assert_eq!(preselect_disk(&[]), None);
    }

    #[test]
    fn install_clicks_are_two_with_one_disk_and_three_with_several() {
        // One disk is preselected: Continue, then Erase & Install.
        assert_eq!(clicks_to_install(1), vec![Click::Continue, Click::Install]);
        // Several disks start with no selection, so choosing a row is a click.
        assert_eq!(
            clicks_to_install(2),
            vec![Click::SelectDisk, Click::Continue, Click::Install]
        );
        assert_eq!(
            clicks_to_install(3),
            vec![Click::SelectDisk, Click::Continue, Click::Install]
        );
        // No disk: Continue is insensitive, so the flow cannot start.
        assert!(clicks_to_install(0).is_empty());
    }

    #[test]
    fn primary_action_gates_on_disk() {
        assert_eq!(
            primary_action(Page::Welcome, false, false),
            ("Continue", false)
        );
        assert_eq!(
            primary_action(Page::Welcome, true, false),
            ("Continue", true)
        );
        assert_eq!(
            primary_action(Page::Confirm, false, false),
            ("Erase & Install", false)
        );
        assert_eq!(
            primary_action(Page::Confirm, true, false),
            ("Erase & Install", true)
        );
        assert_eq!(primary_action(Page::Confirm, true, true), ("Close", true));
    }

    #[test]
    fn wizard_goes_welcome_then_confirm() {
        assert_eq!(Page::Welcome.next(), Page::Confirm);
        assert_eq!(Page::Confirm.previous(), Page::Welcome);
        assert_eq!(page_from_env(None), Page::Welcome);
        assert_eq!(page_from_env(Some("0")), Page::Welcome);
        // 1 used to be the Disk page, merged into Welcome.
        assert_eq!(page_from_env(Some("1")), Page::Welcome);
        assert_eq!(page_from_env(Some("2")), Page::Confirm);
        assert_eq!(page_from_env(Some("9")), Page::Confirm);
        assert_eq!(page_from_env(Some("junk")), Page::Welcome);
    }

    #[test]
    fn theme_mode_mapping() {
        assert_eq!(theme_color_scheme("light"), adw::ColorScheme::ForceLight);
        assert_eq!(theme_color_scheme("dark"), adw::ColorScheme::ForceDark);
        assert_eq!(theme_color_scheme("auto"), adw::ColorScheme::Default);
        assert_eq!(theme_color_scheme(""), adw::ColorScheme::Default);
        assert_eq!(theme_color_scheme("broken"), adw::ColorScheme::Default);
    }

    #[test]
    fn palette_accent_parsing() {
        let text = "[dark]\naccent=ffa62b\nbg=000000\n[light]\naccent=ff8a00\n";
        assert_eq!(palette_accent(text, "dark").as_deref(), Some("#ffa62b"));
        assert_eq!(palette_accent(text, "light").as_deref(), Some("#ff8a00"));
        assert_eq!(palette_accent("[dark]\naccent=red\n", "dark"), None);
        assert_eq!(palette_accent("[light]\naccent=ff8a00\n", "dark"), None);
        assert_eq!(accent_fg("#ffa62b"), "black");
        assert_eq!(accent_fg("#101010"), "white");
    }

    #[test]
    fn backend_invocation_selects_bootloader() {
        let command = installer_command("/dev/nvme0n1", Bootloader::SystemdBoot);
        assert_eq!(command.get_program(), "bulba-install");
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "--disk",
                "/dev/nvme0n1",
                "--yes",
                "--bootloader",
                "systemd-boot"
            ]
        );
        let bulba_boot_args: Vec<_> = installer_command("/dev/nvme0n1", Bootloader::BulbaBoot)
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(bulba_boot_args[bulba_boot_args.len() - 1], "bulba-boot");
    }

    #[test]
    fn confirm_ignores_the_activation_that_switched_the_page() {
        assert!(confirm_armed(None));
        assert!(!confirm_armed(Some(Duration::from_millis(0))));
        assert!(!confirm_armed(Some(Duration::from_millis(40))));
        assert!(!confirm_armed(Some(Duration::from_millis(250))));
        assert!(!confirm_armed(Some(
            CONFIRM_ARM_DELAY - Duration::from_millis(1)
        )));
        assert!(confirm_armed(Some(CONFIRM_ARM_DELAY)));
        assert!(confirm_armed(Some(Duration::from_millis(600))));
    }

    #[test]
    fn arrows_enter_the_list_at_the_edge_they_point_from() {
        assert_eq!(entry_row(gtk::gdk::Key::Down, 2), Some(0));
        assert_eq!(entry_row(gtk::gdk::Key::Up, 2), Some(1));
        assert_eq!(entry_row(gtk::gdk::Key::Down, 1), Some(0));
        assert_eq!(entry_row(gtk::gdk::Key::Up, 1), Some(0));
        assert_eq!(entry_row(gtk::gdk::Key::Down, 0), None);
        assert_eq!(entry_row(gtk::gdk::Key::Up, 0), None);
        assert_eq!(entry_row(gtk::gdk::Key::Tab, 2), None);
    }
}
