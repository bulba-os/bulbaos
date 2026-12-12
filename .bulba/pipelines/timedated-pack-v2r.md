# timedated-pack reverify v2 — behaviour under split package missing binary unit start

1. split-systemd.sh:61-62 packs hostname1.service+conf core, core sweep :68-74 copies systemd-hostnamed.service+.socket+dbus-org alias stage-core, but no pack list includes usr/lib/systemd/systemd-hostnamed. Target unit ExecStart=/usr/lib/systemd/systemd-hostnamed fails split packages (203/EXEC D-Bus activation org.freedesktop.hostname1). Other three sound: timedate1 binary+companions core (:46,:59-60), login1 binary+unit+companions logind (:78,:81,:83-84 alias symlink core via sweep covered logind→core dep), resolve1 binary+unit+companions resolved (:94,:96,:97-98 unit Alias=dbus-org.freedesktop.resolve1.service no alias symlink target itself pre-existing).
2. Group deps unchanged sound: :29 identical HEAD/worktree (core [], others ["systemd-core"]); stub metas confirm.
3. Polkit skip justified: .policy timedate1/login1/resolve1/hostname1 exist inert target, polkit absent (evidence) skipping loses nothing; pre-existing systemd1.policy :58 untouched.
4. timesync1/network1 service+conf exist target absent script+stub stages timesyncd/networkd (0 files), f1 disclosed deliberately out audit scope not hidden.

Agent: v2
Status: ISSUES
Evidence: ls target dbus-1/{system-services,system.d}/org.freedesktop.{timedate1,login1,resolve1,hostname1}.* 8/8 present 0 fail; sh -n+bash -n exit0 2pass; stub-TOOL ROOT=real target RO OUT=/tmp/opencode/v2-stub/out exit0 9 TOOLCALL cmp staged vs target 8/8 pass (timedate1+hostname1→core login1→logind resolve1→resolved) binaries stages timedated1 logind1 resolved1 hostnamed0; git diff HEAD companions :59-62/:83-84/:97-98 binary:46 deps:29 unchanged; grep polkit defconfigs 0/0 .config BR2_PACKAGE_POLKIT not set SYSTEMD_POLKIT not set BR2_DEFCONFIG bulba; grep timesync1|network1 script exit1 absent stub stages 0; no test split-systemd none skipped/deleted/weakened by verifier 0 skipped.
Issues: 1. split-systemd.sh core omits usr/lib/systemd/systemd-hostnamed while :61-62 advertise hostname1 activation :68-74 stage unit/socket/alias, hostname1 D-Bus activation breaks split; add hostnamed binary core pack list.
