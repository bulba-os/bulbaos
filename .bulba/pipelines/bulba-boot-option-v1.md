# bulba-boot-option v1 — claims against code tests tampering

Scoped diff vs HEAD a2c3b21:
- Fail-closed prereq before wipe bulba-install:210-215 bootmnt then squashfs fallback uki_signed+conditional sbverify --cert db.crt all fail (exit1) actual wipefs:235 after block :45 accepts bulba-boot only case list.
- ESP install branch:400-410 copies only BOOTX64.EFI sole loader.conf write systemd-boot branch:360 no loader entries bulba-boot.
- NVRAM ordering unmounts:530,532 efibootmgr...||fail:544 grep check:548 INSTALL_DONE:550.
- Discovery preference logic:123-130 sorts non-recovery first preferred bulbaos.efi first (:153-155) recovery last (:145-147) manager excluded (:149-151) MenuState selected0 (:64) git diff HEAD boot/bulba-boot/ README only no logic edit.
- mkiso staging mkiso:78-92 IMAGES then TARGET then cargo product cargo build only if product missing (:82-84) missing source exit1 (:86) sign+verify keys/db.key present (:88-90 count==1 sign-secureboot:140-141) TARGET squashfs copy installed:92 before mksquashfs:106 ISO creation:137 unsigned-when-no-key mirrors mkiso-uefi SIGN_EFI installer still fail-closes runtime.
- GUI wiring enum/name/combo de/bulba-installer diff hunks (enum~:22-33 combo~:294-312) installer_command passes --bootloader bulba-boot (:125-127) test addition only asserts final arg (:790-794) existing systemd-boot assertion intact (:780-789).
- Test mode test:169,224,244-270,309-323 choices ESP assertions incl test ! -e loader.conf B10 ESP-vs-ISO sha tie osirrox explicit hold-R SKIP tamper test exactly1 deleted line (parser replaced) needed tuple byte-identical HEAD:266 vs current:301 README note (boot/README:64) matches :410/:544 code.
- Minor not blocking osirrox-missing fallback test:257 compares host cargo product sha (a4137ff3…) differs signed staged copy fallback could only spurious-fail never spurious-pass osirrox present here.

Agent: v1
Status: PASS
Evidence: bash -n installer OK bash -n+sh -n mkiso OK py_compile OK (pycache removed tree untouched) Cargo rerun myself de/bulba-installer3 passed boot/bulba-boot16+8=24 passed Extracted current build/bulbaos.iso (sha b105af1c… differs f1 gate7a9819c3… dispatch note) myself /EFI/Linux/bulba-boot.efi sha bc56edd9… == build/iso staged == target/usr/share/bulba/bulba-boot.efi == squashfs copy (unsquashfs -cat) sbverify --cert keys/db.crt OK rc0 --list count1 ISO extract+squashfs copy f1 gate disk removed f1 report (on-disk uefi-test bxhz9x68/r0hpqv4y systemd-boot runs no bulba-boot gate artifact) QEMU rerun not done (optional dispatch concurrent systemd-boot QEMU current ISO active disk52G) verdict code read + fresh ISO/squashfs extraction not f1 stdout claim.
Issues: none
Manager note: code commit deferred until M06 fix completes (shared mkiso.sh/test hunks), then combined commit.
