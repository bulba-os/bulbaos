# recovery-uki v1 (pre-fix, superseded by fix stage) — claims against code tests tampering

No defects scoped diff. build-uki:70,112-113 recovery cmdline root=LABEL=BULBAOS-A + systemd.unit=rescue.target reuses build_one (embeds $INITRD signs verifies both copies); mkiso:67 mkiso-uefi:69-78,88 stage/verify/mcopy only .efi no sidecar. NOTE between snapshots parallel process overwrote images/bulbaos-recovery.efi unsigned 50641920B copy (sbverify exit1); final single-sequence rerun restored signed copy verified tree interference not diff. NOTE manager: verdict applies pre-fix diff; fix stage (guard/quarantine/verify-before-move) resets verify — re-verify after f1 required.

Agent: v1
Status: PASS (pre-fix)
Evidence: bash -n+sh -n 3 scripts 6/6 OK; build-uki exit0 (final rerun reproduced twice); sbverify --cert keys/db.crt exit0 recovery images+target live bulba.efi installed (6/6 one sequence 4/4 final) sbverify --list grep -c '^signature '==1 each sizes50649280; ukify inspect exit0 .cmdline385B LABEL=BULBAOS-A systemd.unit=rescue.target .initrd28107639B sha a93d2a53... == target/boot/initramfs-linux.img objcopy dump+cmp identical; find recovery*initrd* count0 grep3 scripts no sidecar staging; live/installed cmdlines unchanged verify no regression; scoped diff stat 3 files +30/-1 (build-uki+11 mkiso-uefi+15 mkiso+4/-1) scoped test diff0 no weakened/skipped/xfailed; skipped ISO/QEMU out scope disk72G before 71G after parallel; syntax6/6 sbverify6/6 failures0 final sequence skipped tests0.
Issues: none (pre-fix; v2 ISSUES fix stage governs)
