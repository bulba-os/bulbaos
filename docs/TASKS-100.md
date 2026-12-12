# BulbaOS — task list to ideal (150 tasks)

Manager-owned backlog. Every task runs as its own pipeline (research if needed →
1 implementer → 2 verifiers with different angles) and is ticked only when
`bulba pipeline next` prints PASS for that task. IDs are stable; a task closes
with a commit + the gate command output recorded in `.bulba/verify.md`.
Evidence base: wave-0 research reports r1–r6 (`.bulba/reports/`) plus the r7–r12
deep dives. Hardware-only gates are marked (HW) and never claimed from QEMU.

## A. Boot chain, UKI, Secure Boot (B01–B15)
- [ ] B01 UKI-first installer: copy signed `bulba.efi` to `/EFI/Linux/bulbaos.efi`, both loaders boot it, no raw kernel/initrd lines. Files: `installer/bulba-install.sh:199-250,373-378`, `scripts/build-uki.sh:57`. Gate: `test/uefi-install.py` PASS systemd-boot **and** refind.
- [ ] B02 Align UKI cmdline with installer (`subvol=@root`, swap resume). Files: `scripts/build-uki.sh:57`, `bulba-install.sh:213`. Gate: installed `/proc/cmdline` equals intended options in test.
- [ ] B03 UKI initramfs freshness: embedded `.initrd` == installer-generated image. Files: `build-uki.sh:42,69`, `mkiso.sh:59`, `bulba-install.sh:194-197`. Gate: section hash equals installed file hash.
- [ ] B04 Sign `bulba-boot.efi` (currently no signature table). Files: `scripts/sign-secureboot.sh:404-417`. Gate: `sbverify` OK, exactly 1 signature.
- [ ] B05 Kill silent-unsigned fallback in `mkiso-uefi.sh:30-35` (fail when keys exist but signing skipped; release mode requires keys).
- [ ] B06 Recovery UKI producer (`bulbaos-recovery.efi`, rescue cmdline). Files: `build-uki.sh`, `mkiso-uefi.sh:39-43`, `mkiso.sh`. Gate: `sbverify` OK + QEMU recovery boot to shell.
- [ ] B07 Recovery boot entry in installer (systemd-boot entry + bulba-boot selection). Files: `bulba-install.sh:217-249`. Gate: test boots recovery entry, default entry unchanged.
- [ ] B08 Secure Boot enrollment tool (PK→KEK→db via efivar/mokutil in QEMU idempotent). Files: new `overlay/usr/bin/bulba-secureboot-enroll`, `bulba-install.sh:208-210`. Gate (local): `test/secureboot.sh` + QEMU enroll run. Firmware acceptance (HW).
- [ ] B09 Hide or warn rEFInd choice until B01 passes (Advanced text currently presents a known-broken path). Files: `de/bulba-installer/src/main.rs:287-310`.
- [ ] B10 `bulba-boot` installer option + NVRAM entry, or formally defer with doc note. Files: `bulba-install.sh` new branch, `boot/bulba-boot/README.md:9` (fix 5s vs 1200ms drift). Gate: 8/8 cargo tests + QEMU live boot.
- [ ] B11 No-black boot: logo frame from firmware handoff to desktop, splash handoff to compositor with no text lines. Files: `de/bulba-splash`, kernel cmdline, `bulba-boot`. Gate: frame captures 0–10s show logo/bar only (QEMU shows the black-gap limit; final proof HW).
- [ ] B12 Boot counting + automatic fallback to previous/UKI slot after failed boots. Files: loader entries, `bulba-boot` logic. Gate: test with broken default entry boots fallback.
- [ ] B13 Measured-boot readiness: TPM PCR policy documented, no claim until HW. Files: docs + UKI sections. Gate: doc + `ukify inspect` output recorded.
- [ ] B14 `mkiso-uefi.sh` uses shared `build-uki.sh` (stop reinventing ukify: stub/splash/os-release pins). Files: `scripts/mkiso-uefi.sh:24-35`.
- [ ] B15 ESP layout audit: recovery UKI, `.auth` certs, fallback `BOOTX64.EFI` all present and signed in test assertions. Files: `test/uefi-install.py` ESP checks.

## B. Installer, OOBE, first run (B→I01–I18)
- [ ] I01 Zero-input installer GUI: preselect sole/largest internal disk. Files: `de/bulba-installer/src/main.rs:284,385-407`. Gate: ≤2 clicks to start install, 0 typed chars (screenshot + click-count test).
- [ ] I02 Merge Welcome→Disk (auto-advance), one Erase&Install confirmation naming the disk (replace checkbox+Install pair).
- [ ] I03 Installer i18n: all 5 languages (en/ru/de/fr/es), same default as OOBE. Files: `de/bulba-installer/src/main.rs`, shared strings. Gate: renders 5 locales in screenshot harness.
- [ ] I04 No-password install e2e: assert `oobe-pending`, locked placeholder (`passwd -S` = `!`), then OOBE → `oobe-done` + real user. Files: `test/uefi-install.py` new variant. Gate: PASS both variants.
- [ ] I05 Fix orphan locked `bulba` account when OOBE username ≠ placeholder. Files: `de/bulba-oobe-apply/src/main.rs:226-231`. Gate: apply tests cover rename + cleanup.
- [ ] I06 Sudoers placeholder sync safety: installer rewrite and overlay hardcode cannot drift (generate from one source or assert in test). Files: `overlay/etc/sudoers.d/50-bulba-oobe`, `bulba-install.sh:318`.
- [ ] I07 OOBE timezone picker via `timedatectl` autodetect + picker fallback (replace free-text-only). Files: `de/bulba-oobe/src/main.rs:266-269`, `validation.rs:54-66`.
- [ ] I08 Keyboard auto-selected from language (editable). Files: `de/bulba-oobe/src/main.rs:317-380`.
- [ ] I09 Username auto-derived from full name, editable. Files: `de/bulba-oobe/src/lib.rs`. Gate: derivation unit tests.
- [ ] I10 Password show toggle + strength hint (no meter theatre). Files: account page `main.rs:777-891`.
- [ ] I11 Network page: wired-link detection skips page; no modal error dialogs on entry (status text only). Files: `main.rs:555-640`.
- [ ] I12 Error labels placement fix (currently below action row, `main.rs:281,822-823`). Gate: screenshot shows errors above buttons.
- [ ] I13 `bulba-hello` first-run app: welcome tour, bring-your-files (copy from other disks), get-apps deep link, switcher tips; launch-once, 1-click dismiss forever. New crate `de/bulba-hello/`, `.desktop`, hook in `bulba-session` after OOBE. Gate: cargo tests + screenshot.
- [ ] I14 Screenshot harness `scripts/screenshot-gui.sh` (Xvfb) + `BULBA_OOBE_PAGE` hook mirroring installer. Gate: every installer/OOBE page PNG >10KiB, distinct hashes, recorded.
- [ ] I15 Dual-boot/shrink path or explicit whole-disk-only messaging in UI copy (no silent wipe surprises). Files: installer GUI + backend guard text.
- [ ] I16 Hardware safety: boot-medium guard proven in test (refuses live USB/Ventoy ancestry). Files: `bulba-install.sh:82-94`. Gate: negative test refuses.
- [ ] I17 Installer visual polish pass to the same Adwaita standard as OOBE/settings (spacing, focus, keyboard-only flow). Gate: screenshot set + keyboard walkthrough recorded.
- [ ] I18 First-boot timing: OOBE reachable ≤6s after desktop appears. Gate: measured in install test logs.

## C. Compositor and shell (C01–C20)
- [ ] C01 Deterministic DRM-master takeover replacing blind 30×0.5s retry. Files: `overlay/usr/bin/bulba-session:24-53`, `de/bulba-comp/src/udev.rs:400-405`. Gate: 20/20 cold boots to socket, attempts logged (HW final).
- [ ] C02 Primary-device panic → typed error + retry path (secondary GPUs already skip gracefully, `udev.rs:408-419`).
- [ ] C03 Layer-shell migration for the shell (drop fullscreen/sticky hacks). Files: `de/bulba-shell/src/main.rs:1568-1576`, `de/bulba-comp/src/render.rs:169-190`, `xdg.rs:57`. Gate: shell not fullscreen; workspace switch without reset_buffers storm; screenshot.
- [ ] C04 Remove sticky app_id special-case once C03 lands (`xdg.rs:57,82-89`, `workspace.rs:64-67`).
- [ ] C05 Control Center resync on open (Lazy cache staleness, `main.rs:861-915,756-806`). Gate: external Wi-Fi toggle reflected next open.
- [ ] C06 Move subprocess work off GTK thread (21 `Command::new` sites); event-driven volume instead of 2s `wpctl` fork polling. Gate: 0 forks in 60s idle, UI never blocks >50ms.
- [ ] C07 Spotlight: icons, GenericName/Keywords/Categories parsing, live app reload. Files: `main.rs:216-277,1097-1153`. Gate: generic-name search finds app with icon; new app appears without restart.
- [ ] C08 Spotlight keyboard navigation (Down/Up + Enter on selection, not row 0 only `1146-1151`).
- [ ] C09 Overview window chips: real titles per workspace, click-to-focus. Files: `main.rs:1180-1250` + comp IPC (`308-322` currently workspace index only).
- [ ] C10 Overview pinned row = real pinned apps with real icons (not first-10 generic, `1255-1259`).
- [ ] C11 Dock: real Files application button (replace `foot -e ls` placeholder, `1075`); auto-hide height from real shell height.
- [ ] C12 Real backdrop blur protocol or honest rename of the toggle (today CSS opacity swap `1479-1492`). Gate: pixel-variance screenshot over busy wallpaper.
- [ ] C13 Deterministic window placement cascade (replace random upper-2/3, `shell/mod.rs:415-423`).
- [ ] C14 Workspace switch animation completeness + no stale-buffer flash. Gate: frame captures during switch.
- [ ] C15 Top bar completeness: battery indicator for laptops (where hardware exists), no clutter otherwise. Gate: screenshot on battery + AC.
- [ ] C16 Shell supervisor: restart-on-failure worker reviewed (1s restart `1542-1552`) — no restart loops, state preserved where sensible.
- [ ] C17 Clock/calendar correctness across locales/timezones (GLib formatting already; verify ru/de/fr/es). Gate: locale screenshot set.
- [ ] C18 Volume scroll-wheel + mute latency measured (input→OSD <100ms target). Files: shell volume code `420-495`.
- [ ] C19 RSS/PSS baseline: comp+shell via `smaps_rollup` + cgroup, both launch paths explained. Gate: numbers in `docs/PERFORMANCE.md`; retire stale 67MB claim.
- [ ] C20 Frame pacing audit: damage tracking, direct scanout where possible, no composited copies for fullscreen games (with gamescope path in G). Gate: measured frame time in test game/app (HW for final).

## D. Settings, store, system apps (D01–D16)
- [ ] D01 Settings inventory vs GNOME Control Center: every page/row implemented or deleted (today 11 dead ActionRows). Files: `de/bulba-settings/src/main.rs:81-208`.
- [ ] D02 Settings search (≤2 clicks to any setting). Gate: search finds Wi-Fi/Bluetooth/power entries.
- [ ] D03 Network settings page wired to NetworkManager/nmcli (real state). Gate: toggle works in installed test.
- [ ] D04 Bluetooth settings page (real `bluetoothctl` state). Gate: paired device listed in test env or honest empty state.
- [ ] D05 Sound settings page (PipeWire/wpctl devices, per-app volume where available).
- [ ] D06 Power settings page (bulba-power profiles, battery %, sleep settings) (HW for drain).
- [ ] D07 Displays page (resolution/refresh/scale via compositor IPC) (HW).
- [ ] D08 Keyboard+language page (layouts, locale) shared with OOBE data.
- [ ] D09 Accounts page (users via apply-helper path, never direct root writes from GUI).
- [ ] D10 About page with real data (version, kernel, hardware summary from hwdetect).
- [ ] D11 Accent/font rows: implement (wallpaper palette accent, font selection) or remove rows.
- [ ] D12 Store installed-mark bug: `●` token parsed as name (`bulba-center/main.rs:221-228` vs `bulb.rs:511-520`). Gate: installed pkg shows real name; screenshot proof.
- [ ] D13 Store async + debounced search, install progress/cancel/uninstall/launch. Gate: keystroke p95 <300ms, no GTK block >50ms.
- [ ] D14 Store metadata schema: icon, screenshots, license, size, version, homepage. Files: `rust/src/model.rs:21-38`, `bulb.rs` `--json`, center UI. Gate: fixture package renders all fields with offline placeholders.
- [ ] D15 Updates page: async check, transaction log visible, rollback hint after A/B lands (E-group).
- [ ] D16 Essential apps set present and themed: terminal, files, browser, text editor, archive, image viewer, settings, store — each opens from Spotlight/dock. Gate: launch each in installed test screenshot set.

## E. bulb, recipes, atomic updates (E01–E20)
- [ ] E01 Journal durability: `sync_all` file+parent dir on persist (reuse `util::atomic_write`). Files: `rust/src/pkg.rs:304-312,351-357`. Gate: VM poweroff mid-transaction test.
- [ ] E02 Journal `saved_dir_modes` persisted for crash recovery. Files: `pkg.rs:239,368-372`.
- [ ] E03 Corrupt journal bails loudly instead of `unwrap_or_default` silent drop (`pkg.rs:500,523`). Gate: corrupt-journal unit test.
- [ ] E04 Fix `db::save` before `tx.commit` divergence window (`install.rs:440/446`, same in `remove()` 503-546): phase marker, recovery reconciles state before trust.
- [ ] E05 Power-cut test `test/os-update.sh`: cut at each phase → boots previous state, `bulb verify` 0 bad. Gate: 10/10 cuts in QEMU.
- [ ] E06 `load_index` requires pubkey unless `--insecure` (mirror recipe catalog, `repo.rs:242-250,290-292`).
- [ ] E07 Ship `/etc/bulb/repos.json` (official URL+pubkey+fingerprint) in image; migrate empty `repos.conf`. Files: `scripts/post-build.sh:20-21`, `bulba-install.sh:363-364`. Gate: fresh install `bulb sync` works against test repo.
- [ ] E08 Recipe signatures (signed recipe.toml verification before build). Files: `rust/src/recipe.rs`, `bulb-dev`. Gate: unsigned recipe refuses without explicit flag.
- [ ] E09 SBOM license field real data (today hardcoded empty, `recipe.rs:604`); SPDX validation in test.
- [ ] E10 Bind `CACHE_DIR` into bwrap sandbox or drop the env var (today host path unbound, `recipe.rs:712-775`).
- [ ] E11 Subpackage binary cache (today bypass, guard `recipe.rs:199,310-324`). Gate: repeated subpackage build = cache copy.
- [ ] E12 `bulb update`/`-Syu` stub wired to transactions or removed from help (`bulb.rs:605-607`) — no dead commands.
- [ ] E13 Versioned package rollback command (previous version from repo cache/index). Gate: downgrade test in e2e.
- [ ] E14 Installer creates `@root-next` slot + second loader entry; fix `@snapshots` mount (created but never mounted, `bulba-install.sh:150-160,179-183`).
- [ ] E15 `bulb os update/rollback` (`rust/src/os.rs`): snapshot-before-write, verify payload, boot-next, rename swap, health check + auto-fallback. Gate: `AB-UPDATES.md:53-58` criteria.
- [ ] E16 Image-copy install experiment: btrfs send/receive into `@root-next`, benchmark vs unsquashfs (seconds+bytes recorded). Gate: measured comparison doc.
- [ ] E17 Performance profile: unpack/install timing harness per package size class; zstd level and fsync cost measured after E01. Gate: numbers in `docs/PERFORMANCE.md`.
- [ ] E18 Index scalability: mmap/lazy parse for large repos (measure first at 10k-entry fixture).
- [ ] E19 io_uring evaluation for extraction path (only if E17 shows syscall-bound). Gate: A/B benchmark or rejection recorded.
- [ ] E20 Full bulb suite green with counts: `cargo test --release` (58+) + `test/e2e.sh`, 0 skipped.

## F. Kernel, initramfs, hardware, power (F01–F16)
- [ ] F01 Reconcile `kernel/mkconfig.sh` vs committed `kernel/config` (TCP bbr/cubic, DEBUG_INFO_BTF). Gate: regeneration produces zero diff vs shipped config intent.
- [ ] F02 Single initramfs generator evaluation: Booster live profile vs busybox live; pick one, document. Gate: live ISO boots to installer with chosen generator.
- [ ] F03 Booster module list audit (EROFS/NVIDIA needs, resume, LUKS) for installed profile.
- [ ] F04 `scx_lavd` reproducible build (recipe/package, not prebuilt copy `scripts/mkiso.sh:46-48`). Gate: binary built from source in sandbox, `/sys/kernel/sched_ext/state` lavd on HW.
- [ ] F05 Lockdown decision: force integrity under Secure Boot (today `FORCE_NONE`), SecureBoot+lockdown test in QEMU.
- [ ] F06 Module revocation list process (today empty `SYSTEM_REVOCATION_KEYS=""`): generation + rotation doc.
- [ ] F07 Mesa NVK pin decision: stay 25.3.5 or rebase patch to 26.x. Gate: `libvulkan_nouveau.so` in target + `vulkaninfo` lists NVK (HW for RTX).
- [ ] F08 NVIDIA signing contradiction resolved (docs vs `sign-secureboot.sh:419-423`); `--verify-module` gate on built target.
- [ ] F09 NVIDIA `.run` blob reproducible fetch (hash-pinned source in build, not untracked local dir).
- [ ] F10 Broadcom firmware added (hwdetect sees Broadcom, firmware missing). Gate: firmware present in image + prune keeps it on Broadcom HW (HW).
- [ ] F11 Firmware prune correctness: unknown-hardware keeps everything; per-hardware sets measured (MB saved). Files: `bulba-hw-prune`.
- [ ] F12 Fix `MEM_SLEEP`/`$mem` mismatch (sleep.conf vs bulba-sleep) + ship per-model quirk files. Gate: `bulba-sleep status` reflects conf.
- [ ] F13 Sleep drain protocol script (S3 %/h, hibernate %/h, wake <1s) (HW). Gate: recorded per test laptop model.
- [ ] F14 Hibernate resume reliability: swap resume verified after suspend-then-hibernate cycle (HW), QEMU smoke.
- [ ] F15 `bulba-power` profiles verified AC vs battery (EPP/governor/ASPM/GPU-PM) + battery % correctness (HW).
- [ ] F16 TPM2 LUKS auto-unlock design + implementation path (PCR policy tied to B13). Gate: QEMU/TPM-emulated proof or explicit HW-blocked status.

## G. Gaming and pro audio (G01–G12)
- [ ] G01 XWayland package in image (X11 games path). Gate: X11 app runs on installed system.
- [ ] G02 32-bit multilib harness: 32-bit glibc/Mesa/Vulkan loader presence measured. Gate: 32-bit test binary runs.
- [ ] G03 Steam path decided+built (recipe or curated package), first launch unattended checks. Gate: Steam client opens (HW/network).
- [ ] G04 Proton path (pinned version, prefix perms). Gate: one Proton game/app launches with mangohud overlay data.
- [ ] G05 gamescope session option (gaming micro-compositor, direct scanout). Gate: game runs nested/standalone with frame-time log.
- [ ] G06 MangoHud + VKBasalt included. Gate: overlay renders in G04 test.
- [ ] G07 EasyAntiCheat v2 readiness: separately signed kernel/boot entry, lockdown integrity, TPM2 measured boot, IOMMU on, kexec off — checklist vs CachyOS wiki requirements. Gate: signed entry boots (QEMU) + requirements table; real title launch (HW).
- [ ] G08 BattlEye per-title verification list (publisher opt-in reality, no blanket claim). Gate: tested titles recorded honestly.
- [ ] G09 NTSync + futex syscalls evidenced in a real Proton title (strace/log). Gate: log lines recorded.
- [ ] G10 Audio latency measure: PipeWire quantum/xruns under load (`pw-top` script). Gate: xrun count in 10min playback+recording.
- [ ] G11 Wine pro-audio path (WineASIO/yabridge-class bridge) decision + recipe. Gate: JACK visible in Wine app or explicit deferral doc.
- [ ] G12 Controller/input stack: gamepad evdev, kernel configs verified. Gate: controller recognized in test (HW).

## H. CI, release, repo, site (H01–H14)
- [ ] H01 `scripts/check-free-space.sh` (≥110G preflight) wired into `make iso`. Proof: exits 1 on current 22G-free disk.
- [ ] H02 Makefile: `distclean` (regenerable only), `uefi-iso` target, version via `$VERSION` (kill hardcoded 0.2.0 GRUB strings).
- [ ] H03 `SHA256SUMS` generation in mkiso flow + `sha256sum -c` gate.
- [ ] H04 `mkiso-uefi.sh` fail-closed signing in release mode (mirror `--check-release`).
- [ ] H05 Remove `sudo chown` from `mkiso.sh:17-19` (rootless CI-safe staging, `-all-root` already used for squashfs).
- [ ] H06 `.github/workflows/check.yml` (contents:read, SHA-pinned actions): bulb tests, e2e, mkiso-rootfs, secureboot shell tests. Gate: green run on PR.
- [ ] H07 Wire unwired tests into `make test`: `test/mkiso-rootfs.sh`, `test/secureboot.sh`. Gate: counts recorded.
- [ ] H08 Parameterize OVMF/Ventoy paths via env (kill hardcoded `/usr/share/edk2`, `/opt/ventoy` defaults-only).
- [ ] H09 `release.yml`: dispatch inputs (bump/version/notes), verify-before-tag, self-hosted build (≥110G, KVM, keys via secrets), QEMU gates, publish ISOs+SHA256SUMS. Gate: release asset sha256 == local.
- [ ] H10 `develop` ruleset: check green required, direct push blocked, version PR back (anomalyco pattern). Proof: rejected direct push.
- [ ] H11 Vendor pipeline tool into this repo (`tools/bulba` from harness) so `bulba pipeline` works from a clean clone. Gate: fresh-clone `pipeline next` validates.
- [ ] H12 Website repo decision + source (animated, CachyOS-grade or better, our screenshots, download button with verified hashes from H03). Gate: deployed site URL + hash match.
- [ ] H13 `deploy-site.yml` separate workflow (anomalyco pattern). Gate: green deploy run.
- [ ] H14 Release notes template: verified-gate summary + honest open HW items, generated from `.bulba/verify.md` tail.

## I. QA, visual, performance budgets (I01–I12)
- [ ] I01 Visual defect checklist doc: every screen (boot, installer, OOBE, desktop, settings, store) with pass criteria; zero known defects at release.
- [ ] I02 Screenshot set for release: live installer, OOBE pages, desktop, center, settings — stored in repo/site.
- [ ] I03 Boot budget measure: live ≤5s to interactive, installed ≤3s to desktop (`scripts/measure-boot.sh`), numbers per ISO. Gate: recorded, regressions flagged.
- [ ] I04 Idle RAM budget: Minimal ≤100MB console target (67MB measured historically), Full DE measured per C19. Gate: table in PERFORMANCE.md.
- [ ] I05 ISO size budget: Minimal ≤120MB class / Full recorded per build; firmware-profile pruning effect measured. Gate: sizes in release notes.
- [ ] I06 Install action-count gate (I01/I03 outcomes asserted in GUI test or recorded walkthrough).
- [ ] I07 Keyboard-only walkthrough: installer, OOBE, settings, store completable without pointer; focus visible. Gate: recorded key sequence.
- [ ] I08 Localization completeness: all DE apps in 5 languages, screenshots per language for main screens. Gate: i18n tests + spot screenshots.
- [ ] I09 Ventoy gate in release flow (BIOS+UEFI PASS on final ISO) per `test/ventoy-boot.py`.
- [ ] I10 Secure Boot test wired + QEMU SecureBoot-on boot attempt recorded (enroll per B08).
- [ ] I11 Regression alarm list: compositor cold-boot (C01), journal corruption (E03), rEFInd root= (B01) each with a named test.
- [ ] I12 Performance regression table refreshed each release (boot, RAM, ISO, install time, bulb install ms).

## J. Docs and user-facing truth (J01–J08)
- [ ] J01 README rewritten from reality (features = implemented only, HW-open items stated).
- [ ] J02 `docs/MODERN-STACK.md` divergence fixed (sysupdate P0 stale vs AB design decision).
- [ ] J03 `docs/PLAN.md` stale claims fixed (NVIDIA signing, NVK presence).
- [ ] J04 `.bulba/memory.md` stale `--password` claim corrected.
- [ ] J05 `docs/AB-UPDATES.md` status updated as E14/E15 land.
- [ ] J06 Switcher guide: Windows/macOS → BulbaOS (files, apps, gestures, where settings live).
- [ ] J07 User recovery doc: hold-R recovery, rollback, offline update bundle path.
- [ ] J08 Support matrix page: hardware tested (PC/laptop models) vs unverified — grows only with real tests.

## Order of execution
Wave 0 research (r1–r12) → verify pair → B01/B02 (UKI-first unblocks rEFInd) →
E01–E07 (durability+trust) → E14/E15 (A/B) → I01–I05 + C01 (zero-input install,
deterministic session) → D12/D13 + C05–C10 (store/shell fixes) → C03 (layer-shell) →
D01–D11 (settings completeness) → I13 hello → F01–F16 kernel/hw → G gaming →
H CI/site → I/J release polish. Order reshuffles only via pipeline evidence.
