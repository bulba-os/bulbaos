# timedated-pack fix2 f2 — implementer report

Files changed: scripts/split-systemd.sh only, +1 line :47 (usr/lib/systemd/systemd-hostnamed \ after systemd-timedated :46 same pattern). Other git status modifications pre-existing untouched. No git ops.

Agent: f2
Status: PASS
Evidence: df 73G (>15G) develop; binary exists buildroot/output/target/usr/lib/systemd/systemd-hostnamed -rwxr-xr-x 59416B unit ExecStart confirmed; grep before timedated/logind/resolved already packed (:46/:78/:94) hostnamed 0 hits no duplicates added. Test-first stub fixture (/tmp/opencode/f2-check.sh stub TOOL ROOT=real target RO OUT=/tmp): before exit1 7pass1fail (missing stage-core/systemd-hostnamed companions present). After bash -n ok sh -n ok (2pass); grep systemd-hostnamed 1 hit :47; fixture exit0 9 TOOLCALL 8/8 cmp stage-core (hostnamed binary timedated binary hostname1+timedate1 svc/conf hostnamed unit+socket) + extra 6/6 cmp stage-logind/stage-resolved (login1/resolve1 binary+companions). Total 14pass0fail after 0 skipped sources RO real target never real packing.
Report: split-systemd.sh:47 added hostnamed pack core timedated pattern; hostname1 companions/unit/socket already staged core now binary-backed fixing 203/EXEC activation. Risk diff vs HEAD also prior f1 companions not this task. Deliberately not done real .bulb packing/install test; timesync1/network1 companions out scope as v2.
