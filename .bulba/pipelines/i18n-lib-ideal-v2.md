# i18n-lib-ideal v2 (retry) — behaviour under fallback merge format errors plural boundaries

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-i18n --locked (repo working tree CARGO_TARGET_DIR=/tmp/i18n-target)25 passed0 failed0 ignored Unmodified copy /tmp/i18n-probe-v2 plus6 adversarial integration probes31 passed (25 unit+6 probes)0 failed0 ignored Probes zh-Hant→zh→en merge shipped sample fixture (zh-Hant wins zh beats en en fills gaps zh-Hant-only key survives) format_checked Err without panic "{} {x}" (UnknownPlaceholder@3) "{}}" (UnmatchedBrace@2) "{{}" (UnknownPlaceholder@0) missing arg (MissingArgument@0 and@3) multibyte byte offsets4/2 plural boundaries0..112 1e6 u64::MAX all33 wave locales always yield category required_plural_suffixes and0.0/1.5/-1 through caller casts sane (fractions out of scope documented u64 API) is_rtl true he/ar/fa false en/de (also raw forms he_IL.UTF-8 AR-eg EN_us) bidi_isolate("")==FSI+PDI malformed TOML lines (no = empty/non-ASCII key unquoted unterminated bad \u surrogate non-string value) skipped duplicate keys last-wins non-UTF8+missing catalog files skip without panic.
Issues: none
