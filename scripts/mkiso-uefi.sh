#!/bin/sh
# Build the UEFI-only BulbaOS live ISO: bulba-boot + a signed live UKI.
# Reuses the staged live tree produced by scripts/mkiso.sh.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
ISODIR="${ISO_STAGE:-$ROOT/build/iso}"
OUT="${ISO_OUT:-$ROOT/build/bulbaos-uefi.iso}"
UKI="$ISODIR/EFI/Linux/bulbaos-live.efi"
ESP="$ISODIR/efi.img"

[ -d "$ISODIR/bulba" ] || { echo "run scripts/mkiso.sh first" >&2; exit 1; }
[ -f "$ISODIR/boot/vmlinuz-linux" ] || { echo "kernel missing" >&2; exit 1; }
[ -f "$ISODIR/boot/initramfs-live.img" ] || { echo "initramfs missing" >&2; exit 1; }

BULBA_BOOT="$ROOT/boot/bulba-boot/target/x86_64-unknown-uefi/release/bulba-boot.efi"
if [ ! -f "$BULBA_BOOT" ]; then
	(cd "$ROOT/boot/bulba-boot" && cargo build --release --target x86_64-unknown-uefi --features bin)
fi

CMDLINE="root=LABEL=BULBAOS ro quiet loglevel=0 splash plymouth.ignore-serial-consoles systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active console=tty0 console=ttyS0,115200"

echo "building live UKI"
mkdir -p "$(dirname "$UKI")"
ukify build \
	--linux "$ISODIR/boot/vmlinuz-linux" \
	--initrd "$ISODIR/boot/initramfs-live.img" \
	--cmdline "$CMDLINE" \
	--output "$UKI" >/dev/null

if [ -f "$ROOT/keys/db.key" ] && command -v sbsign >/dev/null 2>&1; then
	sbsign --key "$ROOT/keys/db.key" --cert "$ROOT/keys/db.crt" --output "$UKI.signed" "$UKI"
	mv "$UKI.signed" "$UKI"
	sbverify --cert "$ROOT/keys/db.crt" "$UKI" >/dev/null
	echo "signed live UKI"
fi

echo "creating ESP"
rm -f "$ESP"
truncate -s 96M "$ESP"
mkfs.vfat -F 32 -n BULBAEFI "$ESP" >/dev/null
mmd -i "$ESP" ::/EFI ::/EFI/BOOT ::/EFI/Linux
mcopy -i "$ESP" "$BULBA_BOOT" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$ESP" "$UKI" ::/EFI/Linux/bulbaos-live.efi

echo "creating UEFI-only ISO"
rm -f "$OUT"
xorriso -as mkisofs \
	-iso-level 3 -V BULBAOS \
	-e /efi.img -no-emul-boot -append_partition 2 0xef "$ESP" \
	-o "$OUT" "$ISODIR" >/dev/null 2>&1

echo "built $OUT"
