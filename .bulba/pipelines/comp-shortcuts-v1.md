# comp-shortcuts reverify v1 (post-fix) — claims

No blocking defects de/bulba-comp/src/input_handler.rs.
- docs/KEYBINDINGS.md:38+:127 now contradict code ("Alt+Tab is not bound" "no binding in the compositor") i1 disclosed doc updates outside one-file partition manager should regenerate sections → queued keybindings-refresh.
- Evidence mismatch i1 +126/-2 reviewed commit actually +124/-0 input_handler.rs (git show --stat eaa6a3e) Substance (bindings tests line cites152/1494/1530/1533/1534) matches.
- Verified cycle_focus empty/single/stale/wrap logic tests Alt+Tab forward Shift+ISO_Left_Tab reverse (modifiers.shift decides direction) Super+S→bulba-settings Super+C→bulba-center elements() "z-order back to front" smithay0.7.0 .rev() topmost-first comment accurate diff purely additive no existing binding/test changed 4 base tests still present8 now none ignored.

Agent: v1
Status: PASS
Evidence: TMPDIR=/var/tmp cargo test -p bulba-comp71 passed0 failed0 ignored3 binaries (doc-tests0) First run without TMPDIR still71 passed doc-test step aborted ENOSPC (environment /tmp tmpfs100% full) rerun completed cleanly cargo test -p bulba-comp --lib input_handler::tests8 passed63 filtered cargo fmt -p bulba-comp -- --check exit0 Test markers4 eaa6a3e^→8 now (0 ignored).
Issues: none blocking (two non-blocking notes stale KEYBINDINGS doc diff-stat claim)
