# boot-timeline reverify v1 — claims against code tests tampering

No breaking issues:
- Anchoring boot-timeline:93 preference grub>firmware_starting>firmware_loading selected:379-382 pre-loader logo count/first/last:383-391 first logo at/after anchor logo_like_unanchored disclosure:397-407. Independent probes reproduced grub preference (pre2 first2.4) firmware preference unanchored source.
- Verdict algebra bounded band open-ended lower-bound:426-446 FAIL iff lower>gate/PASS iff upper<=gate else INCONCLUSIVE:478-483 combined all runs:485-492 all-black open:464-468. Independent open@lb0.5 INCONCLUSIVE open lb0.75 FAIL bounded upper0.5 PASS span>0.5 FAIL span==gate INCONCLUSIVE near-gate INCONCLUSIVE all-black large FAIL/small INCONCLUSIVE.
- Detector signature sha256[:16] 16x10 downscale quantized//32:119-124 classify band2..99/black>=0.80:157-164 stored-frame fallback bucket:418-424 post-anchor changed/text-band counting identical-signature skip:506-521. Probe identical repeats0 changed counts uniq90/black0.95 counts uniq90/black0.79 not.
- Guest-exit measure returns captured frames flagged:337-346 verdict=GUEST_EXITED measured preserved:494-504 report.json:700 before exit2:703-705.
- Makefile:51 reads stored verdict PASS0 else nonzero (harness rc precedence). Simulated PASS/0→0 FAIL/0→1 INCONCLUSIVE/0→1 GUEST_EXITED/2→2. Live make boot-timeline-check verdictFAIL MAKE_EXIT2 Error1 expected nonzero gate correctly fails current ISO FAIL.
- Stored re-derivation summarize() stored metadata UEFI gate span81.041 lb81.291 text0 first2.476 after firmware_starting2.329 pre0 FAIL standard070831 band(2.251,2.752) open span3.007 lb3.257 text5 idx33-37 first3.237 after grub3.052 pre3@2.497 FAIL standard070040 re-derived first3.186 pre3@2.436 band(2.507,3.002) span3.007 lb3.252 text5 idx34-38 FAIL. All match docs:300-322 superseded:324-336.
- Tamper git status only M Makefile M docs/BOOT_TIME.md ?? test/boot-timeline.py numstat Makefile7+/1- docs119+/0- append-only test new file no existing weakened/deleted/skipped.

Agent: v1
Status: PASS
Evidence: py_compile PY_COMPILE_OK probe_f1.py 38 PASS fails0 PROBE_EXIT0 independent synthetic 8/8 verdict cases + anchoring/detector/guest/classify matched expected 0 fails stored re-derivation 4/4 docs numbers Makefile snippet 5/5 live make boot-timeline-check verdictFAIL MAKE_EXIT2 (nonzero expected gate PASS not required) no tests skipped.
Issues: none
