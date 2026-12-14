use std::{
    cell::{RefCell, RefMut},
    sync::OnceLock,
};

use smithay::{
    backend::renderer::{
        Renderer,
        element::{
            AsRenderElements, Kind,
            solid::{SolidColorBuffer, SolidColorRenderElement},
        },
    },
    desktop::WindowSurface,
    input::Seat,
    utils::{Logical, Physical, Point, Rectangle, Scale, Serial, Size},
};

use crate::{AnvilState, state::Backend};

use super::WindowElement;

/// Height of the SSD header bar in logical pixels.
pub const HEADER_BAR_HEIGHT: i32 = 32;
/// Radius of the header bar's rounded top corners.
pub const HEADER_BAR_RADIUS: i32 = 10;
/// Thickness of the focus ring drawn around a window.
pub const FOCUS_RING_WIDTH: i32 = 2;
/// Canonical header buttons: 24 px square, 4 px margin, 4 px gap.
pub const BUTTON_SIZE: i32 = 24;
pub const BUTTON_MARGIN: i32 = 4;
pub const BUTTON_GAP: i32 = 4;
const BUTTON_DOT: i32 = 8;

/// BulbaOS accents used when no palette file provides a valid one. The
/// shell (`fallback_palette` in de/bulba-shell/src/main.rs) uses the same
/// pair: dark orange, and a lighter orange for a light theme.
pub const FALLBACK_ACCENT: &str = "ffa62b";
pub const FALLBACK_ACCENT_LIGHT: &str = "ff8a00";

const HEADER_BG: [f32; 4] = [0.14, 0.14, 0.16, 1.0];
const MAXIMIZE_COLOR: [f32; 4] = [0.98, 0.72, 0.25, 1.0];
const CLOSE_COLOR: [f32; 4] = [0.94, 0.32, 0.27, 1.0];
const DOT_HOVER: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
/// Unfocused windows keep the hue but lose the glow.
const SUBDUED: f32 = 0.35;

/// Rows used by the rounded top corners.
const CORNER_ROWS: usize = HEADER_BAR_RADIUS as usize;

/// Six hex digits, no leading `#`, as used by the bulba palette files.
pub fn valid_hex6(value: &str) -> bool {
    value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Whether a theme mode selects the `[light]` palette section: only an
/// explicit `light` does; auto, dark and a missing mode read `[dark]`.
pub fn palette_is_light(mode: &str) -> bool {
    mode.trim() == "light"
}

/// Whether the theme is light, by the same rule the shell uses
/// (`theme_is_light` in de/bulba-shell/src/main.rs): an explicit
/// `BULBA_THEME` (or `~/.config/bulba/theme`) value of `light`/`dark` decides,
/// then `/etc/bulba/theme`, then the local hour (07:00-19:00 is light).
///
/// Duplicated because the compositor and the shell are separate crates; the
/// inputs are parameters so the rule is testable without touching the filesystem.
pub fn theme_is_light(
    env: Option<&str>,
    user_theme: Option<&str>,
    etc_theme: Option<&str>,
    hour: u32,
) -> bool {
    if let Some(value) = env.or(user_theme) {
        if palette_is_light(value) {
            return true;
        }
        if value.trim() == "dark" {
            return false;
        }
    }
    if let Some(value) = etc_theme {
        return palette_is_light(value);
    }
    (7..19).contains(&hour)
}

/// `accent` from one `[section]` of a bulba palette file, 6-hex validated.
pub fn palette_accent(text: &str, section: &str) -> Option<String> {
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

/// `rrggbb` (a leading `#` is tolerated) to normalised RGBA. Invalid input
/// is the BulbaOS orange, so callers never handle a missing accent.
pub fn accent_rgba(hex: &str) -> [f32; 4] {
    let hex = hex.trim().trim_start_matches('#');
    let hex = if valid_hex6(hex) {
        hex
    } else {
        FALLBACK_ACCENT
    };
    let channel = |start: usize| {
        u8::from_str_radix(&hex[start..start + 2], 16).expect("validated hex") as f32 / 255.0
    };
    [channel(0), channel(2), channel(4), 1.0]
}

/// Dim an accent for unfocused windows.
pub fn subdued(color: [f32; 4]) -> [f32; 4] {
    [
        color[0] * SUBDUED,
        color[1] * SUBDUED,
        color[2] * SUBDUED,
        color[3],
    ]
}

/// Local hour 0-23, like the shell's `glib::DateTime::now_local` fallback.
/// `date` is the only local-time source available without a new dependency;
/// a failure reads as hour 0 (dark), same as the shell's parse fallback.
fn local_hour() -> u32 {
    std::process::Command::new("date")
        .arg("+%H")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0)
}

/// Accent from `~/.config/bulba/palette`, then `/etc/bulba/palette`, in the
/// section chosen by the same theme rule as the shell ([`theme_is_light`]).
///
/// Loaded once: palette changes are picked up on the next compositor start,
/// same as the shell's startup palette load.
pub fn load_accent() -> [f32; 4] {
    static ACCENT: OnceLock<[f32; 4]> = OnceLock::new();
    *ACCENT.get_or_init(|| {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/root".into());
        let env_theme = std::env::var("BULBA_THEME").ok();
        let user_theme = std::fs::read_to_string(format!("{home}/.config/bulba/theme")).ok();
        let etc_theme = std::fs::read_to_string("/etc/bulba/theme").ok();
        let light = theme_is_light(
            env_theme.as_deref(),
            user_theme.as_deref(),
            etc_theme.as_deref(),
            local_hour(),
        );
        let section = if light { "light" } else { "dark" };
        for path in [
            format!("{home}/.config/bulba/palette"),
            "/etc/bulba/palette".into(),
        ] {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Some(accent) = palette_accent(&text, section) {
                    return accent_rgba(&accent);
                }
            }
        }
        accent_rgba(if light {
            FALLBACK_ACCENT_LIGHT
        } else {
            FALLBACK_ACCENT
        })
    })
}

/// Clamp a corner radius to the shape it rounds: never more than half the
/// width or the full height. Negative radii become square corners.
pub fn clamp_radius(width: i32, height: i32, radius: i32) -> i32 {
    radius.max(0).min(width.max(0) / 2).min(height.max(0))
}

/// Horizontal inset of `row` (0-based from the top) in a quarter-circle
/// corner of `radius`.
pub fn corner_inset(radius: i32, row: i32) -> i32 {
    if radius <= 0 || row < 0 || row >= radius {
        return 0;
    }
    let dy = f64::from(radius - row) - 0.5;
    let dx = (f64::from(radius) * f64::from(radius) - dy * dy)
        .max(0.0)
        .sqrt();
    (f64::from(radius) - dx).ceil() as i32
}

/// Header buttons, right to left: close is the rightmost one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderButton {
    Close,
    Maximize,
}

impl HeaderButton {
    const ALL: [HeaderButton; 2] = [HeaderButton::Close, HeaderButton::Maximize];

    fn index(self) -> i32 {
        match self {
            HeaderButton::Close => 0,
            HeaderButton::Maximize => 1,
        }
    }
}

/// Button rectangle in header-local coordinates, or `None` when the header
/// is too narrow to hold it. This is the raw geometry: drawing and
/// hit-testing both go through [`visible_button_rect`] so the painted rect
/// and the clickable rect cannot drift apart.
pub fn button_rect(width: i32, button: HeaderButton) -> Option<Rectangle<i32, Logical>> {
    if width <= 0 {
        return None;
    }
    let x = width - BUTTON_MARGIN - BUTTON_SIZE - button.index() * (BUTTON_SIZE + BUTTON_GAP);
    if x < 0 {
        return None;
    }
    let y = (HEADER_BAR_HEIGHT - BUTTON_SIZE) / 2;
    Some(Rectangle::new(
        (x, y).into(),
        (BUTTON_SIZE, BUTTON_SIZE).into(),
    ))
}

fn button_dot(rect: Rectangle<i32, Logical>) -> Rectangle<i32, Logical> {
    Rectangle::new(
        rect.loc
            + Point::from((
                (rect.size.w - BUTTON_DOT) / 2,
                (rect.size.h - BUTTON_DOT) / 2,
            )),
        (BUTTON_DOT, BUTTON_DOT).into(),
    )
}

/// The button rect the rounded header actually shows: [`button_rect`] when
/// every row of it lies inside the header shape, `None` otherwise. A button
/// that would be clipped by a rounded corner is not drawn, so no painted
/// pixel is ever unhittable.
pub fn visible_button_rect(width: i32, button: HeaderButton) -> Option<Rectangle<i32, Logical>> {
    let rect = button_rect(width, button)?;
    let right = f64::from(rect.loc.x + rect.size.w - 1);
    let contained = (rect.loc.y..rect.loc.y + rect.size.h).all(|row| {
        let y = f64::from(row);
        header_contains(width, Point::from((f64::from(rect.loc.x), y)))
            && header_contains(width, Point::from((right, y)))
    });
    contained.then_some(rect)
}

/// Whether a header-local point is inside the rounded top shape.
pub fn header_contains(width: i32, location: Point<f64, Logical>) -> bool {
    if width <= 0
        || location.y < 0.0
        || location.y >= f64::from(HEADER_BAR_HEIGHT)
        || location.x < 0.0
    {
        return false;
    }
    let radius = clamp_radius(width, HEADER_BAR_HEIGHT, HEADER_BAR_RADIUS);
    let inset = f64::from(corner_inset(radius, location.y.floor() as i32));
    location.x >= inset && location.x < f64::from(width) - inset
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderHit {
    Drag,
    Button(HeaderButton),
}

/// What a header-local point hits: a button, the drag area, or nothing
/// (outside the rounded header). Buttons win over dragging.
pub fn header_hit(width: i32, location: Point<f64, Logical>) -> Option<HeaderHit> {
    if !header_contains(width, location) {
        return None;
    }
    let point = Point::<i32, Logical>::from((location.x.floor() as i32, location.y.floor() as i32));
    for button in HeaderButton::ALL {
        if visible_button_rect(width, button).is_some_and(|rect| rect.contains(point)) {
            return Some(HeaderHit::Button(button));
        }
    }
    Some(HeaderHit::Drag)
}

/// Chrome rectangles a focus change repaints.
///
/// The ring sits inside the window bounds: four edges for a CSD window,
/// three for an SSD one because the rounded header draws its own top edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusRing {
    pub top: Option<Rectangle<i32, Logical>>,
    pub left: Rectangle<i32, Logical>,
    pub right: Rectangle<i32, Logical>,
    pub bottom: Rectangle<i32, Logical>,
}

impl Default for FocusRing {
    fn default() -> Self {
        Self {
            top: None,
            left: Rectangle::from_size((0, 0).into()),
            right: Rectangle::from_size((0, 0).into()),
            bottom: Rectangle::from_size((0, 0).into()),
        }
    }
}

pub fn focus_ring(size: Size<i32, Logical>, ssd: bool) -> FocusRing {
    let width = size.w.max(0);
    let height = size.h.max(0);
    // Never thicker than the window itself: a 1x1 window gets a 1px ring.
    let thickness = FOCUS_RING_WIDTH.min(width).min(height);
    let top_offset = if ssd {
        // The header radius cannot push the side edges past the window.
        clamp_radius(width, HEADER_BAR_HEIGHT, HEADER_BAR_RADIUS).min(height)
    } else {
        0
    };
    let side_height = (height - top_offset).max(0);
    FocusRing {
        top: (top_offset == 0).then(|| Rectangle::new((0, 0).into(), (width, thickness).into())),
        left: Rectangle::new((0, top_offset).into(), (thickness, side_height).into()),
        right: Rectangle::new(
            ((width - thickness).max(0), top_offset).into(),
            (thickness, side_height).into(),
        ),
        bottom: Rectangle::new(
            (0, (height - thickness).max(0)).into(),
            (width, thickness).into(),
        ),
    }
}

/// Shorten `title` to fit `max_width` pixels at `char_width` pixels per
/// character, marking the cut with an ellipsis. Char-boundary safe.
///
/// Layout helper for the header title; the SSD has no text renderer yet, so
/// nothing paints it today.
#[allow(dead_code)]
pub fn ellipsize(title: &str, max_width: i32, char_width: i32) -> String {
    if char_width <= 0 || max_width <= 0 {
        return String::new();
    }
    let max_chars = (max_width / char_width) as usize;
    if title.chars().count() <= max_chars {
        return title.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let mut shortened: String = title.chars().take(max_chars - 1).collect();
    shortened.push('…');
    shortened
}

pub struct WindowState {
    pub is_ssd: bool,
    /// Keyboard/stack activation, mirrored from `SpaceElement::set_activate`.
    pub active: bool,
    pub header_bar: HeaderBar,
    pub border: WindowBorder,
}

/// SSD header.
///
/// Every part is a persistent [`SolidColorBuffer`]: Smithay only reports
/// damage for a buffer whose commit counter changed, so a focus change
/// repaints the border rows and a hover repaints the button rects, never
/// the window contents.
#[derive(Debug, Clone)]
pub struct HeaderBar {
    pub pointer_loc: Option<Point<f64, Logical>>,
    pub width: u32,
    pub close_button_hover: bool,
    pub maximize_button_hover: bool,
    background: SolidColorBuffer,
    corner_border: [SolidColorBuffer; CORNER_ROWS],
    corner_background: [SolidColorBuffer; CORNER_ROWS],
    close_button: SolidColorBuffer,
    close_dot: SolidColorBuffer,
    maximize_button: SolidColorBuffer,
    maximize_dot: SolidColorBuffer,
}

impl Default for HeaderBar {
    fn default() -> Self {
        Self {
            pointer_loc: None,
            width: 0,
            close_button_hover: false,
            maximize_button_hover: false,
            background: SolidColorBuffer::default(),
            corner_border: std::array::from_fn(|_| SolidColorBuffer::default()),
            corner_background: std::array::from_fn(|_| SolidColorBuffer::default()),
            close_button: SolidColorBuffer::default(),
            close_dot: SolidColorBuffer::default(),
            maximize_button: SolidColorBuffer::default(),
            maximize_dot: SolidColorBuffer::default(),
        }
    }
}

fn close_window(window: &WindowElement) {
    match window.0.underlying_surface() {
        WindowSurface::Wayland(w) => w.send_close(),
        #[cfg(feature = "xwayland")]
        WindowSurface::X11(w) => {
            let _ = w.close();
        }
    }
}

fn maximize_window<BackendData: Backend>(
    state: &mut AnvilState<BackendData>,
    window: &WindowElement,
) {
    match window.0.underlying_surface() {
        WindowSurface::Wayland(w) => state.toggle_maximize(w.clone()),
        #[cfg(feature = "xwayland")]
        WindowSurface::X11(w) => {
            let surface = w.clone();
            state
                .handle
                .insert_idle(move |data| data.maximize_request_x11(&surface));
        }
    }
}

fn move_window<BackendData: Backend>(
    seat: &Seat<AnvilState<BackendData>>,
    state: &mut AnvilState<BackendData>,
    window: &WindowElement,
    serial: Serial,
) {
    match window.0.underlying_surface() {
        WindowSurface::Wayland(w) => {
            let seat = seat.clone();
            let toplevel = w.clone();
            state
                .handle
                .insert_idle(move |data| data.move_request_xdg(&toplevel, &seat, serial));
        }
        #[cfg(feature = "xwayland")]
        WindowSurface::X11(w) => {
            let window = w.clone();
            state
                .handle
                .insert_idle(move |data| data.move_request_x11(&window));
        }
    }
}

impl HeaderBar {
    pub fn pointer_enter(&mut self, loc: Point<f64, Logical>) {
        self.pointer_loc = Some(loc);
    }

    pub fn pointer_leave(&mut self) {
        self.pointer_loc = None;
    }

    pub fn clicked<BackendData: Backend>(
        &mut self,
        seat: &Seat<AnvilState<BackendData>>,
        state: &mut AnvilState<BackendData>,
        window: &WindowElement,
        serial: Serial,
    ) {
        let Some(location) = self.pointer_loc else {
            return;
        };
        match header_hit(self.width as i32, location) {
            Some(HeaderHit::Button(HeaderButton::Close)) => close_window(window),
            Some(HeaderHit::Button(HeaderButton::Maximize)) => maximize_window(state, window),
            Some(HeaderHit::Drag) => move_window(seat, state, window, serial),
            None => {}
        }
    }

    pub fn touch_down<BackendData: Backend>(
        &mut self,
        seat: &Seat<AnvilState<BackendData>>,
        state: &mut AnvilState<BackendData>,
        window: &WindowElement,
        serial: Serial,
    ) {
        let Some(location) = self.pointer_loc else {
            return;
        };
        if header_hit(self.width as i32, location) == Some(HeaderHit::Drag) {
            move_window(seat, state, window, serial);
        }
    }

    pub fn touch_up<BackendData: Backend>(
        &mut self,
        _seat: &Seat<AnvilState<BackendData>>,
        state: &mut AnvilState<BackendData>,
        window: &WindowElement,
    ) {
        let Some(location) = self.pointer_loc else {
            return;
        };
        match header_hit(self.width as i32, location) {
            Some(HeaderHit::Button(HeaderButton::Close)) => close_window(window),
            Some(HeaderHit::Button(HeaderButton::Maximize)) => maximize_window(state, window),
            _ => {}
        }
    }

    pub fn redraw(&mut self, width: u32, active: bool) {
        let width = width as i32;
        if width <= 0 {
            self.width = 0;
            return;
        }
        let resized = width != self.width as i32;
        self.width = width as u32;

        let radius = clamp_radius(width, HEADER_BAR_HEIGHT, HEADER_BAR_RADIUS);
        let accent = load_accent();
        let border_color = if active { accent } else { subdued(accent) };

        for (row, (border, background)) in self
            .corner_border
            .iter_mut()
            .zip(self.corner_background.iter_mut())
            .enumerate()
        {
            let row = row as i32;
            if row < radius {
                let inset = corner_inset(radius, row);
                let border_width = (width - inset * 2).max(0);
                let background_width = (border_width - FOCUS_RING_WIDTH * 2).max(0);
                border.update((border_width, 1), border_color);
                background.update((background_width, 1), HEADER_BG);
            } else {
                border.update((0, 0), border_color);
                background.update((0, 0), HEADER_BG);
            }
        }
        self.background
            .update((width, HEADER_BAR_HEIGHT - radius), HEADER_BG);

        let hit = self
            .pointer_loc
            .and_then(|location| header_hit(width, location));
        let close_hover = hit == Some(HeaderHit::Button(HeaderButton::Close));
        let maximize_hover = hit == Some(HeaderHit::Button(HeaderButton::Maximize));

        if resized || close_hover != self.close_button_hover {
            self.close_button.update(
                (BUTTON_SIZE, BUTTON_SIZE),
                if close_hover { CLOSE_COLOR } else { HEADER_BG },
            );
            self.close_dot.update(
                (BUTTON_DOT, BUTTON_DOT),
                if close_hover { DOT_HOVER } else { CLOSE_COLOR },
            );
            self.close_button_hover = close_hover;
        }
        if resized || maximize_hover != self.maximize_button_hover {
            self.maximize_button.update(
                (BUTTON_SIZE, BUTTON_SIZE),
                if maximize_hover {
                    MAXIMIZE_COLOR
                } else {
                    HEADER_BG
                },
            );
            self.maximize_dot.update(
                (BUTTON_DOT, BUTTON_DOT),
                if maximize_hover {
                    DOT_HOVER
                } else {
                    MAXIMIZE_COLOR
                },
            );
            self.maximize_button_hover = maximize_hover;
        }
    }
}

impl<R: Renderer> AsRenderElements<R> for HeaderBar {
    type RenderElement = SolidColorRenderElement;

    fn render_elements<C: From<Self::RenderElement>>(
        &self,
        _renderer: &mut R,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        let width = self.width as i32;
        let radius = clamp_radius(width, HEADER_BAR_HEIGHT, HEADER_BAR_RADIUS);
        let mut elements = Vec::with_capacity(1 + CORNER_ROWS * 2 + 4);

        for row in 0..radius {
            let inset = corner_inset(radius, row);
            let row_location =
                location + Point::from((inset, row)).to_physical_precise_round(scale);
            elements.push(SolidColorRenderElement::from_buffer(
                &self.corner_border[row as usize],
                row_location,
                scale,
                alpha,
                Kind::Unspecified,
            ));
            elements.push(SolidColorRenderElement::from_buffer(
                &self.corner_background[row as usize],
                row_location + Point::from((FOCUS_RING_WIDTH, 0)).to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            ));
        }

        elements.push(SolidColorRenderElement::from_buffer(
            &self.background,
            location + Point::from((0, radius)).to_physical_precise_round(scale),
            scale,
            alpha,
            Kind::Unspecified,
        ));

        for button in [HeaderButton::Maximize, HeaderButton::Close] {
            let Some(rect) = visible_button_rect(width, button) else {
                continue;
            };
            let (fill, dot_buffer) = match button {
                HeaderButton::Close => (&self.close_button, &self.close_dot),
                HeaderButton::Maximize => (&self.maximize_button, &self.maximize_dot),
            };
            let dot = button_dot(rect);
            elements.push(SolidColorRenderElement::from_buffer(
                fill,
                location + rect.loc.to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            ));
            elements.push(SolidColorRenderElement::from_buffer(
                dot_buffer,
                location + dot.loc.to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            ));
        }

        elements.into_iter().map(C::from).collect()
    }
}

/// Window outline: the focus ring around the whole window.
#[derive(Debug, Clone, Default)]
pub struct WindowBorder {
    ring: FocusRing,
    top: SolidColorBuffer,
    bottom: SolidColorBuffer,
    left: SolidColorBuffer,
    right: SolidColorBuffer,
}

impl WindowBorder {
    pub fn redraw(&mut self, size: Size<i32, Logical>, active: bool, ssd: bool) {
        let ring = focus_ring(size, ssd);
        let accent = load_accent();
        let color = if active { accent } else { subdued(accent) };
        match ring.top {
            Some(top) => self.top.update(top.size, color),
            None => self.top.update((0, 0), color),
        }
        self.left.update(ring.left.size, color);
        self.right.update(ring.right.size, color);
        self.bottom.update(ring.bottom.size, color);
        self.ring = ring;
    }

    pub fn render_elements<C: From<SolidColorRenderElement>>(
        &self,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        let ring = self.ring;
        let mut elements = Vec::with_capacity(4);
        if let Some(top) = ring.top {
            elements.push(SolidColorRenderElement::from_buffer(
                &self.top,
                location + top.loc.to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            ));
        }
        for (buffer, rect) in [
            (&self.left, ring.left),
            (&self.right, ring.right),
            (&self.bottom, ring.bottom),
        ] {
            elements.push(SolidColorRenderElement::from_buffer(
                buffer,
                location + rect.loc.to_physical_precise_round(scale),
                scale,
                alpha,
                Kind::Unspecified,
            ));
        }
        elements.into_iter().map(C::from).collect()
    }
}

impl WindowElement {
    pub fn decoration_state(&self) -> RefMut<'_, WindowState> {
        self.user_data().insert_if_missing(|| {
            RefCell::new(WindowState {
                is_ssd: false,
                active: false,
                header_bar: HeaderBar::default(),
                border: WindowBorder::default(),
            })
        });

        self.user_data()
            .get::<RefCell<WindowState>>()
            .unwrap()
            .borrow_mut()
    }

    pub fn set_ssd(&self, ssd: bool) {
        self.decoration_state().is_ssd = ssd;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point<f64, Logical> {
        Point::from((x, y))
    }

    #[test]
    fn palette_accent_reads_the_requested_section() {
        let text = "[dark]\naccent = ffa62b\n[light]\naccent = 336699\n";
        assert_eq!(palette_accent(text, "dark").as_deref(), Some("ffa62b"));
        assert_eq!(palette_accent(text, "light").as_deref(), Some("336699"));
        assert_eq!(palette_accent(text, "auto"), None);
    }

    #[test]
    fn palette_accent_rejects_invalid_hex() {
        for accent in ["#ffa62b", "ffa62", "gggggg", "ffa62b00", ""] {
            let text = format!("[dark]\naccent = {accent}\n");
            assert_eq!(palette_accent(&text, "dark"), None, "{accent:?}");
        }
    }

    #[test]
    fn palette_section_only_treats_explicit_light_as_light() {
        assert!(palette_is_light("light"));
        assert!(palette_is_light(" light\n"));
        assert!(!palette_is_light("dark"));
        assert!(!palette_is_light("auto"));
        assert!(!palette_is_light(""));
    }

    #[test]
    fn accent_rgba_parses_hex_and_falls_back() {
        let orange = accent_rgba("ffa62b");
        assert!((orange[0] - 1.0).abs() < f32::EPSILON);
        assert!((orange[1] - 166.0 / 255.0).abs() < f32::EPSILON);
        assert!((orange[2] - 43.0 / 255.0).abs() < f32::EPSILON);
        assert_eq!(orange[3], 1.0);
        assert_eq!(accent_rgba("#ffa62b"), orange);
        assert_eq!(accent_rgba("not a color"), orange);
    }

    #[test]
    fn subdued_keeps_hue_and_alpha_but_dims() {
        let bright = [1.0, 0.5, 0.25, 1.0];
        let dim = subdued(bright);
        assert!(dim[0] < bright[0] && dim[1] < bright[1] && dim[2] < bright[2]);
        assert_eq!(dim[3], bright[3]);
        assert!((dim[0] / dim[1] - bright[0] / bright[1]).abs() < 1e-6);
    }

    #[test]
    fn radius_is_clamped_to_the_shape() {
        assert_eq!(clamp_radius(100, 32, 10), 10);
        assert_eq!(clamp_radius(16, 32, 10), 8); // half the width
        assert_eq!(clamp_radius(100, 6, 10), 6); // full height
        assert_eq!(clamp_radius(100, 32, -3), 0);
        assert_eq!(clamp_radius(0, 32, 10), 0);
    }

    #[test]
    fn corner_inset_traces_a_quarter_circle() {
        let radius = 10;
        assert_eq!(corner_inset(radius, 0), 7);
        assert_eq!(corner_inset(radius, radius - 1), 1);
        assert_eq!(corner_inset(radius, radius), 0);
        assert_eq!(corner_inset(radius, -1), 0);
        // The inset shrinks monotonically from the corner to the middle.
        for row in 1..radius {
            assert!(corner_inset(radius, row) <= corner_inset(radius, row - 1));
        }
    }

    #[test]
    fn button_rects_are_canonical_and_match_hit_testing() {
        let width = 200;
        let close = button_rect(width, HeaderButton::Close).unwrap();
        let maximize = button_rect(width, HeaderButton::Maximize).unwrap();
        assert_eq!(close.loc, Point::from((172, 4)));
        assert_eq!(close.size, (24, 24).into());
        assert_eq!(maximize.loc, Point::from((144, 4)));
        assert_eq!(maximize.loc.x + maximize.size.w + BUTTON_GAP, close.loc.x);

        assert_eq!(
            header_hit(width, point(180.0, 10.0)),
            Some(HeaderHit::Button(HeaderButton::Close))
        );
        assert_eq!(
            header_hit(width, point(150.0, 10.0)),
            Some(HeaderHit::Button(HeaderButton::Maximize))
        );
        // The gap between the two buttons drags.
        assert_eq!(header_hit(width, point(170.0, 10.0)), Some(HeaderHit::Drag));
        // Buttons are not taken from a header too narrow to hold them.
        assert_eq!(button_rect(20, HeaderButton::Close), None);
        assert_eq!(header_hit(20, point(10.0, 10.0)), Some(HeaderHit::Drag));
    }

    #[test]
    fn header_hit_respects_rounded_corners_and_bounds() {
        let width = 200;
        assert_eq!(header_hit(width, point(2.0, 0.0)), None); // corner cut out
        assert_eq!(header_hit(width, point(10.0, 0.0)), Some(HeaderHit::Drag));
        assert_eq!(header_hit(width, point(2.0, 31.0)), Some(HeaderHit::Drag));
        assert_eq!(header_hit(width, point(50.0, 32.0)), None); // below header
        assert_eq!(header_hit(width, point(-1.0, 10.0)), None); // left of window
        assert_eq!(header_hit(0, point(0.0, 0.0)), None);
    }

    #[test]
    fn focus_ring_stays_on_the_window_edges() {
        let window = Rectangle::<i32, Logical>::from_size((800, 600).into());
        let ring = focus_ring(window.size, false);
        assert_eq!(
            ring.top,
            Some(Rectangle::new((0, 0).into(), (800, 2).into()))
        );
        assert_eq!(ring.left, Rectangle::new((0, 0).into(), (2, 600).into()));
        assert_eq!(ring.right, Rectangle::new((798, 0).into(), (2, 600).into()));
        assert_eq!(
            ring.bottom,
            Rectangle::new((0, 598).into(), (800, 2).into())
        );
        for rect in [ring.left, ring.right, ring.bottom] {
            assert!(window.contains_rect(rect));
        }
    }

    #[test]
    fn ssd_focus_ring_leaves_the_rounded_top_to_the_header() {
        let window = Rectangle::<i32, Logical>::from_size((800, 600).into());
        let ring = focus_ring(window.size, true);
        assert_eq!(ring.top, None);
        assert_eq!(ring.left.loc.y, HEADER_BAR_RADIUS);
        assert_eq!(ring.left.size.h, 600 - HEADER_BAR_RADIUS);
        assert!(window.contains_rect(ring.left));
        assert!(window.contains_rect(ring.right));
        assert!(window.contains_rect(ring.bottom));
    }

    #[test]
    fn theme_rule_matches_the_shell() {
        // An explicit env or user theme decides.
        assert!(theme_is_light(Some("light"), Some("dark"), Some("dark"), 0));
        assert!(!theme_is_light(
            Some("dark"),
            Some("light"),
            Some("light"),
            12
        ));
        assert!(theme_is_light(None, Some("light"), None, 0));
        // An unrecognised env value falls through to /etc, like the shell.
        assert!(!theme_is_light(
            Some("auto"),
            Some("light"),
            Some("dark"),
            12
        ));
        assert!(theme_is_light(Some("auto"), Some("light"), None, 12));
        // Then /etc/bulba/theme decides.
        assert!(theme_is_light(None, None, Some("light\n"), 0));
        assert!(!theme_is_light(None, None, Some("dark"), 12));
        // Nothing configured: local hour, 07:00-19:00 is light.
        assert!(!theme_is_light(None, None, None, 6));
        assert!(theme_is_light(None, None, None, 7));
        assert!(theme_is_light(None, None, None, 18));
        assert!(!theme_is_light(None, None, None, 19));
    }

    #[test]
    fn light_fallback_accent_matches_the_shell() {
        assert_eq!(FALLBACK_ACCENT, "ffa62b");
        assert_eq!(FALLBACK_ACCENT_LIGHT, "ff8a00");
        assert_ne!(
            accent_rgba(FALLBACK_ACCENT),
            accent_rgba(FALLBACK_ACCENT_LIGHT)
        );
    }

    #[test]
    fn narrow_header_buttons_are_either_fully_drawn_and_hittable_or_absent() {
        // width 28 holds the close button geometrically, but the rounded
        // corner clips it, so it must not be painted at all.
        assert!(button_rect(28, HeaderButton::Close).is_some());
        assert_eq!(visible_button_rect(28, HeaderButton::Close), None);
        assert_eq!(header_hit(28, point(10.0, 10.0)), Some(HeaderHit::Drag));
        // A header wide enough for the corner shows the button.
        assert!(visible_button_rect(40, HeaderButton::Close).is_some());

        // Every pixel that hits a button is painted as that button, for
        // every width: no painted-unhittable and no hittable-unpainted sliver.
        for width in 1..=80 {
            for y in 0..HEADER_BAR_HEIGHT {
                for x in 0..width {
                    let location = point(f64::from(x) + 0.5, f64::from(y) + 0.5);
                    let hit = header_hit(width, location);
                    for button in HeaderButton::ALL {
                        let painted = visible_button_rect(width, button)
                            .is_some_and(|rect| rect.contains((x, y)));
                        assert_eq!(
                            hit == Some(HeaderHit::Button(button)),
                            painted,
                            "width {width} at {x},{y} {button:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn focus_ring_never_leaves_tiny_windows() {
        for size in [(1, 1), (2, 1), (3, 3)] {
            let window = Rectangle::<i32, Logical>::from_size(size.into());
            for ssd in [false, true] {
                let ring = focus_ring(window.size, ssd);
                let rects = ring
                    .top
                    .iter()
                    .copied()
                    .chain([ring.left, ring.right, ring.bottom]);
                for rect in rects {
                    assert!(
                        window.contains_rect(rect),
                        "{size:?} ssd={ssd}: {rect:?} outside {window:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn title_is_ellipsized_to_fit() {
        assert_eq!(ellipsize("Terminal", 80, 8), "Terminal");
        assert_eq!(ellipsize("Terminal", 40, 8), "Term…");
        assert_eq!(ellipsize("Terminal", 8, 8), "…");
        assert_eq!(ellipsize("Terminal", 0, 8), "");
        assert_eq!(ellipsize("Журнал", 24, 8), "Жу…");
    }
}
