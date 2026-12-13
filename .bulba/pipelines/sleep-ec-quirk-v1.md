# sleep-ec-quirk v1 — claims against code tests tampering

No breaks. bulba-sleep:44 clears EC_NO_WAKEUP after sleep.conf sourcing:9 only matched-quirk parser (:137-176 gated qk_match) can set. Allowlist:167-171 exactly 0|1 other increments quirk_ignored leaves unset. Semantics:284-311 match table unset skips param write (param=na) EC* generic masking =1 writes1 if present masks EC* =0 writes0 if present exempts EC* (:308) all outside battery-only block AC/battery identical. Toggle ABI preserved /proc collection:302-305 only *enabled already-disabled EC never written param leg(:285) still applies. Param outcomes ok|fail|absent:287-293 fail/absent increment wl_skip (init:256 reported:361) fail branch code-verified reading not fixture-exercised. Status ec_no_wakeup=:452 wake-ec log:296-298 gated quirk_file. Kernel spot-check linux-7.3.6/drivers/acpi/ec.c:140 module_param(ec_no_wakeup bool0644) kernel/config:665 CONFIG_ACPI_EC=y both present claimed. Tamper target-file diff purely additive no existing line altered/removed.

Agent: v1
Status: PASS
Evidence: git diff --numstat HEAD bulba-sleep 42/0 (+42/-0 only 7 additive hunks) bash -n OK sh -n OK shellcheck1 warning SC1090 line9 identical HEAD baseline (verified git show HEAD copy same single warning no new codes) /tmp/f20-ec/run-tests.sh PASS49 FAIL0 rc0 /tmp/f19 PASS54 /tmp/f17 PASS53 no SKIP any run kernel grep/sed read-only above.
Issues: none
