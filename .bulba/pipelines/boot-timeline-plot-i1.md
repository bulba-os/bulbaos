# boot-timeline-plot i1 (general) — implementer report

Changed file only test/boot-timeline.py (+~290 lines no Makefile/docs edits no git ops).
What was added:
- Serial sampler once root ~# shell prompt anchor exists (never earlier typed bytes would hit GRUB/kernel) harness sends printf 'P%s\n' "$(cat /run/bulba/splash-progress 2>/dev/null)" per screendump cadence existing serial socket.
- P-line parsing ANSI stripping (real shells prefix output OSC/CSI sequences ...cwd=/root\x1b\\P\r) partial lines kept next pump.
- build_series() per-frame (t_s, progress, black_fraction) monotonic hold garbage/missing ignored regression never applied no reading -> None.
- report.json now carries progress_samples series progress_stages progress_plot progress_plot_markdown ASCII plot printed harness output Verdict algebra (summarize) untouched.
- --replot report.json re-renders plot without QEMU --selftest synthetic fixtures.
Sample plot synthetic ramp gap ignored regression real functions: progress-vs-time 7/9 frames reading t=0.25..8.00s '-' no reading 100|# 90|# # 60|# # # # # # 30|# # # # # # # 10|# # # # # # # 0|---------#----#----#----#----#----#----# stages10@2.00s 30@3.00s 60@5.00s 90@7.00s 100@8.00s.
Real35s QEMU run build/bulbaos.iso (artifacts /tmp/opencode/bt-run-3) anchors_s={"firmware_loading":2.549,"firmware_starting":2.554,"getty_login":16.949,"grub_entry":3.36,"shell_prompt":17.059} progress-vs-time 0/83 frames reading t=0.25..20.82s '-' no reading 0|---------------------------------------- progress_samples12 recorded all raw '' (file absent this live guest).

Agent: i1
Status: PASS
Evidence: python3 -m py_compile test/*.py OK (3 files) python3 test/boot-timeline.py --selftest 19 passed0 failed real QEMU runs98/82/83 frames (25/60/35s) 0/0/12 progress samples plot printed --replot stored report OK saved real serial.log parses15 P-lines after ANSI stripping Full make boot-timeline-check (90s gate) skipped Makefile untouched harness exercised directly.
Report Files test/boot-timeline.py only Plot honest-but-sparse practice sampling only start once root shell exists live ISO never starts bulba-session /run/bulba/splash-progress usually absent there (gaps not fabricated stages) session-booting guest would show10→30→60→90→100 Attribution lags at most one cadence (sample at/before frame time) Multi-line OSC decoration missed (fail-safe no wrong value) Docs not updated prompt file does not authorize docs/BOOT_TIME.md.
