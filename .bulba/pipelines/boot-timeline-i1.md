# boot-timeline i1 (general) — implementer report

Files NEW test/boot-timeline.py (M08 harness) docs/BOOT_TIME.md +79 lines (measured appendix). No other repo files touched (git status only those two ISO rebuild artifacts untracked build output). Commands scripts/mkiso-uefi.sh rebuild (Makefile no uefi-iso target shipped bulbaos-uefi.iso stale Dec1 vs fresh Dec13 staging) py_compile OK synthetic summarize checks OK (bounded/open-ended/pass) harness runs both ISOs exit0.
Verbatim harness summary primary UEFI run (build/test-tmp/boot-timeline-20261213-065901/report.json):
boot-timeline: iso=build/bulbaos-uefi.iso sha256=ba5e5899599a23881304d352a8878199e003fa944e48f994c8815d4b82ece6f2
frames=360 first_frame=0.256s first_nonblack=0.256s first_logo=2.471s(source=logo_like)
anchors_s={"firmware_loading": 2.257, "firmware_starting": 2.26}
cadence mean=0.25s max=0.261s intervals=359
worst_black_gap=81.54s open_ended=True detail={"first_black_t": 8.724, "gap_s": 81.54, "last_black_t": 90.014, "next_nonblack_t": null, "open_ended": true, "prev_nonblack_t": 8.474}
text_frames_after_first_logo=0
GATE: FAIL vs 0.5s QEMU (worst_black_gap=81.54s; HW gate 1.0s)
Standard ISO run (boot-timeline-20261213-070040 sha256 09d0e80728d298dfc0b6b163cab0f58967750f63f0e15c422c71b20056d417eb): frames52 first_logo2.436s anchors grub_entry3.021s/getty_login11.041s/shell_prompt11.139s worst_black_gap3.252s open_ended=True (earlier bounded3.000s) text_frames_after_first_logo0 GATE FAIL vs 0.5s.

Agent: i1
Status: PASS
Evidence: py_compile OK synthetic worst-gap/text/verdict checks pass (3 cases) UEFI harness exit0 360 frames cadence mean0.250s max0.261s verdict FAIL measured standard ISO exit0 52 frames cadence mean0.250s max0.260s verdict FAIL measured sample PNGs each build/test-tmp/boot-timeline-*/samples/ (UEFI logo sample visually verified bulba-boot potato logo frame held2.471s to8.474s standard sample Plymouth bulba theme painting8.69s to9.69s).
Report: Mechanism QEMU monitor screendump PPM unix socket uefi-install display config (-vga virtio -display egl-headless,gl=on) proven host capturing firmware frame + bulba-boot logo frame (1280x800 exact black fraction0.9515 306 unique colours 96x60 palette matches assets/boot-splash.bmp) identical black timeline reproduced -vga std -display none. VNC rejected proof RFB handshake completes (1280x800 "QEMU") FramebufferUpdateRequest times out repeatedly this QEMU build vncdotool not installed. Anchors same monotonic clock serial-pump time (firmware GRUB kernel graphical login shell patterns kernel/graphical largely suppressed shipped loglevel0/show_status0 cmdlines recorded honestly absent). Verdict vs0.5 FAIL both worst gap81.540s open-ended lower bound UEFI (bulba-boot logo to8.474s then pure black no kernel serial anchor 90s) 3.252s open-ended standard (Plymouth paints ~1s 8.69-9.69s then black serial reaches shell guest diag bulba-session inactive no bulba-comp/shell plymouth-start active onboarding failed). Risks gap resolution achieved250ms cadence first-logo detection stated unique-colour heuristic (GRUB path labels kernel-phase frame documented BOOT_TIME.md) build/bulbaos.iso rebuilt externally06:36 during session sha differs earlier checks (both runs record sha measured). No splash fix attempted scope (M06 owns).
