# boot-timeline reverify v2 — behaviour under loader variance serial anchor drift cadence

1 Anchoring fixed boot-timeline:93,378-394 prefers grub_entry>firmware_starting stored070831 recomputes first_logo3.237 after grub_entry3.052 pre_loader_logo_like{count3 first2.497 last2.997} (TianoCore docs:318) not labelled first_logo UEFI gate2.476 after firmware_starting2.329 pre0.
2 Open-ended fixed :426-446,478-483 upper=None never PASS synthetic open@lower0.500 INCONCLUSIVE open@0.250 INCONCLUSIVE open@1.0 FAIL. Span vs lower-bound distinct :614 docs:305,320 (070831 observed span3.007 lower-bound interval3.257).
3 Bounded band fixed :36-46,478-483 FAIL iff span>gate PASS iff upper≤gate else INCONCLUSIVE disclosed docs:272-279 synthetic span0.25/upper0.75 INCONCLUSIVE upper==0.5 PASS span==gate INCONCLUSIVE.
4 Detector fixed :91-94,119-124,506-521 text band2..99/black≥0.80 plus changed-signature logo_like identical repeats skipped synthetic identical-repeat0 changed Plymouth[1] uniq81/90/99 black≥0.80 counted uniq90/black0.79 other_nonblack not counted boundary (:94,162,516-519 docs:260-268). Stored standard recomputes text5 indices[33-37] gate text0 identical sample signatures.
5 Guest-exit/Makefile fixed :337-344,494-504,700-705 report verdict=GUEST_EXITED measured_verdict preserved exit2 synthetic guest probes preserve INCONCLUSIVE+FAIL. Makefile:51 consumer exit0 only PASS nonzero FAIL/INCONCLUSIVE/GUEST_EXITED.

Agent: v2
Status: PASS
Evidence: py_compile OK PYTHONDONTWRITEBYTECODE=1 python3 /tmp/opencode/v2_probe.py recomputed stored070831 (51 frames signatures present PPMs deleted frames_kept=False)/gate/070040/065901 current summarize matching docs (070831 text5 gate text0 old-run bands) +22/22 synthetic PASS 0 fail 0 skip no QEMU rerun sample-PNG _analyze_ppm_full stored samples corroborated anchor/Plymouth signature change identical gate-logo repeats Makefile logic probe5/5 (PASS→0 FAIL/INCONCLUSIVE→1 GUEST_EXITED+harness2→2) stored FAIL reports→rc1 same snippet make -n boot-timeline-check confirmed line51 consumer.
Issues: none
