# installer-i18n reverify v2 (post-fix) — behaviour

No behavior defect assigned angle.
- main:106-123 only abort-prone path no longer reaches format_template catalog t_checked (de/bulba-i18n/src/lib.rs:634) English format_checked+unwrap_or_else(key) All50 call sites installer Text::t/Text::f no direct Catalog::t plural format_template call remains.
- Extra {} {name} stray } unclosed { ru all fall back English debug without abort Fewer {} than args keeps ru drops extra arg ("dev/sda диск" no leftover {}) Missing key both catalogs shows key.
- Missing catalog tree non-UTF-8 catalog file C/POSIX/empty locale all degrade English ru_RU.UTF-8→[ru-RU, ru, en] zh_hant_tw→[zh-Hant-TW, zh-Hant, zh, en] detect_from skips LC_ALL=C favor LANG.
- Empty catalog value renders "" (present-but-empty counts translated English not tried) Not shipped-visible validate rejects empty values 5 shipped catalogs validate clean behavior predates fix.
- Malformed embedded English cannot occur runtime EMBEDDED_EN include_str! (main:80) guard code-level (format_checked+key) malformed-English-map probe yields erase_title never panic.
- Multibyte offsets byte offsets char_indices stored errors never used slice no panic Привет {name}→UnknownPlaceholder@13 日本語 {→UnclosedBrace@10 é }→UnmatchedBrace@3 🙂{}→MissingArgument@4 Привет {}→MissingArgument@13.
- Test tampering none commit adds one test (12→13) nothing deleted weakened ignored Minor claim drift f1 report +30/-3 commit +35/-2 main.rs no functional impact.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-installer (debug)13 passed0 failed0 ignored --list shows new malformed_catalog_template_falls_back_to_english_without_panicking named runs it text_falls_back_to_english_then_the_key every_locale_translates_every_key_with_matching_placeholders 1 passed each cargo test -p bulba-i18n26 passed Own i18n-layer probe (debug verbatim Text::f body)38/38 checks passed Own real-Text probe (installer main.rs included verbatim lib nothing edited)4 passed13 filtered format_template panics debug missing arg format_checked Err validate en/ru/de/fr/es=[] corrupted ru caught ("placeholder mismatch for erase_title" "empty value for continue") Probe files gitignored de/target/verify-v2/ (/tmp 100% full) repo untouched.
Issues: none
