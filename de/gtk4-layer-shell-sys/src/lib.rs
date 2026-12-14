//! Minimal hand-written FFI bindings to [gtk4-layer-shell].
//!
//! The upstream project ships no Rust binding, so this crate declares the
//! handful of C entry points the shell needs. Constants and function
//! signatures follow `include/gtk4-layer-shell.h` from v1.3.0.
//!
//! When the native library is absent at build time (no
//! `gtk4-layer-shell-0.pc`) the crate compiles to stubs: [`is_supported`]
//! returns false and every setter is a no-op, so dependents still build and
//! test on hosts without the library.
//!
//! [gtk4-layer-shell]: https://github.com/wmww/gtk4-layer-shell

// Stub builds keep the public signatures, so their arguments go unused.
#![cfg_attr(not(has_layer_shell), allow(unused_variables))]

use gtk4::prelude::*;

#[cfg(has_layer_shell)]
use std::ffi::{c_char, c_int, CString};

#[cfg(has_layer_shell)]
use glib::translate::ToGlibPtr;

/// `GtkLayerShellEdge`: an edge of the output a surface can anchor to.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left = 0,
    Right = 1,
    Top = 2,
    Bottom = 3,
}

/// `GtkLayerShellKeyboardMode`: how much keyboard interactivity to request.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMode {
    None = 0,
    Exclusive = 1,
    OnDemand = 2,
}

#[cfg(has_layer_shell)]
#[link(name = "gtk4-layer-shell")]
extern "C" {
    fn gtk_layer_init_for_window(window: *mut gtk4::ffi::GtkWindow);
    fn gtk_layer_is_supported() -> c_int;
    fn gtk_layer_get_protocol_version() -> u32;
    fn gtk_layer_set_anchor(window: *mut gtk4::ffi::GtkWindow, edge: c_int, anchor: c_int);
    fn gtk_layer_set_exclusive_zone(window: *mut gtk4::ffi::GtkWindow, exclusive_zone: c_int);
    fn gtk_layer_set_monitor(
        window: *mut gtk4::ffi::GtkWindow,
        monitor: *mut gtk4::gdk::ffi::GdkMonitor,
    );
    fn gtk_layer_set_namespace(window: *mut gtk4::ffi::GtkWindow, namespace: *const c_char);
    fn gtk_layer_set_keyboard_mode(window: *mut gtk4::ffi::GtkWindow, mode: c_int);
}

#[cfg(has_layer_shell)]
fn window_ptr(window: &impl IsA<gtk4::Window>) -> *mut gtk4::ffi::GtkWindow {
    window.upcast_ref::<gtk4::Window>().to_glib_none().0
}

#[cfg(has_layer_shell)]
fn is_wayland_display() -> bool {
    // gdk4 0.7 does not expose GdkWaylandDisplay (no `wayland` bindings in
    // this workspace), so the runtime type name is the check. The C library
    // asserts GDK_IS_WAYLAND_DISPLAY and logs a CRITICAL before returning
    // false on anything else, so it must never see an X11 display.
    gtk4::gdk::Display::default()
        .map(|display| display.type_().name() == "GdkWaylandDisplay")
        .unwrap_or(false)
}

/// Whether the Wayland compositor supports `zwlr_layer_shell_v1`.
///
/// Returns false without calling the C library unless the default GDK
/// display is a Wayland display.
pub fn is_supported() -> bool {
    #[cfg(has_layer_shell)]
    {
        if !is_wayland_display() {
            return false;
        }
        unsafe { gtk_layer_is_supported() != 0 }
    }
    #[cfg(not(has_layer_shell))]
    {
        false
    }
}

/// Version of `zwlr_layer_shell_v1` the compositor supports, 0 if absent.
///
/// Like [`is_supported`], returns 0 without calling the C library on a
/// non-Wayland display.
pub fn get_protocol_version() -> u32 {
    #[cfg(has_layer_shell)]
    {
        if !is_wayland_display() {
            return 0;
        }
        unsafe { gtk_layer_get_protocol_version() }
    }
    #[cfg(not(has_layer_shell))]
    {
        0
    }
}

/// Turn `window` into a layer surface. Must run before it is realized.
pub fn init_for_window(window: &impl IsA<gtk4::Window>) {
    #[cfg(has_layer_shell)]
    unsafe {
        gtk_layer_init_for_window(window_ptr(window))
    }
}

pub fn set_anchor(window: &impl IsA<gtk4::Window>, edge: Edge, anchor: bool) {
    #[cfg(has_layer_shell)]
    unsafe {
        gtk_layer_set_anchor(window_ptr(window), edge as c_int, i32::from(anchor))
    }
}

pub fn set_exclusive_zone(window: &impl IsA<gtk4::Window>, exclusive_zone: i32) {
    #[cfg(has_layer_shell)]
    unsafe {
        gtk_layer_set_exclusive_zone(window_ptr(window), exclusive_zone)
    }
}

/// Pin the surface to `monitor`; a mapped window is remapped so it takes
/// effect (upstream `gtk_layer_set_monitor`).
pub fn set_monitor(window: &impl IsA<gtk4::Window>, monitor: &gtk4::gdk::Monitor) {
    #[cfg(has_layer_shell)]
    unsafe {
        gtk_layer_set_monitor(window_ptr(window), monitor.to_glib_none().0)
    }
}

pub fn set_namespace(window: &impl IsA<gtk4::Window>, namespace: &str) {
    #[cfg(has_layer_shell)]
    {
        let Ok(namespace) = CString::new(namespace) else {
            return;
        };
        unsafe { gtk_layer_set_namespace(window_ptr(window), namespace.as_ptr()) }
    }
}

pub fn set_keyboard_mode(window: &impl IsA<gtk4::Window>, mode: KeyboardMode) {
    #[cfg(has_layer_shell)]
    unsafe {
        gtk_layer_set_keyboard_mode(window_ptr(window), mode as c_int)
    }
}
