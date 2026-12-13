#!/bin/sh
# Build the BulbaOS Unified Kernel Image (UKI) and sign it with the db key.
# The UKI uses filesystem labels so it stays valid on every disk layout.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
UKIFY=${UKIFY:-$(command -v ukify || true)}
STUB=${STUB:-/usr/lib/systemd/boot/efi/linuxx64.efi.stub}
SPLASH=${SPLASH:-$ROOT/assets/boot-splash.bmp}
TMP_DIR=
IMAGE_TMP=

die() {
	echo "uki: $*" >&2
	exit 1
}

cleanup() {
	[ -z "$TMP_DIR" ] || rm -rf "$TMP_DIR"
	[ -z "$IMAGE_TMP" ] || rm -f "$IMAGE_TMP"
}
trap cleanup 0 1 2 3 15

if [ "${1:-}" = "--check" ]; then
	[ "$#" -ge 1 ] && [ "$#" -le 3 ] || die "usage: $0 --check [TARGET IMAGES]"
	CHECK_TARGET=${2:-$ROOT/buildroot/output/target}
	CHECK_IMAGES=${3:-$ROOT/buildroot/output/images}
	[ -s "$CHECK_IMAGES/bzImage" ] || die "kernel image missing: $CHECK_IMAGES/bzImage"
	[ -s "$CHECK_TARGET/usr/lib/os-release" ] || die "os-release missing: $CHECK_TARGET/usr/lib/os-release"
	CHECK_RELEASE="$(dirname "$CHECK_IMAGES")/build/linux-custom/include/config/kernel.release"
	[ -s "$CHECK_RELEASE" ] || die "kernel release missing: $CHECK_RELEASE"
	[ -n "$UKIFY" ] && [ -x "$UKIFY" ] || die "ukify not installed"
	[ -s "$STUB" ] || die "systemd stub missing: $STUB"
	"$ROOT/scripts/sign-secureboot.sh" --check "$CHECK_IMAGES" || die "Secure Boot preflight failed"
	"$ROOT/scripts/sign-secureboot.sh" --check-kernel "$CHECK_IMAGES" || die "kernel trust preflight failed"
	exit 0
fi

[ "$#" -le 2 ] || die "usage: $0 [TARGET IMAGES]"
TARGET=${1:-$ROOT/buildroot/output/target}
IMAGES=${2:-$ROOT/buildroot/output/images}
KERNEL="$IMAGES/bzImage"
INITRD="$TARGET/boot/initramfs-linux.img"
[ -f "$INITRD" ] || INITRD=""
[ -f "$SPLASH" ] || SPLASH=""

[ -s "$KERNEL" ] || die "kernel image missing: $KERNEL"
[ -s "$TARGET/usr/lib/os-release" ] || die "os-release missing: $TARGET/usr/lib/os-release"
[ -n "$UKIFY" ] && [ -x "$UKIFY" ] || die "ukify not installed"
[ -s "$STUB" ] || die "systemd stub missing: $STUB"
RELEASE_FILE="$(dirname "$IMAGES")/build/linux-custom/include/config/kernel.release"
[ -s "$RELEASE_FILE" ] || die "kernel release missing: $RELEASE_FILE"
"$ROOT/scripts/sign-secureboot.sh" --check "$IMAGES" || die "Secure Boot preflight failed"
"$ROOT/scripts/sign-secureboot.sh" --check-kernel "$IMAGES" || die "kernel trust preflight failed"

uname_release=$(cat "$RELEASE_FILE")
[ -n "$uname_release" ] || die "kernel release is empty: $RELEASE_FILE"

# Live-image cmdline (unchanged). The installed-system UKI gets its own
# cmdline: root=LABEL=BULBAOS-A (the label the installer sets with
# mkfs.btrfs) on @root, resume on the BULBAOS-SWAP label, plus the
# installer's quiet/splash params. Boot loaders must not override it:
# Secure Boot stub kernels ignore loader-supplied options.
cmdline_live='root=LABEL=BULBAOS-ROOT rw quiet loglevel=3 console=tty0 console=ttyS0,115200 fbcon=logo-pos:center rootflags=compress=zstd:15,ssd,discard=async zswap.enabled=0 nvidia-drm.modeset=1 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep resume=LABEL=BULBAOS-SWAP'
cmdline_installed='root=LABEL=BULBAOS-A rootflags=subvol=@root rw quiet loglevel=0 splash plymouth.ignore-serial-consoles systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer nvidia-drm.modeset=1 console=tty0 console=ttyS0,115200 zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep resume=LABEL=BULBAOS-SWAP'

build_one() {
	name=$1
	cmdline=$2
	out="$TARGET/usr/share/bulba/$name"
	mkdir -p "$(dirname "$out")"
	TMP_DIR=$(mktemp -d "$(dirname "$out")/.bulba-uki.XXXXXX")
	tmp_out="$TMP_DIR/$name"

	set -- \
		--stub "$STUB" \
		--linux "$KERNEL" \
		--os-release "@$TARGET/usr/lib/os-release" \
		--uname "$uname_release" \
		--cmdline "$cmdline"
	[ -z "$INITRD" ] || set -- "$@" --initrd "$INITRD"
	[ -z "$SPLASH" ] || set -- "$@" --splash "$SPLASH"

	"$UKIFY" build "$@" --output "$tmp_out" >/dev/null || die "ukify failed for $name"
	"$ROOT/scripts/sign-secureboot.sh" --sign-efi "$tmp_out" || die "UKI signing failed: $name"
	mv -f "$tmp_out" "$out" || die "cannot replace $out"
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$out" || die "cannot verify $out"

	mkdir -p "$IMAGES"
	IMAGE_TMP=$(mktemp "$IMAGES/.$name.XXXXXX")
	cp "$out" "$IMAGE_TMP"
	chmod --reference="$out" "$IMAGE_TMP"
	mv -f "$IMAGE_TMP" "$IMAGES/$name" || die "cannot replace $IMAGES/$name"
	IMAGE_TMP=
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$IMAGES/$name" || die "cannot verify $IMAGES/$name"

	rm -rf "$TMP_DIR"
	TMP_DIR=
	echo "uki: $out ($(du -h "$out" | cut -f1))"
}

build_one bulba.efi "$cmdline_live"
build_one bulbaos-installed.efi "$cmdline_installed"
