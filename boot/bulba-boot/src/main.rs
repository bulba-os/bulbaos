#![no_std]
#![no_main]

use core::time::Duration;
use uefi::boot::{self, LoadImageSource};
use uefi::fs::{FileSystem, PathBuf};
use uefi::prelude::*;
use uefi::proto::console::gop::{BltOp, BltPixel, GraphicsOutput};
use uefi::proto::console::text::{Input, Key};
use uefi::{Status, char16, cstr16};

#[path = "logic.rs"]
mod logic;

const LINUX_DIR: &uefi::CStr16 = cstr16!("\\EFI\\Linux");
const RECOVERY_PATH: &uefi::CStr16 = cstr16!("\\EFI\\Linux\\bulbaos-recovery.efi");
const POLL_MS: u64 = 10;
const POLL_WINDOW_MS: u64 = 2_000;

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
        uefi::println!("BulbaOS boot failed: {error}");
        boot::stall(Duration::from_secs(5));
        return error.status();
    }
    Status::SUCCESS
}

fn run() -> uefi::Result {
    if let Err(error) = draw_logo() {
        uefi::println!("BulbaOS (GOP unavailable: {error})");
    } else {
        uefi::println!("BulbaOS");
    }

    let mut fs = FileSystem::new(boot::get_image_file_system(boot::image_handle())?);
    let recovery = fs
        .try_exists(RECOVERY_PATH)
        .map_err(|_| uefi::Error::from(Status::DEVICE_ERROR))?
        && recovery_held();
    let path = if recovery {
        PathBuf::from(RECOVERY_PATH)
    } else {
        first_kernel(&mut fs)?
    };

    uefi::println!("Booting {path}");
    let image = fs
        .read(&path)
        .map_err(|_| uefi::Error::from(Status::DEVICE_ERROR))?;
    let handle = boot::load_image(
        boot::image_handle(),
        LoadImageSource::FromBuffer {
            buffer: &image,
            file_path: None,
        },
    )?;
    boot::start_image(handle)
}

fn draw_logo() -> uefi::Result {
    let handle = boot::get_handle_for_protocol::<GraphicsOutput>()?;
    let mut gop = boot::open_protocol_exclusive::<GraphicsOutput>(handle)?;
    let (width, height) = gop.current_mode_info().resolution();

    gop.blt(BltOp::VideoFill {
        color: BltPixel::new(0, 0, 0),
        dest: (0, 0),
        dims: (width, height),
    })?;

    let logo_width = (width / 5).clamp(1, 320);
    let logo_height = (height / 5).clamp(1, 320);
    gop.blt(BltOp::VideoFill {
        color: BltPixel::new(255, 140, 0),
        dest: ((width - logo_width) / 2, (height - logo_height) / 2),
        dims: (logo_width, logo_height),
    })
}

fn first_kernel(fs: &mut FileSystem) -> uefi::Result<PathBuf> {
    let entries = fs
        .read_dir(LINUX_DIR)
        .map_err(|_| uefi::Error::from(Status::DEVICE_ERROR))?;
    for entry in entries {
        let info = entry.map_err(|_| uefi::Error::from(Status::DEVICE_ERROR))?;
        let name = info.file_name().to_u16_slice();
        if !info.is_regular_file() || !logic::is_efi(name) || logic::is_recovery(name) {
            continue;
        }

        let mut path = PathBuf::new();
        path.push(LINUX_DIR);
        path.push(info.file_name());
        return Ok(path);
    }
    Err(Status::NOT_FOUND.into())
}

fn recovery_held() -> bool {
    let Ok(handle) = boot::get_handle_for_protocol::<Input>() else {
        return false;
    };
    let Ok(mut input) = boot::open_protocol_exclusive::<Input>(handle) else {
        return false;
    };

    let mut hold = logic::RecoveryHold::default();
    for tick in 0..POLL_WINDOW_MS / POLL_MS {
        let r_pressed = match input.read_key() {
            Ok(Some(Key::Printable(key))) => key == char16!('R') || key == char16!('r'),
            _ => false,
        };
        // ponytail: Simple Text Input has no key-up state, so repeats approximate a hold; use HID if exact holds matter.
        if hold.update(tick * POLL_MS, r_pressed) {
            return true;
        }
        boot::stall(Duration::from_millis(POLL_MS));
    }
    false
}
