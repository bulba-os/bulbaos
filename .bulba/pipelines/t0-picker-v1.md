# t0-boot-picker v1 (retry) — claims against code tests tampering

1 udev.rs:264-302 pick_auto_id matches ipc::pick_auto (de/bulba-comp/src/ipc.rs:294-316) primary rules native size preferred mode's size else largest area interlaced native dropped when progressive exists (interlaced-only picks max interlaced) max refresh wins One divergence refresh ties ipc uses max_by_key keeps LAST advertised udev breaks ties preferred then lower pixel clock then earliest exactly tie-break task spec requires intended doc comment udev.rs:252 ("mirrors ipc::pick_auto") holds only primary selection not ties.
2 udev.rs:2747-2760 no test tampering old initial_pick_falls_back_to_preferred renamed ..._to_auto three asserts updated "preferred"→"auto" (behavior rename) two new tests2762-2822 file12→14 #[test] none removed No #[ignore] xfail should_panic added.
3 State note AUTO picker uncommitted git status M de/bulba-comp/src/udev.rs HEAD3a85a3d still ends pick_initial_mode (fallback,"preferred") no pick_auto_id prompt allows uncommitted work manager commits state fact not defect → manager commits now.
4 Caller path verified udev.rs:1574 builds clocks same connector.modes() order specs precedence1551-1581 saved>CRTC current>fb0 fallback>auto unchanged "auto" returned only auto branch logged1593-1606 add_mode loops all modes1625-1627 scale logic1582-1585 untouched diff.
5 Fixtures verified present passing [1080p60 PREF,1080p144,1080p240]→240 (2763-2770) 120i vs60p→60p (2787-2788) preferred size != max-refresh size native wins2790-2795 saved/current beat auto2772-2779 tie-breaks empty-list edge2798-2822.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-comp initial_pick5 passed0 failed0 ignored45 filtered cargo test -p bulba-comp50 passed0 failed0 ignored3 binaries git show HEAD:de/bulba-comp/src/udev.rs (fallback,"preferred") no pick_auto_id working tree M Test count HEAD12→working tree14.
Issues: none
