# installer-refind-warning v2 — behaviour under default choice accidental rEFInd selection

- main.rs:244,287-315 default unchanged. Cell init SystemdBoot; advanced_window constructed only presented gear click (connect_clicked→present 312-314). Welcome/Disk/Confirm never references bootloader except reading at install (617). Diff only 295/298 ordinary users never open Advanced never see warning/choice install defaults systemd-boot.
- :298,304-310,27-33,123-127 no accidental regression. Combo order index0 systemd-boot index1 rEFInd; mapping by index (selected()==1→Refind else fail-safe SystemdBoot) never label string, "rEFInd (EXPERIMENTAL)" cannot leak backend argv. name() still "refind" matching bulba-install.sh:40,234,373.
- :295 vs verify.md:18-23 state.md:34-36 plan.md:83 TASKS:11,19 bulba-install:213,240-245 warning accurate neither over/underclaim. Records rEFInd starts kernel only initrd= root= lost FAIL login prompt not found not release-ready; systemd-boot QEMU PASS. "verified recommended default" matches state; EXPERIMENTAL/may not boot/root= known issue hedges deterministic-in-test failure without universal all-fw claim (B01 UKI open). Satisfies B09 hide-or-warn warn branch.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-installer --release 3 passed/0 failed/0 ignored; git diff --stat main.rs 1 file +2/-2 hunk 292-298 tests 702-786 untouched; greps bootloader/advanced/selected + rEFInd across main.rs bulba-install.sh verify/state/TASKS cited; df73G. Not run GUI/QEMU text-only angle no live UI path changed.
Issues: none
