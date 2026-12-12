# r20 addendum — N21/N22 max-refresh default + permanent user override

(Insert before task 1 of main r20 report.)

## 1. Current pick (`connector_connected`, `udev.rs:960`, boot + every hotplug via scanner :1219)
```rust
let mode_id = connector.modes().iter()
    .position(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
    .unwrap_or(0);   // udev.rs:1038-1042
let drm_mode = connector.modes()[mode_id];   // :1044
let wl_mode = WlMode::from(drm_mode);        // :1045, refresh in mHz (smithay/src/output.rs:83-97)
output.set_preferred(wl_mode);               // udev.rs:1065
output.change_current_state(Some(wl_mode), None, None, Some(position)); // :1066
... initialize_output(crtc, drm_mode, ...)   // :1111-1113
```
Defects: (a) refresh never compared, PREFERRED first enumeration position; (b) fallback modes()[0]; (c) **no `add_mode` anywhere** (grep bulba-comp = 0), `set_preferred` pushes only that one mode (smithay output.rs:294-300), so wl_output advertises exactly one mode — a 144Hz mode at same resolution invisible to clients. EDID preferred timing refresh = panel's declared timing refresh; nothing guarantees max at that size (same resolution recurs 60/120/144/165Hz). Preferred@60 + higher listed = silently stuck 60Hz today, unfixable from clients.

## 2. Exact selection change
Replace udev.rs:1038-1045 with pure unit-testable `select_mode(modes) -> &Mode` (same block, feeds wl_mode :1045 and drm_mode initialize_output :1113):
- target size = first PREFERRED mode size (native), else max w*h;
- among that size exclude interlaced (ModeFlags::INTERLACE; smithay output.rs:99-101 doubles interlaced refresh so naive max picks interlaced), max WlMode refresh mHz, tie-break PREFERRED then lower pixel clock;
- advertise all: `for m in connector.modes() { output.add_mode(WlMode::from(m)) }` before set_preferred :1065 (dedup built-in smithay add_mode :303-308, equality size+refresh output.rs:79-87), keep change_current_state :1066.

## 3. Permanent per-connector override (N22)
Existing ~/.config/bulba/* pattern: atomic tmp+rename writer (bulba-settings:8-23), plain theme/dock/blur/topbar (:43,58,105,120), shell reads same dir (bulba-shell:378)creates (:1520-1523). New `~/.config/bulba/display.conf`, section per connector keyed EDID serial → make+model → output name (read udev.rs:979-983 name, :1005-1020 make/model/serial display_info). Read at top of else-branch connector_connected (:1037 before selection): exact size+refresh match → use verbatim both modes, log `override applied`; no match → auto + warn log never fail. Same fn boot+hotplug so persistence needs no watcher; live re-apply needs D07 IPC (N24), file read at init v1. Settings writes file directly; scale/VRR same section (extends N18/N11).

## Tasks/gates (Task 0 before main task 1; independent of VRR)
- T0a select_mode + advertise-all (udev.rs:1038-1045,1065). Unit fixtures: [1080p60 PREF,1080p144,1080p240,1440p60]→1080p240; [1440p60 PREF,1440p165]→165; [1080p60 PREF dup]→PREF; interlaced 1080p120i vs 60p→60p. Log `mode selected <WxH>@<mHz> (preferred size, max refresh)` grep-asserted.
- T0b display.conf read connector_connected. Gate fixture 1920x1080@120000 → `override applied` 120Hz despite 240 available; mismatch → auto+warn; absent → auto.
- HW gate: 144/165/240Hz panel journalctl -g 'mode selected' shows max mHz (144000/165000/240000), IPC/mode dump current=max, modetest -D /dev/dri/cardN -c active refresh matches; set 120Hz reboot+hotplug still 120Hz; delete file auto returns. Interacts main task2: frame_duration (udev:1334) + VRR max derive from selected mode → T0a before N11 rework.

Agent: r20 (addendum)
Status: PASS
Evidence: main r20 greps (tearing=1 comment, adaptive=0, color_management=0, hdr=0, bpc=0 backend/drm, bulba vrr=0, builds=0). Addendum reads udev:960-1070, smithay output.rs:75-118,290-308,350-353; greps add_mode bulba-comp=0, .config/bulba pattern shell/settings, TASKS N21/N22 :328-335. Edits=0 builds=0.
Report (addendum): Mode pick first-PREFERRED-or-[0], refresh never compared, only one mode advertised (udev:1038-1045,1065 + output.rs:294-300, no add_mode) caps 144/165/240 panel at EDID timing refresh. Fix pure select_mode (preferred size→max non-interlaced refresh, tie preferred-then-clock), add_mode all, same choice to initialize_output :1113. Override ~/.config/bulba/display.conf keyed EDID serial/make/model read connector_connected :1037 boot+hotplug verbatim; auto only no-match. HW gate journal+modetest max mHz, manual 120 survives reboot/hotplug, delete→auto. Main r20 stands: VRR needs-code udev:1405/1332-1494/1647 no wl_output adaptive-sync; tearing/HDR blocked Smithay protocol absence (XML in wayland-protocols 0.32.13); 10bpc formats default udev:110-115,906-910 but connector bpc never set; fractional wired state:768 default scale None udev:1066; libinput config API unused.
