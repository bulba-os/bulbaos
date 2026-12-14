# comp-shortcuts final reverify v1 (post-fix) — claims

1 input_handler.rs:1740-1777 two pre-existing tests deleted not kept alongside new cycle_focus_wraps_both_directions cycle_focus_handles_empty_single_and_stale_entries (bd91265^) replaced cycle_session_walks_the_frozen_order cycle_session_skips_closed_windows_and_small_orders cargo test -p bulba-comp --lib input_handler runs8 not expected10 (8+2) module8 before8 after old stale/absent-current assertions no successor seed current.unwrap_or(0) (input_handler.rs:1529) untested no focused window first press now targets second window instead topmost (old cycle_focus(order,None,false) returned topmost).
2 No other test tampering remaining six byte-identical bd91265^ none ignored.
3 Claims otherwise check out FOCUS_CYCLE thread-local snapshot+cursor (:1503-1512) first-press snapshot space.elements().rev() cursor=focused index (:161-169,:1527-1530) frozen-order skip PartialEq live (:1547-1569) Alt-release clear (:230-233 smithay0.7.0 keyboard/mod.rs:991-1000 updates mods before filter) backward (index+len−1)%len (:1560) Test expectations real match report forward BCABC backward CBA closed b C→A→C Both deviations (4th live param thread_local not AnvilState field) documented f1 report Claimed+114/-39 verified cargo fmt --check exit0.
Agent: v1
Status: ISSUES
Evidence: cargo test -p bulba-comp --lib input_handler8 passed0 failed0 ignored63 filtered exit0 -- --list 8 input_handler::tests::* names incl2 new cycle_session git show bd91265 --numstat114 added/39 deleted cargo fmt --check exit0 test markers #[test]8 bd91265^ and8 now.
Issues: 1 Two pre-existing tests deleted and replaced1:1 so expected10 (8+2) actually8 stale/None-current seed path (advance_focus_cycle:1529) now untested while behavior changed.
