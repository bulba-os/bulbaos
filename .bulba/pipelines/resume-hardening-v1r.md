# resume-hardening reverify v1 — claims against code tests tampering

HEAD cedaa08 worktree dirty only de/bulba-comp/src/udev.rs render.rs:
- udev.rs:181-192 device_inactive_action prev+1<3=>Reschedule else ExcludeBackend if other active else ExitClean bound3:172 asserted:2216-2230.
- activate_failed gating correct set only Failed outcome:504 cleared PauseSession:463 success via:504 paused DeviceInactive reschedules uncounted (no increment):1916-1922 bounded path only failed:1924-1944.
- Exclude flag set:1933,1938 gated render():1743-1745 render_surface():1784-1786 re-armed activate:502-503 has_other_active_backend:1776 proxy (other&&!excluded no activate_failed check) worst case second failed backend exits own bound self-corrects.
- Counters split fields:875-876 context_lost_attempts incremented only ContextLost branches (:1646,1651,1663,1966,1974,1986) renderer_retry_attempts only renderer-acquire error (:1821,1825) bound const2:162 renderer_retry_exhausted:164 reset_attempt_counters:196-199 called frame_finish success:1608 render_surface Ok:1904 renderer-acquire success resets renderer counter:1814 backend inactive count reset adjacent:1609,1905 (not inside helper).
- Lease/log gating Failed logs warn+node:506 no lease resume success sets any_backend_activated:508 resumes lease:510 "session activated" info only any activated:515-516 else warn:518.
- frame_finish DeviceInactive no-reschedule retained:1622-1629 (present HEAD too).
- Tamper HEAD bulba-comp tests9 (input_handler3 ipc1 splash5) worktree15 REMOVED[] all9 HEAD names preserved 6 added udev.rs (3 prior resume+3 new f1 renderer_retry_bound_is_two device_inactive_bounded_then_exclude_or_exit successful_frame_resets_both_attempt_counters:2207-2238) 0 ignored.
- Artifacts corroborate f1 numbers exactly build/test-tmp/suspend-smoke/before.ppm md5 0151081012984594b216091cdf1e4f67 after.ppm ca29f9d353997924554937ada2a92898 nonblack35796 vs684 diff36480px=3.5625% (non-identical disclosed f1 not hidden) comp-log lines smoke.out:52-53 match source (udev.rs:473,516) same comp pid309 shell pid342 QMP WAKEUP uefi-install.py:418 prints quoted PASS only after gate prompt/wrong-reject/unlock/uid=0/rc0/password-count checks latest run artifacts bulba-uefi-test-e9ydmij6 (09:23-09:27) exact recovery sequence no standalone stdout serial artifacts evidence QEMU not rerun (disk39G artifacts sufficient).

Agent: v1
Status: PASS
Evidence: cargo test de/ rerun EXIT0 56 passed 0 failed 0 ignored (15 suites incl doctests) cargo test -p bulba-comp15 passed incl3 new tests tamper HEAD9→15 REMOVED[] ppm md5s/nonblack/diff match f1 exactly comp-log lines smoke.out/guest.serial.log uefi recovery serial sequence matches uefi-install.py:381-418 gate conditions.
Issues: none
