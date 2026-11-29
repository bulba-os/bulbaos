#!/bin/sh
# End-to-end check for bulb: pack, sign, sync, resolve, install, verify, remove,
# plus an Arch package conversion and a paru-style bare-name install.
set -eu
cd "$(dirname "$0")/.."
BULB=build/bulb
DEV=build/bulb-dev
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

mkdir -p "$T/repo/x86_64" "$T/stage/usr/bin" "$T/stage2/usr/lib" "$T/root/etc/bulb"

printf '#!/bin/sh\necho hello\n' > "$T/stage/usr/bin/hello"
chmod 755 "$T/stage/usr/bin/hello"
ln -s hello "$T/stage/usr/bin/hi"
ln "$T/stage/usr/bin/hello" "$T/stage/usr/bin/hello-hard"
echo lib > "$T/stage2/usr/lib/libfoo.so"

cat > "$T/libfoo.json" <<'EOF'
{"name":"libfoo","version":"1.0-1","desc":"test library","provides":["foo"]}
EOF
cat > "$T/hello.json" <<'EOF'
{"name":"hello","version":"1.0-1","desc":"test app","deps":["libfoo>=1.0"]}
EOF

$DEV pack --stage "$T/stage2" --meta "$T/libfoo.json" --out "$T/repo/x86_64/libfoo-1.0-1.bulb"
$DEV pack --stage "$T/stage" --meta "$T/hello.json" --out "$T/repo/x86_64/hello-1.0-1.bulb"
$DEV keygen "$T/key" > "$T/pub"
$DEV repo-add --key "$T/key" "$T/repo/x86_64" "$T/repo/x86_64"/*.bulb

# Convert an Arch-style package to .bulb and add it to the same repo.
mkdir -p "$T/conv/usr/bin"
printf '#!/bin/sh\necho converted\n' > "$T/conv/usr/bin/convpkg"
chmod 755 "$T/conv/usr/bin/convpkg"
cat > "$T/conv/.PKGINFO" <<'EOF'
pkgname = convpkg
pkgver = 1.0-1
arch = x86_64
pkgdesc = converted from an Arch package
EOF
(cd "$T/conv" && tar -cf - .PKGINFO usr | zstd -19 -q > "$T/repo/x86_64/convpkg-1.0-1.pkg.tar.zst")
$DEV convert "$T/repo/x86_64/convpkg-1.0-1.pkg.tar.zst" -o "$T/repo/x86_64/convpkg-1.0-1.bulb"
$DEV repo-add --key "$T/key" "$T/repo/x86_64" "$T/repo/x86_64"/*.bulb

echo "core file://$T/repo/x86_64 x86_64 $(cat "$T/pub")" > "$T/root/etc/bulb/repos.conf"
$BULB --root "$T/root" sync
$BULB --root "$T/root" install hello

test -x "$T/root/usr/bin/hello"
test -L "$T/root/usr/bin/hi"
test "$(stat -c %i "$T/root/usr/bin/hello")" = "$(stat -c %i "$T/root/usr/bin/hello-hard")"
test -f "$T/root/usr/lib/libfoo.so"
$BULB --root "$T/root" verify
$BULB --root "$T/root" owns /usr/bin/hello | grep -q hello
$BULB --root "$T/root" files libfoo | grep -q libfoo.so

# removing a dependency that is still required must fail
if $BULB --root "$T/root" remove libfoo >/dev/null 2>&1; then
    echo "FAIL: removed libfoo while hello depends on it" >&2
    exit 1
fi

# tampering must be detected
echo corrupted > "$T/root/usr/bin/hello"
if $BULB --root "$T/root" verify >/dev/null 2>&1; then
    echo "FAIL: verify accepted a modified file" >&2
    exit 1
fi

$BULB --root "$T/root" remove hello
test ! -e "$T/root/usr/bin/hello"
test -f "$T/root/usr/lib/libfoo.so"
$BULB --root "$T/root" remove libfoo
test ! -e "$T/root/usr/lib/libfoo.so"

# paru-style bare name: exact match installs without a subcommand
$BULB --root "$T/root" convpkg >/dev/null
test -x "$T/root/usr/bin/convpkg"
$BULB --root "$T/root" remove convpkg

echo "e2e OK"
