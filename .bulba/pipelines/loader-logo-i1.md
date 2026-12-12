# loader-full-logo i1 — implementer report

Files changed (strict partition only):
- boot/bulba-boot/src/main.rs (+235/-4): LOGO_BMP = include_bytes!("../../../assets/boot-splash.bmp") (verified resolves, BMP bytes in built EFI at offset 38622); pure decode_bmp24/fit_rect/scale_pixels (no UEFI types) + #[cfg(test)] tests; draw_logo now tries draw_embedded_logo first (black fill, then BltOp::BufferToVideo/BltRegion::Full of full scaled frame incl. black pixels, centred, aspect-preserved integer fit, nearest-neighbour) and falls back to exact previous black+orange-band code on any decode/GOP failure. Order in run() unchanged: prepare_console → draw_logo → scan. discover_entries, hold-R, timeout values untouched (diff hunks only imports, const, draw_logo area, EOF tests).
- boot/bulba-boot/README.md: banner text → embedded logo + fallback; "five seconds" → "1.2 seconds (1200 ms)" (2 places, matches logic.rs:4 MENU_TIMEOUT_MS=1200).

Commands (in boot/bulba-boot/; --manifest-path from repo root fails pre-existing E0514 relative .cargo/rustc wrapper):
- cargo test → 8 passed; 0 failed (actual repo count 8, not 11 as prompt stated; baseline also 8)
- External decoder harness (pure fns + in-repo #[cfg(test)] tests extracted verbatim /tmp/opencode/logo_harness.rs, rustc --edition 2024 --test): first 4 passed; 2 failed (test-helper bug sentinel leaked compression field), fixed helper, rerun 6 passed; 0 failed incl. real-asset decode 1280x660 test
- cargo build --locked --target x86_64-unknown-uefi --release --features bin → PASS (EFI 2,584,576 bytes; uefi target installed pinned 1.100.0)
- cargo clippy --all-targets -- -D warnings → PASS; clippy --target x86_64-unknown-uefi --features bin → FAIL E0463 can't find crate for core (clippy-driver/toolchain env, not code; release build typechecks same target); cargo fmt --check → 0
- Disk df 21 GiB avail before/after (>15 guard OK)

Decoder limits: BM magic, header ≥40, width>0, height≠0 (abs; negative=top-down), planes=1, bpp=24, compression=0 BI_RGB only, data-offset from header (asset 138/V5), 4-byte row padding, checked length/overflow arithmetic; else None → orange-band fallback. Peak alloc 1920x1080 ≈ decode 2.5MB + scaled RGB 5.7MB + BltPixel 7.6MB transient.
Risks: HW first-frame proof deferred (no QEMU/HW; GOP BufferToVideo black acceptance + visible logo unverified). In-repo #[cfg(test)] decode tests NOT run by cargo test because [[bin]] test=false + required-features=["bin"] Cargo.toml outside strict partition; verified externally. Deliberately not done: wiring tests into Cargo/moving decoder to logic.rs (needs partition lift manager decision), QEMU screendump proof.

Agent: i1
Status: PASS
Evidence: cargo test 8 passed/0 failed/0 skipped; external decode tests 6 passed/0 failed (incl real 1280x660); uefi release build PASS EFI 2584576 bytes embedded BMP verified; host clippy PASS, uefi clippy E0463 env fail; fmt 0; disk 21 GiB avail.
Report: main.rs draw_logo draws embedded Bulba logo via GOP BufferToVideo first frame after prepare_console (draw-before-scan preserved), centred/aspect full frame incl black pixels, exact orange-band fallback failure; timeout/menu/hold-R untouched; README timeout 1200ms. Risks HW frame deferred, in-repo tests unwired Cargo test=false outside partition follow-up manager, uefi clippy env fail.
