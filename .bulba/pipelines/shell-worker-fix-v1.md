# shell-worker-fix v1 (retry) — claims against code tests tampering

- No defect reviewed hunk de/bulba-shell/src/main.rs:1377-1384 strips only argv[1] matching mode check main():1359 run_shell():1393-1396 feeds filtered argv app.run_with_args(&args) main.rs:1584 Supervisor loop (main():1363-1374) no hunk commit0b26887 Nuance retries after1s only non-zero worker exit spawn error returns FAILURE (main.rs:1369-1372) "failure retries 1s" true only exit-status failures.
- to_string_lossy main.rs:1395 real documented limitation gio0.18.4 run_with_args<S: AsRef<str>> no _os variant (run_with_args_os only gio0.22.11 not dependency set) non-UTF-8 args mangled Not regression pre-fix app.run() std::env::args() panics non-UTF-8.
- Test strip_worker_arg_removes_only_first_worker (main.rs:1670-1689) all four table rows (leading removed none unchanged non-first kept duplicate leaves later) passes Baseline tests7 before8 now same7 names commit diff touches no baseline test body.
- Scope clean commit0b26887 main.rs (+38) plus pipeline metadata only git diff0b26887 HEAD -- de/bulba-shell/ empty working tree no shell changes.
- fmt nuance not issue cargo fmt --check workspace root rc=1 pre-existing drift unrelated crates (bulba-hello bulba-installer bulba-launcher bulba-splash bulba-comp) from de/bulba-shell and -p bulba-shell rc=0 i1 rc0 claim holds crate.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-shell8 passed0 failed0 ignored0 filtered out (all8 named incl new) Live XDG_RUNTIME_DIR=/run/user/1000 WAYLAND_DISPLAY=wayland-1 timeout4 ./target/release/bulba-shell --worker rc=124 0 occurrences Unknown option release binary mtime21:09:42 newer main.rs21:09:28 no rebuild Positive control same+--definitely-bogus rc=1 "Unknown option --definitely-bogus" proving GApplication parser active worker flag actually stripped Tamper #[test] count7 0b26887^ vs8 now all7 baseline names intact Scope git diff0b26887 HEAD -- de/bulba-shell/ empty Dependency check gio0.18.4 run_with_args<S: AsRef<str>> no run_with_args_os gio0.22.11 has it cargo fmt -p bulba-shell --check rc0.
Issues: none
