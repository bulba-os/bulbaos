# i18n-lib-ideal reverify v2 (post-CLDR-fix) — behaviour

No findings Post-fix hr/he/tr/vi tables match CLDR50 chart all11 boundary values 33-locale sweep fully consistent each locale declared suffix set.
Agent: v2
Status: PASS
Evidence: git diff 551d8ff -- de/bulba-i18n/src/lib.rs empty sha256 HEAD and 551d8ff copies both 72831e5c551c9e273e62776ffbd74b02ac93d8b844da3fa6c3cb364b2c593e9f cargo test -p bulba-i18n26 passed0 failed0 ignored0 filtered (doc-tests0) clippy exit0 fmt exit0 /tmp probe linked compiled lib sweep33 locales x n=0..=200000 (6,600,033 samples)0 emitted categories outside required_plural_suffixes every required suffix reachable (es/it/fr/pt many only n=1,000,000) u64::MAX+i32::MAX boundaries no panic no float/fraction casts (integer u64 API only) CLDR50 chart values hr/he/tr/vi at0,1,2,3,5,10,11,21,100,101,111 all match new expected table (he one i=1/v=0 two i=2/v=0 tr one n=1 vi one i=0 or n=1 hr one i%10=1 and i%100!=11 few i%10=2..4 and i%100!=12..14) format_checked all4 error variants exact byte positions plus valid and no-resubstitution cases pass RTL/bidi12 locale cases plus FSI/PDI wrapper pass fallback chains zh-Hant-TW/pt_BR.UTF-8/C.UTF-8/en child-overrides-parent merge pass malformed catalog lines skipped without panic Probe result PASS0 failures.
Issues: none
