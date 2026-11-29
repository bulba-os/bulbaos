# bulba-boot

Minimal Rust UEFI boot-manager prototype for BulbaOS.

## Behavior

- Clears the screen through GOP and draws a centered orange rectangle on black.
- Prints `BulbaOS` through Simple Text Output.
- Opens the Simple File System protocol on the ESP containing this application.
- Picks the first regular `*.efi` entry in `\EFI\Linux`, excluding `bulbaos-recovery.efi`.
- If `\EFI\Linux\bulbaos-recovery.efi` exists, polls Simple Text Input for up to two seconds. Sustained `R`/`r` repeat events spanning about 1.5 seconds select recovery instead.
- Reads the selected PE/COFF image, calls UEFI `LoadImage` from that buffer, then `StartImage`.
- Uses no filesystem driver other than the firmware's Simple File System protocol. Hand-written `unsafe` code is limited to the `wcslen` shim required by `uefi` 0.41 under LTO.

## Build

Requires Rust 1.91 or newer (`uefi` 0.41.0); verified with Rust 1.100.0. The project-local Cargo config pins the installed `1.100.0-x86_64-unknown-linux-gnu` rustup toolchain so a system `/usr/bin/rustc` cannot shadow its UEFI standard library.

```sh
rustup target add x86_64-unknown-uefi
cargo build --target x86_64-unknown-uefi --release
cargo test --no-default-features --test logic
```

The EFI application is:

```text
target/x86_64-unknown-uefi/release/bulba-boot.efi
```

Release settings optimize for size, enable LTO, and strip symbols.

## Install on the ESP

Mount the existing FAT ESP at `/boot/efi`, then install this manager outside `\EFI\Linux` so it cannot select itself:

```sh
sudo mkdir -p /boot/efi/EFI/BulbaOS /boot/efi/EFI/Linux
sudo install -m 0644 target/x86_64-unknown-uefi/release/bulba-boot.efi \
  /boot/efi/EFI/BulbaOS/bulba-boot.efi
sudo install -m 0644 /path/to/bulbaos-kernel.efi \
  /boot/efi/EFI/Linux/bulbaos.efi
sudo install -m 0644 /path/to/bulbaos-recovery.efi \
  /boot/efi/EFI/Linux/bulbaos-recovery.efi
```

Run `\EFI\BulbaOS\bulba-boot.efi` from a UEFI shell. Alternatively, copy it to `\EFI\BOOT\BOOTX64.EFI` only if intentionally replacing the firmware's fallback boot application. This prototype does not create an NVRAM boot entry.

The kernel must be a PE/COFF EFI application, such as a Linux kernel with `CONFIG_EFI_STUB=y`. The manager and selected kernel must be on the same ESP.

## Not implemented

- Secure Boot signing, key enrollment, or a custom trust chain.
- A/B slot selection, attempt counters, or automatic rollback.
- NVRAM boot entries or persistent configuration.
- Animation, an interactive menu, themes, or kernel command-line/initrd loading.

## Prototype limits

Simple Text Input reports key events, not physical key-down/key-up state. The long-press check therefore uses firmware/keyboard auto-repeat: one tap is not enough, but firmware that emits no repeat events cannot confirm a hold. Exact hold detection would require a HID-style key-state interface.

`LoadImage` currently receives a buffer read from the ESP, so the selected image temporarily occupies both a read buffer and firmware-loaded memory. No hardware boot testing has been performed.
