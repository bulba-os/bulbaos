# m06-splash-cleanup v1 — claims against code tests tampering

- main:301 only remaining elapsed() use while started.elapsed()<duration 20s hard cap:296 exit-only HEAD fake former:252 (started.elapsed().as_secs_f32()/6.0) deleted Grep 6\.0|as_secs_f32|/ 6 current file no matches Only division new progress path legitimate scaling p/100.0:305.
- main:213-219 body-identical comp splash.rs:87-93 trim() parse::<f32>() filter(is_finite) clamp(0.0,100.0) read_progress_from:221-223 mirrors comp read_progress splash.rs:95-97 via .ok()?.
- main:231-239 merged_progress finite readings clamp max with current lower readings never regress None (missing/garbage) preserves current clamped never-valid stays None :304-306 maps None zero fill (static bar no fabricated percent).
- Polling :302 calls read_progress() top loop :350 sleeps Duration::from_millis(50) Missing file returns None via read_to_string(...).ok()? :222 no panic path.
- Top doc comment:3-6 states retired fallback bulba-comp owning critical path :13-17 states 10->30->60->90->100 stages contract /run/bulba/splash-progress clamp0..=100 never regresses missing/garbage indeterminate.
- Diff scope file vs HEAD 1 file changed100 insertions2 deletions hunks touch only doc comment PROGRESS_PATH const three new helpers loop progress lines appended tests Renderer symbols (Canvas blit_scaled rounded_bar dumb-buffer/CRTC setup) no changed lines.
- Tamper check original splash_frame_matches_asset test unchanged additions:394-437 cover parse clamp/garbage/NaN/inf monotonic including regression-ignored missing-ignored full10/30/60/90/100 stage sequence missing-file-reads-None No test deleted weakened skipped.

Agent: v1
Status: PASS
Evidence: RUSTC_WRAPPER= cargo test -p bulba-splash exit0 4 passed/0 failed/0 ignored (2 pre-existing forget-on-Copy warnings) grep 6\.0|as_secs_f32|/ 6 no matches elapsed only:17(doc)+:301(hard-cap exit) git diff --shortstat HEAD -- de/bulba-splash/src/main.rs=100 insertions2 deletions.
Issues: none
