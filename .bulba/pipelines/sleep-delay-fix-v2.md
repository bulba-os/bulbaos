# sleep-delay-fix v2 — behaviour under AC battery quirk precedence stale drop-in

Precedence holds both paths, AC-on never forces 20m, stale drop-in removed every write single shared writer.
- bulba-sleep:34-42 write_delay() only writer: battery<20+AC-off 20m else conf/quirk unchanged; rm -f stale 99-bulba-local.conf (:40) writes zz-bulba-local.conf (:41) LC_ALL=C after shipped 99-bulba.conf (3h). Existing old 99-local lost first boot apply (service:9) + first suspend-entry hook thereafter.
- Precedence battery(20m)>quirk>conf both paths: boot apply (:57-61) suspend hook 99-bulba:13 apply-delay (:62-65) share write_delay. Independent probes (not i1 harness): cap19 AC-off→20m; cap20 AC-off→conf3h (-lt20 boundary exact); cap15 AC-on→3h boot+hook; no battery/non-numeric AC-off→conf exit0; lowercase conf delay=5h honoured quirk uppercase1h beats lowercase conf quirk lowercase45m beats conf battery<20 AC-off beats quirk lowercase hook→20m. Hook post doesn't rewrite; both systemd suspend pre + legacy pre styles trigger.
- :46-54,79 status truthful canonical: LC_ALL=C last-wins (zzz8h over zz) duplicate key one file last wins (9h) commented ignored key-less keeps earlier no drop-ins fallback local quirk=none absent path present. Two disclosed/exotic deviations outside a-d: empty HibernateDelaySec= later file treated unset not systemd reset (i1 disclosed), spaced "HibernateDelaySec = 8h" missed anchored sed; neither produced shipped/written file.
- HW timer-arming honestly disclosed: i1 HW not run logind may arm before pre hooks first <20% cycle may prior delay real-laptop gate needed. Code agrees hook only rewrites file (99-bulba:12-13) nothing rearms armed logind timer. docs/BOOT_TIME.md:84 still names old 99-bulba-local.conf i1 disclosed not-done follow-up.
- No repo tests diff (harness /tmp repo never executed); slice diff only two claimed files other dirty unrelated parallel.

Agent: v2
Status: PASS
Evidence: sh /tmp/opencode/f25-test.sh fresh 16 PASS/0 FAIL/0 skipped exit0 (a-d zz sort hook-pre both styles AC-on conf/quirk AC-off beats quirk status8h/fallback/quirk=none). Independent probe /tmp/opencode/v2-probe.sh 14 PASS/0 FAIL/3 NOTE exit0 (cap19/20 boundary AC-on boot no-battery non-numeric lowercase precedence both directions direct apply-delay stale removal hook-post no-write status duplicate/comment/key-less). bash -n bulba-sleep OK sh -n 99-bulba OK shellcheck only 2 pre-existing SC1090 (:8,18) no new.
Issues: none
