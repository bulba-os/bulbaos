# launcher-smart fix f1 (general) — implementer report

Changed only de/bulma-launcher/src/main.rs (correction de/bulba-launcher) UsageStore::save now writes per-process unique tmp path (.tmp.<pid>.<counter> O_EXCL best effort truncating fallback) removes tmp write/rename failure logs rename errors Top-20 trim untouched unreachable "No applications found" branch gone "No results" stays bare > query one empty-items case.
Commands counts cargo test -p bulba-launcher de/14 passed0 failed (13 baseline+1 new concurrency test) Probe crate /tmp/opencode/launcher-probe rebuilt fixed main.rs cargo test -- --nocapture de/target24 passed0 failed cargo fmt --check clean cargo build no warnings.
Stress4 writers×1500 saves Before (v2 report) reads3435 corrupted_reads278 explained_as_splice168 save_errors3125 After reads24404 corrupted_reads0 explained_as_splice0 unexplained0 save_errors0 New unit test two writers25 saves each pre-plants foreign tmp prove neither reused nor deleted asserts final file equals one writer's complete serialization no tmp leftovers.
Agent: f1
Status: PASS
Evidence: cargo test -p bulba-launcher14 passed0 failed0 ignored probe24 passed0 failed stress after corrupted_reads0 save_errors0 vs before278/3125 cargo fmt --check clean build no warnings.
Report UsageStore::save unique tmp per save O_EXCL best effort rename atomic tmp cleanup error rename error logged top-20 trim kept Nit removed unreachable "No applications found" placeholder kept reachable "No results" added assertions empty entries bare > Risk hard crash can still leave crashed process's own tmp file later saves never reuse not auto-reaped.
