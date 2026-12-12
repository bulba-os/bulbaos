# sleep-conf-fix v1 — claims against code tests tampering

No scoped defect found. overlay/usr/bin/bulba-sleep:6-20 sets defaults, sources conf, merges lowercase mem/delay, clears lines 12-13, sources quirk, merges lowercase again: defaults<conf<quirk, no conf-lowercase leak into quirk. Line31 preserves auto no-write; line35 low-battery 20m override. Scope: diff single-file, sleep.conf untouched.

Agent: v1
Status: PASS
Evidence: bash -n bulba-sleep exit0; sh -n exit0; bash -n sleep.conf exit0; harness /tmp/opencode/f12-test.sh post-fix 12 PASS/0 FAIL exit0 (uppercase conf, auto, quirk override, lowercase fallback, battery 20m); same harness HEAD copy 5 PASS/7 FAIL exit7; extra tmp leak cases PASS (conf lowercase+quirk uppercase => deep/2h, conf uppercase+quirk lowercase => deep/1h); git diff HEAD bulba-sleep+sleep.conf = 13+/6- bulba-sleep only, no sleep.conf hunk; git diff '*test*' empty; shellcheck post vs HEAD only SC1090 no new codes; no new keys.
Issues: none
