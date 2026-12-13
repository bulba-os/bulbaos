# early-comp-splash v1 — claims against code tests tampering

- Splash core PASS splash.rs:43-72 rejects non-BMP/short/non-24bpp/truncated :82-88 parse clamps0..100 drops non-finite :187-191 monotonic max never regresses :193-204 finish exactly100 :208-228 60s timeout logs once done false keeps rendering.
- Transition PASS default no-op state.rs:1307 only UdevData overrides udev.rs:221 called after map shell/xdg.rs:64 done-file splash.rs:216-218.
- Udev wiring PASS per-render update()+cached frame_buffer rebuild only size/integer-percent change (splash.rs:236-249 udev.rs:1638-1664) splash pushed first custom elements (udev.rs:1766-1778) output_elements custom before space/client (render.rs:195-211) under clients same process/CRTC.
- Session PASS bulba-session:28-29 rm stale done+stage10 :67 30 :70 60 :75/:86 90 :76-77/:87-88 100+done.
- Cmdlines main PASS build-uki:107,108,114 live/installed/recovery mkiso:120 GRUB live plymouth.enable=0 no splash token Plymouth package diff HEAD none (build-uki:131 --splash ukify firmware image not cmdline mkiso-uefi:31 still splash disclosed docs appendix outside partition).
- Tamper PASS HEAD bulba-comp 4 tests (input_handler3+ipc1) worktree9 (+5 splash no deletions) scoped deletions only replaced cmdline/import lines no weakened/skipped/ignored.
- Timeline/docs PASS boot-timeline-gate/report.json (47 frames first logo2.987s after grub2.847s worst6.254s open/observed5.998s prev5.488s 0 text) matches docs verbatim boot-timeline-m06-live3/samples/f0005.png splash (orange bar512-664≈60%) f0006 desktop clear(60,60,60) no black between.
- Issue mkiso:124 (safe graphics) :128 (console) GRUB cmdlines neither splash (good) nor plymouth.enable=0 docs own sysinit-wanted evidence plymouth-start still runs those entries "all four cmdlines" docs undercounts six cmdlines build-uki+mkiso.
- Issue gate ISO sha not tieable remaining artifacts bulba-uefi-test-bxhz9x68 logs no ISO sha current build/bulbaos.iso sha timeline ISO83e6… not claimed gate c4b4… gate behaviour consistent (installed serial /proc/cmdline plymouth.enable=0 0 "Started Show Plymouth" all three serials).

Agent: v1
Status: ISSUES
Evidence: cargo test -p bulba-comp splash 5 passed cargo test de/ 50 passed (bulba-comp9 others41) sh -n bulba-session/build-uki/mkiso OK sha256sum bulbaos.iso83e6e5a4… matches boot-timeline-gate/report.json gate serials0 plymouth-start f0005/f0006 pixel-checked.
Issues: 1 mkiso:124,128 safe-graphics/console lack plymouth.enable=0 (docs all-four incomplete vs grep six cmdlines). 2 uefi-install PASS cannot tie claimed gate ISO sha c4b46ab9… remaining artifacts (no sha gate dir current ISO83e6… timeline) behaviour verified sha linkage unverified.
