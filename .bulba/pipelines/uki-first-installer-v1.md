# uki-first-installer v1 — claims against code tests tampering

1. test/uefi-install.py:181 stale gate: grep 'root=PARTUUID=' /proc/cmdline + needed cmdline=0 :193 assert old installer cmdline. New installed UKI root=LABEL=BULBAOS-A (build-uki:64 ukify inspect358B). Both QEMU runs fail deterministically this check alone/in part (systemd cmdline=1 refind cmdline=1). Committed gate cannot PASS UKI cmdline until test updated root=LABEL=BULBAOS-A. Tampering git diff HEAD '*test*' empty only 4 scoped modified nothing weakened/deleted/skipped/xfailed stale not tampered.
2. test:186-188 timing flake systemd wl=0 comp=1 after sleep10 while session0 failed0 seatd0 shell0 zen0. Refind same ISO wl1 comp0 emulation timing not diff-caused.
3. Disclosed non-blocking sign-secureboot:124,126,409,411 sweep only bulba.efi not bulbaos-installed.efi harmless build-uki:84-94 signs+double-verifies both confirmed fresh mkiso output.
Claims rerun code: bulba-install:119-140 fail-closed prereq before wipefs:158; systemd entry linux /EFI/Linux/bulbaos.efi :257 refind loader /EFI/Linux/bulbaos.efi :268 fallback273 no initrd/options; mkfs.btrfs -f -L BULBAOS-A :180; mkiso-uefi:57 ${BR_OUT:-...}.

Agent: v1
Status: ISSUES
Evidence: bash -n all4 OK. build-uki rerun exit0 8.2s sbverify OK both bulba.efi+bulbaos-installed.efi ukify live281B root=LABEL=BULBAOS-ROOT...resume=LABEL=BULBAOS-SWAP unchanged installed358B root=LABEL=BULBAOS-A rootflags=subvol=@root...resume=LABEL=BULBAOS-SWAP. Fixture run.sh 24pass0fail0skip. Fresh ISO Makefile:36 recipe mkiso.sh exit0 4m15s build/bulbaos.iso1.7G staged bulbaos-installed.efi sbverify OK. QEMU systemd-boot exit1 FAIL cmdline/wl/comp login reached entry/failed/session/seatd/nm/shell/zen0. QEMU refind exit1 FAIL cmdline only login reached bulba-uefi login: bulba wl1 comp0 shell0 zen0. Disk67G after tracked only 4 scoped modified.
Issues: 1. test:181 move root=PARTUUID=→root=LABEL=BULBAOS-A (outside 4-file partition not edited) or full gate stays red both loaders despite login/root= proven. 2. systemd wl/comp 10s-sleep timing flake evidenced refind passing same ISO.
