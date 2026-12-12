#!/bin/sh
# Sign and verify BulbaOS EFI binaries and external kernel modules.
set -eu
LC_ALL=C
export LC_ALL

ROOT=$(cd "$(dirname "$0")/.." && pwd)
KEYS=${BULBA_KEYS:-$ROOT/keys}
BULBA_BOOT_EFI=${BULBA_BOOT_EFI:-$ROOT/boot/bulba-boot/target/x86_64-unknown-uefi/release/bulba-boot.efi}
TMP=
SIGNED=
WORK=
KEY_WORK=
GRUB_HYBRID=${GRUB_HYBRID:-/usr/lib/grub/i386-pc/boot_hybrid.img}

die() {
	echo "secureboot: $*" >&2
	exit 1
}

cleanup() {
	[ -z "$TMP" ] || rm -f "$TMP"
	[ -z "$SIGNED" ] || rm -f "$SIGNED"
	[ -z "$WORK" ] || rm -rf "$WORK"
	[ -z "$KEY_WORK" ] || rm -rf "$KEY_WORK"
}
trap cleanup 0 1 2 3 15

set_module_paths() {
	module_images=$1
	SIGN_FILE=${SIGN_FILE:-${BULBA_SIGN_FILE:-$(dirname "$module_images")/build/linux-custom/scripts/sign-file}}
	KERNEL_DIR=${BULBA_KERNEL_DIR:-$(dirname "$(dirname "$SIGN_FILE")")}
}

require_keys() {
	for key_file in db.key db.pem db.crt PK.crt KEK.crt PK.auth KEK.auth db.auth; do
		[ -s "$KEYS/$key_file" ] || die "missing $KEYS/$key_file"
	done
}

require_efi_tools() {
	for tool in sbsign sbverify sbattach awk; do
		command -v "$tool" >/dev/null 2>&1 || die "$tool not installed"
	done
}

require_module_verify_tools() {
	for tool in zstd openssl tail head od tr wc; do
		command -v "$tool" >/dev/null 2>&1 || die "$tool not installed"
	done
}

require_module_tools() {
	require_module_verify_tools
	command -v truncate >/dev/null 2>&1 || die "truncate not installed"
	[ -x "$SIGN_FILE" ] || die "kernel module signer missing: $SIGN_FILE"
}

require_iso_tools() {
	for tool in mcopy xorriso; do
		command -v "$tool" >/dev/null 2>&1 || die "$tool not installed"
	done
}

osirrox() {
	xorriso -osirrox on "$@"
}

check_kernel_keys() {
	[ -s "$KEYS/db.pem" ] || die "missing $KEYS/db.pem"
	[ -s "$KEYS/db.crt" ] || die "missing $KEYS/db.crt"
	for tool in openssl cmp; do
		command -v "$tool" >/dev/null 2>&1 || die "$tool not installed"
	done
	KEY_WORK=$(mktemp -d "${TMPDIR:-/tmp}/bulba-secureboot-keys.XXXXXX")
	openssl pkey -in "$KEYS/db.pem" -noout >/dev/null 2>&1 || die "invalid $KEYS/db.pem"
	openssl x509 -in "$KEYS/db.pem" -noout >/dev/null 2>&1 || die "db.pem has no certificate"
	openssl x509 -in "$KEYS/db.crt" -checkend 0 -noout >/dev/null 2>&1 || die "db certificate is expired or invalid"
	openssl x509 -in "$KEYS/db.pem" -outform DER -out "$KEY_WORK/embedded.crt"
	openssl x509 -in "$KEYS/db.crt" -outform DER -out "$KEY_WORK/db.crt"
	cmp -s "$KEY_WORK/embedded.crt" "$KEY_WORK/db.crt" || die "db.pem certificate does not match db.crt"
	openssl pkey -in "$KEYS/db.pem" -pubout -outform DER -out "$KEY_WORK/db.pub"
	openssl x509 -in "$KEYS/db.crt" -pubkey -noout | openssl pkey -pubin -outform DER -out "$KEY_WORK/cert.pub"
	cmp -s "$KEY_WORK/db.pub" "$KEY_WORK/cert.pub" || die "kernel db.pem/db.crt key mismatch"
	if [ -s "$KEYS/db.key" ]; then
		openssl pkey -in "$KEYS/db.key" -pubout -outform DER -out "$KEY_WORK/db-key.pub"
		cmp -s "$KEY_WORK/db.pub" "$KEY_WORK/db-key.pub" || die "db.key does not match db.pem"
	fi
}

verify_kernel_trust() {
	[ -f "$KERNEL_DIR/.config" ] || die "kernel config missing: $KERNEL_DIR/.config"
	command -v grep >/dev/null 2>&1 || die "grep not installed"
	for setting in \
		'CONFIG_MODULES=y' \
		'CONFIG_MODULE_SIG=y' \
		'CONFIG_MODULE_SIG_FORCE=y' \
		'CONFIG_MODULE_SIG_ALL=y' \
		'CONFIG_MODULE_SIG_SHA512=y' \
		'CONFIG_MODULE_SIG_HASH="sha512"' \
		'CONFIG_MODULE_SIG_KEY="certs/db.pem"' \
		'CONFIG_SYSTEM_TRUSTED_KEYRING=y' \
		'CONFIG_SYSTEM_TRUSTED_KEYS="certs/db.crt"'; do
		grep -Fqx "$setting" "$KERNEL_DIR/.config" || die "kernel trust setting missing: $setting"
	done
	check_kernel_keys
	[ -s "$KERNEL_DIR/certs/db.pem" ] || die "kernel signing key missing: $KERNEL_DIR/certs/db.pem"
	[ -s "$KERNEL_DIR/certs/db.crt" ] || die "kernel trust certificate missing: $KERNEL_DIR/certs/db.crt"
	cmp -s "$KEYS/db.pem" "$KERNEL_DIR/certs/db.pem" || die "kernel certs/db.pem differs from $KEYS/db.pem"
	cmp -s "$KEYS/db.crt" "$KERNEL_DIR/certs/db.crt" || die "kernel certs/db.crt differs from $KEYS/db.crt"
	[ -s "$KERNEL_DIR/certs/signing_key.x509" ] || die "built-in kernel certificate missing: $KERNEL_DIR/certs/signing_key.x509"
	expected=$(openssl x509 -in "$KEYS/db.crt" -noout -fingerprint -sha256) || die "cannot read $KEYS/db.crt"
	actual=$(openssl x509 -inform DER -in "$KERNEL_DIR/certs/signing_key.x509" -noout -fingerprint -sha256) || die "cannot read built-in kernel certificate"
	[ "$actual" = "$expected" ] || die "kernel built-in certificate is not the BulbaOS db certificate"
}

check_release_files() {
	[ -d "$TARGET" ] || die "target missing: $TARGET"
	[ -d "$IMAGES" ] || die "images missing: $IMAGES"
	for efi_file in \
		"$TARGET/boot/bzImage" \
		"$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi" \
		"$TARGET/usr/lib/refind/refind_x64.efi" \
		"$TARGET/usr/share/bulba/bulba.efi" \
		"$IMAGES/bzImage" \
		"$IMAGES/bulba.efi" \
		"$IMAGES/efi-part/EFI/BOOT/bootx64.efi"; do
		[ -s "$efi_file" ] || die "missing $efi_file"
	done
	for module_name in nvidia nvidia-uvm nvidia-modeset nvidia-drm; do
		set -- "$TARGET"/usr/lib/modules/*/updates/"$module_name.ko.zst"
		[ "$#" -eq 1 ] && [ -s "$1" ] || die "missing or ambiguous $module_name.ko.zst"
	done
}

verify_efi() {
	verify_file=$1
	[ -f "$verify_file" ] || die "missing $verify_file"
	listing=$(sbverify --list "$verify_file" 2>&1) || die "cannot inspect $verify_file"
	count=$(printf '%s\n' "$listing" | awk '/^signature [0-9]+$/ { n++ } END { print n+0 }')
	[ "$count" -eq 1 ] || die "expected one signature on $verify_file, found $count"
	sbverify --cert "$KEYS/db.crt" "$verify_file" >/dev/null || die "signature verification failed: $verify_file"
}

sign_efi() {
	efi_file=$1
	[ -f "$efi_file" ] || die "missing $efi_file"
	TMP=$(mktemp "$efi_file.sign.XXXXXX") || die "cannot create temporary output for $efi_file"
	cp -p "$efi_file" "$TMP"
	chmod u+w "$TMP"

	removed=0
	while :; do
		listing=$(sbverify --list "$TMP" 2>&1) || die "cannot inspect $efi_file"
		count=$(printf '%s\n' "$listing" | awk '/^signature [0-9]+$/ { n++ } END { print n+0 }')
		[ "$count" -eq 0 ] && break
		sbattach --remove "$TMP" >/dev/null 2>&1 || die "cannot remove old signatures from $efi_file"
		removed=$((removed + 1))
		[ "$removed" -le 64 ] || die "too many signatures on $efi_file"
	done

	SIGNED="$TMP.signed"
	sbsign --key "$KEYS/db.pem" --cert "$KEYS/db.crt" --output "$SIGNED" "$TMP" >/dev/null || die "sbsign failed: $efi_file"
	chmod --reference="$TMP" "$SIGNED"
	verify_efi "$SIGNED"
	mv -f "$SIGNED" "$efi_file" || die "cannot replace $efi_file"
	SIGNED=
	rm -f "$TMP"
	TMP=
	verify_efi "$efi_file"
	echo "secureboot: signed and verified $efi_file"
}

module_sig_len() {
	ms_file=$1
	marker=$(tail -c 28 "$ms_file" | od -An -tx1 | tr -d ' \n') || return 2
	[ "$marker" = '7e4d6f64756c65207369676e617475726520617070656e6465647e0a' ] || return 1
	ms_header=$(tail -c 40 "$ms_file" | head -c 12 | od -An -tx1 | tr -d ' \n') || return 2
	[ "${#ms_header}" -eq 24 ] || return 2
	ms_hex=${ms_header#????????????????}
	[ "${#ms_hex}" -eq 8 ] || return 2
	ms_len=$((0x$ms_hex)) || return 2
	ms_size=$(wc -c < "$ms_file") || return 2
	[ "$ms_len" -gt 0 ] && [ "$ms_len" -le $((ms_size - 40)) ] || return 2
	printf '%s\n' "$ms_len"
}

strip_module_signatures() {
	strip_file=$1
	while :; do
		if strip_len=$(module_sig_len "$strip_file"); then
			strip_size=$(wc -c < "$strip_file")
			truncate -s "$((strip_size - strip_len - 40))" "$strip_file" || die "cannot strip $strip_file"
		else
			strip_status=$?
			[ "$strip_status" -eq 1 ] || die "malformed module signature on $strip_file"
			break
		fi
	done
}

verify_module() {
	vm_file=$1
	vm_work=$2
	vm_len=$(module_sig_len "$vm_file") || die "missing or malformed module signature: $vm_file"
	vm_size=$(wc -c < "$vm_file")
	vm_content_size=$((vm_size - vm_len - 40))
	tail -c $((vm_len + 40)) "$vm_file" > "$vm_work/trailer" || die "cannot read module signature: $vm_file"
	head -c "$vm_len" "$vm_work/trailer" > "$vm_work/signature.der" || die "cannot extract module signature: $vm_file"
	head -c "$vm_content_size" "$vm_file" > "$vm_work/content.ko" || die "cannot read module content: $vm_file"
	[ "$(wc -c < "$vm_work/signature.der")" -eq "$vm_len" ] || die "short module signature: $vm_file"
	[ "$(wc -c < "$vm_work/content.ko")" -eq "$vm_content_size" ] || die "short module content: $vm_file"
	openssl cms -verify -binary -inform DER -in "$vm_work/signature.der" \
		-content "$vm_work/content.ko" -certfile "$KEYS/db.crt" -noverify -signer "$vm_work/signer.pem" \
		-out /dev/null >/dev/null 2>&1 || die "module signature verification failed: $vm_file"
	expected=$(openssl x509 -in "$KEYS/db.crt" -noout -fingerprint -sha256)
	actual=$(openssl x509 -in "$vm_work/signer.pem" -noout -fingerprint -sha256)
	[ "$actual" = "$expected" ] || die "module signer is not the BulbaOS db certificate: $vm_file"
}

verify_compressed_module() {
	vcm_file=$1
	vcm_work=$2
	zstd -dc -q -f "$vcm_file" -o "$vcm_work/module.ko" || die "cannot decompress $vcm_file"
	verify_module "$vcm_work/module.ko" "$vcm_work"
}

sign_module() {
	mod_file=$1
	[ -f "$mod_file" ] || die "missing $mod_file"
	mod_work=$(mktemp -d "$WORK/module.XXXXXX")
	zstd -dc -q -f "$mod_file" -o "$mod_work/module.ko" || die "cannot decompress $mod_file"
	strip_module_signatures "$mod_work/module.ko"
	if ! "$SIGN_FILE" sha512 "$KEYS/db.key" "$KEYS/db.crt" \
		"$mod_work/module.ko" "$mod_work/module.signed.ko" >"$mod_work/sign.log" 2>&1; then
		cat "$mod_work/sign.log" >&2
		die "module signing failed: $mod_file"
	fi
	verify_module "$mod_work/module.signed.ko" "$mod_work"

	SIGNED=$(mktemp "$mod_file.sign.XXXXXX") || die "cannot create temporary output for $mod_file"
	zstd -q -f "$mod_work/module.signed.ko" -o "$SIGNED" || die "cannot recompress $mod_file"
	verify_compressed_module "$SIGNED" "$mod_work"
	chmod --reference="$mod_file" "$SIGNED"
	mv -f "$SIGNED" "$mod_file" || die "cannot replace $mod_file"
	SIGNED=
	verify_compressed_module "$mod_file" "$mod_work"
	echo "secureboot: signed and verified $mod_file"
}

sign_iso_grub() {
	iso_file=$1
	[ -f "$iso_file" ] || die "missing ISO $iso_file"
	[ -s "$GRUB_HYBRID" ] || die "GRUB hybrid image missing: $GRUB_HYBRID"
	iso_work=$(mktemp -d "$WORK/iso.XXXXXX")
	iso_tree="$iso_work/root"
	mkdir -p "$iso_tree"
	if ! osirrox -indev "$iso_file" -extract / "$iso_tree" >"$iso_work/extract.log" 2>&1; then
		cat "$iso_work/extract.log" >&2
		die "cannot extract ISO tree from $iso_file"
	fi
	find "$iso_tree" -type d -exec chmod u+w {} +
	rm -f "$iso_tree/boot.catalog"
	[ -s "$iso_tree/efi.img" ] || die "ISO has no EFI partition image"
	chmod u+w "$iso_tree/efi.img"

	for grub_name in bootx64.efi bootia32.efi boot.efi; do
		mcopy -i "$iso_tree/efi.img" "::/EFI/BOOT/$grub_name" "$iso_work/$grub_name" || die "cannot extract $grub_name"
		sign_efi "$iso_work/$grub_name"
		mcopy -o -i "$iso_tree/efi.img" "$iso_work/$grub_name" "::/EFI/BOOT/$grub_name" || die "cannot replace $grub_name"
		[ -s "$iso_tree/efi/boot/$grub_name" ] || die "ISO loader missing: /efi/boot/$grub_name"
		sign_efi "$iso_tree/efi/boot/$grub_name"
	done
	[ -s "$iso_tree/boot/vmlinuz-linux" ] || die "live kernel missing from ISO"
	sign_efi "$iso_tree/boot/vmlinuz-linux"

	# A multi-session update leaves the old El Torito LBA intact. Rebuild from
	# the extracted tree so the final catalog references the signed FAT image.
	volume_id=$(xorriso -indev "$iso_file" -pvd_info 2>/dev/null | awk '/^Volume Id[[:space:]]*:/ { sub(/^[^:]*:[[:space:]]*/, ""); print; exit }')
	[ -n "$volume_id" ] || die "cannot read ISO volume id from $iso_file"
	SIGNED="$iso_file.signed"
	rm -f "$SIGNED"
	if ! xorriso -as mkisofs -graft-points -V "$volume_id" \
		-b boot/grub/i386-pc/eltorito.img -no-emul-boot -boot-load-size 4 -boot-info-table \
		--grub2-boot-info --grub2-mbr "$GRUB_HYBRID" \
		-hfsplus -apm-block-size 2048 \
		-hfsplus-file-creator-type chrp tbxj /System/Library/CoreServices/.disk_label \
		-hfs-bless-by i /System/Library/CoreServices/boot.efi \
		-eltorito-alt-boot -e efi.img -no-emul-boot --protective-msdos-label \
		-o "$SIGNED" -r "$iso_tree" >"$iso_work/xorriso.log" 2>&1; then
		cat "$iso_work/xorriso.log" >&2
		die "cannot rebuild ISO with signed GRUB: $iso_file"
	fi

	if ! osirrox -indev "$SIGNED" -extract /efi.img "$iso_work/efi-final.img" >"$iso_work/final-extract.log" 2>&1; then
		cat "$iso_work/final-extract.log" >&2
		die "cannot re-extract EFI partition from signed ISO"
	fi
	chmod u+w "$iso_work/efi-final.img"
	for grub_name in bootx64.efi bootia32.efi boot.efi; do
		mcopy -i "$iso_work/efi-final.img" "::/EFI/BOOT/$grub_name" "$iso_work/final-$grub_name" || die "cannot verify $grub_name"
		verify_efi "$iso_work/final-$grub_name"
		osirrox -indev "$SIGNED" -extract "/efi/boot/$grub_name" "$iso_work/final-iso-$grub_name" >"$iso_work/final-iso-$grub_name.log" 2>&1 || {
			cat "$iso_work/final-iso-$grub_name.log" >&2
			die "cannot verify /efi/boot/$grub_name"
		}
		verify_efi "$iso_work/final-iso-$grub_name"
	done

	osirrox -indev "$SIGNED" -extract /boot/vmlinuz-linux "$iso_work/vmlinuz-final" >"$iso_work/kernel-final-extract.log" 2>&1 || {
		cat "$iso_work/kernel-final-extract.log" >&2
		die "cannot re-extract live kernel from signed ISO"
	}
	verify_efi "$iso_work/vmlinuz-final"
	boot_report=$(xorriso -indev "$SIGNED" -report_el_torito plain 2>/dev/null)
	case $boot_report in *BIOS*) ;; *) die "signed ISO lost its BIOS El Torito entry" ;; esac
	case $boot_report in *UEFI*) ;; *) die "signed ISO lost its UEFI El Torito entry" ;; esac
	case $boot_report in */efi.img*) ;; *) die "signed ISO lost its EFI image path" ;; esac
	mv -f "$SIGNED" "$iso_file" || die "cannot replace $iso_file"
	SIGNED=
	echo "secureboot: signed and verified live GRUB and kernel in $iso_file"
}



case ${1:-} in
	check)
		[ "$#" -eq 1 ] || die "usage: $0 check"
		check_kernel_keys
		;;
	--check)
		[ "$#" -le 2 ] || die "usage: $0 --check [IMAGES]"
		set_module_paths "${2:-$ROOT/buildroot/output/images}"
		require_keys
		require_efi_tools
		require_module_tools
		check_kernel_keys
		;;
	--check-kernel)
		[ "$#" -le 2 ] || die "usage: $0 --check-kernel [IMAGES]"
		set_module_paths "${2:-$ROOT/buildroot/output/images}"
		require_keys
		require_module_tools
		verify_kernel_trust
		echo "secureboot: kernel trusts $KEYS/db.crt"
		;;
	--check-release)
		[ "$#" -eq 3 ] || die "usage: $0 --check-release TARGET IMAGES"
		TARGET=$2
		IMAGES=$3
		set_module_paths "$IMAGES"
		check_release_files
		require_keys
		require_efi_tools
		require_module_tools
		verify_kernel_trust
		;;
	--sign-efi)
		[ "$#" -eq 2 ] || die "usage: $0 --sign-efi FILE"
		require_keys
		require_efi_tools
		check_kernel_keys
		sign_efi "$2"
		;;
	--verify-efi)
		[ "$#" -eq 2 ] || die "usage: $0 --verify-efi FILE"
		require_keys
		require_efi_tools
		verify_efi "$2"
		echo "secureboot: verified $2"
		;;
	--verify-module)
		[ "$#" -eq 2 ] || die "usage: $0 --verify-module FILE.ko.zst"
		require_keys
		require_module_verify_tools
		check_kernel_keys
		WORK=$(mktemp -d "${TMPDIR:-/tmp}/bulba-secureboot.XXXXXX")
		verify_compressed_module "$2" "$WORK"
		echo "secureboot: verified module signer $2"
		;;
	--sign-iso)
		[ "$#" -eq 2 ] || die "usage: $0 --sign-iso ISO"
		require_keys
		require_efi_tools
		require_iso_tools
		check_kernel_keys
		WORK=$(mktemp -d "$(dirname "$2")/.bulba-secureboot.XXXXXX")
		sign_iso_grub "$2"
		;;
	--*)
		die "usage: $0 [TARGET IMAGES|check|--check [IMAGES]|--check-kernel [IMAGES]|--check-release TARGET IMAGES|--sign-efi FILE|--verify-efi FILE|--verify-module FILE.ko.zst|--sign-iso ISO]"
		;;
	*)
		[ "$#" -le 2 ] || die "usage: $0 [TARGET IMAGES]"
		TARGET=${1:-$ROOT/buildroot/output/target}
		IMAGES=${2:-$ROOT/buildroot/output/images}
		set_module_paths "$IMAGES"
		check_release_files
		require_keys
		require_efi_tools
		require_module_tools
		verify_kernel_trust
		WORK=$(mktemp -d "${TMPDIR:-/tmp}/bulba-secureboot.XXXXXX")

		for efi_file in \
			"$TARGET/boot/bzImage" \
			"$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi" \
			"$TARGET/usr/lib/refind/refind_x64.efi" \
			"$TARGET/usr/share/bulba/bulba.efi" \
			"$IMAGES/bzImage" \
			"$IMAGES/bulba.efi" \
			"$IMAGES/efi-part/EFI/BOOT/bootx64.efi"; do
			sign_efi "$efi_file"
		done
		for efi_file in "$TARGET/boot/vmlinuz-linux" "$TARGET/boot/Image" \
			"$TARGET"/usr/lib/refind/drivers_x64/*.efi \
			"$BULBA_BOOT_EFI"; do
			[ ! -e "$efi_file" ] || sign_efi "$efi_file"
		done

		for module_name in nvidia nvidia-uvm nvidia-modeset nvidia-drm; do
			set -- "$TARGET"/usr/lib/modules/*/updates/"$module_name.ko.zst"
			[ "$#" -eq 1 ] && [ -f "$1" ] || die "missing or ambiguous $module_name.ko.zst"
			sign_module "$1"
		done

		install -d "$TARGET/usr/share/bulba/secureboot"
		install -m644 "$KEYS/PK.crt" "$KEYS/KEK.crt" "$KEYS/db.crt" \
			"$KEYS/PK.auth" "$KEYS/KEK.auth" "$KEYS/db.auth" \
			"$TARGET/usr/share/bulba/secureboot/"
		;;
esac
