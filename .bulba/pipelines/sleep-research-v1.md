# sleep-research v1 (general retry) — claims against code tests tampering

HEAD 7cacaa0 (dirty only boot/split-systemd none checked paths):
- bulba-sleep:5-20,31,38-39,54 confirmed sources conf (:8) legacy lowercase (:10-13,19-20); exact vendor-product lookup spaces→_ only (:15-18); mem_sleep write only MEM_SLEEP!=auto (:31); override 99-bulba-local.conf (:38); always prints quirk=$quirk absent too (:39); status cats only local (:54). sleep.conf:3 MEM_SLEEP=auto; quirks only README 0 shipped. Low-batt 20m apply (:33-35) service ExecStart bulba-sleep.service:9 oneshot/multi-user Type=oneshot:7 WantedBy=multi-user:12 not suspend hook.
- Sort bug confirmed shipped 99-bulba.conf:5 HibernateDelaySec=3h; LC_ALL=C sort 99-bulba-local before 99-bulba.conf (-<.) last-wins shipped 3h beats :38 override. Dir ships only 99-bulba.conf.
- 99-bulba:7,9-10,14,16-17,19 confirmed pre logs epoch pre energy_now mode /run/bulba-sleep.log (:10) after powersave (:7); post (:17) after auto (:14); report /run/bulba-sleep-last (:19); skips no energy_now (:9,:16). Report math bulba-sleep:42-51 matches r26 last pair µWh→Wh full denominator.
- sleep-test:7,11,14-16 both formula bugs :16 (d/(h+s/3600))*100 double-count planned s + measured h never /energy_full implicit100Wh. Synthetic awk replay (50Wh,1Wh/1h,s=3600) prints 50.00%/h vs true2.00.
- kernel/config PM exact: SUSPEND:625 FREEZER:626 HIBERNATION:628 SNAPSHOT_DEV:629 COMP_LZO:630 LZ4 unset:631 DEF_COMP lzo:632 PM_SLEEP:634 SMP:635 AUTOSLEEP unset:636 WAKELOCKS unset:638 TEST_SUSPEND unset:643 SLEEP_DEBUG:644 TRACE:645 TRACE_RTC:646 ACPI_SLEEP:663 EC:665 EC_DEBUGFS=m:666 BUTTON:669 USB_AUTOSUSPEND_DELAY=2:8510 RTC_CLASS:9177; no SUSPEND_STATS grep.
- installer:125-127,147,172,213 vs build-uki:57 confirmed SWAP_MB=RAM+512 min2048 cap32768; mkswap -L BULBAOS-SWAP:147; mem_sleep_default=deep resume=PARTUUID (:213 UUID PARTUUID :172) vs UKI resume=LABEL=BULBAOS-SWAP single line57 mismatch ambiguity r26.
- udev:232,342-383,1443,1469,1544-1550,1602,1657-1669 confirmed LibSeatSession::new:232 Pause:343 libinput+per-GPU pause/lease Activate:355 libinput resume err logged non-fatal:358-360 activate(false).expect:373-377 optimistic comment:367-372 lease resume idle render(node,None):381-382 all CRTC else:1544-1550 presented:1443 ContextLost→panic:1469,1669 renderer unwrap:1602 ContextLost(TestFailed)→reset_state().expect:1657 call:1665-1666.
- shell main:683-708 sole systemd-inhibit consumer :690 idle:sleep BulbaOS Caffeine :692-694 state pidfile :680 enabled:683-685 no --list consumer de/ grep.
- Tampering git diff HEAD --stat + status checked paths empty. No weakened/skipped/deleted checked scope. No builds/tests read-only no HW claimed.

Agent: v1
Status: PASS
Evidence: HEAD7cacaa0 9/9 groups PASS 0 FAIL 0 SKIP code checks (bulba-sleep5-39 sort LC_ALL=C 99-bulba energy sleep-test:16+awk replay kernel PM grep lines installer swap/mem_sleep build-uki LABEL vs PARTUUID udev expect/unwrap shell caffeine:690); builds/tests skipped dispatch 0 run HW0 none claimed; git diff HEAD checked paths empty 0 tampered.
Issues: none
