# settings-live-theme v2 — behaviour under light mode restart persistence

Findings:
1. main.rs:35-36 light→PreferLight dark→PreferDark. Installed libadwaita GIR (/usr/share/gir-1.0/Adw-1.gir AdwColorScheme): PreferLight = light "unless system prefers dark", ForceLight/ForceDark "ignore system preference entirely" for app with separate switcher — exactly this Style row. On dark-preference system Light writes file + shell (bulba-shell:401-405 forces from same strings) goes light, but Settings stays dark on selection+restart. r7 S1 gate (r7.md:18 "live re-theme") unmet that environment; new test (:324-330) asserts enum only, cannot catch effective appearance. Implementer disclosure accurate; disclosure ≠ gate pass. "Prefer* per dispatch" justification not in written dispatch (settings-live-theme-prompts angle only).
2. Startup/persistence safe otherwise: :66 unwrap_or_default missing file "" → selection0 Auto + Default :67-68 no panic; unknown wildcard :33-38 Default (test :329), theme_selection:29 →0. set_selected (:67) before connect (:69) startup once no spurious write; handler writes "{mode}\n" (:75) before live apply (:76) preserves shell format + restart restore :66-68.
3. Minor pre-existing: :75 discards write_user result (let _), failed write still changes live while restart/shell keep old silently. Not introduced diff.

Agent: v2
Status: ISSUES
Evidence: cargo test -p bulba-settings --release exit0 2 passed (restores_saved_selections, maps_theme_modes_to_color_schemes); cargo fmt --check exit0; git diff main.rs 18+/0- existing test untouched one added none skipped/weakened; libadwaita semantics GIR ColorScheme/StyleManager; no headless GUI effective claim rests documented semantics + inspection.
Issues: 1. main.rs:35-36 PreferLight/PreferDark don't force: Light doesn't re-theme Settings under dark system pref, failing r7 S1; use ForceLight/ForceDark explicit + update enum test. 2. main.rs:75 swallowed write_user failure live/persist diverge silently (pre-existing secondary).
