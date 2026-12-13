# bulb-db-window reverify v1 — claims against code tests tampering

All verified source nothing contradicted:
- install:88 journal branch remove_pending_state(root)? (syncs parent :137-139) before pkg::recover(root) :89.
- install:577-591 finish_transaction db::save577 sync_dir(state parent)586-590 remove_pending_state(...) ?591. Order holds.
- install:558-572 write-pending error checked removal564 std::mem::forget(tx)565 removal failure tx.rollback()569 only after successful removal.
- pkg:483 commit()->Result<()> clear_journal489 before active=false/backups.clear()494-499; clear failure mem::forget490 Err context backups stay disk. Callers propagate install:574-576 tx.commit().context(...)? pkg:582 tx.commit()?. Grep rust/src no other .commit() callers; build clean except pre-existing unused_mut pkg:252.
- install:86 pub fn reconcile_startup; bulb:489 before db::load490 catch-all _; tui:32 before load34 run tui:185 before load186 pick.
- install:118-123 panic-unwind residual comment write_pending_state; Cargo:42-46 [profile.release] panic="abort".
- Tamper audit git diff HEAD -U0 four files deletions only production (recover→reconcile swap old db::save/tx.commit lines old commit signature let _=clear_journal()). Zero deleted/changed lines test modules; no ignore/skip added. Counts vs HEAD install18→23 #[test] pkg9→11 (22→23 pre-f1 baseline uncommitted worktree; vs HEAD all five install additions pure). New assertions not weakened install:1510-1513 requires Err naming "journal" pending gone corrupt journal preserved; pkg:791-801 Err naming "journal" new file un-rolled-back journal present backup path==b"old".
- Scope worktree also scripts/build-uki/mkiso-uefi/mkiso modifications vs HEAD outside four-file partition not audited.

Agent: v1
Status: PASS
Evidence: cd rust && cargo test --release lib67 passed/0 failed/0 ignored bulb bin0 bulb-dev3 doc0 EXIT0 (70 total). cargo test --release install:: 23 passed. pkg:: 11 passed. cargo fmt -- --check 4 files FMT_EXIT0. git diff HEAD '*test*' empty (inline tests -U0 audit above).
Issues: none
