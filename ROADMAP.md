# BulbaOS — 12 priority tracks

Status: P=planned, W=work in progress, D=done, X=not possible on x86 target.

| # | Track | Status | Notes |
|---|-------|--------|-------|
| 1 | Own Rust + Smithay compositor (no sway) | W | `de/bulba-comp` is a nested proof of concept; needs DRM/udev, libinput, Space, xdg-shell, layer-shell, focus, move/resize, workspaces, rounded corners, animations |
| 2 | Build the DE into the ISO | P | GTK4 + libadwaita + Rust target; shell/settings are host-only today |
| 3 | Atomic updates and rollback | P | UKI A/B, systemd-sysupdate, btrfs snapshots, signed updates |
| 4 | Installer hardening | P | LUKS, TPM, dual-boot/resize, recovery, Secure Boot enrollment |
| 5 | NetworkManager + Wi-Fi/Bluetooth control center | P | UI exists; target still uses systemd-networkd |
| 6 | Real compositor blur | P | Blur My Shell-style effect; GTK shell only has translucency |
| 7 | Gaming stack | P | Steam/Proton, 32-bit, gamescope, MangoHud, VKBasalt, FSR |
| 8 | GPU and compatibility | P | NVK, XWayland, printers, scanners, fingerprint, HDR/VRR/fractional scaling |
| 9 | Security | P | AppArmor/SELinux, firewall, sandbox, measured boot, audit |
| 10 | Accessibility, IME, notifications, portals | P | Needed for a real desktop |
| 11 | Performance | W | x86-64-v3, -O3/LTO, split Mesa, strip, kernel trim, zstd modules, zram |
| 12 | Apple Silicon | X | Needs a separate Asahi Linux port; x86_64 image cannot boot an M2 Air |

Current measurements: console 292 MB used, 9 services, load 0.08; sway 45.7 MB RSS; foot 11–14 MB. GTK shell is not in the ISO yet.
