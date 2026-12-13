# adwaita-shell-fix fix f1 (general) — implementer report

app_icon fallback chain implemented de/bulba-shell/src/main.rs only (import Path:6 IconChoice/icon_choice:918-946 app_icon rewrite:948-974 table test icon_choice_fallback_chain mod tests) No git ops branch develop disk45G Other dirty files git status pre-date task (prior stages) edits only main.rs.
Chain in app_icon split Icon= into abs-path (leading /) or themed slot icon_choice tries file probe first (Path::is_file()+gdk::Texture::from_filename().is_ok():959 catches missing/corrupt/non-image before widget) then themed probe (gdk::Display::default()+gtk::IconTheme::for_display(&d).has_icon(name):962-963 no display→false) then symbolic_icon("application-x-executable-symbolic",size):969 Image::from_file (:966) now reachable only past passing probe callers unchanged16(:1066)24(:1200).
Test table (injected closure probes) absent Icon=→Symbolic abs exists→File abs missing→Themed abs corrupt (probe fail)→Themed abs missing+themed unknown→Symbolic themed unknown→Symbolic themed known→Themed Red first (undeclared fn/type) then green.

Agent: f1
Status: PASS
Evidence: cargo test -p bulba-shell7 passed0 failed0 ignored (baseline6+icon_choice_fallback_chain) cargo test --workspace (de/) exit0 all suites ok bulba-shell clean (pre-existing warnings only bulba-splash/bulba-comp) cargo build -p bulba-shell exit0 no warnings grep from_file main.rs single hit:966 inside probe-guarded File arm no unconditional call remains.
Report Design note one Icon= value exactly one slot so production abs failure falls through symbolic abs→themed branch pure fn covered table test (no second name exists .desktop data) Texture probe decodes image per icon build same decode from_file performed before GUI rendering untested (no Wayland compositor here) decision logic fully unit-tested.
