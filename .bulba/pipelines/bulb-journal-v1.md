# bulb-journal-durability v1 — claims against code tests tampering

No findings. Claims hold:
- util.rs:86-97 sync_dir opens dir sync_alls (empty path "."). pkg.rs:319-326 persist() = File::create+write_all+sync_all+rename+sync_dir(parent). No fs::write remains.
- pkg.rs:305-310 saved_dir_modes from HashMap sort()ed (unique keys effectively rel path). :511-512 recover field #[serde(default)] old journals parse. :552-558 restores modes after created_dirs removal, NotFound skipped, other errors propagate.
- Corrupt bail not discard: :528-529 with_context("parse transaction journal ...")? replacing HEAD unwrap_or_default() (HEAD pkg.rs:500). ? returns before deletion, corrupt journal preserved; new test :841 would fail HEAD (unwrap_err on Ok).
- Deletions only after recovery: journal/tmp removal+parent sync :559-563 after created/backups/created_dirs/saved_dir_modes loops (532-558), saved-mode error :556 returns before.
- No test weakened: pkg #[test] 6 (HEAD) → 9 (work), asserts 24→31, 0 deleted assert/#[test], git diff '*test*' empty. 3 new tests additions only: corrupt-bail :841, dir-mode restore :858 (fails HEAD no restore), old-journal compat :879.

Agent: v1
Status: PASS
Evidence: df 21G avail (>15G); cargo test --release -- corrupt_journal_bails_and_is_preserved interrupted_transaction_restores_dir_mode_on_recover old_journal_without_dir_modes_is_recovered interrupted_transaction_is_recovered failed_extraction_restores_overwritten_file → 5 passed/0 failed/0 ignored (55 filtered lib); rustfmt --edition 2021 --check pkg.rs util.rs FMT_OK; git diff HEAD --stat pkg.rs 106+/8- util.rs 14+/0-, tests 6→9 0 deleted.
Issues: none
