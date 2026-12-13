# timedated-pack fix2 reverify v2 — behaviour under split package missing binary unit start

No activation break hostname1 split. split-systemd.sh:47 packs systemd-hostnamed core (1 hit no duplicate), :62-63 hostname1 dbus service+conf, sweep :69-75 copies systemd-hostnamed.service+.socket+dbus-org alias (not :72 exclusion) stage-core. Staged ExecStart=/usr/lib/systemd/systemd-hostnamed resolves staged binary same core, 203/EXEC closed; dbus SystemdService=dbus-org.freedesktop.hostname1.service resolves alias. Neighbours unaffected timedated:46+timedate1:60-61 core, logind:79,84-85, resolved:95,98-99 staged units+companions. Deps unchanged :29 untouched diff fixture meta core [] all 7 others ["systemd-core"]. Polkit skip justified grep defconfigs (bulba/minimal/v3/.defconfig) 0 hits target no polkitd/pkaction .policy inert not needed activation (pre-existing systemd1.policy :59 untouched). Out-of-scope disclosed not hostname1 failure timesync1/network1 exist target 0 hits script absent stages as f1/f2 stated.

Agent: v2
Status: PASS
Evidence: sh -n+bash -n 2pass; target binaries hostnamed59416B/timedated51224B/logind/resolved/timesyncd -rwxr-xr-x present; ExecStart grep4/4 match staged; stub fixture rerun /tmp/opencode/f2-check.sh exit0 9 TOOLCALL RESULT pass8 fail0 skipped0; extra staged /tmp/opencode/f2-fixture.za0jGB/out hostname1 set6/6 (binary+service+socket+alias symlink->service+dbus svc/conf staged binary exec) timedate1/login1/resolve1 13/13 meta deps8/8 git diff test empty status no repo writes fixture.
Issues: none
