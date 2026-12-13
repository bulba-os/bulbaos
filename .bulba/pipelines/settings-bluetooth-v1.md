# settings-bluetooth v1 — claims against code tests tampering

BT hunks only de/bulba-settings/src/main.rs:
- Placement/index correct no off-by-one sidebar order Appearance/Top bar/Overview/Devices/Bluetooth/About main:986-993 stack order matches main:1001-1006 index map 4=>"bluetooth" _=>"about" main:1017-1024 Own Xvfb click-through all six rows correct headings sequence (Devices→Bluetooth→About included).
- Parsers match real bluetoothctl (5.88 cross-checked --help/strings: Controller %s (%s) devices property filter power scan info) parse_bluetooth_show main:472-502 handles Controller <MAC> (public) Name:/Alias: Powered: yes/no Discoverable: yes/no Err empty/no-controller parse_bluetooth_devices main:515-541 handles Device <MAC> <name…> nameless fallback dedup parse_bluetooth_info_connected main:544-551 matches Connected: yes bluetooth_power_arg main:553-555 true→on false→off (real power on/off).
- Async claim holds only Command::new("bluetoothctl") sites main:575+600 reached only fetch_bluetooth_snapshot (main:631) background() closures main:809-812+911-921 background main:701-716 byte-identical de/bulba-oobe/src/main.rs:157-172 (verified diff no output).
- Scan sequence code-read correct spawn scan on main:600-605 poll100×100ms main:606-612 kill+wait still running main:613-616 explicit scan off main:617 background via fetch_bluetooth_snapshot(scan=true) main:633-637.
- Adapter-absent apply_bluetooth_snapshot hides power SwitchRow scan row/button state Name/Address/Discoverable rows absent (main:748-763) shows Status+"No Bluetooth adapter found" (main:755,765) fetch_bluetooth_snapshot clears device rows (main:662-665) Own noadapter screenshot confirms no power/scan controls no device rows Non-blocking note generic "No paired devices" empty-state row still shows (main:785,863-866) not fake device/control row.
- Error path claim holds settings window ApplicationWindow+HeaderBar+NavigationSplitView (main:969,976,1008) grep no AdwToastOverlay widget (only explanatory comment main:825) Errors inline Status row (main:764-770 power errors injected main:915-917).
- Tamper check vs HEAD git diff HEAD deletions this file only4 pre-existing Displays lines HEAD's two tests (restores_saved_selections maps_theme_modes_to_color_schemes) intact verbatim main:1042+1151-1157 Added tests out-of-scope Displays test plus4 BT tests main:1079,1097,1107,1121 Nothing weakened skipped deleted.
- Line claims i1 report all verified exact (page815 parsers472/515 scan599 fetch631 tests1080/1098/1108/1122).

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-settings=7 passed0 failed0 ignored (rerun myself) cargo build -p bulba-settings PASS own Xvfb stub reruns1280x800 (/tmp/bt-verify/out/v1on-pg{0..5}-*.png v1no-pg4-bluetooth.png etc all viewed) on-state switch on+"Bluetooth is on"+adapter bulba-host/00:1A:7D:DA:71:13+Speaker Connected/Keyboard Paired·Not connected noadapter hidden controls+"No Bluetooth adapter found" diff settings background vs oobe:157-172 identical real bluetoothctl5.88 --help/strings checked (live show produced no output without DBus adapter used timeout).
Issues: none
