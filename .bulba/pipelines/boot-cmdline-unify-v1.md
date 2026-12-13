# boot-cmdline-unify v1 (retry) — claims against code tests tampering

- scripts/build-uki.sh:115,169 (with scripts/boot-cmdline.sh:33) adds new cmdline_installed_b site build_one bulbaos-installed-b.efi New behavior not literal→variable swap i1 row uki-installed-b19→19 diff0 not reproducible baseline ed0da77:scripts/build-uki.sh no slot-B literal What verified weaker new value19 tokens equals installed rootflags=subvol=@root→@root-next (normalized diff0).
- scripts/mkiso.sh:41,44 adds bulba-hello installed DE binaries hard-exits missing Also behavior change same commit binary exists de/target/usr/bin today not build breaker new hard requirement outside cmdline centralization.
- scripts/boot-cmdline.sh:30 BULBA_CMDLINE_UKI_INSTALLED_COMMON fragment not call site "9 sites" count9 variables=7 pre-existing cmdline sites+1 new site+1 fragment.

Agent: v1
Status: ISSUES
Evidence: pinned5028aa6 vs parent ed0da77 (repo HEAD advanced728c9c9 mid-run HEAD^ no longer baseline) Syntax bash -n4/4 OK sh -n4/4 OK shellcheck -s sh4 files rc0 sourcing set -eu sh OK Token table uki-live16→16 uki-installed19→19 uki-recovery20→20 grub-live15→15 grub-safe10→10 grub-console10→10 uefi-live16→16 diff0 installed-common derived old installed minus2 root tokens17→17 diff0 installed-b no old literal normalized19→19 diff0 grub.cfg old quoted heredoc vs new unquoted expanded byte-identical1162 bytes Splash0 tokens8/8 assembled cmdlines plymouth.enable=0 exactly1 per site fbcon grub-live4 old/4 new (duplication preserved) Global token sets only new token rootflags=subvol=@root-next 0 old tokens lost Full ISO build not attempted (skipped).
Issues: 1 Commit contains non-centralization behavior changes (new slot-B UKI build new bulba-hello requirement) so "diff scripts shows only literals→vars" fails. 2 Reported uki-installed-b19→19 comparison unsupported no HEAD^ literal exists site.
