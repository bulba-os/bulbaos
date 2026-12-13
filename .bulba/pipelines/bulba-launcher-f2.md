# bulba-launcher fix2 f2 (general) — implementer report

Fallback Exec expansion keeps explicitly quoted empty argument while still dropping field-code-only tokens expand nothing.
- Cause expand_field_codes dropped every argument whose expansion empty "" and %f indistinguishable.
- Fix empty split token can only come explicit quotes kept nonempty token expanded nothing pure field codes dropped Doc comments updated real GLib parity.
- Tests added existing table app ""→[app,""] app %f→[app] app %f ""→[app,""] app "" %u→[app,""] app "two words" unchanged.
Agent: f2
Status: PASS
Evidence: cargo test -p bulba-launcher7 passed0 failed0 ignored cargo fmt -p bulba-launcher -- --check clean (no output).
Report Files de/bulba-launcher/src/main.rs only (+12/-4) No git operations Risk keep rule keys token empty after shell-style splitting %f"" still drops like %f matching GLib post-parse argv.
