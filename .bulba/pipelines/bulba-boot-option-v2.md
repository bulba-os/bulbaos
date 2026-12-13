# bulba-boot-option v2 — behaviour under bulba-boot selection recovery unsigned

1. Missing bulba-boot.efi aborts before partition write bulba-install:210-212 resolves bootmnt then squashfs fallback fails neither non-empty block:209-217 wipefs -a:235 deferred case stub115-119 correctly doesn't weaken cleanup trap(221-228) preserves exit.
2. Unsigned refuses uki_signed(132-143) non-empty PE security dir (data dir4 sig_size!=0) bulba-install:213 refuses "refusing to partition".
3. sbverify failure refuses when verification runs bulba-install:214-215 sbverify shipped db.crt failed→fail before wipefs. Delimitation conditional sbverify+db.crt presence identical installed/recovery UKIs (186-187,197-198) absent sbverify only uki_signed presence check pre-existing pattern not bulba-boot-specific.
4. mkiso staging aborts before ISO creation missing source mkiso:86 exit1 sign failure:89 ||exit1 verify failure:90 ||exit1 (sign-secureboot --verify-efi count==1+cert verify:136-143) all precede grub-mkrescue mkiso:137 sign block gated keys/db.key(:88) keys absent --check-release(:93 under set -eu:3) dies require_keys (sign-secureboot:35-39) also before:137 no unsigned-ISO path.
5. efibootmgr failure→nonzero no INSTALL_DONE bulba-install:544 explicit ||fail (no ||true) bulba-boot universal follow-up:548 efibootmgr -v|grep -q BulbaOS||fail before INSTALL_DONE:550 fail exits1(:25) trap preserves rc(221-228).
6. Fallback BOOTX64 precedes NVRAM install -Dm644 "$BULBA_BOOT_EFI" "$BOOT/EFI/BOOT/BOOTX64.EFI" bulba-install:410 (re-checked:409) ESP unmounted:530 efibootmgr:544 firmware fallback exists entry creation fails success still refused (5).
7. Hold-R SKIP honest harness prints SKIP... (not scriptable via serial; code-read only) test:323 limitation documented310-320 (R held firmware key-repeat ~1.5s 1200ms menu window serial no keyboard) code-read RecoveryHold::update repeats75 0ms gaps>=1500ms held (logic:19-41 HOLD_MS:3) first R disables menu timeout (main:271-273→MenuState::key(Other) interactive logic:79) gap/other-key resets tests (tests/logic:71-91) no recovery entry flatten() None no spurious boot (main:273).
8. GUI EXPERIMENTAL present bulba-installer/main:303 "bulba-boot (EXPERIMENTAL)" description warning:297 row2 Bootloader::BulbaBoot(:312).
9. Artifacts f1 bulba-boot gate dir absent (cleaned after PASS f1 report) two remaining bulba-uefi-test-* concurrent systemd-boot runs (both serials --bootloader systemd-boot+INSTALL_DONE) not bulba-boot gate no B10/SKIP stdout retained verdict code-read instructed.

Agent: v2
Status: PASS
Evidence: bash -n installer OK sh -n mkiso OK sign-secureboot OK ast.parse test OK 4/4 syntax pass ordering prereq fail212 unsigned213 sbverify215 wipefs235 BOOTX64 install410<efibootmgr544<grep548<INSTALL_DONE550 mkiso exits86/89/90 check-release93 grub-mkrescue137 artifacts 2 uefi-test dirs both systemd-boot (gate cleaned) INSTALL_DONE both serials 0 bulba-boot gate logs retained.
Issues: none
