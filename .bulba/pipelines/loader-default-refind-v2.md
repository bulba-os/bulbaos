# loader-default-refind v2 — behaviour under glob fallback sort order entry rename

- bulba-install:279 writes default bulba.conf :286 creates entry id bulba.conf same block glob (matched entry ids incl literal .conf loader.conf(5)) names type-1 directly. Old default bulba matched neither bulba.conf nor bulba-recovery.conf normal boot rested sort/fallback installed default no longer does. Entry rename breaks match visibly test:163 asserts exact grep -qx.
- test:223,227-228 recovery precondition exact default bulba.conf anchored sed (^default bulba\.conf$) rewrites bulba-recovery.conf postcondition re-greps exact. Target entry installer:292. Drifted default test fails loudly not silently no-ops.
- installer:301-302,311 rEFInd default_selection bulbaos.efi matches only normal loader path; bulbaos-recovery.efi does not contain substring bulbaos.efi unlike title BulbaOS substring-matches both titles. Installed rEFInd serial Starting bulbaos.efi proving recovery-first pick gone.
- test:237-240 recovery appends default_selection "BulbaOS recovery" last both EFI/refind/refind.conf + EFI/BOOT/refind.conf (identical installer:316 copies one to other) via /tmp-staged sudo -S stdin cannot eat pipe. Last-line-wins proven recovery serial Starting bulbaos-recovery.efi + rescue markers; first-wins normal UKI would boot instead.
- boot/bulba-boot/src (decoder.rs logic.rs main.rs) grep loader=0 matches. No loader.conf parser bulba.conf cannot break bulba-boot.
- Scope note not issue task: scripts/post-build.sh:95 live-image default bulba untouched outside installer/test loader hunks scope. MANAGER FOLLOW-UP queued: live loader.conf default explicit fix task.

Agent: v2
Status: PASS
Evidence: Read-only no QEMU rerun brief (v1 owns gates). git diff loader hunks installer+test only (concurrent enroll excluded). bash -n OK py_compile OK bulba-boot/src grep loader 0 matches 3 files. Artifacts direct build/test-tmp/bulba-uefi-test-7fd9nmd0 (systemd) + o09evmgf (refind) each recovery.serial.log 1x rescue mode +1x sulogin locked-root; gate logs /tmp/opencode/gate-systemd-boot.log + gate-refind.log both installed-boot PASS + recovery PASS exit0. Gates2/2 recovery boots2/2.
Issues: none
