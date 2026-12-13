# boot-cmdline-unify v2 (retry) — behaviour under unquoted heredoc caller set -eu

1 No breaking behaviour found unquoted GRUB heredoc expands exactly old quoted literal byte-identical diff no $ backtick backslash remains generated grub.cfg Current token values clean future-only risk.
2 mkiso.sh:112-113 future-risk guard comment not check comment only shell heredoc layer literal $ survived grub.cfg still expanded by GRUB boot future tokens should avoid $ entirely.
3 build-uki.sh:169 B-slot UKI new site not centralised existing literal (installer/bulba-install.sh:210 already expected bulbaos-installed-b.efi) composition installed common tokens @root-next consistent uki-installed-b19→19 diff0 table entry cannot be before/after pre-existing site.
4 resume=LABEL=BULBAOS-SWAP all four UKI sites recovery included exactly old recovery literal Pre-existing behaviour (hibernation image resumed before rescue.target) not introduced commit.
5 GRUB live entry intentionally repeats fbcon=logo-pos:center fbcon=nodefer matches old literal byte for byte.

Agent: v2
Status: PASS
Evidence: 11 checks ALL PASS env -i /usr/bin/sh -eu bash --posix -eu (/tmp/opencode/v2-check.sh) 22/22 vars defined non-empty set -u 8/8 site paths resolved set -eu re-source idempotent22/22 values 0 functions defined 0 of22 values contain $ backtick backslash GRUB heredoc expanded output byte-identical old quoted literal (diff empty0 meta chars left) resume= exactly once4/4 UKI sites0 GRUB/UEFI (old literals build-uki3 lines mkiso0 mkiso-uefi0) console=tty0 console=ttyS0,115200 8/8 sites (7/7 original cmdline lines carried it) recovery tail=installed tail+systemd.unit=rescue.target only B tail=installed common @root-next IFS=: set -f pre-set variable do not break values sh -n+bash -n8/8 OK shellcheck -s sh rc0 all4 files Real caller paths build-uki.sh --check rc0 mkiso.sh mkiso-uefi.sh source file then fail closed missing-input guards (rc1 no writes) Full ISO build skipped (optional read-only role tree19 unrelated modified files build not isolate5028aa6 37G free92% /home needs sudo chown) Host sh bash5.3 (no dash installed) POSIX-shell evidence bash-as-sh+bash --posix only.
Issues: none
