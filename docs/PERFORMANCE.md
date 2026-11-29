# BulbaOS performance audit

Snapshot: 2026-11-29T14:09:43Z. Repository commit: `abcffbc`. The working tree was already dirty and another session was rebuilding generated artifacts during this audit. The final sizes below are a timestamped snapshot, not a reproducible release measurement. No kernel, defconfig, overlay, installer, or build script was changed for this report.

## Conclusion

BulbaOS already matches or exceeds several requested CachyOS features: PREEMPT_DYNAMIC, 1000 Hz, ntsync, zstd modules, zstd zram with zswap disabled at runtime, MGLRU, THP, amd_pstate support, BBR/fq_codel runtime policy, Booster, and a bundled scx_lavd service.

The largest measured configuration gap is compiler optimization. The active default Buildroot config uses GCC 15.3.0, empty target flags, `-O2`, and no LTO. The checked-in v3 defconfig uses GCC 15.3.0, `-O3`, and `-march=x86-64-v3`, but it is not feature-equivalent to the default image and has no built output in this tree. The running CachyOS kernel uses Clang 23.1.5, ThinLTO, and the kernel `-O3` option.

Two existing settings violate the security and stability constraint: `split_lock_detect=off` disables split-lock detection, and `kernel.split_lock_mitigate=0` disables its active mitigation. `nowatchdog` is also present in every BulbaOS boot path. These should not be copied into a performance default.

There is no evidence yet that BulbaOS is faster than CachyOS. Boot time, game frame time, 1% lows, package install time, and idle RAM remain unmeasured for BulbaOS. The only runtime boot number in this report is one current-boot CachyOS sample on this host.

## Measurements

### Host and method

| Item | Measured value |
|---|---|
| Host kernel | `7.3.6-3-cachyos` |
| CPU | Intel Xeon E5-2640 v4, 10 cores, 20 threads |
| CPU ISA | AVX2 present, AVX-512 absent, so this host is x86-64-v3 capable and not x86-64-v4 capable |
| RAM | 64,177 MiB |
| Final load average | 6.10 / 8.52 / 7.06 on 20 CPUs |
| Final available memory | 39,255 MiB |
| Cross compiler | `x86_64-buildroot-linux-gnu-gcc-15.3.0.br_real`, version 15.3.0 |
| CachyOS kernel compiler | Clang 23.1.5 |
| CachyOS userspace packages measured | Mesa 26.3.1, LLVM 23.1.5, GCC 16.2.1, scx-scheds 1.1.5, ananicy-cpp 1.2.0 |

No heavy benchmark was run. Load stayed below the 20-CPU count and available memory stayed above 10%. Commands were read-only except for writing this report.

### Cross-toolchain target flags

Measured with the Buildroot cross compiler:

```sh
buildroot/output/host/bin/x86_64-buildroot-linux-gnu-gcc-15.3.0.br_real -Q --help=target
buildroot/output/host/bin/x86_64-buildroot-linux-gnu-gcc-15.3.0.br_real \
  -Q -O3 -march=x86-64-v3 -mtune=generic --help=target
```

| Flag | Default cross GCC | Simulated v3 profile |
|---|---|---|
| `-march` | `x86-64` | `x86-64-v3` |
| `-mtune` | `generic` | `generic` |
| `-m64` | enabled | enabled |
| AVX | disabled | enabled |
| AVX2 | disabled | enabled |
| AVX-512F | disabled | disabled |
| BMI1 | disabled | enabled |
| BMI2 | disabled | enabled |
| F16C | disabled | enabled |
| FMA | disabled | enabled |
| LZCNT | disabled | enabled |
| MOVBE | disabled | enabled |

The v3 query is a simulation using the default tree's compiler. `buildroot-v3/output/host/bin` does not exist, so no separate v3 toolchain was measured.

### Active build configuration

| Config | Measured state | Evidence |
|---|---|---|
| Default Buildroot | GCC 15.3.0, `BR2_TARGET_OPTIMIZATION=""`, `BR2_OPTIMIZE_2=y`, LTO off | `buildroot/.config:176-178`, `buildroot/.config:210`, `buildroot/.config:376-381` |
| Default hardening | PIC/PIE, strong SSP, full RELRO, FORTIFY_SOURCE=1 | `buildroot/.config:403-417` |
| v3 Buildroot | GCC 15.3.0, `-march=x86-64-v3 -mtune=generic`, `BR2_OPTIMIZE_3=y` | `buildroot-v3/.config:176-178`, `buildroot-v3/.config:210`, `buildroot-v3/.config:377` |
| Checked-in v3 defconfig | `BR2_OPTIMIZE_3=y`, v3 target flags | `config/bulba_v3_defconfig:80-81` |
| Checked-in kernel config | GCC 16.2.1 metadata, `CONFIG_CC_OPTIMIZE_FOR_PERFORMANCE=y`, `CONFIG_LTO_NONE=y`, zstd kernel compression | `kernel/config:5-16`, `kernel/config:61`, `kernel/config:294`, `kernel/config:968` |
| Built kernel config | Buildroot GCC 15.3.0, gzip kernel compression | `buildroot/output/build/linux-custom/.config`, diffed against `kernel/config`; Buildroot selects gzip at `buildroot/.config:516` and `buildroot/.config:521` |
| Bulb package manager | `opt-level=3`, thin LTO, one codegen unit, abort-on-panic, stripped | `rust/Cargo.toml:42-47` |
| Desktop build | Release build, cross linker, only an rpath rustflag; no explicit LTO or target CPU | `scripts/build-de-target.sh:24-35` |
| Package compression | zstd level 22 with checksum | `rust/src/pkg.rs:99-103` |

The checked-in kernel config and the built kernel config have different SHA-256 hashes. The diff is mostly compiler metadata and compression choice, not the scheduler or memory options audited here. A clean comparison must regenerate and build from one declared toolchain.

The v3 defconfig is not an optimization-only variant of the default. Its entire file is `config/bulba_v3_defconfig:1-98`, and it omits default-image components including NetworkManager, linux-firmware selections, systemd-analyze, and Booster. Compare those against `config/bulba_defconfig:91-95`, `config/bulba_defconfig:107-126`, `config/bulba_defconfig:138-139`, and `config/bulba_defconfig:172-173`. Any v3 versus default benchmark currently changes software composition as well as compiler flags.

### Artifact sizes

| Artifact | Bytes | MiB | SHA-256 |
|---|---:|---:|---|
| `build/bulbaos.iso` | 1,619,619,840 | 1,544.59 | `516c1f71def2d2a4e837932fdd73cd1ef6bebb952af24060441c1b1427355cd4` |
| `build/iso/bulba/rootfs.squashfs` | 1,565,159,424 | 1,492.65 | `de8ddf189f70b977a829591a1aea2e98d7754b6543c5777978e5de74e22628c4` |
| `buildroot/output/images/rootfs.squashfs` | 1,279,012,864 | 1,219.76 | Not recorded in the final snapshot |
| `build/initramfs-live.img` | 715,134 | 0.68 | Not recorded in the final snapshot |
| `buildroot/output/images/bzImage` | 19,862,400 | 18.94 | Not recorded in the final snapshot |

The final `du -sh buildroot/output/target` result was 2.8 GiB. The target tree was changing during the audit, so its subdirectory sizes are not reported as a consistent final snapshot.

Older repository numbers are historical, not current measurements:

- `.bulba/memory.md:14` records modules dropping from 520 MB to 122 MB, a target rootfs from 900 MB to 503 MB, and an ISO from 241 MB to 271 MB.
- `.bulba/memory.md:16` records a 545 MB target and 279 MB ISO.
- `docs/PLAN.md:8` records 67 MB RAM, a 229 MB rootfs, and a 19 MB bzImage for an earlier minimal edition.

The current ISO is about 1.51 GiB. The older 229 to 279 MB figures must not be used as the baseline for a new performance claim.

### Same-host CachyOS reference

These are observations of the running host, not proof of CachyOS defaults on a clean installation.

| Item | Running CachyOS state |
|---|---|
| Kernel optimization | `CONFIG_CC_IS_CLANG=y`, Clang 23.1.5, `CONFIG_LTO_CLANG=y`, `CONFIG_LTO_CLANG_THIN=y`, `CONFIG_CC_OPTIMIZE_FOR_PERFORMANCE_O3=y` |
| Scheduler | PREEMPT_DYNAMIC, 1000 Hz, sched_ext present; scx_lavd service not found and inactive |
| BORE | No `CONFIG_SCHED_BORE` in the running kernel config |
| ananicy-cpp | Installed, enabled, active |
| irqbalance | Not installed, service not found |
| gamemode | Not installed, service not found |
| Memory | MGLRU enabled (`0x0007`), THP `always`, swappiness 150, page-cluster 0 |
| zram | zstd, 62.7 GiB disk size, 10.2 GiB source data, 6.1 GiB compressed data |
| Network | fq_codel, runtime congestion control `cubic`; BBR is built as a module |
| CPU frequency | `intel_cpufreq` on this Intel host |
| Security-relevant runtime | `kernel.split_lock_mitigate=0`, `nowatchdog` on the kernel command line, CPU mitigations enabled |

One current-boot sample:

```text
Startup finished in 1.261s (kernel) + 4.016s (initrd) + 10.738s (userspace) = 16.016s
graphical.target reached after 10.737s in userspace.
```

The critical chain included `NetworkManager-wait-online.service` at 5.997s and `docker.service` at 1.192s. This is not a controlled CachyOS baseline and cannot be compared with an unmeasured BulbaOS boot.

`/etc/makepkg.conf:46` contains local `-march=native -O3` flags and `/etc/makepkg.conf:102` enables `lto`. Those are host build settings, not evidence about prebuilt CachyOS repository packages.

## Current BulbaOS inventory

| Area | Current state | Exact evidence |
|---|---|---|
| Kernel source and config | Linux 7.3.6 custom config; Buildroot installs the kernel into the target | `config/bulba_defconfig:18-24` |
| Kernel generator | Sets 1000 Hz, ntsync, sched_ext, BBR string, EFI, storage, zstd modules, zram, namespaces, seccomp, and no kernel LTO | `kernel/mkconfig.sh:10-23`, `kernel/mkconfig.sh:27-57` |
| PREEMPT | `CONFIG_PREEMPT=y`, `CONFIG_PREEMPT_DYNAMIC=y`, lazy off | `kernel/config:145-152` |
| Timer frequency | `CONFIG_HZ_1000=y`, `CONFIG_HZ=1000` | `kernel/config:543-548` |
| sched_ext | `CONFIG_SCHED_CLASS_EXT=y`; scx_lavd 1.1.5 binary is copied if present | `kernel/config:154`, `scripts/mkiso.sh:36-38` |
| scx_lavd policy | `--autopilot`, no restart, nice -10, unlimited memlock; enabled in the staged target | `overlay/etc/systemd/system/scx_lavd.service:1-15` |
| BORE | No `CONFIG_SCHED_BORE` in `kernel/config` | `kernel/config`, full symbol search |
| ntsync | `CONFIG_NTSYNC=y` | `kernel/config:2799` |
| Module compression | zstd, compress all, module decompression enabled, BTF for modules disabled | `kernel/config:1086-1091`, `kernel/config:12033` |
| zswap | Built with zstd default, but disabled by `zswap.enabled=0` in live, UKI, and installed command lines | `kernel/config:1195-1204`, `scripts/mkiso.sh:78-86`, `scripts/build-uki.sh:24`, `installer/bulba-install.sh:140` |
| zram | Module uses zstd backend and default; service creates 50% of RAM swap at priority 100 | `kernel/config:2704-2718`, `overlay/etc/systemd/system/bulba-zram.service:1-12`, `overlay/usr/bin/bulba-zram:4-11` |
| MGLRU | `CONFIG_LRU_GEN=y`, enabled by default | `kernel/config:1341-1344` |
| THP | Always mode; shmem and tmpfs huge pages set to never | `kernel/config:1280-1288` |
| amd_pstate | Driver built, active mode default, `amd_pstate=active` on all BulbaOS boot paths | `kernel/config:753-757`, `scripts/mkiso.sh:78-86`, `scripts/build-uki.sh:24`, `installer/bulba-install.sh:140` |
| BBR | Built in, runtime sysctl selects BBR; compiled default is still cubic | `kernel/config:1466-1470`, `overlay/etc/sysctl.d/99-bulba.conf:10-11` |
| qdisc | fq_codel built in and selected at runtime | `kernel/config:1960-1974`, `overlay/etc/sysctl.d/99-bulba.conf:10` |
| Memory sysctls | swappiness 100, page-cluster 0, VFS pressure 50, 256 MiB dirty bytes | `overlay/etc/sysctl.d/99-bulba.conf:2-7` |
| Split-lock security | Detection disabled on the command line and active mitigation disabled by sysctl | `scripts/mkiso.sh:78-86`, `scripts/build-uki.sh:24`, `installer/bulba-install.sh:140`, `overlay/etc/sysctl.d/99-bulba.conf:8` |
| Watchdog | `nowatchdog` in all BulbaOS boot command lines; lockup and hung-task detectors remain compiled | `scripts/mkiso.sh:78-86`, `scripts/build-uki.sh:24`, `installer/bulba-install.sh:140`, `kernel/config:12130-12146` |
| CPU mitigations | Enabled, including PTI, retpoline, SRSO, GDS, RFDS, Spectre, MDS, TAA, L1TF, and Retbleed | `kernel/config:593-618` |
| Kernel hardening | Strong stack protector, FORTIFY_SOURCE, hardened usercopy, KASLR, freelist randomization, page allocator shuffle | `kernel/config:564-568`, `kernel/config:964-965`, `kernel/config:1224-1231`, `kernel/config:11520-11522` |
| Live initramfs | Static BusyBox, zstd level 19, about 0.68 MiB | `scripts/mkinitramfs.sh:7-30` |
| Installed initramfs | Booster build runs in the target chroot; failure removes the image and continues without it | `installer/bulba-install.sh:106-110` |
| Booster contents | Btrfs/ext4/storage/LUKS/TPM/NVIDIA modules plus three desktop binaries | `buildroot/output/target/etc/booster.yaml:1-21` |
| Live rootfs | zstd level 22 squashfs, 1 MiB block size, all host CPUs | `scripts/mkiso.sh:67-69` |
| Firmware | Post-build replaces the selected firmware tree with the full linux-firmware copy | `scripts/post-build.sh:21-35` |
| Zen | Post-build copies Zen into the live rootfs when present | `scripts/post-build.sh:93-111` |
| Mesa | LLVM enabled, iris/radeonsi/llvmpipe, AMD/Intel/SWRAST Vulkan, monolithic gallium library exposed through driver symlinks | `config/bulba_defconfig:71-82`, `scripts/post-build.sh:58-69` |
| LLVM | X86 target plus AMDGPU | `buildroot/.config:2797-2800` |
| Mesa version | Buildroot pins 25.3.5; running CachyOS host has 26.3.1 | `buildroot/package/mesa3d/mesa3d.mk:8-10` |
| irqbalance | Disabled in the active Buildroot config | `buildroot/.config:3476` |
| ananicy-cpp | No Buildroot package or active config found | Buildroot package tree and `buildroot/.config` search |
| gamemode | No Buildroot package found; `bulba-power performance` already owns CPU/EPP/governor/ASPM policy | `overlay/usr/bin/bulba-power:14-37` |
| Package format | Deterministic zstd-22 tar with metadata, manifest, and payload | `rust/src/pkg.rs:96-123` |
| Benchmark support | QEMU serial boot/RAM harness exists, but no committed result file was found | `scripts/bench.py:100-115`, `scripts/bench.py:144-173` |
| Boot work status | Boot measurement and optimization are still TODO | `docs/PLAN.md:19` |

An intermediate target snapshot contained both `libgallium-25.3.5.so` and `libgallium-26.1.8.so`, while the DRI symlinks selected 25.3.5. The target changed again before the final snapshot. This is evidence that incremental output must be cleaned before timing, not a claim about the final tree.

`/lib` and `/usr/lib` in the target are the same merged-usr directory. An intermediate firmware measurement of 740 MiB through both paths was one tree, not two copies.

## Feature comparison and prioritized actions

"CachyOS target" is the feature list in the task. Host observations are called out separately. Impact is qualitative because BulbaOS runtime results do not exist yet.

| Feature | BulbaOS now | CachyOS target / same-host observation | Gap | Action | Risk | Metric |
|---|---|---|---|---|---|---|
| x86-64-v3/v4 builds | Generic default; separate v3 defconfig with `-O3`; v4 absent | Target: v3/v4 variants. Host local makepkg uses `-march=native`, which is not package proof | High for v3 packaging; v4 unsafe as default | Make the v3 image feature-equivalent, keep a generic fallback, require CPUID gating. Do not ship v4 as default | Medium. Pre-v3 CPUs fail on v3; this host cannot run v4 | `gcc -Q --help=target`, `readelf -n`, boot matrix, MangoHud |
| Userspace `-O3` | Default `-O2`; v3 `-O3`; Bulb already `-O3` | Target: `-O3` | High on default image | Use the existing v3 lines for a separate image, then compare against generic `-O2` | Medium. Code size and compiler edge cases | Package install time, DE startup, frame time, binary size |
| Kernel `-O3` | `CONFIG_CC_OPTIMIZE_FOR_PERFORMANCE=y`, no `_O3` symbol | Host: `CONFIG_CC_OPTIMIZE_FOR_PERFORMANCE_O3=y` | High configuration gap, runtime gain unknown | Test an O3 kernel in a separate image; do not replace the baseline first | High. Kernel compiler bugs and driver compatibility | Boot, cyclictest if available, game 1% low, full driver tests |
| LTO | Buildroot off; kernel `LTO_NONE`; Bulb thin LTO; DE has no explicit LTO | Host kernel: Clang ThinLTO. Target: LTO packages | High for kernel/DE, low for Bulb | Test DE thin LTO and kernel Clang ThinLTO separately. Avoid global Buildroot LTO | Medium to high. Build time/RAM and link failures | Build time, binary size, frame time, install time |
| BOLT/PGO | Not found | Target: BOLT/PGO | Unknown | Defer until a stable workload profile exists | High. Profile bias and reproducibility | Representative workload before/after, p95 and 1% low |
| BORE | Absent | Target: BORE or sched_ext. Host has no `CONFIG_SCHED_BORE` | No gap if scx wins | Do not add an out-of-tree scheduler patch before scx is measured | High. Kernel patch maintenance | Frame time, 1% low, latency, stalls |
| sched_ext / scx_lavd | Kernel support and 1.1.5 service enabled with `--autopilot` | Target: scx_lavd. Host package installed but service inactive | Feature present, benefit unmeasured | A/B EEVDF, `--autopilot`, and `--performance`; keep disable path | Medium. Scheduler regressions and power use | MangoHud p95/p99 frame time, 1% low, CPU use |
| PREEMPT | Full PREEMPT plus dynamic, lazy off | Target and host: PREEMPT_DYNAMIC | None | Keep | Low | `uname`/config, latency trace |
| 1000 Hz | Enabled | Target and host: 1000 Hz | None | Keep | Low | Timer latency, power |
| ntsync | Built in | Host: module | BulbaOS is not worse | Keep | Low | Wine/Proton test when available |
| zstd modules | Enabled, compress all, stripped install path documented | Target and host: enabled | None | Keep; measure current module tree after clean build | Low | Module disk size, load latency |
| zram and zswap | zstd zram at 50% RAM, priority 100; zswap disabled in all boot paths | Target: zram with zswap off. Host: zram active and zswap compiled/default on | BulbaOS policy matches the requested target | Keep; verify runtime state after install | Low. Compression CPU and swap latency | `zramctl`, `/proc/swaps`, `vmstat`, `smaps_rollup` |
| MGLRU | Enabled by default | Target and host: enabled | None | Keep | Low | Reclaim latency, memory workload |
| THP | Always; shmem/tmpfs never | Target: THP. Host: always with shmem/tmpfs advise | Small policy gap | A/B `madvise` only if game latency regresses | Medium. Throughput versus latency tradeoff | `AnonHugePages`, frame time, memory |
| amd_pstate | Built, active mode, cmdline active | Target: active. Host Intel uses `intel_cpufreq` | None on AMD | Keep; validate on real AMD hardware | Low | Frequency, EPP, frame time, power |
| BBR/fq_codel | Runtime BBR and fq_codel; compiled default cubic | Target: BBR/fq_codel. Host runtime cubic/fq_codel | Config correctness gap, runtime feature present | Select `DEFAULT_BBR` in Kconfig and benchmark BBR versus cubic | Medium. Fairness and lossy-path behavior | `ss -tin`, controlled throughput, cold package install |
| ananicy-cpp | Absent | Target: present. Host: active | Medium for background contention | Use native cgroup weights only for measured offenders; do not add a daemon by default | Low to medium. Starving background work | `systemd-cgtop`, foreground 1% low |
| gamemode | Absent; `bulba-power performance` exists | Target: gamemode. Host: not installed | Medium for launch policy | Expose the existing power profile through game launch and restore the prior profile | Medium. Power, heat, restore bugs | Frame time, power, temperature |
| irqbalance | Disabled | Target: enabled. Host: not installed | Low, workload-dependent | Test `BR2_PACKAGE_IRQBALANCE=y` only if IRQ distribution is poor | Medium. IRQ migration jitter and extra RAM | `/proc/interrupts`, latency, MangoHud |
| split-lock detection | Disabled by cmdline and sysctl | Host also disables mitigation | Unsafe existing state | Remove `split_lock_detect=off`; set `kernel.split_lock_mitigate=1` | Performance cost on affected workloads, required for security | Sysctl value, kernel log, workload timing |
| Watchdog | `nowatchdog` in all boot paths | Host also uses `nowatchdog` | Stability tradeoff | Remove from the default; consider only a separately requested gaming profile | Small timer overhead, better hang detection | Boot, latency, lockup test |
| Mesa/LLVM | Mesa 25.3.5, LLVM 22.1, broad monolithic drivers | Host: Mesa 26.3.1, LLVM 23.1.5 | Version and build-policy gap, gain unknown | Clean baseline first; test a Mesa/LLVM update and trim unused drivers separately | High for GPU changes | Shader compile, Vulkan/OpenGL tests, MangoHud |
| Default compiler hardening | PIC/PIE, strong SSP, full RELRO, FORTIFY=1 | Target: optimized builds with hardening retained | No reason to remove hardening | Keep all current hardening while testing speed | Low | `readelf`, security tests, runtime tests |
| Booster/boot | Installed initramfs uses Booster; live uses BusyBox; no BulbaOS timing | Host current boot: 16.016s total, 4.016s initrd | Unmeasured | Measure installed Booster and live BusyBox paths separately, then trim only proven costs | Medium if early-boot modules are wrong | `systemd-analyze time`, `critical-chain`, initrd size |
| Package compression/install | zstd level 22; Bulb thin LTO | Host local makepkg uses zstd level 9, not a repository comparison | Unknown | Measure create, download, decompress, and install separately before changing level 22 | Low to medium. Larger downloads or slower creation | `/usr/bin/time -v bulb ...`, package size, cold/warm cache |
| Idle RAM | No current measurement; historical 67 MB note only | No controlled CachyOS comparison | Unknown | Capture an idle baseline with `smaps_rollup`, then remove unused services/drivers | Low if changes are reversible | Summed PSS/private dirty after fixed idle time |

## Safe change set

These are proposals only. None was applied.

### 1. Restore security and stability defaults

Remove `split_lock_detect=off` and `nowatchdog` from:

- `scripts/mkiso.sh:78`, `scripts/mkiso.sh:82`, and `scripts/mkiso.sh:86`
- `scripts/build-uki.sh:24`
- `installer/bulba-install.sh:140`

Replace:

```conf
kernel.split_lock_mitigate = 0
```

with:

```conf
kernel.split_lock_mitigate = 1
```

in `overlay/etc/sysctl.d/99-bulba.conf:8`.

The kernel source confirms that sysctl 0 skips the 10 ms delay and global bus-lock semaphore used by the mitigation, while the default is 1. See `kernel/linux-7.3.6/arch/x86/kernel/cpu/bus_lock.c:50-63` and `kernel/linux-7.3.6/arch/x86/kernel/cpu/bus_lock.c:248-264`. The boot parameter documentation defines `off` as "not enabled" and `warn` as the default on supported CPUs at `kernel/linux-7.3.6/Documentation/admin-guide/kernel-parameters.txt:7260-7277`.

Expected effect: neutral to slower on split-lock-heavy workloads. Risk: low for system stability, positive for denial-of-service resistance. Measure the runtime sysctl, kernel log, and the same workload before and after.

### 2. Fix the compiled BBR default

Replace the string assignment in `kernel/mkconfig.sh:13` with choice symbols:

```sh
--set-val TCP_CONG_BBR y --set-val DEFAULT_BBR y --set-val DEFAULT_CUBIC n \
```

Do not rely on `--set-str DEFAULT_TCP_CONG bbr`. `DEFAULT_TCP_CONG` is derived from the selected choice at `kernel/linux-7.3.6/net/ipv4/Kconfig:681-738`. After `make olddefconfig`, verify:

```text
CONFIG_DEFAULT_BBR=y
CONFIG_DEFAULT_TCP_CONG="bbr"
```

Expected effect: no change when the existing sysctl already selects BBR. It makes early boot and minimal environments match the declared policy. Risk: low. Measure retransmits, throughput, and package install on the same network path.

### 3. Make the v3 image comparable and keep a fallback

Base the v3 defconfig on the full default package set, then retain exactly these optimization lines:

```conf
BR2_OPTIMIZE_3=y
BR2_TARGET_OPTIMIZATION="-march=x86-64-v3 -mtune=generic"
```

Build and label two artifacts:

```text
bulbaos-generic.iso
bulbaos-v3.iso
```

Do not use `-march=native`. Do not make x86-64-v4 the default. This host has AVX2 but no AVX-512, so a v4 userspace image is not safe here.

Expected effect: potential userspace gains on v3 CPUs, currently unmeasured. Risk: medium because v3 code can fault on older CPUs and the current v3 package set differs. Measure boot, DE startup, MangoHud, package install, and binary size against the generic image.

### 4. Require a clean, reproducible baseline

Before timing, rebuild from a clean output directory and record:

```sh
sha256sum kernel/config buildroot/.config config/bulba_defconfig
buildroot/output/host/bin/x86_64-buildroot-linux-gnu-gcc -dumpfullversion
stat -c '%s %n' build/bulbaos.iso build/iso/bulba/rootfs.squashfs
```

Use one declared kernel compiler. The checked-in config records GCC 16.2.1 while the active Buildroot config builds with GCC 15.3.0. Resolve that mismatch before comparing compiler changes.

Expected effect: no direct speed gain. It removes stale Mesa libraries, stale firmware, and config drift from the measurement. Risk: low, but rebuild time and disk use increase.

## A/B candidates, not defaults

### Kernel Clang ThinLTO and O3

Test this kernel config fragment in a separate image, built with Clang:

```text
CONFIG_LTO_NONE=n
CONFIG_LTO_CLANG=y
CONFIG_LTO_CLANG_THIN=y
CONFIG_CC_OPTIMIZE_FOR_PERFORMANCE=n
CONFIG_CC_OPTIMIZE_FOR_PERFORMANCE_O3=y
```

The running CachyOS kernel proves this combination builds on this host. It does not prove BulbaOS drivers, BTF, or NVIDIA modules will work. Risk is high. Require full module, boot, suspend, and game tests. Keep the current GCC non-LTO kernel as rollback.

### Desktop thin LTO and v3 code generation

For the v3 desktop variant only, test:

```sh
export CARGO_PROFILE_RELEASE_LTO=thin
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-Wl,-rpath,/usr/lib -C target-cpu=x86-64-v3"
```

The current script sets only the rpath at `scripts/build-de-target.sh:27`. Expected effect: possible smaller/faster compositor and shell, unmeasured. Risk: medium. Link memory and build time rise, and the binary requires v3. Measure binary size, startup, frame time, and 1% low.

### scx_lavd scheduler modes

The bundled version is 1.1.5 and supports `--autopilot`, `--performance`, `--powersave`, and `--balanced`. The current unit uses `--autopilot` at `overlay/etc/systemd/system/scx_lavd.service:9`.

Use this order:

1. Disable the service for an EEVDF baseline.
2. Test `--autopilot`.
3. Test `--performance` for the gaming workload.

```sh
systemctl disable --now scx_lavd.service
```

Keep the service disabled if p95/p99 frame time or 1% low does not improve. Risk: medium. Measure power and temperature as well as frame time.

### Booster initramfs trimming

Booster is already integrated at `installer/bulba-install.sh:106-110`; this is not a missing feature. Its config includes desktop binaries at `buildroot/output/target/etc/booster.yaml:16-19` and NVIDIA modules at lines 13-15. Test removing early-boot items that are not required to mount and switch to the root filesystem. Generate the GPU module list from detected hardware rather than shipping all three NVIDIA modules to every machine.

Expected effect: smaller initrd and possibly faster installed boot, unmeasured. Risk: medium if storage, LUKS, TPM, or GPU drivers are removed incorrectly. Measure initrd size and `systemd-analyze time`.

### Mesa and LLVM

First clean the incremental tree. Then test these separately:

- Mesa 25.3.5 to 26.3.1.
- LLVM 22.1 to 23.1.5.
- Removal of unused softpipe/virgl drivers while retaining llvmpipe and SWRAST fallback.

Do not combine all three in one measurement. Risk is high for GPU regressions. Require OpenGL, Vulkan, shader compilation, VM, and fallback-driver tests.

### irqbalance

Candidate defconfig line:

```conf
BR2_PACKAGE_IRQBALANCE=y
```

Buildroot installs the systemd unit at `buildroot/package/irqbalance/irqbalance.mk:37-52`, but the service still needs enabling. Test only if `/proc/interrupts` shows poor distribution. Risk: medium. It adds glib2 and daemon RAM and can move IRQs during latency-sensitive work.

### ananicy replacement with native cgroup weights

There is no ananicy-cpp package in this Buildroot tree. Do not add a daemon until a noisy background service is measured. For a specific offender, use:

```ini
[Service]
CPUWeight=10
IOWeight=10
```

in `/etc/systemd/system/<unit>.service.d/10-bulba.conf`. Risk: low to medium. Validate that the background service still completes and foreground 1% low improves.

### Game power profile

Use the existing `bulba-power performance` path at `overlay/usr/bin/bulba-power:14-37` from a game launcher, then restore the previous profile. This avoids a new gamemode dependency. Risk: medium. Power and heat rise, and failed restoration can leave the machine in performance mode.

### THP policy

If games show latency spikes, test:

```text
transparent_hugepage=madvise
```

Do not change the default before the `always` baseline is measured. Risk: medium. It can reduce throughput or increase page faults. Record `AnonHugePages` from `smaps_rollup` with frame time.

### Package compression

Test level 10 as a separate publisher variant:

```rust
let mut enc = zstd::Encoder::new(f, 10)?;
```

This changes `rust/src/pkg.rs:100`. Level 22 mostly costs package creation time and download size. It is not a proven install-time bottleneck because decompression is a different operation. Measure create time, package size, download time, decompression time, and total install time independently.

## Rejected changes

- `mitigations=off`, `nopti`, `noibrs`, `spectre_v2=off`, `CONFIG_CPU_MITIGATIONS=n`, or disabling individual mitigations. These trade security for speed and are outside the requested default profile.
- Keeping `split_lock_detect=off` or `kernel.split_lock_mitigate=0`. The running CachyOS host also has mitigation disabled, but that is not a security baseline to copy.
- `nowatchdog` in the default image. It can hide hangs and weakens stability diagnostics. Consider it only in a separately requested gaming profile after measurement.
- Global `-Ofast` or `-ffast-math`. Buildroot itself warns that `-Ofast` may break packages at `buildroot/Config.in:608-618`.
- `-march=native` or x86-64-v4 as the default. Both reduce portability; this host cannot execute v4 code.
- Global `BR2_ENABLE_LTO=y` as the first change. Buildroot warns that it can increase build time by about five times with limited gains and only affects packages that explicitly enable LTO at `buildroot/Config.in:622-639`.
- An out-of-tree BORE patch before scx_lavd is measured. It adds kernel maintenance and stability risk without evidence of a win.
- Disabling module signatures, lockdown support, stack protector, FORTIFY_SOURCE, RELRO, PIE, KASLR, or freelist randomization for benchmark convenience.
- Claiming a CachyOS victory from compiler version numbers, ISO size, or one host boot sample. None is a controlled runtime comparison.

## Top five actions

1. Restore secure and stable defaults. Remove split-lock disabling and `nowatchdog`, then verify the runtime values. This is a gate for any speed claim, not an optimization.
2. Measure and trim the boot path. Compare live BusyBox and installed Booster separately with `systemd-analyze time`, `critical-chain`, and `blame`. Trim initrd contents only after the slow stage is known.
3. Build a feature-equivalent v3 `-O3` image with a generic fallback. Test desktop thin LTO and kernel Clang ThinLTO/O3 as separate variants. Do not combine them with a Mesa upgrade.
4. A/B scx_lavd and capture idle RAM. Compare EEVDF, `--autopilot`, and `--performance` with MangoHud p95/p99 frame time and 1% low. Sum PSS/private dirty from `/proc/<pid>/smaps_rollup` after a fixed idle period.
5. Measure package installation before tuning it. Fix the compiled BBR default, then separate create, download, decompress, and install time for zstd levels 22 and 10. Keep level 22 unless a measured stage improves.

## What remains unmeasured

- BulbaOS firmware, kernel, initrd, userspace, and graphical boot time.
- BulbaOS game average frame time, p95/p99 frame time, and 1% low.
- A controlled CachyOS versus BulbaOS comparison on the same hardware and workload.
- BulbaOS package create, download, decompress, and install time.
- BulbaOS idle RAM using `smaps_rollup`.
- Real AMD amd_pstate behavior, real NVIDIA/NVK behavior, laptop power and thermals.
- x86-64-v4 compatibility on capable hardware.
- BORE, BOLT, and PGO effects on BulbaOS workloads.
- THP `always` versus `madvise` in actual games.
- irqbalance benefit on this single-socket Xeon.
- Whether Mesa 26.3.1 or LLVM 23.1.5 improves BulbaOS frame time.
