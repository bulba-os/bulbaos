# bulb-index-pubkey v1 — claims against code tests tampering

Findings: none. repo.rs:274-278 load_index bails "no trusted key" before read_url_limited, byte-identical to load_recipe_catalog :292-296; repo.rs:308,316 all(root,insecure) passes through; verify_signature (:242-250) no diff hunk, called unconditionally (:279) so bad sig refused even insecure=true when key configured (:611-613); fingerprint bail :159-163 unchanged (diff adds only new test assert :642 via shared repo_from_config used save_configs:190-193/repos:185); test diff repo.rs only updates 4 test fns (5 call sites) to all(...,false), preserves all prior assertions (signature mismatch x2, signed-accepted, entries.len()==1, provenance), adds insecure-bad-sig assert + 2 new tests (keyless_index_refused_by_default_allowed_under_insecure:617, key_fingerprint_mismatch_is_refused:634) using unwrap_err/contains — no weakened/deleted/skipped; every repo::all site passes existing insecure (bulb.rs:356,471,493 parsed :406,420-421; tui.rs:32,186); install.rs absent diff scoped set; zero-repo path :308-324 unaffected.

Agent: v1
Status: PASS
Evidence: df 21G avail (>15G); git diff HEAD rust/src/repo.rs rust/src/bin/bulb.rs rust/src/tui.rs rust/src/install.rs (install.rs 0 lines, diff --check clean); grep repo::all rust/ =5 sites all insecure no other load_index callers; cd rust && cargo test --release repo:: EXIT=0 lib 16 passed/0 failed/0 ignored (44 filtered), bin 0, bulb-dev 0 (3 filtered); pre-existing pkg.rs:252 unused_mut warning outside scoped diff.
Issues: none
