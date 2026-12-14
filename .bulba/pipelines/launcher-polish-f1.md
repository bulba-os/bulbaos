# launcher-polish fix f1 (general) — implementer report

Agent: f1
Status: PASS
Evidence: TMPDIR=/var/tmp cargo test -p bulba-launcher test result ok22 passed0 failed0 ignored0 measured0 filtered (21 baseline+1 new) no warnings cargo fmt -p bulba-launcher -- --check no diff changed regions remaining diffs main.rs:504,2779,2905,2913,2984 pre-existing untouched df /var/tmp39G available TMPDIR /tmp82% full.
Report main.rs:1586 removed paths.reverse() load_recent_files RecentManager::items() already newest first three shown rows newest files Comment corrected main.rs:1592 Extracted pure pipeline recent_paths(uris,limit,exists) main.rs:1578 (filter→dedupe→cap order preserved) testable without GTK load_recent_files feeds manager URIs New test recent_files_keep_newest_first_order_and_cap (main.rs:2867) newest-first fixture4→output newest3 order second fixture duplicates+missing drop without reordering Scope only de/bulba-launcher/src/main.rs changed No git operations.
