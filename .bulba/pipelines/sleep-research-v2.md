# sleep-research v2 — behaviour under spurious wake failed resume battery drain

Findings (≥6 code spot-checks):
- No drain/latency claimed w/o HW: r26:10 no drain numbers claimed; targets r26:27 TASKS:405-408 user bar labelled per-model HW only. r27:9-10 unmeasured budget proposed validate per model; r27:33 budgets allocations not measurements HW cycles 0. Code confirms nothing measured: 99-bulba:10,17 date +%s 1s, udev:356 log only, no Activate→presented delta.
- EC primacy flagged: r26:17 kernel-parameters opened did NOT locate, verify /sys/module/acpi/parameters/ec_no_wakeup target; r26:33 risks. Spot kernel/config:665 ACPI_EC=y exact; grep ec_no_wakeup only TASKS:410,413 + secondary doc. No primary shipped/cited.
- Booster ordering flagged: r26:25 not verified. Spot grep booster/resume ordering only r26 itself; bulba-install:194-197 builds initramfs only. No proof claimed.
- UKI LABEL flagged: r26:25 label can match different device PARTUUID safe. Spot build-uki:57 resume=LABEL=BULBAOS-SWAP vs install:147 mkswap -L, :172 PARTUUID, :213 resume=PARTUUID. Real flagged not fixed-presented.
- QEMU limits plain: r27:29 no S3/S0ix EC lid NVIDIA wifi HDA virtio differs rtcwake guest unsupported QEMU-valid excludes lid/frame all HW-only per model. Matches r26:28,32.
- Battery<20 boot-only correct: bulba-sleep:33-35 only apply; sole caller bulba-sleep.service:9 apply oneshot WantedBy multi-user:12. 99-bulba hook :6-20 never apply crossing<20 days later never retriggers.
- Sort-order correct: bulba-sleep:38 writes 99-bulba-local.conf; shipped 99-bulba.conf:5 3h. - sorts before . local first shipped wins last-sorted; status:54 cats only local. Quirks dir only README zero shipped matches r26:4.
- Drain math correct: sleep-test:16 (d/(h+s/3600))*100 adds planned to measured never /energy_full assumes100Wh matches r26 gap4 r27:27.
- F25/F26 match: TASKS:418 rename zz-bulba-local status effective battery at suspend-entry fixture+15%→20m (r26:4). TASKS:419 pct=dWh/fullWh pct/h (t1-t0)/3600000 charge*voltage fallback <1h indicative fixtures (r26 gaps1/4/5 r27:27). sleep.conf:3 MEM_SLEEP=auto confirms cmdline-deep path.

Agent: v2
Status: PASS
Evidence: read r26/r27 full, bulba-sleep, service, sleep.conf.d/99-bulba.conf, sleep.conf, 99-bulba hook, sleep-test, quirks listing, kernel/config:620-675, build-uki:57, bulba-install:124-197+213, udev:340-390, bulba-power, TASKS:404-419; greps resume/ec_no_wakeup (99 hits/20 files code build-uki:57+installer:147/172/213 only), apply caller=1 service only, booster-ordering=r26 itself only. 8 spot-checks 0 discrepancies. 0 builds/tests/HW/edits; git status clean sleep files+TASKS (test/secureboot.sh pre-existing M outside angle).
Issues: none
