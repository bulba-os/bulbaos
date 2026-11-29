#!/bin/sh
# Build the BulbaOS Unified Kernel Image (UKI) and sign it with the db key.
# The UKI uses filesystem labels so it stays valid on every disk layout.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
KEYS=${BULBA_KEYS:-$ROOT/keys}
TARGET=${1:-$ROOT/buildroot/output/target}
IMAGES=${2:-$ROOT/buildroot/output/images}
UKIFY=${UKIFY:-$(command -v ukify || true)}
STUB=${STUB:-/usr/lib/systemd/boot/efi/linuxx64.efi.stub}
SPLASH=${SPLASH:-$ROOT/assets/boot-splash.bmp}
[ -f "$SPLASH" ] || SPLASH=""
KERNEL="$IMAGES/bzImage"
INITRD="$TARGET/boot/initramfs-linux.img"
[ -f "$INITRD" ] || INITRD=""

[ -f "$KERNEL" ] || exit 0
[ -n "$UKIFY" ] && [ -f "$STUB" ] || {
	echo "uki: ukify or systemd stub missing, keeping EFI-stub fallback" >&2
	exit 0
}

uname_release=$(cat "$ROOT/buildroot/output/build/linux-custom/include/config/kernel.release" 2>/dev/null || echo 7.3.6-bulba)
cmdline='root=LABEL=BULBAOS-ROOT rw quiet loglevel=3 console=tty0 console=ttyS0,115200 rootflags=compress=zstd:15,ssd,discard=async zswap.enabled=0 nvidia-drm.modeset=1 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep resume=LABEL=BULBAOS-SWAP'
out="$TARGET/usr/share/bulba/bulba.efi"
mkdir -p "$(dirname "$out")"
"$UKIFY" build \
	--stub "$STUB" \
	--linux "$KERNEL" \
	--os-release "@$TARGET/usr/lib/os-release" \
	--uname "$uname_release" \
	--cmdline "$cmdline" \
	${INITRD:+--initrd "$INITRD"} \
	${SPLASH:+--splash "$SPLASH"} \
	--output "$out" >/dev/null

if [ -s "$KEYS/db.key" ] && command -v sbsign >/dev/null 2>&1; then
	sbsign --key "$KEYS/db.key" --cert "$KEYS/db.crt" --output "$out.signed" "$out" >/dev/null
	mv "$out.signed" "$out"
fi
mkdir -p "$IMAGES"
cp "$out" "$IMAGES/bulba.efi"
echo "uki: $out ($(du -h "$out" | cut -f1))"
