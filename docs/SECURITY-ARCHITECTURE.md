# Security architecture: GrapheneOS mechanisms on BulbaOS

BulbaOS targets x86_64 desktops and laptops with UEFI Secure Boot. GrapheneOS
targets ARM64 Pixel phones, so the comparison mixes mechanisms that port
cleanly (allocator, seccomp, verified boot, kernel mitigations) with mechanisms
that are bound to phone hardware (memory tagging). Status labels used below:

- **implemented**: shipped and wired up.
- **partial**: some layer is in place, another layer is missing (named).
- **evaluated-not-shipped**: built or measured, deliberately not enabled.
- **not implemented**: absent, with the reason.
- **not applicable**: no equivalent surface on this platform.

## Mechanism table

| GrapheneOS mechanism | Applies on x86 desktop? | What we do | Status |
|---|---|---|---|
| Memory tagging (MTE) | No. MTE is ARM64/Pixel hardware; x86 has no equivalent tagging extension. Nearest x86 mechanism is Intel CET. | CET branch protection (IBT) is on (`kernel/config:529`). CET shadow stack kernel support is now on (`kernel/config:536`, `CONFIG_X86_USER_SHADOW_STACK=y`). Userspace SHSTK is not active yet because glibc is built without CET (see below). | partial |
| hardened_malloc | Yes, upstream supports x86_64. | Built from the GrapheneOS source at tag `2026121000`, pinned by sha256. Shipped as an opt-in library, not a global preload. | implemented as opt-in |
| Verified boot (AVB + hardware root of trust) | Yes, in the UEFI form: Secure Boot instead of Android Verified Boot. | Own PK/KEK/db keys; systemd-boot/rEFInd, EFI-stub kernel, all four UKIs (live, A, B, recovery) and live GRUB are signed and the signatures checked at build time. Kernel modules are signed with `MODULE_SIG_FORCE=y`. No shim: on a machine with Microsoft keys the BulbaOS certificate must be enrolled once. | implemented with own keys |
| Sandboxing (per-app seccomp-bpf) | Yes for seccomp, no for the per-app model. | systemd sandboxing drop-ins for the shipped services (see below). The graphical session itself is unfiltered. There is no per-app sandbox. | partial |
| Exploit mitigations (kernel and allocator) | Mostly. | Kernel hardening baseline below, plus hardened_malloc available. | implemented/partial |
| App isolation (per-app UID, storage scopes, permission toggles) | Not in the same form. | No per-app isolation like GrapheneOS. A Flatpak/portal sandbox is future work. | not implemented |
| Auto-reboot after inactivity | Yes. | None. The A/B fallback service retires failed slots instead. | not implemented |
| USB device control | Yes. | usbguard is not shipped. | not implemented |
| Per-app network and sensor toggles | Only with an app sandbox to attach them to. | No app sandbox, so no toggles. | not applicable yet |
| Secure app spawning (zygote model) | No. | Different process model: systemd services and a Wayland session, no per-app zygote. | not applicable |

## Kernel exploit mitigations (KSPP-style checklist)

Checked against `kernel/config` (symbols quoted from the file):

| Mitigation | Config | Value |
|---|---|---|
| Kernel ASLR | `RANDOMIZE_BASE`, `RANDOMIZE_MEMORY` | on |
| Kernel/module W^X | `STRICT_KERNEL_RWX`, `STRICT_MODULE_RWX` | on |
| Stack protector | `STACKPROTECTOR_STRONG` | on |
| Compile-time bounds checks | `FORTIFY_SOURCE` | on |
| Stack/heap canaries and usercopy checks | `VMAP_STACK`, `HARDENED_USERCOPY` | on |
| Allocator freelist hardening | `SLAB_FREELIST_HARDENED`, `SLAB_FREELIST_RANDOM` | on |
| Page allocator randomization | `SHUFFLE_PAGE_ALLOCATOR` | on |
| Zero memory on alloc | `INIT_ON_ALLOC_DEFAULT_ON` | on |
| Zero memory on free | `INIT_ON_FREE_DEFAULT_ON` | **not set** |
| Kernel stack offset randomization | `RANDOMIZE_KSTACK_OFFSET_DEFAULT` | on |
| Control-flow integrity (CFI) | `CFI_CLANG` | **not enabled** (needs Clang LTO); IBT is on (`X86_KERNEL_IBT`) |
| Struct layout randomization | `RANDSTRUCT_NONE` | **not enabled** (`GCC_PLUGINS=n`) |
| Zero caller-used registers | `ZERO_CALL_USED_REGS` | **not set** |
| KPTI | `MITIGATION_PAGE_TABLE_ISOLATION` | on |
| Retpoline / BHI | `MITIGATION_RETPOLINE`, `MITIGATION_SPECTRE_BHI` | on |
| Module signature enforcement | `MODULE_SIG_FORCE` | on |
| kexec image signature | `KEXEC_SIG` | on (not forced) |
| Lockdown | `LOCK_DOWN_KERNEL_FORCE_NONE` | **not forced** |
| Unprivileged BPF | `BPF_UNPRIV_DEFAULT_OFF` | off (hardened) |
| dmesg restriction | `SECURITY_DMESG_RESTRICT` | on |
| ptrace scope | `SECURITY_YAMA` | on |
| User shadow stack | `X86_USER_SHADOW_STACK` | on (new) |

`USERFAULTFD` and `IO_URING` remain enabled; both widen the kernel attack
surface and are candidates for a later review.

## Intel CET shadow stack

What changed:

- `kernel/config:536` is now `CONFIG_X86_USER_SHADOW_STACK=y`; the
  auto-selected `CONFIG_ARCH_HAS_USER_SHADOW_STACK=y` appeared and
  `CONFIG_X86_DISABLED_FEATURE_USER_SHSTK` disappeared. Kconfig dependencies
  are satisfied: `AS_WRUSS=y` (`kernel/config:869`), `PER_VMA_LOCK=y`
  (`kernel/config:1346`) and `X86_64`.
- `kernel/mkconfig.sh` now passes `--set-val X86_USER_SHADOW_STACK y`, so
  regeneration keeps it. `./kernel/mkconfig.sh` exits 0 and the diff is exactly
  the three lines above.
- The kernel was **not rebuilt** yet. Exact next step:
  `make -C buildroot linux-rebuild` (or the next `make iso`).

Userspace status, verified from the build tree:

- Target glibc is 2.44 (`buildroot/package/glibc/glibc.mk:10`).
- `glibc.mk` does not pass `--enable-cet`. glibc then falls back to
  `libc_cv_compiler_default_cet` (`configure.ac:383-394`), which is `no`:
  Buildroot GCC 15.3.0 does not predefine `__CET__` (checked with
  `-dM -E`). The glibc build log records `libc_cv_compiler_default_cet=no`.
- Exact follow-up: add `--enable-cet` to the glibc configure options (a new
  `patches/buildroot/0012-glibc-cet.patch`), rebuild the toolchain with
  `make -C buildroot toolchain`, then measure the performance impact (CET is
  already hardware-supported on Intel CPUs since 2020 per the Kconfig help)
  before enabling it by default. Even with glibc CET, applications opt in
  through glibc's shadow-stack tunables.

Honest limit: MTE detects spatial and temporal memory errors at byte
granularity; CET shadow stack only protects return addresses. They are not
equivalents, x86 has nothing closer.

## Service sandboxing

Drop-ins live under `overlay/etc/systemd/system/<unit>.d/10-hardening.conf`
and are installed with the overlay.

| Unit | Protections applied | Deliberately left out |
|---|---|---|
| `bulba-session` | `ProtectSystem=strict` with `/home /run /tmp /var/tmp /var/lib/bulba` writable, `PrivateTmp`, `RestrictSUIDSGID`, `ProtectKernelModules`, `ProtectControlGroups`, `LockPersonality` | `NoNewPrivileges` (the session runs `sudo -n systemctl restart` after OOBE, `bulba-session:115`), `ProtectKernelTunables` (the compositor may write backlight sysfs), syscall and address-family filters, `MemoryDenyWriteExecute` (GL/JIT) |
| `bulba-hw` | full set: `NoNewPrivileges`, `ProtectSystem=strict` + `/etc/bulba /etc/modprobe.d /run`, `ProtectHome`, `PrivateTmp`, `RestrictSUIDSGID`, kernel tunables/modules/control groups, `AF_UNIX AF_NETLINK`, `@system-service`, `MemoryDenyWriteExecute` | none known |
| `bulba-power` | same set but `ProtectKernelTunables=no` | kernel tunables are the point of the unit (cpufreq/EPP/ASPM/HDA writes) |
| `bulba-theme` | full set + `/etc/bulba /etc/gtk-3.0 /etc/gtk-4.0` | none known |
| `bulba-firewall` | full set + `@module`, `ProtectKernelModules=no` | module loading is required by the unit |
| `bulba-scrub` | full set | runtime scrub behaviour is unproven under `ProtectSystem=strict` |
| `bulba-net-audit` | full set, `AF_UNIX AF_NETLINK AF_INET AF_INET6` | none known |
| `bulba-oobe-apply` | adds `RestrictSUIDSGID`, kernel tunables/modules/control groups, address families, `@system-service` to the existing `PrivateTmp`/`ProtectSystem=strict`/`NoNewPrivileges` | none known |
| `seatd` | `NoNewPrivileges`, `ProtectSystem=strict` + `/run`, `ProtectHome`, `PrivateTmp`, `RestrictSUIDSGID`, kernel tunables/modules/control groups, `AF_UNIX` | syscall filter: seatd passes DRM/input fds, not validated at runtime |
| `bulba-ab-fallback` | `NoNewPrivileges`, `ProtectHome=read-only`, `PrivateTmp`, `RestrictSUIDSGID`, kernel tunables/modules/control groups, `AF_UNIX` | `ProtectSystem` and syscall filter: the rollback writes the ESP and A/B slot state and may mount subvolumes |

Static check:

```
systemd-analyze verify --root=overlay <unit>.service
```

All ten units parse. Five return 0 immediately; five report only missing
executables (`/bin/sh`, `/usr/sbin/nft`, `/usr/bin/bulba-oobe-apply`,
`/usr/bin/seatd`, `/usr/bin/bulb`) because the overlay does not contain the
built binaries. Re-run in a copy of the overlay with stub executables at those
paths: nine units return 0, and `bulba-ab-fallback` returns 1 only because
`Documentation=man:bulb(1)` cannot be rendered on the host.

Runtime gate: **scoped out of this change**. Validating the drop-ins needs a
rebuilt ISO (new kernel plus overlay) and one UEFI install boot:

```
make iso
python3 test/uefi-install.py --bootloader systemd-boot
# in the guest: systemctl --failed  -> expect 0 failed units
```

The kernel change alone forces a full kernel rebuild, so this gate belongs to
the next ISO build, not to this config-level change.

## hardened_malloc

- Source: GrapheneOS/hardened_malloc, tag `2026121000`.
- Tarball sha256:
  `ed6c07071408d9312b1546a16c699123e133378af648fa171d77f499f6009874`
  (pinned in the Buildroot package hash).
- Native x86_64 build with host GCC 16.2: rc 0, `out/libhardened_malloc.so`.
- Cross build with the Buildroot GCC 15.3 toolchain (`CONFIG_NATIVE=false`):
  rc 0, same library.
- Buildroot package: `patches/buildroot/0011-hardened-malloc.patch` adds
  `package/hardened-malloc` and the `BR2_PACKAGE_HARDENED_MALLOC` symbol;
  `config/bulba_defconfig` enables it. `make -C buildroot hardened-malloc`
  exits 0 and installs `/usr/lib/libhardened_malloc.so` into the target tree;
  nothing preloads it.
- Preload test, only the launcher (`de/target/release/bulba-launcher`) under
  Xvfb, three runs each with a peak-RSS probe:
  - baseline: 329180 / 285816 KiB (one run exited 101 during startup)
  - preloaded: 316244 / 314980 KiB (one run exited 101 during startup)
  - the launcher stayed running with the preload (no allocator crash), and
    the peak RSS difference (mean 315.6 MiB preloaded vs 307.5 MiB
    baseline) is inside the run-to-run spread (baseline range 279-321 MiB),
    so no regression is measurable from this sample. A larger sample would
    be needed to quantify it.
- Deliberately not preloaded into Mesa/GL or the whole session: one GUI
  process proves compatibility, not the full graphics stack.

## Not done, and why

- Auto-reboot after inactivity: no such timer; would need a policy for
  suspend/lid-closed desktops first.
- USB device control: usbguard is not packaged; Veilid choice of allowlist
  policy is a product decision.
- Per-app sandbox: Flatpak/portal work is a separate project; the session
  runs apps with the user's full ambient authority.
- Memory tagging: hardware absent on x86_64; CET shadow stack is the nearest
  mechanism and is tracked above.
