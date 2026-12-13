# BulbaOS roadmap: evidence-checked status

Date: 2026-12-13. Branch: `develop`. Disk guard at recount time
2026-12-13T08:38:49Z: 55 GiB free on `/home` (464 GiB volume, 89% used).

No earlier `docs/ROADMAP.md` was present in the tree or in git history
(`git log --all -- docs/ROADMAP.md` is empty), so this file is new. Nothing
was carried over unverified from a previous roadmap.

## How to read this file

- DONE means every agent in `.bulba/pipelines/<task>-state.json` has verdict
  `PASS`, with the pipeline name and commit hash on each line. A pipeline
  PASS covers only its declared angle; where a broader `docs/TASKS-100.md`
  gate is still open, the line says so and section 3 carries the rest.
- TASKS-100 checkboxes: 17 ticked, each with a line in its Completed evidence
  index. This roadmap does not replace that ledger.
- Counts at recount 2026-12-13T08:38:49Z: 58 pipeline state files, 47
  all-PASS, 11 not all-PASS (section 2 lists all 11). Recipe directories:
  55 tracked in git, 55 in the working tree.
- Recorded release artifacts (`.bulba/state.md`, built after `3c5c84c`):
  `bulbaos.iso` 1,636,366,336 B, SHA-256
  `8d96b17155e726c311e6a1f8ebaaa6f8260e7107bc71eb0eae7ac1046cb625c8`;
  `bulbaos-uefi.iso` 1,824,927,744 B, SHA-256
  `43761e7b31718df2f2c78bbc615d7cc0cc27bc77515c50ea83ec4cc3bca7b919`.
  Later test ISOs under `docs/BOOT_TIME.md` have different hashes; numbers
  there are tied to the hash recorded per run.
- Boot performance, QEMU without initramfs (`docs/BOOT_TIME.md`,
  2026-11-29, median of 5 interleaved boots): `systemd-analyze` total
  3.755 s to 3.472 s (-283 ms), `graphical.target` 2.783 s to 2.397 s,
  serial prompt 5497 ms to 5137 ms. This is not an end-to-end UEFI
  power-on-to-desktop number.

## 1. DONE (pipeline PASS, by group)

### Boot chain, UKI, Secure Boot

- `uki-first-installer` (B01) - `65f60fd`: signed UKI copied to
  `/EFI/Linux/bulbaos.efi`; gate recorded PASS for systemd-boot and rEFInd.
- `uki-freshness` (B03) - `a75d66c`: embedded `.initrd` equals the
  installer-generated image (section hash gate).
- `sign-boot` (B04) - `9650872`: `bulba-boot.efi` signing, fail-closed.
- `recovery-uki` (B06) - `61da4de`: signed recovery UKI producer with
  rescue cmdline.
- `recovery-boot-entry` (B07) - `4f76fe0`: recovery entry on the installed
  ESP, default entry unchanged.
- `bulba-boot-option` (B10) - `9a8f0c4`: `bulba-boot` installer option with
  fail-closed prerequisite.
- `boot-counting` (B12) - `7c0f0ae`: systemd-boot counting with uncounted
  recovery fallback after failed boots.
- `loader-logo` (M02 slice) - `4f90595`: full Bulba logo as the loader GOP
  first frame, orange-band fallback kept. Kernel logo (M03) and single
  pinned mode (M04) are not in this slice; see section 3.
- `loader-default-refind`, `live-loader-default` - `862dded`, `fc38302`:
  explicit loader defaults, dead live `loader.conf` removed.
- `secureboot-enroll` (B08 tool) - `862dded`: enrollment tool, PK to KEK to
  db order, unit/shell tests pass. Firmware acceptance on real hardware is
  a hardware gate (section 3), not part of this PASS.
- `early-comp-splash` (M06) - `c4381b3`: `bulba-comp` draws the splash from
  its first frame, real progress from `/run/bulba/splash-progress`,
  in-process handoff on first presented client frame, Plymouth off the
  critical path (`plymouth.enable=0`, no `splash` token on 7 cmdlines).
  Installed/manual-session captures in `docs/BOOT_TIME.md` show no black
  frame inside the compositor. The live-ISO path still fails the black-gap
  gate (section 3).
- `boot-timeline` (M08) - `8ee7049`: 100 ms then 250 ms screendump harness,
  serial anchors, banded verdict algebra (PASS only if the band upper
  bound is within gate). The harness is done; its current verdicts are
  FAIL (sections 3 and 4).
- `release-gate-wiring` (M09) - `73e74e1`: `make check` runs shell/python
  syntax checks then `make boot-timeline-check`, failing on any verdict
  other than PASS. A red `make check` is the correct current state.
- `macbook-research` (R01 study) - `4ba26cc`: pipeline PASS, research only.
  No Apple Silicon support is claimed anywhere in this file.

### Installer, OOBE, recovery

- `installer-refind-warning` (B09) - `837234b`: rEFInd presented as
  experimental in the installer Advanced options.
- `recovery-environment` - `a1db50f`: password-gated recovery shell via
  wheel credential. A recovery GUI (M17) is not claimed by this slice.
- `oobe-error-placement` - `d528e85`: OOBE errors render above the action
  row instead of below it.
- `oobe-illustrations` - `f6e1213` (assets), `a9a6e2d` (pipeline record):
  5 dark SVG page heroes wired into all OOBE pages (6.2 KiB total in the
  i1 report). The startup navigation bug found by the same pipeline is
  queued in `oobe-exclusive` (section 3), not fixed by this pipeline.
- `timedated-pack` - `0b0df30`: `systemd-timedated` binary, unit and
  D-Bus companions packed into the core package (timezone plumbing for
  OOBE/settings is code-level only in this slice).

### DE and compositor

- `comp-primary-panic` (C02) - `077ac20`: primary DRM failure logs a typed
  error instead of panicking.
- `resume-hardening` (M13/M14 code) - `8bee95e`: panic-free resume ladder,
  forced redraw on activate. Wake timing on real hardware is section 3.
- `settings-live-theme` - `765150a`: saved light/dark theme selection is
  applied live, gated on save.
- `pipewire-defaults` (N01/N06 slice) - `7336749`: multi-rate PipeWire
  profile (44100 to 192000 Hz allowed rates) and Bluetooth audio codecs
  (`BR2_PACKAGE_SBC`, FDK-AAC, LC3, Opus, libsndfile in defconfig).
  N01/N06 slice done, both still unticked in the ledger. N02-N05 and
  N07-N20 measurement items remain open (section 4).
- `store-installed-mark` (D12 slice) - `abae4b2`: Bulba Center parses the
  installed marker `●` as a flag, not as the package name. Async search
  (D13) is not in this slice.
- `early-comp-splash` is listed under Boot above; it is also the
  compositor single-owner splash mechanism.

### bulb packages

- `bulb-journal` (E02, E03) - `6363492`: journal persists directory modes,
  syncs file and parent dir, corrupt journal bails loudly.
- `bulb-db-window` (E04) - `b7bbc17`: cut-safe db commit window with a
  pending-state reconcile marker.
- `bulb-index-pubkey` (E06) - `15c10aa`: index loading requires a pubkey
  unless `--insecure`.
- `bulb-lazy-index` (E18 slice) - `3d11e6d`: lazy repo index loading for
  local commands.
- `ab-os-status` - `dac1a6f`: read-only `bulb os status` reporting slot A
  present / slot B absent from subvolumes, cmdline and mounts. Read-only
  by design; there is no apply path (sections 3 and 4).

### Sleep and power

- `sleep-conf-fix` (F12 slice) - `087bda5`: uppercase `MEM_SLEEP` /
  hibernate-delay keys from `/etc/bulba/sleep.conf` and per-model quirk
  files apply in documented precedence.
- `sleep-delay-fix` (F25) - `04fc708`: `zz-bulba-local.conf` wins the
  lexicographic merge; delay recomputed at suspend entry (`bulba-sleep
  status` reports the effective merged value).
- `sleep-test-math` (F26) - `5c516c7`: drain math fixed to
  pct = dWh/energy_full x 100 and pct/h over measured elapsed hours,
  charge-gauge fallback, episodes under 1 h flagged indicative-only.
- `sleep-quirk-db` (F17 slice) - `aaf5c57`: allowlist quirk DB parser
  replaces blind sourcing of quirk files.
- `sleep-wake-lockdown` (F19 code slice) - `7f882d1`: wake-source lockdown
  applied by `bulba-sleep`. HW gate still open: 8h S3 soak per model, and
  the D06 Settings toggle is deferred; the F19 ledger gate is not met
  (section 3).
- `sleep-ec-quirk` (F20 slice) - `7f11874`: `EC_NO_WAKEUP` quirk key
  consumer in the wake lockdown, per-model only.
- `sleep-measure-episodes` (F18 slice) - `677091c`: per-mode episode log
  persisted to `/var/log/bulba-sleep.log`, `bulba-sleep report` prints the
  last 10 episodes. No per-model drain numbers are recorded yet
  (section 3).
- `sleep-research` (r26/r27) - `f9377c9`: research pipeline PASS. Research
  findings only; the drains they propose to measure are in section 3.

### Build reproducibility

- `patch-audit` - `73e74e1` (shared Makefile commit): `make patch-audit`
  compares the pristine Buildroot tree plus tracked patches against the
  working tree and reports drift.
- `fix-plymouth-patch` - `a9a1cf7`: genuine Makefile patch loop,
  regenerated Plymouth patches, libadwaita patch tracked.
- `capture-librsvg-patch` - `a841355`: librsvg no-tools hand edit captured
  as tracked patch 0008.
- `mesa-drift` - `4edaa81`: tracked deletion of the two Mesa 26-only
  patches in the NVK downgrade, so the pinned Mesa 25.3.5 patch step
  applies against the pristine tarball. NVK on RTX 50 hardware is
  section 3.
- `release-gate-wiring` is listed under Boot above.
- `recipes-wave-core` - `c13664a`: 12 core-utility recipes (`pv`, `mtr`,
  `iperf3`, `fdupes`, `entr`, `screen`, `detox`, `colordiff`, `dos2unix`,
  `socat`, `parallel`, `task-spooler`); pipeline all-PASS at stage 2
  (i1/v1/v2 PASS). The catalog gate (>= 100 recipes, section 4) is still
  open, and the extractor bug these recipes worked around is the
  in-progress `fix-recipe-extract` (section 2).

### Site and repo server

- `hosting-doc` (Q01) - `4b0ca0a`, `3d82a94`: `docs/HOSTING.md` records
  the binary-hosting decision (GitHub Releases for ISOs, own static repo
  for `.bulb`, recipes in git, never LFS).
- `repo-server` (Q02 slice) - `6026f4e`: `server/repo/publish.sh` builds
  the signed channel index with `bulb-dev repo-add` and swaps it
  atomically (staging dir, lock, carry-forward of immutable files,
  rollback on failure). This is the publisher slice only. Q02's gate
  (install from the real URL in a clean VM) is not met; see section 4.
- `site-scaffold` - `7b24ed4` (shared commit): static site scaffold in
  `site/` (index, styles, README), honest development-preview caveat,
  v0.2.0 ISO sizes and hashes from `.bulba/state.md`. No deployed URL is
  recorded in the sources; deployment (H13) remains open.
- `tick-tasks` (meta) - `35cf652`: the 17 TASKS-100 ticks and evidence
  index this roadmap is built from.

## 2. IN PROGRESS (declared, not all-PASS)

State-file stage and verdicts at recount 2026-12-13T08:38:49Z (all 11
not-all-PASS pipelines):

- `ab-update-plan` - stage 1: i1 PASS, v1/v2 pending. Angle: `bulb os`
  plan/update bundle verify and dry-run, no apply by design.
- `adwaita-canon-audit` - stage 0, all pending. Angle: Adwaita canon
  audit across DE apps (widgets, colour, spacing, type).
- `btrfs-scrub-service` - stage 0, all pending. Angle: weekly btrfs scrub
  timer/service, status and repair guidance.
- `bulba-i18n-crate` - stage 1: i1 and v1 PASS, v2 pending. Foundation
  crate with catalogs, locale detection and fallback chain, plus sample
  en/ru/de catalogs (`7b24ed4`). Migrating the apps onto it (OOBE macro
  keys, apply-helper writer) is explicitly deferred in the i1 report.
- `comp-ipc-displays` - stage 1 (fix done, verify current): i1 PASS,
  f1 PASS, formal v1/v2 pending. The v1 mid-fix report
  (`.bulba/pipelines/comp-ipc-displays-v1mid.md`) was ISSUES for two live
  reasons: missing in-guest proof artifacts for the display-list evidence
  and the saved-scale-drop bug. The interlace picker risk it also raised
  is fixed in the current tree (`udev.rs` interlace flag,
  `ipc.rs` picker drops interlaced). The f1 fix PASS addresses both live
  reasons (in-guest proof captured in serial logs; scaleless set/auto now
  persists the current scale); formal v1/v2 verdicts are still pending.
  Working-tree edits to `ipc.rs`, `udev.rs`, `state.rs`, `splash.rs` and
  settings are uncommitted.
- `fix-recipe-extract` - stage 1: i1 PASS, v1/v2 pending. Angle: recipe
  extract strip-path fix with regression test and jq build (the extractor
  bug `recipes-wave-core` worked around).
- `hardware-coverage-audit` - stage 0, all pending. Angle: exhaustive
  hardware coverage matrix (kernel, firmware, Mesa, audio, wifi).
- `mode-pin-handoff` - stage 0, all pending, declared during this
  refresh (`df50009`). Angle: pinned mode from loader through kernel to
  compositor, splash exit on first frame (M04/M07).
- `oobe-exclusive-mode` - stage 0, all pending. Angle: OOBE as the sole
  window, no shell wallpaper, undeletable session flow. The OOBE startup
  navigation fix (Finish page shown first, from `nav.replace` order) is
  queued in this pipeline per `7e1f7b8`.
- `roadmap-refresh` - stage 1: i1 PASS, v2 ISSUES, v1 and f1 pending.
  This file is its i1 deliverable; f1 applies the v1/v2 fixes at recount
  time above.
- `security-baseline` - stage 0, all pending. Angle: nftables default-
  deny, listening-service audit and lockdown, verified in QEMU.

## 3. HONEST GAPS AND HARDWARE GATES

No item below is claimed from QEMU. Each names the missing evidence.

1. Secure Boot enrollment on real firmware: the enroll tool and its tests
   pass (`secureboot-enroll`, `862dded`), but the i1 QEMU attempts never
   reached a successful enrollment: plain OVMF CODE rejected PK writes
   with EINVAL, and the secboot CODE template never booted the ISO (240 s
   and 600 s attempts, no matching secboot VARS template on the host).
   Firmware acceptance is a hardware gate (B08).
2. NVK on RTX 50: Mesa is pinned to 25.3.5 by tracked patches
   (`mesa-drift`, `4edaa81`). No `vulkaninfo` output from an RTX 50 card
   exists in the recorded sources. The pin-or-rebase decision (F07) is
   open.
3. Sleep drain on real laptops: the measurement chain is code-complete
   (F18/F25/F26 slices above), but no per-model S3 or hibernate drain in
   %/h is recorded. Episodes under 1 h are indicative-only by design.
   Targets (F17-F24: S3 <0.5%/h, hibernate <0.1%/h) are unmeasured.
   F19's HW gate (no spurious wake in an 8h S3 test log, manual wake
   sources still work) is likewise unmeasured, and its D06 Settings
   toggle is deferred.
4. Wake to presented frame <1 s: `resume-hardening` (`8bee95e`) is code
   level (M13/M14). No lid-open-to-first-frame timing from real hardware
   exists in the sources; QEMU smoke is not a wake-time proof (F22/M13).
5. Live-path black gap (M02-M04): the loader logo (M02 slice) and the
   compositor splash (M06) exist, but on the live ISO nothing presents
   after the firmware/loader frame on QEMU (live runs cage+installer via
   onboarding, which presents nothing there), and the pre-compositor
   kernel gap is unchanged. Kernel logo (M03) and one pinned mode
   everywhere (M04) are unticked; `mode-pin-handoff` is stage 0.
   Latest recorded gate runs (`docs/BOOT_TIME.md`, gate 0.5 s on QEMU):
   UEFI ISO, worst open-ended pure-black span 80.293 s (9.517 s to
   89.810 s), lower-bound interval >= 80.543 s, verdict FAIL; standard
   ISO (M06 run), observed span 5.998 s (5.744 s to 11.742 s),
   lower-bound interval >= 6.254 s, verdict FAIL. `make check` is red
   until this closes. The installed path is not the failing one:
   `test/uefi-install.py --bootloader systemd-boot` recorded PASS with
   `plymouth.enable=0` on the installed cmdline (M06 section).
6. A/B apply path: `bulb os status` is read-only and reports slot B
   absent (`ab-os-status`, `dac1a6f`). The installer creates no
   `@root-next` slot (no match for `root-next` under `installer/`), and
   E15 (`bulb os update/rollback` with snapshot, verify, health check
   and auto-fallback) is unticked. `ab-update-plan` covers verify and
   dry-run only, and is stage 1 (i1 PASS, verify pending).
7. T0 boot picker: per the `comp-ipc-displays` i1 report, no max-refresh
   boot picker exists in current code; output init still picks the first
   PREFERRED mode. A display-auto picker exists only in the IPC path of
   that in-progress pipeline. Boot-time integration is queued work, and
   N21/N22 (max-refresh default, user choice wins) are unticked.
8. Steam and Proton: absent. Grep for `steam|proton|gamescope|mangohud`
   over tracked/source files in `recipes/`, `de/`, `config/` and
   `overlay/` (`git grep` on tracked files only; untracked build trees
   such as `de/target/` are excluded) returns 0 matches in each tracked
   tree. G01-G06 (XWayland path, Steam, Proton, gamescope, MangoHud) are
   all unticked.
9. OOBE navigation fix: the illustrations i1 report found startup lands
   on Finish first because `nav.replace` leaves the last page visible;
   the fix was out of that partition and is queued in
   `oobe-exclusive-mode` (stage 0, no verdict yet). Until that pipeline
   passes, first-run startup correctness is open, screenshots of the
   individual pages notwithstanding.

## 4. Next release criteria v0.3.0 (from Q17, with current verdicts)

Q17 definition as written in `docs/TASKS-100.md`: release gate = B01
both-bootloader PASS + E15 A/B + M08 zero-black + N01-N20 defaults
measured + catalog of at least 100 recipes + Q02 repo live; release
blocked until all green, each item proven by the command recorded in
`.bulba/plan.md`.

| Criterion | Current | Evidence |
|---|---|---|
| B01 both-bootloader PASS | PASS | `uki-first-installer` all-PASS, `65f60fd`; B01 ticked with gate `test/uefi-install.py` PASS for systemd-boot and rEFInd |
| E15 A/B update | NOT MET | E15 unticked; only read-only `bulb os status` (`dac1a6f`); no `@root-next` in installer; `ab-update-plan` stage 1 (i1 PASS) is dry-run only |
| M08 zero-black (<=0.5 s QEMU) | NOT MET (FAIL) | Harness done (`8ee7049`), verdict FAIL both ISOs: UEFI lower bound >= 80.543 s, standard >= 6.254 s (see section 3 item 5) |
| N01-N20 defaults measured | NOT MET (partial) | N01/N06 slice done, both still unticked in the ledger (`pipewire-defaults`, `7336749`); N02, N03, N04, N05, N07-N20 unticked, no measurement-harness numbers recorded; display defaults also sit behind in-progress `comp-ipc-displays` |
| Catalog >= 100 recipes | NOT MET | 55 tracked recipe directories in git, 55 in the working tree (recount 2026-12-13T08:38:49Z); both counts below 100 |
| Q02 repo live | NOT MET (slice done) | Publisher exists and is pipeline-PASS (`repo-server`, `6026f4e`), but Q02 is unticked: no recorded install from the real URL in a clean VM, no live repo URL in the sources |

Overall v0.3.0 verdict: NOT READY. One of six criteria passes. The
blocking items in order of the Q17 list are E15, the M08 black gap,
N01-N20 measurement, the catalog count, and the live repo.

## Updating this file

Recompute the counts before editing: pipeline all-PASS from
`.bulba/pipelines/*-state.json`, TASKS-100 ticks, `git ls-files
recipes/`, and the latest `docs/BOOT_TIME.md` gate numbers with their ISO
hashes. A DONE line needs a pipeline name plus a commit that exists in
`git log`. Hardware items move only with per-model measurements recorded
in the repo.
