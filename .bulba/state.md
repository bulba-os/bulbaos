# State

## Requirement: installed desktop starts on its own
- Satisfied. Evidence: `test/uefi-install.py --bootloader systemd-boot` → PASS,
  checks `wl=1 comp=0 shell=0 zen=0 failed=0 session=0 seatd=0 nm=0`.
- Mechanism: `overlay/usr/bin/bulba-session` retries `bulba-comp` (30 × 0.5 s)
  until a Wayland socket exists.
- Root cause of the earlier failure: cold-boot DRM-master race, proven by a
  restart-after-boot diagnostic on the installed image.

## Requirement: btrfs subvolume layout on install
- Satisfied. Evidence: install test mounts `subvol=@root` and `subvol=@home`
  separately and asserts both `fstab` entries.

## Requirement: one progress bar on the boot splash
- Satisfied. `assets/boot-splash.bmp` is 1280×660 (logo + wordmark, no baked bar);
  `bulba-splash` draws the single animated bar.

## Requirement: filesystem choice justified by measurement
- Squashfs zstd-22/1 MiB: 1.58 GB, 10 215 IOPS cold 4K, p99 44 ms.
  EROFS zstd-19: 1.77 GB (+12%), 12 755 IOPS, p99 3.0 ms.
- Decision: live stays on squashfs; EROFS is a candidate only for the read-only
  base together with composefs. Recorded in `research/bulbaos-best-stack.md`.

## Open
- rEFInd install variant: awaiting the current run.
- Real-hardware Secure Boot enrollment, NVK on RTX 50, black gap after DRM handoff.
