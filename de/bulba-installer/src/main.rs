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
    image.set_pixel_size(96);
    image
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

        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_decoration_layout(Some(":close"));
        }
        let css = gtk::CssProvider::new();
        css.load_from_data(
            "
            window, headerbar, .titlebar { background-color: #141417; background-image: none; color: #f5f5f7; }
            headerbar { border-bottom: 1px solid #2a2a30; }
            headerbar button { background: transparent; background-image: none; }
            .hero { font-size: 32px; font-weight: 800; letter-spacing: -0.6px; }
            .page-title { font-size: 24px; font-weight: 700; letter-spacing: -0.3px; }
            .muted { color: #a1a1aa; }
            .disk-title { font-size: 16px; font-weight: 600; }
            .disk-size { font-size: 13px; color: #a1a1aa; }
            list.boxed-list { background: #1b1b20; border: 1px solid #2c2c33; border-radius: 16px; }
            list.boxed-list row { padding: 14px 16px; border-radius: 12px; }
            list.boxed-list row:selected { background: #29292f; }
            .warning { background: rgba(255, 107, 77, 0.12); color: #ff8a70; border: 1px solid rgba(255, 107, 77, 0.38); border-radius: 12px; padding: 16px; }
            .error { color: #ff8a70; }
            button.suggested-action { background: #ff7a18; color: #180d02; font-weight: 700; border-radius: 9px; padding: 8px 22px; min-width: 120px; }
            button.suggested-action:disabled { background: #38291e; color: #8f7968; }
            checkbutton { font-size: 14px; }
            ",
        );
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let header = adw::HeaderBar::new();
        header.add_css_class("bulba-header");
        let window_title = adw::WindowTitle::new("Install BulbaOS", "Welcome");
        header.set_title_widget(Some(&window_title));
        let bootloader = Rc::new(Cell::new(Bootloader::SystemdBoot));
        let advanced = gtk::Button::from_icon_name("preferences-system-symbolic");
        advanced.set_tooltip_text(Some("Advanced"));
        advanced.add_css_class("flat");
        header.pack_end(&advanced);
        root.append(&header);

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        root.append(&stack);

        let welcome = gtk::Box::new(gtk::Orientation::Vertical, 18);
        welcome.set_halign(gtk::Align::Center);
        welcome.set_valign(gtk::Align::Center);
        welcome.set_margin_start(40);
        welcome.set_margin_end(40);
        let welcome_title = gtk::Label::new(Some("Welcome to BulbaOS"));
        welcome_title.add_css_class("hero");
        let welcome_text = gtk::Label::new(Some(
            "Choose a disk to install BulbaOS, then finish setup on first boot.",
        ));
        welcome_text.add_css_class("muted");
        welcome_text.set_wrap(true);
        welcome_text.set_max_width_chars(48);
        welcome_text.set_justify(gtk::Justification::Center);
        welcome.append(&logo());
        welcome.append(&welcome_title);
        welcome.append(&welcome_text);
        if is_vm() {
            let vm = gtk::Label::new(Some("Virtual machine detected. Try BulbaOS on real hardware, too."));
            vm.add_css_class("muted");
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
        let understood_box = gtk::CheckButton::with_label("I understand");
        let confirm_title = gtk::Label::new(Some("Confirm installation"));
        confirm_title.add_css_class("page-title");
        confirm_title.set_xalign(0.0);
        let confirm_summary = gtk::Label::new(Some("Go back and choose a disk to continue."));
        confirm_summary.add_css_class("muted");
        confirm_summary.set_wrap(true);
        confirm_summary.set_xalign(0.0);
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
                let row = gtk::ListBoxRow::new();
                row.set_activatable(true);
                let content = gtk::Box::new(gtk::Orientation::Horizontal, 14);
                content.set_valign(gtk::Align::Center);
                let icon = gtk::Image::from_icon_name("drive-harddisk-symbolic");
                icon.set_pixel_size(32);
                let labels = gtk::Box::new(gtk::Orientation::Vertical, 4);
                labels.set_hexpand(true);
                let model = gtk::Label::new(Some(&disk.model));
                model.add_css_class("disk-title");
                model.set_xalign(0.0);
                let details = gtk::Label::new(Some(&format!("{}  {}", disk.size, disk.device)));
                details.add_css_class("disk-size");
                details.set_xalign(0.0);
                labels.append(&model);
                labels.append(&details);
                content.append(&icon);
                content.append(&labels);
                row.set_child(Some(&content));
                list.append(&row);
            }
            let selected_row = selected.clone();
            let found_row = found.clone();
            let title_row = confirm_title.clone();
            let summary_row = confirm_summary.clone();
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
                title_row.set_text(&format!("Erase {}?", disk.model));
                summary_row.set_text(&format!(
                    "All data on {} ({}) will be permanently erased.",
                    disk.device, disk.size
                ));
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

        let warning = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        warning.add_css_class("warning");
        warning.set_valign(gtk::Align::Center);
        let warning_icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
        warning_icon.set_pixel_size(24);
        let warning_text = gtk::Label::new(Some(
            "The entire disk will be erased. Back up your files before continuing.",
        ));
        warning_text.set_wrap(true);
        warning_text.set_xalign(0.0);
        warning_text.set_hexpand(true);
        warning.append(&warning_icon);
        warning.append(&warning_text);

        let confirm_form = gtk::Box::new(gtk::Orientation::Vertical, 18);
        confirm_form.set_margin_top(8);
        confirm_form.set_margin_bottom(8);
        confirm_form.append(&confirm_title);
        confirm_form.append(&confirm_summary);
        confirm_form.append(&warning);
        confirm_form.append(&understood_box);
        confirm_form.append(&error_label);
        let confirm_page = adw::PreferencesPage::new();
        let confirm_group = adw::PreferencesGroup::new();
        confirm_group.add(&confirm_form);
        confirm_page.add(&confirm_group);

        let progress = adw::StatusPage::new();
        progress.set_title("Installing BulbaOS");
        progress.set_description(Some(
            "Partitioning the disk, copying the system and installing the boot loader.",
        ));
        progress.set_icon_name(Some("system-software-install-symbolic"));
        let spinner = gtk::Spinner::new();
        spinner.set_size_request(36, 36);
        let progress_log = gtk::Label::new(None);
        progress_log.add_css_class("muted");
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
        finished.set_icon_name(Some("emblem-ok-symbolic"));
        let finished_log = gtk::Label::new(None);
        finished_log.add_css_class("muted");
        finished_log.set_wrap(true);
        finished_log.set_max_width_chars(64);
        finished.set_child(Some(&finished_log));

        let confirm_stack = gtk::Stack::new();
        confirm_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        confirm_stack.add_named(&confirm_page, Some("confirm"));
        confirm_stack.add_named(&progress, Some("progress"));
        confirm_stack.add_named(&finished, Some("finished"));
        confirm_stack.set_visible_child_name("confirm");
        stack.add_titled(&confirm_stack, Some("confirm"), "Confirm");

        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        footer.set_margin_top(12);
        footer.set_margin_bottom(14);
        footer.set_margin_start(20);
        footer.set_margin_end(20);
        footer.set_halign(gtk::Align::End);
        footer.append(&back);
        footer.append(&primary);
        root.append(&footer);
        window.set_content(Some(&root));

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
