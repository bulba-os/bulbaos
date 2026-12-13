# loader-default-refind v1 — claims against code tests tampering

Findings none loader-default scope. installer:279 default bulba.conf; :301 default_selection bulbaos.efi. test:163 exact grep -qx 'default bulba.conf' same strength replaced exact-line. test:164 only adds default_selection check retains prior refind checks. test:223,227-228 precondition escaped-dot sed re-check default bulba-recovery.conf exact. test:237-238 stage /tmp/refind-default append SUDO sh -c both post-append greps retained :239-240. Concurrent enroll hunks not judged.

Agent: v1
Status: PASS
Evidence: bash -n exit0 py_compile exit0 stale scan default bulba without .conf excluding bulba-recovery+bulba\.conf forms 0 matches installer+test; needed tuple test:199 identical HEAD diff empty no skip/xfail/assert-True test diff; ISO mtime 2026-12-13 06:04:46 newer installer05:47:29 no rebuild instructions; systemd-boot gate attempt1 exit0 4m30s artifacts bulba-uefi-test-o__awt3_ both PASS lines 0 reruns; refind gate attempt1 exit0 4m30s artifacts bulba-uefi-test-q4l89661 both PASS incl recovery rescue markers recovery.serial.log 0 reruns; tracked git status unchanged verifier.
Issues: none
Manager note: code commit for installer/test deferred until secureboot-enroll pipeline completes (shared installer file hunks), then single commit.
