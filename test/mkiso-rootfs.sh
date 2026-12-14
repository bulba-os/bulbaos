#!/bin/sh
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d "${TMPDIR:-/tmp}/bulba-mkiso-test.XXXXXX")
trap 'rm -rf "$TMP"' 0 1 2 3 15

fail() {
	echo "FAIL: $*" >&2
	exit 1
}

expect_fail() {
	if "$@" >"$TMP/expected-fail.log" 2>&1; then
		cat "$TMP/expected-fail.log" >&2
		fail "command unexpectedly succeeded: $*"
	fi
}

for tool in mksquashfs unsquashfs cmp sha256sum awk id; do
	command -v "$tool" >/dev/null 2>&1 || fail "$tool not installed"
done

REPO="$TMP/repo"
BR="$TMP/output"
TARGET="$BR/target"
IMAGES="$BR/images"
STAGE="$TMP/iso"
OUT="$TMP/bulbaos.iso"
export TARGET

mkdir -p "$REPO/scripts" "$REPO/build" "$REPO/installer" "$REPO/overlay" \
	"$TARGET/etc/sudoers.d" "$TARGET/usr/bin" "$IMAGES" "$TMP/bin"
cp "$ROOT/scripts/mkiso.sh" "$REPO/scripts/mkiso.sh"
cp "$ROOT/scripts/boot-cmdline.sh" "$REPO/scripts/boot-cmdline.sh"

cat > "$REPO/scripts/build-uki.sh" <<'EOF'
#!/bin/sh
exit 0
EOF
cat > "$REPO/scripts/sign-secureboot.sh" <<'EOF'
#!/bin/sh
set -eu
if [ "${1:-}" = "--sign-iso" ]; then
	[ "$#" -eq 2 ] && [ -s "$2" ]
	[ "${FAIL_ISO_SIGN:-0}" -eq 0 ] || exit 1
fi
EOF
cat > "$TMP/bin/sudo" <<'EOF'
#!/bin/sh
set -eu
[ "${1:-}" = "-n" ] && shift
if [ "$#" -eq 4 ] && [ "$1" = "chown" ] && [ "$2" = "-R" ] && [ "$4" = "$TARGET" ]; then
	[ "$3" = "$(id -u):$(id -g)" ] || {
		echo "mkiso must not require a root-owned staging tree" >&2
		exit 1
	}
fi
exec "$@"
EOF
cat > "$TMP/bin/rsync" <<'EOF'
#!/bin/sh
exit 0
EOF
cat > "$TMP/bin/grub-mkrescue" <<'EOF'
#!/bin/sh
set -eu
out=
while [ "$#" -gt 0 ]; do
	case $1 in
		-o) out=$2; shift 2 ;;
		*) shift ;;
	esac
done
[ -n "$out" ]
printf 'fixture ISO\n' > "$out"
EOF
chmod +x "$REPO/scripts/"*.sh "$TMP/bin/"*

: > "$REPO/build/initramfs-live.img"
: > "$REPO/build/bulb"
: > "$REPO/installer/bulba-install.sh"
: > "$IMAGES/bzImage"
printf 'stub' > "$IMAGES/bulbaos-installed.efi"
printf 'stub' > "$IMAGES/bulbaos-recovery.efi"
printf 'stub' > "$IMAGES/bulba-boot.efi"
: > "$TARGET/usr/bin/sudo"
: > "$TARGET/usr/bin/bulba-hello"; chmod 755 "$TARGET/usr/bin/bulba-hello"
printf 'root ALL=(ALL:ALL) ALL\n' > "$TARGET/etc/sudoers"
printf 'bulba ALL=(root) NOPASSWD: /usr/bin/true\n' > "$TARGET/etc/sudoers.d/50-bulba-oobe"
chmod 440 "$TARGET/etc/sudoers" "$TARGET/etc/sudoers.d/50-bulba-oobe"

sudoers_before=$(sha256sum "$TARGET/etc/sudoers")
oobe_before=$(sha256sum "$TARGET/etc/sudoers.d/50-bulba-oobe")
BR_OUT="$BR" ISO_STAGE="$STAGE" ISO_OUT="$OUT" PATH="$TMP/bin:$PATH" \
	"$REPO/scripts/mkiso.sh"
[ "$sudoers_before" = "$(sha256sum "$TARGET/etc/sudoers")" ] || fail "mkiso changed /etc/sudoers"
[ "$oobe_before" = "$(sha256sum "$TARGET/etc/sudoers.d/50-bulba-oobe")" ] || fail "mkiso changed the OOBE sudoers drop-in"

image="$STAGE/bulba/rootfs.squashfs"
[ -s "$image" ] || fail "rootfs image missing"
listing=$(unsquashfs -lls "$image")
for file in etc/sudoers etc/sudoers.d/50-bulba-oobe; do
	unsquashfs -cat "$image" "$file" > "$TMP/actual"
	cmp "$TARGET/$file" "$TMP/actual" || fail "$file is empty or changed in the rootfs image"
	line=$(printf '%s\n' "$listing" | awk -v path="squashfs-root/$file" '$NF == path')
	case $line in
		*" root/root "*) ;;
		*) fail "$file is not root-owned in the rootfs image: $line" ;;
	esac
done
line=$(printf '%s\n' "$listing" | awk '$NF == "squashfs-root/usr/bin/sudo"')
case $line in
	-rwsr-xr-x\ root/root\ *) ;;
	*) fail "sudo lost its setuid bit or root ownership: $line" ;;
esac

printf 'previous release\n' > "$OUT"
before=$(sha256sum "$OUT")
expect_fail env FAIL_ISO_SIGN=1 BR_OUT="$BR" ISO_STAGE="$STAGE" ISO_OUT="$OUT" \
	PATH="$TMP/bin:$PATH" "$REPO/scripts/mkiso.sh"
[ "$before" = "$(sha256sum "$OUT")" ] || fail "failed ISO signing replaced the previous release"

echo "mkiso rootfs tests passed"
