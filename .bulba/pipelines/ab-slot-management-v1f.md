# ab-slot-management final reverify v1 (post-f2) — claims

No blocking findings Each f2 claim held code fresh runs:
- Plan/apply share one decision rollback_view (os.rs:1393) reconcile_rotation (os.rs:2073) both call reconcile_decision (os.rs:2053) view mirrors renames apply performs.
- Restoring window both stale-next cases promote cases rollback_plan_from_restoring_predicts_the_restore_retry (os.rs:4020) pass recover_ab_state (os.rs:1652-1666) backs prediction.
- Update order lock(2272)→reconcile(2273)→prune(2280)→replan(2284)→refuse(2286) confirmed code read space_blocked_only gates only free-space: reasons (os.rs:1132 reason prefix1039/1043/1084).
- Rollback prunes after parking (os.rs:2637) just-parked marker newest family KEEP_SNAPSHOTS=2 (os.rs:1150) covered rollback_prune_keeps_the_just_parked_marker.
- Confirm from A AbTop::open+lock before pending check ESP writes _top held lock file not unlinked under lock (os.rs:2401-2433) --plan stays unlocked.
- Count nits journal test7 Broken/4 valid (os.rs:3874-3934) real image23,879 entries 3,204,108,757B apparent 3,269,898,240B 4KiB-rounded (parser os.rs:821-833) image1,705,992,192B disk.
- No tampering43→46 #[test] no test line removed diff three new tests real assertions.

Agent: v1
Status: PASS
Evidence: cargo test --all-targets rust/140 passed/0 failed/1 ignored (131 lib+6+3) exit0 cargo test --lib -- <3 new tests>3 passed cargo test --lib -- free_space_uses_unpacked_size... corrupt_journal_inputs... slot_lock_is_exclusive...3 passed cargo fmt --check exit1 pre-existing recipe.rs diffs only os.rs0 diffs (recipe.rs untouched a00653c) cargo clippy --all-targets exit0 warnings only os.rs:38-40 os.rs:805 pkg.rs:252 recipe.rs:556 bulb.rs:342-345 none new git show a00653c -- rust/src/os.rs test hunks pure additions grep -c #[test]43→46 unsquashfs -ll build/iso/bulba/rootfs.squashfs23,879 entries apparent3,204,108,757B rounded3,269,898,240B ls -l image1,705,992,192B clippy/flock/broken-journal paths unchanged diff.
Issues: none
