# Keyboard shortcuts

Every binding below is read from the code on `develop` (snapshot 2026-12-14: the hash of the revision that last changed this file is in `git log -- docs/KEYBINDINGS.md`; later commits shift line numbers, so re-run the checker after touching the cited files). It covers `bulba-comp`, `bulba-shell`, `bulba-launcher`, `bulba-installer`, `bulba-oobe`, `bulba-boot` and `bulba-settings`. Each row cites the file and line where the key is matched. Nothing is inferred from documentation or habit: if a shortcut is not in a table for these apps, their code does not bind it. The "Not yet bound" section at the end lists the gaps explicitly. Shortcuts inside third-party apps (terminal, browser) are out of scope.

Conventions:

- "Super" is the logo modifier (Mod4): `modifiers.logo` in the compositor, `SUPER_MASK` in GTK.
- "Where" names the process and context that handles the key.
- `Source file:line` is machine-checked: the file exists, the line is in range, and the cited line (or range) contains the key token.
- Keys are matched as keysyms/keyvals (`de/bulba-comp/src/input_handler.rs:221`), so letter shortcuts follow the active keyboard layout.

Who sees a key first: `bulba-comp` runs `process_keyboard_shortcut` before forwarding a key to the focused client (`de/bulba-comp/src/input_handler.rs:241-250`), so compositor bindings win over the same combination inside an app window.

## Session and compositor (`bulba-comp`)

The session starts the compositor and then the shell (`overlay/usr/bin/bulba-session:46`, `overlay/usr/bin/bulba-session:126`).

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| Open the launcher | Super+Space | Session-wide | `de/bulba-comp/src/input_handler.rs:1591` |
| Open the terminal (`foot`) | Super+Enter | Session-wide | `de/bulba-comp/src/input_handler.rs:1588` |
| Open Settings | Super+S | Session-wide | `de/bulba-comp/src/input_handler.rs:1594-1596` |
| Open the control center | Super+C | Session-wide | `de/bulba-comp/src/input_handler.rs:1597-1599` |
| Cycle keyboard focus forward/backward | Alt+Tab / Shift+Alt+Tab | Session-wide | `de/bulba-comp/src/input_handler.rs:1600-1604` |
| Close the focused window | Super+Q | Session-wide | `de/bulba-comp/src/input_handler.rs:1581` |
| Switch to workspace 1-4 | Super+1..4 | Session-wide | `de/bulba-comp/src/input_handler.rs:1605-1609` |
| Move the pointer to output 1-9 | Super+Shift+1..9 | Session-wide | `de/bulba-comp/src/input_handler.rs:1610-1612` |
| Scale the output up by 0.25 | Super+Shift+P | Session-wide | `de/bulba-comp/src/input_handler.rs:1615` |
| Scale the output down by 0.25 | Super+Shift+M | Session-wide | `de/bulba-comp/src/input_handler.rs:1613` |
| Toggle window previews | Super+Shift+W | Session-wide | `de/bulba-comp/src/input_handler.rs:1617` |
| Rotate the output under the pointer | Super+Shift+R | Session-wide | `de/bulba-comp/src/input_handler.rs:1619` |
| Toggle the tint debug flag | Super+Shift+T | Session-wide | `de/bulba-comp/src/input_handler.rs:1621` |
| Toggle client/server-side decorations | Super+Shift+D | Session-wide | `de/bulba-comp/src/input_handler.rs:1623` |
| Switch VT | Ctrl+Alt+F1..F12 | udev sessions only | `de/bulba-comp/src/input_handler.rs:1583-1587` |
| Quit the compositor | Ctrl+Alt+Backspace | Session-wide | `de/bulba-comp/src/input_handler.rs:1579` |

Notes:

- `Ctrl+Alt+F1..F12` are the keymap's `XF86Switch_VT_1..12` keysyms. The code matches the keysym alone (`de/bulba-comp/src/input_handler.rs:1583-1587`) and calls `session.change_vt` (`de/bulba-comp/src/input_handler.rs:897`). The windowed backends (winit, X11) have no VT and log "Key action unsupported on on output backend" (`de/bulba-comp/src/input_handler.rs:802-806`, `de/bulba-comp/src/winit.rs:250`, `de/bulba-comp/src/x11.rs:301`).
- `Super+1..4` switch workspaces. `Super+Shift+1..9` run the `Screen` action, which moves the pointer to the centre of output N (`de/bulba-comp/src/input_handler.rs:901-925`).
- Keyboard focus also changes on a pointer click (`de/bulba-comp/src/input_handler.rs:278`). Alt+Tab cycles focus through the window stack, Shift+Alt+Tab reverses (`de/bulba-comp/src/input_handler.rs:1600-1604`).

## Shell (`bulba-shell`)

The shell is the fullscreen GTK window of the session (`overlay/usr/bin/bulba-session:126`). Its key controller runs only while the shell window has focus.

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| Toggle the overview | F1 | Shell window | `de/bulba-shell/src/main.rs:1876` |
| Toggle the overview | Super+Tab | Shell window | `de/bulba-shell/src/main.rs:1877` |
| Switch workspace right/left and show the overview | Super+Right / Super+Left | Shell window | `de/bulba-shell/src/main.rs:1882-1884` |
| Hide overview, calendar and control center | Escape | Shell window | `de/bulba-shell/src/main.rs:1891` |
| Open the launcher | Super+Space | Shell window, shadowed by the compositor | `de/bulba-shell/src/main.rs:1872` |
| Close the shell window | Super+Q | Shell window, shadowed by the compositor | `de/bulba-shell/src/main.rs:1895` |

Notes:

- The last two rows are shadowed in a real session: `bulba-comp` intercepts Super+Space and Super+Q first (`de/bulba-comp/src/input_handler.rs:1591`, `de/bulba-comp/src/input_handler.rs:1581`), so the shell handlers only run under another compositor.
- Workspace switching in the shell wraps modulo 4 (`de/bulba-shell/src/main.rs:1886`).
- The same panels also open from pointer clicks: logo button (`de/bulba-shell/src/main.rs:1139`), clock (`de/bulba-shell/src/main.rs:1171`), Bulba button (`de/bulba-shell/src/main.rs:1183`).

## Launcher (`bulba-launcher`)

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| Close the launcher | Escape | Launcher window | `de/bulba-launcher/src/main.rs:2163` |
| Move the selection up | Up | Launcher result list | `de/bulba-launcher/src/main.rs:2167` |
| Move the selection down | Down | Launcher result list | `de/bulba-launcher/src/main.rs:2171` |
| Move the selection up 5 rows | Page Up | Launcher result list | `de/bulba-launcher/src/main.rs:2175` |
| Move the selection down 5 rows | Page Down | Launcher result list | `de/bulba-launcher/src/main.rs:2179` |
| Jump to the first result | Home | Launcher result list | `de/bulba-launcher/src/main.rs:2183` |
| Jump to the last result | End | Launcher result list | `de/bulba-launcher/src/main.rs:2187` |
| Autocomplete the selected result | Tab | Launcher search | `de/bulba-launcher/src/main.rs:2191` |
| Open the selected result | Enter | Launcher | `de/bulba-launcher/src/main.rs:2195` |
| Clear the search | Ctrl+L | Launcher search | `de/bulba-launcher/src/main.rs:2205-2206` |
| Move the selection up | Ctrl+P | Launcher result list | `de/bulba-launcher/src/main.rs:2211-2212` |
| Move the selection down | Ctrl+N | Launcher result list | `de/bulba-launcher/src/main.rs:2217-2218` |

The launcher also closes when it loses focus (`de/bulba-launcher/src/main.rs:2240-2243`), not only on Escape.

## Installer (`bulba-installer`)

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| Go back one page, or close on Welcome/completion | Escape | Installer window, not while busy | `de/bulba-installer/src/main.rs:806-826` |
| Activate the page's default action | Enter | Every page (default widget) | `de/bulba-installer/src/main.rs:734-735` |
| Ignore a held Enter across a page switch | Enter | Installer window | `de/bulba-installer/src/main.rs:828-849` |
| Enter the disk list at the first/last row | Up / Down | Disk page, nothing selected | `de/bulba-installer/src/main.rs:223-229` |

Notes:

- Tab and Shift+Tab move focus, and Space toggles the focused control; those are GTK defaults, not app bindings.
- The destructive confirm button stays disarmed for 400 ms after the page switch (`de/bulba-installer/src/main.rs:208`).
- The arrow handling above is installed by the disk-list controller (`de/bulba-installer/src/main.rs:609-627`).

## OOBE (`bulba-oobe`)

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| No app-specific shortcut | none bound | OOBE window | `de/bulba-oobe/src/main.rs` (no key controller) |

Standard GTK/Adw behaviour applies (Tab moves focus, Enter activates the focused button, Escape closes dialogs), but the app binds nothing itself.

## Boot loader (`bulba-boot`)

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| Select recovery (hold) | Hold R | Boot menu | `boot/bulba-boot/src/main.rs:339-346` |
| Select recovery (immediate) | Recovery scan code | Boot menu | `boot/bulba-boot/src/main.rs:351-355` |
| Boot the selected entry | Enter | Boot menu | `boot/bulba-boot/src/main.rs:347-350` |
| Move the selection | Up / Down | Boot menu | `boot/bulba-boot/src/main.rs:356-363` |
| Jump to the first/last entry | Home / End | Boot menu | `boot/bulba-boot/src/main.rs:364-371` |

Notes:

- The recovery hold needs `HOLD_MS` = 1500 ms of R auto-repeat; a repeat gap over 750 ms restarts the hold (`boot/bulba-boot/src/logic.rs:3`, `boot/bulba-boot/src/logic.rs:8`, `boot/bulba-boot/src/logic.rs:36-40`). The immediate recovery code is the firmware input code `ScanCode::RECOVERY` (uefi-rs 0.41), not a printable key (pin: `boot/bulba-boot/Cargo.toml:17`).
- The menu stays invisible until a key arrives (`boot/bulba-boot/src/main.rs:250`). Any key cancels the 1600 ms auto-boot countdown (`boot/bulba-boot/src/main.rs:288`, `boot/bulba-boot/src/logic.rs:7`).
- The footer renders "↑↓ select · Enter boot · R recovery" (`boot/bulba-boot/src/main.rs:446`).

## Settings (`bulba-settings`)

| Action | Keys | Where | Source file:line |
|---|---|---|---|
| Focus the search box | Ctrl+F | Settings window | `de/bulba-settings/src/main.rs:3339-3341` |

Escape inside the search entry is GtkSearchEntry's stop-search; the handler clears the query and focuses the sidebar (`de/bulba-settings/src/main.rs:3331-3334`). Settings has no shortcuts page.

## Not yet bound (gaps)

- **Lock screen.** No lock screen exists and no shortcut starts one: no `swaylock`, `hyprlock`, `gtklock`, `bulba-lock` or ext-session-lock user in `de/*/src`, `overlay`, `packages`, `config` or `scripts`.
- **Super+Space duplication.** Both the compositor (`de/bulba-comp/src/input_handler.rs:1591`) and the shell (`de/bulba-shell/src/main.rs:1872`) handle it. The compositor wins, so the shell handler is dead in-session (retired to the launcher).
- **Super+Q duplication.** Same story: the compositor closes the focused window (`de/bulba-comp/src/input_handler.rs:1581`) and the shell's close handler (`de/bulba-shell/src/main.rs:1895`) never sees the key in-session.
- **Calendar from the keyboard.** The calendar only opens from a click on the clock (`de/bulba-shell/src/main.rs:1171`). The control center is on Super+C (`de/bulba-comp/src/input_handler.rs:1597-1599`) and on the Bulba button click (`de/bulba-shell/src/main.rs:1183`).
- **Settings shortcut page.** Settings has no shortcuts page and no keybinding editor (no "shortcut" match in `de/bulba-settings/src/main.rs`).
- **OOBE shortcuts.** None beyond toolkit defaults; see the OOBE section.
