# boot-loader-ux v1 (retry) — claims against code tests tampering

Every claim checks HEAD664f9d2 Fully fresh UEFI build (empty temp target dir) reproduces exact reported artifact size.
No defects Claim-by-claim HEAD664f9d2 (clean tree scoped files unrelated dirty elsewhere do not touch crate):
- logic.rs:121-126 progress_for_phase pure const fn Loading→0 Loaded→100.
- main.rs:150-155 splash draws0% frame main.rs:498-499 draws100% right before start_image main.rs:502-505 unloads redraws0 failure blt_progress (main.rs:195-212) exactly one Blt per frame at0 only track at100 only fill.
- logic.rs:3,7,10 MENU_TIMEOUT_MS=1600>HOLD_MS=1500 compile-time assert! behavioral test menu_timeout_outlasts_the_recovery_hold_window fails if loop ends before hold completes.
- main.rs:402-405 title centered DarkGray main.rs:446 footer claimed string render_menu only visible paths (main.rs:250-253,309-321) title/footer appear only menu visible Minor observation footer Color::White (main.rs:444) not dim i1 report only claims title dim no repo spec dim footer.
- logic.rs:173-208 parses last +N[-M] before .efi checked arithmetic (overflow→not counted) bad=tries_left==0 (:149) pick_entry (:158-168) skips bad non-recovery falls back recovery all bad preselects default main.rs:70-72 both hold-R (main.rs:339-346) RECOVERY scan code (:351-355) route pick_entry(entries,true).
- Tests tests/logic.rs diff vs900efd3 one rustfmt-only reformat (identical assertions)+5 new tests real value assertions no test deleted renamed ignored weakened no #[ignore]/todo! crate tests/decoder.rs untouched (16 before/after) Baseline10+16=26 HEAD15+16=31.
- decoder.rs untouched git diff900efd3 664f9d2 -- boot/bulba-boot/src/decoder.rs empty commit touches only three scoped files.

Agent: v1
Status: PASS
Evidence: cargo test --manifest-path boot/bulba-boot/Cargo.toml decoder16 logic15 total31 passed/0 failed/0 ignored cargo build --locked --target x86_64-unknown-uefi --release --features bin exit0 bulba-boot.efi=2,588,160B reproduced fresh CARGO_TARGET_DIR13.30s Parent-commit counts10 logic+16 decoder=26 Note system rustc lacks uefi target std build requires rustup1.100.0 toolchain first PATH (i1 stated) first attempt failure environmental not code defect.
Issues: none
