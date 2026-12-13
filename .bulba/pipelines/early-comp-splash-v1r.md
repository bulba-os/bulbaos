# early-comp-splash reverify v1 — claims against code tests tampering

- build-uki:107,108,114 mkiso:120,124,128 mkiso-uefi:31 all7 kernel cmdline definitions plymouth.enable=0 exactly once each splash token0 each mkiso-uefi:31 keeps quiet loglevel0 plymouth.ignore-serial-consoles.
- build-uki:131 excluded correctly --splash "$SPLASH" ukify firmware logo arg kernel cmdline separate --cmdline "$cmdline" build-uki:129 remaining word-splash hits three scripts comments SPLASH variable bulba-splash binary name mkiso:40.
- Gate SHA tie exact build/test-tmp/bulba-uefi-test-r0hpqv4y/iso.sha256=b105af1c36013a5505d1196bc9a1d948a51d74aa795c4407ccdda6a620ee6b10 current build/bulbaos.iso sha256sum identical ISO mtime07:54:49 iso.sha256 mtime07:55:13 no concurrent-rebuild mismatch.
- test:191-197 streaming hashlib.sha256 ISO prints ISO: sha256=... flush writes same iso.sha256 run_dir before VM start hashlib imported test:5.
- Installed serial plymouth-start0 Show Plymouth Boot Screen0 installed/live/recovery installed.serial.log:55 /proc/cmdline plymouth.enable=0 no splash nonzero BULBA_DONE markers0 all three recovery reaches rescue mode.
- mkiso:68-92 B10 staging intact source priority IMAGES TARGET cargo product sign+verify keys present signed copy TARGET/usr/share/bulba/.
- Tamper audit scoped diff HEAD 281 added/16 removed removed lines 0 deleted tests/asserts/ignore/xfails (only superseded cmdlines two import lines bootloader choices line) untracked splash.rs adds5 tests24 asserts 0 ignore git status only11 scoped modified+splash.rs.
- Note artifact dir no harness stdout verdict gate PASS corroborated iso.sha256 serial completion markers docs:437-442 boot-timeline standard not rerun (optional parent acceptance list out).

Agent: v1
Status: PASS
Evidence: cd de && cargo test -p bulba-comp splash 5 passed 4 filtered cd de && cargo test 50 passed (3+9+3+10+10+3+2+5+1+4) 0 failed 0 ignored Python cmdline audit7 definitions plymouth.enable=0x7 splash-tokenx0 sha256sum bulbaos.iso==b105af1c...==artifacts iso.sha256 grep plymouth-start 3 serials0/0/0 bash -n build-uki/mkiso/mkiso-uefi/bulba-session OK4/4 py_compile test OK.
Issues: none
