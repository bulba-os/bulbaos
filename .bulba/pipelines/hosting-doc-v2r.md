# hosting-doc reverify v2 — behaviour under stale numbers quota trigger misread

Findings none blocking v2 angle. HOSTING:67 no longer asserts download count; fresh live API counts diverged (iso1 uefi0) removed claim would stale, sizes still match. HOSTING:71-72 sizes, 18+26 DECISION NEEDED, 78-83 org-tier assumed+step, 135-139 triggers unchanged HEAD vs work. Scoped git diff HEAD HOSTING 1 file 1+/1- line67 only matching hosting-doc-f1.md:3-7; whole-tree dirtiness boot/de/scripts/test unrelated concurrent doesn't alter HOSTING.

Agent: v2
Status: PASS
Evidence: git diff HEAD HOSTING 1+/1- only line67 removed ", download count 0 each"; grep download count/download_count/"0 each" exit1 0 hits each; marker grep (DECISION NEEDED, Free-for-org, sizes, triggers, LFS quota) HEAD vs work IDENTICAL 17/17; live curl api v0.2.0 HTTP200 sizes 1636366336/1824927744 (2/2 match HOSTING:71-72 + state:28-31) download_count 1/0 proving volatility; df73G. Tests 0 doc-only v2 no test files scoped diff.
Issues: none
