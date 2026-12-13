# sleep-wake-lockdown v1 — claims against code tests tampering

None scoped diff. Verified bulba-sleep: wake_lockdown called apply after mem_sleep write + write_delay (179-181); F12 precedence untouched (0 deletions only USB_WAKE= added line8 before conf sourcing 9-21); ACPI keep-set LID*|PWRB*|RTC* lines120-122 SLPB never queued fixture only *enabled collected (line117) disabled entries never written name would re-enable (117-118,130); sysfs net/USB-HID masking battery ac=0 (140) AC sysfs/tools untouched BULBA_USB_WAKE=keep/USB_WAKE=keep|1|on guard141-143; ethtool/iw command -v guarded (157-158) failures counted not fatal (165,169); inventory per-device disabled= summary logs112,132,174.

Agent: v1
Status: PASS
Evidence: git diff --numstat HEAD bulba-sleep 122/0 (2 hunks 0 deletions); git diff HEAD 99-bulba wc-c 0; /tmp/f19/run-tests.sh PASS54 FAIL0 exit0 0 skipped; same harness repointed /tmp copy HEAD baseline PASS29 FAIL25 exit1 (assertions bite old code not tampered); bash -n 0 sh -n 0; shellcheck -S warning 2xSC1090 current (9,19)=baseline2x (8,18) no new; git diff HEAD bulba-sleep-test 0 lines (no repo test touched this file).
Issues: none
