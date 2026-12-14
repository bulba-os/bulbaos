# comp-shortcuts final reverify v2 (post-fix) — behaviour

- Forward five windows no repeat before wrap input_handler.rs:1547-1569 Probe cursor0 w1,w2,w3,w4,w0 cursor2 w3,w4,w0,w1,w2 sixth repeats w1 Repeated raise reorder applied each press target front same w1,w2,w3,w4,w0 all five distinct.
- Shift mid-session reverses from cursor :1559-1563 Forward w1,w2,w3 then Shift w2,w1,w0 (not restart snapshot head) Direction reversal documented docs/KEYBINDINGS.md:41 input_handler.rs:1543-1546 from-cursor natural reading "reverses" No issue.
- Window closed mid-session skipped :1564 Order a..e c closed b,d,e,a never c All windows gone None session dropped next press resnapshots Fully stale order None.
- New window opened mid-session advance_focus_cycle keeps frozen snapshot new never visited (b,c,a,b) Alt release clears session :230-233 next press snapshots all four Acceptable standard switcher behaviour documented :1499-1503 Not blocker.
- thread_local per thread :1509-1512 acceptable No input worker threads crate (only child-process Xwayland spawns) keyboard events single calloop thread one compositor per process Per-test-thread isolation benefit.
- Alt+Tab0/1 window no panic empty live advance None clears session one window returns it forward backward Call site:157-175 no unwrap target.
- Minor non-blocking :1527-1530 seeds cursor=current.unwrap_or(0) then always advances nothing focused (or focus non-window surface) first forward Alt+Tab lands order[1] skipping topmost old cycle_focus returned order[0] Rare state one extra press → fix2 addresses.
- Coverage note crate tests exercise cycle_session only advance_focus_cycle/session lifecycle verified here code reading plus extracted probe not crate unit test → fix2 adds tests.

Agent: v2
Status: PASS
Evidence: cargo test --locked -p bulba-comp --lib71 passed/0 failed/0 ignored cargo test --locked -p bulba-comp --lib input_handler8 passed/0 failed (63 filtered) full cargo test --locked -p bulba-comp lib71 main0 doc-tests0 0 failed overall cargo fmt -p bulba-comp -- --check exit0 /tmp/opencode probe (verbatim cycle_session+advance_focus_cycle WindowElement→&str)11/11 probes passed0 failed No repo files edited probes compiled run /tmp/opencode.
Issues: none
