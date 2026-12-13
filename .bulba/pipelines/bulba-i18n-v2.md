# bulba-i18n v2 — behaviour under missing catalog fallback chain corrupt locale

No behaviour failures angle. detect_from (lib.rs:106) iterates LC_ALL>LC_MESSAGES>LANG normalize_locale (:32) rejects empty/C/POSIX unusable values fall through next env then locale.conf then en. Probe confirmed reversed-slice precedence LC_ALL=C+LANG=es_ES→es-ES LC_ALL=C.UTF-8+LC_MESSAGES=fr_FR→fr-FR LC_ALL=POSIX/LANG=""→conf de-DE conf wins default en nothing→en.
Fallback merge fallback_chain (:78) Catalog::load least-specific-first merge (:334) verified per-key ru-RU overrides ru overrides en parent-only+en-only keys fill missing de file chain+entirely missing app empty/partial no panic. Missing key renders key itself t/plural (:378,:390) documented.
Plural boundaries (:180) ru1one2few5many11many21one25many (also Catalog::plural forms) ar0zero1one2two3few11many100other en1one0/2other.
Persist (:156) probe created nested parent dirs wrote LANG=ru_RU.UTF-8\n overwrote twice (de then unparseable C→en.UTF-8) directory listing exactly locale.conf no .tmp leftover.
Corrupt catalogs (:268,:293) lines without = empty/bad-character keys unquoted+single-quoted values unclosed quote trailing escape bad \uZZZZ surrogate \uD800 short \u12 control-character garbage skipped no panic valid keys survived duplicate key last-wins corrupt file Catalog::load still served good keys.
Validate (:427) clean en/ru/de passes combined faults flagged missing key vs en (:459) placeholder mismatch vs en incl plural-variant fallback (:478) unexpected extra key (:452) plural incompleteness ru files_many (:466) Caveat documented not defect files_other alias satisfies required ru suffix many error only when many+alias both absent probe asserted both branches.
Method read-only repo probes standalone copy /tmp/bulba-i18n-v2probe-a (crate sources copied Cargo.toml rewritten literal version/edition workspace inheritance doesn't resolve outside workspace) added tests/probe_v2.rs copy only.

Agent: v2
Status: PASS
Evidence: cargo test --manifest-path de/Cargo.toml -p bulba-i18n 15 passed exit0 cargo test --manifest-path /tmp/bulba-i18n-v2probe-a/Cargo.toml --test probe_v2 7 passed (detect_precedence_matrix fallback_merge_child_overrides_per_key_missing_file_empty missing_key_renders_key_itself plural_boundaries_ru_ar_en persist_atomic_parent_created_overwrite_no_tmp corrupt_catalog_lines_skipped_not_panic validate_catches_missing_placeholder_plural_extra) Full copy suite (lib15+probe7) 22 passed No repo files edited verifier (git status only implementer pre-existing de/bulba-i18n/ addition de/Cargo.toml/Cargo.lock changes).
Issues: none
