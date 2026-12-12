# loader-full-logo fix f1 — implementer report

Files: boot/bulba-boot/src/decoder.rs (new pure pub(crate) decode/fit/scale + MAX_PIXELS=3840*2160 cap: over-cap fit_rect → zero rect → existing draw_embedded_logo Err → orange-band fallback, scale_pixels → empty; clippy div_ceil equivalent), boot/bulba-boot/src/main.rs (mod decoder; use decoder::{decode_bmp24, fit_rect, scale_pixels}; helpers + old #[cfg(test)] block deleted, draw/fallback unchanged), boot/bulba-boot/tests/decoder.rs (new include!("../src/decoder.rs") 16 tests incl len<54/magic/header<40/planes/bpp/compression/width<=0/height0+INT_MIN+INT_MAX/huge width/offset UINT_MAX+beyond+truncated/padding/top-down, cap boundary+over-cap, real asset 1280x660). Cargo.toml untouched (test autodiscovery works).
Commands (boot/bulba-boot/): red cargo test --test decoder → fail couldn't find tests/../src/decoder.rs exit101; cargo test → decoder16 passed logic8 passed 0 failed/ignored; cargo build --locked --target x86_64-unknown-uefi --release --features bin PASS EFI 2585088 bytes; cargo clippy --all-targets -- -D warnings PASS (after 3 lint fixes test helper/div_ceil); cargo fmt --check exit0. Disk before/after 73G avail (>15 guard).
Risks HW/QEMU first-frame GOP still deferred inherited unchanged. Deliberately not done Cargo.toml edit git op tick.

Agent: f1
Status: PASS
Evidence: cargo test decoder16 + logic8 =24 passed/0 failed/0 ignored; uefi release build PASS EFI2585088; host clippy --all-targets -D warnings PASS; fmt --check exit0; df73G.
Report: Decoder extracted src/decoder.rs pub(crate) identical behaviour orange-band fallback; wired host tests all malformed branches + real 1280x660; dest pixel cap 3840*2160 fit/scale over-cap tests. Risk HW frame unverified Cargo.toml untouched.
