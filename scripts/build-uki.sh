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
TARGET=
IMAGES=
UKI_OK=

die() {
	echo "uki: $*" >&2
	exit 1
}

cleanup() {
	[ -z "$TMP_DIR" ] || rm -rf "$TMP_DIR" || true
	[ -z "$IMAGE_TMP" ] || rm -f "$IMAGE_TMP" || true
}

# Remove any stale recovery UKI so mkiso fallbacks (which stage
# $IMAGES/bulbaos-recovery.efi by signature only) fail closed after any
# failed run instead of shipping the previous run's copy. Live/installed
# copies are never touched here, so previous good ones stay byte-identical
# on guard/preflight/verify failures.
quarantine_recovery() {
	[ -z "$TARGET" ] || rm -f "$TARGET/usr/share/bulba/bulbaos-recovery.efi" || true
	[ -z "$IMAGES" ] || rm -f "$IMAGES/bulbaos-recovery.efi" || true
}

# EXIT trap quarantines recovery on every non-zero exit (die, verify,
# and set -e exits such as mkdir/mktemp) unless UKI_OK is set after the
# final successful build_one. Original exit status is preserved; signal
# traps exit 128+signo so the EXIT trap still runs and keeps that code.
# TARGET/IMAGES are empty during --check, so quarantine is a no-op there.
on_exit() {
	status=$?
	trap - 0 1 2 3 15
	cleanup
	if [ "$status" -ne 0 ] && [ -z "$UKI_OK" ]; then
		quarantine_recovery
	fi
	exit "$status"
}
trap on_exit 0
trap 'exit 129' 1
trap 'exit 130' 2
trap 'exit 131' 3
trap 'exit 143' 15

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
# Every UKI must embed the current initramfs. Refuse before any build_one
# call so a missing/empty initramfs leaves the previously built
# live/installed UKIs untouched instead of overwriting the good copies
# with initrd-less ones (signing proves provenance, not initrd). Recovery
# is quarantined first so no stale copy can be staged after this failure.
[ -n "$INITRD" ] && [ -s "$INITRD" ] || { quarantine_recovery; die "UKI build requires an embedded initramfs (missing: $TARGET/boot/initramfs-linux.img)"; }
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

# Live-image cmdline (no splash param). The installed-system UKI gets
# its own cmdline: root=LABEL=BULBAOS-A (the label the installer sets
# with mkfs.btrfs) on @root, resume on the BULBAOS-SWAP label, plus the
# installer's quiet params. Plymouth stays off the boot path (M06):
# its DRM renderer presents black here (r11) and bulba-comp's splash
# mode owns the CRTC instead. Removing the legacy `splash` token is not
# enough on this systemd: plymouth-start.service is wanted by
# sysinit.target and only skipped by ConditionKernelCommandLine=
# !plymouth.enable=0, so every cmdline below carries plymouth.enable=0
# (the package stays in the image for manual use only). Boot loaders
# must not override these: stub kernels ignore loader options.
cmdline_live='root=LABEL=BULBAOS-ROOT rw quiet loglevel=3 plymouth.enable=0 console=tty0 console=ttyS0,115200 fbcon=logo-pos:center rootflags=compress=zstd:15,ssd,discard=async zswap.enabled=0 nvidia-drm.modeset=1 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep resume=LABEL=BULBAOS-SWAP'
cmdline_installed='root=LABEL=BULBAOS-A rootflags=subvol=@root rw quiet loglevel=0 plymouth.enable=0 systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer nvidia-drm.modeset=1 console=tty0 console=ttyS0,115200 zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep resume=LABEL=BULBAOS-SWAP'
# Recovery UKI (r18/B06): same installed root + rescue target, same
# quiet params (no splash, M06). It must embed the initramfs like the other UKIs: a loader
# initrd= sidecar would replace this cmdline, so no sidecar is ever staged
# for recovery. The rescue shell is password-gated in the installed
# rootfs: bulba-install ships a rescue.service drop-in
# (overlay/etc/bulba/recovery/) replacing sulogin with a gate that
# verifies a wheel user's password before exec'ing a root shell
# (root stays locked). This produces the signed, embedded-initrd image.
cmdline_recovery='root=LABEL=BULBAOS-A rootflags=subvol=@root systemd.unit=rescue.target rw quiet loglevel=0 plymouth.enable=0 systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer nvidia-drm.modeset=1 console=tty0 console=ttyS0,115200 zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep resume=LABEL=BULBAOS-SWAP'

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

	# Production failures (ukify/sign/move) quarantine the stale recovery
	# UKI explicitly; verify/mkdir/mktemp failures quarantine it via the
	# EXIT trap. Verification runs on the temp bytes before either copy is
	# moved into place, so a verify failure leaves the previous live/
	# installed copies intact and never installs an unverified replacement
	# (mv renames the exact verified bytes, so no post-move verify needed).
	"$UKIFY" build "$@" --output "$tmp_out" >/dev/null || { quarantine_recovery; die "ukify failed for $name"; }
	"$ROOT/scripts/sign-secureboot.sh" --sign-efi "$tmp_out" || { quarantine_recovery; die "UKI signing failed: $name"; }
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$tmp_out" || die "cannot verify $tmp_out"
	mv -f "$tmp_out" "$out" || { quarantine_recovery; die "cannot replace $out"; }

	mkdir -p "$IMAGES"
	IMAGE_TMP=$(mktemp "$IMAGES/.$name.XXXXXX")
	cp "$out" "$IMAGE_TMP" || { quarantine_recovery; die "cannot stage $IMAGES/$name"; }
	chmod --reference="$out" "$IMAGE_TMP" || { quarantine_recovery; die "cannot stage $IMAGES/$name"; }
	"$ROOT/scripts/sign-secureboot.sh" --verify-efi "$IMAGE_TMP" || die "cannot verify $IMAGE_TMP"
	mv -f "$IMAGE_TMP" "$IMAGES/$name" || { quarantine_recovery; die "cannot replace $IMAGES/$name"; }
	IMAGE_TMP=

	rm -rf "$TMP_DIR"
	TMP_DIR=
	echo "uki: $out ($(du -h "$out" | cut -f1))"
}

build_one bulba.efi "$cmdline_live"
build_one bulbaos-installed.efi "$cmdline_installed"
# build_one already embeds $INITRD (the current $TARGET/boot/initramfs-linux.img
# at build time, guarded above before the first build_one) and signs+verifies
# both output copies, so recovery needs no separate builder.
build_one bulbaos-recovery.efi "$cmdline_recovery"
UKI_OK=1
