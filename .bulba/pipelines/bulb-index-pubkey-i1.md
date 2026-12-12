# bulb-index-pubkey i1 — implementer report

E06 done. load_index now fails closed on a keyless repo unless --insecure.

Files changed:
- rust/src/repo.rs: load_index(repo, insecure) bails "repo {} has no trusted key (use --insecure)" before fetching, identical to load_recipe_catalog (repo.rs:290-292). all(root, insecure) passes through, mirroring recipes(root, insecure). Tests: 4 existing all() calls updated to false; bad_index_signature_rejects_repo now also asserts bad signature refused under insecure=true when key configured; new keyless_index_refused_by_default_allowed_under_insecure and key_fingerprint_mismatch_is_refused.
- rust/src/bin/bulb.rs (3 sites: install_command:356, upgrade:471, catch-all:493): pass existing --insecure value (parsed bulb.rs:420-423) into repo::all instead of dropping it.
- rust/src/tui.rs (2 sites: run:32, pick:186): same plumbing. Touched because both functions already receive insecure and would not compile or silently drop it; same class as bulb.rs.
- rust/src/install.rs: no edit. Never calls all/load_index, already passes insecure to repo::download.

Preserved by name: verify_signature unchanged (key present always verifies, insecure only bypasses missing key); fingerprint bail repo.rs:159-163 unchanged; zero enabled repos never reach load_index (disabled_repos_are_not_synced passes, shipped empty repos.conf unaffected); install.rs tests pubkey:None constructors (resolution_excludes_incompatible_architecture, local_import_rejects_incompatible_architecture) never load index still pass; cache_hit_does_not_bypass_repository_key_policy and package_download_uses_only_its_provenance_repository unchanged. test/e2e.sh uses keyed repos only (read, not run; required gate was cargo test).

Risks: any enabled keyless package repo now fails every repo::all path unless --insecure, incl catch-all commands (list/verify/remove/search) and local-only CLI install (install_command loads all() before install_files). Lazy index load (r10 T1) deliberately not done. pkg.rs unused_mut warning from concurrent implementer appeared; not touched per partition.

Agent: i1
Status: PASS
Evidence: df -h /home 21G avail (>15G guard). Red first: cargo test --release keyless_index_refused_by_default_allowed_under_insecure → E0061, 8 compile errors against old all(root). Green: cargo test --release repo:: → 16 passed, 0 failed, 0 ignored. Full: cd rust && cargo test --release → lib 60 passed/0 failed/0 ignored, bulb-dev 3 passed, doc-tests 0, EXIT=0 (63 total, baseline 58+3, +2 new). git diff --check clean touched files.
Report: repo.rs guard+tests, bulb.rs 3 plumbing sites, tui.rs 2 plumbing sites, install.rs untouched; signed-accepted and corrupted-signature-refused covered by updated bad_index_signature_rejects_repo plus existing signed tests; keyless refused default allowed insecure new test; fingerprint mismatch bail preserved now tested. Skipped: lazy load, e2e run.
