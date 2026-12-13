# roadmap-refresh reverify v2 — behaviour under stale claims HW gates overstated

No dishonesty found.
(1) DONE trace 10/10 spot-checked pipeline+commit pairs all-PASS state cat-file -t=commit subject matching claim uki-first-installer/65f60fd "UKI-first install…(B01)" sleep-wake-lockdown/7f882d1 "(F19)" recipes-wave-core/c13664a macbook-research/4ba26cc sleep-research/f9377c9 pipewire-defaults/7336749 mesa-drift/4edaa81 resume-hardening/8bee95e secureboot-enroll/862dded sign-boot/9650872 comprehensively all48 §1 lead names map all-PASS states all47 distinct §1 hashes commits.
(2) §2 completeness (ROADMAP:191) recount now58 state files=47 all-PASS+11 non-PASS §2 lists exactly those11 none missing/extra only stale detail roadmap-refresh itself (ROADMAP:227 stage1/v2 ISSUES recount vs now stage2/f1 PASS after reset commit886ddff08:40:52Z i.e. after08:38:49Z recount) covered timestamped header not hidden claim.
(3) Gaps/HW gates present qualified F19 code slice HW gate open (ROADMAP:138) §3 item3 F19 8h S3+D06 deferred (:251) B08 firmware gate (:237) NVK RTX50 wake timing all marked unmeasured/open grep hardware-verified|verified on hardware|proven on hardware=0 matches rc1 every "hardware" mention gate/negation.
(4) Q17 (ROADMAP:305) exactly1 PASS row (B01 only)5 NOT MET cross-checked B01 ticked+uki-first-installer all-PASS E15/Q02/N01/N06 unticked M08 harness PASS-state gate FAIL BOOT_TIME:307,406,490 overall NOT READY (:312) correct.
(5) Catalog (ROADMAP:309) ls recipes/=57 entries=55 dirs+INDEX.toml/README.md tracked dirs55 tree dirs55 55/55 correct<100.
(6) Disk (ROADMAP:3) stated55GiB free/89% on464GiB 08:38:49Z arithmetically plausible (df ceil% used/(used+avail)≈88.1–89%) now08:55Z df=47G avail/90% drift disclosed timestamp explained post-recount build activity (build/bulbaos.iso buildroot/output modified after11:38:49+03) not presented current.

Agent: v2
Status: PASS
Evidence: python recount58 total/47 all-PASS/11 non-PASS (0 fail0 skip) matching §2 list11/11 git cat-file -t+log -1 --format=%s10 spot pairs10/10 commit+subject match plus47/47 §1 hashes commits grep HW-verified patterns0 matches Q17 table parse1 PASS/5 NOT MET vs TASKS-100 ticks+pipeline states ls recipes+git ls-files recipes/55 tracked dirs/55 tree dirs df -BG now464G/411G used/47G avail/90% at2026-12-13T08:55Z vs timestamped55GiB/89% 08:38:49Z judged plausible timestamped drift Read-only no edits.
Issues: none
