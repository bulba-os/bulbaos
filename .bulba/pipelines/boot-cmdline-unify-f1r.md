# boot-cmdline-unify fix f1 (general) — implementer report

Record-only fix no code change Appended dated errata .bulba/pipelines/boot-cmdline-unify-i1.md wrote .bulba/pipelines/boot-cmdline-unify-f1.md.
Facts checked git show 5028aa6 --stat=11 files +169/-35 incl boot-cmdline.sh+44 build-uki.sh14 mkiso.sh14 mkiso-uefi.sh5 four boot scripts unchanged since 5028aa6 Re-extracting all sites against parent ed0da77 (sourcing current boot-cmdline.sh) uki-live16=16 uki-installed19=19 uki-recovery20=20 grub-live15=15 grub-safe10=10 grub-console10=10 uefi-live16=16 installed-common17=17 B-normalized19=19 9/9 identical Generated grub.cfg old quoted heredoc vs new expanded cmp identical1162 bytes.

Agent: f1
Status: PASS
Evidence: git show 5028aa6 --stat=>11 files+169/-35 git log/git diff 5028aa6..HEAD 4 boot scripts empty 9/9 re-extracted cmdline rows identical (B normalized) grub.cfg cmp identical1162 bytes.
Report Errata (1) uki-installed-b19→19 no HEAD^ literal relabel NEW site ab-slot-management concurrently committed 5028aa6 normalized comparison only (19 tokens=root=LABEL=BULBAOS-A+rootflags=subvol=@root-next+17-token installed common) (2) 5028aa6 mixed three workstreams shared dirty files cmdline centralization slot-B UKI build (ab-slot pipeline) bulba-hello line mkiso (hello-wiring pipeline) each verified own pipeline centralization itself0 token diff all7 pre-existing sites+byte-identical grub.cfg (v1 evidence f1 re-checked) (3) "9 sites"=9 variables 7 pre-existing cmdline sites+1 new B site+1 fragment BULBA_CMDLINE_UKI_INSTALLED_COMMON Files i1 errata appended f1 new Risk B UKI+bulba-hello hard requirement behavior changes owned their pipelines not this one.
