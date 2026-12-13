# recovery-boot-entry i1 (general retry) — implementer report

Agent: i1
Status: PASS
Evidence:
- Partial assessment (git diff first): installer/bulba-install.sh +23 lines correct kept unchanged. Recovery prereq :145-151 with installed-UKI check before wipefs :169 reusing uki_signed+sbverify source /bulba/bootmnt/EFI/Linux/bulbaos-recovery.efi squashfs fallback /bulba/rootfs/usr/share/bulba/bulbaos-recovery.efi (matches build-uki staging/quarantine). ESP copy :253 systemd-boot bulba-recovery.conf :271-276 (loader only) rEFInd menuentry :288-292. test/uefi-install.py +67 mostly correct one fix retry agent: ESP switch reuses fstab-mounted /boot/efi (umask=0077 all via SUDO) /tmp/espcheck mount fallback only instead always double-mount vfat ESP.
- bash -n installer OK py_compile OK generated switch payload bash -n OK.
- ISO freshness: build/bulbaos.iso (05:03) after installer edits (05:00) squashfs usr/bin/bulba-install contains RECOVERY_UKI lines145-150,253,276. xorriso /EFI/Linux bulbaos-recovery.efi 49M present (El Torito /efi.img 2.9M loader stub). No rebuild needed.
- Full gate 1 attempt no rerun: python3 test/uefi-install.py --iso build/bulbaos.iso --bootloader systemd-boot EXIT0: "PASS: live install and persistent-NVRAM installed boot (systemd-boot)" + "PASS: recovery entry reached rescue mode". Recovery serial artifacts build/test-tmp/bulba-uefi-test-d85xx3bo/recovery.serial.log banner locked-root line Press Enter (grep counts1/1).
Report:
- Design installer fail-closed prereq before partitioning copies signed recovery UKI ESP /EFI/Linux/bulbaos-recovery.efi systemd-boot bulba-recovery.conf rEFInd menuentry "BulbaOS recovery" neither initrd/options (UKI cmdline systemd.unit=rescue.target build-uki:108).
- Default unchanged loader.conf still default bulba (installer:263) live-install asserts grep -qx 'default bulba' loader.conf + recovery entry/UKI presence no initrd/options before switch. systemd-boot matches default glob entry id including ".conf" (loader.conf(5) confirmed systemd source + died-run probe default bulba-recovery booted normal) sort order bulba.conf first full installed boot passed both entries present.
- Rescue marker test switches loader.conf default bulba-recovery.conf ESP via serial sudo running installed system reboots gates serial "You are in rescue mode" + "Cannot open access to console, the root account is locked." + "Press Enter to continue." Limitation stated test output root locked (passwd -l root installer:361) sulogin no shell no rescue login faked.
- Risks rEFInd recovery-switch branch (default_selection by title per shipped sample refind.conf) code-complete live-check-asserted not executed this run (gate systemd-boot only per scope). Disk65G free after.
