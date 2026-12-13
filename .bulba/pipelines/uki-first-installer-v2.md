# uki-first-installer v2 — behaviour under live UKI wrong-label fallback unsigned artifact

1. Missing UKI aborts before wipe: bulba-install.sh:119-121 fail closed neither /bulba/bootmnt/EFI/Linux/bulbaos-installed.efi nor squashfs fallback; wipefs:158 sfdisk159 mkfs176-180. Fixture rerun missing exit1 stub log only two lsblk no wipefs/sfdisk/mkfs.
2. Unsigned refused: uki_signed() :125-136 parses PE security directory (data dir4 size) fail:137 + optional sbverify:138-140. Extracted probe real signed installed+live SIGNED; /tmp copy security size zeroed (orig2240) UNSIGNED; garbage UNSIGNED. Host sbverify --cert keys/db.crt passes real installed fails synthetic. Fixture unsigned stub PE exit1 before wipefs.
3. Signing failure nonzero: build-uki:83 ukify or die :84 --sign-efi or die "UKI signing failed" :86,:94 verify or die both build_one calls101-102. sign_efi() sign-secureboot:145 dies exit1 (:16) sbsign/verify failure. Read-only no rebuild.
4. Live UKI never installed entry: only ESP copy bulba-install:241 ($INSTALLED_UKI→EFI/Linux/bulbaos.efi); no bulba.efi/live ref installer. systemd-boot entry only linux /EFI/Linux/bulbaos.efi. Installed variant root=LABEL=BULBAOS-A ... resume=LABEL=BULBAOS-SWAP (build-uki:64) matching mkfs.btrfs -L BULBAOS-A (installer:180); live bulba.efi root=LABEL=BULBAOS-ROOT (build-uki:63) not reused. Fixture cmp ESP byte-identical signed installed both branches.
5. rEFInd branch (:261-276) only timeout menuentry UKI loader line; grep branch no options/initrd/root= lines, conf write after cp -a rEFInd tree no stock conf survives. Fixture pass.
6. mkiso-uefi fallback: :57 ${BR_OUT:-$ROOT/buildroot/output}/images/bulbaos-installed.efi exits1 missing(58) verifies --verify-efi signing(63).
7. Follow-up harmless confirmed default sweep sign-secureboot:405-413 signs bulba.efi only, build-uki sole producer bulbaos-installed.efi signs+double-verifies directly (84,86,94); mkiso:64 mkiso-uefi:60,73 only copy nothing overwrites unsigned after.
8. No tampering git diff only 4 tracked scripts no test files modified.

Agent: v2
Status: PASS
Evidence: bash -n all5 scripts OK; line-ordering prereq fails installer:121,137 before wipefs:158; uki_signed probe 2 SIGNED/2 UNSIGNED+garbage expected; host sbverify OK real installed failed synthetic; fixture rerun /tmp/opencode/bulba-fixture/run.sh RESULT pass24 fail0 (systemd9 refind9 missing3 unsigned3) logs zero destructive; git diff 4 files 0 test files.
Issues: none
