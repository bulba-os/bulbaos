# loader-full-logo reverify v2 — behaviour under missing GOP keypress timeout hang

- Malformed branches decoder.rs:26-48 covered in-repo tests/decoder.rs: header<40 (:31) decode_rejects_header_smaller_than_40 (0,12,39); planes≠1 (:39) planes_not_one (0,2); bpp≠24 (:39) bpp_not_24 (0,8,32); compression≠BI_RGB (:39) (1,3); width≤0 (:36) non_positive_width (0,−1,i32::MIN) + huge_width i32::MAX; height0/INT_MIN/INT_MAX (:36,43 unsigned_abs) zero_int_min_and_huge_height no panic INT_MIN; offset overflow/beyond (:30,44-46 checked) offset_beyond_input_and_truncated_rows offsets u32::MAX,10000,55 + truncated len−1,len/2; padding (:44) bottom_up_honours_row_padding helper 0xEE tests:11-13; top-down (:50-52) decode_top_down_bmp24; extras short_input_and_bad_magic, real_asset_decodes_1280x660.
- Over-cap chain reading correct: fit_rect (0,0,0,0) over MAX_PIXELS=3840*2160 (decoder:5,90-93 boundary exact allowed, 7680×4320+8000×8000 rejected fit_rect_rejects_destination_over_pixel_cap), zero rect Err(UNSUPPORTED) main:132-135 → band fallback main:111-127. scale_pixels over-cap/overflow empty (:101-104) scale_pixels_rejects_destination_over_pixel_cap (3841×2160,7680×4320 empty exact cap full).
- GOP-fail fallback unchanged: git diff main.rs previous black+band unchanged context, only embedded-logo early prepended (main:111-113); GOP acquisition failure propagation (:107-108) ignored result call site (:61) untouched.
- No HW claim: grep src qemu/hardware/first-frame-verified 0; f1 defers HW/QEMU.
- No tampering: tests/decoder.rs new untracked, tests/logic.rs unmodified, no #[ignore]/skip/xfail.

Agent: v2
Status: PASS
Evidence: cargo test boot/bulba-boot fresh exit0 decoder16 passed logic8 passed total24/0/0 matching expected24. Plus git status/diff main.rs + greps above.
Issues: none
