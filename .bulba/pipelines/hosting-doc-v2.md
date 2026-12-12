# hosting-doc v2 — behaviour under stale numbers quota trigger misread

No breaks. Canonical recipes open: HOSTING:18,26 DECISION NEEDED, :28-30 r22 lean not decision, :37-43 both options, :45-46 pick one Q02 don't edit both. Matches r22:8,31. Not falsely resolved. Org tier not verified: :78-79 assumed Free-for-org until checked, :80-84 billing step + LFS rows change if tier differs, :145-146 open handover; matches r22:16,46; "free quota" :21,:125 tied §3 quotas not verified tier. Bandwidth not overclaimed: :53 no stated limit, :54 conflict caveat safe-cap, :58 AUP §9 excessive not guarantee CDN scale; mirrors r22:13-14,18,47. Triggers measurable: :135 ISO≥1.9GiB/>200MiB growth, :136 index→16MiB cap w/ shard before, :137 single .bulb >~500MiB, :138 throttle/AUP, :139 egress >80% soft (100GB/mo ex). Mirrors r22:36. LFS never consistent: :10,:21 Nothing Ever ~500 installs 20MiB exhaust free (r22 estimate), :83-84 clones pull binaries every dev machine; matches r22:3,34,47. Stale-tier handled :81-84 rows change decision doesn't.

Agent: v2
Status: PASS
Evidence: read HOSTING.md 170 lines + r22.md 47 lines; grep canonical/DECISION 2 hits (:18,:26); grep unlimited 3 hits (:53,:54,:58) caveats :54,:58; python trigger check 7/7 §6 (:135-139); numeric-pair 12/12 tokens both doc+r22 (ISO sizes, 487/308MiB, 31,927, 67,024, 19.5/48.8GiB, $0.07/$0.0875, 100GB, 250GiB); org-tier :78-84 assumed/until. Tests 0 run (v1 angle), 0 network, 0 failures.
Issues: none
