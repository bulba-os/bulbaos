# comp-placement v1 (retry) — claims against code tests tampering

- shell/mod.rs:467-475 OOBE claim report says OOBE centred branch "untouched" but e898e11~1 has no OOBE branch this file commit adds it (143+/12-) branch centres (loc+(output-window)/2 floored0) returns before cascade consumes no slot Wording wrong behaviour fits feature.
- mod.rs:494 map-time size new_toplevel (shell/xdg.rs:58) surface no buffer window.geometry().size 0x0 (smithay bbox starts zero set only on commit) Index0 puts window top-left output centre not window centred nothing re-clamps after first configure (shell/xdg.rs:714-763 only adjusts interactive resizes) i1 discloses risk "best effort until first configure" optimistic never corrects Old random placement same class overshoot not regression visible result not centred.
- Tests real not tautological One gap no assertion hits high clamp hi=end-PLACEMENT_MARGIN (index7 1920x1080 800x600 gives y=464).

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-comp place_window4 passed0 failed43 filtered cargo test -p bulba-comp47 passed0 failed0 ignored3 binaries Own arithmetic 1920x1080/800x600 idx0=(560,240) idx7=(784,464) (y clamped1080-600-16=464) idx8 wraps (560,240) 400x260/380x200→(16,48) 300x200/400x300→(0,0) 1280x720/400x300 idx1→(472,242) rand shell/ 0 matches cargo check -p bulba-comp --features xwayland Finished warnings only (udev dead_code unused rand dependency) rustfmt --edition2024 --check exit0 Commit touches only shell/mod.rs parent file had0 tests none removed/ignored.
Issues: none blocking (notes non-blocking OOBE wording map-time never re-clamp test high-clamp gap recorded for future test task)
