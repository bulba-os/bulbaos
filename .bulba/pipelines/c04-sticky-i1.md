# c04-sticky i1 (general) — implementer report

Current special-case exact evidence pre-edit only org.bulbaos.Shell forced sticky shell/xdg.rs:57 track_window(&window,app_id.as_deref()==Some("org.bulbaos.Shell")) xdg.rs:83-89 if app_id==Shell window.set_workspace(None) (one-way latch changing away does not un-stick) x11.rs:65 X11 windows false (never sticky) org.bulbaos.Launcher Center Hello app_ids not sticky today.
Change de/bulba-comp/src/workspace.rs owns WindowRole{Shell,Normal} WindowRole::is_sticky() (Shell only matching current) classify_window_role(app_id) xdg.rs uses it both sites no raw app_id compare remains workspace logic Sticky still generic user-data property WorkspaceState.index==None (is_sticky) now documented One new pure table test Shell Launcher Center Hello Shell.Extra (exact) org.bulbaos "" None.
Commands counts baseline cargo test -p bulba-comp85 passed0 failed0 ignored red --lib workspace E0432 unresolved WindowRole/classify_window_role green filtered3 passed83 filtered cargo fmt --check then apply FMT_CLEAN final86 passed0 failed0 ignored (85 baseline+1 new0 bin tests).
Agent: i1
Status: PASS
Evidence: cargo test -p bulba-comp86 passed0 failed0 ignored (final after fmt) cargo fmt --check clean Diff workspace.rs+56 shell/xdg.rs+5/-2.
Report Role table single app_id policy point only org.bulbaos.Shell sticky unchanged behavior including app_id_changed one-way latch state.rs untouched (no user-data change needed) no ownership conflict Follow-up outside partition ipc.rs workspace [n] close display-* but no sticky [on|off] app-requested sticky command belongs there.
