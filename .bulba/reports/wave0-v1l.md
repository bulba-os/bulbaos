# wave0 last v1 (general) — claims against code tests tampering

Findings no breaks. r1 closed logic.rs:4 MENU_TIMEOUT_MS=1_200 = README:9 "1.2 seconds (1200 ms)", 4f90595 diff five seconds→1.2s. r11 closed main.rs:106 draw_logo :111 draw_embedded_logo(...).is_ok() returns first :124 BltPixel::new(255,140,0) only after black-fill fallback. r13 closed bulba-center/main.rs:300,308,316 #[test]×3 HEAD and abae4b2. r4 closed recount 58(pkg6/repo14)@4b0ca0a 60(6/16)@6363492^ 63(9/16)@6363492+HEAD. Append-only 2751914 numstat5/0 each r1/r11/r13/r4 deletions=0. Spot still-current ls-tree HEAD .github=0 (r6), HEAD recipe.toml43/31927B (r22), udev.rs:998 fn connector_connected (r20).

Agent: v1
Status: PASS
Evidence: HEAD4ba26cc; git show --numstat2751914 5/0×4 deletions0 PASS; git diff HEAD --numstat scoped empty committed; grep/sed PASS4/4 errata (r1:31 r11:24 r13:53 r4:59); git grep -c '#[test]' <rev> rust/src/ recount PASS; spot3/3 PASS; builds/tests0 run read-only 0 fail/skipped.
Issues: none
