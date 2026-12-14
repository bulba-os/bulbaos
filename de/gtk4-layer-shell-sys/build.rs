fn main() {
    // The upstream pkg-config module is gtk4-layer-shell-0 (src/meson.build
    // sets filebase = pkg_config_name). The library itself is
    // libgtk4-layer-shell, which lib.rs links by name.
    pkg_config::Config::new()
        .probe("gtk4-layer-shell-0")
        .expect("gtk4-layer-shell-0.pc not found: point PKG_CONFIG_PATH at its pkgconfig dir");
}
