# Performance budgets

Two kinds of numbers live here:

- **Size budgets, enforced.** `test/budgets.sh` checks the built artifacts and
  runs as the first step of `make check` (`make budget-check`). It fails only on
  a hard limit in the table below.
- **Memory and latency numbers, recorded only.** They need a booted system, so
  they are documented here (and in `docs/BOOT_TIME.md`) but not gated.

The goal is to keep BulbaOS small and fast without turning normal build
variation into a red gate. Limits are set with slack over the measured
2026-12-14 values.

## Running the gate

```sh
make budget-check          # or: ./test/budgets.sh
./test/budgets.sh --advisory   # WARN instead of FAIL, always exit 0
```

Rows are `PASS`, `FAIL`, `SKIP` or `WARN`. A missing artifact is a `SKIP` with
the reason, except `build/bulbaos.iso`, which is required and fails when absent
(build it with `make iso`). Exit status: 0 pass, 1 over budget, 2 usage error.

## Measured snapshot (2026-12-14)

Commands:

```sh
stat -c '%s %n' build/bulbaos.iso build/bulbaos-uefi.iso \
  build/iso/bulba/rootfs.squashfs buildroot/output/images/rootfs.squashfs \
  buildroot/output/images/bzImage build/bulb
du -sb buildroot/output/target/lib/firmware buildroot/output/target/lib/modules
stat -c '%s %n' de/target/release/bulba-*
```

| Metric | Current (bytes) | Hard budget | Rationale |
|---|---:|---:|---|
| ISO `build/bulbaos.iso` | 1,889,794,048 (1.76 GiB) | 2.2 GiB (2252 MiB) | Shipped artifact. GitHub Releases cap an asset at 2 GiB (`docs/TASKS-100.md` Q04), so the gate is a regression tripwire, not the publication limit: above 2 GiB the ISO is already unpublishable there. |
| Live squashfs `build/iso/bulba/rootfs.squashfs` | 1,731,411,968 (1.61 GiB) | 1.9 GiB (1945 MiB) | Dominates the ISO. zstd level 22 is already used. Falls back to `buildroot/output/images/rootfs.squashfs` (1,790,693,376) when `build/iso` is absent. |
| Kernel modules | 135,277,182 (129 MiB) | 150 MiB | All hardware modules in the live rootfs. Already zstd-compressed (`CONFIG_MODULE_COMPRESS_ZSTD=y`). |
| Firmware | 852,909,986 (813 MiB) | 950 MiB | Largest single `/usr/lib` entry. Full linux-firmware copy, zstd-compressed; the installer prunes per machine (`scripts/post-build.sh:23-39`). |
| Kernel `bzImage` | 19,872,448 (18.95 MiB) | 21 MiB | Boot kernel, gzip-compressed. |
| `bulb` | 5,287,640 (5.04 MiB) | 6 MiB | Package manager. The 5 MiB target is already exceeded, so 6 MiB is the regression gate until the binary is trimmed. |
| Each DE binary (`de/target/release/bulba-*`) | max 22,606,408 (21.6 MiB, `bulba-comp`) | 30 MiB | Installed copies are stripped and smaller (installed `bulba-comp` is 15,015,480). |

All rows pass at this snapshot. The tree is incremental: rebuild clean before
treating a `FAIL` as a real regression.

## Advisory inventory (not gated)

`buildroot/output/target` at the same snapshot. `/lib` is a merged-usr symlink
to `/usr/lib`, so each tree is counted once.

| Component | Bytes | Note |
|---|---:|---|
| `usr` | 2,707,616,541 | Entire userspace tree before squashfs; contains the rows below. |
| `opt/zen` | 433,078,204 | Zen Browser. Optional payload. |
| `boot` | 47,980,087 | `bzImage` (19,872,448) plus `initramfs-linux.img` (28,107,639) in the target. |
| Firmware | 852,909,986 | See budget table. |
| Modules | 135,277,182 | See budget table. |
| NVIDIA userspace libs | 899,791,730 | `libnvidia-*`, `libcuda*`, `libnvoptix*`, `libnvcuvid*`, `libcudadebugger*`. |
| Mesa (gallium + dri + Vulkan ICDs + gbm + GLX) | 140,501,565 | `libgallium-*.so`, `dri/`, `libvulkan_*.so`, `libgbm`, `libGLX_mesa`. |
| `libgallium` | 36,669,920 + 36,320,896 | Two versions present (26.1.8 and 25.3.5), about 73 MB total. Stale incremental output should be cleaned. |
| Vulkan ICDs | 67,065,128 | intel 22.1 MB, radeon 16.8 MB, nouveau 14.7 MB, lvp 13.4 MB. |
| LLVM | 105,156,680 | `libLLVM.so.22.1`. |
| ISO `build/bulbaos.iso` | 1,889,794,048 | Standard live ISO. |
| ISO `build/bulbaos-uefi.iso` | 2,413,879,296 (2.25 GiB) | Above the 2.2 GiB ISO budget. Not gated: the gate checks `build/bulbaos.iso` only. Decide whether it is a release artifact or shrink it. |

Minimal edition: `config/bulba_minimal_defconfig` exists but there is no
`buildroot/output-min` build tree, so there is no minimal image to measure.
A minimal build would use a separate output directory (`make O=...`).

## Memory numbers (recorded, not measured now)

No VM was booted for this document. These are earlier recorded values, useful
as a baseline only until re-measured.

| Scenario | RAM/PSS | Source |
|---|---:|---|
| Minimal edition, idle | 67 MB | Recorded: `docs/PLAN.md:8` (also session history); I04 target is <=100 MB |
| Console session, idle | 292 MB | Recorded in session history (not in the repo) |
| sway + foot | 367 MB | Recorded in session history (not in the repo) |
| `bulba-shell` PSS | ~107-130 MB | Recorded in session history (not in the repo) |

They are not reproducible from the repository alone. Re-measure with
`/proc/<pid>/smaps_rollup` (sum PSS) after a fixed idle period before quoting
them as current.

## What we do when a budget is exceeded

1. **Confirm it is real.** Rebuild the artifact clean, re-run
   `./test/budgets.sh`, and compare the byte count, not the rounded MiB.
2. **Locate the growth.** `du -sb <dir>/* | sort -rn` for disk, PSS per process
   for RAM. Do not raise a limit to hide a regression.
3. **Trim, in this order of measured impact:**
   - Firmware: prune hardware profiles instead of shipping all of
     linux-firmware (`scripts/post-build.sh:23-39`).
   - Mesa: remove stale duplicate `libgallium` versions, split drivers, drop
     unused Vulkan ICDs.
   - Modules: trim the kernel config; modules are already zstd-compressed.
   - NVIDIA userspace: split by GPU generation (about 900 MB today).
   - Zen: make it optional or drop it if it is not a default app.
   - DE binaries: release builds are stripped on install; check for unused
     crates and enable LTO before accepting growth.
   - `bulb`: thin LTO is already on; audit dependencies.
4. **Raise the budget only with a recorded reason.** Change
   `test/budgets.sh`, this table, and the rationale in one commit. A budget
   change without a measurement is rejected.

## Hardware-only metrics

These are not in this gate:

- Boot time budgets (first logo, live interactive, installed desktop):
  `docs/BOOT_TIME.md`, measured by `test/boot-timeline.py`.
- Suspend drain and wake time: `docs/ROADMAP.md` sleep slices (F12, F19, F20,
  F25, F26); needs real laptops.
- Power, thermals and frame time: hardware-dependent, see
  `docs/PERFORMANCE.md`.
