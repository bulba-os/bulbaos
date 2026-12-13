# resume-hardening reverify v1 — claims against code tests tampering

All verified:
1. udev.rs:207-215 backend_is_active exactly (activated_ok||last_success_frame)&&has_surface&&!excluded&&!activate_failed_pending headless zero-surface secondary never active Snapshot:1862-1866 computes has_other_active_backend via algebra per other backend before borrowing device no old proxy remains (only local variable name).
2. Lifecycle fields udev.rs:976-982 init false:1224-1226 cleared Pause:493-494 Activate sets activate_failed/session_activated_ok:535-536 clears last_success_frame failure:538 set frame success:1692 (frame_finish Ok) render_surface Ok:1997.
3. Activate-time clean exit after backend loop:575-589 backends non-empty none active→error log+running=false Zero-surface/failed sole backend exits there instead polling.
4. session_paused field:248 init:432 set Pause:490 cleared Activate:505 (only sites) device_inactive_action:181-198 Reschedule unconditionally paused before bound ladder caller arm:2009-2017 also reschedules uncounted paused counted ladder post-action increment:2018-2020 otherwise regardless activate outcome.
5. activate_failed=false both successful-frame paths (:1693,:1998) adjacent existing counter resets (:1686-1687,:1994-1995) lease resume remains success-gated:541-543.
6. Forced redraw per-surface loop activate success:553-565 reset_state() then unconditionally reset_buffers() (:564) log line:566 Smithay0.7.0 registry reset_state sets reset_pending=true (compositor/mod.rs:2523-2526) allow_partial_update=!reset_pending (:1711) forces PreparedFrameKind::Full (:2388-2393) is_empty() never satisfy (:997-1001) cleared Full flip (:2558-2559).
7. Counter separation (f1) retained distinct fields:945-946 renderer-retry increments only:1904-1915 context-lost increments only context branches (:1730ff,:2060ff) joint reset only reset_attempt_counters:219-222 on success.
8. Scope vs HEAD (34e20a8) only udev.rs+render.rs (i1 expect→match/warn zero tests that file) differ nothing else touched.
9. Artifacts run4 present (build/test-tmp/suspend-smoke/) copies /tmp/opencode/verify3-ppms/ before==after==after2 md5 8327f42c53520e1499339cb7cb72e7d3 1280x800 1023914 nonblack px each placeholder absent (grey 6a6a6a only12px dominant desktop cccce6 1023583px identical pre-suspend frame) smoke4.out FB_BEFORE fb=46→FB_AFTER fb=53 pids308 bulba-comp/341 bulba-shell pre/post comp-log 07:15:01.895441 resuming session 07:15:01.901276 forced full redraw after activate (reset_state)…forced=1 07:15:01.901319 session activated elapsed=5.882467ms matching source strings udev.rs:504,566,585 verbatim same strings smoke.out/guest.serial.log QEMU not rerun artifacts present dispatch.

Agent: v1
Status: PASS
Evidence: cargo test --manifest-path de/Cargo.toml rerun twice passed58 failed0 ignored0 exit0 bulba-comp lib17 passed incl backend_activity_table device_inactive_paused_always_reschedules_uncounted Tamper HEAD bulba-comp9 tests (input_handler3+ipc1+splash5 names identical worktree those files untouched HEAD)→worktree17=+8 new udev tests (HEAD udev0) no #[ignore]/skip/xfail de/ #[test] HEAD43→worktree51 (+8 all additions) PPM md5/nonblack recomputed copies code read cited lines Smithay registry spot-checked QEMU rerun skipped artifacts present.
Issues: none
