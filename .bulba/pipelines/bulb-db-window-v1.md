# bulb-db-window v1 — claims against code tests tampering

All i1 claims verified code nothing contradicted:
- install.rs:107-116,547,555 write_pending_state atomic_write (:110) + parent sync_dir (:113-115) called :547 strictly before tx.commit() :555. Holds.
- :555-564 db::save only after commit (:556); save failure bails :557-560 keeping pending leaving self.state untouched; pending removal (:562-563 remove_pending_state :119-129 remove+sync_dir) only after successful save. Holds.
- :175,178 reconcile_startup(root)? before db::load(root)? new_with_policy. Journal :82-88 pkg::recover discard pending (old wins). No-journal+pending :94-102 read→parse→db::save→state-dir sync→remove pending (new wins). Corrupt pending parse ? :96-97 bails before save/remove preserved — reading verified no dedicated corrupt test exists. Holds.
- :447,569,608 ensure_no_journal guards commit adopt remove. Holds.
- :529-535,649-655,547-553 failed install/remove roll back tx never reach db::save; write_pending failure rolls back before save. Existing failed_remove_restores_files_and_state multi_package_failure_rolls_back_files_and_state local_batch_failure_rolls_back_all_packages pass. Holds.
- :568-605 adopt unchanged apart guard :569 (diff only line added); save db.rs:18-21 → util.rs:70-83 temp+sync_all+rename adopt mutates no files before saving old-or-new-complete rationale holds.
- :608,646 remove() same guard + shared finish_transaction install. Holds. Extract/BLAKE3 untouched diff (hunks helpers constructor commit/adopt/remove guards finish_transaction tests).
- Tamper audit git diff HEAD install.rs test region zero deleted lines; HEAD grep -c #[test]=18 → worktree22 exactly four additions (committed_pending_state_is_promoted_before_db_load journal_at_start_rolls_back_and_discards_pending_state db_save_failure_after_commit_keeps_pending_until_next_startup remove_db_save_failure_after_commit_keeps_pending_until_next_startup). No other test files diff. No weakened/skipped/removed assertions.
- Disclosed residuals accurate pkg.rs:483 pub fn commit(mut self) returns (); bin/bulb.rs:494 tui.rs:33,184 db::load direct bypass reconcile — both outside install.rs-only diff flagged i1. Note Err-path pending removal (:533,:653) no-op supported flow (pending consumed construction :175 only written post-closure finish_transaction); same-process reuse after db-save-failure unsupported by design (:558 directs reconcile next startup).

Agent: v1
Status: PASS
Evidence: cargo test --release install:: rust/ 22 passed/0 failed/0 ignored EXIT=0; cargo test --release lib64 + bulb-dev3 =67 0 failed 0 ignored EXIT=0. git show HEAD:install.rs grep -c #[test] 18 vs worktree22; test-region deletions git diff HEAD install.rs none.
Issues: none
