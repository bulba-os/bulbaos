// Allow in this module because of existing usage
#![allow(clippy::uninlined_format_args)]
use std::{
    collections::hash_map::HashMap,
    io,
    ops::Not,
    path::Path,
    sync::{Mutex, Once, atomic::Ordering},
    time::{Duration, Instant},
};

use crate::{
    drawing::*,
    render::*,
    shell::WindowElement,
    state::{
        AnvilState, Backend, VrrState, take_presentation_feedback, update_primary_scanout_output,
        vrr_state,
    },
};
use crate::{
    shell::WindowRenderElement,
    state::{DndIcon, SurfaceDmabufFeedback},
};
#[cfg(feature = "renderer_sync")]
use smithay::backend::drm::compositor::PrimaryPlaneElement;
#[cfg(feature = "egl")]
use smithay::backend::renderer::ImportEgl;
#[cfg(feature = "debug")]
use smithay::backend::renderer::{ImportMem, multigpu::MultiTexture};
use smithay::{
    backend::{
        SwapBuffersError,
        allocator::{
            Fourcc, Modifier,
            dmabuf::Dmabuf,
            format::FormatSet,
            gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
        },
        drm::{
            CreateDrmNodeError, DrmAccessError, DrmDevice, DrmDeviceFd, DrmError, DrmEvent,
            DrmEventMetadata, DrmEventTime, DrmNode, DrmSurface, GbmBufferedSurface, NodeType,
            VrrSupport,
            compositor::{DrmCompositor, FrameFlags},
            exporter::gbm::GbmFramebufferExporter,
            output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements},
        },
        egl::{self, EGLContext, EGLDevice, EGLDisplay, context::ContextPriority},
        input::InputEvent,
        libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{
            DebugFlags, ImportDma, ImportMemWl,
            damage::Error as OutputDamageTrackerError,
            element::{
                AsRenderElements, Kind, RenderElementStates,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
            },
            gles::{Capability, GlesRenderer},
            multigpu::{GpuManager, MultiRenderer, gbm::GbmGlesBackend},
        },
        session::{
            Event as SessionEvent, Session,
            libseat::{self, LibSeatSession},
        },
        udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu},
    },
    desktop::{
        space::{Space, SurfaceTree},
        utils::OutputPresentationFeedback,
    },
    input::{
        keyboard::LedState,
        pointer::{CursorImageAttributes, CursorImageStatus},
    },
    output::{Mode as WlMode, Output, PhysicalProperties, Scale as OutputScale},
    reexports::{
        calloop::{
            EventLoop, LoopHandle, RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        drm::{
            Device as _,
            control::{
                Device, Mode as DrmMode, ModeFlags, ModeTypeFlags, connector, crtc, property,
            },
        },
        input::{DeviceCapability, Libinput},
        rustix::fs::OFlags,
        wayland_protocols::wp::{
            linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1,
            presentation_time::server::wp_presentation_feedback,
        },
        wayland_server::{Display, DisplayHandle, backend::GlobalId, protocol::wl_surface},
    },
    utils::{DeviceFd, IsAlive, Logical, Monotonic, Physical, Point, Scale, Time, Transform},
    wayland::{
        compositor,
        dmabuf::{DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        drm_lease::{
            DrmLease, DrmLeaseBuilder, DrmLeaseHandler, DrmLeaseRequest, DrmLeaseState,
            LeaseRejected,
        },
        drm_syncobj::{DrmSyncobjHandler, DrmSyncobjState, supports_syncobj_eventfd},
        presentation::Refresh,
    },
};
use smithay_drm_extras::{
    display_info,
    drm_scanner::{DrmScanEvent, DrmScanner},
};
use tracing::{debug, error, info, trace, warn};

// we cannot simply pick the first supported format of the intersection of *all* formats, because:
// - we do not want something like Abgr4444, which looses color information, if something better is available
// - some formats might perform terribly
// - we might need some work-arounds, if one supports modifiers, but the other does not
//
// So lets just pick `ARGB2101010` (10-bit) or `ARGB8888` (8-bit) for now, they are widely supported.
const SUPPORTED_FORMATS: &[Fourcc] = &[
    Fourcc::Abgr2101010,
    Fourcc::Argb2101010,
    Fourcc::Abgr8888,
    Fourcc::Argb8888,
];
const SUPPORTED_FORMATS_8BIT_ONLY: &[Fourcc] = &[Fourcc::Abgr8888, Fourcc::Argb8888];

type UdevRenderer<'a> = MultiRenderer<
    'a,
    'a,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
    GbmGlesBackend<GlesRenderer, DrmDeviceFd>,
>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivateOutcome {
    Optimistic,
    AfterReset,
    Failed,
}

fn activate_outcome(optimistic_ok: bool, reset_ok: bool) -> ActivateOutcome {
    if optimistic_ok {
        ActivateOutcome::Optimistic
    } else if reset_ok {
        ActivateOutcome::AfterReset
    } else {
        ActivateOutcome::Failed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContextLostAction {
    SurfaceResetReschedule,
    DeviceResetReschedule,
    ExitClean,
}

fn context_lost_action(previous_attempts: u8) -> ContextLostAction {
    match previous_attempts {
        0 => ContextLostAction::SurfaceResetReschedule,
        1 => ContextLostAction::DeviceResetReschedule,
        _ => ContextLostAction::ExitClean,
    }
}

/// Renderer-acquire failures tolerated before clean exit (prior hard-coded
/// `>= 2`; named + tested here). Owned by `renderer_retry_attempts` only.
const RENDERER_RETRY_MAX_ATTEMPTS: u8 = 2;

fn renderer_retry_exhausted(previous_attempts: u8) -> bool {
    previous_attempts >= RENDERER_RETRY_MAX_ATTEMPTS
}

/// Consecutive `DeviceInactive` renders tolerated on a backend that failed
/// both activate attempts. 3 renders ~= 50ms at 60Hz: long enough for a
/// transient activation lag to settle, short enough that a permanently
/// inactive device exits/excludes instead of polling a black screen.
const DEVICE_INACTIVE_MAX_RENDERS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceInactiveAction {
    Reschedule,
    ExcludeBackend,
    ExitClean,
}

fn device_inactive_action(
    previous_consecutive: u8,
    has_other_active_backend: bool,
    session_paused: bool,
) -> DeviceInactiveAction {
    // Paused = waiting for ActivateSession, which reactivates the device:
    // never count, never give up, regardless of the consecutive count.
    if session_paused {
        return DeviceInactiveAction::Reschedule;
    }
    if previous_consecutive.saturating_add(1) < DEVICE_INACTIVE_MAX_RENDERS {
        DeviceInactiveAction::Reschedule
    } else if has_other_active_backend {
        DeviceInactiveAction::ExcludeBackend
    } else {
        DeviceInactiveAction::ExitClean
    }
}

/// A backend counts as active (able to keep the compositor alive and to
/// suppress clean-exit of a failed sibling) only if it activated
/// successfully in the current session activation OR has committed a
/// frame since the last pause, has at least one CRTC/output with a
/// surface, is not excluded, and has no failed activate still pending
/// recovery. A headless secondary GPU (activate trivially Ok, zero
/// surfaces) therefore never counts as active.
fn backend_is_active(
    activated_ok: bool,
    last_success_frame: bool,
    has_surface: bool,
    excluded: bool,
    activate_failed_pending: bool,
) -> bool {
    (activated_ok || last_success_frame) && has_surface && !excluded && !activate_failed_pending
}

/// Successful frame (frame_finish submit or render_surface Ok) proves both
/// recovery ladders healthy: reset both counters together.
fn reset_attempt_counters(context_lost_attempts: &mut u8, renderer_retry_attempts: &mut u8) {
    *context_lost_attempts = 0;
    *renderer_retry_attempts = 0;
}

#[derive(Debug, PartialEq)]
struct UdevOutputId {
    device_id: DrmNode,
    crtc: crtc::Handle,
}

/// DRM modes and VRR capability for one desktop connector, stashed in
/// the output user data so IPC `display-set` can modeset live.
/// `specs` mirrors `drm_modes` with the interlaced flag read from the
/// DRM flags before the Smithay `WlMode` conversion drops it.
/// `vrr_enabled` is the compositor switch (on by default when the
/// connector supports VRR), `vrr_supported` the connector capability.
#[derive(Debug)]
pub(crate) struct DisplayModes {
    specs: Vec<crate::ipc::ModeSpec>,
    drm_modes: Vec<DrmMode>,
    vrr_supported: bool,
    vrr_enabled: bool,
}

fn spec_from_drm(mode: DrmMode) -> crate::ipc::ModeSpec {
    let wl_mode = WlMode::from(mode);
    crate::ipc::ModeSpec {
        width: wl_mode.size.w,
        height: wl_mode.size.h,
        refresh_mhz: wl_mode.refresh,
        interlaced: mode.flags().contains(ModeFlags::INTERLACE),
    }
}

/// Auto pick (last resort, mirrors `ipc::pick_auto` over indices):
/// native size = first PREFERRED mode's size (`preferred_id`), else
/// largest area; interlaced modes at native are dropped when a
/// progressive mode exists there (only-interlaced still picks the
/// highest interlaced). Max refresh wins; ties break to the
/// preferred mode, then lower pixel clock (`clocks`, kHz from
/// `DrmMode::clock`; missing = unknown, never wins a tie), then
/// earliest advertised.
// ponytail: duplicates `ipc::pick_auto` spec logic here because the
// boot path needs an index plus DRM pixel clocks `ModeSpec` lacks;
// ceiling: spec-level parity only. Upgrade: unify into ipc (move a
// clock-aware core there) and call it from both paths.
fn pick_auto_id(
    specs: &[crate::ipc::ModeSpec],
    preferred_id: usize,
    clocks: &[u32],
) -> Option<usize> {
    if specs.is_empty() {
        return None;
    }
    let native = match specs.get(preferred_id) {
        Some(pref) => (pref.width, pref.height),
        None => specs
            .iter()
            .max_by_key(|m| i64::from(m.width) * i64::from(m.height))
            .map(|m| (m.width, m.height))?,
    };
    let has_progressive = specs
        .iter()
        .any(|m| (m.width, m.height) == native && !m.interlaced);
    let clock = |id: usize| clocks.get(id).copied().unwrap_or(u32::MAX);
    specs
        .iter()
        .enumerate()
        .fold(None::<usize>, |best, (id, spec)| {
            if (spec.width, spec.height) != native || (has_progressive && spec.interlaced) {
                return best;
            }
            let better = match best {
                None => true,
                Some(b) => {
                    let best_spec = &specs[b];
                    spec.refresh_mhz > best_spec.refresh_mhz
                        || (spec.refresh_mhz == best_spec.refresh_mhz
                            && match (id == preferred_id, b == preferred_id) {
                                (true, false) => true,
                                (false, true) => false,
                                _ => clock(id) < clock(b),
                            })
                }
            };
            Some(if better { id } else { best.unwrap() })
        })
}

/// Initial mode pick (M04 one pinned mode per stage), precedence v2:
/// 1. saved display.conf choice (`saved_match`, already resolved
///    through `ipc::find_mode`) >
/// 2. CRTC/fb0 current mode (`current`, from drmModeGetCrtc: the
///    firmware GOP / kernel fbcon handoff mode; caller synthesizes
///    it from fb0 size when the CRTC reports none) >
/// 3. auto (`pick_auto_id`): max-refresh progressive at native size.
/// Current match is exact-spec first, else highest refresh at the
/// current size (progressive first, earliest advertised wins ties).
/// Returns `(mode_id, source)` with source `saved|current|auto`
/// for the `mode-selected` log line.
fn pick_initial_mode(
    specs: &[crate::ipc::ModeSpec],
    saved_match: Option<crate::ipc::ModeSpec>,
    current: Option<crate::ipc::ModeSpec>,
    preferred_id: usize,
    clocks: &[u32],
) -> (usize, &'static str) {
    if let Some(target) = saved_match
        && let Some(id) = specs.iter().position(|spec| spec == &target)
    {
        return (id, "saved");
    }
    if let Some(current) = current {
        if let Some(id) = specs.iter().position(|spec| spec == &current) {
            return (id, "current");
        }
        let mut best: Option<(usize, i32, bool)> = None;
        for (id, spec) in specs.iter().enumerate() {
            if spec.width != current.width || spec.height != current.height {
                continue;
            }
            let better = match best {
                None => true,
                Some((_, best_refresh, best_interlaced)) => {
                    // Progressive beats interlaced outright; then refresh.
                    (!spec.interlaced && best_interlaced)
                        || (spec.interlaced == best_interlaced && spec.refresh_mhz > best_refresh)
                }
            };
            if better {
                best = Some((id, spec.refresh_mhz, spec.interlaced));
            }
        }
        if let Some((id, _, _)) = best {
            return (id, "current");
        }
    }
    // No saved/current evidence: auto at native size. Empty spec
    // list keeps the old dummy index 0 (caller skips missing mode).
    match pick_auto_id(specs, preferred_id, clocks) {
        Some(id) => (id, "auto"),
        None => (0, "auto"),
    }
}

/// Parse an efifb/simplefb `virtual_size` (`1280,800`).
fn parse_virtual_size(text: &str) -> Option<(i32, i32)> {
    let (width, height) = text.trim().split_once(',')?;
    Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
}

/// Current framebuffer size from sysfs (firmware GOP -> kernel fbcon
/// handoff). Fallback for when the CRTC already reports no mode at
/// pick time (measured: unprivileged Smithay device creation
/// disables connectors before `connector_connected`, so
/// `get_crtc` returns `mode_valid=0` in QEMU boots). Returned as a
/// refresh-0 spec: `pick_initial_mode` then takes its size branch
/// (highest progressive refresh at the current size).
fn current_framebuffer_size() -> Option<(i32, i32)> {
    let text = std::fs::read_to_string("/sys/class/graphics/fb0/virtual_size").ok()?;
    parse_virtual_size(&text)
}

/// Default output scale from the EDID physical size and the chosen
/// mode's pixel size. 96 DPI is scale 1.0; panels above 120 DPI are
/// scaled by `dpi / 96`, quantized to quarter steps and clamped to
/// [1.0, 2.0]. Missing EDID dimensions (projectors, virtual outputs)
/// keep 1.0. A saved display.conf scale always wins at the call site.
fn default_output_scale(mode_px: (i32, i32), physical_mm: (u32, u32)) -> f64 {
    let (width_px, height_px) = mode_px;
    let (width_mm, height_mm) = physical_mm;
    if width_px <= 0 || height_px <= 0 || width_mm == 0 || height_mm == 0 {
        return 1.0;
    }
    let diagonal_px = f64::hypot(width_px as f64, height_px as f64);
    let diagonal_in = f64::hypot(width_mm as f64, height_mm as f64) / 25.4;
    let dpi = diagonal_px / diagonal_in;
    if dpi <= 120.0 {
        return 1.0;
    }
    ((dpi / 96.0 * 4.0).round() / 4.0).clamp(1.0, 2.0)
}

/// Highest offered connector BPC at or below 10: deep color without
/// the bandwidth of 12/16 bpc. `None` when nothing usable is offered
/// and the caller keeps the kernel default.
fn pick_bpc(offered: &[u32]) -> Option<u32> {
    offered
        .iter()
        .copied()
        .filter(|bpc| (6..=10).contains(bpc))
        .max()
}

pub struct UdevData {
    pub session: LibSeatSession,
    dh: DisplayHandle,
    dmabuf_state: Option<(DmabufState, DmabufGlobal)>,
    syncobj_state: Option<DrmSyncobjState>,
    primary_gpu: DrmNode,
    gpus: GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    backends: HashMap<DrmNode, BackendData>,
    pointer_images: Vec<(xcursor::parser::Image, MemoryRenderBuffer)>,
    pointer_element: PointerElement,
    #[cfg(feature = "debug")]
    fps_texture: Option<MultiTexture>,
    pointer_image: crate::cursor::Cursor,
    debug_flags: DebugFlags,
    keyboards: Vec<smithay::reexports::input::Device>,
    splash: Option<crate::splash::Splash>,
    /// True between PauseSession and ActivateSession (VT switch / suspend
    /// gap). DeviceInactive renders are uncounted only while paused.
    session_paused: bool,
    /// An activity wake-up render is already queued; coalesces a burst
    /// of commits/input into one render pass.
    wake_scheduled: bool,
}

impl UdevData {
    pub fn set_debug_flags(&mut self, flags: DebugFlags) {
        if self.debug_flags != flags {
            self.debug_flags = flags;

            for backend in self.backends.values_mut() {
                for surface in backend.surfaces.values_mut() {
                    surface.drm_output.set_debug_flags(flags);
                }
            }
        }
    }

    pub fn debug_flags(&self) -> DebugFlags {
        self.debug_flags
    }
}

impl DmabufHandler for AnvilState<UdevData> {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        // Retained invariant: set before the event loop starts (run_udev
        // dmabuf init); Smithay only calls this via the advertised global.
        // The trait mandates &mut DmabufState, so no graceful None exists.
        &mut self.backend_data.dmabuf_state.as_mut().unwrap().0
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        if self
            .backend_data
            .gpus
            .single_renderer(&self.backend_data.primary_gpu)
            .and_then(|mut renderer| renderer.import_dmabuf(&dmabuf, None))
            .is_ok()
        {
            if dmabuf.node().is_none() {
                dmabuf.set_node(self.backend_data.primary_gpu);
            }
            let _ = notifier.successful::<AnvilState<UdevData>>();
        } else {
            notifier.failed();
        }
    }
}

impl Backend for UdevData {
    const HAS_RELATIVE_MOTION: bool = true;
    const HAS_GESTURES: bool = true;

    fn seat_name(&self) -> String {
        self.session.seat()
    }

    fn reset_buffers(&mut self, output: &Output) {
        if let Some(id) = output.user_data().get::<UdevOutputId>()
            && let Some(gpu) = self.backends.get_mut(&id.device_id)
            && let Some(surface) = gpu.surfaces.get_mut(&id.crtc)
        {
            surface.drm_output.reset_buffers();
        }
    }

    fn early_import(&mut self, surface: &wl_surface::WlSurface) {
        if let Err(err) = self.gpus.early_import(self.primary_gpu, surface) {
            warn!("Early buffer import failed: {}", err);
        }
    }

    fn on_toplevel_mapped(&mut self) {
        if let Some(splash) = self.splash.as_mut() {
            splash.on_toplevel_mapped();
        }
    }

    fn update_led_state(&mut self, led_state: LedState) {
        for keyboard in self.keyboards.iter_mut() {
            keyboard.led_update(led_state.into());
        }
    }

    fn on_activity(&mut self, handle: &LoopHandle<'static, AnvilState<UdevData>>) {
        for backend in self.backends.values_mut() {
            for surface in backend.surfaces.values_mut() {
                surface.pending_activity = true;
            }
        }
        if self.wake_scheduled
            || self
                .backends
                .values()
                .all(|backend| backend.surfaces.is_empty())
        {
            return;
        }
        self.wake_scheduled = true;
        let _ = handle.insert_idle(|state| {
            state.backend_data.wake_scheduled = false;
            state.render_all();
        });
    }

    fn display_entries(&self, outputs: &[Output]) -> Vec<crate::ipc::DisplayEntry> {
        outputs
            .iter()
            .map(|output| {
                let modes = output.user_data().get::<DisplayModes>();
                // Full VRR state (on/off/unsupported) for the readout;
                // the wire still carries only the support bool until
                // the ipc.rs follow-up renders the label.
                let vrr = modes.map_or(VrrState::Unsupported, |modes| {
                    vrr_state(modes.vrr_supported, modes.vrr_enabled)
                });
                let vrr_supported = vrr != VrrState::Unsupported;
                match modes {
                    Some(modes) => crate::ipc::entry_from_output_with_modes(
                        output,
                        vrr_supported,
                        &modes.specs,
                    ),
                    None => crate::ipc::entry_from_output(output, vrr_supported),
                }
            })
            .collect()
    }

    fn display_apply(
        &mut self,
        handle: &LoopHandle<'static, AnvilState<UdevData>>,
        output: &Output,
        mode: crate::ipc::ModeSpec,
        scale: Option<OutputScale>,
    ) -> Result<(), String> {
        let wl_mode = mode.to_wl();
        let Some(id) = output.user_data().get::<UdevOutputId>() else {
            output.change_current_state(Some(wl_mode), None, scale, None);
            return Ok(());
        };
        let Some(modes) = output.user_data().get::<DisplayModes>() else {
            output.change_current_state(Some(wl_mode), None, scale, None);
            return Ok(());
        };
        // Exact spec match first (interlaced flag included, so an
        // explicit interlaced set modesets the interlaced DRM mode
        // even when a progressive mode shares the doubled refresh);
        // wl-mode equality is the fallback.
        let drm_mode = modes
            .specs
            .iter()
            .zip(&modes.drm_modes)
            .find(|(spec, _)| **spec == mode)
            .map(|(_, drm_mode)| *drm_mode)
            .or_else(|| {
                modes
                    .drm_modes
                    .iter()
                    .find(|drm_mode| WlMode::from(**drm_mode) == wl_mode)
                    .copied()
            });
        let Some(drm_mode) = drm_mode else {
            return Err(format!(
                "mode {} not a connector mode",
                crate::ipc::format_mode(mode)
            ));
        };
        let (device_id, crtc) = (id.device_id, id.crtc);
        let Some(device) = self.backends.get_mut(&device_id) else {
            return Err("unknown device".into());
        };
        let Some(surface) = device.surfaces.get_mut(&crtc) else {
            return Err("output has no DRM surface".into());
        };
        surface
            .drm_output
            .with_compositor(|compositor| compositor.use_mode(drm_mode))
            .map_err(|err| format!("modeset failed: {err:?}"))?;
        surface.pending_activity = true;
        output.change_current_state(Some(wl_mode), None, scale, None);
        let _ = handle.insert_idle(move |state| {
            state.render_surface(device_id, crtc, state.clock.now());
        });
        Ok(())
    }
}

pub fn run_udev() {
    let mut event_loop = match EventLoop::try_new() {
        Ok(ret) => ret,
        Err(err) => {
            error!("Could not create event loop: {}", err);
            return;
        }
    };
    let display = match Display::new() {
        Ok(ret) => ret,
        Err(err) => {
            error!("Could not create Wayland display: {}", err);
            return;
        }
    };
    let mut display_handle = display.handle();

    /*
     * Initialize session
     */
    let (session, notifier) = match LibSeatSession::new() {
        Ok(ret) => ret,
        Err(err) => {
            error!("Could not initialize a session: {}", err);
            return;
        }
    };

    /*
     * Initialize the compositor
     */
    let primary_gpu = if let Ok(var) = std::env::var("ANVIL_DRM_DEVICE") {
        match DrmNode::from_path(var) {
            Ok(node) => node,
            Err(err) => {
                error!("Invalid ANVIL_DRM_DEVICE path: {}", err);
                return;
            }
        }
    } else if let Some(node) = primary_gpu(session.seat()).ok().flatten().and_then(|x| {
        DrmNode::from_path(x)
            .ok()?
            .node_with_type(NodeType::Render)?
            .ok()
    }) {
        node
    } else {
        let candidates = match all_gpus(session.seat()) {
            Ok(candidates) => candidates,
            Err(err) => {
                error!("Could not enumerate GPUs: {}", err);
                return;
            }
        };
        match candidates
            .into_iter()
            .find_map(|x| DrmNode::from_path(x).ok())
        {
            Some(node) => node,
            None => {
                error!("No GPU found on seat {}", session.seat());
                return;
            }
        }
    };
    info!("Using {} as primary gpu.", primary_gpu);

    let gpus = GpuManager::new(GbmGlesBackend::with_factory(|display| {
        let context = EGLContext::new_with_priority(display, ContextPriority::RealTime)?;
        let mut capabilities = unsafe { GlesRenderer::supported_capabilities(&context)? };
        if std::env::var("ANVIL_GLES_DISABLE_INSTANCING").is_ok() {
            capabilities.retain(|capability| *capability != Capability::Instancing);
        }
        Ok(unsafe { GlesRenderer::with_capabilities(context, capabilities)? })
    }));
    let gpus = match gpus {
        Ok(gpus) => gpus,
        Err(err) => {
            error!("Could not initialize GPU manager: {:?}", err);
            return;
        }
    };

    let data = UdevData {
        dh: display_handle.clone(),
        dmabuf_state: None,
        syncobj_state: None,
        session,
        primary_gpu,
        gpus,
        backends: HashMap::new(),
        pointer_image: crate::cursor::Cursor::load(),
        pointer_images: Vec::new(),
        pointer_element: PointerElement::default(),
        #[cfg(feature = "debug")]
        fps_texture: None,
        debug_flags: DebugFlags::empty(),
        keyboards: Vec::new(),
        splash: crate::splash::Splash::new(),
        session_paused: false,
        wake_scheduled: false,
    };
    let mut state = AnvilState::init(display, event_loop.handle(), data, true);

    /*
     * Initialize the udev backend
     */
    let udev_backend = match UdevBackend::new(&state.seat_name) {
        Ok(ret) => ret,
        Err(err) => {
            error!(error = ?err, "Failed to initialize udev backend");
            return;
        }
    };

    /*
     * Initialize libinput backend
     */
    let mut libinput_context = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
        state.backend_data.session.clone().into(),
    );
    if let Err(err) = libinput_context.udev_assign_seat(&state.seat_name) {
        error!(
            "Failed to assign libinput seat {}: {:?}",
            state.seat_name, err
        );
        return;
    }
    let libinput_backend = LibinputInputBackend::new(libinput_context.clone());

    /*
     * Bind all our objects that get driven by the event loop
     */
    if let Err(err) =
        event_loop
            .handle()
            .insert_source(libinput_backend, move |mut event, _, data| {
                let dh = data.backend_data.dh.clone();
                if let InputEvent::DeviceAdded { device } = &mut event {
                    if device.has_capability(DeviceCapability::Keyboard) {
                        if let Some(led_state) = data
                            .seat
                            .get_keyboard()
                            .map(|keyboard| keyboard.led_state())
                        {
                            device.led_update(led_state.into());
                        }
                        data.backend_data.keyboards.push(device.clone());
                    }
                } else if let InputEvent::DeviceRemoved { ref device } = event
                    && device.has_capability(DeviceCapability::Keyboard)
                {
                    data.backend_data.keyboards.retain(|item| item != device);
                }
                data.process_input_event(&dh, event);
                // Input may change what is on screen (cursor, focus,
                // workspace): wake the parked repaint loop.
                data.backend_data.on_activity(&data.handle);
            })
    {
        error!("Failed to register libinput source: {:?}", err);
        return;
    }

    if let Err(err) = event_loop.handle().insert_source(notifier, move |event, &mut (), data| match event {
            SessionEvent::PauseSession => {
                libinput_context.suspend();
                info!("pausing session");
                // Paused = waiting for ActivateSession: DeviceInactive
                // renders are uncounted only while this flag is set (see
                // render_surface). Activity lapses until the next
                // successful activate + frame.
                data.backend_data.session_paused = true;

                for backend in data.backend_data.backends.values_mut() {
                    backend.session_activated_ok = false;
                    backend.last_success_frame = false;
                    backend.drm_output_manager.pause();
                    backend.active_leases.clear();
                    if let Some(lease_global) = backend.leasing_global.as_mut() {
                        lease_global.suspend();
                    }
                    // The queued frame's vblank will not be delivered while
                    // paused; drop the in-flight marker so the resume render
                    // is not skipped.
                    for surface in backend.surfaces.values_mut() {
                        surface.frame_pending = false;
                    }
                }
            }
            SessionEvent::ActivateSession => {
                let resume_start = Instant::now();
                info!("resuming session");
                data.backend_data.session_paused = false;

                if let Err(err) = libinput_context.resume() {
                    warn!("Failed to resume libinput context: {:?}", err);
                }
                for (node, backend) in data.backend_data.backends.iter_mut().map(|(handle, backend)| (*handle, backend)) {
                    // Optimistic activate(false): leave CRTC/plane state as-is (no blank
                    // flash) and assume it survived suspend. activate(true) resets all
                    // connectors to a known state at flicker cost; used only as fallback.
                    let optimistic = { backend.drm_output_manager.lock().activate(false) };
                    let outcome = match optimistic {
                        Ok(()) => activate_outcome(true, false),
                        Err(err) => {
                            warn!(?err, ?node, "optimistic activate(false) failed on resume; retrying activate(true)");
                            let reset = { backend.drm_output_manager.lock().activate(true) };
                            match reset {
                                Ok(()) => activate_outcome(false, true),
                                Err(reset_err) => {
                                    error!(?reset_err, ?node, "activate(true) also failed on resume; backend left inactive, other backends continue");
                                    activate_outcome(false, false)
                                }
                            }
                        }
                    };
                    // Both outcomes re-arm bounded rendering: success renders
                    // normally; failure gets DEVICE_INACTIVE_MAX_RENDERS
                    // confirmation renders, then exclude-or-exit (see
                    // render_surface). Lease resume only on success.
                    backend.device_inactive_attempts = 0;
                    backend.device_inactive_excluded = false;
                    backend.activate_failed = outcome == ActivateOutcome::Failed;
                    backend.session_activated_ok = outcome != ActivateOutcome::Failed;
                    if outcome == ActivateOutcome::Failed {
                        backend.last_success_frame = false;
                        warn!(?node, "DRM backend failed to activate on resume; lease not resumed, bounded DeviceInactive renders decide exclude vs clean exit");
                    } else {
                        if let Some(lease_global) = backend.leasing_global.as_mut() {
                            lease_global.resume::<AnvilState<UdevData>>();
                        }
                        // Force a full redraw: VT switch / suspend may
                        // have dropped the kernel scanout while Smithay's
                        // damage tracker still believes nothing changed,
                        // so the next render_frame would be skipped as
                        // empty and no frame would ever commit. Per
                        // Smithay docs, DrmCompositor::reset_state is
                        // the post-reactivation call that fakes damage
                        // until a frame is queued.
                        let mut forced = 0usize;
                        for surface in backend.surfaces.values_mut() {
                            surface.pending_activity = true;
                            match surface.drm_output.with_compositor(|compositor| compositor.reset_state()) {
                                Ok(()) => forced += 1,
                                Err(err) => warn!(?err, ?node, "reset_state after activate failed; next frame may be skipped as undamaged"),
                            }
                            // New swapchain buffers too: re-committing the
                            // recycled pre-pause buffer can be a no-op flip
                            // for drivers that skip the flush when the fb
                            // is unchanged (virtio-gpu/QEMU then keeps its
                            // inactive placeholder texture). Fresh buffers
                            // force a real scanout update.
                            surface.drm_output.reset_buffers();
                        }
                        info!(?node, forced, "forced full redraw after activate (reset_state)");
                    }
                    data.handle.insert_idle(move |data| data.render(node, None, data.clock.now()));
                }
                // Zero-surface failed backends never render, so their
                // DeviceInactive bound can never fire. If no backend can
                // ever render (all failed activate and/or zero surfaces,
                // none excluded-vs-active), exit cleanly right here
                // instead of polling a black screen forever.
                let any_active_backend = data.backend_data.backends.values().any(|backend| {
                    backend_is_active(
                        backend.session_activated_ok,
                        backend.last_success_frame,
                        !backend.surfaces.is_empty(),
                        backend.device_inactive_excluded,
                        backend.activate_failed,
                    )
                });
                if any_active_backend {
                    info!(elapsed = ?resume_start.elapsed(), "session activated (libinput + DRM backends)");
                } else if !data.backend_data.backends.is_empty() {
                    error!(elapsed = ?resume_start.elapsed(), "no active DRM backend after activate (all failed and/or zero-surface); exiting compositor cleanly so session can relaunch");
                    data.running.store(false, Ordering::SeqCst);
                }
            }
        }) {
        error!("Failed to register session notifier source: {:?}", err);
        return;
    }

    // We try to initialize the primary node before others to make sure
    // any display only node can fall back to the primary node for rendering
    let primary_node = primary_gpu
        .node_with_type(NodeType::Primary)
        .and_then(|node| node.ok());
    let primary_device = udev_backend.device_list().find(|(device_id, _)| {
        primary_node
            .map(|primary_node| *device_id == primary_node.dev_id())
            .unwrap_or(false)
            || *device_id == primary_gpu.dev_id()
    });

    if let Some((device_id, path)) = primary_device {
        if let Err(err) = DrmNode::from_dev_id(device_id)
            .map_err(DeviceAddError::DrmNode)
            .and_then(|node| state.device_added(node, &path))
        {
            error!(
                "Failed to initialize primary device {device_id} ({}): {err}",
                path.display()
            );
        }
    }

    let primary_device_id = primary_device.map(|(device_id, _)| device_id);
    for (device_id, path) in udev_backend.device_list() {
        if Some(device_id) == primary_device_id {
            continue;
        }

        if let Err(err) = DrmNode::from_dev_id(device_id)
            .map_err(DeviceAddError::DrmNode)
            .and_then(|node| state.device_added(node, path))
        {
            error!("Skipping device {device_id}: {err}");
        }
    }
    // Preferred GPU node for rendering: the udev render node when the driver
    // registered one, otherwise the node we actually added (software/VM case).
    // Keep the session's primary_gpu consistent with the node in the gpu store
    // so later renderer lookups (cursor rendering, scanout) resolve.
    let renderer_node = if state
        .backend_data
        .gpus
        .single_renderer(&primary_gpu)
        .is_ok()
    {
        primary_gpu
    } else {
        primary_node.unwrap_or(primary_gpu)
    };
    // The primary device can fail (e.g. cold-boot DRM master race) while a
    // secondary succeeded. device_added() only registers a backend on
    // success, so an empty map means nothing initialized: exit cleanly so
    // bulba-session's relaunch loop retries, instead of panicking below.
    // ponytail: blind relaunch stays until deterministic VT takeover lands.
    let renderer_node = if state.backend_data.backends.is_empty() {
        error!(
            "No DRM device could be initialized (primary {primary_gpu} failed; no secondary succeeded); exiting so the session can retry"
        );
        return;
    } else if state
        .backend_data
        .gpus
        .single_renderer(&renderer_node)
        .is_ok()
    {
        renderer_node
    } else if let Some(node) = state.backend_data.backends.values().find_map(|backend| {
        backend
            .render_node
            .filter(|node| state.backend_data.gpus.single_renderer(node).is_ok())
    }) {
        warn!(
            ?node,
            "Primary renderer unavailable; using renderer of an initialized device"
        );
        node
    } else {
        error!(
            "Initialized DRM devices expose no usable renderer; exiting so the session can retry"
        );
        return;
    };
    state.backend_data.primary_gpu = renderer_node;

    let shm_formats = match state.backend_data.gpus.single_renderer(&renderer_node) {
        Ok(renderer) => renderer.shm_formats(),
        Err(err) => {
            error!(
                ?err,
                ?renderer_node,
                "No renderer for shm formats; exiting so session can retry"
            );
            return;
        }
    };
    state.shm_state.update_formats(shm_formats);

    #[cfg_attr(not(feature = "egl"), allow(unused_mut))]
    let mut renderer = match state.backend_data.gpus.single_renderer(&renderer_node) {
        Ok(renderer) => renderer,
        Err(err) => {
            error!(
                ?err,
                ?renderer_node,
                "No usable renderer at startup; exiting so session can retry"
            );
            return;
        }
    };

    #[cfg(feature = "debug")]
    {
        #[allow(deprecated)]
        let fps_texture = image::io::Reader::with_format(
            std::io::Cursor::new(FPS_NUMBERS_PNG),
            image::ImageFormat::Png,
        )
        .decode()
        .ok()
        .and_then(|fps_image| {
            renderer
                .import_memory(
                    &fps_image.to_rgba8(),
                    Fourcc::Abgr8888,
                    (fps_image.width() as i32, fps_image.height() as i32).into(),
                    false,
                )
                .ok()
        });
        match fps_texture {
            Some(fps_texture) => {
                for backend in state.backend_data.backends.values_mut() {
                    for surface in backend.surfaces.values_mut() {
                        surface.fps_element = Some(FpsElement::new(fps_texture.clone()));
                    }
                }
                state.backend_data.fps_texture = Some(fps_texture);
            }
            None => warn!("FPS overlay texture unavailable; continuing without it"),
        }
    }

    #[cfg(feature = "egl")]
    {
        info!(
            ?primary_gpu,
            "Trying to initialize EGL Hardware Acceleration",
        );
        match renderer.bind_wl_display(&display_handle) {
            Ok(_) => info!("EGL hardware-acceleration enabled"),
            Err(err) => info!(?err, "Failed to initialize EGL hardware-acceleration"),
        }
    }

    // init dmabuf support with format list from our primary gpu
    let dmabuf_formats = renderer.dmabuf_formats();
    let default_feedback =
        match DmabufFeedbackBuilder::new(primary_gpu.dev_id(), dmabuf_formats).build() {
            Ok(feedback) => feedback,
            Err(err) => {
                error!(
                    ?err,
                    "Failed to build default dmabuf feedback; exiting so session can retry"
                );
                return;
            }
        };
    let mut dmabuf_state = DmabufState::new();
    let global = dmabuf_state.create_global_with_default_feedback::<AnvilState<UdevData>>(
        &display_handle,
        &default_feedback,
    );
    state.backend_data.dmabuf_state = Some((dmabuf_state, global));

    let gpus = &mut state.backend_data.gpus;
    state
        .backend_data
        .backends
        .iter_mut()
        .for_each(|(node, backend_data)| {
            // Update the per drm surface dmabuf feedback
            backend_data.surfaces.values_mut().for_each(|surface_data| {
                surface_data.dmabuf_feedback = surface_data.dmabuf_feedback.take().or_else(|| {
                    surface_data.drm_output.with_compositor(|compositor| {
                        get_surface_dmabuf_feedback(
                            primary_gpu,
                            surface_data.render_node,
                            *node,
                            gpus,
                            compositor.surface(),
                        )
                    })
                });
            });
        });

    // Expose syncobj protocol if supported by primary GPU
    if let Some(primary_node) = state
        .backend_data
        .primary_gpu
        .node_with_type(NodeType::Primary)
        .and_then(|x| x.ok())
        && let Some(backend) = state.backend_data.backends.get(&primary_node)
    {
        let import_device = backend.drm_output_manager.device().device_fd().clone();
        if supports_syncobj_eventfd(&import_device) {
            let syncobj_state =
                DrmSyncobjState::new::<AnvilState<UdevData>>(&display_handle, import_device);
            state.backend_data.syncobj_state = Some(syncobj_state);
        }
    }

    if let Err(err) = event_loop
        .handle()
        .insert_source(udev_backend, move |event, _, data| match event {
            UdevEvent::Added { device_id, path } => {
                if let Err(err) = DrmNode::from_dev_id(device_id)
                    .map_err(DeviceAddError::DrmNode)
                    .and_then(|node| data.device_added(node, &path))
                {
                    error!("Skipping device {device_id}: {err}");
                }
            }
            UdevEvent::Changed { device_id } => {
                if let Ok(node) = DrmNode::from_dev_id(device_id) {
                    data.device_changed(node)
                }
            }
            UdevEvent::Removed { device_id } => {
                if let Ok(node) = DrmNode::from_dev_id(device_id) {
                    data.device_removed(node)
                }
            }
        })
    {
        error!("Failed to register udev source: {:?}", err);
        return;
    }

    /*
     * Start XWayland if supported
     */
    #[cfg(feature = "xwayland")]
    state.start_xwayland();

    #[cfg(feature = "libei")]
    crate::libei::listen_eis(&event_loop.handle());

    /*
     * And run our loop
     */

    while state.running.load(Ordering::SeqCst) {
        let result = event_loop.dispatch(Some(Duration::from_millis(16)), &mut state);
        if result.is_err() {
            state.running.store(false, Ordering::SeqCst);
        } else {
            state.space.refresh();
            state.popups.cleanup();
            if let Err(err) = display_handle.flush_clients() {
                warn!("Failed to flush Wayland clients: {}", err);
            }
        }
    }
}

impl DrmLeaseHandler for AnvilState<UdevData> {
    fn drm_lease_state(&mut self, node: DrmNode) -> &mut DrmLeaseState {
        // Retained invariant: the trait mandates &mut DrmLeaseState and Smithay only
        // calls this for nodes whose lease global we advertised (created in
        // device_added; disabled in device_removed before the backend drops).
        // ponytail: panic only if that invariant is broken internally.
        self.backend_data
            .backends
            .get_mut(&node)
            .unwrap()
            .leasing_global
            .as_mut()
            .unwrap()
    }

    fn lease_request(
        &mut self,
        node: DrmNode,
        request: DrmLeaseRequest,
    ) -> Result<DrmLeaseBuilder, LeaseRejected> {
        let backend = self
            .backend_data
            .backends
            .get(&node)
            .ok_or(LeaseRejected::default())?;

        let drm_device = backend.drm_output_manager.device();
        let mut builder = DrmLeaseBuilder::new(drm_device);
        for conn in request.connectors {
            if let Some((_, crtc)) = backend
                .non_desktop_connectors
                .iter()
                .find(|(handle, _)| *handle == conn)
            {
                builder.add_connector(conn);
                builder.add_crtc(*crtc);
                let planes = drm_device.planes(crtc).map_err(LeaseRejected::with_cause)?;
                let (primary_plane, primary_plane_claim) = planes
                    .primary
                    .iter()
                    .find_map(|plane| {
                        drm_device
                            .claim_plane(plane.handle, *crtc)
                            .map(|claim| (plane, claim))
                    })
                    .ok_or_else(LeaseRejected::default)?;
                builder.add_plane(primary_plane.handle, primary_plane_claim);
                if let Some((cursor, claim)) = planes.cursor.iter().find_map(|plane| {
                    drm_device
                        .claim_plane(plane.handle, *crtc)
                        .map(|claim| (plane, claim))
                }) {
                    builder.add_plane(cursor.handle, claim);
                }
            } else {
                tracing::warn!(
                    ?conn,
                    "Lease requested for desktop connector, denying request"
                );
                return Err(LeaseRejected::default());
            }
        }

        Ok(builder)
    }

    fn new_active_lease(&mut self, node: DrmNode, lease: DrmLease) {
        match self.backend_data.backends.get_mut(&node) {
            Some(backend) => backend.active_leases.push(lease),
            None => warn!(
                ?node,
                "new_active_lease for unknown backend; dropping lease"
            ),
        }
    }

    fn lease_destroyed(&mut self, node: DrmNode, lease: u32) {
        match self.backend_data.backends.get_mut(&node) {
            Some(backend) => backend.active_leases.retain(|l| l.id() != lease),
            None => warn!(
                ?node,
                lease, "lease_destroyed for unknown backend; ignoring"
            ),
        }
    }
}

impl DrmSyncobjHandler for AnvilState<UdevData> {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.backend_data.syncobj_state.as_mut()
    }
}

pub type RenderSurface =
    GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, Option<OutputPresentationFeedback>>;

pub type GbmDrmCompositor = DrmCompositor<
    GbmAllocator<DrmDeviceFd>,
    GbmDevice<DrmDeviceFd>,
    Option<OutputPresentationFeedback>,
    DrmDeviceFd,
>;

struct SurfaceData {
    dh: DisplayHandle,
    device_id: DrmNode,
    render_node: Option<DrmNode>,
    output: Output,
    global: Option<GlobalId>,
    drm_output: DrmOutput<
        GbmAllocator<DrmDeviceFd>,
        GbmFramebufferExporter<DrmDeviceFd>,
        Option<OutputPresentationFeedback>,
        DrmDeviceFd,
    >,
    disable_direct_scanout: bool,
    #[cfg(feature = "debug")]
    fps: fps_ticker::Fps,
    #[cfg(feature = "debug")]
    fps_element: Option<FpsElement<MultiTexture>>,
    dmabuf_feedback: Option<SurfaceDmabufFeedback>,
    context_lost_attempts: u8,
    renderer_retry_attempts: u8,
    last_presentation_time: Option<Time<Monotonic>>,
    vblank_throttle_timer: Option<RegistrationToken>,
    /// A frame is queued and waiting for its vblank: rendering again now
    /// would overwrite it, so wake-up renders wait for `frame_finish`.
    frame_pending: bool,
    /// Commit/input activity since the last render decision. An empty
    /// frame only re-arms the repaint loop while this is set
    /// (`render::should_schedule_next_frame`).
    pending_activity: bool,
}

impl Drop for SurfaceData {
    fn drop(&mut self) {
        self.output.leave_all();
        if let Some(global) = self.global.take() {
            self.dh.remove_global::<AnvilState<UdevData>>(global);
        }
    }
}

struct BackendData {
    surfaces: HashMap<crtc::Handle, SurfaceData>,
    non_desktop_connectors: Vec<(connector::Handle, crtc::Handle)>,
    leasing_global: Option<DrmLeaseState>,
    active_leases: Vec<DrmLease>,
    drm_output_manager: DrmOutputManager<
        GbmAllocator<DrmDeviceFd>,
        GbmFramebufferExporter<DrmDeviceFd>,
        Option<OutputPresentationFeedback>,
        DrmDeviceFd,
    >,
    drm_scanner: DrmScanner,
    render_node: Option<DrmNode>,
    registration_token: RegistrationToken,
    device_inactive_attempts: u8,
    device_inactive_excluded: bool,
    activate_failed: bool,
    /// Activated successfully in the current session activation (set by
    /// ActivateSession, cleared by PauseSession / activate failure).
    session_activated_ok: bool,
    /// Committed a frame since the last pause (set on frame/render
    /// success, cleared on PauseSession).
    last_success_frame: bool,
}

#[derive(Debug, thiserror::Error)]
enum DeviceAddError {
    #[error("Failed to open device using libseat: {0}")]
    DeviceOpen(libseat::Error),
    #[error("Failed to initialize drm device: {0}")]
    DrmDevice(DrmError),
    #[error("Failed to initialize gbm device: {0}")]
    GbmDevice(std::io::Error),
    #[error("Failed to access drm node: {0}")]
    DrmNode(CreateDrmNodeError),
    #[error("Failed to add device to GpuManager: {0}")]
    AddNode(egl::Error),
    #[error("The device has no render node")]
    NoRenderNode,
    #[error("Primary GPU is missing")]
    PrimaryGpuMissing,
    #[error("No usable renderer for device")]
    RendererMissing,
    #[error("Failed to register DRM notifier source: {0}")]
    InsertSource(String),
}

fn get_surface_dmabuf_feedback(
    primary_gpu: DrmNode,
    render_node: Option<DrmNode>,
    scanout_node: DrmNode,
    gpus: &mut GpuManager<GbmGlesBackend<GlesRenderer, DrmDeviceFd>>,
    surface: &DrmSurface,
) -> Option<SurfaceDmabufFeedback> {
    let primary_formats = gpus.single_renderer(&primary_gpu).ok()?.dmabuf_formats();
    let render_formats = if let Some(render_node) = render_node {
        gpus.single_renderer(&render_node).ok()?.dmabuf_formats()
    } else {
        FormatSet::default()
    };

    let all_render_formats = primary_formats
        .iter()
        .chain(render_formats.iter())
        .copied()
        .collect::<FormatSet>();

    let planes = surface.planes().clone();

    // We limit the scan-out tranche to formats we can also render from
    // so that there is always a fallback render path available in case
    // the supplied buffer can not be scanned out directly
    let planes_formats = surface
        .plane_info()
        .formats
        .iter()
        .copied()
        .chain(planes.overlay.into_iter().flat_map(|p| p.formats))
        .collect::<FormatSet>()
        .intersection(&all_render_formats)
        .copied()
        .collect::<FormatSet>();

    let builder = DmabufFeedbackBuilder::new(primary_gpu.dev_id(), primary_formats);
    let render_feedback = if let Some(render_node) = render_node {
        match builder
            .clone()
            .add_preference_tranche(
                render_node.dev_id(),
                zwp_linux_dmabuf_feedback_v1::TrancheFlags::Sampling,
                render_formats.clone(),
                3u32..=6,
            )
            .build()
        {
            Ok(feedback) => feedback,
            Err(err) => {
                warn!(
                    ?err,
                    ?render_node,
                    "dmabuf render feedback build failed; no per-surface feedback"
                );
                return None;
            }
        }
    } else {
        match builder.clone().build() {
            Ok(feedback) => feedback,
            Err(err) => {
                warn!(
                    ?err,
                    "dmabuf render feedback build failed; no per-surface feedback"
                );
                return None;
            }
        }
    };
    let scanout_dev_id = match surface.device_fd().dev_id() {
        Ok(dev_id) => dev_id,
        Err(err) => {
            warn!(
                ?err,
                "dmabuf scanout feedback: surface device dev_id query failed; no per-surface feedback"
            );
            return None;
        }
    };

    let scanout_feedback = builder
        .add_preference_tranche(
            scanout_dev_id,
            zwp_linux_dmabuf_feedback_v1::TrancheFlags::Scanout,
            planes_formats,
            4u32..=6,
        )
        .add_preference_tranche(
            scanout_node.dev_id(),
            zwp_linux_dmabuf_feedback_v1::TrancheFlags::Sampling,
            render_formats,
            4u32..=6,
        );
    let scanout_feedback = match scanout_feedback.build() {
        Ok(feedback) => feedback,
        Err(err) => {
            warn!(
                ?err,
                ?scanout_node,
                "dmabuf scanout feedback build failed; no per-surface feedback"
            );
            return None;
        }
    };

    Some(SurfaceDmabufFeedback {
        render_feedback,
        scanout_feedback,
    })
}

impl AnvilState<UdevData> {
    fn device_added(&mut self, node: DrmNode, path: &Path) -> Result<(), DeviceAddError> {
        // Try to open the device
        let fd = self
            .backend_data
            .session
            .open(
                path,
                OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
            )
            .map_err(DeviceAddError::DeviceOpen)?;

        let fd = DrmDeviceFd::new(DeviceFd::from(fd));

        let (drm, notifier) =
            DrmDevice::new(fd.clone(), true).map_err(DeviceAddError::DrmDevice)?;
        let gbm = GbmDevice::new(fd).map_err(DeviceAddError::GbmDevice)?;

        let registration_token = self
            .handle
            .insert_source(
                notifier,
                move |event, metadata, data: &mut AnvilState<_>| match event {
                    DrmEvent::VBlank(crtc) => {
                        profiling::scope!("vblank", &format!("{crtc:?}"));
                        data.frame_finish(node, crtc, metadata);
                    }
                    DrmEvent::Error(error) => {
                        error!("{:?}", error);
                    }
                },
            )
            .map_err(|err| DeviceAddError::InsertSource(format!("{err:?}")))?;

        let mut try_initialize_gpu = || {
            let display = unsafe { EGLDisplay::new(gbm.clone()).map_err(DeviceAddError::AddNode)? };
            let egl_device =
                EGLDevice::device_for_display(&display).map_err(DeviceAddError::AddNode)?;

            if egl_device.is_software() {
                // No hardware renderer (VM without virtio-gpu 3D, llvmpipe-only host).
                // Keep going with the node's own render path so the session still
                // comes up; hardware GPUs take the branch below.
                warn!("EGL device is software-backed; continuing with software rendering");
            }

            let render_node = egl_device
                .try_get_render_node()
                .ok()
                .flatten()
                .unwrap_or(node);
            self.backend_data
                .gpus
                .as_mut()
                .add_node(render_node, gbm.clone())
                .map_err(DeviceAddError::AddNode)?;

            std::result::Result::<DrmNode, DeviceAddError>::Ok(render_node)
        };

        let render_node = try_initialize_gpu()
            .inspect_err(|err| {
                warn!(?err, "failed to initialize gpu");
            })
            .ok();

        let allocator = render_node
            .is_some()
            .then(|| {
                GbmAllocator::new(
                    gbm.clone(),
                    GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
                )
            })
            .or_else(|| {
                self.backend_data
                    .backends
                    .get(&self.backend_data.primary_gpu)
                    .or_else(|| {
                        self.backend_data.backends.values().find(|backend| {
                            backend.render_node == Some(self.backend_data.primary_gpu)
                        })
                    })
                    .map(|backend| backend.drm_output_manager.allocator().clone())
            })
            .ok_or(DeviceAddError::PrimaryGpuMissing)?;

        let framebuffer_exporter = GbmFramebufferExporter::new(gbm.clone(), render_node.into());

        let color_formats = if std::env::var("ANVIL_DISABLE_10BIT").is_ok() {
            SUPPORTED_FORMATS_8BIT_ONLY
        } else {
            SUPPORTED_FORMATS
        };
        let mut renderer = self
            .backend_data
            .gpus
            .single_renderer(&render_node.unwrap_or(self.backend_data.primary_gpu))
            .map_err(|_| DeviceAddError::RendererMissing)?;
        let render_formats = renderer
            .as_mut()
            .egl_context()
            .dmabuf_render_formats()
            .iter()
            .filter(|format| render_node.is_some() || format.modifier == Modifier::Linear)
            .copied()
            .collect::<FormatSet>();

        let drm_output_manager = DrmOutputManager::new(
            drm,
            allocator,
            framebuffer_exporter,
            Some(gbm),
            color_formats.iter().copied(),
            render_formats,
        );

        self.backend_data.backends.insert(
            node,
            BackendData {
                registration_token,
                drm_output_manager,
                drm_scanner: DrmScanner::new(),
                non_desktop_connectors: Vec::new(),
                render_node,
                surfaces: HashMap::new(),
                leasing_global: DrmLeaseState::new::<AnvilState<UdevData>>(
                    &self.display_handle,
                    &node,
                )
                .inspect_err(|err| {
                    warn!(?err, "Failed to initialize drm lease global for: {}", node);
                })
                .ok(),
                active_leases: Vec::new(),
                device_inactive_attempts: 0,
                device_inactive_excluded: false,
                activate_failed: false,
                session_activated_ok: false,
                last_success_frame: false,
            },
        );

        self.device_changed(node);

        Ok(())
    }

    fn connector_connected(
        &mut self,
        node: DrmNode,
        connector: connector::Info,
        crtc: crtc::Handle,
    ) {
        let device = if let Some(device) = self.backend_data.backends.get_mut(&node) {
            device
        } else {
            return;
        };

        let render_node = device.render_node.unwrap_or(self.backend_data.primary_gpu);
        let mut renderer = match self.backend_data.gpus.single_renderer(&render_node) {
            Ok(renderer) => renderer,
            Err(err) => {
                warn!(
                    ?err,
                    ?render_node,
                    ?node,
                    "no renderer for connector; skipping setup (retried on next device scan)"
                );
                return;
            }
        };

        let output_name = format!(
            "{}-{}",
            connector.interface().as_str(),
            connector.interface_id()
        );
        info!(?crtc, "Trying to setup connector {}", output_name,);

        let drm_device = device.drm_output_manager.device();

        let non_desktop = drm_device
            .get_properties(connector.handle())
            .ok()
            .and_then(|props| {
                let (info, value) = props
                    .into_iter()
                    .filter_map(|(handle, value)| {
                        let info = drm_device.get_property(handle).ok()?;

                        Some((info, value))
                    })
                    .find(|(info, _)| info.name().to_str() == Ok("non-desktop"))?;

                info.value_type().convert_value(value).as_boolean()
            })
            .unwrap_or(false);

        let display_info = display_info::for_connector(drm_device, connector.handle());

        let make = display_info
            .as_ref()
            .and_then(|info| info.make())
            .unwrap_or_else(|| "Unknown".into());

        let model = display_info
            .as_ref()
            .and_then(|info| info.model())
            .unwrap_or_else(|| "Unknown".into());

        let serial_number = display_info
            .as_ref()
            .and_then(|info| info.serial())
            .unwrap_or_else(|| "Unknown".into());

        if non_desktop {
            info!(
                "Connector {} is non-desktop, setting up for leasing",
                output_name
            );
            device
                .non_desktop_connectors
                .push((connector.handle(), crtc));
            if let Some(lease_state) = device.leasing_global.as_mut() {
                lease_state.add_connector::<AnvilState<UdevData>>(
                    connector.handle(),
                    output_name,
                    format!("{make} {model}"),
                );
            }
        } else {
            // Specs carry DRM interlace flags (read before the wl_mode
            // conversion); reused for the saved match and user data.
            let specs: Vec<crate::ipc::ModeSpec> = connector
                .modes()
                .iter()
                .map(|mode| spec_from_drm(*mode))
                .collect();
            // Pick precedence (M04 v2): saved display.conf choice for
            // this EDID identity (nearest advertised mode within
            // tolerance via `find_mode`) > the CRTC current mode
            // (firmware GOP / kernel fbcon handoff: same panel mode,
            // no re-sync; fb0 size synthesized below when CRTC has
            // none) > auto (max-refresh progressive at native/
            // preferred size). On a stale-saved miss
            // the current/auto fallback runs at default scale
            // 1.0 and does NOT apply the saved scale; the saved
            // section in display.conf is left untouched (read-only).
            let saved = crate::ipc::load_saved_display(&make, &model, &serial_number, &output_name);
            let saved_match = saved.and_then(|(spec, scale)| {
                crate::ipc::find_mode(&specs, spec).map(|target| (target, scale))
            });
            let preferred_id = connector
                .modes()
                .iter()
                .position(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
                .unwrap_or(0);
            let current_spec = drm_device
                .device_fd()
                .get_crtc(crtc)
                .ok()
                .and_then(|info| info.mode())
                .map(spec_from_drm)
                .or_else(|| {
                    current_framebuffer_size().map(|(width, height)| crate::ipc::ModeSpec {
                        width,
                        height,
                        refresh_mhz: 0,
                        interlaced: false,
                    })
                });
            let clocks: Vec<u32> = connector.modes().iter().map(|mode| mode.clock()).collect();
            let (mode_id, source) = pick_initial_mode(
                &specs,
                saved_match.as_ref().map(|(target, _)| *target),
                current_spec,
                preferred_id,
                &clocks,
            );
            let saved_hit = saved_match.is_some();

            let Some(&drm_mode) = connector.modes().get(mode_id) else {
                warn!(
                    ?node,
                    "connector {} has no modes yet; skipping until EDID arrives", output_name
                );
                return;
            };
            let wl_mode = WlMode::from(drm_mode);
            let (phys_w, phys_h) = connector.size().unwrap_or((0, 0));
            // Saved display.conf scale wins; otherwise derive the
            // default from EDID DPI so HiDPI panels are scaled out of
            // the box. Fractional scales are rounded up for wl_output
            // clients (Smithay Scale docs); wp_fractional_scale is
            // advertised from state.rs, so fractional-aware clients
            // get the exact value.
            let scale = match &saved_match {
                Some((_, Some(saved_scale))) => OutputScale::Fractional(*saved_scale),
                _ => OutputScale::Fractional(default_output_scale(
                    (wl_mode.size.w, wl_mode.size.h),
                    (phys_w, phys_h),
                )),
            };
            info!(
                "mode-selected {} {} modes={} saved={} source={} current={} scale={} physical={}x{}mm",
                output_name,
                specs
                    .get(mode_id)
                    .map(|spec| crate::ipc::format_mode(*spec))
                    .unwrap_or_else(|| crate::ipc::format_mode(crate::ipc::ModeSpec::from_wl(
                        wl_mode
                    ))),
                connector.modes().len(),
                saved_hit,
                source,
                current_spec
                    .map(|spec| crate::ipc::format_mode(spec))
                    .unwrap_or_else(|| "none".into()),
                scale.fractional_scale(),
                phys_w,
                phys_h,
            );

            let output = Output::new(
                output_name,
                PhysicalProperties {
                    size: (phys_w as i32, phys_h as i32).into(),
                    subpixel: connector.subpixel().into(),
                    make,
                    model,
                    serial_number,
                },
            );
            let global = output.create_global::<AnvilState<UdevData>>(&self.display_handle);

            let x = self.space.outputs().fold(0, |acc, o| {
                acc + self
                    .space
                    .output_geometry(o)
                    .map(|geo| geo.size.w)
                    .unwrap_or(0)
            });
            let position = (x, 0).into();

            output.set_preferred(wl_mode);
            for mode in connector.modes() {
                output.add_mode(WlMode::from(*mode));
            }
            output.change_current_state(Some(wl_mode), None, Some(scale), Some(position));
            self.space.map_output(&output, position);

            output.user_data().insert_if_missing(|| UdevOutputId {
                crtc,
                device_id: node,
            });

            #[cfg(feature = "debug")]
            let fps_element = self.backend_data.fps_texture.clone().map(FpsElement::new);

            let driver = match drm_device.get_driver() {
                Ok(driver) => driver,
                Err(err) => {
                    warn!("Failed to query drm driver: {}", err);
                    return;
                }
            };

            let mut planes = match drm_device.planes(&crtc) {
                Ok(planes) => planes,
                Err(err) => {
                    warn!("Failed to query crtc planes: {}", err);
                    return;
                }
            };

            // Using an overlay plane on a nvidia card breaks
            if driver
                .name()
                .to_string_lossy()
                .to_lowercase()
                .contains("nvidia")
                || driver
                    .description()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains("nvidia")
            {
                planes.overlay = vec![];
            }

            let drm_output = match device
                .drm_output_manager
                .lock()
                .initialize_output::<_, OutputRenderElements<UdevRenderer<'_>, WindowRenderElement<UdevRenderer<'_>>>>(
                    crtc,
                    drm_mode,
                    &[connector.handle()],
                    &output,
                    Some(planes),
                    &mut renderer,
                    &DrmOutputRenderElements::default(),
                ) {
                Ok(drm_output) => drm_output,
                Err(err) => {
                    warn!("Failed to initialize drm output: {}", err);
                    return;
                }
            };

            // VRR: on by default when the connector supports it. The
            // saved display.conf `vrr=off` opt-out is an ipc.rs parse
            // follow-up (see the pipeline report).
            let vrr_supported = matches!(
                drm_output
                    .with_compositor(|compositor| { compositor.vrr_supported(connector.handle()) }),
                Ok(VrrSupport::Supported | VrrSupport::RequiresModeset)
            );
            let vrr_enabled = if vrr_supported {
                match drm_output.with_compositor(|compositor| compositor.use_vrr(true)) {
                    Ok(()) => true,
                    Err(err) => {
                        warn!(
                            ?err,
                            "output {} vrr enable failed; staying off",
                            output.name()
                        );
                        false
                    }
                }
            } else {
                false
            };
            info!(
                "output {} vrr {}",
                output.name(),
                vrr_state(vrr_supported, vrr_enabled).label()
            );
            output.user_data().insert_if_missing(|| DisplayModes {
                specs,
                drm_modes: connector.modes().to_vec(),
                vrr_supported,
                vrr_enabled,
            });

            // Deep color: log the chosen scanout format once and lift the
            // connector BPC cap to the best value <= 10 the property
            // offers (the next atomic commit applies it). Failures only
            // log; the kernel default stays.
            let scanout_format = drm_output.format();
            info!("output {} scanout format {}", output.name(), scanout_format);
            // Re-borrow the device: the pre-init borrow above cannot live
            // across the output manager lock.
            let drm_device = device.drm_output_manager.device();
            let max_bpc =
                drm_device
                    .get_properties(connector.handle())
                    .ok()
                    .and_then(|properties| {
                        properties.into_iter().find_map(|(handle, _)| {
                            let info = drm_device.get_property(handle).ok()?;
                            let name = info.name().to_str().ok()?;
                            if name != "max bpc" && name != "max_bpc" {
                                return None;
                            }
                            let offered: Vec<u32> = match info.value_type() {
                                property::ValueType::UnsignedRange(min, max) => {
                                    (min..=max.min(16)).map(|value| value as u32).collect()
                                }
                                property::ValueType::Enum(values) => values
                                    .values()
                                    .0
                                    .iter()
                                    .map(|value| *value as u32)
                                    .collect(),
                                _ => Vec::new(),
                            };
                            Some((handle, offered))
                        })
                    });
            match max_bpc {
                Some((handle, offered)) => match pick_bpc(&offered) {
                    Some(bpc) => {
                        match drm_device.set_property(connector.handle(), handle, bpc.into()) {
                            Ok(()) => info!(
                                "output {} max bpc {} (offered {:?})",
                                output.name(),
                                bpc,
                                offered
                            ),
                            Err(err) => warn!(
                                ?err,
                                "output {} max bpc {} rejected; keeping the kernel default",
                                output.name(),
                                bpc
                            ),
                        }
                    }
                    None => info!(
                        "output {} max bpc offers {:?}; keeping 8",
                        output.name(),
                        offered
                    ),
                },
                None => info!(
                    "output {} has no max bpc property; keeping 8",
                    output.name()
                ),
            }

            let disable_direct_scanout = std::env::var("ANVIL_DISABLE_DIRECT_SCANOUT").is_ok();

            let dmabuf_feedback = drm_output.with_compositor(|compositor| {
                compositor.set_debug_flags(self.backend_data.debug_flags);

                get_surface_dmabuf_feedback(
                    self.backend_data.primary_gpu,
                    device.render_node,
                    node,
                    &mut self.backend_data.gpus,
                    compositor.surface(),
                )
            });

            let surface = SurfaceData {
                dh: self.display_handle.clone(),
                device_id: node,
                render_node: device.render_node,
                output,
                global: Some(global),
                drm_output,
                disable_direct_scanout,
                #[cfg(feature = "debug")]
                fps: fps_ticker::Fps::default(),
                #[cfg(feature = "debug")]
                fps_element,
                dmabuf_feedback,
                context_lost_attempts: 0,
                renderer_retry_attempts: 0,
                last_presentation_time: None,
                vblank_throttle_timer: None,
                frame_pending: false,
                // The kick-off render below must keep the loop armed.
                pending_activity: true,
            };

            device.surfaces.insert(crtc, surface);

            // kick-off rendering
            self.handle.insert_idle(move |state| {
                state.render_surface(node, crtc, state.clock.now());
            });
        }
    }

    fn connector_disconnected(
        &mut self,
        node: DrmNode,
        connector: connector::Info,
        crtc: crtc::Handle,
    ) {
        let device = if let Some(device) = self.backend_data.backends.get_mut(&node) {
            device
        } else {
            return;
        };

        if let Some(pos) = device
            .non_desktop_connectors
            .iter()
            .position(|(handle, _)| *handle == connector.handle())
        {
            let _ = device.non_desktop_connectors.remove(pos);
            if let Some(leasing_state) = device.leasing_global.as_mut() {
                leasing_state.withdraw_connector(connector.handle());
            }
        } else if let Some(surface) = device.surfaces.remove(&crtc) {
            self.space.unmap_output(&surface.output);
            self.space.refresh();
        }

        let render_node = device.render_node.unwrap_or(self.backend_data.primary_gpu);
        let mut renderer = match self.backend_data.gpus.single_renderer(&render_node) {
            Ok(renderer) => renderer,
            Err(err) => {
                warn!(
                    ?err,
                    ?render_node,
                    ?node,
                    "no renderer on disconnect; skipping modifier restore"
                );
                return;
            }
        };
        let _ = device.drm_output_manager.lock().try_to_restore_modifiers::<_, OutputRenderElements<
            UdevRenderer<'_>,
            WindowRenderElement<UdevRenderer<'_>>,
        >>(
            &mut renderer,
            // FIXME: For a flicker free operation we should return the actual elements for this output..
            // Instead we just use black to "simulate" a modeset :)
            &DrmOutputRenderElements::default(),
        );
    }

    fn device_changed(&mut self, node: DrmNode) {
        let device = if let Some(device) = self.backend_data.backends.get_mut(&node) {
            device
        } else {
            return;
        };

        let scan_result = match device
            .drm_scanner
            .scan_connectors(device.drm_output_manager.device())
        {
            Ok(scan_result) => scan_result,
            Err(err) => {
                tracing::warn!(?err, "Failed to scan connectors");
                return;
            }
        };

        for event in scan_result {
            match event {
                DrmScanEvent::Connected {
                    connector,
                    crtc: Some(crtc),
                } => {
                    self.connector_connected(node, connector, crtc);
                }
                DrmScanEvent::Disconnected {
                    connector,
                    crtc: Some(crtc),
                } => {
                    self.connector_disconnected(node, connector, crtc);
                }
                // The connector's mode list changed while it stayed connected (e.g. EDID
                // arrived after the initial probe returned empty/fallback modes). Compositors
                // should re-evaluate the output's mode selection and recreate the surface here.
                DrmScanEvent::Changed { .. } => {}
                _ => {}
            }
        }

        // fixup window coordinates
        crate::shell::fixup_positions(&mut self.space, self.pointer.current_location());
    }

    fn device_removed(&mut self, node: DrmNode) {
        let device = if let Some(device) = self.backend_data.backends.get_mut(&node) {
            device
        } else {
            return;
        };

        let crtcs: Vec<_> = device
            .drm_scanner
            .crtcs()
            .map(|(info, crtc)| (info.clone(), crtc))
            .collect();

        for (connector, crtc) in crtcs {
            self.connector_disconnected(node, connector, crtc);
        }

        debug!("Surfaces dropped");

        // drop the backends on this side
        if let Some(mut backend_data) = self.backend_data.backends.remove(&node) {
            if let Some(mut leasing_global) = backend_data.leasing_global.take() {
                leasing_global.disable_global::<AnvilState<UdevData>>();
            }

            if let Some(render_node) = backend_data.render_node {
                self.backend_data.gpus.as_mut().remove_node(&render_node);
            }

            self.handle.remove(backend_data.registration_token);

            debug!("Dropping device");
        }

        crate::shell::fixup_positions(&mut self.space, self.pointer.current_location());
    }

    fn frame_finish(
        &mut self,
        dev_id: DrmNode,
        crtc: crtc::Handle,
        metadata: &mut Option<DrmEventMetadata>,
    ) {
        profiling::scope!("frame_finish", &format!("{crtc:?}"));

        let device_backend = match self.backend_data.backends.get_mut(&dev_id) {
            Some(backend) => backend,
            None => {
                error!("Trying to finish frame on non-existent backend {}", dev_id);
                return;
            }
        };

        let surface = match device_backend.surfaces.get_mut(&crtc) {
            Some(surface) => surface,
            None => {
                error!("Trying to finish frame on non-existent crtc {:?}", crtc);
                return;
            }
        };

        if let Some(timer_token) = surface.vblank_throttle_timer.take() {
            self.handle.remove(timer_token);
        }

        let output = if let Some(output) = self.space.outputs().find(|o| {
            o.user_data().get::<UdevOutputId>()
                == Some(&UdevOutputId {
                    device_id: surface.device_id,
                    crtc,
                })
        }) {
            output.clone()
        } else {
            // somehow we got called with an invalid output
            return;
        };

        let Some(frame_duration) = output
            .current_mode()
            .map(|mode| Duration::from_secs_f64(1_000f64 / mode.refresh as f64))
        else {
            return;
        };

        let tp = metadata.as_ref().and_then(|metadata| match metadata.time {
            smithay::backend::drm::DrmEventTime::Monotonic(tp) => tp.is_zero().not().then_some(tp),
            smithay::backend::drm::DrmEventTime::Realtime(_) => None,
        });

        let seq = metadata
            .as_ref()
            .map(|metadata| metadata.sequence)
            .unwrap_or(0);

        let (clock, flags) = if let Some(tp) = tp {
            (
                tp.into(),
                wp_presentation_feedback::Kind::Vsync
                    | wp_presentation_feedback::Kind::HwClock
                    | wp_presentation_feedback::Kind::HwCompletion,
            )
        } else {
            (self.clock.now(), wp_presentation_feedback::Kind::Vsync)
        };

        let vblank_remaining_time = surface
            .last_presentation_time
            .map(|last_presentation_time| {
                frame_duration.saturating_sub(Time::elapsed(&last_presentation_time, clock))
            });

        if let Some(vblank_remaining_time) = vblank_remaining_time
            && vblank_remaining_time > frame_duration / 2
        {
            static WARN_ONCE: Once = Once::new();
            WARN_ONCE.call_once(|| {
                warn!(
                    "display running faster than expected, throttling vblanks and disabling HwClock"
                )
            });
            let throttled_time = tp
                .map(|tp| tp.saturating_add(vblank_remaining_time))
                .unwrap_or(Duration::ZERO);
            let throttled_metadata = DrmEventMetadata {
                sequence: seq,
                time: DrmEventTime::Monotonic(throttled_time),
            };
            let timer_token = match self.handle.insert_source(
                Timer::from_duration(vblank_remaining_time),
                move |_, _, data| {
                    data.frame_finish(dev_id, crtc, &mut Some(throttled_metadata));
                    TimeoutAction::Drop
                },
            ) {
                Ok(token) => token,
                Err(err) => {
                    warn!(
                        ?err,
                        ?dev_id,
                        ?crtc,
                        "failed to register vblank throttle timer; dropping throttled frame"
                    );
                    return;
                }
            };
            surface.vblank_throttle_timer = Some(timer_token);
            return;
        }
        surface.last_presentation_time = Some(clock);

        let submit_result = surface
            .drm_output
            .frame_submitted()
            .map_err(Into::<SwapBuffersError>::into);
        let presented = submit_result.is_ok();
        surface.frame_pending = false;
        let pending_activity = std::mem::take(&mut surface.pending_activity);

        let schedule_render = match submit_result {
            Ok(user_data) => {
                reset_attempt_counters(
                    &mut surface.context_lost_attempts,
                    &mut surface.renderer_retry_attempts,
                );
                device_backend.device_inactive_attempts = 0;
                // Frame committed: backend recovered. Clear the pending
                // failed-activate flag so later DeviceInactive renders
                // count fresh and the lease resumes at the next activate
                // (resume stays success-gated there).
                device_backend.last_success_frame = true;
                device_backend.activate_failed = false;
                if let Some(mut feedback) = user_data.flatten() {
                    feedback.presented(clock, Refresh::fixed(frame_duration), seq as u64, flags);
                }

                true
            }
            Err(err) => {
                warn!("Error during rendering: {:?}", err);
                match err {
                    SwapBuffersError::AlreadySwapped => true,
                    // If the device has been deactivated do not reschedule, this will be done
                    // by session resume
                    SwapBuffersError::TemporaryFailure(err)
                        if matches!(
                            err.downcast_ref::<DrmError>(),
                            Some(&DrmError::DeviceInactive)
                        ) =>
                    {
                        false
                    }
                    SwapBuffersError::TemporaryFailure(err) => matches!(
                        err.downcast_ref::<DrmError>(),
                        Some(DrmError::Access(DrmAccessError {
                            source,
                            ..
                        })) if source.kind() == io::ErrorKind::PermissionDenied
                    ),
                    SwapBuffersError::ContextLost(err) => {
                        let test_failed = matches!(
                            err.downcast_ref::<DrmError>(),
                            Some(DrmError::TestFailed(_))
                        );
                        match context_lost_action(surface.context_lost_attempts) {
                            ContextLostAction::SurfaceResetReschedule => {
                                warn!(
                                    ?err,
                                    test_failed,
                                    ?dev_id,
                                    ?crtc,
                                    "context lost at frame submit; per-surface reset + fresh buffers (no connector blank)"
                                );
                                if let Err(reset_err) = surface
                                    .drm_output
                                    .with_compositor(|compositor| compositor.reset_state())
                                {
                                    warn!(
                                        ?reset_err,
                                        "per-surface reset_state failed at frame submit"
                                    );
                                }
                                surface.drm_output.reset_buffers();
                                surface.context_lost_attempts =
                                    surface.context_lost_attempts.saturating_add(1);
                                true
                            }
                            ContextLostAction::DeviceResetReschedule => {
                                error!(
                                    ?err,
                                    test_failed,
                                    ?dev_id,
                                    ?crtc,
                                    "context lost persists after surface reset; last-resort device reset (blank until next flip)"
                                );
                                surface.context_lost_attempts =
                                    surface.context_lost_attempts.saturating_add(1);
                                match device_backend.drm_output_manager.device_mut().reset_state() {
                                    Ok(()) => true,
                                    Err(reset_err) => {
                                        error!(
                                            ?reset_err,
                                            "device reset_state failed; exiting compositor cleanly so session can relaunch"
                                        );
                                        self.running.store(false, Ordering::SeqCst);
                                        false
                                    }
                                }
                            }
                            ContextLostAction::ExitClean => {
                                error!(
                                    ?err,
                                    test_failed,
                                    ?dev_id,
                                    ?crtc,
                                    "context lost persists after device reset; exiting compositor cleanly so session can relaunch"
                                );
                                surface.context_lost_attempts =
                                    surface.context_lost_attempts.saturating_add(1);
                                self.running.store(false, Ordering::SeqCst);
                                false
                            }
                        }
                    }
                }
            }
        };

        if schedule_render {
            // Park the repaint loop when the last frame was presented and
            // nothing happened since: the next commit/input wakes it via
            // `on_activity`. Errors and an active splash keep polling.
            let splash_active = self
                .backend_data
                .splash
                .as_ref()
                .is_some_and(|splash| splash.is_active());
            if presented && !should_schedule_next_frame(false, pending_activity || splash_active) {
                trace!(?crtc, "repaint loop parked after presented frame");
                return;
            }
            let next_frame_target = clock + frame_duration;

            // What are we trying to solve by introducing a delay here:
            //
            // Basically it is all about latency of client provided buffers.
            // A client driven by frame callbacks will wait for a frame callback
            // to repaint and submit a new buffer. As we send frame callbacks
            // as part of the repaint in the compositor the latency would always
            // be approx. 2 frames. By introducing a delay before we repaint in
            // the compositor we can reduce the latency to approx. 1 frame + the
            // remaining duration from the repaint to the next VBlank.
            //
            // With the delay it is also possible to further reduce latency if
            // the client is driven by presentation feedback. As the presentation
            // feedback is directly sent after a VBlank the client can submit a
            // new buffer during the repaint delay that can hit the very next
            // VBlank, thus reducing the potential latency to below one frame.
            //
            // Choosing a good delay is a topic on its own so we just implement
            // a simple strategy here. We just split the duration between two
            // VBlanks into two steps, one for the client repaint and one for the
            // compositor repaint. Theoretically the repaint in the compositor should
            // be faster so we give the client a bit more time to repaint. On a typical
            // modern system the repaint in the compositor should not take more than 2ms
            // so this should be safe for refresh rates up to at least 120 Hz. For 120 Hz
            // this results in approx. 3.33ms time for repainting in the compositor.
            // A too big delay could result in missing the next VBlank in the compositor.
            //
            // A more complete solution could work on a sliding window analyzing past repaints
            // and do some prediction for the next repaint.
            let repaint_delay = Duration::from_secs_f64(frame_duration.as_secs_f64() * 0.6f64);

            let timer = if surface
                .render_node
                .map(|render_node| render_node != self.backend_data.primary_gpu)
                .unwrap_or(true)
            {
                // However, if we need to do a copy, that might not be enough.
                // (And without actual comparison to previous frames we cannot really know.)
                // So lets ignore that in those cases to avoid thrashing performance.
                trace!("scheduling repaint timer immediately on {:?}", crtc);
                Timer::immediate()
            } else {
                trace!(
                    "scheduling repaint timer with delay {:?} on {:?}",
                    repaint_delay, crtc
                );
                Timer::from_duration(repaint_delay)
            };

            if let Err(err) = self.handle.insert_source(timer, move |_, _, data| {
                data.render(dev_id, Some(crtc), next_frame_target);
                TimeoutAction::Drop
            }) {
                warn!(
                    ?err,
                    ?dev_id,
                    ?crtc,
                    "failed to schedule repaint timer after vblank"
                );
            }
        }
    }

    // If crtc is `Some()`, render it, else render all crtcs
    fn render(&mut self, node: DrmNode, crtc: Option<crtc::Handle>, frame_target: Time<Monotonic>) {
        let device_backend = match self.backend_data.backends.get_mut(&node) {
            Some(backend) => backend,
            None => {
                error!("Trying to render on non-existent backend {}", node);
                return;
            }
        };

        if device_backend.device_inactive_excluded {
            return;
        }
        if let Some(crtc) = crtc {
            self.render_surface(node, crtc, frame_target);
        } else {
            let crtcs: Vec<_> = device_backend.surfaces.keys().copied().collect();
            for crtc in crtcs {
                self.render_surface(node, crtc, frame_target);
            }
        };
    }

    /// Render every output once: the activity wake-up that restarts the
    /// repaint loop after it parked on an idle output.
    fn render_all(&mut self) {
        let nodes: Vec<DrmNode> = self.backend_data.backends.keys().copied().collect();
        let now = self.clock.now();
        for node in nodes {
            self.render(node, None, now);
        }
    }

    fn render_surface(&mut self, node: DrmNode, crtc: crtc::Handle, frame_target: Time<Monotonic>) {
        profiling::scope!("render_surface", &format!("{crtc:?}"));

        let output = if let Some(output) = self.space.outputs().find(|o| {
            o.user_data().get::<UdevOutputId>()
                == Some(&UdevOutputId {
                    device_id: node,
                    crtc,
                })
        }) {
            output.clone()
        } else {
            // somehow we got called with an invalid output
            return;
        };

        self.pre_repaint(&output, frame_target);

        // Snapshot before borrowing `device`: at the DeviceInactive bound
        // this backend is excluded (not exited) when another backend is
        // truly active (success-activated or frame-committed since pause,
        // with a surface, not excluded, no failed activate pending).
        let session_paused = self.backend_data.session_paused;
        let has_other_active_backend = self.backend_data.backends.iter().any(|(n, b)| {
            *n != node
                && backend_is_active(
                    b.session_activated_ok,
                    b.last_success_frame,
                    !b.surfaces.is_empty(),
                    b.device_inactive_excluded,
                    b.activate_failed,
                )
        });

        let device = if let Some(device) = self.backend_data.backends.get_mut(&node) {
            device
        } else {
            return;
        };

        if device.device_inactive_excluded {
            return;
        }

        let surface = if let Some(surface) = device.surfaces.get_mut(&crtc) {
            surface
        } else {
            return;
        };

        // A queued frame owns the scanout until its vblank: rendering now
        // would overwrite it. Activity stays pending for frame_finish.
        if surface.frame_pending {
            return;
        }
        let pending_activity = std::mem::take(&mut surface.pending_activity);

        let start = Instant::now();

        // TODO get scale from the rendersurface when supporting HiDPI
        let frame = self
            .backend_data
            .pointer_image
            .get_image(1 /*scale*/, self.clock.now().into());

        let primary_gpu = self.backend_data.primary_gpu;
        let render_node = surface.render_node.unwrap_or(primary_gpu);
        let renderer_result = if primary_gpu == render_node {
            self.backend_data.gpus.single_renderer(&render_node)
        } else {
            let format = surface.drm_output.format();
            self.backend_data
                .gpus
                .renderer(&primary_gpu, &render_node, format)
        };
        let mut renderer = match renderer_result {
            Ok(renderer) => {
                // Acquire success ends the consecutive-acquire-failure run;
                // frame success below also resets both counters.
                surface.renderer_retry_attempts = 0;
                renderer
            }
            Err(err) => {
                let attempts = surface.renderer_retry_attempts;
                if renderer_retry_exhausted(attempts) {
                    error!(
                        ?err,
                        ?node,
                        ?crtc,
                        attempts,
                        "no renderer after renderer retry attempts; exiting compositor cleanly so session can relaunch"
                    );
                    surface.renderer_retry_attempts = attempts.saturating_add(1);
                    self.running.store(false, Ordering::SeqCst);
                } else {
                    warn!(
                        ?err,
                        ?node,
                        ?crtc,
                        attempts,
                        "no renderer available; scheduling retry"
                    );
                    surface.renderer_retry_attempts = attempts.saturating_add(1);
                    let refresh = output
                        .current_mode()
                        .map(|mode| mode.refresh)
                        .unwrap_or(60)
                        .max(1);
                    let next_frame_target =
                        frame_target + Duration::from_millis(1_000_000 / refresh as u64);
                    let timeout =
                        Duration::from(next_frame_target).saturating_sub(self.clock.now().into());
                    let timer = Timer::from_duration(timeout);
                    if let Err(timer_err) = self.handle.insert_source(timer, move |_, _, data| {
                        data.render(node, Some(crtc), next_frame_target);
                        TimeoutAction::Drop
                    }) {
                        warn!(
                            ?timer_err,
                            ?node,
                            ?crtc,
                            "failed to schedule renderer retry timer"
                        );
                    }
                }
                return;
            }
        };

        let pointer_images = &mut self.backend_data.pointer_images;
        let pointer_image = pointer_images
            .iter()
            .find_map(|(image, texture)| {
                if image == &frame {
                    Some(texture.clone())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| {
                let buffer = MemoryRenderBuffer::from_slice(
                    &frame.pixels_rgba,
                    Fourcc::Argb8888,
                    (frame.width as i32, frame.height as i32),
                    1,
                    Transform::Normal,
                    None,
                );
                pointer_images.push((frame, buffer.clone()));
                buffer
            });

        // Splash (M06/M07): same process/CRTC, drawn under everything.
        // A mapped toplevel / splash-done only pends the finish; the
        // splash ends after the first rendered client frame (below).
        // Polling here also drives the reschedule loop, no extra timer.
        let splash_buffer = {
            let first_mapped = self.space.elements().next().is_some();
            match self.backend_data.splash.as_mut() {
                Some(splash) if splash.is_active() => {
                    splash.update(first_mapped);
                    if splash.is_active() {
                        self.space.output_geometry(&output).and_then(|geo| {
                            splash.frame_buffer(geo.size.w.max(0) as u32, geo.size.h.max(0) as u32)
                        })
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };

        let result = render_surface(
            surface,
            &mut renderer,
            &self.space,
            &output,
            self.pointer.current_location(),
            &pointer_image,
            &mut self.backend_data.pointer_element,
            &self.dnd_icon,
            &mut self.cursor_status,
            self.show_window_preview,
            splash_buffer.as_ref(),
        );
        let reschedule = match result {
            Ok((has_rendered, has_client_elements, states)) => {
                // M07: finish the splash only now that a frame with
                // client elements rendered (queue_frame below in the
                // free fn already ran for it); the splash buffer was
                // still drawn underneath that frame.
                if has_rendered
                    && has_client_elements
                    && let Some(splash) = self.backend_data.splash.as_mut()
                {
                    splash.client_frame_presented();
                }
                reset_attempt_counters(
                    &mut surface.context_lost_attempts,
                    &mut surface.renderer_retry_attempts,
                );
                device.device_inactive_attempts = 0;
                // Successful render: backend recovered (see frame_finish).
                device.last_success_frame = true;
                device.activate_failed = false;
                let dmabuf_feedback = surface.dmabuf_feedback.clone();
                self.post_repaint(&output, frame_target, dmabuf_feedback, &states);
                // A queued frame is re-armed by its vblank; an empty one
                // only while activity (or the splash) needs another try.
                let splash_active = self
                    .backend_data
                    .splash
                    .as_ref()
                    .is_some_and(|splash| splash.is_active());
                !has_rendered
                    && should_schedule_next_frame(false, pending_activity || splash_active)
            }
            Err(err) => {
                warn!("Error during rendering: {:#?}", err);
                match err {
                    SwapBuffersError::AlreadySwapped => false,
                    SwapBuffersError::TemporaryFailure(err) => match err.downcast_ref::<DrmError>()
                    {
                        Some(DrmError::DeviceInactive) if session_paused => {
                            // Session paused (VT switch / suspend gap): the
                            // pending ActivateSession reactivates us, so keep
                            // rescheduling uncounted. When not paused the
                            // ladder below applies regardless of how this
                            // backend got here (failed activate, succeeded
                            // activate, or hotplug-initialised).
                            true
                        }
                        Some(DrmError::DeviceInactive) => {
                            let action = device_inactive_action(
                                device.device_inactive_attempts,
                                has_other_active_backend,
                                session_paused,
                            );
                            device.device_inactive_attempts =
                                device.device_inactive_attempts.saturating_add(1);
                            match action {
                                DeviceInactiveAction::Reschedule => {
                                    warn!(
                                        ?node,
                                        ?crtc,
                                        attempts = device.device_inactive_attempts,
                                        "DRM device inactive; bounded render retry"
                                    );
                                    true
                                }
                                DeviceInactiveAction::ExcludeBackend => {
                                    device.device_inactive_excluded = true;
                                    warn!(
                                        ?node,
                                        ?crtc,
                                        attempts = device.device_inactive_attempts,
                                        "DRM backend inactive at bound; excluded from render attempts, other backends continue"
                                    );
                                    false
                                }
                                DeviceInactiveAction::ExitClean => {
                                    device.device_inactive_excluded = true;
                                    error!(
                                        ?node,
                                        ?crtc,
                                        attempts = device.device_inactive_attempts,
                                        "DRM backend inactive at bound and no active backend remains; exiting compositor cleanly so session can relaunch"
                                    );
                                    self.running.store(false, Ordering::SeqCst);
                                    false
                                }
                            }
                        }
                        Some(DrmError::Access(DrmAccessError { source, .. })) => {
                            source.kind() == io::ErrorKind::PermissionDenied
                        }
                        _ => false,
                    },
                    SwapBuffersError::ContextLost(err) => {
                        let test_failed = matches!(
                            err.downcast_ref::<DrmError>(),
                            Some(DrmError::TestFailed(_))
                        );
                        match context_lost_action(surface.context_lost_attempts) {
                            // Step 1 (no blank): DrmCompositor::reset_state only re-syncs
                            // internal state with kernel CRTC state + recreates the mode
                            // blob; reset_buffers drops GBM swapchain buffers. Next frame
                            // commits CRTC+mode+connector+new fb atomically, so the panel
                            // never sees an intermediate blank commit. TestFailed usually
                            // means stale CRTC/connector bindings (resume/TTY switch):
                            // the re-sync picks up current kernel bindings.
                            ContextLostAction::SurfaceResetReschedule => {
                                warn!(
                                    ?err,
                                    test_failed,
                                    ?node,
                                    ?crtc,
                                    "context lost rendering; per-surface reset + fresh buffers (no connector blank)"
                                );
                                if let Err(reset_err) = surface
                                    .drm_output
                                    .with_compositor(|compositor| compositor.reset_state())
                                {
                                    warn!(?reset_err, "per-surface reset_state failed");
                                }
                                surface.drm_output.reset_buffers();
                                surface.context_lost_attempts =
                                    surface.context_lost_attempts.saturating_add(1);
                                true
                            }
                            // Step 2 (last resort, blanks): DrmDevice::reset_state disables
                            // all connectors/planes in a global commit. Only reached when
                            // the no-blank retry also lost context.
                            ContextLostAction::DeviceResetReschedule => {
                                error!(
                                    ?err,
                                    test_failed,
                                    ?node,
                                    ?crtc,
                                    "context lost persists after surface reset; last-resort device reset (blank until next flip)"
                                );
                                surface.context_lost_attempts =
                                    surface.context_lost_attempts.saturating_add(1);
                                match device.drm_output_manager.device_mut().reset_state() {
                                    Ok(()) => true,
                                    Err(reset_err) => {
                                        error!(
                                            ?reset_err,
                                            "device reset_state failed; exiting compositor cleanly so session can relaunch"
                                        );
                                        self.running.store(false, Ordering::SeqCst);
                                        false
                                    }
                                }
                            }
                            ContextLostAction::ExitClean => {
                                error!(
                                    ?err,
                                    test_failed,
                                    ?node,
                                    ?crtc,
                                    "context lost persists after device reset; exiting compositor cleanly so session can relaunch"
                                );
                                surface.context_lost_attempts =
                                    surface.context_lost_attempts.saturating_add(1);
                                self.running.store(false, Ordering::SeqCst);
                                false
                            }
                        }
                    }
                }
            }
        };

        if reschedule {
            let output_refresh = match output.current_mode() {
                Some(mode) => mode.refresh,
                None => return,
            };

            // If reschedule is true we either hit a temporary failure or more likely rendering
            // did not cause any damage on the output. In this case we just re-schedule a repaint
            // after approx. one frame to re-test for damage.
            let next_frame_target =
                frame_target + Duration::from_millis(1_000_000 / output_refresh as u64);
            let reschedule_timeout =
                Duration::from(next_frame_target).saturating_sub(self.clock.now().into());
            trace!(
                "reschedule repaint timer with delay {:?} on {:?}",
                reschedule_timeout, crtc,
            );
            let timer = Timer::from_duration(reschedule_timeout);
            if let Err(err) = self.handle.insert_source(timer, move |_, _, data| {
                data.render(node, Some(crtc), next_frame_target);
                TimeoutAction::Drop
            }) {
                warn!(?err, ?node, ?crtc, "failed to schedule repaint timer");
            }
        } else {
            let elapsed = start.elapsed();
            tracing::trace!(?elapsed, "rendered surface");
        }

        profiling::finish_frame!();
    }
}

#[allow(clippy::too_many_arguments)]
#[profiling::function]
fn render_surface<'a>(
    surface: &'a mut SurfaceData,
    renderer: &mut UdevRenderer<'a>,
    space: &Space<WindowElement>,
    output: &Output,
    pointer_location: Point<f64, Logical>,
    pointer_image: &MemoryRenderBuffer,
    pointer_element: &mut PointerElement,
    dnd_icon: &Option<DndIcon>,
    cursor_status: &mut CursorImageStatus,
    show_window_preview: bool,
    splash_buffer: Option<&MemoryRenderBuffer>,
) -> Result<(bool, bool, RenderElementStates), SwapBuffersError> {
    let output_geometry = match space.output_geometry(output) {
        Some(geometry) => geometry,
        None => {
            return Err(SwapBuffersError::TemporaryFailure(Box::new(
                io::Error::new(io::ErrorKind::InvalidInput, "output without geometry"),
            )));
        }
    };
    let scale = Scale::from(output.current_scale().fractional_scale());

    let mut custom_elements: Vec<CustomRenderElements<_>> = Vec::new();

    // Splash goes under the cursor and every client surface.
    if let Some(buffer) = splash_buffer
        && let Ok(element) = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            Point::<f64, Physical>::default(),
            buffer,
            None,
            None,
            None,
            Kind::Unspecified,
        )
    {
        custom_elements.push(element.into());
    }

    if output_geometry.to_f64().contains(pointer_location) {
        let cursor_hotspot = if let CursorImageStatus::Surface(surface) = cursor_status {
            compositor::with_states(surface, |states| {
                states
                    .data_map
                    .get::<Mutex<CursorImageAttributes>>()
                    .and_then(|attrs| attrs.lock().ok().map(|guard| guard.hotspot))
                    .unwrap_or_default()
            })
        } else {
            (0, 0).into()
        };
        let cursor_pos = pointer_location - output_geometry.loc.to_f64();

        // set cursor
        pointer_element.set_buffer(pointer_image.clone());

        // draw the cursor as relevant
        {
            // reset the cursor if the surface is no longer alive
            let mut reset = false;
            if let CursorImageStatus::Surface(ref surface) = *cursor_status {
                reset = !surface.alive();
            }
            if reset {
                *cursor_status = CursorImageStatus::default_named();
            }

            pointer_element.set_status(cursor_status.clone());
        }

        custom_elements.extend(
            pointer_element.render_elements(
                renderer,
                (cursor_pos - cursor_hotspot.to_f64())
                    .to_physical(scale)
                    .to_i32_round(),
                scale,
                1.0,
            ),
        );

        // draw the dnd icon if applicable
        {
            if let Some(icon) = dnd_icon.as_ref() {
                let dnd_icon_pos = (cursor_pos + icon.offset.to_f64())
                    .to_physical(scale)
                    .to_i32_round();
                if icon.surface.alive() {
                    custom_elements.extend(AsRenderElements::<UdevRenderer<'a>>::render_elements(
                        &SurfaceTree::from_surface(&icon.surface),
                        renderer,
                        dnd_icon_pos,
                        scale,
                        1.0,
                    ));
                }
            }
        }
    }

    #[cfg(feature = "debug")]
    if let Some(element) = surface.fps_element.as_mut() {
        element.update_fps(surface.fps.avg().round() as u32);
        surface.fps.tick();
        custom_elements.push(CustomRenderElements::Fps(element.clone()));
    }

    let (elements, clear_color) = output_elements(
        output,
        space,
        custom_elements,
        renderer,
        show_window_preview,
    );

    // M07: a frame counts as a presented desktop frame only when
    // it carries Space/Window (client) elements, not merely the
    // splash/pointer custom elements. Computed before render_frame
    // consumes the element list.
    let has_client_elements = elements.iter().any(|element| {
        matches!(
            element,
            OutputRenderElements::Space(_) | OutputRenderElements::Window(_)
        )
    });

    let frame_mode = if surface.disable_direct_scanout {
        FrameFlags::empty()
    } else {
        // Skip frames whose only change is a cursor-plane move: they do
        // not carry new content and would restart the VRR cycle. Only
        // effective when Smithay assigned the cursor to a HW cursor
        // plane; a software-rendered cursor damages the primary plane.
        FrameFlags::DEFAULT | FrameFlags::SKIP_CURSOR_ONLY_UPDATES
    };
    let (rendered, states) = surface
        .drm_output
        .render_frame(renderer, &elements, clear_color, frame_mode)
        .map(|render_frame_result| {
            #[cfg(feature = "renderer_sync")]
            if let PrimaryPlaneElement::Swapchain(element) = render_frame_result.primary_element {
                element.sync.wait();
            }
            (!render_frame_result.is_empty, render_frame_result.states)
        })
        .map_err(|err| match err {
            smithay::backend::drm::compositor::RenderFrameError::PrepareFrame(err) => {
                SwapBuffersError::from(err)
            }
            smithay::backend::drm::compositor::RenderFrameError::RenderFrame(
                OutputDamageTrackerError::Rendering(err),
            ) => SwapBuffersError::from(err),
            other => SwapBuffersError::TemporaryFailure(Box::new(io::Error::new(
                io::ErrorKind::Other,
                format!("unhandled render frame error: {other:?}"),
            ))),
        })?;

    update_primary_scanout_output(space, output, dnd_icon, cursor_status, &states);

    if rendered {
        let output_presentation_feedback = take_presentation_feedback(output, space, &states);
        surface
            .drm_output
            .queue_frame(Some(output_presentation_feedback))
            .map_err(Into::<SwapBuffersError>::into)?;
        surface.frame_pending = true;
    }

    Ok((rendered, has_client_elements, states))
}

#[cfg(test)]
mod resume_decision_tests {
    use super::{
        ActivateOutcome, ContextLostAction, DEVICE_INACTIVE_MAX_RENDERS, DeviceInactiveAction,
        RENDERER_RETRY_MAX_ATTEMPTS, activate_outcome, backend_is_active, context_lost_action,
        device_inactive_action, parse_virtual_size, pick_initial_mode, renderer_retry_exhausted,
        reset_attempt_counters,
    };

    #[test]
    fn virtual_size_parses_fb0_format() {
        assert_eq!(parse_virtual_size("1280,800"), Some((1280, 800)));
        assert_eq!(parse_virtual_size(" 1920,1080\n"), Some((1920, 1080)));
        assert_eq!(parse_virtual_size("1280x800"), None);
        assert_eq!(parse_virtual_size(""), None);
    }

    fn spec(width: i32, height: i32, refresh_mhz: i32, interlaced: bool) -> crate::ipc::ModeSpec {
        crate::ipc::ModeSpec {
            width,
            height,
            refresh_mhz,
            interlaced,
        }
    }

    #[test]
    fn activate_optimistic_success_skips_reset() {
        assert_eq!(activate_outcome(true, false), ActivateOutcome::Optimistic);
        assert_eq!(activate_outcome(true, true), ActivateOutcome::Optimistic);
    }

    #[test]
    fn activate_falls_back_to_reset_only_when_optimistic_fails() {
        assert_eq!(activate_outcome(false, true), ActivateOutcome::AfterReset);
        assert_eq!(activate_outcome(false, false), ActivateOutcome::Failed);
    }

    #[test]
    fn context_lost_ladder_is_bounded() {
        assert_eq!(
            context_lost_action(0),
            ContextLostAction::SurfaceResetReschedule
        );
        assert_eq!(
            context_lost_action(1),
            ContextLostAction::DeviceResetReschedule
        );
        assert_eq!(context_lost_action(2), ContextLostAction::ExitClean);
        assert_eq!(context_lost_action(u8::MAX), ContextLostAction::ExitClean);
    }

    #[test]
    fn renderer_retry_bound_is_two() {
        assert_eq!(RENDERER_RETRY_MAX_ATTEMPTS, 2);
        assert!(!renderer_retry_exhausted(0));
        assert!(!renderer_retry_exhausted(1));
        assert!(renderer_retry_exhausted(2));
        assert!(renderer_retry_exhausted(u8::MAX));
    }

    #[test]
    fn device_inactive_bounded_then_exclude_or_exit() {
        assert_eq!(DEVICE_INACTIVE_MAX_RENDERS, 3);
        // Below bound: reschedule regardless of other backends.
        assert_eq!(
            device_inactive_action(0, false, false),
            DeviceInactiveAction::Reschedule
        );
        assert_eq!(
            device_inactive_action(1, false, false),
            DeviceInactiveAction::Reschedule
        );
        assert_eq!(
            device_inactive_action(0, true, false),
            DeviceInactiveAction::Reschedule
        );
        assert_eq!(
            device_inactive_action(1, true, false),
            DeviceInactiveAction::Reschedule
        );
        // At bound (3rd consecutive render): exclude if another backend is
        // active, else clean exit so the session relaunches fresh.
        assert_eq!(
            device_inactive_action(2, true, false),
            DeviceInactiveAction::ExcludeBackend
        );
        assert_eq!(
            device_inactive_action(2, false, false),
            DeviceInactiveAction::ExitClean
        );
        assert_eq!(
            device_inactive_action(u8::MAX, true, false),
            DeviceInactiveAction::ExcludeBackend
        );
        assert_eq!(
            device_inactive_action(u8::MAX, false, false),
            DeviceInactiveAction::ExitClean
        );
    }

    #[test]
    fn device_inactive_paused_always_reschedules_uncounted() {
        // Paused (VT switch / suspend gap): pending ActivateSession
        // reactivates, so even at/over bound it must never exclude/exit.
        for prev in [0, 1, 2, u8::MAX] {
            for other_active in [false, true] {
                assert_eq!(
                    device_inactive_action(prev, other_active, true),
                    DeviceInactiveAction::Reschedule,
                    "paused prev={prev} other_active={other_active}"
                );
            }
        }
    }

    // backend_is_active(activated_ok, last_success_frame, has_surface,
    // excluded, activate_failed_pending)
    #[test]
    fn backend_activity_table() {
        // Active: success-activated with a surface, nothing pending.
        assert!(backend_is_active(true, false, true, false, false));
        // Active: failed activate but already committed a frame since
        // pause (recovered; activate_failed cleared on that frame).
        assert!(backend_is_active(false, true, true, false, false));
        // Headless secondary GPU: activate trivially Ok but zero surfaces
        // -> never active, must not suppress clean-exit of a failed
        // primary.
        assert!(!backend_is_active(true, false, false, false, false));
        assert!(!backend_is_active(true, true, false, false, false));
        // Failed activate, no frame yet: not active (still recovering).
        assert!(!backend_is_active(false, false, true, false, true));
        // Failed-activate pending overrides a stale success frame.
        assert!(!backend_is_active(false, true, true, false, true));
        assert!(!backend_is_active(true, true, true, false, true));
        // Excluded backend never counts active for a sibling.
        assert!(!backend_is_active(true, true, true, true, false));
        // Cold-boot / hotplug backend before its first frame: not yet
        // active (activate_failed default false, but activated_ok and
        // last_success_frame both false until it renders).
        assert!(!backend_is_active(false, false, true, false, false));
        // Nothing at all.
        assert!(!backend_is_active(false, false, false, true, true));
    }

    #[test]
    fn successful_frame_resets_both_attempt_counters() {
        let (mut context_lost, mut renderer_retry) = (2u8, 2u8);
        reset_attempt_counters(&mut context_lost, &mut renderer_retry);
        assert_eq!(context_lost, 0);
        assert_eq!(renderer_retry, 0);
    }

    #[test]
    fn initial_pick_saved_beats_current_and_preferred() {
        let modes = [
            spec(1920, 1080, 60_000, false),
            spec(2560, 1440, 60_000, false),
            spec(1280, 800, 75_000, false),
        ];
        // Saved 1440p wins even though the CRTC runs 800p now.
        assert_eq!(
            pick_initial_mode(&modes, Some(modes[1]), Some(modes[2]), 0, &[]),
            (1, "saved")
        );
    }

    #[test]
    fn initial_pick_current_beats_preferred_exact_then_size() {
        let modes = [
            spec(3840, 2160, 60_000, false), // EDID preferred
            spec(1280, 800, 60_000, false),
            spec(1280, 800, 75_000, false), // current exact
            spec(1280, 800, 120_000, true), // interlaced: never beats progressive
        ];
        assert_eq!(
            pick_initial_mode(&modes, None, Some(modes[2]), 0, &[]),
            (2, "current")
        );
        // Current refresh not advertised: highest progressive at size.
        assert_eq!(
            pick_initial_mode(&modes, None, Some(spec(1280, 800, 50_000, false)), 0, &[]),
            (2, "current")
        );
    }

    #[test]
    fn initial_pick_falls_back_to_auto() {
        let modes = [
            spec(1920, 1080, 60_000, false),
            spec(1280, 800, 75_000, false),
        ];
        assert_eq!(pick_initial_mode(&modes, None, None, 0, &[]), (0, "auto"));
        // Current size not advertised at all -> auto at preferred size.
        assert_eq!(
            pick_initial_mode(&modes, None, Some(spec(640, 480, 60_000, false)), 1, &[]),
            (1, "auto")
        );
        // Stale saved target not in the list -> current still applies.
        assert_eq!(
            pick_initial_mode(
                &modes,
                Some(spec(640, 480, 60_000, false)),
                Some(modes[1]),
                0,
                &[]
            ),
            (1, "current")
        );
    }

    #[test]
    fn initial_pick_auto_max_refresh_at_native() {
        // [1080p60 PREF, 1080p144, 1080p240] -> 240.
        let modes = [
            spec(1920, 1080, 60_000, false),
            spec(1920, 1080, 144_000, false),
            spec(1920, 1080, 240_000, false),
        ];
        assert_eq!(pick_initial_mode(&modes, None, None, 0, &[]), (2, "auto"));
        // Saved/current still beat auto (would pick 240).
        assert_eq!(
            pick_initial_mode(&modes, Some(modes[0]), None, 0, &[]),
            (0, "saved")
        );
        assert_eq!(
            pick_initial_mode(&modes, None, Some(modes[0]), 0, &[]),
            (0, "current")
        );
        // Interlaced 120i vs 60p at native -> 60p; 144p fixture mirrors ipc.
        let modes = [
            spec(1920, 1080, 60_000, false),
            spec(1920, 1080, 120_000, true),
            spec(1920, 1080, 144_000, false),
        ];
        assert_eq!(pick_initial_mode(&modes, None, None, 0, &[]), (2, "auto"));
        let modes = [
            spec(1920, 1080, 60_000, false),
            spec(1920, 1080, 120_000, true),
        ];
        assert_eq!(pick_initial_mode(&modes, None, None, 0, &[]), (0, "auto"));
        // Preferred size differs from max-refresh size: native size wins.
        let modes = [
            spec(2560, 1440, 60_000, false),
            spec(3840, 2160, 240_000, false),
            spec(2560, 1440, 144_000, false),
        ];
        assert_eq!(pick_initial_mode(&modes, None, None, 0, &[]), (2, "auto"));
    }

    #[test]
    fn initial_pick_auto_tie_breaks_and_edges() {
        // Refresh tie: preferred wins over earlier advertised.
        let modes = [
            spec(1920, 1080, 144_000, false),
            spec(1920, 1080, 60_000, false),
            spec(1920, 1080, 144_000, false),
        ];
        assert_eq!(pick_initial_mode(&modes, None, None, 2, &[]), (2, "auto"));
        // Refresh tie, neither tied mode preferred (PREF is 60p): lower pixel clock wins.
        let modes = [
            spec(1920, 1080, 144_000, false),
            spec(1920, 1080, 144_000, false),
            spec(1920, 1080, 60_000, false),
        ];
        assert_eq!(
            pick_initial_mode(&modes, None, None, 2, &[500_000, 300_000, 148_500]),
            (1, "auto")
        );
        // Only interlaced at native: still a usable auto pick (mirrors ipc).
        let modes = [spec(1920, 1080, 120_000, true)];
        assert_eq!(pick_initial_mode(&modes, None, None, 0, &[]), (0, "auto"));
        // Empty: dummy index 0 the caller skips (no modes to modeset).
        assert_eq!(pick_initial_mode(&[], None, None, 0, &[]), (0, "auto"));
    }
}

#[cfg(test)]
mod display_quality_tests {
    use super::{default_output_scale, pick_bpc};

    #[test]
    fn default_scale_table() {
        // (mode px, EDID mm) -> expected scale. Quarter steps, clamped
        // to [1.0, 2.0], nothing scaled at or below 120 DPI.
        let table = [
            ((1920, 1080), (521, 293), 1.0),  // 24" 1080p, ~94 DPI
            ((1920, 1080), (476, 268), 1.0),  // ~117 DPI: below the 120 cutoff
            ((2560, 1440), (597, 336), 1.0),  // 27" 1440p, ~109 DPI
            ((1920, 1080), (339, 189), 1.5),  // ~144 DPI -> 1.5
            ((3840, 2160), (597, 336), 1.75), // 27" 4K, ~163 DPI
            ((3840, 2160), (344, 194), 2.0),  // 15.6" 4K, ~283 DPI, clamped
            ((1366, 768), (300, 170), 1.0),   // small panel, ~115 DPI
        ];
        for ((width, height), (mm_w, mm_h), expected) in table {
            assert_eq!(
                default_output_scale((width, height), (mm_w, mm_h)),
                expected,
                "{width}x{height} at {mm_w}x{mm_h}mm"
            );
        }
    }

    #[test]
    fn default_scale_needs_edid_and_mode() {
        assert_eq!(default_output_scale((1920, 1080), (0, 0)), 1.0);
        assert_eq!(default_output_scale((1920, 1080), (521, 0)), 1.0);
        assert_eq!(default_output_scale((0, 0), (521, 293)), 1.0);
    }

    #[test]
    fn bpc_pick_table() {
        // Highest offered value at or below 10, never above it.
        let table: &[(&[u32], Option<u32>)] = &[
            (&[8, 10, 12, 16], Some(10)),
            (&[6, 8], Some(8)),
            (&[8], Some(8)),
            (&[6], Some(6)),
            (&[10, 12], Some(10)),
            (&[4, 6, 8], Some(8)),
            (&[12, 16], None),
            (&[12], None),
            (&[], None),
        ];
        for (offered, expected) in table {
            assert_eq!(pick_bpc(offered), *expected, "offered {offered:?}");
        }
    }
}
