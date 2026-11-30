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
mkdir -p "$T/stage/usr/share/empty"
chmod 711 "$T/stage/usr/share/empty"
echo lib > "$T/stage2/usr/lib/libfoo.so"

cat > "$T/libfoo.json" <<'EOF'
{"name":"libfoo","version":"1.0-1","arch":"x86_64","desc":"test library","provides":["foo"]}
EOF
cat > "$T/hello.json" <<'EOF'
{"name":"hello","version":"1.0-1","arch":"x86_64","desc":"test app","deps":["libfoo>=1.0"]}
EOF

$DEV pack --stage "$T/stage2" --meta "$T/libfoo.json" --out "$T/repo/x86_64/libfoo-1.0-1.bulb"
$DEV pack --stage "$T/stage" --meta "$T/hello.json" --out "$T/repo/x86_64/hello-1.0-1.bulb"

mkdir -p "$T/foreign-stage/usr/bin"
printf '#!/bin/sh\necho foreign\n' > "$T/foreign-stage/usr/bin/foreign"
chmod 755 "$T/foreign-stage/usr/bin/foreign"
printf '%s\n' '{"name":"foreign","version":"1.0","arch":"aarch64"}' > "$T/foreign.json"
$DEV pack --stage "$T/foreign-stage" --meta "$T/foreign.json" --out "$T/repo/x86_64/foreign-1.0-aarch64.bulb"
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
test "$($BULB --root "$T/root" info foreign)" = "not found: foreign"
if $BULB --root "$T/root" install foreign >/dev/null 2>&1; then
    echo "FAIL: installed an incompatible repository package" >&2
    exit 1
fi
if $BULB --root "$T/root" --allow-local install "$T/repo/x86_64/foreign-1.0-aarch64.bulb" >/dev/null 2>&1; then
    echo "FAIL: imported an incompatible local package" >&2
    exit 1
fi
test ! -e "$T/root/usr/bin/foreign"
$BULB --root "$T/root" install hello

test -x "$T/root/usr/bin/hello"
test -L "$T/root/usr/bin/hi"
test "$(stat -c %i "$T/root/usr/bin/hello")" = "$(stat -c %i "$T/root/usr/bin/hello-hard")"
test -f "$T/root/usr/lib/libfoo.so"
test -d "$T/root/usr/share/empty"
test "$(stat -c %a "$T/root/usr/share/empty")" = 711
$BULB --root "$T/root" verify
chmod 700 "$T/root/usr/bin/hello"
if $BULB --root "$T/root" verify >/dev/null 2>&1; then
    echo "FAIL: verify accepted a changed file mode" >&2
    exit 1
fi
chmod 755 "$T/root/usr/bin/hello"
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

# A package must not write through a symlinked parent in the target root.
mkdir -p "$T/escape-stage/usr/lib" "$T/escape-root/usr" "$T/outside"
printf escape > "$T/escape-stage/usr/lib/escape"
printf '%s\n' '{"name":"escape","version":"1.0","arch":"x86_64"}' > "$T/escape.json"
$DEV pack --stage "$T/escape-stage" --meta "$T/escape.json" --out "$T/escape.bulb"
ln -s "$T/outside" "$T/escape-root/usr/lib"
if $BULB --root "$T/escape-root" --allow-local install "$T/escape.bulb" >/dev/null 2>&1; then
    echo "FAIL: package wrote through a symlinked parent" >&2
    exit 1
fi
test ! -e "$T/outside/escape"

# Remote recipe catalogs use the same repository keys and trust levels.
mkdir -p "$T/recipes/remote-hello" "$T/recipes/remote-bad"
for name in remote-hello remote-bad; do
    cat > "$T/recipes/$name/recipe.toml" <<EOF
[package]
name = "$name"
version = "1.0"
desc = "remote recipe test"

[build]
sandbox = true
EOF
done
$DEV recipe-repo-add --key "$T/key" "$T/recipes" "$T/recipes/remote-hello/recipe.toml" "$T/recipes/remote-bad/recipe.toml"
test -f "$T/recipes/remote-hello-1.0.toml"
test -f "$T/recipes/remote-bad-1.0.toml"
mkdir -p "$T/community-recipes"
cat > "$T/community-recipes/community-hello.toml" <<'EOF'
[package]
name = "community-hello"
version = "1.0"
desc = "community recipe test"

[build]
sandbox = true
EOF
$DEV recipe-repo-add --key "$T/key" "$T/community-recipes" "$T/community-recipes/community-hello.toml"
$BULB --root "$T/root" repo add recipes "file://$T/recipes" --kind recipe --trust official --key "$(cat "$T/pub")"
$BULB --root "$T/root" repo add community "file://$T/community-recipes" --kind recipe --trust community --key "$(cat "$T/pub")"
$BULB --root "$T/root" recipe search remote | grep -q remote-hello
$BULB --root "$T/root" recipe info remote-hello | grep -q 'trust: official'
$BULB --root "$T/root" build remote-hello --out "$T/out" --cache "$T/build-cache" >/dev/null
test -f "$T/out/remote-hello-1.0-r1-x86_64.bulb"

printf '\n# tampered\n' >> "$T/recipes/remote-bad-1.0.toml"
if $BULB --root "$T/root" build remote-bad --out "$T/out" --cache "$T/build-cache" >/dev/null 2>&1; then
    echo "FAIL: remote build accepted a recipe hash mismatch" >&2
    exit 1
fi
if $BULB --root "$T/root" build community-hello --out "$T/out" --cache "$T/build-cache" >/dev/null 2>&1; then
    echo "FAIL: community recipe built without consent" >&2
    exit 1
fi
$BULB --root "$T/root" --allow-community build community-hello --out "$T/out" --cache "$T/build-cache" >/dev/null
test -f "$T/out/community-hello-1.0-r1-x86_64.bulb"

cp "$T/recipes/recipes.json" "$T/recipes/recipes.json.saved"
printf ' ' >> "$T/recipes/recipes.json"
if $BULB --root "$T/root" recipe search remote >/dev/null 2>&1; then
    echo "FAIL: recipe search accepted a bad catalog signature" >&2
    exit 1
fi
mv "$T/recipes/recipes.json.saved" "$T/recipes/recipes.json"

# Recipe environment variables cannot redirect sandbox mounts or package staging.
mkdir -p "$T/sandbox-outside"
cat > "$T/sandbox-escape.toml" <<EOF
[package]
name = "sandbox-escape"
version = "1.0"

[build.env]
STAGE_DIR = "$T/sandbox-outside"
TOOLCHAIN_DIR = "$T/sandbox-outside"
install = ["printf escaped > \"\$STAGE_DIR/escaped\""]
EOF
if $BULB --root "$T/root" --allow-local build "$T/sandbox-escape.toml" --out "$T/out" --cache "$T/build-cache" >/dev/null 2>&1; then
    echo "FAIL: build.env redirected a controlled sandbox path" >&2
    exit 1
fi
test ! -e "$T/sandbox-outside/escaped"

# When bubblewrap namespaces are available, prove the host root and secrets are hidden.
if command -v bwrap >/dev/null 2>&1 && bwrap --unshare-all true >/dev/null 2>&1; then
    cat > "$T/sandbox-probe.toml" <<'EOF'
[package]
name = "sandbox-probe"
version = "1.0"

[build]
sandbox = true
install = ["test ! -e /etc/shadow", "test -z \"${BULB_SANDBOX_SECRET:-}\"", "mkdir -p \"$DESTDIR/usr/bin\"", "printf probe > \"$DESTDIR/usr/bin/sandbox-probe\""]
EOF
    BULB_SANDBOX_SECRET=leak $BULB --root "$T/root" --allow-local build "$T/sandbox-probe.toml" --out "$T/out" --cache "$T/build-cache" >/dev/null
    test -f "$T/out/sandbox-probe-1.0-r1-x86_64.bulb"
fi

echo "e2e OK"
