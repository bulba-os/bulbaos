# store-installed-mark v2 — behaviour under failed install empty results fixture output

Findings:
- bulba-center:268-279 failed-install verified by inspection: click disables + subtitle Installing…; failure sets label Install (:276), subtitle bulb output (:277 stdout+stderr/spawn error run_bulb :40-48), set_sensitive(true) (:279). Retry possible.
- :272-274 success sets label Installed subtitle Installed. Already-installed parsed rows start :260-263 label Installed insensitive.
- Just-installed re-enable acceptable minor not contradiction: :279 restores unconditionally, just-installed enabled "Installed" re-click reinstalls, unlike parsed installed row (:262). Matches gate wave0-fix-prompts:72 "Install re-enabled on completion" + implementer disclosed spec; no plan text requires success stay insensitive. Semantic inconsistency only, no panic/wrong package (name captured real :267).
- Malformed/empty cannot panic: parse_search_line :69-74 parts.next()? twice no indexing/unwrap; loop :252-254 skips None. Empty/header yields count0 note "No matches" :285-289; search failure shows output :246-249 after list cleared :238-240. Tests :317-324 cover empty/whitespace/●-only/single-token/header.
- No tampering: only bulba-center/main.rs changed (+79/-7); GTK handler code-inspected not runtime (no Xvfb, disclosed).

Agent: v2
Status: PASS
Evidence: df 21G free; cargo test -p bulba-center --release de/ 3 passed/0 failed/0 ignored (installed_line, uninstalled_line, malformed_lines); cargo check -p bulba-center --release Finished exit0 no warnings; git diff --stat main.rs 1 file 79+/7-.
Issues: none
