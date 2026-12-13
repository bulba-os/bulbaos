# launcher-smart reverify v2 (post-fix) — behaviour

No blocking findings two notes.
1 O_EXCL does not retry counter main:366-370 create_new failure falls back truncating File::create Probe planted exact next tmp name save truncated renamed away no error no alternate name used Benign crashed process's leftover documented best effort only matters two pid namespaces share one config dir.
2 Duplicate log rename failure main:378 logs only caller logs returned error again main:1354.
3 Crash leftover confirmed documented main:363-370,388-394 foreign-pid tmp survived50 later saves unchanged neither reused nor reaped.
4 Bare > and empty entries build_items(">",...)=empty main:942-945 UI non-selectable "No results" placeholder only when empty (main:1552-1554,1399-1408) build_items("",[],...)=Clear search (main:1001-1010) asserted tests main:1977-1982.
5 Shared /tmp/opencode/launcher-probe rewritten another process mid-check (mtime21:52 save differed repo) not trusted extracted exact repo code /tmp/opencode/usage-stress instead.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-launcher (workdir de)14 passed0 failed0 ignored (14 #[test] file) cargo fmt --check exit0 cargo build no warnings Own probe built main.rs lines25,276-394,411-416 empty parse/serialize/load ok pre-planted foreign tmp unchanged collision tmp consumed truncating fallback rename failure Err(IsADirectory) tmp_siblings0 one log line crash leftover untouched50 saves 4 writers×1500 saves reads6179 corrupted_reads0 save_errors0 final_is_complete_writer_output=true.
Issues: none (nit duplicate rename-failure log main:378+main:1354)
