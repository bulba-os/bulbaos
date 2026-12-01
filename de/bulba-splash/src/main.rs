//! BulbaOS boot splash: draws the logo and a progress bar straight onto DRM.
//!
//! Plymouth's DRM renderer presents no frames in our image (see
//! docs/BOOT-SPLASH.md), so the splash is our own code on the same KMS path
//! that bulba-comp already uses. Runs as root before the compositor, exits
//! when the session appears or after a hard cap.

use anyhow::{bail, Context, Result};
use drm::buffer::{Buffer, DrmFourcc};
use drm::control::{connector, crtc, ClipRect, Device as ControlDevice, Mode};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::io::{AsFd, BorrowedFd};
use std::path::Path;
use std::time::{Duration, Instant};

const LOGO: &[u8] = include_bytes!("../../../assets/boot-splash.bmp");
const SESSION_SOCKET_DIR: &str = "/run/bulba-session";

struct Card(File);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl ControlDevice for Card {}

struct Logo {
    width: u32,
    height: u32,
    /// RGB triplets, top-down.
    pixels: Vec<(u8, u8, u8)>,
}

fn load_logo() -> Result<Logo> {
    if LOGO.len() < 54 || &LOGO[0..2] != b"BM" {
        bail!("embedded splash is not a BMP");
    }
    let offset = u32::from_le_bytes(LOGO[10..14].try_into()?) as usize;
    let width = i32::from_le_bytes(LOGO[18..22].try_into()?) as u32;
    let height_raw = i32::from_le_bytes(LOGO[22..26].try_into()?);
    let bpp = u16::from_le_bytes(LOGO[28..30].try_into()?);
    if bpp != 24 {
        bail!("unsupported splash bitmap depth {bpp}");
    }
    let top_down = height_raw < 0;
    let height = height_raw.unsigned_abs();
    let stride = (width as usize * 3 + 3) & !3;
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for row in 0..height as usize {
        let src_row = if top_down {
            row
        } else {
            height as usize - 1 - row
        };
        let base = offset + src_row * stride;
        for col in 0..width as usize {
            let p = base + col * 3;
            let b = *LOGO.get(p).context("truncated splash bitmap")?;
            let g = *LOGO.get(p + 1).context("truncated splash bitmap")?;
            let r = *LOGO.get(p + 2).context("truncated splash bitmap")?;
            pixels.push((r, g, b));
        }
    }
    Ok(Logo {
        width,
        height,
        pixels,
    })
}

fn main() -> Result<()> {
    match run() {
        Ok(()) => Ok(()),
        Err(error) => {
            // A splash failure must never block the boot.
            let _ = writeln!(
                std::io::stderr(),
                "bulba-splash: {error:#}"
            );
            std::process::exit(0);
        }
    }
}

fn wait_for_card() -> Result<Card> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match OpenOptions::new().read(true).write(true).open("/dev/dri/card0") {
            Ok(file) => return Ok(Card(file)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("open /dev/dri/card0"),
        }
        if Instant::now() >= deadline {
            bail!("no /dev/dri/card0 after 10s");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn pick_connector(card: &Card) -> Result<(connector::Info, Mode, crtc::Handle)> {
    let resources = card.resource_handles()?;
    for &handle in resources.connectors() {
        let info = card.get_connector(handle, true)?;
        if info.state() != connector::State::Connected || info.modes().is_empty() {
            continue;
        }
        // modes() is ordered with the preferred mode first; the largest mode
        // is often a scaled-up virtual one that the panel never shows.
        let mode = *info.modes().first().expect("modes is not empty");
        let crtc = pick_crtc(card, &resources, &info)?;
        return Ok((info, mode, crtc));
    }
    bail!("no connected DRM connector")
}

fn pick_crtc(
    card: &Card,
    resources: &drm::control::ResourceHandles,
    info: &connector::Info,
) -> Result<crtc::Handle> {
    if let Some(encoder) = info.current_encoder() {
        if let Ok(encoder) = card.get_encoder(encoder) {
            if let Some(crtc) = encoder.crtc() {
                return Ok(crtc);
            }
        }
    }
    for &crtc in resources.crtcs() {
        if card.get_crtc(crtc).is_ok() {
            return Ok(crtc);
        }
    }
    bail!("no usable CRTC")
}

struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

impl Canvas {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u32; width * height],
        }
    }

    fn clear(&mut self) {
        self.pixels.fill(0);
    }

    fn put(&mut self, x: usize, y: usize, color: (u8, u8, u8)) {
        if x >= self.width || y >= self.height {
            return;
        }
        let (r, g, b) = color;
        self.pixels[y * self.width + x] =
            (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    }

    fn blit_scaled(&mut self, logo: &Logo, target_w: usize, target_h: usize, ox: usize, oy: usize) {
        for y in 0..target_h {
            let src_y = y * logo.height as usize / target_h.max(1);
            for x in 0..target_w {
                let src_x = x * logo.width as usize / target_w.max(1);
                let (r, g, b) = logo.pixels[src_y * logo.width as usize + src_x];
                if r == 0 && g == 0 && b == 0 {
                    continue; // keep the background black
                }
                self.put(ox + x, oy + y, (r, g, b));
            }
        }
    }

    fn rounded_bar(&mut self, ox: usize, oy: usize, width: usize, height: usize, filled: usize) {
        let accent = (255, 106, 0);
        // Filled part.
        for y in oy..oy + height {
            for x in ox..ox + filled.min(width) {
                self.put(x, y, accent);
            }
        }
    }
}

fn session_started() -> bool {
    let Ok(entries) = std::fs::read_dir(SESSION_SOCKET_DIR) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        name.to_string_lossy().starts_with("wayland-")
    })
}

fn run() -> Result<()> {
    let _ = Path::new("/dev/dri/card0");
    let card = wait_for_card()?;
    let (connector, mode, crtc) = pick_connector(&card)?;
    let (width, height) = mode.size();
    let (width, height) = (usize::from(width), usize::from(height));

    let mut canvas = Canvas::new(width, height);
    let logo = load_logo()?;

    let logo_w = (width / 2).min(520);
    let logo_h = logo_w * logo.height as usize / logo.width as usize;
    let logo_x = (width - logo_w) / 2;
    let logo_y = (height.saturating_sub(logo_h)) / 2;

    let bar_w = (width / 5).clamp(160, 420);
    let bar_h = (height / 160).clamp(4, 8);
    let bar_x = (width - bar_w) / 2;
    let bar_y = logo_y + logo_h + height / 12;

    let mut buffer = card
        .create_dumb_buffer((width as u32, height as u32), DrmFourcc::Xrgb8888, 32)
        .context("create dumb buffer")?;
    let pitch = buffer.pitch() as usize;
    let framebuffer = card
        .add_framebuffer(&buffer, 24, 32)
        .context("add framebuffer")?;
    card.set_crtc(
        crtc,
        Some(framebuffer),
        (0, 0),
        &[connector.handle()],
        Some(mode),
    )
    .context("set crtc")?;
    let mut mapping = card.map_dumb_buffer(&mut buffer).context("map dumb buffer")?;

    let _ = writeln!(
        std::io::stderr(),
        "bulba-splash: drawing on {}x{} pitch {}",
        width,
        height,
        pitch
    );
    let started = Instant::now();
    let duration = Duration::from_secs(20);
    let mut last_filled = usize::MAX;

    while started.elapsed() < duration {
        let progress = (started.elapsed().as_secs_f32() / 6.0).min(1.0);
        let filled = (bar_w as f32 * progress) as usize;
        if filled != last_filled {
            canvas.clear();
            canvas.blit_scaled(&logo, logo_w, logo_h, logo_x, logo_y);
            canvas.rounded_bar(bar_x, bar_y, bar_w, bar_h, filled);
            let bytes = mapping.as_mut();
            for row in 0..height {
                let start = row * pitch;
                let Some(line) = bytes.get_mut(start..start + width * 4) else {
                    break;
                };
                for (dst, src) in line
                    .chunks_exact_mut(4)
                    .zip(canvas.pixels[row * width..(row + 1) * width].iter())
                {
                    dst.copy_from_slice(&src.to_le_bytes());
                }
            }
            let clip = ClipRect::new(0, 0, width as u16, height as u16);
            let _ = card.dirty_framebuffer(framebuffer, &[clip]);
            if last_filled == usize::MAX {
                // Debug: read the mapped buffer back to tell "memory not written"
                // apart from "scanout not refreshed".
                let probe = mapping.as_ref();
                let nz = probe.iter().filter(|b| **b != 0).count();
                let mid = probe.len() / 2;
                let px = probe.get(mid..mid + 4).unwrap_or(&[0, 0, 0, 0]);
                let _ = std::fs::write(
                    "/dev/kmsg",
                    format!(
                        "bulba-splash: mode={width}x{height} pitch={pitch} mapped={} nz={nz} mid={:02x}{:02x}{:02x}{:02x}\n",
                        probe.len(),
                        px[0],
                        px[1],
                        px[2],
                        px[3]
                    ),
                );
            }
            last_filled = filled;
        }
        if session_started() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Keep the last frame on screen: releasing the CRTC here would flash black
    // until the compositor sets its own mode. The frame buffer is dropped with
    // the process; the compositor replaces the mode on takeover.
    // Deliberately keep the framebuffer alive: dropping it would destroy the
    // DRM FB while the CRTC still scans it, and the screen would go black in
    // the gap before the compositor sets its own mode.
    std::mem::forget(mapping);
    std::mem::forget(framebuffer);
    std::mem::forget(buffer);
    let _ = crtc;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_frame_matches_asset() {
        let logo = load_logo().expect("decode embedded splash");
        assert_eq!((logo.width, logo.height), (1280, 720));
        // Centre pixel of the potato body must be orange-ish, top-left black.
        let mid = (logo.height as usize / 2) * logo.width as usize + logo.width as usize / 2;
        assert_eq!(logo.pixels[0], (0, 0, 0));
        assert!(logo.pixels[mid].0 > 150, "centre {:?}", logo.pixels[mid]);

        let mut canvas = Canvas::new(1280, 800);
        let w = 520;
        let h = w * logo.height as usize / logo.width as usize;
        canvas.blit_scaled(&logo, w, h, (1280 - w) / 2, (800 - h) / 2);
        canvas.rounded_bar(500, 700, 280, 6, 140);

        let mut ppm = format!("P6\n{} {}\n255\n", canvas.width, canvas.height).into_bytes();
        for pixel in &canvas.pixels {
            ppm.push((pixel >> 16) as u8);
            ppm.push((pixel >> 8) as u8);
            ppm.push(*pixel as u8);
        }
        std::fs::write("/tmp/bulba-splash-frame.ppm", ppm).unwrap();
    }
}
