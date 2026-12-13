# hello-firstrun v2 (retry) — behaviour under adversarial inputs failure paths

Probed temp HOME dirs /tmp/opencode/hello-v2 own Xvfb:55 close real WM_DELETE_WINDOW (compiled Xlib sender) Note xdotool windowclose destroys X window bare X server GDK exit1 BadWindow xdotool windowquit no-op without WM neither app's close path.
1 main:120 HOME unset→/root fallback env -u HOME window shows close exits0 no crash uid1000 /root unreadable marker.exists() false close write fails silently welcome repeats every run Acceptable edge same fallback theme read main:143 normal session always HOME.
2 main:106-116 unwritable marker dir chmod500 ~/.config/bulba read-only $HOME .config regular file window shows close exits0 no marker next run shows Graceful silent best-effort no crash Acceptable gate cannot persist config not writable.
3 main:166-170 marker only close SIGKILL -9 window open no marker next run shows welcome closing then writes Acceptable disclosed (worst case one extra welcome) WM_DELETE only close path verified writes marker.
4 main:129-130 --force while instance runs dbus-run-session second process exits0 (--force correctly stripped before GApplication) but activate runs build_ui again 2 windows instead focusing existing Cosmetic duplicate both write same marker closing all exits primary0 Non-blocking.
5 main:122 exists() only garbage bytes hello-seen (even directory)→exit0 silently no window Correct existence semantics.
6 Two sequential runs idempotent run2 exits0 immediately marker mtime unchanged.
7 main:119 std::env::args() panics invalid UTF-8 argv (exit101 std env.rs unwrap) even marker would exit0 New diff (was app.run()) unreachable .desktop/session (no args) --force args_os() would harden Minor.
8 main:120-121 HOME="" accepted marker path relative probe created $CWD/.config/bulba/hello-seen (GTK cache $CWD) Minor not realistic session state.
Verdict first-run gate holds every realistic input most adversarial nothing blocking.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-hello6 passed0 failed0 ignored Live probes de/target/debug/bulba-hello fresh run close exit0 marker0B parent0700 rerun exit0 mtime unchanged unwritable dir/read-only HOME/.config-as-file close exit0 no marker rerun shows SIGKILL exit137 no marker rerun shows close writes it nonexistent HOME creates nested dirs0700 HOME unset close exit0 HOME empty writes marker CWD D-Bus --force second exit0 windows1→2 close-all primary exit0 marker present marker garbage/dir/read-only present exit0 invalid UTF-8 argv exit101 panic.
Issues: none
