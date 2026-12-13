# wave0 final v2 — behaviour under missing hardware crash resume constraints

Findings none blocking. All 6 errata verified git history; HW-only flags spot-checked (r1,r2,r4,r5,r11,r17,r18,r19,r20=9 reports) explicit, no 0-builds report claims HW proof or post-fix current truth without errata cover.
- r2:46 vs :4,21,40 077ac20 removes both primary expect panics; abae4b2 parse_search_line+Installed/Install button+3 tests (grep -c #[test] commit=3). Labelled superseded accurate-at-report-time.
- r4:56 vs :4,31,40 6363492 sync_all+sync_dir+corrupt-bail test; recount 63/pkg9/repo16 exact errata. Narrow atomic_write correction stands sync_dir exists util.
- r5:56 vs :47 087bda5 honours uppercase MEM_SLEEP. NVK RTX5070 BLOCKED r5:51 gate real RTX boot+vulkaninfo+smoke.
- r19:46 vs :41 7336749 adds 5 codecs defconfig allowed-rates WP 50-alsa/51-bluetooth. All three superseded covered.
- r13:50 whitelist BR2_ENABLE_LOCALE_WHITELIST was :139 pre-7336749 now :144-145 (+5 defconfig :118-122) line-shift only substance unchanged labelled.
- r20:36 connector_connected udev:998 first-PREFERRED position(...).unwrap_or(0) pick inside; 077ac20 touched udev. Symbol errata accurate.
- HW intact: Secure Boot enroll BLOCKED r1:13 (no mokutil/efivar installer/scripts/overlay) r5:42 r18:28; VRR/tearing/HDR HW-only r20:26 gates:20-22; hold-R HW r11:14 r17:35 r18:28; r2:40-41 builds0+HW risks; r19:40 no builds/QEMU gates pending; r4:42 proven file:line vs QEMU gates separated.
- Errata commit 16f5f74 +5/-0 per file additions-only original unchanged. Unrelated split-systemd pre-existing out scope.

Agent: v2
Status: PASS
Evidence: git show --stat 077ac20/abae4b2/6363492/087bda5/7336749 exist contents match errata; diffs grep panic removal parse_search_line+3tests sync_all/sync_dir/corrupt MEM_SLEEP uppercase 5codecs+allowed+WP; recounts rust63(pkg9/repo16) center3@abae4b2 whitelist:144-145(was139) connector_connected udev:998 PREFERRED present; grep enroll/hold-R/VRR/NVK/HW-only 9 reports explicit; git show16f5f74 additions-only+5/-0x6. Tests 0 builds read-only docs/git 0 skipped/deleted.
Issues: none
