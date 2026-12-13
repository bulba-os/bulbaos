# sleep-test-math i1 — implementer report

Files: overlay/usr/bin/bulba-sleep-test (pct=dWh/fullWh*100 pct/h=pct/((t1-t0)/3600000) measured ms timestamps planned secs only rtcwake energy preferred then charge*voltage fallback gauge= logged <3600000ms flagged indicative only); overlay/usr/lib/systemd/system-sleep/99-bulba (sample() normalises charge*voltage to µWh instead skipping logs gauge=energy|charge*voltage field5); overlay/usr/bin/bulba-sleep report only (charge_full*voltage_now full fallback pe/qe now field3 — old field2 phase word always yielded 0.000Wh fixtures gauge= propagated energy default old logs <3600s flagged; F12/F25 precedence above report untouched per diff).
Commands red first old 50.00%/h reference charge-only skipped report 0.000Wh; after per-file bash -n+sh -n ok x3 shellcheck -s sh 2 SC1090 baseline bulba-sleep only no new; sh /tmp/opencode/f26-test/run-tests.sh (sed paths /tmp copies only fake date/rtcwake/battery trees) tail ok ref-energy-1h (50Wh 1Wh 1h planned3600 -> 2.00%/h) ok charge-only-1h ok short-indicative ok ac-negative (-2.00%/h) hook charge/energy log+report old-format log; passed=10 failed=0 exit0. df72G no builds.

Agent: i1
Status: PASS
Evidence: bash -n/sh -n ok x3; shellcheck 2xSC1090 baseline only 0 new; /tmp fixture harness 10 passed 0 failed 0 skipped incl reference2.00%/h (old50.00) charge-only short-indicative AC-negative.
Report: 3 files above bulba-sleep diff confined report block pre-existing scripts/* untouched no git ops. Risks full=0 prints0.00%/h as before charge*voltage truncated µWh shared helper not created (3-file partition snippet duplicated) F18 episodes/last-10/AC-flag/last_hw_sleep not done out partition existing test/ ISO/boot tests not run none cover sleep scripts heavy.
