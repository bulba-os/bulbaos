# oobe-exclusive-mode i1 (general) - implementer report

Agent: i1
Status: PASS

Evidence:
- `cargo test -p bulba-oobe`: 10 passed / 0 failed / 0 ignored (3 targets, exit 0). `cargo build -p bulba-oobe` after `touch main.rs`: clean, 0 warnings. `cargo fmt --check -p bulba-oobe`: exit 0.
- `sh -n` and `shellcheck overlay/usr/bin/bulba-session`: exit 0, no findings.
- `cargo test -p bulba-comp splash`: 9 passed / 0 failed, incl. `oobe_mode_holds_splash_past_first_mapping_and_done_file`.
- Xvfb :99 1280x800, screenshots viewed: startup is Welcome ("Welcome to BulbaOS" OCR), not Finish; accent Continue bbox (783,577)-(882,610) inside the 920x640 window; Tab x5 + Return -> Keyboard page; `xdotool windowquit` (WM_DELETE_WINDOW) -> process alive, window still present; Escape at Welcome -> alive; Escape on Keyboard -> pops back to Welcome only.
- Real Wayland path (`bulba-comp --winit` on Xvfb :98, OOBE with `GDK_BACKEND=wayland`): startup Welcome; `xdotool key super+q` then Escape -> OOBE alive after each.
- Session fixture, real script unmodified in `unshare -r -m` with fake /etc + /run and stub comp/dbus-run-session/oobe/shell/sudo/systemctl (/tmp/sess-fix/run.sh): pending + OOBE ok -> both oobe-mode markers present before comp starts, 1 OOBE run, `sudo -n /usr/bin/systemctl restart --no-block bulba-session.service`, exit 0, no shell in that session; next start with oobe-done -> shell launched, markers absent. Pending + OOBE always failing -> 10 runs, exit 1, no shell. oobe-done present -> shell at once, 0 OOBE runs. 2 failures then success -> 3 runs then restart.
- Not run: `make iso` + `uefi-install --oobe`. A concurrent `make iso` from another session was running on the shared tree (pid 68341, 14+ min at check time), so I started none; `test/uefi-install.py` has no `--oobe` variant (that is TASKS I04). No QEMU screenshot of the wallpaper.

Report:
- Files: `overlay/usr/bin/bulba-session` (+39/-2) and `de/bulba-oobe/src/main.rs` (+58/-7, shared with the oobe-illustrations hero work, kept). No other file changed; no git ops.
- Kept the dead run's correct work: oobe-mode marker before comp start (comp already reads `/run/bulba/oobe-mode` and `$XDG_RUNTIME_DIR/bulba-oobe-mode`, de/bulba-comp/src/splash.rs:29,99-110), foreground OOBE with 10-try bound, window `set_deletable(false)` + close-request Stop until finish, `nav.pop_to_page(&welcome)` startup fix.
- Finished the one wrong part: the OOBE session now restarts the session after success instead of exec'ing the shell in place. `bulba-oobe-apply` writes `User=<new user>` only as a drop-in for the next start (de/bulba-oobe-apply/src/main.rs:328-335); the running session is still the locked placeholder, so an in-session shell would run as the placeholder and the chosen keyboard layout would never reach the compositor. The sudoers restart grant is therefore still used.
- Units/sudoers: no change needed. `bulba-session.service` `Restart=on-failure` backs the 10-try bound; overlay sudoers line matches installer/bulba-install.sh:541.
- Finding F1 (out of partition, queued): bulba-comp places the OOBE window with its top-left at the output centre because `place_new_window` runs in `new_toplevel` when `window.geometry()` is still 0x0 (de/bulba-comp/src/shell/xdg.rs:46-63, de/bulba-comp/src/shell/mod.rs:467-475). Measured under `comp --winit` on a 1280x800 output: OOBE dark-region bbox 641,401-1279,799 and no accent Continue pixel on screen. Fix shape: re-place on first commit when the window is not fully inside an output, or use the committed size.
- Docs drift: docs/ARCHITECTURE.md:149-152 cites `bulba-session:87-109`; the loop is 87-109 and the restart block is 111-117.
