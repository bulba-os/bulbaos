# comp-ipc-displays final reverify v2 (post-f3) — behaviour

1 In-flight not failure ipc.rs:8-10 (also:393,:465,:1010-1012) now says third leg auto at EDID-preferred size max refresh progressive-first mode-selected source auto At committed HEAD76cf0bb false de/bulba-comp/src/udev.rs:262-304 still returns (preferred_id.min(len-1),"preferred") never selects refresh state.rs:225,1405 still says preferred Described behaviour exists only uncommitted T0 working tree (udev.rs:264-359 pick_auto_id source auto 5 initial_pick_* tests vs3 HEAD) If T0 lands state.rs needs same wording fix if T0 dropped ipc.rs must revert Flagged in-flight per dispatch.
2 Line drift one line two places f3 says pre-edit test range996-1003 starts #[test] note comment itself998-1003 saved_display_mode_for doc:393 boot note:1010-1012 pre-edit452-456 exact load_saved_display doc spans461-465 (only465 changed) cited462-465.
3 Commit-history note verified c6b62a9 one parent (6cfdc94) carries earlier i1/f1 feature code (v1f audit139 comment+845 code lines added) "squashed earlier feature code" accurate "Criterion amendment comment-only" holds production code f2 delta also added one test (18 code lines) referenced pipeline report records.
4 Unknown output/unadvertised saved mode both saved_match=None then current (fb0 fallback) then auto scale1.0 as documented no panic.

Agent: v2
Status: PASS
Evidence: git rev-parse HEAD76cf0bb git rev-list --parents -n1 c6b62a9=c6b62a9 6cfdc94 single parent git diff76cf0bb^..76cf0bb --numstat ipc.rs21/12 full hunk read every +/- line //! /// // 0 code lines HEAD udev.rs:262-304 preferred (3 initial_pick tests) vs working tree264-359 auto (5 tests) state.rs:225,1405 preferred cargo test -p bulba-comp EXIT0 50 passed0 failed0 ignored0 doc-tests (working tree T0 uncommitted) cargo fmt -p bulba-comp -- --check EXIT1 87 pre-existing code diffs (19 ipc.rs 60 T0 udev.rs) none comments proof logs build/test-tmp/ipc-proof-f2b p1/p2 unknown mode+unknown output error lines mode-selected source=current current=1280x800@0 source=saved.
Issues: none blocking finding1 in-flight T0 wording condition finding2 citation precision only
