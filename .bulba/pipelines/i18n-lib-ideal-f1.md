# i18n-lib-ideal fix f1 (general) — implementer report

Fixed de/bulba-i18n/src/lib.rs only no git operations.
Changes hr moved off EastSlavic new Croatian rule one n%10==1&&n%100!=11 few n%10 2..=4&&n%100 not12..=14 else other NO many he rule reduced 1=>one 2=>two _=>other multiples-of-10 many branch gone tr remapped OtherOnly→OneOther (n=1 one) vi remapped OtherOnly→OneZeroOther (CLDR i=0 or n=1 one0+1) required_plural_suffixes unchanged mechanically reads PluralRule::suffixes() same table Updated suffixes hr ["one","few","other"] he ["one","two","other"] tr/vi ["one","other"] Tests corrected4 wrong expectations (hr5→other he100→other tr1→one vi0/1→one) removed vi other-only loop tr/vi other-only wave group regrouped hr tr vi added plural_category_cldr_boundaries n=0,1,2,3,5,10,11,21,100,101,111 all four locales plus suffix assertions hr/he/tr/vi.
CLDR source https://www.unicode.org/cldr/charts/50/supplemental/language_plural_rules.html https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-core/supplemental/plurals.json both agree these locales (integers v=0 f=0 i=n).
Table locale before after CLDR50 integer rule hr one/few/many→one/few/other (one n%10=1&n%100!=11 few n%10=2..4&n%100!=12..14 other) he one/two/many/other→one/two/other (one n=1 two n=2 other) tr other→one/other (one n=1) vi other→one/other (one n=0 or n=1).
Commands cargo test -p bulba-i18n26 passed0 failed0 ignored (was25 +1 boundary test) cargo clippy -p bulba-i18n --all-targets exit0 no warnings cargo fmt -p bulba-i18n --check clean after fmt Disk guard37G free before builds.

Agent: f1
Status: PASS
Evidence: cargo test -p bulba-i18n26 passed0 failed0 ignored cargo clippy --all-targets exit0 no warnings cargo fmt --check exit0 CLDR50 chart+cldr-json plurals.json rules hr/he/tr/vi.
Report de/bulba-i18n/src/lib.rs only Risks Croatian shares East Slavic modulo arm selected self==PluralRule::EastSlavic (clippy clean) Hebrew many no longer emitted any catalog _many he extra form rather required no workspace consumer crate yet.
