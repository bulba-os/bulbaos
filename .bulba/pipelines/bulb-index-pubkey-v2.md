# bulb-index-pubkey v2 — behaviour under unsigned index key mismatch bypass

Findings:
1. No old-signature/insecure-dropping caller. Production repo::all: bulb.rs:356 install, :471 upgrade, :493 catch-all, tui.rs:32 run, :186 pick; each passes caller insecure. Sole load_index caller repo.rs:316 inside all(root,insecure). TUI receives parsed global bulb.rs:450,:604,:637; parsing :420-423 precedes dispatch. install.rs never calls all/load_index forwards self.insecure repo::download install.rs:172,470.
2. --insecure bypasses only missing-key. Guard repo.rs:275-277 before fetch; verify_signature (:242-250) no insecure param, Ok only pubkey none, otherwise fetch .sig+verify propagate mismatch. Fingerprint :159-163 in repo_from_config via repos() (:176-187) before load_index no insecure param, insecure=true cannot bypass; mismatch test repo.rs:634-643 covers refusal not explicit insecure=true route (structural impossibility, residual test gap only). Bad-sig-under-insecure asserted :611-613.
3. Keyless breakage list/verify/remove/search/owns/files + local-only install collateral not overreach. E06 wording (TASKS:93, r4:35) requires load_index pubkey unless --insecure, no index-free exemption. Eager repo::all before catch-all (bulb.rs:493, state-only list :546-550) and local install (:356 vs install_files :371) predate change; lazy loading E18/r10 separate. Fail-closed intent, --insecure escape, repo management (bulb.rs:464) doesn't load indexes so keyless repo listable/removable. Zero/disabled never load_index (repo.rs:311 test :584-592).

Agent: v2
Status: PASS
Evidence: df 21G (>18G); whole-repo grep repo::all(/load_index( =5 production all sites, 0 single-arg, 1 load_index caller passing insecure; cargo test --release repo:: rust/ 16 passed/0 failed/0 ignored EXIT=0 (1 pre-existing pkg unused_mut); git diff --check touched EXIT=0.
Issues: none
