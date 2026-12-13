#!/bin/sh
# Build the BulbaOS live ISO: squashfs root + initramfs + hybrid GRUB.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BR="${BR_OUT:-$ROOT/buildroot/output}"
TARGET="$BR/target"
IMAGES="$BR/images"
ISODIR="${ISO_STAGE:-$ROOT/build/iso}"
OUT="${ISO_OUT:-$ROOT/build/bulbaos.iso}"

[ -d "$TARGET" ] || { echo "Buildroot target missing; run the Buildroot build first" >&2; exit 1; }
[ -f "$IMAGES/bzImage" ] || { echo "kernel image missing in $IMAGES" >&2; exit 1; }
"$ROOT/scripts/build-uki.sh" --check "$TARGET" "$IMAGES"
[ -f "$ROOT/build/initramfs-live.img" ] || "$ROOT/scripts/mkinitramfs.sh"

# The target may be root-owned after a previous ISO build; take it back for staging.
if [ "$(id -u)" -ne 0 ]; then
	sudo -n chown -R "$(id -u):$(id -g)" "$TARGET"
fi

rm -rf "$ISODIR"
mkdir -p "$ISODIR/boot/grub" "$ISODIR/bulba"

# Live marker: the live system starts the GUI installer on tty1.
mkdir -p "$TARGET/etc/bulba"
: > "$TARGET/etc/bulba/live"

# Ship our own tools in the live image (post-build may have run before they existed).
rsync -a "$ROOT/overlay/" "$TARGET/"
install -Dm755 "$ROOT/build/bulb" "$TARGET/usr/bin/bulb"
install -Dm755 "$ROOT/installer/bulba-install.sh" "$TARGET/usr/bin/bulba-install"
rm -f "$TARGET/etc/systemd/system/graphical.target.wants/bulba-oobe.service"
rm -f "$TARGET/etc/systemd/system/graphical.target.wants/bulba-session.service"
rm -f "$TARGET/etc/systemd/system/multi-user.target.wants/bulba-oobe-apply.service"
rm -f "$TARGET/etc/systemd/system/bulba-oobe.service"
if [ -f "$TARGET/etc/sudoers.d/50-bulba-oobe" ]; then
	chmod 440 "$TARGET/etc/sudoers.d/50-bulba-oobe"
fi
for bin in bulba-comp bulba-shell bulba-settings bulba-palette bulba-installer \
	bulba-oobe bulba-oobe-apply bulba-center bulba-splash; do
	[ -x "$ROOT/de/target/usr/bin/$bin" ] && install -Dm755 "$ROOT/de/target/usr/bin/$bin" "$TARGET/usr/bin/$bin"
done
if [ ! -x "$TARGET/usr/bin/bulba-installer" ] && [ -x "$ROOT/build/bulba-installer" ]; then
	install -Dm755 "$ROOT/build/bulba-installer" "$TARGET/usr/bin/bulba-installer"
fi
if [ -x "$ROOT/build/scx_lavd" ]; then
	install -Dm755 "$ROOT/build/scx_lavd" "$TARGET/usr/bin/scx_lavd"
fi

# Development-only data is not part of a minimal runtime image.
rm -rf "$TARGET/usr/share/vulkan/registry" "$TARGET/usr/share/man" "$TARGET/usr/share/bash-completion"
rm -rf "$TARGET/usr/include" "$TARGET/usr/lib/pkgconfig" "$TARGET/usr/share/pkgconfig" "$TARGET/usr/lib/cmake"
find "$TARGET" -name '*.a' -delete 2>/dev/null || true

# Buildroot keeps the systemd-boot EFI binary in images/, not in target/.
if [ -f "$IMAGES/efi-part/EFI/BOOT/bootx64.efi" ]; then
	install -Dm644 "$IMAGES/efi-part/EFI/BOOT/bootx64.efi" "$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi"
fi
"$ROOT/scripts/build-uki.sh" "$TARGET" "$IMAGES"
# Stage the signed installed-system UKI on the live medium at the path
# the installer reads (/bulba/bootmnt/EFI/Linux/bulbaos-installed.efi in
# the live system), plus the signed recovery UKI next to it (B06; EFI
# only, embedded initrd, no .initrd sidecar). grub-mkrescue carries
# EFI/Linux into the ISO tree.
mkdir -p "$ISODIR/EFI/Linux"
install -Dm644 "$IMAGES/bulbaos-installed.efi" "$ISODIR/EFI/Linux/bulbaos-installed.efi"
install -Dm644 "$IMAGES/bulbaos-recovery.efi" "$ISODIR/EFI/Linux/bulbaos-recovery.efi"
"$ROOT/scripts/sign-secureboot.sh" --check-release "$TARGET" "$IMAGES"
"$ROOT/scripts/sign-secureboot.sh" "$TARGET" "$IMAGES"

cp "$IMAGES/bzImage" "$ISODIR/boot/vmlinuz-linux"
cp "$ROOT/build/initramfs-live.img" "$ISODIR/boot/initramfs-live.img"

echo "creating squashfs"
# Staging stays readable by the build user; -all-root sets ownership in the image.
# Restore setuid after the initial staging chown, which clears setuid/setgid.
for f in usr/bin/sudo usr/bin/su usr/bin/passwd usr/bin/chsh usr/bin/chfn usr/bin/newgrp usr/bin/pkexec usr/bin/fusermount3 usr/sbin/unix_chkpwd; do
	[ -e "$TARGET/$f" ] || continue
	chmod 4755 "$TARGET/$f"
done
mksquashfs "$TARGET" "$ISODIR/bulba/rootfs.squashfs" \
	-comp zstd -Xcompression-level 22 -b 1M -all-root -processors "$(nproc)" \
	-noappend -no-progress -quiet

cat > "$ISODIR/boot/grub/grub.cfg" <<'EOF'
set default=0
set timeout=0
serial --unit=0 --speed=115200
terminal_input console serial
terminal_output console serial
menuentry "BulbaOS 0.2.0 (live)" {
	linux /boot/vmlinuz-linux console=tty0 console=ttyS0,115200 fbcon=logo-pos:center fbcon=nodefer quiet loglevel=0 splash plymouth.ignore-serial-consoles systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active
	initrd /boot/initramfs-live.img
}
menuentry "BulbaOS 0.2.0 (safe graphics)" {
	linux /boot/vmlinuz-linux console=tty0 console=ttyS0,115200 nomodeset quiet loglevel=3 zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active
	initrd /boot/initramfs-live.img
}
menuentry "BulbaOS 0.2.0 (console)" {
	linux /boot/vmlinuz-linux console=tty0 console=ttyS0,115200 bulba.console=1 quiet loglevel=3 zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active
	initrd /boot/initramfs-live.img
}
EOF

echo "building ISO"
ISO_TMP_DIR=$(mktemp -d "${OUT}.tmp.XXXXXX")
trap 'rm -rf "$ISO_TMP_DIR"' 0 1 2 3 15
ISO_TMP="$ISO_TMP_DIR/$(basename "$OUT")"
if ! grub-mkrescue -o "$ISO_TMP" "$ISODIR" -- -volid BULBAOS >"$ISO_TMP_DIR/grub.log" 2>&1; then
	cat "$ISO_TMP_DIR/grub.log" >&2
	exit 1
fi
tail -5 "$ISO_TMP_DIR/grub.log"
"$ROOT/scripts/sign-secureboot.sh" --sign-iso "$ISO_TMP"
mv -f "$ISO_TMP" "$OUT"
rm -rf "$ISO_TMP_DIR"
trap - 0 1 2 3 15
ls -lh "$OUT"
