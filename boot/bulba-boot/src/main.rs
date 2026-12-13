#![no_std]
#![no_main]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;
use core::time::Duration;
use uefi::boot::{self, LoadImageSource};
use uefi::fs::{FileSystem, Path, PathBuf};
use uefi::prelude::*;
use uefi::proto::BootPolicy;
use uefi::proto::console::gop::{BltOp, BltPixel, BltRegion, GraphicsOutput};
use uefi::proto::console::text::{Color, Input, Key, ScanCode};
use uefi::proto::device_path::build;
use uefi::proto::device_path::{DevicePath, DeviceSubType, DeviceType, LoadedImageDevicePath};
use uefi::proto::loaded_image::LoadedImage;
use uefi::{CString16, Error, Status, char16, cstr16};

mod decoder;

#[path = "logic.rs"]
mod logic;

use decoder::{decode_bmp24, fit_rect, scale_pixels};

const LINUX_DIR: &uefi::CStr16 = cstr16!("\\EFI\\Linux");
const POLL_MS: u64 = 10;
const LOGO_BMP: &[u8] = include_bytes!("../../../assets/boot-splash.bmp");

// ponytail: uefi-rs 0.41 emits wcslen under LTO; remove when upstream stops requiring it.
#[unsafe(no_mangle)]
extern "C" fn wcslen(mut value: *const u16) -> usize {
    let mut len = 0;
    // SAFETY: uefi-rs passes the NUL-terminated filename from EFI_FILE_INFO.
    unsafe {
        while value.read_volatile() != 0 {
            len += 1;
            value = value.add(1);
        }
    }
    len
}

#[entry]
fn main() -> Status {
    if let Err(error) = run() {
        let _ =
            uefi::system::with_stdout(|output| writeln!(output, "BulbaOS boot failed: {error}"));
        boot::stall(Duration::from_secs(5));
        return error.status();
    }
    Status::SUCCESS
}

fn run() -> uefi::Result {
    prepare_console();
    let _ = draw_logo();

    let mut fs = FileSystem::new(boot::get_image_file_system(boot::image_handle())?);
    let entries = discover_entries(&mut fs)?;
    if entries.is_empty() {
        return Err(Status::NOT_FOUND.into());
    }

    let mut menu = logic::MenuState::new(entries.len(), logic::MENU_TIMEOUT_MS);
    if let Some(index) = logic::pick_entry(&entries, false) {
        menu.select(index);
    }
    let mut last_error = None;
    loop {
        let message = last_error
            .as_ref()
            .map(|error| format!("Load failed: {error}. Select another entry."));
        let selected = match select_entry(
            &entries,
            &mut menu,
            last_error.is_none(),
            message.as_deref(),
        )? {
            Some(index) => index,
            None => {
                return Err(last_error.unwrap_or_else(|| Error::new(Status::NOT_READY, ())));
            }
        };

        if let Err(error) = boot_entry(&mut fs, &entries[selected]) {
            last_error = Some(error);
            menu.disable_timeout();
            continue;
        }
        return Ok(());
    }
}

fn prepare_console() {
    let _ = uefi::system::with_stdout(|output| {
        let _ = output.reset(false);
        output.clear()?;
        output.set_color(Color::White, Color::Black)?;
        let _ = output.enable_cursor(false);
        uefi::Result::Ok(())
    });
}

fn draw_logo() -> uefi::Result {
    let handle = boot::get_handle_for_protocol::<GraphicsOutput>()?;
    let mut gop = boot::open_protocol_exclusive::<GraphicsOutput>(handle)?;
    // Pin GOP before the first frame (M04): deterministic largest
    // mode <=3840x2160 (`logic::pick_gop_mode`, host-tested). The
    // kernel fbcon inherits this framebuffer mode; the compositor
    // prefers the CRTC current mode, so no stage re-modesets. Only
    // call set_mode when firmware left a different mode (set_mode
    // clears to black, so a same-mode call would just flash).
    let advertised: Vec<_> = gop.modes().collect();
    let resolutions: Vec<(u32, u32)> = advertised
        .iter()
        .map(|mode| {
            let (width, height) = mode.info().resolution();
            (width as u32, height as u32)
        })
        .collect();
    if let Some(index) = logic::pick_gop_mode(&resolutions) {
        let (width, height) = gop.current_mode_info().resolution();
        if (width as u32, height as u32) != resolutions[index] {
            let _ = gop.set_mode(&advertised[index]);
        }
    }
    let (width, height) = gop.current_mode_info().resolution();

    if draw_embedded_logo(&mut gop, width, height).is_err() {
        // Fallback: previous behaviour, black screen plus orange band.
        gop.blt(BltOp::VideoFill {
            color: BltPixel::new(0, 0, 0),
            dest: (0, 0),
            dims: (width, height),
        })?;

        let logo_width = (width / 3).clamp(1, 480);
        let logo_height = (height / 20).clamp(1, 40);
        gop.blt(BltOp::VideoFill {
            color: BltPixel::new(255, 140, 0),
            dest: ((width - logo_width) / 2, 0),
            dims: (logo_width, logo_height),
        })?;
    }
    blt_progress(
        &mut gop,
        width,
        height,
        logic::progress_for_phase(logic::BootPhase::Loading),
    );
    Ok(())
}

fn draw_embedded_logo(gop: &mut GraphicsOutput, width: usize, height: usize) -> uefi::Result {
    let logo = decode_bmp24(LOGO_BMP).ok_or_else(|| Error::new(Status::UNSUPPORTED, ()))?;
    let (dest_x, dest_y, dest_w, dest_h) = fit_rect(logo.width, logo.height, width, height);
    if dest_w == 0 || dest_h == 0 {
        return Err(Status::UNSUPPORTED.into());
    }
    let buffer: Vec<BltPixel> = scale_pixels(&logo, dest_w, dest_h)
        .into_iter()
        .map(|(r, g, b)| BltPixel::new(r, g, b))
        .collect();
    gop.blt(BltOp::VideoFill {
        color: BltPixel::new(0, 0, 0),
        dest: (0, 0),
        dims: (width, height),
    })?;
    gop.blt(BltOp::BufferToVideo {
        buffer: &buffer,
        src: BltRegion::Full,
        dest: (dest_x, dest_y),
        dims: (dest_w, dest_h),
    })
}

const PROGRESS_FILL: BltPixel = BltPixel::new(255, 140, 0);
const PROGRESS_TRACK: BltPixel = BltPixel::new(48, 48, 48);

/// Bar geometry for a mode: centred, in the bottom margin, never wider than
/// the screen. Both the 0 and the 100 frame derive it the same way.
fn progress_rect(width: usize, height: usize) -> (usize, usize, usize, usize) {
    let bar_width = (width / 3).clamp(120, 640).min(width);
    let bar_height = (height / 120).clamp(4, 16);
    let x = (width - bar_width) / 2;
    let y = height.saturating_sub(bar_height + height / 50);
    (x, y, bar_width, bar_height)
}

fn blt_progress(gop: &mut GraphicsOutput, width: usize, height: usize, percent: u8) {
    let (x, y, bar_width, bar_height) = progress_rect(width, height);
    let filled = bar_width * usize::from(percent.min(100)) / 100;
    if filled < bar_width {
        let _ = gop.blt(BltOp::VideoFill {
            color: PROGRESS_TRACK,
            dest: (x + filled, y),
            dims: (bar_width - filled, bar_height),
        });
    }
    if filled > 0 {
        let _ = gop.blt(BltOp::VideoFill {
            color: PROGRESS_FILL,
            dest: (x, y),
            dims: (filled, bar_height),
        });
    }
}

fn draw_progress(percent: u8) -> uefi::Result {
    let handle = boot::get_handle_for_protocol::<GraphicsOutput>()?;
    let mut gop = boot::open_protocol_exclusive::<GraphicsOutput>(handle)?;
    let (width, height) = gop.current_mode_info().resolution();
    blt_progress(&mut gop, width, height, percent);
    Ok(())
}

fn discover_entries(fs: &mut FileSystem) -> uefi::Result<Vec<logic::BootEntry>> {
    let entries = fs.read_dir(LINUX_DIR).map_err(fs_error)?;
    let mut found = Vec::new();
    for entry in entries {
        let info = entry?;
        if !info.is_regular_file() {
            continue;
        }
        if let Some(entry) = logic::BootEntry::from_name(info.file_name().to_u16_slice()) {
            found.push(entry);
        }
    }
    logic::sort_entries(&mut found);
    Ok(found)
}

fn select_entry(
    entries: &[logic::BootEntry],
    menu: &mut logic::MenuState,
    mut timeout: bool,
    message: Option<&str>,
) -> uefi::Result<Option<usize>> {
    let mut last_secs = None;
    if timeout {
        last_secs = Some(menu.remaining_secs(0));
    }
    // Stay silent by default: the logo splash is already on screen and the
    // menu only appears once the user actually presses a key (or on errors).
    let mut visible = message.is_some();
    if visible {
        let _ = render_menu(entries, menu, last_secs, message);
    }

    let handle = match boot::get_handle_for_protocol::<Input>() {
        Ok(handle) => handle,
        Err(_) => {
            return Ok(if timeout {
                boot::stall(Duration::from_millis(logic::MENU_TIMEOUT_MS));
                menu.tick(logic::MENU_TIMEOUT_MS)
            } else {
                None
            });
        }
    };
    let mut input = match boot::open_protocol_exclusive::<Input>(handle) {
        Ok(input) => input,
        Err(_) => {
            return Ok(if timeout {
                boot::stall(Duration::from_millis(logic::MENU_TIMEOUT_MS));
                menu.tick(logic::MENU_TIMEOUT_MS)
            } else {
                None
            });
        }
    };

    let mut hold = logic::RecoveryHold::default();
    let mut tick = 0_u64;
    loop {
        let now_ms = tick.saturating_mul(POLL_MS);
        tick = tick.saturating_add(1);
        let mut selection = None;
        let mut redraw = false;
        loop {
            match input.read_key() {
                Ok(Some(key)) => {
                    timeout = false;
                    redraw = true;
                    selection = handle_key(key, entries, menu, &mut hold, now_ms);
                    if selection.is_some() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    return Ok(if timeout {
                        menu.tick(logic::MENU_TIMEOUT_MS)
                    } else {
                        None
                    });
                }
            }
        }

        if let Some(index) = selection {
            return Ok(Some(index));
        }
        if redraw {
            last_secs = None;
            visible = true;
            let _ = render_menu(entries, menu, last_secs, message);
        }
        if timeout {
            let secs = menu.remaining_secs(now_ms);
            if last_secs != Some(secs) {
                last_secs = Some(secs);
                if visible {
                    let _ = render_menu(entries, menu, last_secs, message);
                }
            }
        }
        if let Some(index) = menu.tick(now_ms) {
            return Ok(Some(index));
        }
        boot::stall(Duration::from_millis(POLL_MS));
    }
}

fn handle_key(
    key: Key,
    entries: &[logic::BootEntry],
    menu: &mut logic::MenuState,
    hold: &mut logic::RecoveryHold,
    now_ms: u64,
) -> Option<usize> {
    let entry_count = entries.len();
    match key {
        Key::Printable(code) if code == char16!('R') || code == char16!('r') => {
            menu.key(logic::MenuKey::Other, entry_count);
            if hold.update(now_ms, true) {
                logic::pick_entry(entries, true)
            } else {
                None
            }
        }
        Key::Printable(code) if code == char16!('\r') || code == char16!('\n') => {
            hold.reset();
            menu.key(logic::MenuKey::Enter, entry_count)
        }
        Key::Special(ScanCode::RECOVERY) => {
            hold.reset();
            menu.key(logic::MenuKey::Other, entry_count);
            logic::pick_entry(entries, true)
        }
        Key::Special(ScanCode::UP) => {
            hold.reset();
            menu.key(logic::MenuKey::Up, entry_count)
        }
        Key::Special(ScanCode::DOWN) => {
            hold.reset();
            menu.key(logic::MenuKey::Down, entry_count)
        }
        Key::Special(ScanCode::HOME) => {
            hold.reset();
            menu.key(logic::MenuKey::Home, entry_count)
        }
        Key::Special(ScanCode::END) => {
            hold.reset();
            menu.key(logic::MenuKey::End, entry_count)
        }
        _ => {
            hold.reset();
            menu.key(logic::MenuKey::Other, entry_count)
        }
    }
}

fn render_menu(
    entries: &[logic::BootEntry],
    menu: &logic::MenuState,
    remaining_secs: Option<u64>,
    message: Option<&str>,
) -> uefi::Result {
    let (columns, rows): (usize, usize) = uefi::system::with_stdout(|output| {
        output
            .current_mode()
            .map(|mode| mode.map_or((80, 25), |mode| (mode.columns(), mode.rows())))
            .unwrap_or((80, 25))
    });
    let columns = columns.max(20);
    let rows = rows.max(8);
    let first_row = 2;
    let footer_row = rows - 2;
    let capacity = footer_row.saturating_sub(first_row).max(1);
    let window_start = menu
        .selected()
        .saturating_sub(capacity - 1)
        .min(entries.len().saturating_sub(capacity));

    uefi::system::with_stdout(|output| {
        output.set_color(Color::DarkGray, Color::Black)?;
        let title = "BulbaOS";
        output.set_cursor_position(columns.saturating_sub(title.len()) / 2, 0)?;
        write!(output, "{title}").map_err(|_| Error::new(Status::DEVICE_ERROR, ()))?;

        for (row, (index, entry)) in entries
            .iter()
            .enumerate()
            .skip(window_start)
            .take(capacity)
            .enumerate()
        {
            let selected = window_start + index == menu.selected();
            output.set_color(
                if selected { Color::Black } else { Color::White },
                if selected {
                    Color::LightGray
                } else {
                    Color::Black
                },
            )?;
            output.set_cursor_position(0, first_row + row)?;
            let label = if entry.recovery {
                "BulbaOS recovery".encode_utf16().collect::<Vec<_>>()
            } else {
                entry.name.clone()
            };
            let mut line = Vec::with_capacity(columns + 1);
            line.push(u16::from(if selected {
                char16!('>')
            } else {
                char16!(' ')
            }));
            line.push(u16::from(char16!(' ')));
            line.extend(label.iter().take(columns.saturating_sub(3)).copied());
            line.resize(columns.saturating_sub(1), u16::from(char16!(' ')));
            line.push(0);
            let line =
                CString16::try_from(line).map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))?;
            output.output_string(&line)?;
        }

        output.set_color(Color::White, Color::Black)?;
        output.set_cursor_position(0, footer_row)?;
        let footer = "↑↓ select · Enter boot · R recovery"
            .chars()
            .take(columns.saturating_sub(1))
            .collect::<String>();
        write!(output, "{footer}").map_err(|_| Error::new(Status::DEVICE_ERROR, ()))?;
        output.set_cursor_position(0, rows - 1)?;
        if let Some(message) = message {
            let message = message
                .chars()
                .take(columns.saturating_sub(1))
                .collect::<String>();
            write!(output, "{message}").map_err(|_| Error::new(Status::DEVICE_ERROR, ()))?;
        } else if let Some(seconds) = remaining_secs {
            write!(output, "Auto-boot in {seconds}s")
                .map_err(|_| Error::new(Status::DEVICE_ERROR, ()))?;
        } else {
            write!(output, "Select an entry").map_err(|_| Error::new(Status::DEVICE_ERROR, ()))?;
        }
        uefi::Result::Ok(())
    })
}

fn boot_entry(fs: &mut FileSystem, entry: &logic::BootEntry) -> uefi::Result {
    let kernel_path = path_from_name(&entry.name)?;
    validate_file(fs, &kernel_path)?;

    let initrd = match logic::initrd_name(&entry.name) {
        Some(name) => optional_initrd(fs, name)?,
        None => None,
    };
    let options = initrd
        .as_ref()
        .map(|path| initrd_options(path))
        .transpose()?;
    let device_path = kernel_device_path(&kernel_path)?;

    let handle = boot::load_image(
        boot::image_handle(),
        LoadImageSource::FromDevicePath {
            device_path: &device_path,
            boot_policy: BootPolicy::ExactMatch,
        },
    )?;

    let result = (|| {
        if let Some(options) = options {
            let mut loaded = boot::open_protocol_exclusive::<LoadedImage>(handle)?;
            let size = u32::try_from(options.num_bytes())
                .map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))?;
            // SAFETY: `options` stays alive until `start_image` returns.
            unsafe { loaded.set_load_options(options.as_ptr().cast(), size) };
        }
        let _ = draw_progress(logic::progress_for_phase(logic::BootPhase::Loaded));
        boot::start_image(handle)
    })();

    if let Err(error) = result {
        let _ = boot::unload_image(handle);
        let _ = draw_progress(logic::progress_for_phase(logic::BootPhase::Loading));
        Err(error)
    } else {
        Ok(())
    }
}

fn optional_initrd(fs: &mut FileSystem, name: Vec<u16>) -> uefi::Result<Option<PathBuf>> {
    let path = path_from_name(&name)?;
    match fs.metadata(&path) {
        Ok(info) if info.is_regular_file() && info.file_size() > 0 => Ok(Some(path)),
        Ok(_) => Err(Error::new(Status::LOAD_ERROR, ())),
        Err(uefi::fs::Error::Io(error)) if error.uefi_error.status() == Status::NOT_FOUND => {
            Ok(None)
        }
        Err(error) => Err(fs_error(error)),
    }
}

fn validate_file(fs: &mut FileSystem, path: &Path) -> uefi::Result {
    let info = fs.metadata(path).map_err(fs_error)?;
    if !info.is_regular_file() {
        return Err(Error::new(Status::INVALID_PARAMETER, ()));
    }
    if info.file_size() == 0 {
        return Err(Error::new(Status::LOAD_ERROR, ()));
    }
    Ok(())
}

fn path_from_name(name: &[u16]) -> uefi::Result<PathBuf> {
    let mut name = name.to_vec();
    name.push(0);
    let name = CString16::try_from(name).map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))?;
    let mut path = PathBuf::from(LINUX_DIR);
    path.push(&*name);
    Ok(path)
}

// ponytail: initrd= replaces a UKI cmdline; use the Linux LoadFile2 protocol for UKI sidecars.
fn initrd_options(path: &Path) -> uefi::Result<CString16> {
    let mut options = "initrd=".encode_utf16().collect::<Vec<_>>();
    options.extend(path.to_cstr16().to_u16_slice().iter().copied());
    options.push(0);
    CString16::try_from(options).map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))
}

fn kernel_device_path(path: &Path) -> uefi::Result<Box<DevicePath>> {
    let full_path =
        match boot::open_protocol_exclusive::<LoadedImageDevicePath>(boot::image_handle()) {
            Ok(path) => path.to_boxed(),
            Err(_) => {
                let loaded = boot::open_protocol_exclusive::<LoadedImage>(boot::image_handle())?;
                let device = loaded
                    .device()
                    .ok_or_else(|| Error::new(Status::UNSUPPORTED, ()))?;
                let path = boot::open_protocol_exclusive::<DevicePath>(device)?;
                path.to_boxed()
            }
        };

    let mut bytes = Vec::new();
    let mut builder = build::DevicePathBuilder::with_vec(&mut bytes);
    for node in full_path.node_iter() {
        if node.full_type() == (DeviceType::MEDIA, DeviceSubType::MEDIA_FILE_PATH) {
            break;
        }
        builder = builder
            .push(&node)
            .map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))?;
    }
    builder = builder
        .push(&build::media::FilePath {
            path_name: path.to_cstr16(),
        })
        .map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))?;
    let path = builder
        .finalize()
        .map_err(|_| Error::new(Status::INVALID_PARAMETER, ()))?;
    Ok(path.to_boxed())
}

fn fs_error(error: uefi::fs::Error) -> Error {
    match error {
        uefi::fs::Error::Io(error) => error.uefi_error,
        uefi::fs::Error::Path(_) | uefi::fs::Error::Utf8Encoding(_) => {
            Error::new(Status::INVALID_PARAMETER, ())
        }
    }
}
