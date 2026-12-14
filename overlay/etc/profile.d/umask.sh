# BulbaOS login-session umask.
#
# 022 is the desktop default that GNOME and every app shipped here assume:
# new files are 644 and directories 755, so sharing a file, reading it from a
# service or mounting the disk on another machine keeps working. A stricter
# 077 would surprise file sharing and break group workflows, and on this
# single-user desktop it adds little: $HOME is already 0700 (HOME_MODE=0700
# in the installer).
#
# The real protection comes from that home mode plus fs.protected_*,
# fs.suid_dumpable=0 and the rest of 98-bulba-security.conf, not from umask.
#
# Never loosen a stricter mask (for example UMASK 077 in /etc/login.defs or a
# root shell): only tighten a mask that still allows group/other writes.
current=$(umask)
if [ $(( 0$current & 0022 )) -ne $(( 0022 )) ]; then
	umask 022
fi
unset current
