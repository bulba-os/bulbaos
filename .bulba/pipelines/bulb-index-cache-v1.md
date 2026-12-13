# bulb-index-cache v1 (retry) — claims against code tests tampering

All checks done exact commit state rebuilt tested /tmp.
1 repo.rs:455-462 cached_index owns static CACHE: OnceLock<Mutex<IndexCache>> (static:456 fn:455) recovers poisoning into_inner() matches.
2 :464-480 all() consumes cached RepoIndex re-stamps entry.repo+entry.trust current Repo every entry every call (:474-475) Trust not key trust change reuses parse restamps matches.
3 :408-430 key=root insecure repo name url arch key_fingerprint stamps local_index_stamps (:393-406) stamps index.json+index.json.sig ino/len/mtime (secs+nanos) http(s) None remote URL-keyed ceiling documented:365-369 (ponytail: metadata fingerprint upgrade content hash) matches.
4 Public API unchanged commit diff repo.rs adds/removes no pub line IndexCache (:437) key/stamp types private load_index (:331) signature matches.
5 Tests no tampering repo.rs22 #[test] 47ee32b vs20 parent exactly+2 both repo.rs:699-757 6 deleted diff lines all production code (2 imports4 all()) no test edited renamed deleted ignored (0 #[ignore] repo.rs commit) both new tests real values (cache.loads1/2/3 restamped trust+repo name) pass.
6 Exact-commit suite exporting47ee32b rust/ /tmp running suite115 lib+6 bin+3 dev+0 doc=124 passed0 failed0 ignored matching expected124.
7 Count drift place shared tree currently135 passed+1 ignored (lib126/1 bin6 dev3) because12 tests other in-flight uncommitted work on top (os.rs+7 search.rs+5 ignored search.rs:604 manual timing) not repo.rs change git diff47ee32b HEAD -- rust/src/repo.rs empty working-tree repo.rs clean.
8 db.rs 0 changed lines47ee32b and0 working tree search.rs model.rs not commit Note47ee32b also carries AB-slot pipeline (os.rs bulb.rs help text) commit-level lib test delta+12 repo.rs-scoped delta exactly+2.
9 200x bench not reproducible temporary #[ignore] bench removed none remains Arithmetic52.748/0.263=200.6 consistent reported200.3 within 3-decimal rounding ~200x plausible cached path still clones 20k-entry index Judged honest unverifiable tree.
10 rustfmt --check --edition2021 rust/src/repo.rs exits0.
Agent: v1
Status: PASS
Evidence: cargo test --release /home/sehaxe/bulbaos/rust135 passed0 failed1 ignored (lib126/0/1 bin6 dev3) exact commit47ee32b exported /tmp run CARGO_TARGET_DIR=/tmp/bulba-verify-target cargo test --release --offline124 passed0 failed0 ignored (lib115 bin6 dev3 doc0) cargo test --release --lib index_cache1 passed --lib cached_index1 passed rustfmt --check exit0 git diff --numstat -- rust/src/db.rs empty git diff --stat47ee32b HEAD -- rust/src/repo.rs empty.
Issues: none
