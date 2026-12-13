# oobe-apply-ideal v1 (retry) — claims against code tests tampering

No findings every claim my angle holds code:
- main:126-134 replace_symlink removes temp both failure paths symlink() failure rename() failure both single result.is_err() cleanup Rename-failure path exercised main:523-528 (missing parent) asserting temp gone.
- main:136-141 complete() last step apply() (main:336-340) writes done then best-effort removes account+pending main:534-551 asserts done content done\n both markers gone idempotent second call.
- Constants main:29-34 match de/bulba-oobe/src/lib.rs:28-31 REQUEST/DONE/ERROR PENDING/ACCOUNT/LOCALTIME_TMP helper/installer-side.
- Unit name bulba-oobe-apply.service identical lib.rs:31 overlay/etc/sudoers.d/50-bulba-oobe:1 unit filename ExecStart=/usr/bin/bulba-oobe-apply (overlay/etc/systemd/system/bulba-oobe-apply.service:9) equals install path scripts/post-build.sh:79-81.
- Request shape test main:487-507 mirrors OobeRequest::to_json (lib.rs:46-57) field for field hostname omitted asserted absent.
- Marker contract comment main:20-34 accurate pending seeded installer/bulba-install.sh:530 unit retry gate bulba-oobe-apply.service:4 account claim main:242-244 error read lib.rs:189.
- Tamper base7 local tests (+3 included i18n module=10) now11 local (+3=14) 4 added tests main:475-551 real asserts diff zero deletions/edits test module no test weakened skipped removed.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-oobe-apply14 passed0 failed0 ignored (11 local+3 included-module base e898e11^=10) cargo fmt -p bulba-oobe-apply -- --check exit0 no output cargo clippy -p bulba-oobe-apply --all-targets finished clean no warnings git diff e898e11^ e898e11 -- de/bulba-oobe-apply/src/main.rs127 insertions14 deletions all deletions apply() refactor none tests Working tree file clean vs HEAD e898e11.
Issues: none
