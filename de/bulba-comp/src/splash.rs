//! Early-boot splash rendered by bulba-comp itself (M06).
//!
//! bulba-comp is the single CRTC owner from its first GBM/EGL frame to the
//! desktop: this module only supplies a full-screen memory buffer (embedded
//! logo centred, thin progress bar at the bottom) that the udev render path
//! draws until the first toplevel maps or `splash-done` appears. Progress is
//! real: bulba-session writes stage values to `PROGRESS_PATH`; the renderer
//! clamps them monotonic and forces exactly 100 at the transition. No CRTC
//! release or second process is involved.

use std::path::Path;
use std::time::{Duration, Instant};

use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::element::memory::MemoryRenderBuffer,
    },
    utils::Transform,
};
use tracing::{info, warn};

pub const PROGRESS_PATH: &str = "/run/bulba/splash-progress";
pub const DONE_PATH: &str = "/run/bulba/splash-done";
/// Written by bulba-session before the compositor starts while OOBE is
/// pending. While present the splash stays up as the OOBE wallpaper:
/// first-toplevel mapping and the done file must not end it, because
/// OOBE is a toplevel sitting on this background, not the desktop.
pub const OOBE_MODE_PATH: &str = "/run/bulba/oobe-mode";
/// After this long without a client, log once but keep the splash on screen:
/// a stuck logo beats a black screen (M06).
pub const TIMEOUT: Duration = Duration::from_secs(60);

const LOGO_BMP: &[u8] = include_bytes!("../../../assets/boot-splash.bmp");
const ACCENT: (u8, u8, u8) = (255, 106, 0);
const TRACK: (u8, u8, u8) = (56, 56, 62);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    pub width: u32,
    pub height: u32,
    /// RGB triplets, top-down.
    pub pixels: Vec<(u8, u8, u8)>,
}

/// Decode a 24-bit BMP (the pattern bulba-boot/bulba-splash already use).
pub fn decode_bmp24(bytes: &[u8]) -> Result<Logo, String> {
    if bytes.len() < 54 || &bytes[0..2] != b"BM" {
        return Err("embedded splash is not a BMP".into());
    }
    let u32le = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let offset = u32le(10) as usize;
    let width = i32::from_le_bytes(bytes[18..22].try_into().unwrap());
    let height_raw = i32::from_le_bytes(bytes[22..26].try_into().unwrap());
    let bpp = u16::from_le_bytes(bytes[28..30].try_into().unwrap());
    if bpp != 24 || width <= 0 || height_raw == 0 {
        return Err(format!("unsupported splash bitmap {width}x{height_raw}x{bpp}"));
    }
    let (width, height) = (width as u32, height_raw.unsigned_abs());
    let top_down = height_raw < 0;
    let stride = (width as usize * 3 + 3) & !3;
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for row in 0..height as usize {
        let src_row = if top_down {
            row
        } else {
            height as usize - 1 - row
        };
        let base = offset
            .checked_add(src_row * stride)
            .ok_or("splash bitmap overflow")?;
        for col in 0..width as usize {
            let p = base + col * 3;
            let px = bytes
                .get(p..p + 3)
                .ok_or("truncated splash bitmap")?;
            pixels.push((px[2], px[1], px[0])); // BMP stores BGR
        }
    }
    Ok(Logo {
        width,
        height,
        pixels,
    })
}

pub fn parse_progress(text: &str) -> Option<f32> {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0.0, 100.0))
}

pub fn read_progress() -> Option<f32> {
    parse_progress(&std::fs::read_to_string(PROGRESS_PATH).ok()?)
}

pub fn oobe_mode_active() -> bool {
    if Path::new(OOBE_MODE_PATH).exists() {
        return true;
    }
    // The installed session runs as bulba and cannot create
    // /run/bulba; bulba-session also drops the flag in its runtime
    // dir, which comp inherits through the environment.
    match std::env::var_os("XDG_RUNTIME_DIR") {
        Some(dir) => Path::new(&dir).join("bulba-oobe-mode").exists(),
        None => false,
    }
}

/// Wallpaper frame for OOBE mode: the splash art cropped to its
/// non-black bounding box, scaled cover (centre-cropped overflow) to
/// the whole output, opaque everywhere. Black source margins are not
/// painted, so a mostly-black logo sheet still fills the screen with
/// the art itself instead of a black rectangle.
pub fn render_wallpaper_frame(logo: &Logo, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut px = vec![0u8; w * h * 4];
    if w == 0 || h == 0 || logo.width == 0 || logo.height == 0 {
        return px;
    }
    for p in px.chunks_exact_mut(4) {
        p[3] = 255;
    }
    let (lw, lh) = (logo.width as usize, logo.height as usize);
    let (mut min_x, mut min_y) = (lw, lh);
    let (mut max_x, mut max_y) = (0usize, 0usize);
    let mut any = false;
    for y in 0..lh {
        for x in 0..lw {
            if logo.pixels[y * lw + x] != (0, 0, 0) {
                any = true;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    if !any {
        return px;
    }
    let crop_w = (max_x - min_x + 1) as f64;
    let crop_h = (max_y - min_y + 1) as f64;
    let scale = f64::max(w as f64 / crop_w, h as f64 / crop_h);
    let off_x = (crop_w * scale - w as f64) / 2.0;
    let off_y = (crop_h * scale - h as f64) / 2.0;
    for y in 0..h {
        let src_y = min_y + (((off_y + y as f64) / scale) as usize).min(max_y - min_y);
        for x in 0..w {
            let src_x = min_x + (((off_x + x as f64) / scale) as usize).min(max_x - min_x);
            let (r, g, b) = logo.pixels[src_y * lw + src_x];
            let i = (y * w + x) * 4;
            px[i] = r;
            px[i + 1] = g;
            px[i + 2] = b;
        }
    }
    px
}

/// Render one splash frame as RGBA bytes (Fourcc::Abgr8888 memory order):
/// black background, logo centred, thin bar near the bottom.
pub fn render_frame(logo: &Logo, width: u32, height: u32, progress: f32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut px = vec![0u8; w * h * 4];
    if w == 0 || h == 0 {
        return px;
    }
    // Opaque black everywhere (alpha 255 so the clear colour never shows).
    for p in px.chunks_exact_mut(4) {
        p[3] = 255;
    }
    let mut put = |x: usize, y: usize, (r, g, b): (u8, u8, u8)| {
        if x < w && y < h {
            let i = (y * w + x) * 4;
            px[i] = r;
            px[i + 1] = g;
            px[i + 2] = b;
            px[i + 3] = 255;
        }
    };

    // Logo fitted inside a box of half the output width / half the height,
    // capped at 520 px wide (same cap bulba-splash used).
    let box_w = (w / 2).min(520).max(1);
    let box_h = (h / 2).max(1);
    let logo_w = box_w.min(box_h * logo.width as usize / logo.height.max(1) as usize).max(1);
    let logo_h = (logo_w * logo.height as usize / logo.width.max(1) as usize).max(1);
    let logo_x = (w - logo_w) / 2;
    let logo_y = (h - logo_h) / 2;
    for y in 0..logo_h {
        let src_y = y * logo.height as usize / logo_h;
        for x in 0..logo_w {
            let src_x = x * logo.width as usize / logo_w;
            let c = logo.pixels[src_y * logo.width as usize + src_x];
            if c != (0, 0, 0) {
                put(logo_x + x, logo_y + y, c);
            }
        }
    }

    // Thin progress bar at the bottom: track, then the filled accent part.
    let bar_w = (w / 5).clamp(160, 420).min(w);
    let bar_h = (h / 160).clamp(4, 8).min(h);
    let bar_x = (w - bar_w) / 2;
    let bar_y = h - bar_h - (h / 12).min(h - bar_h);
    let filled = (bar_w as f32 * (progress.clamp(0.0, 100.0) / 100.0)) as usize;
    for y in bar_y..bar_y + bar_h {
        for x in bar_x..bar_x + bar_w {
            put(x, y, if x < bar_x + filled { ACCENT } else { TRACK });
        }
    }
    px
}

pub struct Splash {
    logo: Logo,
    progress: f32,
    done: bool,
    /// M07: a mapped toplevel / done file was seen, but the splash
    /// must stay until a frame containing client elements has been
    /// rendered (`client_frame_presented`). Finishing at map time
    /// would let the next frame be the bare clear colour.
    pending_finish: bool,
    started: Instant,
    timeout_logged: bool,
    wallpaper_logged: bool,
    buffer_key: Option<(u32, u32, i32)>,
    buffer: Option<MemoryRenderBuffer>,
}

impl Splash {
    pub fn new() -> Option<Self> {
        match decode_bmp24(LOGO_BMP) {
            Ok(logo) => Some(Self {
                logo,
                progress: 0.0,
                done: false,
                pending_finish: false,
                started: Instant::now(),
                timeout_logged: false,
                wallpaper_logged: false,
                buffer_key: None,
                buffer: None,
            }),
            Err(err) => {
                warn!("splash disabled, cannot decode embedded logo: {err}");
                None
            }
        }
    }

    pub fn is_active(&self) -> bool {
        !self.done
    }

    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// Monotonic clamp: a missing/garbage/lower reading never regresses.
    pub fn apply_progress(&mut self, reading: Option<f32>) {
        if let Some(p) = reading.filter(|v| v.is_finite()) {
            self.progress = self.progress.max(p.clamp(0.0, 100.0));
        }
    }

    fn finish(&mut self, why: &str) {
        if !self.done {
            self.done = true;
            self.pending_finish = false;
            self.progress = 100.0;
            info!("splash: transition to desktop ({why}), progress=100");
        }
    }

    /// M07: called by the udev render path after a frame containing
    /// client elements was rendered (and queued for presentation).
    /// Only then may a pending finish take effect, so the splash
    /// exits on the first presented desktop frame, never merely
    /// because a toplevel mapped or the done file appeared.
    pub fn client_frame_presented(&mut self) {
        if self.pending_finish && !self.done {
            self.finish("first client frame presented");
        }
    }

    /// Backend hook: the first toplevel was mapped (shell/xdg new_toplevel).
    /// In OOBE mode the mapped toplevel is OOBE itself, which sits ON
    /// the wallpaper: stay active until the session drops the flag.
    pub fn on_toplevel_mapped(&mut self) {
        if oobe_mode_active() {
            self.enter_wallpaper();
            return;
        }
        // M07: mapping precedes the first client frame; defer.
        self.pending_finish = true;
    }

    fn enter_wallpaper(&mut self) {
        if !self.wallpaper_logged {
            self.wallpaper_logged = true;
            info!("splash: oobe-mode flag present, wallpaper behind OOBE");
        }
    }

    /// Poll the progress/done files (called from the render path). Keeps
    /// rendering past TIMEOUT; only logs once there.
    pub fn update(&mut self, first_mapped: bool) {
        self.update_state(
            first_mapped,
            Path::new(DONE_PATH).exists(),
            oobe_mode_active(),
        );
    }

    fn update_state(&mut self, first_mapped: bool, done_file: bool, oobe_mode: bool) {
        if self.done {
            return;
        }
        if oobe_mode {
            self.enter_wallpaper();
            return;
        }
        if first_mapped {
            self.pending_finish = true;
            return;
        }
        if done_file {
            // M07: the done file is written at shell-exec time, still
            // before the first frame; defer like a mapping.
            self.pending_finish = true;
            return;
        }
        self.apply_progress(read_progress());
        if !self.timeout_logged && self.started.elapsed() >= TIMEOUT {
            self.timeout_logged = true;
            warn!(
                "splash: no client mapped after {:?}; keeping splash on screen",
                TIMEOUT
            );
        }
    }

    /// Full-screen frame buffer, rebuilt only when size or the integer
    /// percent changes.
    pub fn frame_buffer(&mut self, width: u32, height: u32) -> Option<MemoryRenderBuffer> {
        if width == 0 || height == 0 {
            return None;
        }
        // Wallpaper mode shares the splash element/buffer path; pct=-1
        // keys it apart from every progress frame so the mode switch
        // rebuilds even at the same output size.
        let wallpaper = oobe_mode_active();
        let pct = if wallpaper {
            -1
        } else {
            self.progress.round() as i32
        };
        if self.buffer_key == Some((width, height, pct)) {
            return self.buffer.clone();
        }
        let pixels = if wallpaper {
            render_wallpaper_frame(&self.logo, width, height)
        } else {
            render_frame(&self.logo, width, height, self.progress)
        };
        let buffer = MemoryRenderBuffer::from_slice(
            &pixels,
            Fourcc::Abgr8888,
            (width as i32, height as i32),
            1,
            Transform::Normal,
            None,
        );
        self.buffer_key = Some((width, height, pct));
        self.buffer = Some(buffer.clone());
        Some(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_embedded_asset() {
        let logo = decode_bmp24(LOGO_BMP).expect("decode embedded splash");
        assert_eq!((logo.width, logo.height), (1280, 660));
        assert_eq!(logo.pixels[0], (0, 0, 0));
        let mid = (logo.height as usize / 2) * logo.width as usize + logo.width as usize / 2;
        assert!(logo.pixels[mid].0 > 150, "centre {:?}", logo.pixels[mid]);
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode_bmp24(b"not a bmp").is_err());
        assert!(decode_bmp24(&LOGO_BMP[..40]).is_err());
    }

    #[test]
    fn progress_parsing_clamps() {
        assert_eq!(parse_progress("50"), Some(50.0));
        assert_eq!(parse_progress(" 30\n"), Some(30.0));
        assert_eq!(parse_progress("150"), Some(100.0));
        assert_eq!(parse_progress("-5"), Some(0.0));
        assert_eq!(parse_progress("abc"), None);
        assert_eq!(parse_progress(""), None);
        assert_eq!(parse_progress("NaN"), None);
    }

    #[test]
    fn progress_is_monotonic_and_finishes_at_100() {
        let mut splash = Splash::new().expect("splash");
        splash.apply_progress(Some(30.0));
        assert_eq!(splash.progress(), 30.0);
        splash.apply_progress(Some(10.0)); // regression ignored
        assert_eq!(splash.progress(), 30.0);
        splash.apply_progress(None); // missing file ignored
        assert_eq!(splash.progress(), 30.0);
        splash.apply_progress(Some(250.0));
        assert_eq!(splash.progress(), 100.0);
        assert!(splash.is_active());
        splash.on_toplevel_mapped();
        // M07: mapped is not presented; splash stays until the
        // render path acknowledges a frame with client elements.
        assert!(splash.is_active());
        splash.client_frame_presented();
        assert!(!splash.is_active());
        assert_eq!(splash.progress(), 100.0);
    }

    #[test]
    fn wallpaper_crops_black_margins_and_covers() {
        // 4x4 sheet: black border, 2x2 art at (1,1)..(2,2).
        let mut pixels = vec![(0, 0, 0); 16];
        pixels[1 * 4 + 1] = (255, 0, 0);
        pixels[1 * 4 + 2] = (0, 255, 0);
        pixels[2 * 4 + 1] = (0, 0, 255);
        pixels[2 * 4 + 2] = (255, 255, 0);
        let logo = Logo {
            width: 4,
            height: 4,
            pixels,
        };
        // Cover a 4x2 output: scale 2, centre crop vertically.
        let px = render_wallpaper_frame(&logo, 4, 2);
        let at = |x: usize, y: usize| {
            let i = (y * 4 + x) * 4;
            (px[i], px[i + 1], px[i + 2], px[i + 3])
        };
        assert_eq!(at(0, 0), (255, 0, 0, 255));
        assert_eq!(at(3, 0), (0, 255, 0, 255));
        assert_eq!(at(0, 1), (0, 0, 255, 255));
        assert_eq!(at(3, 1), (255, 255, 0, 255));
        // All-black sheet stays opaque black, never transparent.
        let dark = Logo {
            width: 2,
            height: 2,
            pixels: vec![(0, 0, 0); 4],
        };
        assert_eq!(
            render_wallpaper_frame(&dark, 2, 2),
            vec![0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255]
        );
    }

    #[test]
    fn oobe_mode_holds_splash_past_first_mapping_and_done_file() {
        let mut splash = Splash::new().expect("splash");
        splash.update_state(true, true, true);
        assert!(splash.is_active(), "OOBE first mapped must not end wallpaper");
        splash.update_state(true, true, false);
        assert!(splash.is_active(), "flag drop + mapped toplevel only pends (M07)");
        splash.client_frame_presented();
        assert!(!splash.is_active(), "first presented client frame finishes");
        assert_eq!(splash.progress(), 100.0);
    }

    #[test]
    fn done_file_alone_does_not_finish_until_client_frame() {
        let mut splash = Splash::new().expect("splash");
        splash.update_state(false, true, false);
        assert!(splash.is_active(), "done file before any client frame must not exit");
        splash.client_frame_presented();
        assert!(!splash.is_active());
    }

    #[test]
    fn client_frame_without_pending_does_not_finish() {
        let mut splash = Splash::new().expect("splash");
        splash.client_frame_presented();
        assert!(splash.is_active());
    }

    #[test]
    fn frame_has_logo_bar_and_opaque_black() {
        let logo = Logo {
            width: 2,
            height: 1,
            pixels: vec![(255, 0, 0), (0, 255, 0)],
        };
        let px = render_frame(&logo, 1280, 800, 50.0);
        let at = |x: usize, y: usize| {
            let i = (y * 1280 + x) * 4;
            (px[i], px[i + 1], px[i + 2], px[i + 3])
        };
        // Corner: opaque black.
        assert_eq!(at(0, 0), (0, 0, 0, 255));
        // Centre: logo area (red half / green half).
        assert_eq!(at(630, 400), (255, 0, 0, 255));
        assert_eq!(at(650, 400), (0, 255, 0, 255));
        // Bar at y=800-5-66=729, x from 512 width 256, half filled.
        assert_eq!(at(513, 729), (255, 106, 0, 255));
        assert_eq!(at(700, 729), (56, 56, 62, 255));
    }
}
