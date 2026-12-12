# store-installed-mark v1 — claims against code tests tampering

- bulba-center:61-80 parse_search_line trims, installed on leading ● stripped trim_start_matches('●').trim_start(), first token name second version. Blank/mark-only (●, ●   )/single-token/NAME header → None (no name/version or explicit name=="NAME" :71).
- :255-263,267 title+install package hit.name (never mark); installed label Installed set_sensitive(false), others Install enabled.
- :268-280 handler disables, success (273-274 Installed) + failure (276-277 Install+output) fallthrough unconditional set_sensitive(true) :279.
- :245,271 search/install synchronous run_bulb in callbacks; grep async|spawn|debounce|timeout_add|MainContext none. D13 deferred in i1 report, not claimed/implemented.
- Tampering: HEAD main.rs grep #[test]|mod tests none; diff adds 3 exact-assertion tests :300-324 (name/version/installed equality, six is_none malformed), deletes/skips/weakens nothing.

Agent: v1
Status: PASS
Evidence: git diff HEAD bulba-center/main.rs 1 file 79+/7- exit0; cargo test -p bulba-center --release de/ 3 passed/0 failed/0 ignored; HEAD test grep none; async grep none sync run_bulb :245,271.
Issues: none
