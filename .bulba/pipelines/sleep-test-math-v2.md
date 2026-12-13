# sleep-test-math v2 — behaviour under charge-only gauge short episode AC charging

- Measured denominator bulba-sleep-test:33-41 t0=date +%s%3N before rtcwake :34 t1 after :35 h=(t1-t0)/3600000 :38 pcth=pct/h :40. Grep secs only :5 arg default + :34 rtcwake -s; old HEAD -v s (h+s/3600) gone. Report bulba-sleep:82 h=(qt-pt)/3600 hook timestamps.
- fullWh=0: sleep-test:39 + bulba-sleep:83 ternary full>0 %/h guarded h>0 (:40/:85). Supplementary A (sleep-test no full) B (report same) exit0 print 1.000 Wh (0.00%/h) no NaN/crash drain intact.
- charge×voltage truncation sleep-test:23,30 99-bulba:18 bulba-sleep:73 integer-divide µWh error <1µWh/sample (<2µWh/drain) vs 1000µWh display quantum. Supplementary E non-divisible (4999999µAh×10000003µV) identical 1.000Wh (2.00%/h). Acceptable.
- Old-format bulba-sleep:77-79 parses $2 phase/$3 energy (valid old ts pre energy mode + new gauge field5) :84 defaults gauge=energy no token. Harness report-old-format + supplementary D (old+short).
- AC-negative signed (e0-e1) sleep-test:38 (pe-qe) bulba-sleep:82 no abs/clamp. Harness ac-negative -2.00%/h sleep-test supplementary C report -1.000Wh (-2.00%/h).
- <1h indicative sleep-test:41 measured (t1-t0)<3600000ms bulba-sleep:85 (qt-pt)<3600s. Harness short-indicative (planned60 measured1800 flagged) proves measured not argument; hook-energy-report-short covers report. Flag appended numeric still printed both.
- Hook charge-only 99-bulba:16-22 normalised µWh not skipped logged field3 gauge=charge*voltage field5. Harness hook-charge-log exact two-line + hook-charge-report-last + report-charge-direct.
- Residual pre-existing untouched: bulba-sleep:25 battery detection requires capacity file hypothetical capacity-less charge-only takes disclosed full=0 0.00%/h path not fallback cannot crash. Not blocking.

Agent: v2
Status: PASS
Evidence: sh /tmp/opencode/f26-test/run-tests.sh passed10 failed0 exit0 (ref-energy-1h charge-only-1h short-indicative ac-negative hook-charge-log/report-last/report-direct hook-energy-log/report-short report-old-format harness rebuilds sed copies /tmp sandbox each run real never /sys). Supplementary /tmp/opencode/f26v2-supplementary.sh sandbox copies A/B full0 C report AC-neg D old-format short E truncation passed5 failed0 exit0. sh -n+bash -n OKx3 shellcheck only 2 baseline SC1090 bulba-sleep:8,18 (hunks report67+ 0 new) sleep-test+99-bulba clean. Grep secs only sleep-test:5,34 gauge field5 99-bulba:22 propagated bulba-sleep:77-85. git diff test/ tests/ empty 0 skipped/deleted.
Issues: none
