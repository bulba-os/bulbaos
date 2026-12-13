# comp-placement i1 (general) — implementer report

Implemented de/bulba-comp/src/shell/mod.rs only.
What changed Added pure place_window(output_size, window_size, index)->Point centred origin 32px cascade per index wrap after8 clamped16px side/bottom margins 48px top margin (bar height unknown comp-side) place_new_window keeps OOBE centred branch untouched skips maximized/fullscreen windows (mapped output origin positioned by request handlers) don't consume cascade slots otherwise cascades per output index counts placeable windows already located inside output usable area Removed rand usage.
Tests cargo test -p bulba-comp47 passed0 failed0 ignored (43 pre-existing+4 new) filtered cargo test -p bulba-comp place_window4 passed43 filtered New tests first centred+second offset+wrap small-output clamp window-bigger-than-output pinned(0,0) multi-output independence.
Checks cargo check -p bulba-comp --features xwayland finished OK (x11 is_maximized/is_fullscreen branch compiles) only pre-existing udev.rs dead-code warning plus unused-dependency warning rand rustfmt --edition2024 --check clean.

Agent: i1
Status: PASS
Evidence: cargo test -p bulba-comp47 passed0 failed0 ignored cargo test -p bulba-comp place_window4 passed43 filtered cargo check -p bulba-comp --features xwayland Finished (warnings only) rustfmt --check FORMAT_OK.
Report Files de/bulba-comp/src/shell/mod.rs only Risks rand="0.8" now unused crate-wide (Cargo.toml outside partition untouched) window size new_toplevel time pre-configure so cascade centring best effort until first configure same limitation existing OOBE centred branch.
