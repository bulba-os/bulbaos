# sleep-measure-episodes reverify v2 — behaviour under nested suspend hibernate AC charge old logs

None v2 angle. 99-bulba:33-39 emits only candidate cand_line==NR unpaired mismatched-mode same-second spurious later-ts spurious posts emit nothing per-mode LIFO nesting still emits each pair own post. bulba-sleep:83-92 dedupe mode+post-ts EPISODE wins unchanged. Repo untouched verification (same 6 pre-existing modified files no deletions).

Agent: v2
Status: PASS
Evidence: sh /tmp/opencode/f18/run-tests.sh RESULT pass20 fail0 EXIT0 0 skipped (K spurious-second-post exactly1 EPISODE L post-without-pre0 B nested). sh -n+bash -n both SYNTAX_OK shellcheck 99-bulba clean rc0 bulba-sleep only baseline SC1090 :8,:18 rc1. Own probes sh /tmp/opencode/f18v2r/probe.sh RESULT pass33 fail0 EXIT0: P1 pre+post then post later ts exactly1 var.log EPISODE unchanged + report1 line; P2 same-second spurious still1 P2b same-second legit1 then spurious1; P3 post-without-pre-first twice0 EPISODE report no sleep record; P4 nested intermediate varcount1(hibernate only) then2(suspend own post dur3800 wh0.300); P5 triple LIFO inner suspend/hibernate/outer counts1/2/3 post-ts order; P6 duplicate old EPISODE + derived pair + spurious run post dedupes1 EPISODE-authoritative; P7 mismatched hibernate post0 then suspend post emits intact pair; P8/P8b two-pres LIFO inner then outer then third spurious stays2; P9 AC charging negative + spurious stays1 report -1.000Wh ac_online1 no FLAG; P10 charge*voltage + spurious stays1.
Issues: none
