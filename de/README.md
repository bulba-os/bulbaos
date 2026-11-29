# Bulba Desktop

Native GTK4/libadwaita desktop stack for BulbaOS, built into the Full image.

- `bulba-comp` — Rust + Smithay Wayland compositor with DRM/udev, libinput,
  xdg-shell, layer-shell, workspaces, focus, window controls and animations.
- `bulba-shell` — floating top bar, icon dock, workspace overview, Spotlight,
  calendar and control center.
- `bulba-settings` — libadwaita settings application.
- `bulba-palette` — wallpaper-derived color palette.
- `bulba-installer` — GTK4/libadwaita live installer.
- `bulba-oobe` / `bulba-oobe-apply` — localized first-boot setup.

The compositor is separate from the GTK shell: GTK renders the interface, while
Smithay owns DRM, input, surfaces and window management. No GNOME Shell, Mutter,
QML, Quickshell or Noctalia code is used; Noctalia is a visual reference only.

## Build

Cross-build against the Buildroot sysroot:

```sh
./scripts/build-de-target.sh
```

Host development build:

```sh
cd de
cargo build --release -p bulba-comp -p bulba-shell -p bulba-settings -p bulba-palette
cargo build --release -p bulba-installer -p bulba-oobe -p bulba-oobe-apply
```

## Session

`bulba-session` starts `bulba-comp`, waits for the Wayland socket, then starts
OOBE or the shell. DRM access goes through seatd. The live installer runs under
cage and is removed from the installed system.

## Tests

```sh
cd de
cargo test --release -p bulba-oobe -p bulba-oobe-apply -p bulba-installer
cargo clippy -p bulba-oobe -p bulba-oobe-apply -p bulba-installer --all-targets -- -D warnings
cargo fmt --check
```
