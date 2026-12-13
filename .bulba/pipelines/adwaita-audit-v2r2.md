# adwaita-audit reverify v2 (post-fix2) — behaviour under false positives canonical exceptions

No blocking:
- adwaita-canon-audit.md:47,92,99 Banner restore correct not overcorrection Registry libadwaita-0.5.3 src/auto/mod.rs:34-36 gates Banner v1_3 Cargo.toml:91-93 chains v1_4=["v1_3","ffi/v1_4"] src/auto/banner.rs exists sys adw_banner_*×10 de/Cargo.lock:1471-1472 resolves0.5.3 all four scope apps pin v1_4 AlertDialog0 hits no dialog.rs no pub struct Dialog toast.rs/toast_overlay.rs present ungated AlertDialog/AdwDialog downgrades:46/:97 stand Toast sub-rows intact.
- :148,169 FP3 citation fix verified pinned installer blob (012be5f6…796 lines) PreferencesWindow::builder HEAD:289-293 HEAD:247-248 Advanced preferences-system-symbolic button.
- :158 (M3) accept :173 pinned-tree shorthand not ISSUES pinned settings blob 38079bdf… in no commit file since grown595→1158 lines (8794138 Bluetooth) :175 exists only drifted tree adwaita-audit-v2r.md:8 re-verified:173 against595-line pinned tree Rewriting:175 would encode drift.
- :167 installer Banner cite true working tree (de/bulba-installer/src/main.rs:461 adw::Banner::new) false pinned HEAD blob (HEAD:461 progress.set_child 0 Banner hits) Non-blocking sentence installer-fix pipeline cargo check -p bulba-installer --locked exits0.
- :99 "libadwaita 1.5+" stale Banner v1_3 (1.3+) Non-blocking because:165 states v1_3⊂v1_4 correctly one-line correction worth next touch.
- f2 "append162-170" off by one hunk +162,10 lines162-171.

Agent: v2
Status: PASS
Evidence: 16 checks PASS0 FAIL0 SKIP4 notes Registry Banner cfg/chaining/file/sys-x10 PASS AlertDialog0 Dialog-absent Toast-present PASS lock+4/4 manifest pins PASS report diff16+/6- hunks only47/92/99/131/144/148+append PASS markers PASS FP3 HEAD:289-293 vs247-248 PASS M1 5/4/3/3/2=17 PASS M2 226-227 #ff8a70x2+228 #180d02 PASS M5 pinned shell34a98ffb (b3be0a4)28 Box spacings{8x13,0x4,2x3,6x3,3x2,4,10,14} margin_top(56):572+:853 letter-spacing:27+:127 PASS M6:227-228 margins24+sites320=6 440=12 452=12 868=6 956=12 PASS cargo check --locked -p bulba-installer EXIT0 (Finished1m19s) PASS No tests run (audit task no test fixture touched).
Issues: none
