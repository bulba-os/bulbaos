# sleep-conf-fix v2 — behaviour under custom quirk battery threshold resume

Findings:
- bulba-sleep:31 guard [ "$MEM_SLEEP" != auto ] + shipped sleep.conf:3 MEM_SLEEP=auto = no /sys/power/mem_sleep write; installer:213 mem_sleep_default=deep (also build-uki:57) stands. No break.
- bulba-sleep:8-20 merge/clear: cross-file mixed case source order, quirk wins either case (conf-lower/quirk-upper and conf-upper/quirk-lower both deep/1h rerun). Intra-file both-cases lowercase-wins regardless line order (s2idle/2h both), matching per-file lowercase override; no shipped file mixes. Missing clear after quirk merge line20 no later source/lowercase read this invocation, no observable break.
- bulba-sleep:33-36 battery forcing strict <20 ac=0; harness case5 (15% AC off) forced 20m mem_sleep stayed conf, AC-on retained conf delay. No break.
- Scoped diff bulba-sleep 13+/6- hunks lines6-20 + renames 31/35/38-39. status (54), report (41-52), test (53), usage (55) strings untouched; sleep.conf diff empty. No break.
- HW gates flagged not claimed: bulba-sleep:53 test exec + report/drain untouched, no real-laptop S3/s2idle resume drain lid run in evidence; implementer flagged not run. Verdict does not pass them.

Agent: v2
Status: PASS
Evidence: bash /tmp/opencode/f12-test.sh bulba-sleep rerun 12 PASS/0 FAIL exit0 (case1 uppercase+status, case2 auto untouched/3h, case3 quirk overrides, case4 lowercase fallback, case5 battery15% AC-off 20m); extra mixed-case temp sim 4/4 (A/B deep/1h, C/D s2idle/2h); sh -n bash -n ok; scoped diff inspected; no repo test suite shell script.
Issues: none for this behaviour angle; HW resume/drain gates remain flagged/open not claimed/passed.
