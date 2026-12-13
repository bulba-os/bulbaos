# sleep-test-math v1 — claims against code tests tampering

No blocking v1 angle.
- Tampering none git diff HEAD test/ empty no repo test deleted/skipped/xfailed/narrowed. '*test*' glob only bulba-sleep-test itself source under test. /tmp harness exact string equality (run-tests.sh:8 check() :142 [ "$FAIL" = 0 ] exit gate) no tolerance widening/skip; only path-sed copies modified (:49) originals untouched.
- Formula holds sleep-test:37 pct dWh/fullWh pcth=pct/h h measured ms (:38 obtained :33/:35); planned secs only rtcwake (:34) no longer awk. Indicative <3600000ms (:41). Energy preferred charge*voltage fallback (:8).
- pe/qe field fix verified hook log order date phase value mode gauge= (99-bulba:22) value field3 gauge field5. Report $2=="pre"/pe=$3 post likewise (bulba-sleep:78). Old read $2 phase awk0 yielding 0.000Wh old-code control below reproduces exactly old-format log new passes.
- bulba-sleep scope git diff -U0 hunks only line67 onward inside report) block. Conf/quirk precedence above (:8) test)/status) arms below (:88) untouched diff.
- Non-blocking residual outside diff report full-capacity fallback (:72) gated pre-existing battery discovery capacity (:25 unchanged) harness always provides capacity (run-tests.sh:23) matching normal sysfs ABI. Worktree also rust/src/install.rs scripts/*.sh modified vs HEAD outside three-file scope not audited. Verdict only three named files.

Agent: v1
Status: PASS
Evidence: sh /tmp/opencode/f26-test/run-tests.sh passed10 failed0 exit0 0 skipped (ref-energy-1h 50Wh/1Wh/1h planned3600→2.00%/h charge-only-1h short-indicative ac-negative -2.00%/h hook-charge-log/report hook-energy-log/report-short report-old-format). Old-code control same harness HEAD copies /tmp passed0 failed10 exit1 ref actual50.00%/h charge-only empty report-old-format actual0.000Wh assertions can fail proof. bash -n/sh -n ok x3. shellcheck -s sh current vs HEAD both exactly 2xSC1090 bulba-sleep:8,18 0 new other two clean. git diff HEAD '*test*' only source bulba-sleep-test; git diff HEAD test/ empty.
Issues: none
