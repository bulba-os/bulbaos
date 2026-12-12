# oobe-error-placement v2 — behaviour under validation error focus rebuild loss

Findings behaviour only:
- main.rs:191,216-218 + :277-285 root spacing 24px, welcome feedback box appended even when only child hidden error label (:242-248) invisible. Disclosed extra 24px gap welcome only; account swaps error+status into feedback (:823-831) where status already visible root child, no comparable gap. Severity LOW non-blocking: body vexpand/fill (:210-214) gap shrinks body 24px not push actions off-screen/overlap. Screenshot deferred per instructions.
- Validation unchanged: welcome sets error text/visible returns no navigate failure, hides success (:305-319); account same (:844-855). No focus call added/removed; only grab_focus Wi-Fi password dialog :731 untouched. Focus on activated button pre-existing not regression.
- Language rebuild loss pre-existing unchanged: rebuild recreates pages (:96-124), OobeState only language/timezone/keyboard (:33-37) no saved error text/vis. Language change welcome recreates hidden error label exactly as before. Timezone saved before rebuild (:292-300) Continue re-validates re-shows; no stuck state.
- Network status untouched body: label inside body (:427-430), network feedback None (:435-442), diff adds only None arg; scan/connect handlers unmodified.

Agent: v2
Status: PASS
Evidence: df 21G avail (>18 rerun allowed); cargo test -p bulba-oobe --release EXIT:0 10 passed/0 failed/0 ignored lib main0 doc0; cargo fmt --check FMT_EXIT:0; git diff de/bulba-oobe only src/main.rs no test files. No GUI per instruction code-judged.
Issues: none
