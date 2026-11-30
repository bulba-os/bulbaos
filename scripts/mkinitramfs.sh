#!/usr/bin/env bash
# Build the BulbaOS live initramfs: static busybox + the live init script.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
BB="$ROOT/build/busybox"

if [ ! -x "$BB/busybox" ]; then
	mkdir -p "$ROOT/build"
	tar -xjf "$ROOT/dl/busybox-1.38.0.tar.bz2" -C "$ROOT/build"
	rm -rf "$BB"
	mv "$ROOT/build/busybox-1.38.0" "$BB"
	cd "$BB"
	make defconfig >/dev/null
	sed -i 's/^# CONFIG_STATIC is not set/CONFIG_STATIC=y/' .config
	sed -i 's/^# CONFIG_BLKID is not set/CONFIG_BLKID=y/' .config
	sed -i 's/^CONFIG_TC=y/# CONFIG_TC is not set/' .config
	make -j"$(nproc)" CC="musl-gcc -idirafter /usr/include" >/dev/null
fi

rm -rf "$ROOT/build/initramfs"
mkdir -p "$ROOT/build/initramfs"/bin "$ROOT/build/initramfs"/{dev,proc,sys,run,tmp,media,sysroot}
cp "$BB/busybox" "$ROOT/build/initramfs/bin/busybox"
for a in sh mount umount mkdir cat echo sleep switch_root blkid find grep cut ls mdev dmesg poweroff reboot chmod chown ln mv rm sync losetup; do
	ln -sf busybox "$ROOT/build/initramfs/bin/$a"
done
cp "$ROOT/live/init" "$ROOT/build/initramfs/init"
chmod 755 "$ROOT/build/initramfs/init"

cd "$ROOT/build/initramfs"
out="$ROOT/build/initramfs-live.img.tmp"
trap 'rm -f "$out"' EXIT
find . -print0 | cpio --null -o -H newc | zstd -19 -T0 > "$out"
mv "$out" "$ROOT/build/initramfs-live.img"
trap - EXIT
ls -lh "$ROOT/build/initramfs-live.img"
