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
