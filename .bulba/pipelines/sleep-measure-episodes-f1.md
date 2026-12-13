# sleep-measure-episodes fix f1 — implementer report

Files: overlay/usr/lib/systemd/system-sleep/99-bulba (emit_episode only), /tmp/opencode/f18/run-tests.sh (cases K,L). bulba-sleep not touched this stage (M vs HEAD pre-existing i1). df68G free develop. aft_inspect unavailable broad root shellcheck/syntax/harness instead.

Agent: f1
Status: PASS
Evidence: Red first sh /tmp/opencode/f18/run-tests.sh RESULT pass19 fail1 rc1 (K actual 2 identical EPISODE lines). Green same RESULT pass20 fail0 rc0 0 skipped (previous18 + K spurious-second-post exactly1 EPISODE + L post-without-pre 0 EPISODE). sh -n+bash -n hook bulba-sleep harness SYNTAX_OK. shellcheck -s sh hook clean rc0 bulba-sleep only baseline SC1090x2 untouched harness only pre-existing SC2016:26.
Report: Pairing rule emit_episode replays /run/bulba-sleep.log LIFO per-mode stack; post popping unmatched same-mode pre stores candidate pair + completing record number (cand_line=NR); END prints candidate only cand_line==NR i.e. pair completed by final record just-sampled post line (same mode+post-ts construction) otherwise emits nothing. Unpaired/spurious posts complete nothing no append /var/log gate also same-second spurious. Nested suspend→hibernate separation + report dedupe intact (case B passes). Risks assumes emit_episode runs immediately after sample post appends (true 99-bulba post branch sampled=1 guard) last record current post; multi-battery last-line semantics unchanged prior tail-1. Deliberately skipped last-emitted key file /run (unneeded path+sed surface) log rotation bulba-sleep changes.
