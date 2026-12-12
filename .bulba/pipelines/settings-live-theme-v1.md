# settings-live-theme v1 — claims against code tests tampering

No findings. Verified: bulba-settings:33-39 maps light→PreferLight dark→PreferDark auto/unknown→Default; :68 applies saved at startup (page built unconditional :273); :75-76 writes "{mode}\n" then applies live; write_user (:8-23) untouched diff; shell consumer bulba-shell:401-418 same "light"/"dark" strings auto fallthrough, empty diff vs HEAD. Test diff additions only (+18/-0), existing restores_saved_selections unchanged, new maps_theme_modes_to_color_schemes asserts exact values.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-settings --release (de/) exit0: 2 passed/0 failed/0 ignored; cargo fmt --check -p bulba-settings exit0; git diff HEAD --numstat bulba-settings/main.rs 18+/0-; git diff HEAD bulba-shell/main.rs empty.
Issues: none
