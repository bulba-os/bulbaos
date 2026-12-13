# hello-firstrun reverify v1 (post-fix) — claims

No blocking findings Marker gate matches every claim i1 report and v2 PASS report.
- main:96-98 marker_path exactly home/.config/bulba/hello-seen (MARKER_NAME line17) test255-260 asserts full path.
- main:100-102 should_show=!marker_exists||args contains --force 5-case table263-279 (no marker no marker+force marker marker+force marker+unrelated flag).
- main:106-116 write_marker parent created recursively mode0700 temp file hello-seen.tmp same directory (rename same-filesystem atomic) write then rename over target.
- main:166-170 only production write_marker call site only other references test calls290/296 No other file crate mentions marker.
- main:118-131 order args/HOME/marker(119-121) should_show early return(122-123) --force stripped(126) only then adw::Application::builder()(127) run_with_args(130) marker-present run DISPLAY unset exited0 proves no GTK/display init.
- --force stripping line126 before130 live force run opened window GApplication did not reject flag.
- ACTIONS untouched block sha256 identical before/after commit9fac737 (c61d707…abc) commit removed only3 non-test lines (app.connect_activate(build_ui) app.run() fn build_ui(app: &adw::Application) {).
- Tamper no existing test line removed/changed no #[ignore] no should_panic 6 plain #[test] (3 old+3 new) Cargo.toml unchanged commit.
- v2 claims still hold code marker close path only (SIGKILL none) HOME unset /root HOME empty relative path exists() alone garbage/dir markers second run exits before any write (mtime stable) invalid UTF-8 argv still panics std::env::args().
Non-blocking notes (1) git diff HEAD -- de/bulba-hello/src/main.rs empty gate committed9fac737 ancestor HEAD10b27ea audited9fac737^..9fac737 (2) 0700 only directory created existing ~/.config/bulba not tightened empty marker file umask mode (3) v2 disclosed (--force second window while instance runs invalid UTF-8 panic) still true non-blocking.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-hello6 passed0 failed0 ignored/skipped no warnings Xvfb:91 spot fresh window720x520 IsViewable WM_DELETE close exit0 marker0B parent700 marker-present exit0 42ms no window --force window shown again close exit0 Marker-present DISPLAY unset exit0 git diff HEAD scoped file empty (gate9fac737) ACTIONS hash equal base now 3 existing tests intact passing.
Issues: none
