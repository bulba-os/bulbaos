# wave0 final v2 (general retry) — behaviour under missing hardware crash resume constraints

1. Round-2 errata correct. r1:33 r11:26 vs 4f90595 git show --stat exit0 (README+main+decoder); HEAD logic:4 MENU_TIMEOUT_MS=1_200 README:9 "1.2 seconds (1200 ms)" main:106 draw_logo :111 draw_embedded_logo first/return :124 BltPixel(255,140,0) fallback only. Timeout-drift + orange-band-only labelled superseded accurate-at-report-time.
2. r13:55 vs abae4b2 stat exit0 (bulba-center/main only) diff +3 #[test]; HEAD center:300,308,316 count3. Center-0 superseded.
3. r4:61 attribution git grep #[test] <rev> rust/src/: 58(pkg6/repo14)@4b0ca0a 60(pkg6/repo16)@6363492^ 63(pkg9/repo16)@6363492+HEAD2575a05; 6363492 sync_all+sync_dir+corrupt bail (unwrap_or_default removed). 58→60 before 6363492 alone 60→63. Errata 2751914 +5/-0 each r1/r11/r13/r4.
4. HW intact: NVK RTX BLOCKED r5:51; enroll BLOCKED r1:13,22; VRR/tearing/HDR HW-only/blocked r20:26 gates:20-22 r9:23-24; hold-R HW/BLOCKED r1:15,21 r17:35 r18:28 r11:14.
5. ISSUE uncovered superseded presented current no errata (accurate pre-fix 01:26-01:33 false HEAD same class r1/r11/r13 pre-round2): r8:8 "UEFI logo orange rect main:112" (HEAD embedded first:111 orange fallback:124 grep Errata r8=none); r17:7 "draw_logo (:101-119) black fill + orange band First frame ~95% black" (r17:3 correction unrelated 2.709s only); r12:30 Evidence "center0" tests (HEAD3 no errata); r18:3 "README says 5s" (HEAD README:9 1.2s no errata). Contradicts PASS reading wave0-v2f:3 "no post-fix current truth without errata" exhaustive grep.

Agent: v2
Status: ISSUES
Evidence: read-only light HEAD2575a05 0 builds/tests/QEMU 0 skipped/deleted; git show --stat 4f90595/abae4b2/6363492/4b0ca0a 4/4 exit0 content greps match errata; git grep counts 58@4b0ca0a 60@6363492^ 63@6363492 63@HEAD splits exact; round-2 errata grep4/4; errata2751914 +5/-0x4; HW greps5/5 intact; uncovered-mention grep4 files fail (r8,r12,r17,r18).
Issues: 1. r8:8 r17:7 orange-band-only draw_logo superseded 4f90595 no errata either. 2. r12:30 center0 superseded abae4b2 HEAD3 no errata. 3. r18:3 README-says-5s superseded 4f90595 HEAD README1.2s no errata.
