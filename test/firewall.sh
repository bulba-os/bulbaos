#!/bin/sh
# Host-side checks for the firewall overlay (no QEMU):
#   nft syntax, systemd unit verify, bulba-net-audit stub fixtures.
# Behavioural gate: `make iso` + `python3 test/uefi-install.py`.
set -u
cd "$(dirname "$0")/.."

fail=0
ok() { printf 'ok   %s\n' "$1"; }
bad() { printf 'FAIL %s\n' "$1"; fail=$((fail + 1)); }

TMP=$(mktemp -d) || exit 1
trap 'rm -rf "$TMP"' EXIT

# 1. The nftables ruleset parses (nft -c needs CAP_NET_ADMIN: use a user+net ns).
if command -v nft >/dev/null 2>&1; then
	if unshare -rn true 2>/dev/null; then
		if unshare -rn nft -c -f overlay/etc/nftables/bulba.nft >"$TMP/nft.out" 2>&1; then
			ok "nft -c overlay/etc/nftables/bulba.nft"
		else
			bad "nft -c overlay/etc/nftables/bulba.nft"
			cat "$TMP/nft.out"
		fi
	else
		echo "skip nft -c (no unprivileged netns; rerun as root)"
	fi
else
	echo "skip nft -c (nft not installed)"
fi

# 2. Both units verify against a staged root carrying their ExecStart binaries.
if command -v systemd-analyze >/dev/null 2>&1; then
	root=$TMP/root
	mkdir -p "$root/etc/systemd/system" "$root/usr/bin" "$root/usr/sbin"
	cp overlay/etc/systemd/system/bulba-firewall.service overlay/etc/systemd/system/bulba-net-audit.service "$root/etc/systemd/system/"
	for exe in usr/bin/bulba-net-audit usr/sbin/nft usr/sbin/modprobe usr/sbin/insmod; do
		printf '#!/bin/sh\nexit 0\n' >"$root/$exe"
		chmod 755 "$root/$exe"
	done
	if systemd-analyze --root="$root" verify /etc/systemd/system/bulba-firewall.service /etc/systemd/system/bulba-net-audit.service; then
		ok "systemd-analyze verify (bulba-firewall + bulba-net-audit)"
	else
		bad "systemd-analyze verify (bulba-firewall + bulba-net-audit)"
	fi
else
	echo "skip systemd-analyze verify (not installed)"
fi

# 3. Audit helper stub fixtures: allowlist match, unknown listeners,
#    missing allowlist, unreadable input. Audit only: always exit 0.
audit=overlay/usr/bin/bulba-net-audit
allow=overlay/etc/bulba/net-allowlist.conf
cat >"$TMP/ss-ok" <<'EOF'
Netid State  Recv-Q Send-Q Local Address:Port Peer Address:Port Process
udp   UNCONN 0      0      127.0.0.53%lo:53  0.0.0.0:*     users:(("systemd-resolve",pid=512,fd=13))
tcp   LISTEN 0      4096   127.0.0.53%lo:53  0.0.0.0:*     users:(("systemd-resolve",pid=512,fd=14))
udp   UNCONN 0      0      0.0.0.0:68        0.0.0.0:*     users:(("NetworkManager",pid=600,fd=20))
udp   UNCONN 0      0      [::]:546          [::]:*        users:(("NetworkManager",pid=600,fd=21))
EOF
cat >"$TMP/ss-bad" <<'EOF'
Netid State  Recv-Q Send-Q Local Address:Port Peer Address:Port Process
tcp   LISTEN 0      128    0.0.0.0:4444      0.0.0.0:*     users:(("nc",pid=777,fd=3))
tcp   LISTEN 0      128    [::]:22           [::]:*        users:(("sshd",pid=800,fd=4))
EOF

out=$(BULBA_NET_ALLOWLIST=$allow "$audit" "$TMP/ss-ok" 2>&1); rc=$?
case "$out" in
	*"listening sockets: 4, unexpected: 0"*)
		[ "$rc" = 0 ] && ok "audit: allowlisted listeners -> unexpected: 0" || bad "audit: allowlisted rc=$rc" ;;
	*) bad "audit: allowlisted listeners -> unexpected: 0 (got: $out)" ;;
esac

out=$(BULBA_NET_ALLOWLIST=$allow "$audit" "$TMP/ss-bad" 2>&1); rc=$?
case "$out" in
	*"warning: unexpected listener tcp 0.0.0.0:4444"*"warning: unexpected listener tcp [::]:22"*"listening sockets: 2, unexpected: 2"*)
		[ "$rc" = 0 ] && ok "audit: unknown listeners warned, audit-only exit 0" || bad "audit: unknown listeners rc=$rc" ;;
	*) bad "audit: unknown listeners warned (got: $out)" ;;
esac

out=$(BULBA_NET_ALLOWLIST=$TMP/missing "$audit" "$TMP/ss-ok" 2>&1); rc=$?
case "$out" in
	*"allowlist not readable"*"unexpected: 4"*)
		[ "$rc" = 0 ] && ok "audit: missing allowlist warns, no failure" || bad "audit: missing allowlist rc=$rc" ;;
	*) bad "audit: missing allowlist (got: $out)" ;;
esac

"$audit" "$TMP/does-not-exist" >/dev/null 2>&1; rc=$?
[ "$rc" = 1 ] && ok "audit: unreadable ss input -> exit 1" || bad "audit: unreadable ss input rc=$rc (want 1)"

if [ "$fail" = 0 ]; then
	echo "firewall checks PASS"
else
	echo "firewall checks FAIL: $fail"
	exit 1
fi
