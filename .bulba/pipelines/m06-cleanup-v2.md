# m06-splash-cleanup v2 — behaviour under retired splash still referenced build

- main:213-239 parse_progress trims parses f32 rejects non-finite (is_finite filter) clamps0..=100 merged_progress re-filters/re-clamps reading takes max(current,reading) when reading exists keeps clamped current when reading None No regression path found.
- main:295-310 render path filled derives only from progress (unwrap_or(0) when None) started.elapsed() appears only loop condition:301 No elapsed-based fill remains (crate-wide grep elapsed hits:17 doc :109/:116 card-wait deadline :295/:301 hard cap).
- main:296,301 hard cap retained Duration::from_secs(20) while started.elapsed()<duration progress value never feeds exit condition (only other exit session_started() break:347-349) Exit works independent progress-file state code inspection.
- Probe matrix (real files via read_progress_from+merged_progress /tmp copy only) missing/empty/garbage/NaN/inf/-infinity files→None from None stay None (never-valid→static zero fill) Negative (-20,-5)→Some(0.0) >100 (150,250,100.1)→Some(100.0) Regressing90→30 keeps90 garbage/missing/NaN/inf after valid keep last (90) Valid stages10/30/60/90/100 monotonic through both string parse+real files Raw Some(NaN/±inf) merged values also rejected.
- Original crate untouched probes probe tests only /tmp/opencode/v2probe/... copy (grep v2_probe original=0) git status only i1's own M de/bulba-splash/src/main.rs.

Agent: v2
Status: PASS
Evidence: RUSTC_WRAPPER= cargo test /tmp copy bulba-splash (+5 probe tests file-state matrix via real temp files)9 passed0 failed0 ignored (4 original incl parse/clamp/monotonic/missing+5 probe never-valid-stays-None clamp-negative/>100 once-valid-never-regress-garbage-keeps-last valid-stages-monotonic file-states-matrix) Grep elapsed|as_secs|Instant::now|from_secs(20)|6.0 original crate only hard-cap/loop-condition+card-wait sites no fill computation Code-read:295-310 confirms None→filled=0 static no fabricated %.
Issues: none
