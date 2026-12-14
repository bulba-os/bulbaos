# bulba-boot

Minimal Rust UEFI boot-manager prototype for BulbaOS, version 0.2.0.

## Behavior

- Clears the text console, draws the embedded Bulba logo (`assets/boot-splash.bmp`, decoded as uncompressed 24-bit BMP, scaled to fit and centred in the GOP mode) as the first GOP frame when GOP is available, falling back to a small orange GOP banner on decode or GOP failure, and renders a scrolling text menu.
- Discovers regular `*.efi` files in `\EFI\Linux`, skips hidden files and `bulba-boot.efi`, prefers `bulbaos.efi` or `bulbaos-live.efi`, sorts the rest case-insensitively, and puts `bulbaos-recovery.efi` last.
- Auto-boots the first entry after 1.2 seconds (1200 ms). Any key cancels the timeout. Up/Down, Home/End, and Enter navigate the menu.
- Holding `R`/`r` with firmware auto-repeat for about 1.5 seconds selects recovery. A recovery scan-code key selects it immediately.
- Loads the selected PE/COFF image through its full UEFI device path, then calls `StartImage`.
- Accepts an optional same-stem `.initrd` sidecar for raw Linux EFI-stub kernels. The file must be a non-empty regular file. The loader passes its absolute ESP path through the kernel's `initrd=` option.
- Returns failed load/start attempts to the menu with the timeout disabled, so a broken normal kernel does not cause a boot loop and recovery remains selectable.
- Uses no filesystem driver other than the firmware's Simple File System protocol. Hand-written `unsafe` code is limited to the `wcslen` shim and setting `LoadedImage` load options.

## Build

Requires Rust 1.91 or newer (`uefi` 0.41.0); verified with Rust 1.100.0. The project-local Cargo config pins the installed `1.100.0-x86_64-unknown-linux-gnu` rustup toolchain so a system `/usr/bin/rustc` cannot shadow its UEFI standard library.

```sh
rustup target add x86_64-unknown-uefi
cargo build --locked --target x86_64-unknown-uefi --release --features bin
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --target x86_64-unknown-uefi --features bin -- -D warnings
cargo test
```

Host tests and host Clippy use the default feature set. The UEFI build and UEFI Clippy commands enable `bin`.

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
sudo install -m 0644 /path/to/bulbaos.efi \
  /boot/efi/EFI/Linux/bulbaos.efi
sudo install -m 0644 /path/to/bulbaos-recovery.efi \
  /boot/efi/EFI/Linux/bulbaos-recovery.efi
```

For a raw EFI-stub kernel with a usable built-in command line, an optional initramfs sidecar uses the same stem:

```sh
sudo install -m 0644 /path/to/initramfs.img \
  /boot/efi/EFI/Linux/bulbaos.initrd
```

A UKI should embed its initramfs. Do not add a UKI `.initrd` sidecar: systemd-stub can replace its embedded command line with loader-supplied options when Secure Boot is off, and ignores those options when Secure Boot is on.

Run `\EFI\BulbaOS\bulba-boot.efi` from a UEFI shell. Alternatively, copy it to `\EFI\BOOT\BOOTX64.EFI` only if intentionally replacing the firmware's fallback boot application. This prototype does not create an NVRAM boot entry.

The BulbaOS installer automates the fallback path: `bulba-install --bootloader bulba-boot` copies the signed `bulba-boot.efi` from the live medium to `\EFI\BOOT\BOOTX64.EFI` on the installed ESP (no `loader.conf` entries; the manager enumerates `\EFI\Linux` itself) and creates the `BulbaOS` NVRAM entry pointing at it, failing the install if that entry cannot be created.

The manager and selected kernel must be on the same ESP. The kernel must be a PE/COFF EFI application, such as a Linux kernel with `CONFIG_EFI_STUB=y` or a UKI.

## Live/installed integration checklist

1. Build with `--locked --release --features bin` and stage `bulba-boot.efi` under `\EFI\BulbaOS`.
2. For BulbaOS, build a UKI with `root=LABEL=BULBAOS-ROOT`, the installed Booster initramfs embedded, and the matching kernel release. Stage it as `\EFI\Linux\bulbaos.efi`.
3. Build or stage a recovery UKI as `\EFI\Linux\bulbaos-recovery.efi`. Its command line must select the intended recovery behavior.
4. If Secure Boot is enabled, sign the manager and every kernel/UKI with a key trusted by the firmware, or boot the manager through a correctly configured shim chain.
5. Create an NVRAM entry with `efibootmgr` pointing to `\EFI\BulbaOS\bulba-boot.efi`, or deliberately install it as the fallback loader.
6. Verify the 1.2-second (1200 ms) default boot, menu navigation, held-`R` recovery, missing/corrupt image errors, recovery selection after a failed normal boot, and the installed root/initramfs on the target firmware and hardware.

## Not implemented

- Secure Boot signing, key enrollment, or a custom trust chain.
- A/B slot selection, attempt counters, or automatic rollback.
- NVRAM boot entries or persistent configuration.
- Kernel command-line editing, UKI profile selection, or a LoadFile2 initramfs protocol.
- Animation, themes, or exact physical key-down/key-up detection.

## Prototype limits

Simple Text Input reports key events, not physical key-down/key-up state. The long-press check therefore uses firmware/keyboard auto-repeat: one tap is not enough, but firmware that emits no repeat events cannot confirm a hold. Exact hold detection would require a HID-style key-state interface.

The optional `.initrd` path is loaded by the Linux EFI stub, not by this manager. The manager validates the sidecar before `StartImage`, but cannot report errors that occur later inside the kernel stub. Use an embedded UKI initramfs for the installed BulbaOS path.

No hardware boot testing has been performed.
