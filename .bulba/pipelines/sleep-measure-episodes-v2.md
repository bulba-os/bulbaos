# sleep-measure-episodes v2 — behaviour under nested suspend hibernate AC charge old logs

- Nested LIFO per mode separates correctly: hook stack 99-bulba:32-36 identical report pairing bulba-sleep:108-115. Own /tmp fixture (suspend pre, hibernate pre, second suspend pre, suspend/hibernate/suspend posts) paired inner suspend second pre (1800s 0.500Wh 1.00%/h indicative+FLAG) hibernate separately (3600s 0.50%/h) outer suspend last (3800s 4.000Wh 3.79%/h). Order post-ts correct.
- EPISODE vs derived dedupe bulba-sleep:83-92 keys mode+post-ts EPISODE upgrades/replaces pair authoritative (var log before run log :80). Own probe one EPISODE + identical pre/post run.log exactly one line EPISODE hw/ac fields not double-counted.
- Old formats parse: 4-field mode $4 ancient 3-field mode=unknown gauge=energy (:107,114). Harness E/E2 pass.
- Charge-only hook normalises charge*voltage µWh labels gauge=charge*voltage (99-bulba:18-21) harness C e2e.
- AC negative stored pcth=-1.00 ac_online=1 prints drain=-1.000Wh (-1.00%/h) ac_online=1 no FLAG (signed compare :125). "Exceeds" positive-drain only semantics hold.
- Absent HW omitted not fabricated hook appends last_hw_sleep/pm_wakeup_irq only read non-empty (99-bulba:49-55) report prints only non-empty (:123-124). Harness H pass.
- Last-10 bulba-sleep:129 sorts post-ts tail -n10. Harness F count10 all12 identical cannot distinguish dropped; own distinct-value (wh0.1..1.2) kept 3-12 count10 first0.300Wh(0.30%/h) last1.200Wh(1.20%/h) FLAG oldest first.
- Threshold rounded compare :125 sprintf %.2f vs 0.5 non-hibernate /0.1 hibernate :120. Live pcth0.50 no FLAG 0.51 FLAG strict exceeds.
- Under1h numeric pcth always printed (:121) indicative only appended dur<3600 (:126). Harness E + nested probe (1800s 1.00%/h) pass.

Agent: v2
Status: PASS
Evidence: sh /tmp/opencode/f18/run-tests.sh (sed-copies /tmp only fake sysfs/battery/AC/date real hook never /sys) RESULT pass18 fail0 EXIT0 0 skipped (Ax3 Bx2 Cx2 Dx2 H E E2 Fx3 G I J). sh -n both repo scripts ok. shellcheck -s sh two repo scripts only pre-existing SC1090 bulba-sleep:8,18 untouched diff; /tmp harness intentional SC2016 info run-tests:26. Own probes /tmp/opencode/f18-v2 (report copy only) probe.sh PROBE PASS N nested LIFO PROBE PASS D dedupe single line fail0 plus boundary (0.50 no flag/0.51 FLAG/-1.00 ac1 no flag) distinct last-10 (count10 first0.300 last1.200). git diff --diff-filter=D empty no deleted tests only test-file diff tree sibling test/uefi-install.py recovery tightening unrelated sleep diff only two claimed files.
Issues: none
