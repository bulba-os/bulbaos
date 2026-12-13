# ab-os-status reverify v1 — claims against code tests tampering

No defects scoped angle.
- os.rs:563-567,524 find_binary("sbverify") gated host_root==/ non-host sets sbverify_note :442-449 note precedence sbverify_present render Host probe preserved.
- os.rs:488-489 enumeration_available=any fstype=="btrfs"||!subvolumes.is_empty() mounts readability alone no longer counts.
- os.rs:548-553,438-439 ESP tri-state parsed mounts 0 parsed/missing→None→unknown ≥1 parsed→mounted/not-mounted by /boot/efi.
- os.rs:480-487,319-321,498-515 cmdline subvol= removed observed present-evidence slot-A absent clause still printed root-slot: line Mounts/btrfs-list only.
- os.rs:490-497,405-422 cmdline LABEL= feeds labeled() slots only labels: display blkid/mount labels only (confirmed f5 smoke).
- os.rs:823-828 sole weakened-looking change garbage-expectation A/B absent→unknown justified garbage mounts/list parse no btrfs enumeration new rule other asserts retained 14 os tests=10 existing+4 new (live_squashfs… garbage_mounts_esp_unknown cmdline_label_b_present sbverify_not_probed…) existing status_assembly asserts intact.
- Scope vs HEAD os.rs (untracked fix) bulb.rs:29,584 (+help+dispatch) lib.rs:5 (+pub mod os) only i1 diffs unrelated de/docs mods untouched/out scope.

Agent: v1
Status: PASS
Evidence: cargo test --manifest-path rust/Cargo.toml 90 passed (81 lib incl14 os 6 bin 3 bulb-dev 0 doc) rustfmt --edition2021 --check os.rs exit0 CLI smokes exit0 recreated /tmp/opencode/v1-verify orig fixture --root /tmp/opencode/os-fixture → secure-boot: unknown (not probed for non-host --root) slots A present (@root) B absent host os status → secure-boot: unknown (sbverify present, no certificate configured) A present B absent unchanged f1-mismatch→B present (label BULBAOS-B) f2-live→A/B unknown esp not mounted root-slot still @root f4-garbage/f4b-empty→A/B unknown esp: unknown (no /proc/mounts) f5→A present (label BULBAOS-A) via cmdline only (labels: unavailable (not probed…)) B present (@root-next) f6→A absent B present (@root-next).
Issues: none
