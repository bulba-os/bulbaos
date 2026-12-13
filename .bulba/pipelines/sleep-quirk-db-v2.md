# sleep-quirk-db v2 — behaviour under malformed quirk BIOS mismatch unknown model

All /tmp fixture copies real apply never:
- Malicious safe bulba-sleep:139-167 read+case never sources. Own probe P1 (EVIL=$(touch…) KEY=`touch…` MEM_SLEEP=$(…) HIBERNATE_DELAY=3h;touch… USB_WAKE=mask$(…) malformed unknown) rc0 all3 markers absent legit MEM_SLEEP=deep retained ignored_keys=7. P1b malicious MODEL=$(touch…)… not executed quirk=none conf intact. Allowlist/invalid bulba-sleep:150-165.
- Unknown/BIOS mismatch sane match string "<sys_vendor> <product_name>" (:97-99,120); exact wrong OtherVendor* vendor-only exact Test Vendor → quirk=none conf intact. Vendor-only glob Test Vendor* *Test Book match.
- Glob disclosed risks classification :110-116 pattern :121-127 LC_ALL=C :46-47. Probes [Tt]est… [!X]est… …Boo? match lowercase test… TEST* do not (case-sensitive disclosed header :20 names *? [ not spell case-sensitivity in-code); unclosed [Test… rc0 no match no crash.
- Missing DMI+dirs :67-77,105 tolerate probe P5 rc0 quirk=none conf s2idle/7h applied.
- EVIDENCE empty/spaces-only warn exactly once (:145-149,168,326) present silent. F17 missing/present P2 adds empty/spaces.
- Precedence/F19 quirk after sleep.conf (:9,160-164) battery quirk USB_WAKE=mask beats conf keep (P6a) conf1 (P6b) HID disabled; bogus quirk ignored (ignored_keys=1) conf keep retained (P6c); quirk keep HID enabled (P6d).

Agent: v2
Status: PASS
Evidence: sh -n/bash -n rc0; /tmp/f17/run-tests.sh PASS53 FAIL0 rc0; /tmp/f19/run-tests.sh PASS54 rc0; own probe /tmp/v2-probe/run.sh PASS68 FAIL0 rc0 (first run63/5 probe-side $(U) early-expansion bug fixed rerun clean markers /tmp/v2-marker* absent after).
Issues: none
