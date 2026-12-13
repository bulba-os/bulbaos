# oobe-illustrations v1 — claims against code tests tampering

- bulba-oobe/main:183 hero_picture matches claim gtk::Picture gtk::gdk::Texture::from_bytes:185 ContentFit::Contain:188 height120:189 halign End/valign Center:190-191 wizard_shell:195 hero header row:228.
- main:306,386,462,855,951 five include_bytes! sites exactly claimed. Diff HEAD de/bulba-oobe/ only main.rs 32 insertions/5 deletions hero function wizard header five includes spacing Vertical24->16:204 top/bottom margins32->24:207-208 (start/end stay32:209-210) No other oobe hunks.
- de/assets/illustrations/{welcome,keyboard,network,account,finish}.svg (6181 bytes total) all parse viewBox="0 0 320 160" no <text>. Palette collective #ffa62b+#141417 all5 #ffc470 welcome/finish/account #8a4d12 welcome/finish/keyboard Per-file subsets not every colour every file.
- main:124 pre-existing nav bug unchanged diff nav.replace(&[welcome keyboard network account finish]) leaves startup Finish. Own clean Xvfb run startup Finish alt+Left/Left screenshots byte-identical (md5 36e3a3a30541d9f350c140312503567e) Pages0-3 unreachable final binary without removed hook implementer page0-page3.png viewed heroes no clipping (account Confirm/Create account network Skip/Continue) corroboration only. → nav fix in oobe-exclusive scope.
- No tampering scope git diff HEAD de/bulba-oobe/Cargo.toml de/Cargo.toml de/bulba-oobe/src/lib.rs i18n.rs validation.rs empty BULBA_OOBE_PAGE grep absent de/**/*.rs Concurrent unrelated modifications (bulba-comp bulba-settings patches/ server/) excluded scope.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-oobe 10 passed (plus0 main/doc) workspace cargo test de/ TOTAL_PASSED88 FAILED0 cargo fmt --check -p bulba-oobe exit0 xmllint --noout OK all5 python xml.etree parse OK all5 viewBox0 0 320 160 no text rsvg-convert -w512 OK all5 /tmp/oobe-ill-v1/svg-smoke/ palette grep counts above include_bytes count5 lines above no Cargo.toml diff hook grep absent own Xvfb:99 920x640 stub nmcli /tmp/oobe-ill/bin /tmp/oobe-ill-v1/clean-startup.png viewed Finish title/body potato+check hero top-right Finish button bottom-right no clipping md5 matches implementer final-startup alt+Left/Left md5 unchanged (nav limitation) page0.png-page4.png all920x640 viewed no clipping disk46G avail.
Issues: none
