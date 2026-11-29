#!/bin/sh
# Buildroot post-build hook: final BulbaOS branding and live tweaks.
set -eu
TARGET="$1"

mkdir -p "$TARGET/usr/lib"
cat > "$TARGET/usr/lib/os-release" <<'EOF'
NAME="BulbaOS"
PRETTY_NAME="BulbaOS 0.1"
ID=bulbaos
ID_LIKE=linux
VERSION_ID="0.1"
VERSION="0.1"
HOME_URL="https://bulbaos.org"
EOF
ln -sf ../usr/lib/os-release "$TARGET/etc/os-release"

mkdir -p "$TARGET/etc/bulb"
: > "$TARGET/etc/bulb/repos.conf"

# Full linux-firmware for every supported device. The live image carries all
# blobs (zstd-compressed; the kernel supports FW_LOADER_COMPRESS_ZSTD), and the
# installer prunes what the detected machine cannot use.
OUT=$(dirname "$TARGET")
export ZSTD_CLEVEL=22
FW_SRC=$(find "$OUT/build" -maxdepth 1 -type d -name 'linux-firmware-*' 2>/dev/null | head -1 || true)
if [ -n "$FW_SRC" ] && [ -x "$FW_SRC/copy-firmware.sh" ]; then
	rm -rf "$TARGET/lib/firmware"
	mkdir -p "$TARGET/lib/firmware"
	if command -v zstd >/dev/null 2>&1; then
		(cd "$FW_SRC" && ./copy-firmware.sh --zstd "$TARGET/lib/firmware") >/dev/null 2>&1 || \
			(cd "$FW_SRC" && ./copy-firmware.sh "$TARGET/lib/firmware") >/dev/null 2>&1 || true
	else
		(cd "$FW_SRC" && ./copy-firmware.sh "$TARGET/lib/firmware") >/dev/null 2>&1 || true
	fi
fi

# Deterministic first boot: no interactive systemd-firstboot.
if [ ! -s "$TARGET/etc/machine-id" ]; then
	head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$TARGET/etc/machine-id"
fi
mkdir -p "$TARGET/var/lib/dbus"
rm -f "$TARGET/var/lib/dbus/machine-id"
cp -f "$TARGET/etc/machine-id" "$TARGET/var/lib/dbus/machine-id"
ln -sf /dev/null "$TARGET/etc/systemd/system/systemd-firstboot.service"
: > "$TARGET/etc/fstab"

# Login shells must source /etc/profile.d, and root gets bash.
sed -i '/^root:/s|:/bin/sh$|:/bin/bash|' "$TARGET/etc/passwd"

if [ -x /home/sehaxe/bulbaos/build/bulb ]; then
	install -Dm755 /home/sehaxe/bulbaos/build/bulb "$TARGET/usr/bin/bulb"
fi
# The GTK installer from de/target is preferred; the old GPUI binary is not.
if [ ! -x /home/sehaxe/bulbaos/de/target/usr/bin/bulba-installer ] && [ -x /home/sehaxe/bulbaos/build/bulba-installer ]; then
	install -Dm755 /home/sehaxe/bulbaos/build/bulba-installer "$TARGET/usr/bin/bulba-installer"
fi
# Mesa installs a monolithic gallium library; the DRI loader still expects
# per-driver names.
if [ -d "$TARGET/usr/lib" ]; then
	LIBG=""
	for lib in "$TARGET"/usr/lib/libgallium-*.so; do
		[ -e "$lib" ] || continue
		LIBG=$lib
		break
	done
	if [ -n "$LIBG" ]; then
		mkdir -p "$TARGET/usr/lib/dri"
		# Mesa 26 ships a monolithic gallium; the DRI loader still asks for
		# per-driver names. Cover every gallium driver we can expose.
		for d in radeonsi iris nouveau zink kmsro swrast virtio_gpu i915 asahi panfrost lima vc4 v3d freedreno etnaviv; do
			ln -sf "../$(basename "$LIBG")" "$TARGET/usr/lib/dri/${d}_dri.so"
		done
	fi
fi

DE_BIN=/home/sehaxe/bulbaos/de/target/usr/bin
if [ -d "$DE_BIN" ]; then
	for bin in bulba-shell bulba-settings bulba-palette bulba-comp bulba-installer bulba-oobe bulba-oobe-apply; do
		[ -x "$DE_BIN/$bin" ] && install -Dm755 "$DE_BIN/$bin" "$TARGET/usr/bin/$bin"
	done
fi
install -Dm755 /home/sehaxe/bulbaos/installer/bulba-install.sh "$TARGET/usr/bin/bulba-install"
install -Dm755 /home/sehaxe/bulbaos/scripts/measure-boot.sh "$TARGET/usr/bin/measure-boot"
mkdir -p "$TARGET/etc/bulb" "$TARGET/var/lib/bulb" "$TARGET/var/cache/bulb"

# systemd-boot: keep the EFI binary and loader config in the image.
mkdir -p "$TARGET/usr/lib/systemd/boot/efi"
IMAGES=$(dirname "$TARGET")/images
if [ -f "$IMAGES/efi-part/EFI/BOOT/bootx64.efi" ]; then
	install -Dm644 "$IMAGES/efi-part/EFI/BOOT/bootx64.efi" "$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi"
fi
mkdir -p "$TARGET/boot/loader/entries"
cat > "$TARGET/boot/loader/loader.conf" <<'EOF'
default bulba
timeout 1
EOF

# Zen Browser (official build for 0.1; source build is a later track).
if [ -d /home/sehaxe/bulbaos/build/zen/zen ]; then
	mkdir -p "$TARGET/opt"
	rsync -a --delete /home/sehaxe/bulbaos/build/zen/zen/ "$TARGET/opt/zen/"
	ln -sfn /opt/zen/zen "$TARGET/usr/bin/zen"
	mkdir -p "$TARGET/usr/share/applications" "$TARGET/usr/share/icons/hicolor/128x128/apps"
	cp /home/sehaxe/bulbaos/build/zen/zen/browser/chrome/icons/default/default128.png "$TARGET/usr/share/icons/hicolor/128x128/apps/zen.png" 2>/dev/null || true
	cat > "$TARGET/usr/share/applications/zen.desktop" <<'DESKTOP'
[Desktop Entry]
Name=Zen Browser
Comment=Browse the web
Exec=zen %u
Icon=zen
Terminal=false
Type=Application
Categories=Network;WebBrowser;
StartupWMClass=zen
DESKTOP
fi

mkdir -p "$TARGET/etc/systemd/system/multi-user.target.wants"
mkdir -p "$TARGET/etc/systemd/system/graphical.target.wants"
ln -sf /usr/lib/systemd/system/bulba-session.service "$TARGET/etc/systemd/system/graphical.target.wants/bulba-session.service"
ln -sf /etc/systemd/system/graphical.target "$TARGET/etc/systemd/system/default.target"
ln -sf ../bulba-onboarding.service "$TARGET/etc/systemd/system/multi-user.target.wants/bulba-onboarding.service"
for unit in nvidia-persistenced.service nvidia-powerd.service; do
	[ -f "$TARGET/usr/lib/systemd/system/$unit" ] && ln -sf "/usr/lib/systemd/system/$unit" "$TARGET/etc/systemd/system/multi-user.target.wants/$unit"
done
ln -sf /usr/lib/systemd/system/seatd.service "$TARGET/etc/systemd/system/multi-user.target.wants/seatd.service"
ln -sf /usr/lib/systemd/system/NetworkManager.service "$TARGET/etc/systemd/system/multi-user.target.wants/NetworkManager.service"
rm -f "$TARGET/etc/systemd/system/graphical.target.wants/bulba-oobe.service"
rm -f "$TARGET/etc/systemd/system/multi-user.target.wants/bulba-oobe-apply.service"
rm -f "$TARGET/etc/systemd/system/bulba-oobe.service"
if [ -f "$TARGET/etc/sudoers.d/50-bulba-oobe" ]; then
	chmod 440 "$TARGET/etc/sudoers.d/50-bulba-oobe"
fi
echo "BulbaOS: post-build done"
