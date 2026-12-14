# BulbaOS boot time

## Scope and method

Measured on 2026-11-29 with the Buildroot target's systemd 258.12 and the
BulbaOS 7.3.6 kernel. QEMU used KVM, 2 vCPUs, 2 GiB RAM, a writable snapshot,
and no initramfs. The test kernel command line was:

```text
root=/dev/vda rw console=ttyS0,115200
```

The installed-system command line in `installer/bulba-install.sh` was inspected
but not changed. It already contains `quiet loglevel=3`, `console=tty0`,
`console=ttyS0,115200`, `zswap.enabled=0`, and no unit-selection argument that
forces a wait service.

`systemd-analyze` was rebuilt into the target before measurement. Baseline and
final images were packaged from the same Buildroot target tree. The primary
A/B table is five interleaved baseline/final boots; p95 is the nearest-rank
value for five samples. QEMU prompt time is measured to the serial shell prompt,
not to a graphical frame.

The existing `build/instdisk.img` reached its login prompt in 8.763 s, but it
predates the current target and does not contain `systemd-analyze`, so it is not
used as the baseline.

## Measured result

| Metric | Baseline median | Baseline p95 | Final median | Final p95 | Median change |
|---|---:|---:|---:|---:|---:|
| `systemd-analyze` total | 3.755 s | 3.819 s | 3.472 s | 3.498 s | **-283 ms (-7.5%)** |
| Userspace | 2.976 s | 2.983 s | 2.660 s | 2.682 s | **-316 ms (-10.6%)** |
| `graphical.target` | 2.783 s | 2.851 s | 2.397 s | 2.405 s | **-386 ms (-13.9%)** |
| QEMU serial prompt | 5497 ms | 5525 ms | 5137 ms | 5189 ms | **-360 ms (-6.5%)** |
| Kernel | 800 ms | 835 ms | 810 ms | 838 ms | +10 ms (noise) |

A separate three-boot check of the final packaged image reported total startup
of 3.491, 3.556, and 3.531 s (median 3.531 s), `graphical.target` at 2.389,
2.481, and 2.459 s (median 2.459 s), and zero failed units. This is slightly
slower than the interleaved final image but still faster than the interleaved
baseline.

Baseline blame leaders were `dev-vda.device` (1.258 s), `bulba-zram` (992 ms),
`dbus` (980 ms), `bulba-sleep` (603 ms), `bulba-virtio-net` (599 ms),
`systemd-logind` (521 ms), and `systemd-udev-trigger` (393 ms). Final leaders
were `dev-vda.device` (854 ms), `bulba-zram` (464 ms), `dbus` (397 ms),
`systemd-udev-trigger` (384 ms), and `NetworkManager` (293 ms).

The remaining final critical chain is:

```text
graphical.target -> multi-user.target -> getty.target
-> serial-getty@ttyS0 -> systemd-user-sessions -> network.target
-> NetworkManager -> dbus -> basic.target -> sockets.target
-> systemd-logind-varlink.socket -> sysinit.target
-> systemd-vconsole-setup -> systemd-journald.socket
```

## Changes

### 1. Remove redundant `bulba-virtio-net.service`

Deleted `overlay/etc/systemd/system/bulba-virtio-net.service`. Buildroot's
preset generated its enablement link, so a clean build no longer creates it.

The unit scanned `/lib/modules` and ran `insmod` after udev settle, immediately
before NetworkManager. `virtio_net` is already loaded early by
`overlay/etc/modules-load.d/90-bulba-net.conf`; udev and NetworkManager handle
module aliases for other virtio network drivers.

- Isolated measurement: median total 3.633 s versus 3.748 s baseline
  (-115 ms); p95 3.691 s versus 3.827 s.
- Expected saving: about 0.1 s, plus less early I/O and CPU contention.
- Risk: `failover` and `net_failover` are no longer explicitly preloaded. They
  remain available through normal module alias loading; NIC failover hardware
  still needs real-machine validation.
- Rollback: restore the unit from git and run `systemctl enable
  bulba-virtio-net.service`, then rebuild/reinstall the rootfs.

### 2. Remove the boot-time `systemctl daemon-reload` from `bulba-sleep`

`overlay/usr/bin/bulba-sleep` still writes the battery-aware
`/etc/systemd/sleep.conf.d/99-bulba-local.conf`. It no longer reloads the manager
while booting; systemd reads sleep configuration when suspend starts.

- The service fell from 603 ms in baseline blame to below the final top 20.
- Combined with the virtio removal, the non-interleaved isolated set had a
  3.484 s median; the interleaved A/B above confirms the combined win.
- Expected saving: roughly 0.2-0.3 s combined with change 1.
- Risk: no boot-path behavior change. Suspend/hibernate behavior itself was not
  re-benchmarked.
- Rollback: restore the `systemctl daemon-reload` line in `bulba-sleep`.

### 3. Make udev settle and wait-online services opt-in

Added `[Unit]` drop-ins:

- `systemd-udev-settle.service.d/10-bulba.conf`
- `NetworkManager-wait-online.service.d/10-bulba.conf`
- `systemd-networkd-wait-online.service.d/10-bulba.conf`

The settle drop-in requires `/etc/bulba/use-udev-settle`. Both wait-online
drop-ins require `/etc/bulba/use-network-online`. Without those files, the
services are skipped even if another unit pulls them in.

No current default unit wants `network-online.target`. The remaining
`After=systemd-udev-settle.service` edges in onboarding and seatd are ordering
only; `After=` does not pull a unit into the transaction. All three services
were inactive before and after, so the measured current saving is **0 ms**.
This change prevents a future dependency from accidentally adding a wait.

- Risk: a future legacy consumer that truly requires settled devices or a fully
  configured network must opt in explicitly.
- Rollback: `touch /etc/bulba/use-udev-settle` and/or
  `touch /etc/bulba/use-network-online`, or remove the drop-ins.

### 4. Replace networkd `/dev/null` wants-links with opt-in drop-ins

Removed the existing tracked links:

- `multi-user.target.wants/systemd-networkd.service -> /dev/null`
- `sockets.target.wants/systemd-networkd.socket -> /dev/null`

Added `ConditionPathExists=/etc/bulba/use-networkd` drop-ins for both the
service and socket. NetworkManager is the active network manager;
`systemd-resolved` remains enabled. Networkd was inactive before and after, so
the measured saving is **0 ms**.

- Risk: systems intending to switch to networkd must opt in and provide network
  configuration.
- Rollback: `touch /etc/bulba/use-networkd`, or restore the previous links.

### 5. Add `scripts/measure-boot.sh`

Post-build installs it as `/usr/bin/measure-boot`. It writes a timestamped
`systemd-analyze`, `blame`, `critical-chain`, and `systemctl --failed` report to
`/var/log/bulba-boot.txt`. Missing tools are reported without aborting the
remaining sections. `BULBA_BOOT_LOG` overrides the destination for testing.

- Boot-time effect: none; it runs only when invoked.
- Risk: it must run as root to use the default log path.
- Rollback: remove the script and its post-build install line.

## Enabled-unit audit

The final target has these enabled unit files:

| Unit | Boot effect and decision |
|---|---|
| `bulba-battery.service` | Oneshot; skipped without `BAT*`. Keep charge-limit policy. |
| `bulba-hw.service` | Oneshot after `multi-user.target`; does not hold the target. Keep hardware profile generation. |
| `bulba-onboarding.service` | GPU/first-run conditional; the installer removes its enablement for installed systems. Keep for live/first boot. |
| `bulba-power.service` | Oneshot after sysinit; applies CPU/GPU/power policy. Keep. |
| `bulba-session.service` | Required Wayland session. Keep. |
| `bulba-sleep.service` | Oneshot; keep, with the redundant reload removed. |
| `bulba-zram.service` | Oneshot; keep swap setup. Early-start experiment was rejected below. |
| `getty@.service` | Instances `getty@tty1` and `getty@ttyS0` remain. Keep local login and serial recovery. |
| `NetworkManager.service` | Active network manager. Keep; wait-online is opt-in. |
| `nvidia-persistenced.service` | Requires `/dev/nvidiactl`; skipped without NVIDIA. Keep. |
| `nvidia-powerd.service` | Requires `/dev/nvidiactl`; skipped without NVIDIA. Keep. |
| `scx_lavd.service` | Requires `/sys/kernel/sched_ext`; simple service, no boot wait. Keep. |
| `seatd.service` | Required seat management for Wayland. Keep. |
| `systemd-resolved.service` | DNS resolver. Keep. |
| `bulba-theme.timer` | First trigger is `OnBootSec=1min`; no boot wait. Keep. |

Static or transitively required units reviewed and kept:

- `dbus.service`, `systemd-udevd.service`, `systemd-udev-trigger.service`,
  `systemd-journald.service`, journal flush/catalog, `systemd-logind.service`,
  `systemd-user-sessions.service`, and `systemd-modules-load.service`.
- `systemd-timesyncd.service` remains enabled for time synchronization.
- `systemd-boot-random-seed.service` remains EFI-gated; disabling entropy
  seeding was not justified.
- `systemd-udev-settle`, both wait-online services, and networkd service/socket
  are inactive under the new opt-in conditions.
- `bluetooth.service` is installed but disabled. ModemManager is not installed.
- No `systemd-random-seed.service`, SCSI wait unit, or tty2-tty6 getty is present
  in this target.
- `auditd` is not enabled in this Buildroot configuration.

## Rejected experiments

### Early zram with `DefaultDependencies=no`

Tried starting zram immediately after `systemd-modules-load` while preserving
shutdown ordering. Four boots had a 3.749 s median versus 3.748 s baseline, and
the tail was worse. Reverted; there was no defensible median win.

### Remove `network.target` ordering from `systemd-user-sessions`

Tried an `After=` reset drop-in. Systemd dependency lists are additive, so the
vendor `After=network.target` edge remained and the critical chain did not
change. Reverted rather than shadowing the whole vendor unit for a small gain.

### Drop more gettys or disable required services

No tty2-tty6 gettys exist. `ttyS0` is the kernel serial console and recovery
path; `tty1` is the local login/fallback path. D-Bus, udevd, journald, seatd, and
`bulba-session` are required and were not masked.

## Verification

```sh
sh -n scripts/measure-boot.sh scripts/post-build.sh overlay/usr/bin/bulba-sleep
systemd-analyze --man=no verify --root=buildroot/output/target \
  systemd-udev-settle.service NetworkManager-wait-online.service \
  systemd-networkd-wait-online.service systemd-networkd.service \
  systemd-networkd.socket bulba-sleep.service bulba-zram.service \
  seatd.service bulba-session.service
```

The measurement script was also run with systemd tools absent; it wrote the
fallback messages and exited successfully. In QEMU, `measure-boot` produced an
81-line `/var/log/bulba-boot.txt`, `systemctl --failed` reported zero loaded
units, and all three wait services plus networkd service/socket were inactive.

A full Buildroot world rebuild was not used for the final timing image: the
rootfs target attempted to rebuild host LLVM and reached the 30-minute command
limit. Systemd itself was reconfigured with `analyze=true`, and the current
target tree was packaged directly for QEMU. The full-world build remains a
release-gate check.

## Still unmeasured

- End-to-end UEFI firmware plus systemd-boot timing after these changes. The
  available installed disk is stale and lacks `systemd-analyze`.
- Booster/initramfs boots; this measurement intentionally used no initramfs.
- Real NVIDIA/AMD/Intel GPUs, NVMe/Btrfs installed roots, Wi-Fi/Bluetooth, and
  battery-backed hardware.
- Live ISO/first-run onboarding with a real `/dev/dri/card0`.
- Suspend/hibernate timing and real-laptop power behavior.

## Boot timeline measurement (M08 harness, 2026-12-13)

Harness: `test/boot-timeline.py`. It boots an ISO in QEMU with the
`test/uefi-install.py` display config (`-vga virtio -display
egl-headless,gl=on`, OVMF pflash with a copied VARS file) plus a unix
monitor socket, and captures monitor `screendump` PPM frames from launch
(100 ms scheduled cadence to the first non-pure-black frame, then 250 ms,
overhead-compensated; achieved mean 0.249-0.250 s, max 0.261 s on the
current runs below). Mechanism proof on this host: screendump captured the firmware
frame and the bulba-boot logo frame (1280x800, black fraction 0.9515,
unique colours 306 in a 96x60 downscale, palette matching
`assets/boot-splash.bmp`) on the UEFI ISO; the same black timeline was
reproduced with `-vga std -display none`, so the post-logo black is
invariant to the VGA backend. VNC was rejected without a fallback
implementation: the RFB handshake completes (1280x800 "QEMU") but
FramebufferUpdateRequest times out repeatedly on this QEMU build, and
`vncdotool` is not installed. QEMU writes PPM regardless of the requested
extension (3,072,016 bytes per 1280x800 frame).

Serial anchors (firmware boot line, GRUB entry, kernel banner, graphical
target, login, shell prompt) are stamped on the same monotonic clock as
frames when their bytes are first pumped, so the report correlates both
clocks by offset from launch. Frame timestamps are screendump completion
times. Classification heuristics (stated in the harness): pure_black is an
exact (0,0,0) pixel fraction >= 0.999 at full resolution; logo_like is
non-pure-black with >= 100 unique colours in a 96x60 downscale;
text_suspect is non-pure-black with 2 to 99 unique colours and black
fraction >= 0.80. First-logo anchoring: the first-logo search starts
at/after the loader-chain serial anchor (preference grub_entry, then
firmware_starting, then firmware_loading); logo-like frames before that
anchor are reported separately as `pre_loader_logo_like` (count/first-t),
and with no anchor the source is disclosed as unanchored. Text-after-logo
is a changed-frame/text-band suspect detector, not OCR: a post-logo frame
counts when it matches the text band above (including unique96 81-99 at
black >= 0.80) or is logo_like with a coarse frame signature (16x10
quantized downscale hash; stored frames fall back to a
unique96/black-fraction bucket) differing from the first-logo frame.
Identical held-logo repeats never count; animated splash frames do.
Black-gap verdicts are bands, because 250 ms cadence sampling only bounds
the true gap: for a bounded run the true duration lies in (observed span
= last_black - first_black, upper = next_nonblack - prev_nonblack); for
an open-ended run reaching capture end it exceeds the lower-bound
interval last_black - prev_nonblack, so the upper bound is unbounded and
the run can never PASS. Verdict: FAIL only if the lower bound exceeds the
gate, PASS only if the upper bound is <= the gate, otherwise
INCONCLUSIVE (distinct from PASS/FAIL). Gate: 0.5 s on QEMU, 1.0 s on
hardware. The harness exits 0 when it measured successfully, even when
the verdict is FAIL or INCONCLUSIVE; it exits nonzero only on harness
failure (no ISO, or no frames). If QEMU exits before any desktop anchor,
report.json is written from the captured frames first
(verdict=GUEST_EXITED, measured verdict preserved) and the harness then
exits 2. `make boot-timeline-check` (optional
`BOOT_TIMELINE_ISO=<iso>`) runs the harness and exits nonzero unless the
report verdict is PASS (INCONCLUSIVE also fails the gate). Artifacts
(report.json, serial.log, sample PNGs; PPM frames deleted by default)
are regenerable under `build/test-tmp/boot-timeline-*/` (the gate target
uses `build/test-tmp/boot-timeline-gate/`).

Primary path, UEFI ISO (bulba-boot critical chain), rebuilt with
`scripts/mkiso-uefi.sh` from the fresh 2026-12-13 `build/iso` staging
(the Makefile has no `uefi-iso` target; the shipped bulbaos-uefi.iso was
stale at Dec 1). Current run (`make boot-timeline-check`, artifacts
`build/test-tmp/boot-timeline-gate/`, started 2026-12-13T04:09:01Z):

| Metric | Measured |
|---|---|
| ISO | `build/bulbaos-uefi.iso`, sha256 `ba5e5899599a23881304d352a8878199e003fa944e48f994c8815d4b82ece6f2` |
| Frames | 360 in 90.0 s capture (timeout stop), cadence mean 0.250 s / max 0.261 s |
| First frame / first non-black | 0.256 s / 0.256 s |
| First logo-like frame | 2.476 s after firmware_starting 2.329 s (bulba-boot logo, held continuously to 8.730 s); pre_loader_logo_like count 0 |
| Serial anchors | firmware_loading 2.324 s, firmware_starting 2.329 s; no kernel, systemd, login or shell anchor in 90 s |
| Worst continuous pure-black gap after logo | open-ended: observed span 81.041 s (pure black 8.980 s to 90.021 s), lower-bound interval >= 81.291 s (prev non-black 8.730 s to last black 90.021 s); true gap band (81.291 s, unbounded) |
| Text-suspect frames after first logo | 0 (identical-signature logo repeats) |
| Verdict vs 0.5 s QEMU gate | FAIL (lower bound > gate); `make boot-timeline-check` exited nonzero with this verdict |

Comparison path, standard GRUB ISO (`--iso build/bulbaos.iso`, rebuilt
externally at 06:36 during this session). Current run (artifacts
`build/test-tmp/boot-timeline-20261213-070831/`, started
2026-12-13T04:08:37Z):

| Metric | Measured |
|---|---|
| ISO | `build/bulbaos.iso`, sha256 `09d0e80728d298dfc0b6b163cab0f58967750f63f0e15c422c71b20056d417eb` |
| Frames | 51, stopped 2 s after the shell-prompt anchor, last frame 12.753 s; cadence mean 0.249 s / max 0.261 s |
| First logo-like frame | 3.237 s after grub_entry 3.052 s (held to 5.749 s); pre_loader_logo_like count 3, first 2.497 s (TianoCore firmware frame before GRUB entry, not bulba-boot, kernel or Plymouth) |
| Serial anchors | firmware_loading 2.400 s, firmware_starting 2.404 s, grub_entry 3.052 s, getty_login 10.906 s, shell_prompt 11.055 s |
| Worst continuous pure-black gaps after logo | bounded band (2.251 s observed span 5.999-8.250 s, 2.752 s upper to next non-black 8.501 s); open-ended worst: observed span 3.007 s (9.746 s to 12.753 s), lower-bound interval >= 3.257 s (prev non-black 9.496 s to last black 12.753 s), true gap band (3.257 s, unbounded) |
| Text-suspect frames after first logo | 5 (frames 33-37, Plymouth frames with signature differing from the anchored logo frame; changed-frame suspect detector, not OCR) |
| Verdict vs 0.5 s QEMU gate | FAIL |

Superseded runs (kept for provenance; superseded by the anchored/banded
reruns above, verdicts unchanged): UEFI run
`boot-timeline-20261213-065901` (started 2026-12-13T03:59:07Z, same ISO
sha) re-derives to first logo 2.471 s, observed span 81.290 s with
lower-bound interval >= 81.540 s, text-suspect 0, FAIL. Standard run
`boot-timeline-20261213-070040` (started 2026-12-13T04:00:46Z, same ISO
sha) had labelled the 2.436 s TianoCore firmware frame as first_logo
before grub_entry 3.021 s; re-derived from its stored frames the anchored
first logo is 3.186 s, pre_loader_logo_like count 3 (first 2.436 s), the
bounded run band is (2.507 s, 3.002 s) and the open-ended observed span is
3.007 s with lower-bound interval >= 3.252 s, text-suspect under the
current detector is 5 (Plymouth frames 34-38, including the
gradient+BIZCOM frame), FAIL. The superseded magnitudes were formerly
printed as single gap values (81.540 s / 3.252 s) without the observed
span or band.

Reading of the standard-ISO timeline: the Plymouth bulba theme paints for
about 1 s (now measured 8.501 s to 9.496 s, gradient background with zero
pure-black pixels), then the frame goes pure black while serial reaches login and a
shell. A guest-side check on the same ISO over serial found bulba-session
inactive, no bulba-comp or bulba-shell process, plymouth-start active,
and bulba-onboarding failed: after the splash window nothing presents a
desktop frame on QEMU. On the UEFI ISO the failure is earlier: after the
bulba-boot logo the screen is pure black and no kernel serial output
appears within 90 s. Both results measure the current ISOs honestly; the
harness does not tune its detector to pass, and fixing either chain is
out of scope for this measurement (single-owner early-comp splash is
M06).

## M06 early-comp splash measurement (2026-12-13)

Mechanism implemented: bulba-comp (udev backend) is the single CRTC owner.
From its first GBM/EGL output frame it draws a full-screen splash buffer
(embedded `assets/boot-splash.bmp` centred, thin progress bar at the
bottom) under every client surface. Progress is read per render from
`/run/bulba/splash-progress` (missing/garbage/lower readings never regress;
monotonic clamp in `de/bulba-comp/src/splash.rs`), written by
`bulba-session` at stages 10 (compositor/retry loop entry), 30 (Wayland
socket ready in the existing socket wait), 60 (shell/OOBE launch), 90 (best
script-side signal; on the `exec` path the script cannot observe the first
frame, so the comp-side mapped-toplevel hook is authoritative), 100 +
`/run/bulba/splash-done`. Transition to the normal loop happens in-process
(no CRTC release) on the first mapped toplevel (`place_new_window` +
`on_toplevel_mapped` hook) or when splash-done appears; progress is forced
to exactly 100 there. At 60 s with no client the splash keeps rendering
(logged once, never black).

Plymouth off-path: the `splash` kernel token was removed from the
installed/recovery UKI cmdlines (`scripts/build-uki.sh`), the live UKI
cmdline there (already splash-free) and all three GRUB entries
(`scripts/mkiso.sh` live, safe-graphics and console). Serial evidence
from the first rebuilt gate boot showed `plymouth-start` still starting,
because on this systemd the unit is wanted by sysinit.target and is
skipped only by `ConditionKernelCommandLine=!plymouth.enable=0`. All
seven cmdlines now carry `plymouth.enable=0` and none carries `splash`:
`scripts/build-uki.sh` live/installed/recovery (3), `scripts/mkiso.sh`
GRUB live/safe-graphics/console (3) and the `scripts/mkiso-uefi.sh` live
UKI cmdline (1, `splash` replaced by `plymouth.enable=0` in the f1 fix;
see appendix). The Plymouth package and theme stay in the image.

Installed-path proof (`test/uefi-install.py --bootloader systemd-boot`,
ISO sha256 `c4b46ab9cf29c1c58a0e66cf07881eff7e59cff62adf5ace9de7b18f5da874b7`):
PASS (live install + persistent-NVRAM installed boot, recovery entry
rescue). Installed `/proc/cmdline` has `plymouth.enable=0` and no splash
token; no plymouth-start line appears in the installed serial log
(previous rebuilt ISO without `plymouth.enable=0` showed `Started Show
Plymouth Boot Screen`).

Comp splash frame proof (live ISO, `bulba-session` started manually on the
serial console after stopping onboarding/getty@tty1, screendumps every
250 ms from session start; artifacts
`build/test-tmp/boot-timeline-m06-live3/samples/`): pure-black frames
until comp starts, then at ~1.25 s the splash frame (potato + wordmark
centred, orange bar ~60% filled = the real stage-60 reading), and the very
next sampled frame (~1.50 s) is the compositor clear colour with the first
client (OOBE) drawing right after: no pure-black frame between splash and
desktop inside the compositor. The pre-comp black before comp's first
frame (kernel fbcon gap) is unchanged and belongs to M02-M04.

Harness gate on the standard ISO (`make boot-timeline-check
BOOT_TIMELINE_ISO=build/bulbaos.iso`, ISO sha256
`83e6e5a40e588271a97f0b82b188a79fc6f62ff91fd9ad9b7329067310835ca8`,
artifacts `build/test-tmp/boot-timeline-gate/`): verdict **FAIL**
(verbatim `boot-timeline-check verdict=FAIL`). 47 frames, first logo-like
2.987 s after grub_entry 2.847 s (the held TianoCore firmware frame),
worst continuous pure-black gap open-ended: observed span 5.998 s
(5.744-11.742 s), lower-bound interval >= 6.254 s (prev non-black 5.488 s),
0 text-suspect frames after first logo. This is the live-ISO path, which
never starts bulba-comp (live runs cage+installer via onboarding, which
presents nothing on QEMU as before); the FAIL is the pre-existing live
presenter failure (M09/release scope), not the splash mechanism, which
the installed/manual-session captures above prove. Before M06 the same
standard-ISO run measured a 3.257 s open-ended lower bound with Plymouth
frames; the numbers are not directly comparable because Plymouth (now
disabled) painted ~1 s of gradient before going black, while nothing on
the live path presents after the firmware frame now. The UEFI ISO was not
rebuilt here (its 81 s open-ended FAIL above stands; its live UKI cmdline
in `scripts/mkiso-uefi.sh` now carries `plymouth.enable=0` with no
`splash` token after the f1 fix, see appendix).

Appendix (f1 fix run, 2026-12-13): superseded claims are the earlier
"all four cmdlines" count (now seven: build-uki live/installed/recovery,
mkiso GRUB live/safe-graphics/console, mkiso-uefi live; zero `splash`
tokens, all `plymouth.enable=0`, the mkiso-uefi `quiet`/`loglevel=0`
tokens preserved) and the earlier statement that `mkiso-uefi.sh` still
carries `splash` (replaced with `plymouth.enable=0`). Standard ISO
rebuilt via `scripts/mkiso.sh` directly (the Makefile `iso` recipe mkiso
step; `make iso` configure patch is pre-existing broken, full Buildroot
world rebuild skipped, config unchanged), ISO sha256
`b105af1c36013a5505d1196bc9a1d948a51d74aa795c4407ccdda6a620ee6b10`
recorded before the gate at 2026-12-13T07:54:56+03:00. Gate
`test/uefi-install.py --bootloader systemd-boot --iso build/bulbaos.iso`
on that exact ISO: PASS (live install + installed boot + recovery
rescue), artifacts `build/test-tmp/bulba-uefi-test-r0hpqv4y/`; chosen
tie mechanism: the harness prints `ISO: sha256=...` at start and writes
the same sha to `iso.sha256` in the artifacts dir (post-gate sha
unchanged at 2026-12-13T07:59:41+03:00; concurrent rebuilds after this
run do not move the recorded tie). Boot-timeline standard run not run
in f1 (optional).

## Boot budgets and release gate (M09, 2026-12-13)

Budgets (docs/TASKS-100.md M09): first logo <1.0 s after loader entry;
live interactive <=5 s; installed desktop <=3 s. Gate: `make check`
runs, in order, `sh -n` over `scripts/*.sh test/*.sh`,
`python3 -m py_compile test/*.py`, then `make boot-timeline-check`
(reused as-is; its verdict logic is not duplicated in `check`). That target
exits nonzero unless `report.json` `summary.verdict` is `PASS`:
FAIL, INCONCLUSIVE, GUEST_EXITED and harness errors all fail
`make check`. Full suites stay separate: `make test` (cargo test +
`test/e2e.sh`) and `make test-uefi` are not part of `check`.
`BOOT_TIMELINE_ISO=<iso> make check` selects the ISO (default
`build/bulbaos-uefi.iso`, report `build/test-tmp/boot-timeline-gate/`).
A red `make check` on the current ISO is the correct state until the
black-gap FAIL below is fixed; it is a regression signal, not a
harness failure (the harness itself exits 0 on a measured FAIL).

Anchor definitions (harness `test/boot-timeline.py`, all timestamps
monotonic seconds from QEMU launch):

- Loader entry: first present serial anchor in preference order
  `grub_entry` > `firmware_starting` > `firmware_loading`
  (`LOADER_ANCHOR_PREFERENCE`). First-logo budget is
  `first_logo_t_s - loader_anchor_t_s` for the first `logo_like`
  frame at/after that anchor; earlier logo-like frames are reported
  separately as `pre_loader_logo_like` and do not count.
- Live interactive: time from launch to the first desktop serial
  anchor `getty_login` or `shell_prompt` (`DESKTOP_ANCHORS`; capture
  stops 2 s after it). This is a serial login/shell anchor, not a
  graphical first-frame anchor: the harness has no desktop-frame
  detector.
- Installed desktop: no anchor. The harness only boots a live ISO
  (`-cdrom <iso> -boot once=d`); it never boots an installed disk,
  so this budget is NOT MEASURED by the harness (see table). No
  number is recorded for it here.

| Budget | Limit | Anchor | Current measured (per ISO, M08 numbers above) | Verdict |
|---|---|---|---|---|
| First logo after loader entry | <1.0 s | `first_logo_t_s - loader_anchor_t_s` | UEFI, current `make check` run (started 2026-12-13T08:04:23Z, `build/test-tmp/boot-timeline-gate/report.json`): ISO sha256 `3a2361993387cc274767ccc464da895870ad900971c63a248da01b94d344f213`, 2.763 - 2.637 (`firmware_starting`) = 0.126 s. Earlier UEFI sha256 `ba5e5899599a23881304d352a8878199e003fa944e48f994c8815d4b82ece6f2` (2026-12-13T04:09:01Z): 0.147 s. Standard ISO sha256 `09d0e80728d298dfc0b6b163cab0f58967750f63f0e15c422c71b20056d417eb` (2026-12-13T04:08:37Z run): 3.237 - 3.052 (`grub_entry`) = 0.185 s | Within budget on all recorded runs |
| Live interactive | <=5 s | launch to first `getty_login`/`shell_prompt` | UEFI current (sha above): no desktop anchor in 90.117 s capture (>90 s; only `firmware_loading` 2.633 s, `firmware_starting` 2.637 s). Standard (sha above): `getty_login` 10.906 s, `shell_prompt` 11.055 s | FAIL both (also FAIL via black-gap verdict below) |
| Installed desktop | <=3 s | (none in live-only harness) | NOT MEASURED by `test/boot-timeline.py`; installed boot is exercised only by `test/uefi-install.py`, which records no frame timeline | Gap: budget unenforced until the harness is extended to boot the installed disk |

Black-gap regression gate (the enforced part of `make check`):
verdict vs the 0.5 s QEMU gate. UEFI current run FAIL (verbatim
`boot-timeline-check verdict=FAIL`, `make check` exit 2; open-ended
pure black observed span 80.293 s, 9.517-89.810 s, lower-bound
interval >=80.543 s from prev non-black 9.267 s; earlier UEFI run
>=81.291 s); standard recorded FAIL (open-ended worst lower-bound
interval >=3.257 s).
Any future run whose band lower bound exceeds 0.5 s fails the same
way; PASS requires the band upper bound <=0.5 s. Numbers are tied
to the ISO sha256 and run start recorded per run above and in
`report.json`; a sha change invalidates the recorded number for
the new ISO until it is re-measured.

## M08 zero-black: live UKI selection fix (2026-12-14)

Harness `test/boot-timeline.py` on the UEFI ISO. The first two runs used the
default 90 s capture; the last one added `--post-anchor-seconds 20` to bound
the run past the desktop anchor. ISO shas tie every number.

| Run | ISO sha256 | Frames | Serial anchors | Worst black run |
|---|---|---:|---|---|
| BEFORE | `adabb225232762c386b6026c8d21c76a79a08c1e849a310b118f0d9dcb854d24` | 359 | firmware only (2.34/2.35 s) | open-ended, lower bound 79.792 s (prev non-black 10.003 s, last black 89.795 s) |
| AFTER (default) | `09e823da3212f274d7dd0b7638ef908080f7258460cb80008ad38c5c66d9cad4` | 56 | `getty_login` 12.068 s, `shell_prompt` 12.112 s | open-ended at capture end (14.025 s), lower bound 7.01 s |
| AFTER (`--post-anchor-seconds 20`) | same | 129 | `getty_login` 12.330 s, `shell_prompt` 12.362 s | bounded: observed span 8.256 s, band (8.256 s, 8.745 s); first non-black at 15.776 s |

Verdict is FAIL in every row; the gate is unchanged (0.5 s QEMU).

Root cause of the BEFORE run. The live ESP (`efi.img`) carries three UKIs:
`bulbaos-live.efi`, `bulbaos-installed.efi`, `bulbaos-recovery.efi`.
`boot/bulba-boot/src/logic.rs` sorts non-recovery entries case-insensitively and
auto-boots the first, and only `bulbaos.efi` was preferred, so
`bulbaos-installed.efi` (alphabetically first) booted from the live medium. Its
cmdline is `root=LABEL=BULBAOS-A` with the installed initramfs, which has no
root on a live ISO; the live system never ran. Evidence: an ESP containing all
three real UKIs plus a verbose copy of the live UKI produced zero kernel
serial output (the same verbose live UKI boots and prints when it is the only
entry), and after the fix the same ESP prints the live kernel boot. The AFTER
serial reaches login and a root shell on the live ISO, and the harness's P
sampler shows `/run/bulba/splash-progress` absent (bulba-comp not running).

Fix: `is_preferred` also matches `bulbaos-live.efi` (one line,
`boot/bulba-boot/src/logic.rs`), with the regression test
`live_uki_is_preferred_over_the_installed_one`. `cargo test` in
`boot/bulba-boot`: 16 passed, 0 failed. `boot/bulba-boot/README.md` line 8
updated. The ISO was rebuilt with `scripts/mkiso-uefi.sh`; no other file on
the ISO changed in this task.

Remaining gap, not fixed here. The live path runs `bulba-onboarding.service`
= `cage -- bulba-installer`; `bulba-session.service` (the M06 bulba-comp splash
owner) is disabled on live, so nothing paints between the DRM modeset/clear at
7.27 s and the installer's first frame at 15.776 s (full screen `#fafafa`).
The installer logs `libEGL warning: failed to get driver name for fd -1`,
`MESA-LOADER: failed to retrieve device information`,
`MESA: error: ZINK: failed to choose pdev`, `libEGL warning: egl: failed to
create dri2 screen` before that frame: cage runs the pixman renderer, GTK4
cannot get an EGL device on the non-virgl virtio-gpu, and the window lands
3.4 s after login. Even an instant window would leave a multi-second black
run, so the 0.5 s gate needs a continuous splash owner on the live path
(bulba-comp owning the CRTC, the M06 design, with the installer as its
client), not just a faster installer.
