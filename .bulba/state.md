# State

## Requirement: installed desktop starts on its own
- Satisfied. Evidence: `test/uefi-install.py --bootloader systemd-boot` → PASS on
  the final ISOs (checks `entry=0 cmdline=0 failed=0 session=0 seatd=0 nm=0
  wl=1 comp=0 shell=0 zen=0`).
- Mechanism: `overlay/usr/bin/bulba-session` retries `bulba-comp` (30 × 0.5 s)
  until a Wayland socket exists.
- Root cause of the earlier failure: cold-boot DRM-master race, proven by a
  restart-after-boot diagnostic that brought the compositor up with DRM mode
  1280x800, EGL, libinput and a Wayland socket, no panic.

## Requirement: btrfs subvolume layout on install
- Satisfied. Install test mounts `subvol=@root` and `subvol=@home` separately and
  asserts both `fstab` entries.

## Requirement: one progress bar on the boot splash
- Satisfied. `assets/boot-splash.bmp` is 1280×660 (logo + wordmark, no baked bar);
  `bulba-splash` draws the single animated bar.

## Requirement: filesystem choice justified by measurement
- Squashfs zstd-22/1 MiB: 1.58 GB, 10 215 IOPS cold 4K, p99 44 ms.
  EROFS zstd-19: 1.77 GB (+12%), 12 755 IOPS, p99 3.0 ms.
- Decision: live stays on squashfs; EROFS is a candidate only for the read-only
  base together with composefs. Recorded in `research/bulbaos-best-stack.md`.

## Requirement: release artifacts match the verified commit
- `bulbaos.iso` sha256 `8d96b17155e726c311e6a1f8ebaaa6f8260e7107bc71eb0eae7ac1046cb625c8`,
  1 636 366 336 B; `bulbaos-uefi.iso` sha256
  `43761e7b31718df2f2c78bbc615d7cc0cc27bc77515c50ea83ec4cc3bca7b919`,
  1 824 927 744 B; both built after `3c5c84c`.

## Open
- rEFInd install variant does not reach a login prompt: it starts the kernel with
  only `initrd=`, so `root=` is lost. Correct fix is booting a signed UKI from
  rEFInd. systemd-boot is the verified default.
- Real-hardware Secure Boot enrollment, NVK on RTX 50, black gap after DRM handoff.
