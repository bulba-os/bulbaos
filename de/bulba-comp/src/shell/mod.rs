use std::cell::RefCell;

#[cfg(feature = "xwayland")]
use smithay::xwayland::XWaylandClientData;

#[cfg(feature = "udev")]
use smithay::wayland::drm_syncobj::DrmSyncobjCachedState;

use smithay::{
    backend::renderer::utils::on_commit_buffer_handler,
    desktop::{
        LayerSurface, PopupKind, PopupManager, Space, WindowSurfaceType, layer_map_for_output,
        space::SpaceElement,
    },
    input::pointer::{CursorImageStatus, CursorImageSurfaceData},
    output::Output,
    reexports::{
        calloop::Interest,
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            Client, Resource,
            protocol::{wl_buffer::WlBuffer, wl_output, wl_surface::WlSurface},
        },
    },
    utils::{IsAlive, Logical, Point, Rectangle, Size},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            BufferAssignment, CompositorClientState, CompositorHandler, CompositorState,
            SurfaceAttributes, TraversalAction, add_blocker, add_pre_commit_hook, get_parent,
            is_sync_subsurface, with_states, with_surface_tree_upward,
        },
        dmabuf::get_dmabuf,
        shell::{
            wlr_layer::{
                Layer, LayerSurface as WlrLayerSurface, LayerSurfaceData, WlrLayerShellHandler,
                WlrLayerShellState,
            },
            xdg::XdgToplevelSurfaceData,
        },
    },
};

use crate::{
    ClientState,
    state::{AnvilState, Backend},
};

mod element;
mod grabs;
pub(crate) mod ssd;
#[cfg(feature = "xwayland")]
mod x11;
mod xdg;

pub use self::element::*;
pub use self::grabs::*;

#[derive(Default)]
pub struct FullscreenSurface(RefCell<Option<WindowElement>>);

impl FullscreenSurface {
    pub fn set(&self, window: WindowElement) {
        *self.0.borrow_mut() = Some(window);
    }

    pub fn get(&self) -> Option<WindowElement> {
        let mut window = self.0.borrow_mut();
        if window.as_ref().map(|w| !w.alive()).unwrap_or(false) {
            *window = None;
        }
        window.clone()
    }

    pub fn clear(&self) -> Option<WindowElement> {
        self.0.borrow_mut().take()
    }
}

impl<BackendData: Backend> BufferHandler for AnvilState<BackendData> {
    fn buffer_destroyed(&mut self, _buffer: &WlBuffer) {}
}

impl<BackendData: Backend> CompositorHandler for AnvilState<BackendData> {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        #[cfg(feature = "xwayland")]
        if let Some(state) = client.get_data::<XWaylandClientData>() {
            return &state.compositor_state;
        }
        if let Some(state) = client.get_data::<ClientState>() {
            return &state.compositor_state;
        }
        panic!("Unknown client data type")
    }

    fn new_surface(&mut self, surface: &WlSurface) {
        add_pre_commit_hook::<Self, _>(surface, move |state, _dh, surface| {
            #[cfg(feature = "udev")]
            let mut acquire_point = None;
            let maybe_dmabuf = with_states(surface, |surface_data| {
                #[cfg(feature = "udev")]
                acquire_point.clone_from(
                    &surface_data
                        .cached_state
                        .get::<DrmSyncobjCachedState>()
                        .pending()
                        .acquire_point,
                );
                surface_data
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .pending()
                    .buffer
                    .as_ref()
                    .and_then(|assignment| match assignment {
                        BufferAssignment::NewBuffer(buffer) => get_dmabuf(buffer).cloned().ok(),
                        _ => None,
                    })
            });
            if let Some(dmabuf) = maybe_dmabuf {
                #[cfg(feature = "udev")]
                if let Some(acquire_point) = acquire_point
                    && let Ok((blocker, source)) = acquire_point.generate_blocker()
                {
                    let client = surface.client().unwrap();
                    let res = state.handle.insert_source(source, move |_, _, data| {
                        let dh = data.display_handle.clone();
                        data.client_compositor_state(&client)
                            .blocker_cleared(data, &dh);
                        Ok(())
                    });
                    if res.is_ok() {
                        add_blocker(surface, blocker);
                        return;
                    }
                }
                if let Ok((blocker, source)) = dmabuf.generate_blocker(Interest::READ)
                    && let Some(client) = surface.client()
                {
                    let res = state.handle.insert_source(source, move |_, _, data| {
                        let dh = data.display_handle.clone();
                        data.client_compositor_state(&client)
                            .blocker_cleared(data, &dh);
                        Ok(())
                    });
                    if res.is_ok() {
                        add_blocker(surface, blocker);
                    }
                }
            }
        });
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.backend_data.early_import(surface);

        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            if let Some(window) = self.window_for_surface(&root) {
                window.0.on_commit();
                recenter_oobe_window(&mut self.space, &window);

                if &root == surface {
                    let buffer_offset = with_states(surface, |states| {
                        states
                            .cached_state
                            .get::<SurfaceAttributes>()
                            .current()
                            .buffer_delta
                            .take()
                    });

                    if let Some(buffer_offset) = buffer_offset {
                        let current_loc = self.space.element_location(&window).unwrap();
                        self.space
                            .map_element(window, current_loc + buffer_offset, false);
                    }
                }
            }
        }
        self.popups.commit(surface);

        if matches!(&self.cursor_status, CursorImageStatus::Surface(cursor_surface) if cursor_surface == surface)
        {
            with_states(surface, |states| {
                let cursor_image_attributes = states.data_map.get::<CursorImageSurfaceData>();

                if let Some(mut cursor_image_attributes) =
                    cursor_image_attributes.map(|attrs| attrs.lock().unwrap())
                {
                    let buffer_delta = states
                        .cached_state
                        .get::<SurfaceAttributes>()
                        .current()
                        .buffer_delta
                        .take();
                    if let Some(buffer_delta) = buffer_delta {
                        tracing::trace!(hotspot = ?cursor_image_attributes.hotspot, ?buffer_delta, "decrementing cursor hotspot");
                        cursor_image_attributes.hotspot -= buffer_delta;
                    }
                }
            });
        }

        if matches!(&self.dnd_icon, Some(icon) if &icon.surface == surface) {
            let dnd_icon = self.dnd_icon.as_mut().unwrap();
            with_states(&dnd_icon.surface, |states| {
                let buffer_delta = states
                    .cached_state
                    .get::<SurfaceAttributes>()
                    .current()
                    .buffer_delta
                    .take()
                    .unwrap_or_default();
                tracing::trace!(offset = ?dnd_icon.offset, ?buffer_delta, "moving dnd offset");
                dnd_icon.offset += buffer_delta;
            });
        }

        ensure_initial_configure(surface, &self.space, &mut self.popups)
    }
}

impl<BackendData: Backend> WlrLayerShellHandler for AnvilState<BackendData> {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: WlrLayerSurface,
        wl_output: Option<wl_output::WlOutput>,
        _layer: Layer,
        namespace: String,
    ) {
        let output = wl_output
            .as_ref()
            .and_then(Output::from_resource)
            .unwrap_or_else(|| self.space.outputs().next().unwrap().clone());
        let mut map = layer_map_for_output(&output);
        map.map_layer(&LayerSurface::new(surface, namespace))
            .unwrap();
    }

    fn layer_destroyed(&mut self, surface: WlrLayerSurface) {
        if let Some((mut map, layer)) = self.space.outputs().find_map(|o| {
            let map = layer_map_for_output(o);
            let layer = map
                .layers()
                .find(|&layer| layer.layer_surface() == &surface)
                .cloned();
            layer.map(|layer| (map, layer))
        }) {
            map.unmap_layer(&layer);
        }
    }
}

impl<BackendData: Backend> AnvilState<BackendData> {
    pub fn window_for_surface(&self, surface: &WlSurface) -> Option<WindowElement> {
        self.space
            .elements()
            .find(|window| window.wl_surface().map(|s| &*s == surface).unwrap_or(false))
            .cloned()
    }
}

#[derive(Default)]
pub struct SurfaceData {
    pub geometry: Option<Rectangle<i32, Logical>>,
    pub resize_state: ResizeState,
    /// The OOBE window was centred while its geometry was still 0x0, so the
    /// first commit with a real size has to re-centre it.
    pub oobe_recenter: bool,
}

fn ensure_initial_configure(
    surface: &WlSurface,
    space: &Space<WindowElement>,
    popups: &mut PopupManager,
) {
    with_surface_tree_upward(
        surface,
        (),
        |_, _, _| TraversalAction::DoChildren(()),
        |_, states, _| {
            states
                .data_map
                .insert_if_missing(|| RefCell::new(SurfaceData::default()));
        },
        |_, _, _| true,
    );

    if let Some(window) = space
        .elements()
        .find(|window| window.wl_surface().map(|s| &*s == surface).unwrap_or(false))
        .cloned()
    {
        // send the initial configure if relevant
        #[cfg_attr(not(feature = "xwayland"), allow(irrefutable_let_patterns))]
        if let Some(toplevel) = window.0.toplevel() {
            let initial_configure_sent = with_states(surface, |states| {
                states
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .unwrap()
                    .lock()
                    .unwrap()
                    .initial_configure_sent
            });
            if !initial_configure_sent {
                toplevel.send_configure();
            }
        }

        with_states(surface, |states| {
            let mut data = states
                .data_map
                .get::<RefCell<SurfaceData>>()
                .unwrap()
                .borrow_mut();

            // Finish resizing.
            if let ResizeState::WaitingForCommit(_) = data.resize_state {
                data.resize_state = ResizeState::NotResizing;
            }
        });

        return;
    }

    if let Some(popup) = popups.find_popup(surface) {
        let popup = match popup {
            PopupKind::Xdg(ref popup) => popup,
            // Doesn't require configure
            PopupKind::InputMethod(ref _input_popup) => {
                return;
            }
        };

        if !popup.is_initial_configure_sent() {
            // NOTE: This should never fail as the initial configure is always
            // allowed.
            popup.send_configure().expect("initial configure failed");
        }

        return;
    };

    if let Some(output) = space.outputs().find(|o| {
        let map = layer_map_for_output(o);
        map.layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
            .is_some()
    }) {
        let initial_configure_sent = with_states(surface, |states| {
            states
                .data_map
                .get::<LayerSurfaceData>()
                .unwrap()
                .lock()
                .unwrap()
                .initial_configure_sent
        });

        let mut map = layer_map_for_output(output);

        // arrange the layers before sending the initial configure
        // to respect any size the client may have sent
        map.arrange();
        // send the initial configure if relevant
        if !initial_configure_sent {
            let layer = map
                .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                .unwrap();

            layer.layer_surface().send_configure();
        }
    };
}

/// Cascade step between windows placed on the same output.
const CASCADE_STEP: i32 = 32;
/// Cascade slots before wrapping back to the centred origin.
const CASCADE_LEN: usize = 8;
/// Free margin on the sides and the bottom of an output.
const PLACEMENT_MARGIN: i32 = 16;
/// Top margin: the shell bar height is not known here, so keep a safe strip.
const PLACEMENT_TOP_MARGIN: i32 = 48;

/// Deterministic cascade placement: the first window is centred on the
/// output, every following one is offset by [`CASCADE_STEP`] and the
/// sequence wraps after [`CASCADE_LEN`]. The result is clamped so the
/// window stays on the output and below the top bar.
pub(crate) fn place_window(
    output_size: Size<i32, Logical>,
    window_size: Size<i32, Logical>,
    index: usize,
) -> Point<i32, Logical> {
    let step = (index % CASCADE_LEN) as i32 * CASCADE_STEP;
    let x = (output_size.w - window_size.w) / 2 + step;
    let y = (output_size.h - window_size.h) / 2 + step;
    Point::from((
        clamp_axis(x, window_size.w, output_size.w, PLACEMENT_MARGIN),
        clamp_axis(y, window_size.h, output_size.h, PLACEMENT_TOP_MARGIN),
    ))
}

/// Output area available to windows: the output geometry below any shell
/// layer surfaces.
fn output_placement_geometry(
    space: &Space<WindowElement>,
    output: &Output,
) -> Option<Rectangle<i32, Logical>> {
    let geo = space.output_geometry(output)?;
    let map = layer_map_for_output(output);
    let zone = map.non_exclusive_zone();
    Some(Rectangle::new(geo.loc + zone.loc, zone.size))
}

fn set_oobe_recenter(window: &WindowElement) {
    let Some(surface) = window.wl_surface() else {
        return;
    };
    with_states(surface.as_ref(), |states| {
        states
            .data_map
            .insert_if_missing(|| RefCell::new(SurfaceData::default()));
        if let Some(data) = states.data_map.get::<RefCell<SurfaceData>>() {
            data.borrow_mut().oobe_recenter = true;
        }
    });
}

/// The OOBE window is mapped before its first configure, when its geometry is
/// still 0x0, which puts its top-left corner at the output centre. Once the
/// client commits a real size, put it back at the centre of the output.
///
/// Called from the commit handler after the window bbox was refreshed: the
/// post-commit hook in `xdg.rs` runs before the buffer handler, so the window
/// geometry there is still the previous (zero) size.
fn recenter_oobe_window(space: &mut Space<WindowElement>, window: &WindowElement) {
    let Some(surface) = window.wl_surface() else {
        return;
    };
    let pending = with_states(surface.as_ref(), |states| {
        states
            .data_map
            .get::<RefCell<SurfaceData>>()
            .is_some_and(|data| data.borrow().oobe_recenter)
    });
    if !pending || !crate::splash::oobe_mode_active() {
        return;
    }

    let size = window.geometry().size;
    if size.w <= 0 || size.h <= 0 {
        return;
    }

    let output = space
        .outputs_for_element(window)
        .first()
        .cloned()
        .or_else(|| space.outputs().next().cloned());
    let Some(output) = output else {
        return;
    };
    let Some(output_geometry) = output_placement_geometry(space, &output) else {
        return;
    };

    let location = output_geometry.loc + place_window(output_geometry.size, size, 0);
    space.map_element(window.clone(), location, false);
    with_states(surface.as_ref(), |states| {
        if let Some(data) = states.data_map.get::<RefCell<SurfaceData>>() {
            data.borrow_mut().oobe_recenter = false;
        }
    });
    tracing::debug!(
        "oobe recentred to {},{} size {}x{}",
        location.x,
        location.y,
        size.w,
        size.h
    );
}

fn clamp_axis(value: i32, window: i32, output: i32, start_margin: i32) -> i32 {
    // Keep the window on the output; a window bigger than the output is pinned.
    let end = output - window;
    if end <= 0 {
        return 0;
    }
    let lo = start_margin.min(end);
    let hi = (end - PLACEMENT_MARGIN).max(lo);
    value.clamp(lo, hi)
}

fn is_maximized_or_fullscreen(window: &WindowElement) -> bool {
    #[allow(irrefutable_let_patterns)]
    if let Some(toplevel) = window.0.toplevel() {
        return toplevel.with_pending_state(|state| {
            state.states.contains(xdg_toplevel::State::Maximized)
                || state.states.contains(xdg_toplevel::State::Fullscreen)
        });
    }
    #[cfg(feature = "xwayland")]
    if let Some(x11) = window.0.x11_surface() {
        return x11.is_maximized() || x11.is_fullscreen();
    }
    false
}

pub(crate) fn place_new_window(
    space: &mut Space<WindowElement>,
    pointer_location: Point<f64, Logical>,
    window: &WindowElement,
    activate: bool,
) {
    // place the window on the same output as the pointer,
    // or on the first output, or in a [0;800]x[0;800] square
    let output = space
        .output_under(pointer_location)
        .next()
        .or_else(|| space.outputs().next())
        .cloned();
    let output_geometry = output
        .as_ref()
        .and_then(|o| output_placement_geometry(space, o))
        .unwrap_or_else(|| Rectangle::from_size((800, 800).into()));

    // set the initial toplevel bounds
    #[allow(irrefutable_let_patterns)]
    if let Some(toplevel) = window.0.toplevel() {
        toplevel.with_pending_state(|state| {
            state.bounds = Some(output_geometry.size);
        });
    }

    // OOBE mode: the sole window is centred on the wallpaper, not
    // cascaded like a desktop window.
    if crate::splash::oobe_mode_active() {
        let size = window.geometry().size;
        let location = output_geometry.loc + place_window(output_geometry.size, size, 0);
        space.map_element(window.clone(), location, activate);
        if size.w == 0 || size.h == 0 {
            // The client has not configured yet: remember to re-centre once
            // the first commit reveals the real size.
            set_oobe_recenter(window);
        }
        return;
    }

    // Maximized/fullscreen windows are positioned by their request handlers;
    // map them at the output origin and leave the cascade alone.
    if is_maximized_or_fullscreen(window) {
        space.map_element(window.clone(), output_geometry.loc, activate);
        return;
    }

    // Cascade per output: count the windows already placed there.
    let index = space
        .elements()
        .filter(|element| {
            !is_maximized_or_fullscreen(element)
                && space
                    .element_location(element)
                    .is_some_and(|location| output_geometry.contains(location))
        })
        .count();
    let position = place_window(output_geometry.size, window.geometry().size, index);
    space.map_element(window.clone(), output_geometry.loc + position, activate);
}

pub fn fixup_positions(space: &mut Space<WindowElement>, pointer_location: Point<f64, Logical>) {
    // fixup outputs
    let mut offset = Point::<i32, Logical>::from((0, 0));
    for output in space.outputs().cloned().collect::<Vec<_>>().into_iter() {
        let size = space
            .output_geometry(&output)
            .map(|geo| geo.size)
            .unwrap_or_else(|| Size::from((0, 0)));
        space.map_output(&output, offset);
        layer_map_for_output(&output).arrange();
        offset.x += size.w;
    }

    // fixup windows
    let mut orphaned_windows = Vec::new();
    let outputs = space
        .outputs()
        .flat_map(|o| {
            let geo = space.output_geometry(o)?;
            let map = layer_map_for_output(o);
            let zone = map.non_exclusive_zone();
            Some(Rectangle::new(geo.loc + zone.loc, zone.size))
        })
        .collect::<Vec<_>>();
    for window in space.elements() {
        let window_location = match space.element_location(window) {
            Some(loc) => loc,
            None => continue,
        };
        let geo_loc = window.bbox().loc + window_location;

        if !outputs.iter().any(|o_geo| o_geo.contains(geo_loc)) {
            orphaned_windows.push(window.clone());
        }
    }
    for window in orphaned_windows.into_iter() {
        place_new_window(space, pointer_location, &window, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(w: i32, h: i32) -> Size<i32, Logical> {
        Size::from((w, h))
    }

    fn point(x: i32, y: i32) -> Point<i32, Logical> {
        Point::from((x, y))
    }

    #[test]
    fn place_window_cascades_from_the_centre_and_wraps() {
        let output = size(1920, 1080);
        let window = size(800, 600);
        // first window: centred
        assert_eq!(place_window(output, window, 0), point(560, 240));
        // following windows: 32 px cascade step
        assert_eq!(place_window(output, window, 1), point(592, 272));
        assert_eq!(place_window(output, window, 2), point(624, 304));
        // wrap after CASCADE_LEN slots back to the origin
        assert_eq!(place_window(output, window, CASCADE_LEN), point(560, 240));
        assert_eq!(
            place_window(output, window, CASCADE_LEN + 1),
            point(592, 272)
        );
    }

    #[test]
    fn place_window_clamps_on_a_small_output() {
        // The window fits, the margins do not: clamped to the output edges,
        // still below the top bar.
        assert_eq!(
            place_window(size(400, 260), size(380, 200), 0),
            point(16, 48)
        );
    }

    #[test]
    fn place_window_bigger_than_output_is_pinned_to_zero() {
        assert_eq!(place_window(size(300, 200), size(400, 300), 0), point(0, 0));
        assert_eq!(place_window(size(300, 200), size(400, 300), 3), point(0, 0));
    }

    #[test]
    fn place_window_recentres_after_zero_size_configure() {
        let output = size(1280, 800);
        // Mapped before the first configure: 0x0 puts the top-left corner at
        // the output centre.
        assert_eq!(place_window(output, size(0, 0), 0), point(640, 400));
        // The first real configure re-centres the OOBE window.
        assert_eq!(place_window(output, size(638, 398), 0), point(321, 201));
    }

    #[test]
    fn place_window_clamps_oversized_window_with_zero_margins() {
        // Exactly the output size: no margins left, pinned to the origin.
        assert_eq!(
            place_window(size(1280, 800), size(1280, 800), 0),
            point(0, 0)
        );
        // Larger than the output: pinned instead of going negative.
        assert_eq!(
            place_window(size(1280, 800), size(1400, 900), 0),
            point(0, 0)
        );
    }

    #[test]
    fn place_window_is_independent_per_output() {
        // Same window and index, each output centres on its own size.
        assert_eq!(
            place_window(size(1920, 1080), size(400, 300), 1),
            point(792, 422)
        );
        assert_eq!(
            place_window(size(1280, 720), size(400, 300), 1),
            point(472, 242)
        );
    }
}
