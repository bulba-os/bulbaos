# sleep-wake-lockdown v2 — behaviour under RTC lid power button preservation missing tools

All fixture runs sedded copies /tmp real apply never /sys:
- RTC never masked bulba-sleep:120-122 LID*|PWRB*|RTC*) continue after *enabled gate :116-119. Fresh grep every fixture output disabled=(RTC|LID|PWRB|SLPB) no lines rc1; only disabled= EC/GLAN/USB0/XHC ×5 each (battery/AC/keep/conf/toolfail).
- LID/PWRB preserved already-disabled never toggled on: same gate :116-119 skips non-*enabled before writing *disabled entry (fixture SLPB run-tests:48,94) never written. Own probe preserved-only tree (LID0 *disabled PWRB+RTC *enabled no maskable) rc0 wake-mask acpi=0 fixture wakeup byte-identical after apply (toggle write would truncate) LID0 still *disabled RTC still *enabled. Positive control same probe added enabled XHC → disabled=XHC acpi=1 fixture exactly XHC probe detects writes.
- Idempotent run2 suite batt/out2 acpi_total=8 acpi_enabled=3 (LID0/PWRB/RTC remain) wake-mask acpi=0 sysfs_usb=0 net=0 zero wake-acpi disabled= lines; harness flips masked *disabled between runs (run-tests:108-115) matching kernel toggle ABI bulba-sleep:60-64.
- AC→battery limitation real disclosed: wake_lockdown only apply (bulba-sleep:181); apply-delay (:184-186) write_delay only suspend hook pre only apply-delay (99-bulba:64). AC-boot→battery not re-masked suspend entry until next apply. Matches disclosure i1:8.
- Missing tolerated exit0 minimal fixture (wakeup sys/bus sys/class/net removed PATH cat/tr/mkdir/rm only) rc0 inventory zero skipped=1 stderr0 guarded :99-101 :103/:108 [ -e ]||continue command -v :157-158. Tool failures TOOL_RC=1 rc0 tools_fail=3 sysfs still disabled.
- Storage/non-HID untouched sysfs loop only usb/hid + wl_is_usb_hid (:72-81,145-150); battery run USB storage 1-2 (bInterfaceClass08) generic PCI 0000:00:14.0 both still enabled (suite run-tests:98-99 re-checked).

Agent: v2
Status: PASS
Evidence: /tmp/f19/run-tests.sh rc0 PASS54 FAIL0 (includes sh-n/bash-n battery mask run2 AC untouched keep variants toolfail minimal); BASE=/tmp/f19-test.1k1FAa grep disabled=(RTC|LID|PWRB|SLPB) all fixtures no lines rc1 only EC/GLAN/USB0/XHC×5; own probe /tmp/v2-probe.sh rc0 11/11 ok (preserved-only byte-identical disabled LID0 not toggled enabled RTC untouched XHC positive control masked fixture R=/tmp/v2probe.Fo7wmv); minimal rc0 skipped1 err0; storage/PCI enabled after battery; limitation structure bulba-sleep:181,184-186 99-bulba:64 vs disclosure i1:8. No skips suite. No repo edits verifier fixture copies only.
Issues: none
