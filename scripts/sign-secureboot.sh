#!/bin/sh
# Sign BulbaOS EFI binaries with the project db key.
# Called by mkiso after the target tree and kernel image are ready.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
KEYS=${BULBA_KEYS:-$ROOT/keys}
TARGET=${1:-$ROOT/buildroot/output/target}
IMAGES=${2:-$ROOT/buildroot/output/images}

[ -s "$KEYS/db.key" ] && [ -s "$KEYS/db.crt" ] || {
	echo "secureboot: no db key in $KEYS, skipping signing" >&2
	exit 0
}
command -v sbsign >/dev/null 2>&1 || {
	echo "secureboot: sbsign not installed, skipping signing" >&2
	exit 0
}

sign_one() {
	f=$1
	[ -f "$f" ] || return 0
	if sbsign --key "$KEYS/db.key" --cert "$KEYS/db.crt" --output "$f.signed" "$f" >/dev/null 2>&1; then
		mv "$f.signed" "$f"
		echo "secureboot: signed $f"
	fi
}

for f in \
	"$TARGET/boot/vmlinuz-linux" \
	"$TARGET/boot/bzImage" \
	"$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi" \
	"$IMAGES/bzImage"; do
	sign_one "$f"
done

# Public enrollment material belongs in the installed system and the live image.
if [ -d "$TARGET" ] && [ -d "$KEYS" ]; then
	install -d "$TARGET/usr/share/bulba/secureboot"
	install -m644 "$KEYS"/PK.crt "$KEYS"/KEK.crt "$KEYS"/db.crt \
		"$KEYS"/PK.auth "$KEYS"/KEK.auth "$KEYS"/db.auth \
		"$TARGET/usr/share/bulba/secureboot/" 2>/dev/null || true
fi
