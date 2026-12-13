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

# --- B08 Secure Boot enrollment (bulba-secureboot-enroll) ---
# Distinct throwaway PK/KEK/db (fixtures above reuse one cert), real
# .esl/.auth payloads from the host sbsigntools, and a stub efivar that
# strips the AUTH2 header the way firmware does and records write order.
for tool in cert-to-efi-sig-list sign-efi-sig-list; do
	command -v "$tool" >/dev/null 2>&1 || fail "$tool not installed (enrollment test)"
done
ENROLL_TOOL="$ROOT/overlay/usr/bin/bulba-secureboot-enroll"
[ -x "$ENROLL_TOOL" ] || fail "enroll tool missing or not executable: $ENROLL_TOOL"
sh -n "$ENROLL_TOOL" || fail "enroll tool has a syntax error"
if command -v bash >/dev/null 2>&1; then
	bash -n "$ENROLL_TOOL" || fail "enroll tool fails bash -n"
	bash -n "$ROOT/installer/bulba-install.sh" || fail "installer has a syntax error"
fi
ENROLL_KEYS="$TMP/enroll-keys"
ENROLL_CERTS="$TMP/enroll-certs"
ENROLL_BIN="$TMP/enroll-bin"
ENROLL_EFIVARS="$TMP/enroll-efivars"
mkdir -p "$ENROLL_KEYS" "$ENROLL_CERTS" "$ENROLL_BIN" "$ENROLL_EFIVARS"
for name in PK KEK db; do
	openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 1 \
		-subj "/CN=BulbaOS enrollment test $name/" \
		-keyout "$ENROLL_KEYS/$name.key" -out "$ENROLL_CERTS/$name.crt" >/dev/null 2>&1
	cert-to-efi-sig-list "$ENROLL_CERTS/$name.crt" "$ENROLL_CERTS/$name.esl" >/dev/null
done
sign-efi-sig-list -k "$ENROLL_KEYS/PK.key" -c "$ENROLL_CERTS/PK.crt" PK "$ENROLL_CERTS/PK.esl" "$ENROLL_CERTS/PK.auth" >/dev/null
sign-efi-sig-list -k "$ENROLL_KEYS/PK.key" -c "$ENROLL_CERTS/PK.crt" KEK "$ENROLL_CERTS/KEK.esl" "$ENROLL_CERTS/KEK.auth" >/dev/null
sign-efi-sig-list -k "$ENROLL_KEYS/KEK.key" -c "$ENROLL_CERTS/KEK.crt" db "$ENROLL_CERTS/db.esl" "$ENROLL_CERTS/db.auth" >/dev/null
cat > "$ENROLL_BIN/efivar" <<'STUB'
#!/bin/sh
set -eu
name=; file=; write=0
while [ $# -gt 0 ]; do
	case "$1" in
	-n) name=$2; shift 2 ;;
	-f) file=$2; shift 2 ;;
	-w) write=1; shift ;;
	*) shift ;;
	esac
done
[ "$write" -eq 1 ] && [ -n "$name" ] && [ -n "$file" ] || { echo "stub efivar: unsupported invocation" >&2; exit 1; }
printf '%s\n' "${name##*-}" >> "$EFIVAR_LOG"
dw=$(dd if="$file" bs=1 skip=16 count=4 2>/dev/null | od -An -tu1); set -- $dw; dw=$(( $1 + $2 * 256 + $3 * 65536 + $4 * 16777216 ))
revtype=$(dd if="$file" bs=1 skip=20 count=4 2>/dev/null | od -An -tx1 | tr -d ' \n')
{ printf '\007\000\000\000'; if [ "$revtype" = "0002f10e" ]; then dd if="$file" bs=1 skip=$((16 + dw)) 2>/dev/null; else cat "$file"; fi; } > "$EFIVARS_DIR/$name.tmp"
mv "$EFIVARS_DIR/$name.tmp" "$EFIVARS_DIR/$name"
STUB
chmod +x "$ENROLL_BIN/efivar"
ENROLL_LOG="$TMP/enroll-efivar.log"
: > "$ENROLL_LOG"
GLOBAL_GUID=8be4df61-93ca-11d2-aa0d-00e098032b8c
run_enroll() {
	env PATH="$ENROLL_BIN:$PATH" EFIVARS_DIR="$ENROLL_EFIVARS" EFIVAR_LOG="$ENROLL_LOG" \
		BULBA_SECUREBOOT_DIR="$ENROLL_CERTS" "$ENROLL_TOOL" "$@"
}

# Payload construction parses: WIN_CERTIFICATE_UEFI_GUID header, PKCS#7
# DER start, X.509 ESL type, and the payload cert fingerprint == .crt.
for name in PK KEK db; do
	auth="$ENROLL_CERTS/$name.auth"
	dw_bytes=$(dd if="$auth" bs=1 skip=16 count=4 2>/dev/null | od -An -tu1); # shellcheck disable=SC2086
	set -- $dw_bytes
	dw=$(( $1 + $2 * 256 + $3 * 65536 + $4 * 16777216 ))
	[ "$(dd if="$auth" bs=1 skip=20 count=4 2>/dev/null | od -An -tx1 | tr -d ' \n')" = "0002f10e" ] || fail "$name.auth: bad WIN_CERT revision/type"
	[ "$(dd if="$auth" bs=1 skip=24 count=16 2>/dev/null | od -An -tx1 | tr -d ' \n')" = "9dd2af4adf68ee498aa9347d375665a7" ] || fail "$name.auth: bad WIN_CERTIFICATE_UEFI_GUID"
	[ "$(dd if="$auth" bs=1 skip=40 count=1 2>/dev/null | od -An -tx1 | tr -d ' \n')" = "30" ] || fail "$name.auth: PKCS#7 signature does not start with DER SEQUENCE"
	payload_off=$((16 + dw))
	[ "$(dd if="$auth" bs=1 skip="$payload_off" count=16 2>/dev/null | od -An -tx1 | tr -d ' \n')" = "a159c0a5e494a74a87b5ab155c2bf072" ] || fail "$name.auth: payload is not an X.509 signature list"
	sig_bytes=$(dd if="$auth" bs=1 skip=$((payload_off + 24)) count=4 2>/dev/null | od -An -tu1); # shellcheck disable=SC2086
	set -- $sig_bytes
	sig_size=$(( $1 + $2 * 256 + $3 * 65536 + $4 * 16777216 ))
	payload_fp=$(dd if="$auth" bs=1 skip=$((payload_off + 44)) count=$((sig_size - 16)) 2>/dev/null | sha256sum | cut -d' ' -f1)
	crt_fp=$(openssl x509 -in "$ENROLL_CERTS/$name.crt" -outform DER | sha256sum | cut -d' ' -f1)
	[ "$payload_fp" = "$crt_fp" ] || fail "$name.auth payload cert fingerprint != $name.crt fingerprint"
done

# Dry-run: plan only, PK before KEK before db, nothing written.
run_enroll --dry-run > "$TMP/enroll-dryrun.log"
[ ! -s "$ENROLL_LOG" ] || fail "dry-run called efivar -w"
[ -z "$(ls -A "$ENROLL_EFIVARS")" ] || fail "dry-run wrote fixture efivars"
pk_ln=$(grep -n '^PK:' "$TMP/enroll-dryrun.log" | cut -d: -f1)
kek_ln=$(grep -n '^KEK:' "$TMP/enroll-dryrun.log" | cut -d: -f1)
db_ln=$(grep -n '^db:' "$TMP/enroll-dryrun.log" | cut -d: -f1)
[ -n "$pk_ln" ] && [ -n "$kek_ln" ] && [ -n "$db_ln" ] || fail "dry-run plan is missing a variable line"
[ "$pk_ln" -lt "$kek_ln" ] && [ "$kek_ln" -lt "$db_ln" ] || fail "dry-run plan order is not PK -> KEK -> db"

expect_fail run_enroll --check

# Enroll: stub must record exactly PK, KEK, db in that order.
run_enroll > "$TMP/enroll-run.log"
printf 'PK\nKEK\ndb\n' > "$TMP/enroll-expected.log"
cmp -s "$ENROLL_LOG" "$TMP/enroll-expected.log" || fail "enrollment write order is not PK, KEK, db: $(cat "$ENROLL_LOG" | tr '\n' ' ')"
run_enroll --check > "$TMP/enroll-check.log"
grep -q 'status: MATCH' "$TMP/enroll-check.log" || fail "--check after enrollment does not report MATCH"

# Stored db variable is exactly the .auth ESL payload (AUTH2 stripped).
dw_bytes=$(dd if="$ENROLL_CERTS/db.auth" bs=1 skip=16 count=4 2>/dev/null | od -An -tu1); # shellcheck disable=SC2086
	set -- $dw_bytes
dw=$(( $1 + $2 * 256 + $3 * 65536 + $4 * 16777216 ))
dd if="$ENROLL_EFIVARS/$GLOBAL_GUID-db" bs=1 skip=4 of="$TMP/stored-db.esl" 2>/dev/null
dd if="$ENROLL_CERTS/db.auth" bs=1 skip=$((16 + dw)) of="$TMP/auth-db.esl" 2>/dev/null
cmp -s "$TMP/stored-db.esl" "$TMP/auth-db.esl" || fail "stored db variable != db.auth payload"

# Idempotent rerun: success, no further writes.
run_enroll > "$TMP/enroll-rerun.log"
[ "$(wc -l < "$ENROLL_LOG" | tr -d ' ')" = "3" ] || fail "idempotent rerun wrote to firmware again"
grep -q 'already enrolled' "$TMP/enroll-rerun.log" || fail "idempotent rerun did not report already-enrolled no-op"

# Different PK enrolled: refuse before any write, seeded file unchanged.
WRONG_EFIVARS="$TMP/enroll-wrong-efivars"
WRONG_LOG="$TMP/enroll-wrong.log"
mkdir -p "$WRONG_EFIVARS"
openssl req -new -x509 -newkey rsa:2048 -nodes -sha256 -days 1 \
	-subj '/CN=BulbaOS enrollment wrong PK/' -keyout "$TMP/wrong-pk.key" -out "$TMP/wrong-pk.crt" >/dev/null 2>&1
cert-to-efi-sig-list "$TMP/wrong-pk.crt" "$TMP/wrong-pk.esl" >/dev/null
{ printf '\007\000\000\000'; cat "$TMP/wrong-pk.esl"; } > "$WRONG_EFIVARS/$GLOBAL_GUID-PK"
before=$(sha256sum "$WRONG_EFIVARS/$GLOBAL_GUID-PK")
: > "$WRONG_LOG"
expect_fail env PATH="$ENROLL_BIN:$PATH" EFIVARS_DIR="$WRONG_EFIVARS" EFIVAR_LOG="$WRONG_LOG" \
	BULBA_SECUREBOOT_DIR="$ENROLL_CERTS" "$ENROLL_TOOL"
[ ! -s "$WRONG_LOG" ] || fail "refused run (different PK) still wrote to firmware"
[ "$before" = "$(sha256sum "$WRONG_EFIVARS/$GLOBAL_GUID-PK")" ] || fail "refused run (different PK) changed the seeded PK variable"

# Missing db.auth: refuse before any write (never enroll db without KEK
# chain payloads, never handle private keys to improvise one).
NODB_CERTS="$TMP/enroll-nodb-certs"
NODB_EFIVARS="$TMP/enroll-nodb-efivars"
NODB_LOG="$TMP/enroll-nodb.log"
mkdir -p "$NODB_CERTS" "$NODB_EFIVARS"
cp "$ENROLL_CERTS/PK.crt" "$ENROLL_CERTS/KEK.crt" "$ENROLL_CERTS/db.crt" "$ENROLL_CERTS/PK.auth" "$ENROLL_CERTS/KEK.auth" "$NODB_CERTS/"
: > "$NODB_LOG"
expect_fail env PATH="$ENROLL_BIN:$PATH" EFIVARS_DIR="$NODB_EFIVARS" EFIVAR_LOG="$NODB_LOG" \
	BULBA_SECUREBOOT_DIR="$NODB_CERTS" "$ENROLL_TOOL"
[ ! -s "$NODB_LOG" ] || fail "missing-db.auth run still wrote to firmware"
[ -z "$(ls -A "$NODB_EFIVARS")" ] || fail "missing-db.auth run wrote fixture efivars"

# PK.crt only: unsigned setup-mode PK payload is built and enrolls, in
# PK -> KEK -> db order, and reads back matching.
NOPKAUTH_CERTS="$TMP/enroll-nopkauth-certs"
NOPKAUTH_EFIVARS="$TMP/enroll-nopkauth-efivars"
NOPKAUTH_LOG="$TMP/enroll-nopkauth.log"
mkdir -p "$NOPKAUTH_CERTS" "$NOPKAUTH_EFIVARS"
cp "$ENROLL_CERTS/PK.crt" "$ENROLL_CERTS/KEK.crt" "$ENROLL_CERTS/db.crt" "$ENROLL_CERTS/KEK.auth" "$ENROLL_CERTS/db.auth" "$NOPKAUTH_CERTS/"
: > "$NOPKAUTH_LOG"
env PATH="$ENROLL_BIN:$PATH" EFIVARS_DIR="$NOPKAUTH_EFIVARS" EFIVAR_LOG="$NOPKAUTH_LOG" \
	BULBA_SECUREBOOT_DIR="$NOPKAUTH_CERTS" "$ENROLL_TOOL" > "$TMP/enroll-nopkauth-run.log"
cmp -s "$NOPKAUTH_LOG" "$TMP/enroll-expected.log" || fail "PK.crt-only enrollment order is not PK, KEK, db"
env PATH="$ENROLL_BIN:$PATH" EFIVARS_DIR="$NOPKAUTH_EFIVARS" EFIVAR_LOG="$NOPKAUTH_LOG" \
	BULBA_SECUREBOOT_DIR="$NOPKAUTH_CERTS" "$ENROLL_TOOL" --check > "$TMP/enroll-nopkauth-check.log"
grep -q 'status: MATCH' "$TMP/enroll-nopkauth-check.log" || fail "PK.crt-only enrollment does not read back matching"

echo "secureboot tests passed"
