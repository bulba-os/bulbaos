# shell-worker-fix v2 (retry) — behaviour under arg forms env display missing

No blocking findings Every arg form env case angle behaves app model predicts fix holds All probes /tmp copy (/tmp/v2probe/bulba-shell sha256 ff122fe1...) repo only read.
Non-blocking observations:
- main.rs:1393-1396 non-UTF-8 args (including argv[0]) pass to_string_lossy Severity low gio0.18.4 exposes only run_with_args<S: AsRef<str>> (gio-0.18.4/src/application.rs:25) worker consumes no positional args lossy arg cannot turn known option Probed --worker $'\xff\xfe' stays alive timeout no error.
- main.rs:1359,1377-1384 only argv[1] stripped --worker --worker keeps second GApplication aborts Unknown option --worker (probed rc1) Supervisor never produces main.rs:1363-1368 adds exactly one --worker matches intended "later worker kept" semantics unit test only manual invocation sees.
- main.rs:1369-1373 supervisor branches verified live Child success returns immediately (closed worker window WM_DELETE supervisor rc0 ~2s one child no respawn) Child failure retries after1s (5 attempts5s panics~1.06s apart) No display worker panics main.rs:1387 within0.07s (rc101) does not loop supervisor retries every second pre-existing behavior outside diff.
- --worker foo foo positional arg not unknown option app stays alive (rc124) --worker --bogus rejected GApplication (rc1 Unknown option --bogus) standard parsing option app never defined internal supervisor never passes extra args.

Agent: v2
Status: PASS
Evidence: 10 probes10 matched expected app model0 unexplained failures xvfb-run -a timeout4 variants --worker rc124 --worker foo rc124 --worker --worker rc1 "Unknown option --worker" --worker --bogus rc1 "Unknown option --bogus" --worker $'\xff\xfe' rc124 --demo --worker rc124 env -u DISPLAY -u WAYLAND_DISPLAY ./bulba-shell --worker rc101 0.07s same env supervisor timeout5 rc124 5 panics 51.707/52.766/53.822/54.873/55.940 Private-bus Xvfb run worker window mapped WM_DELETE sent supervisor rc0 2s one child ./bulba-shell --worker --help rc0.
Issues: none
