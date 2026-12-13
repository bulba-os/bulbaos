# sleep-measure-episodes reverify v1 — claims against code tests tampering

No blocking. Claims checked code:
- 99-bulba:35-38 per-mode LIFO stack (c[m]++ pre pop post); successful pop stores cand+cand_line=NR; END {if cand_line==NR print cand} emits only pair completed final record.
- Spurious post (:37 c[m]>0 guard): second post completes nothing cand_line stays earlier post line ≠ final NR emits nothing. Harness K (run-tests:199-201) exact-matches single first EPISODE. Direct awk probe K log no output; ungated variant (END prints cand unconditional) emitted spurious pair K can fail assertion not tamper-proofed weakening.
- Post-without-pre guard :37 blocks pop cand_line never set NR=1; harness L (:205-206) exact empty varlog probe no output.
- Nested intact separate per-mode stacks (:36-37); harness B distinct hibernate ts1700003700 suspend ts1700003800; bulba-sleep:108-115 mirrors LIFO pairing :83-88 dedupes mode+ts EPISODE winning.
- Guard ordering sample() resets sampled=0 (:13) appends post (:24) sets sampled=1 (:25); sole call post branch sample post (:70) then [ "$sampled" = 1 ] && emit_episode (:71) emit only after fresh post append stale final record cannot re-emit.
- Tampering harness expect() exact equality (run-tests:9-11) K/L new exact-string assertions no skip/xfail/tolerance 20 cases; no repo test file two scoped paths changed vs HEAD.

Agent: v1
Status: PASS
Evidence: sh /tmp/opencode/f18/run-tests.sh RESULT pass20 fail0 rc0 0 skipped (A B C D H E E2 F G I J K L incl K exactly1 EPISODE L 0); sh -n+bash -n 99-bulba bulba-sleep harness SYNTAX_OK; shellcheck -s sh 99-bulba clean rc0 bulba-sleep only baseline SC1090x2 identical git show HEAD harness only pre-existing SC2016:26 no new codes; direct awk gate probes (K/L/final-pre logs no output nested/same-mode LIFO correct final pair).
Issues: none
