# comp-shortcuts fix2 f2 (general) — implementer report

Change de/bulba-comp/src/input_handler.rs only
- Seed fix advance_focus_cycle no focused window seeds cursor just before target direction of travel (len-1 forward 0 backward) first press lands index0 topmost forward len-1 bottom-most backward instead second window focused window still seeds its index.
- FocusCycle/advance_focus_cycle generic item seed path unit-testable (WindowElement cannot built test) Production call site unchanged.
- Added2 tests kept all8 existing (incl both frozen-order tests) focus_cycle_without_a_focused_window_starts_at_the_edge (None forward "top" None backward "bottom" empty None session cleared single both directions) focus_cycle_wraps_both_directions_and_normalizes_a_stale_cursor (forward/backward wrap stale cursor99).
Evidence cargo test -p bulba-comp --lib input_handler10 passed0 failed0 ignored (8 previous+2 new none removed None-direction probe first test) cargo test -p bulba-comp --lib73 passed0 failed0 ignored cargo fmt --check -p bulba-comp exit0 No git operations no other files touched.
Agent: f2
Status: PASS
