# bulba-launcher reverify v1 (post-fix) — claims

No blocking findings Every prior issue verifiably fixed no test weakened.
- Tamper pre-fix3 tests post-fix7 old exec_split_drops_placeholders_and_terminal_wraps_in_foot replaced broader exec_parsing_follows_the_desktop_entry_spec coverage (placeholder drop empty Exec terminal wrap) survives new tests No #[ignore] no should_panic no assertion weakened.
- Exec parsing main:193-294 quotes group \" \\ \$ \` unescape inside quotes %%→% %f/%F/%u/%U drop standalone %i→--icon <Icon> %c→Name %k→resolved path deprecated codes removed v2 probe string expands exactly test asserts.
- XDG main:101-140,348-357 id inserted seen before read/parse hidden or non-Application higher-priority file masks same id lower each entry keeps resolved path launch DesktopAppInfo::from_filename(path) never id re-lookup.
- Launch error main:409-416 live run exact stderr message footer label window kept open Escape closed exit0.
- Terminal resolution main:299-317 $TERMINAL wins even off PATH then foot then x-terminal-emulator none produces "no terminal found" launch error.
- Good claims intact fix diff touches none match_score filter_entries key handlers focus guard ranking test passes live Down+Return activated second row.
- Non-blocking notes documented risks outside-quote backslash shell/Gio parsing rather literal spec single quotes unsupported embedded %i dropped command_in_path is_file not executable bit.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-launcher7 passed0 failed0 ignored cargo fmt --check exit0 git diff c3afdc5..HEAD and c3afdc5..worktree de/bulba-launcher empty (file identical c3afdc5) Xvfb:197 error scenario640x460 window alive after Enter stderr "bulba-launcher: failed to launch Broken App: /nonexistent/bulba-broken-binary: No such file or directory (os error 2)" footer247 exact #FF938C pixels vs0 before Escape closed exit0 Xvfb:198 keys scenario filtered zzprobe Down+Return launched second entry (marker two) exited0 process alive before keys.
Issues: none
