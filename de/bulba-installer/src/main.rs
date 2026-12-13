use std::cell::{Cell, RefCell};
use std::io::Cursor;
use std::process::Command;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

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
    Disk,
    Confirm,
}

impl Page {
    fn name(self) -> &'static str {
        match self {
            Self::Welcome => "welcome",
            Self::Disk => "disk",
            Self::Confirm => "confirm",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::Disk => "Disk",
            Self::Confirm => "Confirm",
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

fn primary_action(
    page: Page,
    has_disk: bool,
    understood: bool,
    complete: bool,
) -> (&'static str, bool) {
    if complete {
        return ("Close", true);
    }
    match page {
        Page::Confirm => ("Install", has_disk && understood),
        Page::Disk => ("Continue", has_disk),
        Page::Welcome => ("Continue", true),
    }
}

fn update_footer(
    page: Page,
    has_disk: bool,
    understood: bool,
    complete: bool,
    back: &gtk::Button,
    primary: &gtk::Button,
) {
    back.set_visible(page != Page::Welcome && !complete);
    let (label, sensitive) = primary_action(page, has_disk, understood, complete);
    primary.set_label(label);
    primary.set_sensitive(sensitive);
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
        let accent = load_palette_accent(theme_mode.trim() == "light");
        let css = gtk::CssProvider::new();
        css.load_from_data(&format!(
            "@define-color accent_bg_color {};\n@define-color accent_color @accent_bg_color;\n@define-color accent_fg_color {};\n.error {{ color: @error_color; }}\n.bulba-warning > revealer > widget {{ background-color: @error_bg_color; color: @error_fg_color; }}\n",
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

        let welcome = gtk::Box::new(gtk::Orientation::Vertical, 18);
        welcome.set_halign(gtk::Align::Center);
        welcome.set_valign(gtk::Align::Center);
        welcome.set_margin_start(40);
        welcome.set_margin_end(40);
        let welcome_title = gtk::Label::new(Some("Welcome to BulbaOS"));
        welcome_title.add_css_class("title-1");
        let welcome_text = gtk::Label::new(Some(
            "Choose a disk to install BulbaOS, then finish setup on first boot.",
        ));
        welcome_text.add_css_class("dim-label");
        welcome_text.set_wrap(true);
        welcome_text.set_max_width_chars(48);
        welcome_text.set_justify(gtk::Justification::Center);
        welcome.append(&logo());
        welcome.append(&welcome_title);
        welcome.append(&welcome_text);
        if is_vm() {
            let vm = gtk::Label::new(Some("Virtual machine detected. Try BulbaOS on real hardware, too."));
            vm.add_css_class("dim-label");
            vm.set_wrap(true);
            vm.set_max_width_chars(48);
            vm.set_justify(gtk::Justification::Center);
            welcome.append(&vm);
        }
        stack.add_titled(&welcome, Some("welcome"), "Welcome");

        let selected = Rc::new(RefCell::new(None::<Disk>));
        let page = Rc::new(Cell::new(Page::Welcome));
        let complete = Rc::new(Cell::new(false));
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
        // Consent keeps the original CheckButton state/gating; the
        // ActionRow is its activatable widget, so row clicks toggle it.
        let understood_box = gtk::CheckButton::new();
        let consent_row = adw::ActionRow::builder()
            .title("I understand")
            .activatable_widget(&understood_box)
            .build();
        consent_row.add_suffix(&understood_box);
        let confirm_group = adw::PreferencesGroup::new();
        confirm_group.set_title("Confirm installation");
        confirm_group.set_description(Some("Go back and choose a disk to continue."));
        confirm_group.add(&consent_row);
        let error_label = gtk::Label::new(None);
        error_label.add_css_class("error");
        error_label.set_wrap(true);
        error_label.set_xalign(0.0);
        error_label.set_selectable(true);
        error_label.set_visible(false);

        let back = gtk::Button::with_label("Back");
        let primary = gtk::Button::with_label("Continue");
        primary.add_css_class("suggested-action");

        let disk_page = adw::PreferencesPage::new();
        let disk_group = adw::PreferencesGroup::new();
        disk_group.set_title("Choose a disk");
        disk_group.set_description(Some("The selected disk will be erased. Other disks stay untouched."));
        let found = Rc::new(disks());
        let disk_list = Rc::new(RefCell::new(None::<gtk::ListBox>));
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
            let understood_row = understood_box.clone();
            let back_row = back.clone();
            let primary_row = primary.clone();
            let page_row = page.clone();
            let complete_row = complete.clone();
            let primary_activate = primary.clone();
            list.connect_row_activated(move |_, _| primary_activate.emit_clicked());
            list.connect_row_selected(move |_, row| {
                let Some(row) = row else {
                    return;
                };
                let Some(disk) = found_row.get(row.index() as usize).cloned() else {
                    return;
                };
                confirm_group_row.set_title(&format!("Erase {}?", disk.model));
                confirm_group_row.set_description(Some(&format!(
                    "All data on {} ({}) will be permanently erased.",
                    disk.device, disk.size
                )));
                *selected_row.borrow_mut() = Some(disk);
                understood_row.set_active(false);
                update_footer(
                    page_row.get(),
                    true,
                    false,
                    complete_row.get(),
                    &back_row,
                    &primary_row,
                );
            });
            disk_group.add(&list);
        }
        disk_page.add(&disk_group);
        stack.add_titled(&disk_page, Some("disk"), "Disk");

        let warning = adw::Banner::new(
            "The entire disk will be erased. Back up your files before continuing.",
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

        let understood = understood_box.clone();
        let selected_footer = selected.clone();
        let page_footer = page.clone();
        let complete_footer = complete.clone();
        let back_footer = back.clone();
        let primary_footer = primary.clone();
        understood_box.connect_toggled(move |checkbox| {
            update_footer(
                page_footer.get(),
                selected_footer.borrow().is_some(),
                checkbox.is_active(),
                complete_footer.get(),
                &back_footer,
                &primary_footer,
            );
            if checkbox.is_active() && page_footer.get() == Page::Confirm {
                primary_footer.grab_focus();
            }
        });

        let back_page = page.clone();
        let back_stack = stack.clone();
        let back_title = window_title.clone();
        let back_selected = selected.clone();
        let back_understood = understood.clone();
        let back_complete = complete.clone();
        let back_button = back.clone();
        let back_primary = primary.clone();
        let back_disk_list = disk_list.clone();
        back.connect_clicked(move |_| {
            let previous = match back_page.get() {
                Page::Confirm => Page::Disk,
                Page::Disk => Page::Welcome,
                Page::Welcome => Page::Welcome,
            };
            back_page.set(previous);
            back_stack.set_visible_child_name(previous.name());
            back_title.set_subtitle(previous.title());
            update_footer(
                previous,
                back_selected.borrow().is_some(),
                back_understood.is_active(),
                back_complete.get(),
                &back_button,
                &back_primary,
            );
            match previous {
                Page::Welcome => {
                    back_primary.grab_focus();
                }
                Page::Disk => {
                    if let Some(list) = back_disk_list.borrow().as_ref() {
                        list.grab_focus();
                    }
                }
                Page::Confirm => {
                    back_understood.grab_focus();
                }
            }
        });

        let primary_page = page.clone();
        let primary_stack = stack.clone();
        let primary_title = window_title.clone();
        let primary_selected = selected.clone();
        let primary_understood = understood.clone();
        let primary_complete = complete.clone();
        let primary_confirm_stack = confirm_stack.clone();
        let primary_spinner = spinner.clone();
        let primary_progress_log = progress_log.clone();
        let primary_finished_log = finished_log.clone();
        let primary_error = error_label.clone();
        let primary_back = back.clone();
        let primary_button = primary.clone();
        let primary_window = window.clone();
        let primary_disk_list = disk_list.clone();
        let primary_bootloader = bootloader.clone();
        primary.connect_clicked(move |_| {
            match primary_page.get() {
                Page::Welcome => {
                    primary_page.set(Page::Disk);
                    primary_stack.set_visible_child_name(Page::Disk.name());
                    primary_title.set_subtitle(Page::Disk.title());
                    update_footer(
                        Page::Disk,
                        primary_selected.borrow().is_some(),
                        primary_understood.is_active(),
                        primary_complete.get(),
                        &primary_back,
                        &primary_button,
                    );
                    if let Some(list) = primary_disk_list.borrow().as_ref() {
                        list.grab_focus();
                    }
                }
                Page::Disk => {
                    if primary_selected.borrow().is_none() {
                        return;
                    }
                    primary_page.set(Page::Confirm);
                    primary_stack.set_visible_child_name(Page::Confirm.name());
                    primary_title.set_subtitle(Page::Confirm.title());
                    update_footer(
                        Page::Confirm,
                        primary_selected.borrow().is_some(),
                        primary_understood.is_active(),
                        primary_complete.get(),
                        &primary_back,
                        &primary_button,
                    );
                    primary_understood.grab_focus();
                }
                Page::Confirm => {
                    if primary_complete.get() {
                        primary_window.close();
                        return;
                    }
                    let Some(disk) = primary_selected.borrow().clone() else {
                        return;
                    };
                    if !primary_understood.is_active() {
                        return;
                    }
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
                    let result_understood = primary_understood.clone();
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
                            result_understood.is_active(),
                            result_complete.get(),
                            &result_back,
                            &result_button,
                        );
                        glib::ControlFlow::Break
                    });
                }
            }
        });

        let initial = std::env::var("BULBA_INSTALLER_PAGE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0)
            .min(2);
        let initial_page = [Page::Welcome, Page::Disk, Page::Confirm][initial];
        page.set(initial_page);
        stack.set_visible_child_name(initial_page.name());
        window_title.set_subtitle(initial_page.title());
        update_footer(
            initial_page,
            selected.borrow().is_some(),
            understood.is_active(),
            complete.get(),
            &back,
            &primary,
        );

        window.present();
        match initial_page {
            Page::Welcome => {
                primary.grab_focus();
            }
            Page::Disk => {
                if let Some(list) = disk_list.borrow().as_ref() {
                    list.grab_focus();
                }
            }
            Page::Confirm => {
                understood.grab_focus();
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
    fn install_requires_a_disk_and_acknowledgement() {
        assert_eq!(
            primary_action(Page::Confirm, true, false, false),
            ("Install", false)
        );
        assert_eq!(
            primary_action(Page::Confirm, false, true, false),
            ("Install", false)
        );
        assert_eq!(
            primary_action(Page::Confirm, true, true, false),
            ("Install", true)
        );
        assert_eq!(
            primary_action(Page::Disk, false, false, false),
            ("Continue", false)
        );
        assert_eq!(
            primary_action(Page::Welcome, false, false, false),
            ("Continue", true)
        );
        assert_eq!(
            primary_action(Page::Confirm, true, true, true),
            ("Close", true)
        );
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
}
