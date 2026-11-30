# BulbaOS — master task list

Status legend: DONE / WIP / TODO / BLOCKED.

## Artifact state

- DONE — live ISO boots in BIOS and UEFI, GTK installer runs, NetworkManager provides networking, UEFI install completes with systemd-boot by default or rEFInd selected in Advanced, and the installed system boots.
- DONE — installed graphical session starts `bulba-comp` + `bulba-shell` through seatd in QEMU with virtio-GPU.
- DONE — Minimal edition measured in QEMU: 67 MB idle RAM, 229 MB rootfs, 0 failed units, 19 MB bzImage.
- DONE — native Rust/Smithay compositor, GTK4 shell/settings/palette, GTK4 installer and localized OOBE are built into the Full target.
- DONE — Zen Browser and GTK3 runtime are included.
- DONE — Mesa NVK and Zink are built through tracked Buildroot patches; `libvulkan_nouveau.so` and the Nouveau ICD are present.
- DONE — proprietary NVIDIA 620.73.04 userspace is built. Kernel modules use NVIDIA's `kernel-open` sources by default for Turing and newer; the legacy proprietary kernel module is an explicit pre-Turing fallback. The Secure Boot scripts do not sign these modules with the BulbaOS db key. Real-GPU validation remains outstanding.
- DONE — PipeWire/WirePlumber audio stack, NetworkManager, seatd, real machine-id and logind.
- DONE — Booster 0.13 is packaged in Buildroot and generates installed initramfs; `booster-init` is static baseline x86-64 to avoid host ISA leakage. NVIDIA modules are included only when listed in `/etc/booster.yaml`; the default configuration does not include them.
- DONE — `bulb`/`bulb-dev` in Rust; deterministic `.bulb`, BLAKE3, ed25519 repositories, trust policy, fuzzy search, ratatui selection, converters, sandboxed recipes, binary cache, lockfile and subpackages. Install/remove transactions keep in-memory backups and offer best-effort rollback on errors; no persistent crash-recovery journal is implemented.
- DONE — recipe catalog contains 43 packages: 9 official and 34 community. All pin sources and declare SPDX licenses; 36 define a check phase.
- DONE — tracked Buildroot patches are applied by `make configure`; Linux/Buildroot sources and generated binaries are not stored in git.
- DONE — OOBE/installer security hardening: shared validation, private request handling, SHA512 password hashing, home mode 0700, unique machine-id, preflight before partitioning and mandatory UEFI boot-entry verification.
- DONE — `test/uefi-install.py` exercises live install and installed boot with persistent OVMF NVRAM.

## Remaining work

- WIP — full regression on real hardware: NVIDIA, laptop battery/suspend, Wi-Fi/Bluetooth, printers/scanners/cameras/fingerprint readers.
- TODO — measure and optimize installed boot time; remove unnecessary waits and trim units.
- TODO — UKI A/B (`bulbaos-a.efi`, `bulbaos-b.efi`), boot counting, health check and automatic rollback.
- TODO — recovery partition/menu and offline USB update bundle.
- TODO — graphical early-boot splash in Booster/Plymouth.
- TODO — migration assistant for Windows/macOS files, browser profiles and Steam libraries.
- TODO — install from Windows/macOS without USB; depends on recovery and A/B first.
- TODO — recipe syscall sandbox stronger than bwrap and CI scanners/license checks.
- TODO — wire `bulb update` and add a persistent package transaction journal with crash recovery; current rollback only covers the running install/remove transaction.
- TODO — verify generated EFI signatures and fail ISO/UKI builds when requested signing fails; current scripts only attempt signing.
- TODO — OEM program: per-device OOBE, signed drivers, fwupd and recovery on every unit.
- DEFERRED — Steam/Proton, 32-bit and gamescope, by user decision.
- DEFERRED — printers/scanners/cameras/fingerprints, by user decision.
- BLOCKED — real NVIDIA GPU test and real laptop suspend/battery test require physical hardware.
