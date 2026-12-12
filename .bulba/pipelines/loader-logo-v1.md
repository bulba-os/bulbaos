# loader-full-logo v1 — claims against code tests tampering

No blocking. logic.rs + tests/ diff vs HEAD empty (0 bytes); no test deleted/skipped/weakened. Order main.rs:56-60 prepare_console→draw_logo→discover_entries. Fallback :209-225 exact HEAD black+orange band (255,140,0 width/3 clamp1..480 height/20 clamp1..40) on decode/GOP fail. Diff hunks only imports LOGO_BMP const helpers/draw_logo EOF tests; timeout/holdR/discover untouched MENU_TIMEOUT_MS=1200 logic.rs:4 README 1200ms README:9,73.

Agent: v1
Status: PASS
Evidence: cargo test boot/bulba-boot/ 8 passed/0 failed/0 ignored; cargo test --manifest-path from root reproduces pre-existing E0514; rustc --edition 2024 --test /tmp/opencode/logo_harness.rs 6 passed/0 failed (incl real 1280x660) core verbatim main.rs; no UEFI rebuild existing binary python BMP offset 38622 (1280x660 data138) both build/.../bulba_boot.efi 2584576 bytes + packaged bulba-boot.efi 2586816; git diff HEAD main.rs+README 2 files 237+/4-.
Issues: none
