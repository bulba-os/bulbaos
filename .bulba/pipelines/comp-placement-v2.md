# comp-placement v2 (retry) — behaviour under zero size tiny output wrap

No blocking findings this angle.
- shell/mod.rs:397-409+:484-495 zero-size window new_toplevel time clamped sanely (centred960,540 1920x1080 50,48 100x80 output) position never re-clamped after first configure (xdg.rs:713-763 only adjusts interactive resize) window starts0x0 later grows large can overhang right/bottom edge limitation i1 report discloses OOBE branch shares not regression noted risk only.
- mod.rs:411-420 output shorter than48px top margin cannot honoured (lo=end) result non-negative flush edge unavoidable no break.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-comp47 passed0 failed0 ignored (43 pre-existing+4 new matches claim) cargo test -p bulba-comp place_window4 passed43 filtered Independent probe (/tmp/comp-placement-probe exact source lines384-420 extracted repo file rustc2024) PROBE_OK5389 checks covering0x0 window window≥output pinned(0,0)100x80 tiny output index wrap period8 (9th=origin) two-output independence invariants non-negative fitting fully on output margins honoured when free space allows Handlers read xdg.rs:310-381 fullscreen unmaps hands off FullscreenSurface xdg.rs:452-457 maximize maps geometry origin x11.rs:176-209+:380-398 likewise place_new_window skip mod.rs:479-482 consistent Grep #[ignore]|should_panic shell/ 0 matches.
Issues: none
