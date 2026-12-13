# boot-cmdline-unify i1 (general) — implementer report

Centralised all nine boot command-line sites scripts/boot-cmdline.sh (new44 lines) sourced build-uki.sh mkiso.sh mkiso-uefi.sh No token added removed reordered any site.
Token table per site sequence diff assembled cmdline uki-live16→16 diff0 uki-installed-common17→17 0 uki-installed19→19 0 uki-installed-b19→19 0 uki-recovery20→20 0 grub-live15→15 0 grub-safe10→10 0 grub-console10→10 0 uefi-live16→16 0.
Checks bash -n/sh -n all4 pass shellcheck -s sh all4 rc0 sourcing caller set -eu sh pass prints COMMAND=zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active generated grub.cfg new unquoted heredoc vs old quoted byte-identical full ISO build SKIPPED 37G free /home92% use4.8G /tmp concurrent builds mkiso needs buildroot target/kernel signed UKIs sudo chown mksquashfs grub-mkrescue.

Agent: i1
Status: PASS
Evidence: 9/9 sites token-identical (0 new0 missing same order) 4/4 files syntax OK shellcheck rc0 grub.cfg byte-identical ISO build skipped (disk/concurrency above).
Report Files new scripts/boot-cmdline.sh edited scripts/build-uki.sh (source+4 assignments) scripts/mkiso.sh (source+3 GRUB entries) scripts/mkiso-uefi.sh (source+live UKI cmdline) Shared runs named (BULBA_CMDLINE_CONSOLE _FBCON _QUIET0 _QUIET3 _STATUS _COMMON _SLEEP _RESUME _ROOT_INSTALLED _ROOTFLAGS_INSTALLED) each site composes original order duplicated fbcon run GRUB live entry preserved verbatim (pre-existing literal) plymouth.enable=0 unchanged everywhere no splash token re-added (M06) Risk GRUB heredoc now unquoted future literal $ or backtick GRUB must escaped comment heredoc says so No git operations.
