#!/bin/bash
# BulbaOS recovery gate (rescue.service ExecStart via 10-bulba-gate.conf).
# Prompts up to 3 times, verifying the entered password against the
# shadow SHA512 ($6$) hash of any unlocked wheel user by regenerating
# it with busybox mkpasswd (same crypt(3) input: salt extracted from
# the hash, including a rounds=... prefix). Only on a match does this
# exec an interactive root shell; root itself stays locked, so after
# 3 failures (or when no wheel password exists, e.g. before OOBE sets
# one) it exits nonzero and no shell is offered. The wheel account
# already has sudo to root, so this grants no new credential class.
set -u
export HOME=/root
export HISTFILE=/dev/null
trap '' INT QUIT

verify() { # $1 = $6$ shadow hash, $2 = entered password
	case "$1" in
	'$6$'*) ;;
	*) return 1 ;;
	esac
	rest=${1#\$6\$}
	salt=${rest%\$*}
	[ -n "$salt" ] || return 1
	computed=$(printf %s "$2" | /usr/bin/mkpasswd -m sha512 -S "$salt" -P 0 2>/dev/null) || return 1
	[ -n "$computed" ] && [ "$computed" = "$1" ]
}

wheel_hashes() {
	members=""
	while IFS=: read -r gname _ _ gmembers; do
		[ "$gname" = wheel ] && members=$gmembers
	done < /etc/group
	[ -n "$members" ] || return 0
	oldifs=$IFS
	IFS=,
	for user in $members; do
		IFS=$oldifs
		[ -n "$user" ] || continue
		while IFS=: read -r suser shash _; do
			[ "$suser" = "$user" ] || continue
			case "$shash" in
			'$6$'*) printf '%s\n' "$shash" ;;
			esac
		done < /etc/shadow
		IFS=,
	done
	IFS=$oldifs
}

hashes=$(wheel_hashes)
if [ -z "$hashes" ]; then
	echo "BulbaOS recovery: no wheel user password is set; complete first-boot setup, then retry." >&2
	exit 1
fi

attempt=0
while [ "$attempt" -lt 3 ]; do
	attempt=$((attempt + 1))
	pw=""
	if ! IFS= read -r -s -p "BulbaOS recovery password: " pw; then
		echo >&2
		echo "BulbaOS recovery: authentication failure (attempt $attempt/3)" >&2
		continue
	fi
	echo >&2
	ok=1
	for h in $hashes; do
		if verify "$h" "$pw"; then
			ok=0
			break
		fi
	done
	unset pw hashes
	if [ "$ok" -eq 0 ]; then
		echo "BulbaOS recovery shell unlocked"
		export PS1='bulba-recovery# '
		exec /bin/bash --norc -i
	fi
	echo "BulbaOS recovery: authentication failure (attempt $attempt/3)" >&2
	hashes=$(wheel_hashes)
done
echo "BulbaOS recovery: authentication exhausted; no shell offered." >&2
exit 1
