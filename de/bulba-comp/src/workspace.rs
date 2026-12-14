use std::cell::{RefCell, RefMut};

use smithay::{
    desktop::{WindowSurface, space::SpaceElement},
    input::pointer::MotionEvent,
    utils::{IsAlive, Logical, Point, SERIAL_COUNTER},
};

use crate::{
    AnvilState,
    focus::KeyboardFocusTarget,
    shell::{FullscreenSurface, WindowElement, place_new_window},
    state::Backend,
};

// ponytail: four fixed workspaces match the shell dots; make the count dynamic if demand appears.
pub const WORKSPACE_COUNT: usize = 4;

/// What a toplevel's app_id means to the workspace manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowRole {
    /// The desktop shell (bulba-shell).
    Shell,
    /// Everything else.
    Normal,
}

impl WindowRole {
    /// Shell surfaces stay mapped while the active workspace changes.
    pub fn is_sticky(self) -> bool {
        matches!(self, WindowRole::Shell)
    }
}

/// Single source of truth for the app_id -> role policy. Sticky is a
/// property of the role, not a string compare repeated at each call site.
pub fn classify_window_role(app_id: Option<&str>) -> WindowRole {
    match app_id {
        Some("org.bulbaos.Shell") => WindowRole::Shell,
        _ => WindowRole::Normal,
    }
}

#[derive(Debug, Default)]
pub struct WorkspaceState {
    pub index: Option<usize>,
    pub location: Option<Point<i32, Logical>>,
}

impl WindowElement {
    pub fn workspace_state(&self) -> RefMut<'_, WorkspaceState> {
        self.user_data()
            .insert_if_missing(|| RefCell::new(WorkspaceState::default()));
        self.user_data()
            .get::<RefCell<WorkspaceState>>()
            .unwrap()
            .borrow_mut()
    }

    pub fn workspace(&self) -> Option<usize> {
        self.workspace_state().index
    }

    pub fn set_workspace(&self, index: Option<usize>) {
        self.workspace_state().index = index;
    }

    /// Sticky windows belong to no workspace and stay mapped while the
    /// active workspace changes. `classify_window_role` decides which
    /// app_ids are marked sticky when they map.
    pub fn is_sticky(&self) -> bool {
        self.workspace().is_none()
    }

    pub fn saved_location(&self) -> Option<Point<i32, Logical>> {
        self.workspace_state().location
    }

    pub fn save_location(&self, location: Point<i32, Logical>) {
        self.workspace_state().location = Some(location);
    }
}

impl<BackendData: Backend> AnvilState<BackendData> {
    pub fn workspace_status(&self) -> String {
        format!(
            "workspace {} {WORKSPACE_COUNT}\n",
            self.active_workspace + 1
        )
    }

    pub fn track_window(&mut self, window: &WindowElement, sticky: bool) {
        self.workspace_windows.retain(|tracked| tracked.alive());
        window.set_workspace((!sticky).then_some(self.active_workspace));
        self.workspace_windows.push(window.clone());
    }

    pub fn map_window(&mut self, window: &WindowElement, activate: bool) {
        if self.space.element_location(window).is_some()
            || (!window.is_sticky() && window.workspace() != Some(self.active_workspace))
        {
            return;
        }
        if let Some(location) = window.saved_location() {
            self.space.map_element(window.clone(), location, activate);
        } else {
            place_new_window(
                &mut self.space,
                self.pointer.current_location(),
                window,
                activate,
            );
        }
    }

    pub fn switch_workspace(&mut self, index: usize) -> bool {
        if index >= WORKSPACE_COUNT || index == self.active_workspace {
            return index < WORKSPACE_COUNT;
        }

        self.workspace_windows.retain(|window| window.alive());
        let windows = self.workspace_windows.clone();
        let serial = SERIAL_COUNTER.next_serial();
        if let Some(keyboard) = self.seat.get_keyboard() {
            keyboard.set_focus(self, None, serial);
        }

        for output in self.space.outputs().cloned().collect::<Vec<_>>() {
            let Some(fullscreen) = output
                .user_data()
                .get::<FullscreenSurface>()
                .and_then(|fullscreen| fullscreen.get())
            else {
                continue;
            };
            if fullscreen.is_sticky() || fullscreen.workspace() == Some(index) {
                continue;
            }
            if let Some(surface) = fullscreen.0.toplevel() {
                surface.with_pending_state(|state| {
                    state.states.unset(
                        smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State::Fullscreen,
                    );
                    state.size = None;
                    state.fullscreen_output = None;
                });
                surface.send_configure();
            }
            if let Some(fullscreen) = output.user_data().get::<FullscreenSurface>() {
                fullscreen.clear();
            }
            self.backend_data.reset_buffers(&output);
        }

        for window in &windows {
            if window.is_sticky() || window.workspace() != Some(self.active_workspace) {
                continue;
            }
            if let Some(location) = self.space.element_location(window) {
                window.save_location(location);
                window.set_activate(false);
                self.space.unmap_elem(window);
            }
        }

        self.active_workspace = index;
        let mut focus = None;
        for window in &windows {
            if window.workspace() != Some(index) {
                continue;
            }
            self.map_window(window, false);
            if focus.is_none() {
                focus = Some(window.clone());
            }
        }

        if let Some(window) = focus {
            self.space.raise_element(&window, true);
            if let Some(keyboard) = self.seat.get_keyboard() {
                keyboard.set_focus(self, Some(window.into()), serial);
            }
        }

        let pointer = self.pointer.clone();
        let location = pointer.current_location();
        let under = self.surface_under(location);
        pointer.motion(
            self,
            under,
            &MotionEvent {
                location,
                serial: SERIAL_COUNTER.next_serial(),
                time: smithay::backend::input::InputTime::now(),
            },
        );
        pointer.frame(self);

        for output in self.space.outputs() {
            self.backend_data.reset_buffers(output);
        }
        true
    }

    pub fn close_focused_window(&self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let Some(KeyboardFocusTarget::Window(window)) = keyboard.current_focus() else {
            return;
        };
        match window.underlying_surface() {
            WindowSurface::Wayland(surface) => surface.send_close(),
            #[cfg(feature = "xwayland")]
            WindowSurface::X11(surface) => {
                let _ = surface.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{WindowRole, classify_window_role};

    #[test]
    fn classify_window_role_table() {
        let cases: &[(Option<&str>, WindowRole, bool)] = &[
            (Some("org.bulbaos.Shell"), WindowRole::Shell, true),
            (Some("org.bulbaos.Launcher"), WindowRole::Normal, false),
            (Some("org.bulbaos.Center"), WindowRole::Normal, false),
            (Some("org.bulbaos.Hello"), WindowRole::Normal, false),
            // Exact match only: no prefix or suffix matching.
            (Some("org.bulbaos.Shell.Extra"), WindowRole::Normal, false),
            (Some("org.bulbaos"), WindowRole::Normal, false),
            (Some(""), WindowRole::Normal, false),
            (None, WindowRole::Normal, false),
        ];
        for &(app_id, role, sticky) in cases {
            assert_eq!(classify_window_role(app_id), role, "app_id {app_id:?}");
            assert_eq!(
                classify_window_role(app_id).is_sticky(),
                sticky,
                "app_id {app_id:?}"
            );
        }
    }
}
