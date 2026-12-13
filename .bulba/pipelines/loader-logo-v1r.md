# loader-full-logo reverify v1 — claims against code tests tampering

No blocking. decoder.rs:5,90-93,101-104 MAX_PIXELS=3840*2160 enforced fit_rect (over-cap (0,0,0,0)) + scale_pixels (over-cap empty); main.rs:111-114,130-135 zero rect → draw_embedded_logo Err → unchanged band fallback (diff fallback context unchanged). Single definitions decoder.rs:26,66,97; main.rs:23,28 mod+import no #[cfg(test)]/duplicate helpers remain. tests/decoder.rs:1-3 include-pattern (extern crate alloc; include!("../src/decoder.rs") mirroring tests/logic.rs:1-4 #[path]) 16 tests every claim: len<54/magic (77-89), header<40 (91-99), planes (101-109), bpp (111-119), compression (121-129), width<=0 incl INT_MIN (131-139), height0/INT_MIN/INT_MAX (141-149), huge width (151-157), offset UINT_MAX/beyond/truncated (159-173), padding (47-60), top-down (62-75), cap boundary==MAX + over-cap fit+scale (183-188,206-216), real asset 1280x660 (218-225). No tampering: git diff HEAD '*test*' empty tracked, diff Cargo.toml/logic.rs/tests/logic.rs =0 bytes, no ignore/should_panic/assert-true either test; assertions exact (pixel vecs fit tuples cap len) superset old 6 decoder tests loader-logo-v2.md:5.

Agent: v1
Status: PASS
Evidence: cargo test boot/bulba-boot/ exit0 decoder16+logic8=24 passed/0 failed/0 ignored; cargo build --locked --target x86_64-unknown-uefi --release --features bin exit0 EFI2585088; clippy --all-targets -D warnings exit0; fmt --check exit0; git diff --name-only HEAD excludes Cargo.toml (specific diff 0 bytes); df73G avail.
Issues: none
