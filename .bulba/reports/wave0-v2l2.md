# wave0 final2 v2 (general) — behaviour under missing hardware crash resume constraints

No breaks.
- r8:29 round-3 errata correctly labels line8 orange-rect superseded 4f90595 accurate report-time; HEAD main:111 embedded first :124 BltPixel(255,140,0) fallback only verified fresh.
- r17:44 labels line7 black-fill/orange-band/~95%black superseded 4f90595 same HEAD refs; line3 2.709s correction unrelated/unchanged stated.
- r12:35 labels line30 center0 superseded abae4b2; HEAD center:300,308,316 three #[test] fresh.
- r18:37 labels line3 README-5s superseded 4f90595; HEAD README:9 1.2s matches logic:4 MENU_TIMEOUT_MS=1_200 fresh.
- HW intact: NVK RTX BLOCKED r5:51; enroll BLOCKED r1:13,22; VRR/tearing/HDR HW-only/blocked r20:9,22,26 r9:23-27; hold-R BLOCKED/HW-only r1:15,21,23 r17:35 r18:28.
- Grep sweep superseded phrases .md reports: every primary-report original hit has same-file superseding errata (r1:33 r11:26 r13:55 r2:46 plus round-3 r8/r12/r17/r18); remaining verifier-report mentions label stale/superseded/closed in-file, prompt .txt embeds headed "claims to verify, not truth" (wave0-verify-final2-prompts:15,46), none presents orange-band/center0/README-5s current HEAD truth after errata.

Agent: v2
Status: PASS
Evidence: git show --stat 4f90595 exit0 abae4b2 exit0 (2/2); git rev-parse --verify both exit0 (2/2); fresh HEAD reads main:106-128 README:9 logic:4 center:300,308,316 match errata (4/4); round-3 grep1 each r8/r12/r17/r18 (4/4); python sweep r*.md+wave*.md superseded phrases + HW BLOCKED/HW-only greps (0 uncovered primary hits 0 fail); builds/tests0 skipped0 invoked.
Issues: none
