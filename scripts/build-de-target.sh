#!/bin/sh
# Cross-build the BulbaOS desktop for the Buildroot target.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
STAGING=${STAGING:-$ROOT/buildroot/output/host/x86_64-buildroot-linux-gnu/sysroot}
HOST=$ROOT/buildroot/output/host
CROSS=$HOST/bin/x86_64-buildroot-linux-gnu
export PATH="$HOST/bin:$PATH"
export RUSTC="$HOST/bin/rustc"
export CARGO="$HOST/bin/cargo"
DE=$ROOT/de
OUT=${OUT:-$DE/target}

[ -d "$STAGING/usr/include/gtk-4.0" ] || { echo "GTK4 not built in $STAGING" >&2; exit 1; }

export PKG_CONFIG_ALLOW_CROSS=1
export PKG_CONFIG_SYSROOT_DIR="$STAGING"
export PKG_CONFIG_LIBDIR="$STAGING/usr/lib/pkgconfig:$STAGING/usr/share/pkgconfig"
FAKE_PC=/tmp/bulba-fake-pc
mkdir -p "$FAKE_PC"
if [ -f "$STAGING/usr/lib/pkgconfig/libdisplay-info.pc" ]; then
  sed 's/^Version:.*/Version: 0.3.0/' "$STAGING/usr/lib/pkgconfig/libdisplay-info.pc" > "$FAKE_PC/libdisplay-info.pc"
fi
export PKG_CONFIG_LIBDIR="$FAKE_PC:$STAGING/usr/lib/pkgconfig:$STAGING/usr/share/pkgconfig"
export PKG_CONFIG_PATH="$FAKE_PC:$STAGING/usr/lib/pkgconfig:$STAGING/usr/share/pkgconfig"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="$CROSS-gcc"
export CC_x86_64_unknown_linux_gnu="$CROSS-gcc"
export AR_x86_64_unknown_linux_gnu="$CROSS-ar"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C link-arg=-Wl,-rpath,/usr/lib"

mkdir -p "$OUT/usr/bin"
cd "$DE"
"$CARGO" build --release --target x86_64-unknown-linux-gnu \
    -p bulba-shell -p bulba-settings -p bulba-palette -p bulba-comp -p bulba-installer \
        -p bulba-oobe -p bulba-oobe-apply -p bulba-center -p bulba-splash

for bin in bulba-shell bulba-settings bulba-palette bulba-comp bulba-installer bulba-oobe bulba-oobe-apply bulba-splash bulba-center; do
    "$CROSS-strip" "target/x86_64-unknown-linux-gnu/release/$bin"
    install -m 0755 "target/x86_64-unknown-linux-gnu/release/$bin" "$OUT/usr/bin/$bin"
done
echo "DE binaries in $OUT/usr/bin"
