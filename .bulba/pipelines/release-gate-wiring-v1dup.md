# release-gate-wiring v1 (duplicate dispatch archive) — claims against code tests tampering

Duplicate verifier; pipeline already closed on prior v1 PASS. Consistent verdict.
- Makefile:68-71 check order make -n check exit0 sh -n scripts/*.sh test/*.sh → py_compile test/*.py → $(MAKE) boot-timeline-check verdict logic only unchanged Makefile:74 (byte-identical HEAD:62 PASS-only exit0) no duplication test/test-uefi (worktree Makefile:57-62) identical HEAD:54-59 diff no +/- lines cargo/e2e/uefi-install/boot-timeline recipes Budget table docs:482-484 verified pre-run report.json matched cited UEFI run (sha3a236199…f213 2026-12-13T08:04:23Z 2.763-2.637=0.126s ended90.117s no desktop anchor FAIL) standard numbers appendix docs:318-320 (0.185s getty10.906s/shell11.055s ≥3.257s) earlier UEFI:303 (0.147s) installed row:484 NOT MEASURED no faked number Own make check (1 attempt) overwrote report.json jittered same-ISO run (08:08:11Z first-logo0.195s still<1.0s FAIL) expected not discrepancy Patch-audit hunk excluded scope.

Agent: v1 (duplicate)
Status: PASS
Evidence: make -n check exit0 expansion order syntax→py_compile→make boot-timeline-check recipe verbatim make check attempt1/1 shell syntax ok py_compile ok (test/*.py=3 sh=17) boot-timeline356 frames GATE FAIL (true_gap_band=(78.536,None)) verdict=FAIL MAKE-CHECK-EXIT=2 red-today correct report.json pre-run sha/anchors as above ISO sha256sum matches Tamper diff grep test recipes empty.
Issues: none
