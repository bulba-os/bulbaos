#!/bin/sh
set -eu

ROOT=$(cd "$(dirname "$0")/.." && pwd)
STUB=${STUB:-/usr/lib/systemd/boot/efi/linuxx64.efi.stub}
TMP=$(mktemp -d "${TMPDIR:-/tmp}/bulba-secureboot-test.XXXXXX")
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

verify_efi() {
	count=$(sbverify --list "$1" | grep -c '^signature [0-9]')
	[ "$count" -eq 1 ] || fail "expected one signature on $1, found $count"
	sbverify --cert "$KEYS/db.crt" "$1" >/dev/null
}

for tool in openssl grub-mkrescue osirrox mcopy xorriso sbsign sbverify sbattach zstd sha256sum grep cmp awk ukify; do
	command -v "$tool" >/dev/null 2>&1 || fail "$tool not installed"
done
[ -s "$STUB" ] || fail "missing EFI stub: $STUB"
SIGN_FILE=${SIGN_FILE:-$ROOT/buildroot/output/build/linux-custom/scripts/sign-file}
[ -x "$SIGN_FILE" ] || fail "kernel module signer missing: $SIGN_FILE"

KEYS="$TMP/keys"
TARGET="$TMP/target"
IMAGES="$TMP/images"
KERNEL_DIR="$TMP/kernel"
mkdir -p "$KEYS" "$TARGET/boot" "$TARGET/usr/lib/systemd/boot/efi" \
	"$TARGET/usr/lib/refind" "$TARGET/usr/share/bulba" "$TARGET/usr/lib/modules/1.0-test/updates" \
	"$IMAGES/efi-part/EFI/BOOT" "$KERNEL_DIR/certs" \
	"$TMP/build/linux-custom/include/config"

openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 1 \
	-subj '/CN=BulbaOS Secure Boot test/' \
	-keyout "$KEYS/db.key" -out "$KEYS/db.crt" >/dev/null 2>&1
cat "$KEYS/db.key" "$KEYS/db.crt" > "$KEYS/db.pem"
chmod 600 "$KEYS/db.pem"
for name in PK KEK; do
	cp "$KEYS/db.crt" "$KEYS/$name.crt"
	cp "$KEYS/db.crt" "$KEYS/$name.auth"
done
cp "$KEYS/db.crt" "$KEYS/db.auth"

cp "$KEYS/db.pem" "$KEYS/db.crt" "$KERNEL_DIR/certs/"
openssl x509 -in "$KEYS/db.crt" -outform DER -out "$KERNEL_DIR/certs/signing_key.x509"
cat > "$KERNEL_DIR/.config" <<'EOF'
CONFIG_MODULES=y
CONFIG_MODULE_SIG=y
CONFIG_MODULE_SIG_FORCE=y
CONFIG_MODULE_SIG_ALL=y
CONFIG_MODULE_SIG_SHA512=y
CONFIG_MODULE_SIG_HASH="sha512"
CONFIG_MODULE_SIG_KEY="certs/db.pem"
CONFIG_SYSTEM_TRUSTED_KEYRING=y
CONFIG_SYSTEM_TRUSTED_KEYS="certs/db.crt"
EOF
printf 'NAME=BulbaOS\nID=bulbaos\n' > "$TARGET/usr/lib/os-release"
printf '1.0-test\n' > "$TMP/build/linux-custom/include/config/kernel.release"
export BULBA_KEYS="$KEYS" SIGN_FILE="$SIGN_FILE" BULBA_KERNEL_DIR="$KERNEL_DIR"

cp "$STUB" "$TMP/fixture.efi"
cp "$TMP/fixture.efi" "$TMP/bulba-boot.efi"
export BULBA_BOOT_EFI="$TMP/bulba-boot.efi"
for file in \
	"$TARGET/boot/bzImage" \
	"$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi" \
	"$TARGET/usr/lib/refind/refind_x64.efi" \
	"$TARGET/usr/share/bulba/bulba.efi" \
	"$IMAGES/bzImage" \
	"$IMAGES/bulba.efi" \
	"$IMAGES/efi-part/EFI/BOOT/bootx64.efi"; do
	cp "$TMP/fixture.efi" "$file"
done
for name in nvidia nvidia-uvm nvidia-modeset nvidia-drm; do
	printf 'test module payload: %s\n' "$name" > "$TMP/$name.ko"
	zstd -q -f "$TMP/$name.ko" -o "$TARGET/usr/lib/modules/1.0-test/updates/$name.ko.zst"
done
mkdir -p "$TARGET/etc/sudoers.d"
printf 'root ALL=(ALL:ALL) ALL\n' > "$TARGET/etc/sudoers"
printf 'bulba ALL=(root) NOPASSWD: /usr/bin/true\n' > "$TARGET/etc/sudoers.d/50-bulba-oobe"
chmod 440 "$TARGET/etc/sudoers" "$TARGET/etc/sudoers.d/50-bulba-oobe"
sudoers_before=$(sha256sum "$TARGET/etc/sudoers")
oobe_before=$(sha256sum "$TARGET/etc/sudoers.d/50-bulba-oobe")

expect_fail "$ROOT/scripts/sign-secureboot.sh" --verify-efi "$TMP/fixture.efi"
expect_fail "$ROOT/scripts/sign-secureboot.sh" --verify-module "$TARGET/usr/lib/modules/1.0-test/updates/nvidia.ko.zst"
"$ROOT/scripts/sign-secureboot.sh" --check-release "$TARGET" "$IMAGES"
"$ROOT/scripts/sign-secureboot.sh" --check-kernel "$IMAGES"
UKIFY="$(command -v ukify)" STUB="$TMP/fixture.efi" \
	"$ROOT/scripts/build-uki.sh" --check "$TARGET" "$IMAGES"
"$ROOT/scripts/sign-secureboot.sh" "$TARGET" "$IMAGES"
"$ROOT/scripts/sign-secureboot.sh" "$TARGET" "$IMAGES"
verify_efi "$TMP/bulba-boot.efi"
[ "$sudoers_before" = "$(sha256sum "$TARGET/etc/sudoers")" ] || fail "signing changed /etc/sudoers"
[ "$oobe_before" = "$(sha256sum "$TARGET/etc/sudoers.d/50-bulba-oobe")" ] || fail "signing changed the OOBE sudoers drop-in"

for file in \
	"$TARGET/boot/bzImage" \
	"$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi" \
	"$TARGET/usr/lib/refind/refind_x64.efi" \
	"$TARGET/usr/share/bulba/bulba.efi" \
	"$IMAGES/bzImage" \
	"$IMAGES/bulba.efi" \
	"$IMAGES/efi-part/EFI/BOOT/bootx64.efi"; do
	verify_efi "$file"
done
for module in "$TARGET"/usr/lib/modules/1.0-test/updates/*.ko.zst; do
	zstd -dc -q "$module" > "$TMP/check.ko"
	count=$(grep -a -o '~Module signature appended~' "$TMP/check.ko" | wc -l)
	[ "$count" -eq 1 ] || fail "expected one module signature on $module, found $count"
	"$ROOT/scripts/sign-secureboot.sh" --verify-module "$module"
done

mv "$TARGET/usr/lib/refind/refind_x64.efi" "$TMP/refind.saved"
expect_fail "$ROOT/scripts/sign-secureboot.sh" --check-release "$TARGET" "$IMAGES"
mv "$TMP/refind.saved" "$TARGET/usr/lib/refind/refind_x64.efi"

openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 1 \
	-subj '/CN=Wrong kernel key/' -keyout "$TMP/wrong.key" -out "$TMP/wrong.crt" >/dev/null 2>&1
openssl x509 -in "$TMP/wrong.crt" -outform DER -out "$KERNEL_DIR/certs/signing_key.x509"
expect_fail "$ROOT/scripts/sign-secureboot.sh" --check-kernel "$IMAGES"
openssl x509 -in "$KEYS/db.crt" -outform DER -out "$KERNEL_DIR/certs/signing_key.x509"
"$SIGN_FILE" sha512 "$TMP/wrong.key" "$TMP/wrong.crt" "$TMP/nvidia.ko" "$TMP/wrong.ko" >/dev/null 2>&1
zstd -q -f "$TMP/wrong.ko" -o "$TMP/wrong.ko.zst"
expect_fail "$ROOT/scripts/sign-secureboot.sh" --verify-module "$TMP/wrong.ko.zst"

expect_fail env BULBA_KEYS="$TMP/missing-keys" "$ROOT/scripts/sign-secureboot.sh" --sign-efi "$TMP/fixture.efi"
MINBIN="$TMP/minbin"
mkdir -p "$MINBIN"
ln -s "$(command -v dirname)" "$MINBIN/dirname"
expect_fail env PATH="$MINBIN" "$ROOT/scripts/sign-secureboot.sh" --sign-efi "$TMP/fixture.efi"

FAILBIN="$TMP/failbin"
mkdir -p "$FAILBIN"
printf '#!/bin/sh\nexit 1\n' > "$FAILBIN/sbsign"
chmod +x "$FAILBIN/sbsign"
cp "$TMP/fixture.efi" "$TMP/sign-failure.efi"
before=$(sha256sum "$TMP/sign-failure.efi")
expect_fail env PATH="$FAILBIN:$PATH" "$ROOT/scripts/sign-secureboot.sh" --sign-efi "$TMP/sign-failure.efi"
[ "$before" = "$(sha256sum "$TMP/sign-failure.efi")" ] || fail "sbsign failure changed the input"

printf '#!/bin/sh\nexit 1\n' > "$FAILBIN/ukify"
chmod +x "$FAILBIN/ukify"
printf 'old UKI\n' > "$TARGET/usr/share/bulba/bulba.efi"
before=$(sha256sum "$TARGET/usr/share/bulba/bulba.efi")
expect_fail env UKIFY="$FAILBIN/ukify" STUB="$TMP/fixture.efi" \
	"$ROOT/scripts/build-uki.sh" "$TARGET" "$IMAGES"
[ "$before" = "$(sha256sum "$TARGET/usr/share/bulba/bulba.efi")" ] || fail "ukify failure changed the old UKI"
expect_fail env UKIFY="$TMP/no-ukify" STUB="$TMP/fixture.efi" \
	"$ROOT/scripts/build-uki.sh" --check "$TARGET" "$IMAGES"

ISO_STAGE="$TMP/iso-stage"
mkdir -p "$ISO_STAGE/boot/grub"
cp "$TMP/fixture.efi" "$ISO_STAGE/boot/vmlinuz-linux"
printf 'set timeout=0\n' > "$ISO_STAGE/boot/grub/grub.cfg"
"$ROOT/scripts/sign-secureboot.sh" --sign-efi "$ISO_STAGE/boot/vmlinuz-linux"
grub-mkrescue -o "$TMP/test.iso" "$ISO_STAGE" -- -volid SECUREBOOT-TEST >"$TMP/grub.log" 2>&1 || {
	cat "$TMP/grub.log" >&2
	fail "grub-mkrescue failed"
}
before=$(sha256sum "$TMP/test.iso")
expect_fail env GRUB_HYBRID="$TMP/missing-hybrid.img" "$ROOT/scripts/sign-secureboot.sh" --sign-iso "$TMP/test.iso"
[ "$before" = "$(sha256sum "$TMP/test.iso")" ] || fail "missing GRUB hybrid image changed the input ISO"
"$ROOT/scripts/sign-secureboot.sh" --sign-iso "$TMP/test.iso"
"$ROOT/scripts/sign-secureboot.sh" --sign-iso "$TMP/test.iso"
volume_id=$(xorriso -indev "$TMP/test.iso" -pvd_info 2>/dev/null | awk '/^Volume Id[[:space:]]*:/ { sub(/^[^:]*:[[:space:]]*/, ""); print; exit }')
[ "$volume_id" = SECUREBOOT-TEST ] || fail "ISO volume id changed to $volume_id"

osirrox -indev "$TMP/test.iso" -extract /efi.img "$TMP/final-efi.img" >/dev/null
chmod u+w "$TMP/final-efi.img"
for name in bootx64.efi bootia32.efi boot.efi; do
	mcopy -i "$TMP/final-efi.img" "::/EFI/BOOT/$name" "$TMP/final-$name"
	verify_efi "$TMP/final-$name"
	osirrox -indev "$TMP/test.iso" -extract "/efi/boot/$name" "$TMP/final-iso-$name" >/dev/null
	verify_efi "$TMP/final-iso-$name"
done
osirrox -indev "$TMP/test.iso" -extract /boot/vmlinuz-linux "$TMP/final-kernel" >/dev/null
verify_efi "$TMP/final-kernel"

echo "secureboot tests passed"
