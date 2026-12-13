# accent-fg-unify v2 (retry) — behaviour under light dark accents edge luminance

- main:1255-1266 accent_fg_color malformed inputs never panic empty1-5 chars non-hex whitespace-padded multi-byte UTF-8 strings split char boundary ("aé0000") all deterministic fallback "000000" Slicing str::get (boundary-safe Option) parse errors .ok() No break.
- Same range 8-hex/alpha input "ff8a00ff" and "ff8a00f" behave exactly "ff8a00" (probe pick000000) only bytes0..6 read trailing alpha silently ignored Unreachable production parse_palette (:1178-1180,:1210-1215) rejects any value length not exactly6 ASCII hex digits palette ff8a00ff falls back wholesale No break.
- Code-read nuance no production impact u8::from_str_radix accepts leading + so "+f8a00" parses0f8a00 (pick000000) instead fallback valid_hex rejects + cannot come palette Not break.
- Edge luminance verified 010101→ffffff (white20.8733 vs black1.0061) exact crossover between757575 (white4.6075 vs4.5578) 767676 (black4.6233 vs4.5422) exhaustive256-gray sweep0 ties0 picks disagreed max contrast one flip gray118.
- #767676 recompute L=0.181164244250 black=4.623284885 white=4.542224960 delta=0.081059925 matches implementer4.62/4.54/0.08 exactly.
- Consumer impact main:45,58 text on accent chips :1301-1303 accent_fg_color/theme_selected_fg_color no palette file installed light fallback accent ff8a00 (:1163) new fg black→8.887:1 not9.4 stated dispatch conclusion holds (AAA normal text white only2.363:1) ratio figure off Dark fallback ffa62b→black10.741:1 vs white1.955:1.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-shell7 passed0 failed0 ignored cargo fmt --check exit0 /tmp probe (/tmp/accent-probe/probe.rs verbatim copies three functions plus independently written WCAG implementation)19 malformed/odd inputs all000000 repeated identical no panic 010101 white20.873288/black1.006071→ffffff 757575 white4.607518/black4.557768→ffffff 767676 black4.623285/white4.542225→000000 exhaustive256-gray ties0 mismatches0 flips[118] ff8a00 black8.887392/white2.362898 ffa62b black10.741371/white1.955058.
Issues: none
