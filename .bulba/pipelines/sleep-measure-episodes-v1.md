# sleep-measure-episodes v1 — claims against code tests tampering

1. 99-bulba:36 emit_episode tail -n1 all completed pairs /run/bulba-sleep.log every post without checking just-sampled post actually paired. Spurious second suspend post (no intervening pre) re-emits previous completed pair /var/log/bulba-sleep.log. Reproduced harness-style sed copies /tmp/opencode/f18/work: after pre+post one EPISODE; after second post later ts var.log 2 identical EPISODE lines (ts=1700003600 ... wh=1.000) run.log shows unpaired post. Breaks invariant 99-bulba:28 "one EPISODE record per completed pre/post pair". Report dedupe bulba-sleep:83-88 masks display duplicate lines unrotated persistent log not wrong report.
2. No other defects partition: git diff HEAD bulba-sleep single hunk report block (@@ -73,17 +73,62 @@ report)) F12/F25/F26 above untouched; 99-bulba sample() only sampled flag. Repo test diff only sibling test/uefi-install.py outside two-file partition no partition test weakened.

Agent: v1
Status: ISSUES
Evidence: sh /tmp/opencode/f18/run-tests.sh RESULT pass18 fail0 rc0; sh -n+bash -n both ok; shellcheck both only SC1090x2 baseline bulba-sleep:8,18 hook clean; sh bulba-sleep status rc0. Extra probes harness copies passed EPISODE precedence differing derived pair hibernate0.10 no-FLAG/0.11 FLAG out-of-order ts oldest-first same-mode LIFO empty files no sleep record. Double-post probe reproduced duplicate EPISODE (2 identical lines).
Issues: 1. 99-bulba:36 stale-pair re-emission unpaired post — emit only pair completed by just-sampled post line add harness case post-without-pre after completed pair.
