# settings-live-theme reverify v1 — claims against code tests tampering

- main.rs:35-37 mapping grep verified: "light"=>ForceLight, "dark"=>ForceDark, _=>Default (auto+unknown). No PreferLight/PreferDark anywhere file.
- :75-79 handler: live scheme only inside if write_user(...) bool (:8); else exactly eprintln!("bulba-settings: failed to write theme {mode}") no scheme change. File format "{mode}\n" (:75) + startup apply (:68) preserved.
- Tamper audit vs HEAD: git diff HEAD main.rs zero removed/altered assertions additions only. assert_eq! 8 (HEAD) → 12 (worktree), delta new maps_theme_modes_to_color_schemes (:327-332) 4 exact assertions auto->Default light->ForceLight dark->ForceDark broken->Default. No #[ignore]/xfail/skip. restores_saved_selections untouched. Prefer*->Force* intermediate f1 report not visible vs HEAD (never committed); current exact, test can fail wrong mapping.

Agent: v1
Status: PASS
Evidence: git diff HEAD main.rs exit0 (23 lines additions only tests); grep mapping :35-37,329-332; cargo test -p bulba-settings --release exit0 2 passed (restores_saved_selections, maps_theme_modes_to_color_schemes); cargo fmt --check -p bulba-settings exit0, rustfmt --check main.rs exit0 (workspace fmt de/ exit1 only untouched bulba-center/bulba-splash outside diff).
Issues: none
