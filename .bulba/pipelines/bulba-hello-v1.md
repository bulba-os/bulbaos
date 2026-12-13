# bulba-hello-app v1 — claims against code tests tampering

- Scope committed HEAD17b941c (parent3b4899f) hello files clean vs HEAD (no post-commit tamper) de/Cargo.toml:5 vs parent exactly one added line "bulba-hello", member-only confirmed New files only de/bulba-hello/Cargo.toml de/bulba-hello/src/main.rs overlay/usr/share/applications/org.bulbaos.Hello.desktop.
- main:29-60 ACTIONS table programs bulba-settings(:34) bulba-center(:40) foot(:46) ActionKind::Program URLs DOCS_URL/GITHUB_URL(:52,:58) literals:11-12 Tests:188/:191 pin programs literally URLs constants (plus https check:193).
- Wiring main:78-86 Command::new(program).spawn() (:80) programs gio::AppInfo::launch_default_for_uri (:82) URLs Own checks curl -sI https://bulba-os.github.io/→200 curl -sI https://github.com/bulba-os→200.
- Hero main:112 include_bytes!("../../assets/illustrations/welcome.svg") resolves src/ to /home/sehaxe/bulbaos/de/assets/illustrations/welcome.svg (exists1120 bytes).
- Window non-modal standard close AdwApplicationWindow+set_default_size(720,520):123-125 grep modal/grab/deletable/close_request/Escape no matches main.rs no undeletable/grab code.
- Desktop org.bulbaos.Hello.desktop:5-8 Exec=bulba-hello Icon=system-software-install Terminal=false Categories=System; mirrors Center pattern (org.bulbaos.Center.desktop:5-8 same Exec/Icon/Terminal Center adds PackageManager) desktop-file-validate Hello exit0 no output Center exit0 hint only.
- de/Cargo.lock note (non-hello) hello edge bulba-hello package present working tree not HEAD commit (lock omitted17b941c) mixed concurrent bulba-settings +libadwaita hunk dirty settings work not hello tamper cargo regenerates silently.
- Own Xvfb screenshot /tmp/bulba-hello-v1.png (Xvfb:102 GSK_RENDERER=cairo GDK_BACKEND=x11 xwininfo720x520+0+0) viewed header title+min/max/close hero heading2-line body all5 action rows icons+chevrons fully visible no clipping.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-hello→3 passed0 failed0 ignored exit0 cargo test --workspace --exclude bulba-comp→75 passed0 failed0 ignored (incl4 doctests) exit0 matching expect75 despite concurrent dirty bulba-comp/other crates cargo build -p bulba-hello exit0 desktop-file-validate Hello exit0 clean Curl HEAD both URLs200 Own Xvfb window screenshot720x520 viewed rows visible no clipping Git diff vs parent de/Cargo.toml+1 member line only working diff vs HEAD hello files empty.
Issues: none
