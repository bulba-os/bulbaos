# settings-sound v2 (retry) — behaviour under pipewire absent device hotplug mute

Gaps write-failure recovery:
- Missing binary (PATH without wpctl) Status "wpctl status failed: No such file or directory (os error 2)" "No audio server" row device/volume controls hidden process alive no panic intended state.
- wpctl status exits1 ("Could not connect to PipeWire") text Status No audio server row no controls no panic.
- wpctl status exits0 empty "Connected to PipeWire" "No output device" Volume/Mute disabled Input disabled "No application streams" Empty states correct "connected" claim rests only exit code0.
- Malformed status (bad ids nameless rows client container [vol: nope] video section) garbage rows skipped video nodes excluded one sink "Weird · Volume unknown" Applications only "Good stream · Volume 50%" No panic.
- set-volume exits1 call made (set-volume @DEFAULT_AUDIO_SINK@ 18%) Status "wpctl: failed to set volume" scale stays attempted value (scale region changed500px never reverted).
- set-mute exits1 set-mute @DEFAULT_AUDIO_SINK@1 logged Status "wpctl: failed to set mute" switch stays ON (497px change) nothing muted.
- get-volume exits1 Volume/Mute disabled no error text Status still "Connected to PipeWire" error dropped .ok() (main:1122-1127).
- No unwrap/expect/panic! sound code (main:934-1412) commit75a7f45 additive only (single - line diff header).

Agent: v2
Status: ISSUES
Evidence: cargo test -p bulba-settings10 passed0 failed0 ignored Runtime probes real binary Xvfb:99 stub wpctl scripts screenshots per-PID window (import -window) clicks xdotool scenarios no-binary connect-fail empty malformed get-volume-fail mute-fail volume-fail Code read main:934-1412 75a7f45 diff.
Issues: 1 [minor] Failed set-volume/set-mute leaves scale/switch attempted value only Status subtitle changes (main:1285-1292,1311-1318) mute switch can read ON while audio unmuted no revert no resync. 2 [minor] get-volume failure silently swallowed (main:1122-1127) controls disable no explanation Status still claims PipeWire connection. 3 [alpha-acceptable disclosed] no refresh/hotplug page reads once construction (main:1408) no refresh control timer device watch new devices external volume changes need app restart no recovery path issues1-2 acceptable alpha only if tracked. 4 [nit] empty/malformed wpctl status exit0 still "Connected to PipeWire" because server set command success alone (main:1120) empty device lists correct.
No crash hang blocker; issues1-2 only behavioural defects.
