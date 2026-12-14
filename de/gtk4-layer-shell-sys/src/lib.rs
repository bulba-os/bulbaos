//! Minimal hand-written FFI bindings to [gtk4-layer-shell].
//!
//! The upstream project ships no Rust binding, so this crate declares the
//! handful of C entry points the shell needs. Constants and function
//! signatures follow `include/gtk4-layer-shell.h` from v1.3.0.
//!
//! [gtk4-layer-shell]: https://github.com/wmww/gtk4-layer-shell

use std::ffi::{c_char, c_int, CString};

use glib::translate::ToGlibPtr;
use gtk4::ffi::GtkWindow;
use gtk4::prelude::*;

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

#[link(name = "gtk4-layer-shell")]
extern "C" {
    fn gtk_layer_init_for_window(window: *mut GtkWindow);
    fn gtk_layer_is_supported() -> c_int;
    fn gtk_layer_get_protocol_version() -> u32;
    fn gtk_layer_set_anchor(window: *mut GtkWindow, edge: c_int, anchor: c_int);
    fn gtk_layer_set_exclusive_zone(window: *mut GtkWindow, exclusive_zone: c_int);
    fn gtk_layer_set_namespace(window: *mut GtkWindow, namespace: *const c_char);
    fn gtk_layer_set_keyboard_mode(window: *mut GtkWindow, mode: c_int);
}

fn window_ptr(window: &impl IsA<gtk4::Window>) -> *mut GtkWindow {
    window.upcast_ref::<gtk4::Window>().to_glib_none().0
}

/// Whether the Wayland compositor supports `zwlr_layer_shell_v1`.
pub fn is_supported() -> bool {
    unsafe { gtk_layer_is_supported() != 0 }
}

/// Version of `zwlr_layer_shell_v1` the compositor supports, 0 if absent.
pub fn get_protocol_version() -> u32 {
    unsafe { gtk_layer_get_protocol_version() }
}

/// Turn `window` into a layer surface. Must run before it is realized.
pub fn init_for_window(window: &impl IsA<gtk4::Window>) {
    unsafe { gtk_layer_init_for_window(window_ptr(window)) }
}

pub fn set_anchor(window: &impl IsA<gtk4::Window>, edge: Edge, anchor: bool) {
    unsafe { gtk_layer_set_anchor(window_ptr(window), edge as c_int, i32::from(anchor)) }
}

pub fn set_exclusive_zone(window: &impl IsA<gtk4::Window>, exclusive_zone: i32) {
    unsafe { gtk_layer_set_exclusive_zone(window_ptr(window), exclusive_zone) }
}

pub fn set_namespace(window: &impl IsA<gtk4::Window>, namespace: &str) {
    let Ok(namespace) = CString::new(namespace) else {
        return;
    };
    unsafe { gtk_layer_set_namespace(window_ptr(window), namespace.as_ptr()) }
}

pub fn set_keyboard_mode(window: &impl IsA<gtk4::Window>, mode: KeyboardMode) {
    unsafe { gtk_layer_set_keyboard_mode(window_ptr(window), mode as c_int) }
}
