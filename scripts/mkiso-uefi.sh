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

# Fail closed: keys/db.key present means signing was requested (there is no
# release flag/env in this script; mkiso.sh always signs via --check-release).
# Unsigned dev builds are allowed only when db.key is absent.
SIGN_EFI=0
if [ -f "$ROOT/keys/db.key" ]; then
	SIGN_EFI=1
	for tool in sbsign sbverify; do
		command -v "$tool" >/dev/null 2>&1 || { echo "mkiso-uefi: $tool missing but keys/db.key present; refusing unsigned ISO" >&2; exit 1; }
	done
fi

CMDLINE="root=LABEL=BULBAOS ro quiet loglevel=0 plymouth.enable=0 plymouth.ignore-serial-consoles systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active console=tty0 console=ttyS0,115200"

echo "building live UKI"
mkdir -p "$(dirname "$UKI")"
ukify build \
	--linux "$ISODIR/boot/vmlinuz-linux" \
	--initrd "$ISODIR/boot/initramfs-live.img" \
	--cmdline "$CMDLINE" \
	--output "$UKI" >/dev/null

if [ "$SIGN_EFI" -eq 1 ]; then
	"$ROOT/scripts/sign-secureboot.sh" --sign-efi "$UKI" || { echo "mkiso-uefi: signing live UKI failed; refusing unsigned ISO" >&2; exit 1; }
	"$ROOT/scripts/sign-secureboot.sh" --sign-efi "$BULBA_BOOT" || { echo "mkiso-uefi: signing bulba-boot failed; refusing unsigned ISO" >&2; exit 1; }
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$UKI" >/dev/null || { echo "mkiso-uefi: live UKI verification failed; refusing unsigned ISO" >&2; exit 1; }
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$BULBA_BOOT" >/dev/null || { echo "mkiso-uefi: bulba-boot verification failed; refusing unsigned ISO" >&2; exit 1; }
	echo "signed live UKI and bulba-boot"
else
	echo "mkiso-uefi: keys/db.key absent; building unsigned dev ISO" >&2
fi

# Installed-system UKI: staged by mkiso.sh at the live-medium path the
# installer reads (/bulba/bootmnt/EFI/Linux/bulbaos-installed.efi); fall
# back to the build-uki.sh images copy. Fail closed if absent, and when
# signing is requested, if the signature does not verify.
INSTALLED_UKI_SRC="$ISODIR/EFI/Linux/bulbaos-installed.efi"
if [ ! -s "$INSTALLED_UKI_SRC" ]; then
	INSTALLED_UKI_SRC="${BR_OUT:-$ROOT/buildroot/output}/images/bulbaos-installed.efi"
	[ -s "$INSTALLED_UKI_SRC" ] || { echo "mkiso-uefi: installed UKI missing; run scripts/mkiso.sh first" >&2; exit 1; }
	mkdir -p "$(dirname "$ISODIR/EFI/Linux/bulbaos-installed.efi")"
	cp "$INSTALLED_UKI_SRC" "$ISODIR/EFI/Linux/bulbaos-installed.efi"
fi
if [ "$SIGN_EFI" -eq 1 ]; then
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$ISODIR/EFI/Linux/bulbaos-installed.efi" >/dev/null || { echo "mkiso-uefi: installed UKI verification failed; refusing unsigned ISO" >&2; exit 1; }
fi

# Recovery UKI: staged like the installed UKI above (signed by
# build-uki.sh; embedded initrd, no sidecar). Fail closed if absent, and
# when signing is requested, if the signature does not verify.
RECOVERY_UKI_SRC="$ISODIR/EFI/Linux/bulbaos-recovery.efi"
if [ ! -s "$RECOVERY_UKI_SRC" ]; then
	RECOVERY_UKI_SRC="${BR_OUT:-$ROOT/buildroot/output}/images/bulbaos-recovery.efi"
	[ -s "$RECOVERY_UKI_SRC" ] || { echo "mkiso-uefi: recovery UKI missing; run scripts/mkiso.sh first" >&2; exit 1; }
	mkdir -p "$(dirname "$ISODIR/EFI/Linux/bulbaos-recovery.efi")"
	cp "$RECOVERY_UKI_SRC" "$ISODIR/EFI/Linux/bulbaos-recovery.efi"
fi
if [ "$SIGN_EFI" -eq 1 ]; then
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$ISODIR/EFI/Linux/bulbaos-recovery.efi" >/dev/null || { echo "mkiso-uefi: recovery UKI verification failed; refusing unsigned ISO" >&2; exit 1; }
fi

echo "creating ESP"
rm -f "$ESP"
truncate -s 256M "$ESP"
mkfs.vfat -F 32 -n BULBAEFI "$ESP" >/dev/null
mmd -i "$ESP" ::/EFI ::/EFI/BOOT ::/EFI/Linux
mcopy -i "$ESP" "$BULBA_BOOT" ::/EFI/BOOT/BOOTX64.EFI
mcopy -i "$ESP" "$UKI" ::/EFI/Linux/bulbaos-live.efi
mcopy -i "$ESP" "$ISODIR/EFI/Linux/bulbaos-installed.efi" ::/EFI/Linux/bulbaos-installed.efi
mcopy -i "$ESP" "$ISODIR/EFI/Linux/bulbaos-recovery.efi" ::/EFI/Linux/bulbaos-recovery.efi

echo "creating UEFI-only ISO"
rm -f "$OUT"
xorriso -as mkisofs \
	-iso-level 3 -V BULBAOS \
	-e /efi.img -no-emul-boot -append_partition 2 0xef "$ESP" \
	-o "$OUT" "$ISODIR" >/dev/null 2>&1

echo "built $OUT"
