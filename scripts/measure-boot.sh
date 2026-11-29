#!/bin/sh
set -u

log=${BULBA_BOOT_LOG:-/var/log/bulba-boot.txt}
if ! : >"$log"; then
	printf 'measure-boot: cannot write %s (run as root)\n' "$log" >&2
	exit 1
fi
exec >>"$log" 2>&1

printf 'BulbaOS boot report - %s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null || echo unknown-time)"

run() {
	printf '\n$ %s\n' "$*"
	"$@" || printf '[exit %s]\n' "$?"
}

if command -v systemd-analyze >/dev/null 2>&1; then
	run systemd-analyze
	run systemd-analyze blame
	run systemd-analyze critical-chain
else
	printf '\nsystemd-analyze: not installed\n'
fi

if command -v systemctl >/dev/null 2>&1; then
	run systemctl --failed --no-pager
else
	printf '\nsystemctl: not installed\n'
fi
