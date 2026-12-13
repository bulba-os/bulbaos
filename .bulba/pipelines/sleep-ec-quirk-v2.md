# sleep-ec-quirk v2 — behaviour under EC absent default off malformed value

None breaking v2 angle. Tri-state trace (bulba-sleep:284-311 both legs before/independent battery-only block:327 AC=battery) unset/invalid param untouched na EC* *enabled masked generic leg (:308 only exempts =0) =1 EC masked *enabled+param1 =0 EC exempt/kept+param0. Invalid ignored+counted:167-171 stays empty init:44 after sleep.conf treated unset. Unknown model parse gated match(:137) EC_NO_WAKEUP empty no wake-ec log(:296)/status(:452) param untouched. Absent param absent+skipped rc0(:292-294) EC masking unaffected. Keep-set LID*/PWRB*/RTC*(:307) precedes EC leg(:308) untouched all states non-EC entries (XHC/USB0/GLAN) always masked (acpi=4 unset/=1/invalid acpi=3 at =0). Own probe =0+already-*disabled EC no disabled=EC write (no toggle-on :303) param still0 =1+EC absent wakeup list rc0 param still written1.

Agent: v2
Status: PASS
Evidence: sh /tmp/f20-ec/run-tests.sh PASS49 FAIL0 RC0 (unset-AC =1 AC+battery =0 AC+battery invalid unknown model EC-disabled-=1 absent-param). Own probe sh /tmp/f20-v2-probe.sh PASS16 FAIL0 RC0 (first md5 assertion probe-side fixture-truncation artefact corrected final-write+log check rerun clean). Fixture copies /tmp only no real apply run.
Issues: none
