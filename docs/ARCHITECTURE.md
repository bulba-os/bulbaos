# BulbaOS architecture

Status: current tree, 2026-12-13. This document describes what the code does
today, not what the project hopes to become. Each claim points at a file and
line, or at a design document. When an older document disagrees with the code,
the code is quoted and the drift is named.

Status words used below:

- **shipped**: on the build and install path today.
- **prototype**: code exists, but it is not the default or not integrated.
- **designed**: a decision or specification only; no working path.

Line numbers refer to this snapshot. If a file moved, search for the symbol or
string quoted next to the citation.

## 1. Shape of the system

```text
firmware
  |
  +-- live ISO (hybrid BIOS/UEFI, `make iso`)
  |     GRUB -> bzImage + BusyBox initramfs
  |          -> live/init: squashfs (ro) + tmpfs overlay
  |          -> systemd -> cage + bulba-installer
  |
  +-- live UEFI variant (mkiso-uefi.sh, not a Makefile target)
  |     bulba-boot -> live UKI (kernel + initramfs + cmdline)
  |
  +-- installed system
  |     systemd-boot (default) | rEFInd | bulba-boot (prototype)
  |          -> signed UKI (kernel + Booster initramfs + cmdline)
  |          -> systemd 258.12 -> seatd -> bulba-session
  |          -> bulba-comp (Smithay) -> bulba-shell / bulba-oobe (GTK4)
  |
  +-- recovery entry -> recovery UKI -> rescue.target + password gate
```

| Layer | Implementation | Status | Evidence |
|---|---|---|---|
| Base userland | Buildroot 2026.08.2, glibc | shipped | `Makefile:46-47`, `README.md:38-40`, `scripts/patch-audit.sh:14` |
| Kernel | Linux 7.3.6, EFI stub | shipped | `config/bulba_defconfig:19-23`, `kernel/config:539` |
| Init | systemd 258.12 | shipped | `scripts/split-systemd.sh:7`, `docs/BOOT_TIME.md:5` |
| Loaders | systemd-boot, rEFInd, GRUB | shipped | `installer/bulba-install.sh:21`, `scripts/mkiso.sh:138` |
| Loader | bulba-boot (Rust UEFI) | prototype | `boot/bulba-boot/README.md:3`, `README.md:267` |
| Initramfs | Booster 0.13 installed, BusyBox live | shipped | `docs/BOOSTER.md:3`, `scripts/mkinitramfs.sh:20-33` |
| Session | seatd | shipped | `overlay/etc/systemd/system/seatd.service:1-11` |
| Compositor | bulba-comp on Smithay | shipped | `de/bulba-comp/Cargo.toml:24-27` |
| Desktop UI | GTK4 + libadwaita apps | shipped | `de/bulba-shell/Cargo.toml:12-14`, `de/README.md:3-16` |
| Packages | `bulb` / `bulb-dev` | shipped | `rust/Cargo.toml:1-18`, `README.md:75-139` |

## 2. Boot chain

### 2.1 Live ISO

`make iso` depends on `bulb`, `base` and `initramfs`, then runs
`scripts/mkiso.sh` (`Makefile:52-53`). The result is a hybrid BIOS/UEFI ISO
built by `grub-mkrescue` with volume label `BULBAOS` (`scripts/mkiso.sh:134-141`).

- The live root filesystem is squashfs, zstd level 22, 1 MiB blocks
  (`scripts/mkiso.sh:100-109`).
- The live initramfs is a static BusyBox 1.38.0 plus `live/init`
  (`scripts/mkinitramfs.sh:1-2`, `scripts/mkinitramfs.sh:20-33`).
- `live/init` searches block devices for `LABEL="BULBAOS"`, also handles a
  Ventoy-style mounted ISO, mounts the squashfs read-only, layers a tmpfs
  overlay, binds the medium into the new root, and calls `switch_root`
  (`live/init:21-54`, `live/init:84-103`).
- GRUB offers three entries: live, safe graphics (`nomodeset`) and console
  (`bulba.console=1`) (`scripts/mkiso.sh:111-132`).
- The live GRUB and kernel are signed before the ISO is accepted; `mkiso.sh`
  signs the ISO and verifies the result (`scripts/mkiso.sh:94-95`,
  `scripts/mkiso.sh:146`, `scripts/sign-secureboot.sh:251-322`).

On the live system the graphical path is `cage` plus the GTK installer, started
by `bulba-onboarding.service` (`overlay/etc/systemd/system/bulba-onboarding.service:10-19`).
The installed session units are explicitly removed from the live image
(`scripts/mkiso.sh:32-35`).

### 2.2 Live UEFI-only variant

`scripts/mkiso-uefi.sh` builds a second live medium: a 256 MiB FAT ESP with
`bulba-boot` as `BOOTX64.EFI` and three UKIs (live, installed, recovery), then
an xorriso ISO (`scripts/mkiso-uefi.sh:32-48`, `scripts/mkiso-uefi.sh:79-94`).
It is a separate script, not a Makefile target, and it consumes the staging tree
produced by `mkiso.sh` (`scripts/mkiso-uefi.sh:12`).

### 2.3 Installed system

The installer requires UEFI (`installer/bulba-install.sh:43`) and accepts three
loaders: `systemd-boot` (default), `refind` and `bulba-boot`
(`installer/bulba-install.sh:21`, `installer/bulba-install.sh:44-47`).

- The installed payload is a signed Unified Kernel Image with an embedded
  initramfs and command line. Loader entries reference the UKI only and carry
  no `initrd=` or options lines (`installer/bulba-install.sh:379-385`,
  `scripts/build-uki.sh:107-172`).
- `build-uki.sh` produces four UKIs: live, installed slot A, installed slot B,
  and recovery (`scripts/build-uki.sh:166-172`). It refuses to build without an
  initramfs (`scripts/build-uki.sh:82`).
- The installed command line boots `root=LABEL=BULBAOS-A` with
  `rootflags=subvol=@root`; slot B is the same system with
  `rootflags=subvol=@root-next` (`scripts/boot-cmdline.sh:33`).
- The installed initramfs is built by Booster inside the target chroot
  (`installer/bulba-install.sh:331-340`, `docs/BOOSTER.md:3-20`). The installer
  then extracts the `.initrd` section from the signed UKI and verifies that its
  sha256 matches, refusing to install on mismatch
  (`installer/bulba-install.sh:342-357`).
- systemd-boot is written as `EFI/systemd/systemd-bootx64.efi` and as the
  fallback `EFI/BOOT/BOOTX64.EFI` (`installer/bulba-install.sh:388-393`).
  rEFInd gets `EFI/refind/` plus a fallback config (`installer/bulba-install.sh:437-459`).
  bulba-boot is copied to `EFI/BOOT/BOOTX64.EFI` and enumerated by its own
  `EFI/Linux` scan (`installer/bulba-install.sh:461-470`,
  `boot/bulba-boot/README.md:5-14`).
- An NVRAM entry named `BulbaOS` is created with `efibootmgr` and checked
  (`installer/bulba-install.sh:605-618`).

`bulba-boot` is a prototype: its own README lists missing A/B slot selection,
attempt counters, NVRAM entries and Secure Boot signing
(`boot/bulba-boot/README.md:77-83`). The outer build signs it with `sbsign`
when keys are present (`scripts/mkiso.sh:89-92`).

### 2.4 Kernel and initramfs split

Both live and installed systems run the same kernel image from the Buildroot
output (`scripts/mkiso.sh:98`, `scripts/build-uki.sh:74`). The kernel is 7.3.6, built from
`dl/linux-7.3.6.tar.xz` (`config/bulba_defconfig:19-23`, `docs/MODERN-STACK.md:10`).
Live uses the BusyBox initramfs; installed uses Booster. Booster is not used on
the live ISO (`docs/BOOSTER.md:45-48`).

Plymouth is installed but kept off the boot path. Its units are skipped with
`plymouth.enable=0`, which every generated command line carries
(`scripts/boot-cmdline.sh:14-15`, `scripts/build-uki.sh:99-105`).

## 3. Init, session and desktop

- PID 1 is systemd 258.12. `scripts/split-systemd.sh` packs the Buildroot
  install into `systemd-core`, `systemd-logind`, `systemd-networkd`,
  `systemd-resolved`, `systemd-timesyncd`, `systemd-oomd`, `systemd-coredump`
  and `systemd-tools` `.bulb` packages (`scripts/split-systemd.sh:1-7`,
  `scripts/split-systemd.sh:35-115`).
- Display and input access go through seatd: `seatd -g video`
  (`overlay/etc/systemd/system/seatd.service:5-8`). The session unit requires
  it (`overlay/etc/systemd/system/bulba-session.service:3-4`) and exports
  `LIBSEAT_BACKEND=seatd` (`overlay/usr/bin/bulba-session:10`).
- `bulba-session` is a shell script that starts `bulba-comp --tty-udev`, waits
  for the Wayland socket (retrying while the console still holds DRM master),
  and then runs OOBE or the shell (`overlay/usr/bin/bulba-session:46-79`,
  `overlay/usr/bin/bulba-session:87-118`).
- OOBE is exclusive until `/etc/bulba/oobe-done` exists; the shell is not
  started in that state, and a crash without the marker relaunches OOBE up to
  ten times (`overlay/usr/bin/bulba-session:31-44`,
  `overlay/usr/bin/bulba-session:87-109`).
- `bulba-comp` is a Rust compositor built on Smithay with DRM/udev, libinput,
  xdg-shell, layer-shell, focus, workspace and splash modules
  (`de/bulba-comp/Cargo.toml:24-27`, `de/bulba-comp/Cargo.toml:40-53`,
  `de/bulba-comp/src/lib.rs:11-29`, `de/README.md:5-16`).
- The UI applications are GTK4 plus libadwaita: shell, settings, center, OOBE
  and launcher each declare both dependencies
  (`de/bulba-shell/Cargo.toml:12-14`, `de/bulba-settings/Cargo.toml:12-14`,
  `de/bulba-center/Cargo.toml:12-14`, `de/bulba-oobe/Cargo.toml:17-18`,
  `de/bulba-launcher/Cargo.toml:12-14`).
- The compositor, not Plymouth, paints the boot progress: `bulba-session`
  writes `/run/bulba/splash-progress` (10, 30, 60, 90, 100) and
  `/run/bulba/splash-done` (`overlay/usr/bin/bulba-session:20-29`,
  `overlay/usr/bin/bulba-session:80-117`).
- The desktop is cross-built against the Buildroot sysroot by
  `scripts/build-de-target.sh` (`scripts/build-de-target.sh:1-41`).

## 4. Kernel and config policy

The kernel configuration is a full 12k-line file, `kernel/config`, generated
from an upstream x86_64 baseline by `kernel/mkconfig.sh`. That script is the
policy statement: it applies every BulbaOS-specific choice explicitly, then
runs `make olddefconfig` and writes the result (`kernel/mkconfig.sh:2-4`,
`kernel/mkconfig.sh:10-65`). Kernel sources are not in git (`README.md:54`);
only the config files (`kernel/config`, `kernel/arch-config`) and the
generator are tracked.

Choices visible in the generated config:

| Policy | Setting | Evidence |
|---|---|---|
| Low-latency desktop | PREEMPT, 1000 Hz | `kernel/config:147`, `kernel/config:547` |
| sched_ext schedulers | enabled, `scx_lavd` user service | `kernel/config:154`, `overlay/etc/systemd/system/scx_lavd.service` |
| Windows NT sync | NTSYNC | `kernel/config:2799` |
| MGLRU | enabled by default | `kernel/config:1341-1344` |
| THP | always | `kernel/config:1280-1281` |
| Swap in RAM | zram module, zswap on by default | `kernel/config:2704`, `kernel/config:1195-1196` |
| Network | BBR, fq_codel | `kernel/config:1466`, `kernel/config:1960` |
| Module signing | forced, all modules, sha512, db key | `kernel/config:1076-1081`, `kernel/config:11770` |
| Kernel trust | db certificate in the system keyring | `kernel/config:11776-11777`, `kernel/mkconfig.sh:22-28` |
| Hardening | FORTIFY, hardened usercopy, strict RWX, slab randomization, init-on-alloc, IBT, mitigations | `kernel/config:965`, `kernel/config:1021-1023`, `kernel/config:11516`, `kernel/config:11525-11527`, `kernel/config:1224-1225`, `kernel/config:529`, `kernel/config:594-607` |
| Lockdown LSM | enabled, but not forced | `kernel/config:11476-11478` |
| Compiler | no LTO | `kernel/config:968` |
| Version | `-bulba` local suffix | `kernel/config:45` |

The config also carries the live-medium requirements (squashfs zstd, overlayfs,
ISO9660, loop devices, EFI stub, framebuffer console) and the hardware set
(virtio, NVMe, SATA, USB, Intel/AMD/NVIDIA DRM) (`kernel/mkconfig.sh:29-61`).
Firmware is the full linux-firmware set in the live image, pruned by the
installer for the detected machine (`scripts/post-build.sh:23-42`,
`README.md:71`).

Measured boot timing on QEMU/KVM (systemd 258.12, kernel 7.3.6) is recorded in
`docs/BOOT_TIME.md`: `systemd-analyze` total 3.472 s median, kernel 810 ms
median (`docs/BOOT_TIME.md:5-6`, `docs/BOOT_TIME.md:30-36`). That measurement
booted the Buildroot target with `root=/dev/vda` and no initramfs, not the live
ISO, and not on real hardware (`docs/BOOT_TIME.md:5-11`).

## 5. Storage layouts

### 5.1 Live

The live root is a read-only squashfs lower layer with a tmpfs overlay upper
layer in RAM (`live/init:84-88`). Writes disappear at reboot. The squashfs and
the boot medium stay reachable in the new root under `/bulba/rootfs` and
`/bulba/bootmnt` for the installer (`live/init:90-100`).

### 5.2 Installed

The installer writes GPT with three partitions: 512 MiB ESP, swap
(`MemTotal + 512 MiB`, clamped to 2-32 GiB), and the rest for btrfs
(`installer/bulba-install.sh:258-269`).

- ESP: FAT32, label `BULBAOS-ESP` (`installer/bulba-install.sh:281`).
- Swap: label `BULBAOS-SWAP` (`installer/bulba-install.sh:282`).
- Root: btrfs, label `BULBAOS-A` (`installer/bulba-install.sh:283-285`).

Five subvolumes are created: `@root`, `@root-next`, `@home`, `@var`,
`@snapshots` (`installer/bulba-install.sh:287-298`). The root filesystem is
mounted with `noatime,compress=zstd:15,ssd,discard=async,space_cache=v2,commit=120`
(`installer/bulba-install.sh:292`). `fstab` uses PARTUUIDs and mounts `@home`,
`@var`, `@snapshots` separately, plus the ESP with `umask=0077`; `@home` and
`@var` are shared by both A/B slots (`installer/bulba-install.sh:315-327`).

The A/B model is documented in `docs/AB-UPDATES.md`: one btrfs partition, two
root subvolumes, shared home and var, snapshots of old slots
(`docs/AB-UPDATES.md:6-30`). Slot A is `@root` plus `EFI/Linux/bulbaos.efi`;
slot B is `@root-next` plus `EFI/Linux/bulbaos-b.efi`. A subvolume cannot carry
its own filesystem label, so both slots use the same `BULBAOS-A` label and are
selected by `rootflags=subvol=` (`rust/src/os.rs:22-28`,
`installer/bulba-install.sh:283-285`).

## 6. Package manager `bulb`

The crate is `bulb` 0.2.0 with a `bulb_core` library and two binaries, `bulb`
and `bulb-dev` (`rust/Cargo.toml:1-18`). Modules cover package format,
installation, repository, resolution, recipes, search, TUI and version
comparison (`rust/src/lib.rs:1-13`).

### 6.1 `.bulb` format

A deterministic zstd-22 tar containing `meta.json`, `manifest.json` and
`payload/` entries (`rust/src/pkg.rs:26-30`, `rust/src/pkg.rs:103-137`). The
manifest lists every path with kind (`file`, `dir`, `symlink`, `hardlink`),
mode, size and BLAKE3 hash (`rust/src/model.rs:4-18`). The format version
constant is 2 (`rust/src/pkg.rs:11`).

- Hashing is BLAKE3. The helper is named `sha256_file`, but it constructs a
  `blake3::Hasher` (`rust/src/util.rs:52-57`).
- Extraction verifies each payload's hash before the file is renamed into
  place (`rust/src/pkg.rs:661-685`).
- Paths are validated: absolute paths, `..` and non-canonical entries are
  rejected (`rust/src/pkg.rs:184-225`, `rust/src/util.rs:7-25`).

### 6.2 Repository trust

Repository indexes are signed with ed25519 (`rust/src/repo.rs:5`). Signing
writes `index.json` and `index.json.sig` (`rust/src/repo.rs:472-479`); clients
verify the signature when a public key is configured
(`rust/src/repo.rs:298-306`). Repositories carry a trust level: official,
verified, community or local (`rust/src/model.rs:45-81`). Package downloads are
size-limited and hash-checked before caching (`rust/src/repo.rs:238-297`).

The security audit in `docs/SECURITY.md` records remaining gaps: recipes and
SBOMs are unsigned, install-script metadata is still accepted and transported,
and there is no publisher identity, revocation or transparency log
(`docs/SECURITY.md:61-67`). A repository without a trusted key is refused by
`load_index` unless `--insecure` is passed (`rust/src/repo.rs:331-334`).

### 6.3 Transactions

Every install or remove runs inside a `Transaction`. Before a path is changed,
the old file is moved to a backup directory, and a journal is fsynced to
`var/lib/bulb/tx/journal.json` (`rust/src/pkg.rs:244-328`). A crash leaves the
journal behind; the next run calls `recover()`, which removes created paths,
restores backups and directory modes, then deletes the journal
(`rust/src/pkg.rs:512-575`). `reconcile_startup` runs this before loading the
database (`rust/src/install.rs:87-90`). Installed state lives in
`var/lib/bulb/state.json` (`rust/src/db.rs:6-21`).

### 6.4 Recipe sandbox

Recipes are TOML with BLAKE3-pinned sources (`rust/src/recipe.rs:3`,
`rust/src/recipe.rs:44-81`). Build phases run through `sh -c` inside
`bwrap` by default (`rust/src/recipe.rs:251-255`,
`rust/src/recipe.rs:805-850`). The sandbox uses `--unshare-all` (including
network), `--die-with-parent`, a new session, devtmpfs on `/dev`, private
`/proc`, a tmpfs on `/tmp`, read-only binds of `/usr`, `/bin`, `/sbin`, `/lib`,
`/lib64` and the loader configuration, an optional read-only toolchain bind,
writable source and stage directories, `--clearenv` and an explicit environment
(`rust/src/recipe.rs:808-848`). A recipe can set `sandbox = false` and
`bulb-dev` exposes `--no-sandbox` (`rust/src/recipe.rs:81`,
`README.md:139`). This is a mount and namespace sandbox, not a syscall-level
sandbox (`README.md:265`, `docs/SECURITY.md:58`).

### 6.5 Command surface

`bulb` installs, removes, searches, verifies, browses a TUI, manages repositories
and OS slots; `bulb-dev` builds recipes and publishes repositories
(`rust/src/bin/bulb.rs:8-38`). `bulb update` is not wired to transactions and
prints that fact (`rust/src/bin/bulb.rs:415-418`); `bulb upgrade` does resolve
and install newer versions (`rust/src/install.rs:278`,
`rust/src/bin/bulb.rs:26-27`).

## 7. Build system

BulbaOS builds a full Buildroot tree. The tree itself is gitignored and must be
prepared locally (`README.md:202`); the tracked Buildroot inputs are
`config/bulba_defconfig` and the tracked patches in `patches/buildroot/`.

- `make configure` copies the defconfig into `buildroot/configs/`, applies each
  tracked patch with `git apply`, accepts an already-applied patch only after a
  reverse check, and refuses a skipped patch (`Makefile:16-37`).
- `make de` finalizes host tools and cross-builds the desktop
  (`Makefile:42-44`); `make base` runs the full Buildroot build
  (`Makefile:46-47`); `make bulb` builds the Rust binaries
  (`Makefile:10-14`); `make initramfs` builds the live initramfs
  (`Makefile:49-50`); `make iso` assembles the ISO (`Makefile:52-53`).
- `make check` runs shell syntax checks, `py_compile` and the boot-timeline
  gate (`Makefile:64-74`); `make test` runs the Rust tests and `test/e2e.sh`
  (`Makefile:57-59`); `make test-uefi` runs the QEMU install test
  (`Makefile:61-62`).
- The kernel config is generated by `kernel/mkconfig.sh` as described in
  section 4.

`scripts/patch-audit.sh` is the drift guard: it extracts the pristine
`dl/buildroot-2026.08.2.tar.xz`, applies every patch in glob order with the same
`git apply` mechanism, then compares the whole tree and allows only three known
extra defconfigs (`scripts/patch-audit.sh:1-16`,
`scripts/patch-audit.sh:62-89`, `scripts/patch-audit.sh:25-36`,
`scripts/patch-audit.sh:192-199`).

Last run in this tree (2026-12-13):

```text
patch-audit: patches applied=10 (dir=.../patches/buildroot)
summary: identical=15289 only-in-tree=3 only-in-pristine=0 different=0 known=3
RESULT: PASS
```

## 8. Updates (A/B)

`docs/AB-UPDATES.md` is the design. It opens with "designed, not enabled" and
says updates currently go through `bulb upgrade` (`docs/AB-UPDATES.md:3-4`).
The intended flow is: snapshot `@root`, unpack the new version into
`@root-next`, verify files, kernel and initramfs, write a boot entry for the new
slot, reboot, and either rename the slots after a clean boot or delete the
candidate. Rollback is a slot rename plus reboot (`docs/AB-UPDATES.md:18-30`).

`systemd-sysupdate` was considered and rejected: it is marked experimental,
expects an HTTPS file-stream image with `SHA256SUMS`, and duplicates the
transaction log that `bulb` already owns (`docs/AB-UPDATES.md:32-41`).

What exists in the tree:

| Piece | State | Evidence |
|---|---|---|
| `@root-next` subvolume at install | shipped | `installer/bulba-install.sh:287-298` |
| Slot B UKI on the ESP | shipped for systemd-boot | `installer/bulba-install.sh:394-396` |
| Boot counting and recovery fallback | shipped for systemd-boot | `installer/bulba-install.sh:397-435` |
| `bulb os status` | shipped, read-only | `rust/src/os.rs:1-28` |
| Signed bundle verification and dry-run plan | in tree (dry run) | `rust/src/os.rs:18-40`, `rust/src/os.rs:815-975` |
| `bulb os update`, `confirm`, `rollback` | in tree, not enabled end to end | `rust/src/os.rs:1839`, `rust/src/os.rs:1984`, `rust/src/os.rs:2090` |
| Offline update bundle producer | designed, none in tree | `docs/AB-UPDATES.md:43-51` |
| Update progress in Center | designed | `docs/AB-UPDATES.md:50` |

The apply path is not a shipped feature. E15
(`bulb os update/rollback` with snapshot, verify, health check and automatic
fallback) is still open in the task ledger (`docs/TASKS-100.md:102`), and no
end-to-end A/B update test exists in `test/` (only boot-timeline, UEFI install,
Ventoy, Secure Boot, e2e and `mkiso-rootfs.sh` are present). Treat the
mechanism as in-tree code awaiting enablement, not as a working update
channel. `docs/ROADMAP.md:271-276` still says the installer creates no
`@root-next`; `installer/bulba-install.sh:290` does. The roadmap text lags
the tree.

## 9. Recovery

The recovery path is a signed UKI carrying `systemd.unit=rescue.target` on the
installed root (`scripts/build-uki.sh:115-123`), installed next to the normal
UKI (`installer/bulba-install.sh:384-385`).

- The installer refuses to partition if the recovery UKI is missing or does not
  verify against the db certificate (`installer/bulba-install.sh:194-203`).
- systemd-boot gets an uncounted recovery entry, so it stays `good` while the
  counted normal entry can go `bad` after three failed boots
  (`installer/bulba-install.sh:404-435`).
- rEFInd gets an explicit recovery menu entry
  (`installer/bulba-install.sh:443-456`).
- `bulba-boot` enumerates `EFI/Linux/*.efi` and sorts the recovery image last
  (`installer/bulba-install.sh:461-466`, `boot/bulba-boot/README.md:8`).
- The rescue shell is password-gated. A `rescue.service` drop-in replaces
  `sulogin` with `bulba-recovery-gate.sh`, which verifies the entered password
  against a wheel user's `$6$` shadow hash and execs a root shell only on a
  match. Root stays locked (`overlay/etc/bulba/recovery/bulba-recovery-gate.sh:1-11`,
  `overlay/etc/bulba/recovery/bulba-recovery-gate.sh:56-83`,
  `installer/bulba-install.sh:219-227`, `installer/bulba-install.sh:563`).

Limits: there is no separate recovery partition and no recovery GUI. The
recovery environment is the installed root plus `rescue.target`, and a
reinstall-preserving-`/home` GUI is planned, not built (`README.md:263`,
`docs/TASKS-100.md:275`).

## 10. Secure Boot signing chain

BulbaOS uses its own Secure Boot key hierarchy: PK, KEK and db, RSA-4096
(`README.md:164-177`). There is no shim. On a machine that trusts the Microsoft
keys, the BulbaOS certificates must be enrolled once (`README.md:186`).
Enrollment can be done from the installer with `--enroll-secureboot`, using the
public `PK.auth`, `KEK.auth` and `db.auth` payloads copied to the ESP; failure
is non-fatal and leaves the certificates for manual enrollment
(`installer/bulba-install.sh:365-378`, `keys/PK.auth`, `keys/KEK.auth`,
`keys/db.auth`).

| Link | Mechanism | Evidence |
|---|---|---|
| Firmware trust | own db certificate (plus whatever the firmware already trusts) | `README.md:164-171` |
| EFI signature | `sbsign` with `db.key`/`db.crt`, verified with `sbverify --cert db.crt` | `scripts/sign-secureboot.sh:41-45`, `scripts/sign-secureboot.sh:326-391` |
| Loaders/UKI/kernel | systemd-boot, rEFInd, EFI-stub kernel, UKIs, live GRUB | `README.md:175`, `scripts/mkiso.sh:89-95`, `scripts/mkiso-uefi.sh:40-48` |
| Kernel module signature | kernel config signs all modules with `certs/db.pem`, sha512, forced | `kernel/config:1076-1081`, `kernel/config:11770`, `kernel/mkconfig.sh:22-28` |
| Module release signing | NVIDIA `.ko.zst` unpacked, signed with the kernel's sign-file helper, recompressed and verified | `scripts/sign-secureboot.sh:228-249` |
| Kernel trust of db | `SYSTEM_TRUSTED_KEYS="certs/db.crt"` | `kernel/config:11776-11777` |

The private keys live in `keys/` and are not tracked (`README.md:177`).
Losing them means no future signed releases can be produced by this chain
(`README.md:186`). The build fails closed when keys, tools or a required
signature are missing (`README.md:176`).

## 11. Status summary and known gaps

| Area | Status | Evidence |
|---|---|---|
| Live ISO boot (BIOS and UEFI), install | shipped, QEMU-tested | `README.md:11-25` |
| Installed UEFI boot via systemd-boot/rEFInd | shipped, QEMU-tested | `README.md:17`, `test/uefi-install.py` |
| Graphical session, OOBE, shell | shipped | `overlay/usr/bin/bulba-session:87-118` |
| Recovery UKI, entry and password gate | shipped | `scripts/build-uki.sh:115-123`, `installer/bulba-install.sh:424-435` |
| Recovery GUI or separate recovery partition | designed / absent | `README.md:263`, `docs/TASKS-100.md:275` |
| A/B update apply | in tree, not enabled | `docs/TASKS-100.md:102` |
| systemd-sysupdate | rejected | `docs/AB-UPDATES.md:32-41` |
| Package updates (`bulb upgrade`) | shipped | `rust/src/install.rs:278` |
| `bulb update` transaction wiring | stub | `rust/src/bin/bulb.rs:415-418` |
| bulba-boot as main loader | prototype | `README.md:267`, `boot/bulba-boot/README.md:77-83` |
| Secure Boot chain in firmware | scripts shipped; real-hardware validation separate | `README.md:186` |
| Full hardware regression | not done | `README.md:259-262` |
| Recipe sandbox strength | bwrap, not syscall-level | `docs/SECURITY.md:50-67` |

Older documents contain stale counts and states. `README.md:125`,
`docs/ROADMAP.md:306-309`, `docs/MODERN-STACK.md:15` and the recipe catalog
itself (`recipes/INDEX.toml`, `recipes/README.md:113`) were written at
different times; the tree now holds 65 recipe directories, 10 of them
untracked work from the running recipes wave, and the catalog updates when
that work commits. This document follows the code where they disagree.
