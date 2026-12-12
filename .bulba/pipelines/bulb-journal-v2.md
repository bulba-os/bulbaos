# bulb-journal-durability v2 — behaviour under power cut crash recovery divergence

Findings:
- pkg.rs:439-467 rollback vs :532-558 recover phase order mirrors (created rev, backups rev, created_dirs rev, saved_dir_modes, journal removal). Within-list: rollback HashMap :463, recover journal order persist sorts path :305-310. Placement after created_dirs removal matches.
- :552-557 recover skips NotFound propagates other set_permissions before journal removal :559-563 preserving journal retry. Rollback :463-467 captures every error incl NotFound continues returns :474-480. Recover matches i1 claim; divergence real but disclosed code paths.
- :319-326 persist tmp sync_all rename sync_dir(parent) (util:86-97). :528-529 bails corrupt before mutations/deletion.
- :511-512 saved_dir_modes #[serde(default)] (all J fields default :505-510) old journals deserialize. Covered old_journal_without_dir_modes_is_recovered.
- :490 commit let _ = clear_journal() returns () unlike rollback captures (:474-476). i1 reported discards/commits swallows. Residual: unsynced/failed removal leaves journal later recover treats interrupted txn.
- :380 (+initial :262) persist per-prepare_inner after mutations. Payload fsync + single-journal pre-plan remain undone as stated. util:80-81 atomic_write_mode file sync still no parent-dir sync after persist.
- install.rs:440 db save before tx.commit :446 (same :530/536); install.rs diff empty. E04 untouched stated.
- Residual :559-560 recover ignores journal/tmp removal let _, propagates sync_dir :562. Failed removal journal stays idempotent re-recovery; backups guarded saved.exists() :539.

Agent: v2
Status: PASS
Evidence: df 21G avail (>15) targeted rerun cargo test --release -- corrupt_journal_bails_and_is_preserved interrupted_transaction_restores_dir_mode_on_recover old_journal_without_dir_modes_is_recovered interrupted_transaction_is_recovered failed_extraction_restores_overwritten_file transaction_rollback_restores_existing_directory_mode rust/ lib 6 passed/0 failed/0 ignored 54 filtered bulb/bulb-dev/doc 0. git diff HEAD --stat pkg.rs util.rs 120+/8-; install.rs no diff.
Issues: none
