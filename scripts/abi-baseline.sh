#!/bin/sh
# Dump the glibc ABI contract that bulbc must preserve.
set -eu
OUT=${1:-abi/glibc-baseline}
mkdir -p "$OUT"
ver=$(ldd --version | head -1 | awk '{print $NF}')
printf '%s\n' "$ver" > "$OUT/version"
for lib in libc.so.6 libm.so.6 libpthread.so.0 libdl.so.2 librt.so.1 libutil.so.1 libanl.so.1 ld-linux-x86-64.so.2; do
    path=
    for d in /lib /usr/lib /lib64 /usr/lib64; do
        [ -e "$d/$lib" ] && path="$d/$lib" && break
    done
    [ -n "$path" ] || continue
    cp -L "$path" "$OUT/$lib"
    readelf -W --dyn-syms "$path" | awk '$4=="FUNC" || $4=="OBJECT" {print $8}' | sort -u > "$OUT/$lib.syms"
done
sha256sum "$OUT"/*.syms > "$OUT/SHA256SUMS"
echo "ABI baseline: $OUT ($ver)"
