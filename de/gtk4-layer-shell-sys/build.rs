fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Declared in both cases so `has_layer_shell` is a known cfg for rustc's
    // unexpected_cfgs lint whether or not the native library is present.
    println!("cargo:rustc-check-cfg=cfg(has_layer_shell)");

    // The upstream pkg-config module is gtk4-layer-shell-0 (src/meson.build
    // sets filebase = pkg_config_name). The library itself is
    // libgtk4-layer-shell, which lib.rs links by name.
    match pkg_config::Config::new().probe("gtk4-layer-shell-0") {
        Ok(_) => println!("cargo:rustc-cfg=has_layer_shell"),
        // A missing library is a supported build, not an error: lib.rs then
        // compiles stub bindings and host `cargo test` runs without it.
        Err(_) => println!(
            "cargo:warning=gtk4-layer-shell-0.pc not found: building stub bindings (layer shell disabled)"
        ),
    }
}
