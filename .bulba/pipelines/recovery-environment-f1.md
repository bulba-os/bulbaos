# recovery-environment fix f1 (general) — implementer report

Facts:
- Only test/uefi-install.py edited (+47/-24) B07 comment+recovery boot block only live/installed/B03 stages+needed tuple untouched (new recovery asserts inline no new marker needed).
- Removed You are in rescue mode Press Enter to continue root account is locked asserts. Added gate prompt BulbaOS recovery password: (180s) one wrong-token send asserting authentication failure (attempt1/3)+second prompt+absence shell unlocked/bulba-recovery#/uid=0(root) correct harness PASSWORD asserting shell unlocked+bulba-recovery# prompt run_command(id) asserting uid=0(root) poweroff sync; systemctl poweroff; sync; busybox poweroff; sync; echo o > /proc/sysrq-trigger with proc.wait(60) rc==0 asserted after VM exit recovery serial counted both passwords asserted0.
- ISO not rebuilt build/bulbaos.iso(08:13) postdates gate files(08:08) extracted /bulba/rootfs.squashfs sha256 975b479d... equals build/iso/bulba/rootfs.squashfs extracted gate/drop-in/bulba-install diff-identical current source conditional rebuild not triggered.
- Full gate attempt1 passed e2e (run_dir bulba-uefi-test-xvfcktoj) recovery transcript markers order prompt authentication failure(attempt1/3) prompt shell unlocked bulba-recovery# id uid=0(root) gid=0(root). Independent grep recovery.serial.log prompt2 failure1 unlocked1 uid01 harness password0 wrong-token0.
- Risks df48G→46G run_dir retained parallel suspend-smoke QEMU running untouched refind shares recovery code not run (task gate systemd-boot).

Agent: f1
Status: PASS
Evidence: py_compile OK (pre/post) python3 test/uefi-install.py --bootloader systemd-boot rc0 attempt1 ISO: sha256=76ad3b2263e167f1fd3830ddfc43f8784cc1934d23b673b11b7a6b26ea361084 B03 PASS installed /boot/initramfs-linux.img sha==embedded .initrd sha==a93d2a53… PASS live install+persistent-NVRAM (systemd-boot) PASS recovery entry reached gate prompt wrong password rejected no shell correct password unlocked uid=0(root) shell clean poweroff; recovery serial password occurrences=0 independent serial grep PASSWORD0 wrong-token0 prompt2 failure1 unlocked1 uid01
Report test:326 B07 comment :376-419 recovery interaction rewritten rootfs-gate design no other files changed no git ops needed tuple not extended (inline asserts no installed-stage marker) ISO proven non-stale squashfs hash equality byte-identical gate/drop-in/installer diffs no rebuild attempted.
