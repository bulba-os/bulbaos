# installer-i18n reverify v1 (post-fix) — claims

Non-blocking report accuracy f1 report diff +30/-3 git show --numstat a2c8daa de/bulba-installer/src/main.rs35 added2 removed Confinement claim holds fix hunk only main.rs commit also carries .bulba pipeline metadata out of scope Nothing breaks count stale evidence Non-blocking carried prior v1 de/Cargo.lock working tree still uncommitted "bulba-i18n" entry --locked build committed tree would not resolve Out of scope hunk unchanged fix No test tampering12 #[test] a2c8daa^ 13 HEAD only deleted lines main.rs diff two replaced lines Text::f No test body changed skipped deleted Gate rationale verified t_checked returns Ok(key) missing key (de/bulba-i18n/src/lib.rs:634-638) catalog.get(key).is_some() gate required missing keys keep falling back English (contract main.rs:1200-1208) New test real not vacuous Catalog::load resolves <root>/installer/<locale>.toml (lib.rs:581-584) test writes exactly that path erase_title="Erase {}?" plus one extra {} one arg t_checked MissingArgument old code path (Catalog::t to format_template lib.rs:421 debug_assert) would abort debug or render leftover {} release Leftover scratch dirs target/ 0.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-installer13 passed0 failed0 ignored0 filtered (debug profile) new test alone1 passed12 filtered cargo fmt -p bulba-installer -- --check exit0 numstat main.rs35/2 git diff a2c8daa^ a2c8daa -- de/bulba-i18n empty git diff HEAD -- de/bulba-installer/src/main.rs empty tests12 parent13 HEAD.
Issues: none
