# sleep-ec-quirk i1 (general) — implementer report

Done. One file changed additive only (overlay/usr/bin/bulba-sleep +42/-0) EC_NO_WAKEUP added F17 quirk allowlist (0|1 only invalid ignored+counted like peers init after sleep.conf so matched-quirk-only) wake_lockdown EC leg sleep: wake-ec apply log ec_no_wakeup= in status when quirk matches. No git operations other dirty files pre-existing/concurrent untouched.
Semantics chosen (documented bulba-sleep wake_lockdown comment AC+battery identical both legs) generic F19 masks EC* AC+battery so =1 alone no-op observable effect verified kernel target (kernel/linux-7.3.6/drivers/acpi/ec.c:140 module_param(ec_no_wakeup,bool,0644) CONFIG_ACPI_EC=y kernel/config:665 masks EC GPE suspend_noirq/blocks mark-gpe-for-wake s2idle):
unset/invalid: /proc/acpi/wakeup EC* masked if *enabled (F19 generic) module param untouched
1: masked if *enabled (never toggles disabled) write1 if present
0: exempt/kept write0 if present
Deferred not faked per-model acpi.ec_no_wakeup=1 cmdline generation installer/UKI (cmdline fixed+signed build needs UKI regen) F20 HW gate (same-laptop A/B drain with/without quirk per-model only never global). No drain claim slice.

Agent: i1
Status: PASS
Evidence: Red first /tmp/f20-ec/run-tests.sh before PASS30 FAIL19 (all failures new assertions). After PASS49 FAIL0 (unset baseline unchanged AC =1 mask+param AC+battery =0 kept+param AC+battery invalid2 ignored_keys1 treated unset unknown model no effect already-disabled EC never written param set absent param best-effort rc0). Regressions /tmp/f19/run-tests.sh PASS54 FAIL0 RC0 /tmp/f17/run-tests.sh PASS53 FAIL0 RC0. sh -n/bash -n OK shellcheck identical baseline (single pre-existing SC1090 line9 no new codes) df47G free.
Report Consumer slice complete bulba-sleep only (+42/-0) allowlist tri-state documented code EC* exemption =0 enabled-only toggle preserved =1 module-param write best-effort param=ok|fail|absent logging (absent/fail counted skipped) status ec_no_wakeup=unset|0|1 when matched. Risks runtime module-param effect target kernel fixture-verified only (sed copies) real drain benefit/per-model quirk data remain behind F20 HW A/B gate per-model cmdline deferred installer/UKI regen.
