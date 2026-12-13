# sleep-quirk-db v1 — claims against code tests tampering

None blocking. Blind quirk sourcing removed only source bulba-sleep:9 /etc/bulba/sleep.conf HEAD additionally sourced quirk line19. Allowlist+counting bulba-sleep:147-165 (MEM_SLEEP digit-start charset HIBERNATE_DELAY USB_WAKE legacy mem/delay unknown/malformed/invalid increment quirk_ignored). Match/DMI :35-38,67-76,101-133 (user before shipped within exact/glob/default passes /sys/class/dmi/id fallback charset sanitize 128 cap). Per-key precedence metadata :6-14,150-168,326-336,409-410. Test helpers /tmp/f17/run-tests.sh:8-15,42-53,265-266 /tmp/f19/run-tests.sh:9-23,69-80,167-168 strict assertions path-only sandbox substitution fail-closed final counters no skip/xfail/weakening.

Agent: v1
Status: PASS
Evidence: bash -n rc0 sh -n rc0 bulba-sleep; shellcheck current rc1 only pre-existing SC1090 line9 vs HEAD rc1 2 SC1090 lines9,19 (0 new); /tmp/f17/run-tests.sh PASS53 FAIL0 rc0; /tmp/f19/run-tests.sh PASS54 rc0 skip0 both suites; scoped git diff HEAD bulba-sleep 165 insertions 8 deletions 1 file.
Issues: none
