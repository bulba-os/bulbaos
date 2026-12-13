# bulba-launcher fix f1 (general) — implementer report

All four verifier issues fixed de/bulba-launcher/src/main.rs only No Cargo.toml change needed (stdlib only).
- Exec parsing spec tokenization (double quotes group \" \\ \$ \` unescaped inside quotes) full field-code expansion %% dropped %f/%F/%u/%U %i to --icon <Icon> (standalone only per two-argument definition) %c to Name %k to desktop file path For embedded codes --file=%f spec says field codes inside arguments forbidden ("Field codes must not be used inside a quoted argument... %F and %U may only be used as separate arguments") chosen GLib-compatible behavior expand in place keep argument if nonempty (--file=) drop if empty.
- XDG precedence marks id seen before parsing higher-priority NoDisplay/non-Application file masks same id lower each entry stores resolved path launch DesktopAppInfo::from_filename exact path not id re-lookup.
- Launch returns Result failures print stderr show footer label window stays open (Esc dismisses).
- Terminal=true resolves $TERMINAL then foot then x-terminal-emulator none exists launch error path reports.
Agent: f1
Status: PASS
Evidence: cargo test -p bulba-launcher7 passed0 failed0 ignored (3 before4 added exec test replaced) cargo test --workspace167 passed0 failed0 ignored19 binaries cargo fmt -p bulba-launcher -- --check clean Xvfb error-state screenshot /tmp/opencode/launcher-f1-error-cairo.png640x460 stderr bulba-launcher: failed to launch Broken App: /nonexistent/bulba-broken-binary: No such file or directory (os error 2) pixel check all247 error-colored (#FF938C) pixels bottom80px footer0 top region.
Report Files de/bulba-launcher/src/main.rs (+323/-43 tests included) Tests added spec parser table v2 probe string terminal resolution launch error path XDG shadowing fixture Risks %i embedded argument expands nothing (invalid per spec documented) outside-quote backslash shell parsing rather explicit spec rule command_in_path checks is_file not executable bit non-executable PATH hit surfaces launch error rather than skipped Other modified files shared tree not mine untouched.
