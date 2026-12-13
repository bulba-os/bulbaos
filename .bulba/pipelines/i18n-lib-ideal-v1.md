# i18n-lib-ideal v1 (retry) — claims against code tests tampering

- de/bulba-i18n/src/lib.rs:368 (rule :254-263) hr grouped East Slavic rule plural_category("hr",5) returns many CLDR50 chart Croatian one/few/other only (no many) same "Common East-Slavic" error known rails-i18n required_plural_suffixes("hr") returns ["one","few","many"] validate() would reject CLDR-complete hr catalog no _many form Test:1155 encodes wrong expectation.
- :288-298 (mapping:375) Hebrew emits many nonzero multiples10 CLDR50 he one/two/other many category dropped plural_category("he",10)+("he",100) many required_plural_suffixes("he") demands many Test:1180 expects100 many.
- :343-349 tr mapped OtherOnly but CLDR50 Turkish one n=1 plural_category("tr",1) other Test:1123 groups other-only.
- :343-349 vi mapped OtherOnly but CLDR50 Vietnamese one0 and1 plural_category("vi",0)+("vi",1) other Test:1123 groups other-only.
Everything else checklist holds table32 language keys covering33 wave locales (verified33 locales32 unique subtags zh-Hans/zh-Hant share zh) ru/ar/pl/cs/fr/hi/unknown spot checks pass suffixes equal emitted categories all33 locales n=0..200000 plus1M/2M/10M FormatError byte offsets correct multibyte prefixes t_checked Ok(key) missing key is_rtl("az-Arab") true az-Latn false bidi_isolate exactly FSI U+2068+value+PDI U+2069 Test delta real15 pre-existing bodies byte-identical10 added none removed/weakened (15→25).

Agent: v1
Status: ISSUES
Evidence: cargo test -p bulba-i18n25 passed0 failed0 ignored cargo clippy -p bulba-i18n --all-targets exit0 no warnings cargo fmt -p bulba-i18n --check exit0 External probe crate /tmp0 failures plural spot checks33-locale suffix/category consistency FormatError offsets missing-key contract RTL bidi Test-body diff7b24ed4→e898e11 15 unchanged10 added0 removed CLDR50 chart cross-check4 locale mismatches (hr he tr vi).
Issues: 1 hr emits many CLDR hr no many category required suffixes force bogus _many catalog form. 2 he emits many for10,20,100 CLDR50 he only one/two/other. 3 tr returns other for1 CLDR tr one for1. 4 vi returns other for0 and1 CLDR vi one for0 and1.
