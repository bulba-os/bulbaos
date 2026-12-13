# BulbaOS — task list to ideal (283 tasks)

Manager-owned backlog. Every task runs as its own pipeline (research if needed →
1 implementer → 2 verifiers with different angles) and is ticked only when
`bulba pipeline next` prints PASS for that task. IDs are stable; a task closes
with a commit + the gate command output recorded in `.bulba/verify.md`.
Evidence base: wave-0 research reports r1–r6 (`.bulba/reports/`) plus the r7–r12
deep dives. Hardware-only gates are marked (HW) and never claimed from QEMU.

## A. Boot chain, UKI, Secure Boot (B01–B15)
- [x] B01 UKI-first installer: copy signed `bulba.efi` to `/EFI/Linux/bulbaos.efi`, both loaders boot it, no raw kernel/initrd lines. Files: `installer/bulba-install.sh:199-250,373-378`, `scripts/build-uki.sh:57`. Gate: `test/uefi-install.py` PASS systemd-boot **and** refind.
- [ ] B02 Align UKI cmdline with installer (`subvol=@root`, swap resume). Files: `scripts/build-uki.sh:57`, `bulba-install.sh:213`. Gate: installed `/proc/cmdline` equals intended options in test.
- [x] B03 UKI initramfs freshness: embedded `.initrd` == installer-generated image. Files: `build-uki.sh:42,69`, `mkiso.sh:59`, `bulba-install.sh:194-197`. Gate: section hash equals installed file hash.
- [x] B04 Sign `bulba-boot.efi` (currently no signature table). Files: `scripts/sign-secureboot.sh:404-417`. Gate: `sbverify` OK, exactly 1 signature.
- [ ] B05 Kill silent-unsigned fallback in `mkiso-uefi.sh:30-35` (fail when keys exist but signing skipped; release mode requires keys).
- [x] B06 Recovery UKI producer (`bulbaos-recovery.efi`, rescue cmdline). Files: `build-uki.sh`, `mkiso-uefi.sh:39-43`, `mkiso.sh`. Gate: `sbverify` OK + QEMU recovery boot to shell.
- [x] B07 Recovery boot entry in installer (systemd-boot entry + bulba-boot selection). Files: `bulba-install.sh:217-249`. Gate: test boots recovery entry, default entry unchanged.
- [ ] B08 Secure Boot enrollment tool (PK→KEK→db via efivar/mokutil in QEMU idempotent). Files: new `overlay/usr/bin/bulba-secureboot-enroll`, `bulba-install.sh:208-210`. Gate (local): `test/secureboot.sh` + QEMU enroll run. Firmware acceptance (HW).
- [x] B09 Hide or warn rEFInd choice until B01 passes (Advanced text currently presents a known-broken path). Files: `de/bulba-installer/src/main.rs:287-310`.
- [x] B10 `bulba-boot` installer option + NVRAM entry, or formally defer with doc note. Files: `bulba-install.sh` new branch, `boot/bulba-boot/README.md:9` (fix 5s vs 1200ms drift). Gate: 8/8 cargo tests + QEMU live boot.
- [ ] B11 No-black boot: logo frame from firmware handoff to desktop, splash handoff to compositor with no text lines. Files: `de/bulba-splash`, kernel cmdline, `bulba-boot`. Gate: frame captures 0–10s show logo/bar only (QEMU shows the black-gap limit; final proof HW).
- [x] B12 Boot counting + automatic fallback to previous/UKI slot after failed boots. Files: loader entries, `bulba-boot` logic. Gate: test with broken default entry boots fallback.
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
- [x] C02 Primary-device panic → typed error + retry path (secondary GPUs already skip gracefully, `udev.rs:408-419`).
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
- [x] D04 Bluetooth settings page (real `bluetoothctl` state). Gate: paired device listed in test env or honest empty state.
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
- [x] E02 Journal `saved_dir_modes` persisted for crash recovery. Files: `pkg.rs:239,368-372`.
- [x] E03 Corrupt journal bails loudly instead of `unwrap_or_default` silent drop (`pkg.rs:500,523`). Gate: corrupt-journal unit test.
- [x] E04 Fix `db::save` before `tx.commit` divergence window (`install.rs:440/446`, same in `remove()` 503-546): phase marker, recovery reconciles state before trust.
- [ ] E05 Power-cut test `test/os-update.sh`: cut at each phase → boots previous state, `bulb verify` 0 bad. Gate: 10/10 cuts in QEMU.
- [x] E06 `load_index` requires pubkey unless `--insecure` (mirror recipe catalog, `repo.rs:242-250,290-292`).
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

## K. Internationalisation — every language, framework first (K01–K25)
Standing rule: the framework must support *any* language; shipped locales grow
in waves and every missing string falls back to English — never to a key name
or a crash. "All languages" is a gate on the framework + coverage tests, not a
claim of 7000 hand translations on day one.

- [ ] K01 Shared i18n crate for all `de/*` apps: one Language type, system-locale detection, per-key fallback to en. Files: new `de/bulba-i18n/`, consumed by installer/oobe/shell/settings/center/hello. Gate: crate tests green; OOBE migrates without behaviour change.
- [ ] K02 Extract every hardcoded string: installer GUI (today 0 i18n, `de/bulba-installer/src/main.rs`). Gate: grep for hardcoded user-visible literals = 0 outside the strings table (test-enforced list).
- [ ] K03 Extract shell strings (top bar, control center, calendar, Spotlight, overview, dock).
- [ ] K04 Extract settings + Bulba Center strings.
- [ ] K05 Extract `bulba-hello` strings + apply-helper error messages + session messages (`bulba-session` exit reasons must be localizable).
- [ ] K06 Translation format chosen once (keyed files per locale, plural-capable), coverage test: every key exists in every *shipped* locale or the build fails in CI. Gate: coverage test in `make test`.
- [ ] K07 Wave 1 locales (13 total): pt, it, pl, uk, nl, tr, sv, cs added to en/ru/de/fr/es. Gate: all apps render per locale in screenshot harness (I08 extended).
- [ ] K08 Wave 2 locales (23 total): ja, ko, zh-Hans, zh-Hant, ar (RTL), hi, id, vi, th, fa (RTL).
- [ ] K09 Wave 3 locales (33 total): hu, ro, el, he (RTL), da, fi, nb, hr, sk, sl.
- [ ] K10 RTL layout audit: GTK mirroring verified with ar/fa/he screenshots for installer, OOBE, shell, settings, store. Gate: no clipped/mirrored-wrong controls in RTL set.
- [ ] K11 Fonts for the world: Noto Sans family coverage (CJK, Arabic, Devanagari, Ethiopic…) with subsetting measured in MB. Files: defconfig font packages, fontconfig. Gate: every wave locale renders missing-glyph-free (screenshot probe), added MB recorded in I05 budget.
- [ ] K12 Language-pack pruning: installed system keeps only fonts/locales for chosen language (+en fallback). Files: `bulba-hw-prune` sibling logic in installer. Gate: measured MB saved vs full set.
- [ ] K13 Plural forms correct per locale (CLDR plural categories, e.g. ru 3 forms, ar 6). Gate: unit tests per shipped locale for count strings (updates/packages found).
- [ ] K14 Locale formats everywhere: dates, times, numbers, percentages via GLib locale APIs — zero hardcoded formats. Gate: grep audit + ru/de/ar screenshots.
- [ ] K15 Timezone picker: full zoneinfo list, searchable, grouped by region, popular-city shortcuts, live clock preview per zone. Files: OOBE welcome + settings region page. Gate: any zone selectable keyboard-only in ≤3 actions after typing 3 chars.
- [ ] K16 Region formats page: date format, first day of week, number grouping derived from locale, editable. Files: settings + OOBE language page.
- [ ] K17 Keyboard layouts: full xkb list searchable (today 7), visual keymap preview per layout. Files: OOBE keyboard page, settings, comp xkb loader. Gate: select any of the installed xkb layouts, preview renders.
- [ ] K18 Input methods for CJK/IME: IBus or Fcitx5 decision measured (image size, latency), package task if adopted. Gate: IME window works in live+installed for ja/ko/zh (HW for real hardware keyboards).
- [ ] K19 Language first: installer Welcome becomes language selector (system locale autodetect), choice flows into live session, installer text, and OOBE default — one decision, never re-asked cold. Gate: choose ru in installer → OOBE opens in ru preselected.
- [ ] K20 Live session fully localized from the installer choice (shell/settings/center strings switch without restart where feasible).
- [ ] K21 Pseudo-localization test mode: +30% length (de-style) and RTL-mirrored builds; no truncation, no clipped buttons in any screen. Gate: pseudo-locale screenshot set passes r8 checklist probes.
- [ ] K22 Bidirectional text correctness: mixed-direction strings (SSIDs, paths, usernames) render in correct order. Gate: fixture strings in ar/he screenshots.
- [ ] K23 Translation contribution flow: locale files in repo, coverage CI (K06), translator docs. Gate: a new locale = add one file + fonts check, no code change.
- [ ] K24 Installer/OOBE timezone+language persistence: chosen values survive into installed `locale.conf`/`localtime` (apply path already; prove for picker values). Gate: e2e asserts files for a non-default combo.
- [ ] K25 Release locale matrix: screenshots en/ru/ar/ja for installer, OOBE, desktop, settings, store attached to release QA. Gate: matrix in `.bulba/verify.md` per release.

## L. OOBE and first-run visuals — better than Apple, flawless to the pixel (L01–L20)
Bar (user, 2026-12-13): convenience beyond macOS first-run, zero visual defects
from the r8 checklist, every picture real repo assets in one illustration style.

- [ ] L01 Illustration system: one flat Adwaita-adjacent SVG set (potato brand, orange/black/white + wallpaper accent) under `de/bulba-oobe/assets/` + shared `de/assets/`. Gate: asset list + style doc; no stock/mismatched art anywhere.
- [ ] L02 Welcome hero: full-bleed artwork panel (Bulba landscape + potato), language selector overlaid accessibly. Gate: screenshot 1280x800 + 720p, contrast ≥4.5:1 for text over art.
- [ ] L03 Keyboard page picture: layout illustration + live keymap preview graphic (ties K17). Gate: preview matches selected layout in screenshot.
- [ ] L04 Network page pictures: signal-strength icons per SSID (real nmcli SIGNAL), lock icon for secured networks, states off/searching/connected/error with matching art. Gate: fixture SSIDs render correct icons (r8 harness).
- [ ] L05 Account page: avatar picker (initials-generated avatars + picture choice), password visibility toggle, caps-lock warning, strength bar. Gate: screenshot set incl. mismatch/error states above the action row (kills r8 error-placement defect).
- [ ] L06 Finish page celebration art + summary card (user, language, timezone, keyboard chosen). Gate: summary values equal applied system values (e2e spot-check).
- [ ] L07 `bulba-hello` illustrations: files-migration, apps, tips pages reuse L01 system. Gate: hello screenshots pass r8 checklist.
- [ ] L08 Installer pictures: welcome hero (same art family), per-type disk icons (NVMe/SSD/HDD/USB from `lsblk` tran), warning illustration on Erase confirm. Gate: screenshot set.
- [ ] L09 Motion system: shared 160–200ms fade/slide tokens across installer/OOBE/shell (one motion language). Gate: code audit — no ad-hoc durations outside the token set.
- [ ] L10 Steps indicator: numbered progress (1·Region 2·Keyboard 3·Network 4·Account 5·Done) with accessible labels, current step visible. Gate: screen-reader label present; screenshot.
- [ ] L11 Responsive layout: two-column (art right, controls left) ≥1024px, stacked below; no clipped rows at 720p or 4K scaling. Gate: screenshots at 800x600, 1280x800, 1920x1080.
- [ ] L12 Consolidated Region page: language + timezone + keyboard on one first page (K15/K17 pickers inline), cutting a page from the flow. Gate: OOBE clicks drop; recorded walkthrough after ≤ before.
- [ ] L13 Timezone visual picker: search-as-you-type list, region groups, popular cities row, analog/digital clock preview per zone. Gate: K15 gate + screenshot.
- [ ] L14 Keyboard visual picker: layout chips grid, typing test field, live preview. Gate: K17 gate + screenshot.
- [ ] L15 Screenshot gate wired in CI (hosted, Xvfb): every OOBE/installer page renders non-blank, distinct hashes, goldens compared. Files: `scripts/screenshot-gui.sh` (I14) + workflow. Gate: CI job green/red correctly on a planted blank page.
- [ ] L16 Asset budget: total illustration/icon payload in image measured (target <15MB), SVG-first, compressed. Gate: du recorded in I05.
- [ ] L17 Dark/light fidelity: OOBE follows system theme; art variants for both, verified screenshots both modes. Gate: light+dark sets pass probes.
- [ ] L18 Focus and keyboard order perfection: initial focus correct per page, visible focus ring (r8 found 0 `:focus` rules), Enter advances, Esc backs where safe. Gate: keyboard-only walkthrough recording (I07).
- [ ] L19 Error/empty-state polish: no-network, no-disk, scan-failure states get art + plain-language fix-it text (never raw command dumps). Gate: fixture screenshots per state.
- [ ] L20 First desktop reveal: OOBE finish transitions to the real desktop (wallpaper from preferred default, hello launches once), screenshot-verified. Gate: installed-boot screenshot sequence in verify.md.

## Order of execution (updated)
Wave 0 research (r1–r16) → verify pair → B01/B02 (UKI-first unblocks rEFInd) →
E01–E07 (durability+trust) → E14/E15 (A/B) → I01–I05 + C01 (zero-input install,
deterministic session) → D12/D13 + C05–C10 (store/shell fixes) → C03 (layer-shell)
→ D01–D11 (settings completeness) → I13 + L01–L20 (hello + OOBE visuals) →
K01–K25 (i18n framework + waves) → F kernel/hw → G gaming → H CI/site → I/J release polish.

## M. MacBook experience — zero black, fastest boot, recovery (M01–M20)
Bar (user, 2026-12-13): power-on feels like a MacBook. Bulba logo is the first
thing after firmware, the screen is never purely black again until the desktop
frame, there is no text, and holding R at the logo reaches recovery. Firmware
POST time itself is vendor-controlled and out of repo scope; everything from
the first in-repo frame onward is ours and measured.

- [ ] M01 Single CRTC owner end-to-end: early `bulba-comp` splash mode owns DRM from first frame to desktop (r11 ideal). Files: `de/bulba-comp`, new splash mode, `de/bulba-splash` retired from critical path. Gate: M08 harness shows one owner, no handoff gaps.
- [ ] M02 Loader draws the full Bulba logo via GOP Blt as its first frame (not the orange band, `boot/bulba-boot/src/main.rs:101-119`). Gate: first non-black frame <1.0s after loader entry (QEMU screendump series).
- [ ] M03 Kernel Bulba logo replaces stock penguin (`CONFIG_LOGO` custom clut224), aligned centre/size with loader and splash art. Gate: frame captures show identical logo across loader→kernel→splash→desktop.
- [ ] M04 One pinned preferred mode in every stage (loader GOP, kernel fbcon, splash, compositor) — zero mode-sets, zero panel re-sync blanks. Files: cmdlines (4 sites), `udev.rs` mode pick. Gate: dmesg/frame series shows no modeset after first frame.
- [ ] M05 Remove Plymouth and dumb-buffer splash from the critical path (both proven black on QEMU, r11). Keep Plymouth only as non-blocking fallback or drop the `splash` flag. Gate: boot screendump series has no Plymouth black segment.
- [ ] M06 Real progress only: progress source = systemd jobs / `/run/bulba-splash-progress` file from units, monotonic, 100% exactly at first desktop frame. Gate: progress vs time plot in harness output; fake elapsed/6s (`de/bulba-splash/src/main.rs:252`) deleted.
- [ ] M07 Splash exits on first *presented* desktop frame, never on socket-appears. Files: splash mode in comp, `bulba-session`. Gate: zero frames between splash exit and desktop frame in capture series.
- [x] M08 Boot timeline harness in `test/`: screendump every 250ms power→desktop+2s, serial anchors (loader entry, kernel start, fbcon, splash start, first frame, shell), per-frame black-fraction/orange-count/text heuristic. Gate: report prints worst continuous pure-black gap; **fail if >0.5s QEMU / >1.0s HW** between first logo and desktop.
- [ ] M09 Boot budgets enforced: first logo <1.0s after loader entry; live interactive ≤5s; installed desktop ≤3s (memory #981). Gate: M08 numbers recorded per ISO in verify.md, regressions fail release gate.
- [ ] M10 Parallel loader: kernel+initrd load overlaps logo display (no dead wait before chainload; bulba-boot scan+timeout restructured). Files: `boot/bulba-boot/src/main.rs:26,121-135,226`. Gate: power→kernel-start delta in anchors shrinks vs baseline recorded in harness.
- [ ] M11 systemd critical-chain trim to budget: `systemd-analyze blame/critical-chain` pass, wait-units off critical path (network-wait-online class), session starts at earliest safe point. Files: units + `scripts/measure-boot.sh`. Gate: userspace breakdown in M08 report, graphical.target ≤ budget.
- [ ] M12 Installed fast path: no initramfs when not needed (btrfs built-in, no LUKS/resume); Booster only when LUKS/resume requires. Files: installer + defconfig. Gate: installed boot anchor delta vs initramfs variant measured.
- [ ] M13 MacBook wake: resume to compositor frame <1s after lid/power (S3/s2idle per-model, F12/F13). Gate (HW): wake-time log per test model; QEMU smoke only.
- [ ] M14 Lid-close instant suspend with zero wake flashes/black gaps on resume (compositor restoresCrtc without blank frame). Gate (HW): frame series across suspend/resume, no pure-black segment >0.5s after first wake frame.
- [ ] M15 Recovery partition: separate signed recovery UKI (`bulbaos-recovery.efi`, B06) on ESP + dedicated recovery entry, rescue cmdline (`bulba.console=1`). Gate: `sbverify` OK; QEMU recovery boot to shell.
- [ ] M16 Hold-R at the logo on every boot path: bulba-boot hold-R (exists logic.rs:19-41) + systemd-boot entry reachable by keypress on installed systems (timeout-mode), documented one-gesture affordance. Gate: hold R in QEMU (sendkey) reaches recovery; normal boot shows no menu and no delay (timeout 0 default entry).
- [ ] M17 Recovery environment GUI: reinstall preserving `/home`, rollback to previous slot (E15), disk utility (partitions/fsck), terminal, network control, Secure Boot enroll (B08). Password gate before destructive actions. Gate: recovery GUI screenshots (r8 harness) + QEMU walkthrough preserving a home file.
- [ ] M18 Offline update from recovery: signed update bundle (ed25519+BLAKE3) applied to inactive slot from USB, verified before write. Files: `bulb os` recovery mode. Gate: bundle applied in QEMU, `bulb verify` clean, slot switch works.
- [ ] M19 Factory reset choices in recovery: keep-files reinstall vs full erase, both explicit, never silent. Gate: both paths exercised in QEMU test disk.
- [ ] M20 Automatic recovery: after N failed boots (B12 counting) the loader offers/boots recovery without user input. Gate: test with broken default entry lands in recovery.

## Order of execution (updated)
Wave 0 research (r1–r18) → verify pair → B01/B02 (UKI-first unblocks rEFInd) →
M02/M03/M04 (logo continuity) → E01–E07 (durability+trust) → E14/E15 (A/B) →
M01/M05/M06/M07/M08 (single-owner splash + timeline gate) → M15–M20 (recovery) →
I01–I05 + C01 (zero-input install, deterministic session) → D12/D13 + C05–C10
(store/shell fixes) → C03 (layer-shell) → D01–D11 (settings) → I13 + L (hello/OOBE
visuals) → K (i18n) → F (kernel/hw, incl. M11–M14 budgets) → G (gaming) → H (CI/site) → I/J release polish.

## N. Defaults: PipeWire quality+latency, Wayland picture+latency (N01–N20)
Bar (user, 2026-12-13): everything that makes sound and picture better is ON
by default where hardware supports it. No settings archaeology for the user;
toggles exist for the few tradeoffs (latency vs battery/CPU, VRR, scaling).

### Audio — PipeWire/WirePlumber (N01–N10)
- [ ] N01 Default PipeWire profile audited and shipped in overlay: base rate 48000, allowed rates up to 192000 auto per device, quantum policy below. Files: `overlay/etc/pipewire/pipewire.conf.d/` (99-bulba-lowlatency.conf exists), WirePlumber configs. Gate: `pw-top`/metadata dump recorded, period = quantum/rate shown.
- [ ] N02 Latency-first quantum default: 128@48k (≈2.7ms period) for gaming/pro, exposed as Settings→Sound "Latency" (64/128/256/512/1024) with ms readout, remembered per device class. Gate: pw-top avg latency recorded per step; xruns=0 in 10min playback+record test.
- [ ] N03 Sample-rate quality: device-native rate preferred (no forced resample), allowed 44100/48000/88200/96000/176400/192000. Gate: metadata shows device rate locked for a 96k interface (HW) / QEMU null-sink loop.
- [ ] N04 Resampler quality: high-quality resampler configured (source-rate conversion only when rates differ), CPU cost measured. Gate: resample path active only on rate mismatch; CPU % in pw-top recorded.
- [ ] N05 WirePlumber ALSA/UCM rules complete: built-in mic/speaker routes per hardware profile (bulba-hwdetect), pro-audio profile auto-selected for studio interfaces. Gate: route dump per profile fixture; no silent wrong-device defaults.
- [ ] N06 Bluetooth audio best-codec default: A2DP priority LDAC > aptX HD > aptX > AAC > SBC by adapter/controller support, mSBC/HFP wideband for calls. Files: WirePlumber bluetooth config. Gate (HW): codec from `wpctl`/bluetooth log per headset class.
- [ ] N07 Compatibility always on: pipewire-pulse + pipewire-jack + ALSA plugin active by default (Wine/DAW/guitar chain works out of box). Gate: PulseAudio client, JACK client and ALSA client all open streams simultaneously in test.
- [ ] N08 Power-aware suspend policy: no idle-suspend for pro/USB interfaces on AC; battery profile may suspend idle sinks to save power (explicit tradeoff, default AC=quality). Files: session config + bulba-power hook. Gate: sink stays awake on AC 10min idle; battery behaviour recorded.
- [ ] N09 RT plumbing verified end-to-end: rtprio 95 (exists), memlock unlimited, `pw-top` shows RT scheduling actually applied (not fallback). Gate: checks in install test (`ulimit -r/-l`, pw-top RT column).
- [ ] N10 Audio measurement harness `scripts/measure-audio.sh`: loopback latency (pwcat/pw-loopback class), xrun counter, rate/quantum report. Gate: numbers in PERFORMANCE.md; regression = release fail.

### Display/compositor — Wayland picture quality + latency (N11–N20)
Default rule: enable automatically when connector/GPU/link reports support; show state in Settings→Displays and Control Center; never silently degrade.

- [ ] N11 VRR auto-on: compositor calls Smithay `use_vrr(true)` when `vrr_supported`, plus variable-refresh reporting to clients (`Refresh::variable`, r9 task 4). Toggle default ON. Files: `de/bulba-comp/src/udev.rs:1405,1050-1066`. Gate (HW): presented refresh tracks actual frame interval ±10%; QEMU shows capability plumbing only.
- [ ] N12 Tearing control for games: expose `wp_tearing_control` (Smithay bump or custom protocol impl, r9 task 5), allow-tearing default for fullscreen games. Gate (HW): tearing client presents without vblank wait in frame-time log; protocol global advertised.
- [ ] N13 Direct scanout default (link C03 layer-shell): fullscreen games scan out, copies=0. Gate: scanout assignment ≥99% frames logged (HW final).
- [ ] N14 Cursor plane + SKIP_CURSOR_ONLY_UPDATES default (r9 task 3): pointer-only moves never submit swapchain frames. Gate (HW): cursor-plane assignment logged; QEMU partial.
- [ ] N15 Idle-stop damage-driven repaint (r9 task 1): no refresh-rate wakeups at idle — latency features must not burn battery. Gate: idle wakeups ≤2/min, input latency unchanged (≤1 frame).
- [ ] N16 HDR auto path: color-management protocol + 10-bit path where GPU/panel/link support, SDR fallback with correct tone mapping, default auto. Files: comp color pipeline (depends on Smithay rev capabilities — r20 decides). Gate (HW HDR monitor): HDR metadata present; SDR screenshots unchanged.
- [ ] N17 Max bits-per-channel auto: highest BPC the link+panel+GPU negotiate (8 vs 10) chosen automatically, reported in Displays settings. Gate (HW): DRM connector bpc matches panel spec per test monitor.
- [ ] N18 Fractional scaling: compositor fractional-scale support + sensible default scale by DPI class (100% <150dpi, 125–150% HiDPI), games keep integer/native via scanout. Gate: screenshots at 100/125/150% no blurry-client regressions beyond protocol limits.
- [ ] N19 Input latency defaults: mouse accel profile flat available as "Gaming pointer" toggle (default accel-on for desktop feel, gaming profile one switch), keyboard repeat/delay in Settings, touchpad defaults sane. Files: comp libinput config + settings rows. Gate: input→presented delta logged (r9 task 7 method) per profile.
- [ ] N20 Game Mode one-switch profile (default auto on fullscreen game): VRR+tearing on, scanout priority, PipeWire quantum→128 (N02), MangoHud on (G06), scx game tuning. Toggle in Control Center + Settings→Power/Displays. Gate (HW): one game session shows all states active in logs; toggling off restores desktop defaults exactly.

## Order of execution (updated)
Wave 0 research (r1–r20) → verify pair → B01/B02 (UKI-first) → M02–M04 (logo
continuity) → E01–E07 → E14/E15 (A/B) → M01/M05–M08 (single-owner splash +
timeline gate) → M15–M20 (recovery) → N01–N20 defaults (PipeWire/Wayland,
with C03 layer-shell + C19/C20 measurements) → I01–I05 + C01 → D12/D13 + C05–C10
→ D01–D11 (settings incl. Sound/Displays rows) → I13 + L (hello/OOBE visuals) →
K (i18n) → F (kernel/hw incl. M11–M14) → G (gaming incl. N20 Game Mode) →
H (CI/site) → I/J release polish.

### Refresh rate and self-configuration defaults (N21–N24)
Bar (user, 2026-12-13): monitor always runs at its maximum refresh by default
(never silently stuck at 60Hz because of us); the system self-configures, but
any user choice — above all an advanced user's — wins permanently and stays
easy to change. No fighting the system.

- [ ] N21 Max-refresh default: output init selects the highest refresh at the panel's native/preferred resolution (EDID preferred resolution first, then max refresh within link capability), never a hardcoded 60Hz. Files: `de/bulba-comp/src/udev.rs` mode pick (currently connector-preferred only, :1041-1045) + connector mode enumeration. Gate (HW): 144/165/240Hz panel reports that rate in `wlr-randr`-equivalent/IPC dump on first boot; QEMU shows selection logic over fixture mode lists (unit test).
- [ ] N22 User choice wins forever: refresh/resolution/scale/VRR set in Settings→Displays persists per connector (EDID serial/name) in `~/.config/bulba/display.conf` (plain editable file, same pattern as theme/dock files) and is applied verbatim at every output init/hotplug — auto-selection runs only when no saved choice exists. Gate: set 120Hz manually → reboot/hotplug → still 120Hz (test); delete config → auto max returns.
- [ ] N23 Self-configuration transparency: one Settings→Displays/Audio/Power "Automatic" summary shows every auto-chosen default (refresh, VRR, scale, quantum, power profile) with its source (EDID/hwdetect/user) and a per-item override; nothing auto-applies invisibly. Gate: screenshot + readback values match actual state (r8 harness).
- [ ] N24 Advanced escape hatches: every automatic default also settable via plain config files and CLI (`bulba` subcommand or documented env/config keys), effective without reboot where the compositor supports mode-set (D07 IPC), documented in one man/help page. No GUI-only locked settings. Gate: advanced path changes refresh+quantum from terminal alone, survives reboot via N22 persistence.

### Dual audience — simple for beginners, powerful for experts (P01–P04)
Bar (user, 2026-12-13): the system must be good for both. Treating users as
incapable makes it unpleasant for capable ones. Defaults carry beginners;
experts find every control one click away, never locked or hidden behind hacks.

- [ ] P01 Progressive disclosure everywhere: simple view shows the few decisions that matter; advanced sections sit one click away (expander/Advanced pattern), never removed. Applies to installer, OOBE, settings, store, control center. Gate (r8 harness): beginner path ≤ limits in I06; every advanced control reachable in ≤2 clicks from its simple parent.
- [ ] P02 Respectful copy: texts assume intelligence — short reason + action, no lecturing, no "you must", errors state cause and fix; technical detail behind a "Details" expander, never dumped raw by default (r8 Center error defect). Gate: copy audit list in screenshot review; zero raw command dumps on default screens.
- [ ] P03 Every automation visible and reversible: auto-chosen values (refresh, VRR, quantum, power profile, drivers pruned) listed with source in Settings "Automatic" summary (extends N23), each overridable in place, override persists (N22). Gate: change any auto value → UI + readback agree after reboot.
- [ ] P04 Power-user contract: every GUI setting mirrored in plain config files (`~/.config/bulba/*`, `/etc/bulba/*`) and CLI/env where sensible (extends N24), keyboard-complete (r12 gates), documented in one help page. No GUI-only locks, no forced wizards on expert paths (CLI install stays scriptable end-to-end). Gate: terminal-only path can reproduce every GUI default and override.

## Q. App ecosystem and binary hosting — powerful next release (Q01–Q18)
Bar (user, 2026-12-13): next release must be *powerful* — the system ships full
of applications from day one, and new ideas keep landing here as tasks, not in
chat. Binary hosting answer up front: GitHub Releases carries the ISOs; `.bulb`
packages live on our own static repo server (signed index over HTTPS); recipes
live in git. Never LFS for binaries.

- [x] Q01 Binary-hosting decision doc with measured limits/costs: GitHub release asset limits and fair-use, LFS quotas, self-hosted static repo cost, S3+CDN threshold. File: `docs/HOSTING.md`. Gate: r22 evidence cited (opened official pages), decision recorded, no invented numbers.
- [ ] Q02 Repo server: static HTTPS hosting for `.bulb` + signed `index.json` per channel (official/community), directory layout `repo/<channel>/<arch>/`, immutable files (content = BLAKE3 name or versioned). Gate: `bulb repo add` + `bulb sync` + install from clean VM against the real URL.
- [ ] Q03 Publishing pipeline CI→repo: merged recipes build on self-hosted runner, artifacts + index signed (keys in secrets, fail-closed per H04 pattern), uploaded atomically (tmp+rename), previous index kept on failure. Gate: broken build does not corrupt live index (test with deliberately failing recipe).
- [ ] Q04 GitHub policy fixed: ISOs + SHA256SUMS on Releases only (2 GiB/file asset limit leaves headroom at 1.6–1.8 GiB; watch size budget I05), no `.bulb` in git/LFS ever. Gate: `.gitignore` + CI check reject >100MB binary blobs in repo.
- [ ] Q05 Recipe factory wave 1 — core utilities (target +30): file/coreutils-class tools missing today vs catalog (bat/fd/rg class already in), chosen from r23 shortlist with upstream activity check. Gate per recipe: `bulb-dev validate` + sandbox build + smoke run + lockfile (existing recipe gates), catalog count recorded.
- [ ] Q06 Recipe factory wave 2 — developer toolchain (+20): compilers/interpreters as recipes where sandbox-offline build is possible (vendored deps per Q08), else explicit deferral list with reason. Gate: each toolchain recipe builds offline in bwrap (network off proven).
- [ ] Q07 Recipe factory wave 3 — desktop apps (+25): terminal alternatives, text editors, file managers, archive managers, image viewers, media players, screenshot/record tools — Wayland-native first. Gate: each launches in installed test screenshot set (I02), themed Adwaita icons present (D14 metadata).
- [ ] Q08 Vendored-dependency policy for Rust/Go recipes: vendor tarballs BLAKE3-pinned alongside sources, cargo/go offline flags, lockfiles. Gate: previously-impossible Rust/Go candidate builds with network disabled and no host cargo registry reads.
- [ ] Q09 Media/pro apps wave (+12): mpv-class players, audio tools, obs-class recorder where buildable; big suites (LibreOffice-class) need size budget decision first (I05) — recipe or explicit no. Gate: each app opens and plays/records in test (HW for capture devices).
- [ ] Q10 System apps completion in catalog: settings-adjacent tools (bluetooth manager GUI, disk utility, monitor) preferring native Bulba apps (D-group) over foreign recipes. Gate: no duplicated functionality without reason recorded.
- [ ] Q11 Recipe metadata completeness gate: every recipe carries icon, screenshots≥1 (or explicit none), license SPDX, homepage, categories — enforced in `validate`. Gate: validator fails a fixture recipe missing each field; store renders all fields (D14).
- [ ] Q12 App catalog generation: machine-readable catalog (JSON) generated from recipes+metadata for Bulba Center, signed together with repo index. Gate: Center renders catalog-only data offline (D13/D14).
- [ ] Q13 Upstream watch: weekly automated check for new upstream releases per recipe (hash-bump PRs), never silent auto-merge. Gate: watch script output recorded; one real bump landed through full gates.
- [ ] Q14 Orphan policy: recipe with dead upstream/unbuildable >90 days flagged in catalog, never silently dropped. Gate: flag visible in `bulb recipe search`.
- [ ] Q15 Preinstalled set definition for Full image: which catalog apps ship by default (browser, terminal, files, editor, media, store, settings) within ISO budget. Gate: list in release notes with per-app MB.
- [ ] Q16 Fresh-system app proof: clean install → Spotlight finds a wave-3 app → install from repo server → launch, all in QEMU test. Gate: added to `test/uefi-install.py` or sibling test, PASS recorded.
- [ ] Q17 Next-release definition (v0.3.0 "powerful"): release gate = B01 both-bootloader PASS + E15 A/B + M08 zero-black + N01–N20 defaults measured + catalog ≥100 recipes + Q02 repo live. Gate: `.bulba/plan.md` release checklist with each item's evidence command; release blocked until all green.
- [ ] Q18 Ideas intake: this section is the living ideas list — manager appends every new idea here as a task with files/gate the day it appears, never chat-only. Gate: section updated in the same commit as any plan change.

## R. Apple Silicon (MacBook) port — full support track (R01–R12)
Bar (user, 2026-12-13): BulbaOS must run on MacBooks too — own bootloader ported,
installer script in the Asahi spirit but ours and better, everything optimized
and verified. Honest frame: this is a separate arm64 platform port. Apple
Silicon boot is vendor-controlled (personalization/SEP); support is claimed
per chip/model only with real-hardware evidence, never from QEMU.

- [ ] R01 Asahi reference study (`docs/MACBOOK.md`): boot chain (m1n1, pseudo-UEFI/EDK2 options), installer-script flow, per-chip support matrix (M1/M2/M3/M4 families: CPU/GPU/Wi-Fi/BT/audio/NVMe/USB/sleep/webcam), known upstream gaps (ISP camera, some codecs). Gate: every claim cites opened Asahi/upstream sources; matrix states support per chip honestly.
- [ ] R02 arm64 build foundation: aarch64 Buildroot defconfig (glibc, systemd, btrfs, zstd modules), Apple-Silicon kernel config via tracked patches (never untracked kernel tree). Gate: arm64 kernel Image builds; QEMU `virt` smokes userspace (Apple HW ≠ QEMU stated everywhere).
- [ ] R03 Graphics on Apple GPU: Asahi Mesa (AGX) integration decision — build flags/patches tracked reproducibly, software fallback until HW proves. Gate (HW): `vulkaninfo` lists AGX on a real chip; compositor opens on internal panel.
- [ ] R04 Bootloader port spike: `bulba-boot` aarch64 (`aarch64-unknown-uefi`) + boot-path decision doc (m1n1 chainload vs EDK2 standalone), logo first-frame (M02) on ARM GOP. Gate (HW): logo frame + kernel chainload on a real MacBook; QEMU code-level tests only until then.
- [ ] R05 Installer script (Asahi-spirit, ours better): `curl|sh`-grade script that checks chip support, resizes APFS volume safely, installs bootloader + recovery, then hands off to our installer; `--dry-run` mode, free-space checks, refuses unsupported chips with a clear message. Gate: dry-run + VM-mock partition plan verified; real macOS disk only with HW checklist.
- [ ] R06 Live environment for arm64: design + build (installer initramfs/session on Apple HW constraints; no x86 ISO pretense). Gate: live installer reaches disk page on HW (blocked until hardware), QEMU `virt` proves userspace parts.
- [ ] R07 Driver matrix closure per chip: Wi-Fi/BT firmware, NVMe, Thunderbolt/USB4 limits, keyboard/trackpad (SPI/HID), speakers/mics routing, lid sensors, battery stats. Gate (HW): matrix in docs/MACBOOK.md filled per tested model; untested = explicit unknown.
- [ ] R08 bulb arm64 channel: `aarch64` arch in recipes/repos, installer selects channel by machine, signed index per arch. Gate: arm64 `hello` recipe builds in sandbox and installs on QEMU virt.
- [ ] R09 Sleep/wake on Apple Silicon: per-chip mechanisms documented (upstream suspend support per generation), Bulba sleep profiles (F12) extended with Apple quirks. Gate (HW): suspend/resume cycles + drain %/h per model.
- [ ] R10 Displays on MacBook panels: internal panel native timings, ProMotion variable refresh treated by N21 max-refresh + N11 VRR paths, external display/HDMI matrix. Gate (HW): mode dump per panel class in docs.
- [ ] R11 Secure Boot reality on Apple Silicon: what Apple personalization permits/forbids for third-party boot chains, where our db-signing applies and where it cannot; policy documented, no false claims. Gate: doc reviewed against R01 sources; installer script enforces only what's legal/possible.
- [ ] R12 Supported-model claim gate: "MacBook support" published only as the R01 matrix with per-model HW evidence links; unsupported chips refused by R05 script with reason + link. Gate: website/docs matrix matches test evidence exactly (I01 zero-known-defects rule per model).

## Order of execution (updated)
Wave 0 research (r1–r23) → fix stage → verify pair → implementation pipelines
(bulb-journal, pipewire-defaults, sign-boot, index-pubkey, sleep-conf, store-mark,
loader-logo, settings-theme, oobe-errors, comp-panic, timedated, hosting-doc) →
B01 UKI-first → E01–E07/E14/E15 A/B → M zero-black+recovery → N defaults →
D settings/store → I/L/K UX+i18n → F kernel/hw → G gaming → R MacBook port
(research → arm64 foundation → bootloader spike → installer script; HW gates
per chip) → H CI/site → debugger/optimizer waves → release.

### Sleep deep track — best sleep, measured (F17–F24)
Bar (user, 2026-12-13): sleep is a flagship feature — target better than a
MacBook on our hardware classes: drain <0.5%/h in S3, <0.1%/h hibernating,
wake to a presented frame <1s, zero spurious wakes, resume with no black
flash (M14). Every number per model, HW-proven, never QEMU-claimed.

- [ ] F17 Per-model sleep matrix: DMI-matched quirk DB shipped as data files (extend F12 quirks system): mem_sleep choice, ec_no_wakeup, USB/WoWLAN wake policy, delay, ASPM — per tested model, unknown model = safe defaults + log line. Files: `overlay/usr/lib/bulba/sleep/quirks/`, `bulba-sleep`. Gate (HW): matrix docs table filled only from real test laptops; QEMU validates parsing/fallback only.
- [ ] F18 Drain measurement built-in: fuel-gauge sampling around every suspend (existing 99-bulba hook) + `bulba-sleep report` aggregating %/h per wake event, persisted log. Gate: report prints last-10 episodes with %/h; <0.5%/h S3 target flagged red when exceeded (HW).
- [ ] F19 Wake-source lockdown: `/proc/acpi/wakeup` masked by default except lid/power/RTC alarm; WoWLAN/WoL off on battery (drain), on-AC optional toggle. Files: bulba-sleep apply + Settings→Power row (D06). Gate (HW): no spurious wake in 8h S3 test log; manual wake sources still work.
- [ ] F20 EC drain quirks: `acpi.ec_no_wakeup=1` and related per-model cmdline quirks only where measured better (BOP-class evidence), never global. Files: quirks DB + installer cmdline generation. Gate (HW): A/B drain same laptop with/without quirk recorded.
- [ ] F21 Hibernate fast+correct: swap sizing (RAM+512MiB today) vs resume-time tradeoff measured, resume verified after suspend-then-hibernate at 3h/20m thresholds (F14), image integrity check on resume failure → clean boot fallback. Gate (HW): 10/10 hibernate-resume cycles, resume seconds recorded.
- [ ] F22 Resume path optimisation: compositor VT/CRTC restore without blank frame (M14), GPU context restore (NVIDIA preserve allocations already default), PipeWire stream resume click-free, NetworkManager reconnect prioritised. Files: comp resume path, pipewire suspend hooks, NM dispatcher. Gate (HW): lid-open→frame <1s, audio/network usable <2s, frame series shows no pure-black segment.
- [ ] F23 Inhibitor transparency: `systemd-inhibit --list` surfaced in Control Center/Power settings ("what's keeping it awake" list in plain words, P02 copy), caffeine toggle already real. Gate: block a suspend from a test app → UI names it correctly.
- [ ] F24 Sleep regression harness `scripts/measure-sleep.sh`: scripted rtcwake cycles (bulba-sleep-test exists), drain/resume log parsing, per-model report file. Gate: one full cycle run recorded (QEMU smoke + HW real numbers), wired into release evidence (I12).
- [x] F25 Fix sleep delay override chain (r26 finding): rename hook drop-in `99-bulba-local.conf` → `zz-bulba-local.conf` (lexicographic: shipped `99-bulba.conf` HibernateDelaySec=3h currently wins over quirk/low-battery delays); `bulba-sleep status` must report the effective merged value, not only the local file; evaluate battery <20% at suspend entry in the `99-bulba` hook (rewrite local drop-in pre-suspend), not only at boot-time apply. Files: `overlay/usr/bin/bulba-sleep`, `overlay/usr/lib/systemd/system-sleep/99-bulba`, `overlay/etc/systemd/sleep.conf.d/`. Gate: fixture test simulating systemd last-sorted-wins for the shipped+local pair; battery 15% at suspend-entry writes effective 20m.
- [x] F26 Fix `bulba-sleep-test` drain math (r26/r27 finding): pct = dWh/fullWh·100, pct/h = pct/((t1−t0)/3600000) — current formula double-counts planned seconds and never divides by energy_full; add charge_now·voltage_now fallback for charge-only gauges; episodes <1h flagged indicative-only. Files: `overlay/usr/bin/bulba-sleep-test`, `99-bulba` hook (shared quantity helper). Gate: synthetic log fixtures assert exact Wh/%/h outputs; part of F18 measurement chain.

## Completed evidence index

- B01 — uki-first-installer — `65f60fd` feat(boot): UKI-first install for systemd-boot and rEFInd (B01)
- B03 — uki-freshness — `a75d66c` feat(boot): UKI initramfs freshness gate with embedded extraction (B03)
- B04 — sign-boot — `9650872` fix(boot): sign bulba-boot and fail closed on signing errors
- B06 — recovery-uki — `61da4de` feat(boot): signed recovery UKI producer with quarantine-on-failure (B06); QEMU shell proof recovery-environment — `a1db50f` feat(boot): password-gated recovery shell via wheel credential (recovery-environment)
- B07 — recovery-boot-entry — `4f76fe0` feat(boot): recovery boot entry on installed ESP (B07)
- B09 — installer-refind-warning — `837234b` feat(installer): warn rEFInd is experimental in Advanced options
- B10 — bulba-boot-option — `9a8f0c4` feat(boot): bulba-boot installer option with fail-closed prereq (B10)
- B12 — boot-counting — `7c0f0ae` feat(boot): systemd-boot counting with uncounted recovery fallback (B12)
- C02 — comp-primary-panic — `077ac20` fix(comp): log primary DRM failure instead of panicking
- E02 — bulb-journal — `6363492` fix(bulb): durable transaction journal with dir sync and corrupt bail
- E03 — bulb-journal — `6363492` fix(bulb): durable transaction journal with dir sync and corrupt bail
- E04 — bulb-db-window — `b7bbc17` fix(bulb): cut-safe db commit window with pending-state reconcile (E04)
- E06 — bulb-index-pubkey — `15c10aa` feat(bulb): fail closed on keyless package indexes
- F25 — sleep-delay-fix — `04fc708` fix(sleep): zz drop-in wins and delay recomputed at suspend entry (F25)
- F26 — sleep-test-math — `5c516c7` fix(sleep): correct drain math, charge-gauge fallback, indicative flag (F26)
- M08 — boot-timeline — `8ee7049` test(boot): 250ms timeline harness with verdict algebra and Makefile gate (M08)
- Q01 — hosting-doc — `4b0ca0a` created docs/HOSTING.md; `3d82a94` docs(hosting): drop volatile download-count claim
- D04 — settings-bluetooth — `8794138` feat(settings): real Bluetooth page (power scan paired devices); v1 PASS (real bluetoothctl parse, Xvfb paired/no-adapter states), v2 PASS (fixture matrix screenshots, no repo edits)
