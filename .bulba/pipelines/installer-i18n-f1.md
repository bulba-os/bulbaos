# installer-i18n fix f1 (general) — implementer report

de/bulba-installer/src/main.rs only Text::f now Catalog::t_checked Err formats embedded English template format_checked returns key if English broken too catalog.get(key).is_some() gate stays because t_checked returns Ok(key) missing key missing keys must still fall back English New test malformed_catalog_template_falls_back_to_english_without_panicking loads ru catalog erase_title one extra {} asserts "Erase dev/sda?" debug build old format_template debug_assert would abort Scratch dir under target/ /tmp full tmpfs writes fail ENOSPC.
Agent: f1
Status: PASS
Evidence: cargo test -p bulba-installer13 passed0 failed0 ignored (12 baseline+1 new debug profile) cargo fmt --check -p bulba-installer clean.
Report Diff confined de/bulba-installer/src/main.rs (+30/-3) de/bulba-i18n untouched t_checked already exists (lib.rs:634) wraps format_checked No git ops Risk none known extra args harmless malformed English catalog degrades key instead literal template.
