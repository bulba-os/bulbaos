#!/bin/bash
# bulba-install - offline BulbaOS installer backend.
# Creates a GPT disk with a FAT32 ESP, a swap partition and a Btrfs root
# (zstd:15 compression), copies the live squashfs onto it, and installs
# a signed installed-system UKI on the ESP for the selected loader. The UKI
# embeds kernel, initrd and the installed root cmdline, so loader
# entries carry no initrd=/options lines (Secure Boot stubs would
# ignore loader options anyway, and rEFInd drops root= for raw kernels).
# --encrypt replaces that boot shape with LUKS2 root + a conventional
# systemd-boot entry (signed kernel + target-built Booster initrd), because
# the machine-specific crypttab and TPM2 tokens cannot live in a prebuilt
# UKI. Design and tradeoffs: docs/DISK-ENCRYPTION.md.
set -euo pipefail

DISK=""
USERNAME="bulba"
PASSWORD=""
HOSTNAME="bulba"
SYS_LANG="C.UTF-8"
SYS_TZ="UTC"
SYS_KEYMAP="us"
ERASE=0
ENROLL_SECUREBOOT=0
OOBE_MODE=1
BOOTLOADER=systemd-boot
TARGET=/mnt/bulba
# Disk encryption (docs/DISK-ENCRYPTION.md). Off by default; --encrypt is
# only accepted with the systemd-boot loader because the encrypted boot
# entry is a conventional kernel+initrd entry, not a UKI.
ENCRYPT=0
ENCRYPT_PASSWORD_STDIN=0
ENC_PASS=""
TPM2=1
DRY_RUN=0
CONFIRM_ERASE=0
RECOVERY_KEY=""
TPM2_ENROLLED=0
LUKS_UUID=""

log() { printf '[bulba-install] %s\n' "$*"; }
fail() { printf '[bulba-install] ERROR: %s\n' "$*" >&2; exit 1; }

# Show the one-time recovery key. It is never written to the log file by the
# caller; it goes to stdout (the install summary), to /root/recovery-key.txt
# in the installed system (0600) and nowhere else. A terminal install waits
# for Enter so the key is not scrolled away; a piped/GUI run does not block.
announce_recovery_key() {
	log "disk encryption recovery key (store it OFF this disk):"
	printf '\n    RECOVERY KEY: %s\n\n' "$RECOVERY_KEY"
	printf 'Without it, a forgotten passphrase or a TPM reset means the data is gone.\n'
	if [ -t 0 ] && [ -r /dev/tty ]; then
		printf 'Press Enter after saving the recovery key... ' > /dev/tty
		IFS= read -r _ < /dev/tty || true
		printf '\n' > /dev/tty
	fi
}

while [ $# -gt 0 ]; do
	case "$1" in
	--disk) DISK=${2:-}; shift 2 ;;
	--user) USERNAME=${2:-}; shift 2 ;;
	--password) PASSWORD=${2:-}; shift 2 ;;
	--hostname) HOSTNAME=${2:-}; shift 2 ;;
	--lang) SYS_LANG=${2:-}; shift 2 ;;
	--timezone) SYS_TZ=${2:-}; shift 2 ;;
	--keymap) SYS_KEYMAP=${2:-}; shift 2 ;;
	--bootloader) BOOTLOADER=${2:-}; shift 2 ;;
	--encrypt) ENCRYPT=1; shift ;;
	--encrypt-password-stdin) ENCRYPT_PASSWORD_STDIN=1; shift ;;
	--no-tpm2) TPM2=0; shift ;;
	--dry-run) DRY_RUN=1; shift ;;
	--confirm-erase) CONFIRM_ERASE=1; shift ;;
	--yes) ERASE=1; shift ;;
	--enroll-secureboot) ENROLL_SECUREBOOT=1; shift ;;
	*) fail "unknown argument: $1" ;;
	esac
done

[ -d /sys/firmware/efi ] || fail "UEFI firmware is required"
case "$BOOTLOADER" in
	systemd-boot|refind|bulba-boot) ;;
	*) fail "unsupported bootloader: $BOOTLOADER" ;;
esac
[ "$ENCRYPT_PASSWORD_STDIN" -eq 0 ] || [ "$ENCRYPT" -eq 1 ] || fail "--encrypt-password-stdin requires --encrypt"
if [ "$ENCRYPT" -eq 1 ]; then
	[ "$BOOTLOADER" = systemd-boot ] || fail "--encrypt is only supported with --bootloader systemd-boot (the encrypted boot entry is a conventional kernel+initrd entry)"
fi
[ -n "$DISK" ] || fail "--disk is required"
[ -b "$DISK" ] || fail "$DISK is not a block device"
[ "$(lsblk -dn -o TYPE "$DISK" 2>/dev/null)" = disk ] || fail "$DISK is not a whole disk"
[ "$ERASE" -eq 1 ] || fail "refusing to erase $DISK without --yes"
# Password is intentionally optional: OOBE sets it after installation.
if [ -n "$PASSWORD" ]; then
	OOBE_MODE=0
	[ "${#PASSWORD}" -ge 8 ] || fail "password must be at least 8 characters"
	[ "${#PASSWORD}" -le 128 ] || fail "password is too long"
	[[ "$PASSWORD" != *:* && "$PASSWORD" != *[[:cntrl:]]* ]] || fail "password cannot contain colons or control characters"
fi
# LUKS passphrase: never on a command line or in a log (docs/DISK-ENCRYPTION.md).
# --encrypt-password-stdin is the GUI/automation path; without it the
# backend asks twice on the terminal with echo off. A dry run only reports
# where it would come from.
if [ "$ENCRYPT" -eq 1 ] && [ "$DRY_RUN" -eq 0 ]; then
	if [ "$ENCRYPT_PASSWORD_STDIN" -eq 1 ]; then
		IFS= read -r ENC_PASS || [ -n "$ENC_PASS" ] || fail "no encryption passphrase on stdin"
	else
		[ -r /dev/tty ] || fail "no terminal for the encryption passphrase (use --encrypt-password-stdin)"
		printf 'Encryption passphrase (min 8 chars; 4+ random words beat a short complex one): ' > /dev/tty
		IFS= read -r -s ENC_PASS < /dev/tty || true
		printf '\nRepeat passphrase: ' > /dev/tty
		IFS= read -r -s ENC_REPEAT < /dev/tty || true
		printf '\n' > /dev/tty
		[ "$ENC_PASS" = "$ENC_REPEAT" ] || fail "encryption passphrases do not match"
	fi
	[ "${#ENC_PASS}" -ge 8 ] || fail "encryption passphrase must be at least 8 characters"
	[ "${#ENC_PASS}" -le 512 ] || fail "encryption passphrase is too long"
	[ "${#ENC_PASS}" -ge 12 ] || log "hint: a longer passphrase (4+ random words) is much harder to guess"
fi
[[ "$USERNAME" =~ ^[a-z_][a-z0-9_-]*$ ]] || fail "invalid username: $USERNAME"
[ "${#USERNAME}" -le 32 ] || fail "username is too long"
[ "$USERNAME" != root ] || fail "root cannot be used as the desktop account"
[ "${#HOSTNAME}" -le 64 ] || fail "hostname is too long"
[[ "$HOSTNAME" =~ ^[a-zA-Z0-9]([a-zA-Z0-9.-]*[a-zA-Z0-9])?$ ]] || fail "invalid hostname: $HOSTNAME"
[[ "$HOSTNAME" != *..* && "$HOSTNAME" != *.-* && "$HOSTNAME" != *-. ]] || fail "invalid hostname: $HOSTNAME"
[[ "$SYS_LANG" =~ ^[A-Za-z0-9_.@-]+$ ]] || fail "invalid language: $SYS_LANG"
[[ "$SYS_TZ" =~ ^[A-Za-z0-9_./+-]+$ ]] || fail "invalid timezone: $SYS_TZ"
[[ "$SYS_TZ" != *..* && "$SYS_TZ" != .* && "$SYS_TZ" != */ ]] || fail "invalid timezone: $SYS_TZ"
[[ "$SYS_KEYMAP" =~ ^[a-z0-9_-]+$ ]] || fail "invalid keymap: $SYS_KEYMAP"
[ -d /bulba/rootfs ] || fail "live rootfs is not mounted at /bulba/rootfs"

LIVE_PASSWD=/bulba/rootfs/etc/passwd
LIVE_GROUP=/bulba/rootfs/etc/group
if [ -f "$LIVE_PASSWD" ] && grep -q "^${USERNAME}:" "$LIVE_PASSWD"; then
	fail "username already exists: $USERNAME"
fi
if [ -f "$LIVE_GROUP" ] && grep -q "^${USERNAME}:" "$LIVE_GROUP"; then
	fail "username conflicts with an existing group: $USERNAME"
fi
ZONEINFO_ROOT=$(readlink -f /bulba/rootfs/usr/share/zoneinfo)
ZONEINFO=$(readlink -m "$ZONEINFO_ROOT/$SYS_TZ")
case "$ZONEINFO" in
	"$ZONEINFO_ROOT"/*) ;;
	*) fail "invalid timezone: $SYS_TZ" ;;
esac
[ -f "$ZONEINFO" ] || fail "unknown timezone: $SYS_TZ"

LIVE_MEDIUM=$(cat /bulba/medium 2>/dev/null || true)
[ -n "$LIVE_MEDIUM" ] || fail "cannot identify the live boot device"
[ -b "$LIVE_MEDIUM" ] || fail "invalid live boot device: $LIVE_MEDIUM"
DISK_REAL=$(readlink -f "$DISK")
MEDIUM_REAL=$(readlink -f "$LIVE_MEDIUM")
MEDIUM_SYS="/sys/class/block/${MEDIUM_REAL#/dev/}"
DISK_SYS="/sys/class/block/${DISK_REAL#/dev/}"
MEDIUM_SYS=$(readlink -f "$MEDIUM_SYS" || true)
DISK_SYS=$(readlink -f "$DISK_SYS" || true)
[ -n "$MEDIUM_SYS" ] && [ -n "$DISK_SYS" ] || fail "cannot prove the target disk is distinct from the live medium"
case "$MEDIUM_SYS/" in
	"$DISK_SYS"/*) fail "refusing to install onto the live medium $DISK" ;;
esac
if lsblk -nlo MOUNTPOINT "$DISK" 2>/dev/null | grep -q '[^[:space:]]'; then
	fail "$DISK has mounted partitions"
fi
# Data-loss guard: show what is on the disk and require a second explicit
# confirmation (--confirm-erase) on top of --yes when anything exists there.
# The GUI passes only --yes today; its follow-up passes the flag after its
# own confirmation dialog (docs/DISK-ENCRYPTION.md).
if lsblk -nlo NAME "$DISK" 2>/dev/null | tail -n +2 | grep -q . ||
	lsblk -nlo FSTYPE "$DISK" 2>/dev/null | grep -q '[^[:space:]]'; then
	echo "[bulba-install] existing content on $DISK:" >&2
	lsblk -f "$DISK" >&2 || true
	[ "$CONFIRM_ERASE" -eq 1 ] || fail "refusing to erase existing data on $DISK without --confirm-erase (inventory above)"
fi

for cmd in wipefs sfdisk partx udevadm mkfs.fat mkswap mkfs.btrfs btrfs mount umount unsquashfs cp awk nproc sync chroot env install id systemd-machine-id-setup blkid readlink grep sleep mkdir rmdir efibootmgr od sha256sum tail head wc mktemp; do
	command -v "$cmd" >/dev/null 2>&1 || fail "required installer tool is missing: $cmd"
done
if [ "$ENCRYPT" -eq 1 ]; then
	for cmd in cryptsetup tr; do
		command -v "$cmd" >/dev/null 2>&1 || fail "required installer tool is missing: $cmd"
	done
fi
[ -s /bulba/bootmnt/bulba/rootfs.squashfs ] || fail "live rootfs image is missing"
case "$BOOTLOADER" in
	systemd-boot)
		[ -s /bulba/rootfs/usr/lib/systemd/boot/efi/systemd-bootx64.efi ] || fail "systemd-boot is missing from the live image"
		# Boot counting (B12) is only sound if a successful boot is marked
		# good: without the generator/service below every boot would just
		# burn a try and the entry would turn bad after 3 good boots.
		[ -x /bulba/rootfs/usr/lib/systemd/system-generators/systemd-bless-boot-generator ] || fail "systemd-bless-boot generator is missing from the live image (boot counting cannot mark boots good)"
		[ -s /bulba/rootfs/usr/lib/systemd/system/systemd-bless-boot.service ] || fail "systemd-bless-boot.service is missing from the live image (boot counting cannot mark boots good)"
		;;
	refind)
		[ -s /bulba/rootfs/usr/lib/refind/refind_x64.efi ] || fail "rEFInd is missing from the live image"
		;;
	bulba-boot)
		# Resolved and signature-checked in the pre-partitioning prereq
		# block below (the uki_signed helper is defined there); fail
		# closed before wipefs like the UKIs, not here.
		;;
esac
# Fail closed before any partitioning (wipefs is below): the signed
# installed-system UKI must be present on the live medium. Source is
# the live ESP/medium path staged by scripts/mkiso.sh and
# scripts/mkiso-uefi.sh, with a fallback to the copy build-uki.sh
# ships inside the live rootfs squashfs.
INSTALLED_UKI=/bulba/bootmnt/EFI/Linux/bulbaos-installed.efi
[ -s "$INSTALLED_UKI" ] || INSTALLED_UKI=/bulba/rootfs/usr/share/bulba/bulbaos-installed.efi
[ -s "$INSTALLED_UKI" ] || fail "signed installed UKI is missing on the live medium (expected /bulba/bootmnt/EFI/Linux/bulbaos-installed.efi); refusing to partition $DISK"
# Unsigned check: a signed PE has a non-empty security directory
# (data directory 4). The live image has no sbverify, so parse the PE
# header with od; when sbverify is available, also verify against db.
uki_signed() {
	pe_off=$(od -An -tu1 -j 60 -N 4 "$1" | awk '{print $1 + $2*256 + $3*65536 + $4*16777216}')
	[ -n "$pe_off" ] || return 1
	magic=$(od -An -tu1 -j $((pe_off + 24)) -N 2 "$1" | awk '{print $1 + $2*256}')
	case "$magic" in
		523) dd_off=$((pe_off + 24 + 112)) ;;
		267) dd_off=$((pe_off + 24 + 96)) ;;
		*) return 1 ;;
	 esac
	sig_size=$(od -An -tu1 -j $((dd_off + 36)) -N 4 "$1" | awk '{print $1 + $2*256 + $3*65536 + $4*16777216}')
	[ -n "$sig_size" ] && [ "$sig_size" != 0 ]
}
# B03: extract/hash the .initrd section content of a UKI (PE) file. The
# live image has no objcopy/ukify/python3, so parse the PE section table
# with od (same technique as uki_signed above) and stream the section
# with tail/head; uki_extract_initrd size-checks the destination exactly
# and uki_initrd_sha256 hashes a temp extraction. Content length is
# VirtualSize (section header bytes 8-11), not SizeOfRawData (bytes
# 16-19), which is padding-aligned and would include trailing zeros
# that are not part of the embedded initrd.
uki_extract_initrd() {
	_file=$1
	_dest=$2
	_pe_off=$(od -An -tu1 -j 60 -N 4 "$_file" | awk '{print $1 + $2*256 + $3*65536 + $4*16777216}')
	[ -n "$_pe_off" ] || return 1
	_nsec=$(od -An -tu1 -j $((_pe_off + 6)) -N 2 "$_file" | awk '{print $1 + $2*256}')
	_optsz=$(od -An -tu1 -j $((_pe_off + 20)) -N 2 "$_file" | awk '{print $1 + $2*256}')
	[ -n "$_nsec" ] && [ -n "$_optsz" ] || return 1
	_sec_off=$((_pe_off + 24 + _optsz))
	_i=0
	while [ "$_i" -lt "$_nsec" ]; do
		_hdr=$((_sec_off + _i * 40))
		_name=$(od -An -tu1 -j "$_hdr" -N 8 "$_file" | awk '{for (k = 1; k <= NF; k++) if ($k != 0) printf "%c", $k}')
		if [ "$_name" = .initrd ]; then
			_size=$(od -An -tu1 -j $((_hdr + 8)) -N 4 "$_file" | awk '{print $1 + $2*256 + $3*65536 + $4*16777216}')
			_ptr=$(od -An -tu1 -j $((_hdr + 20)) -N 4 "$_file" | awk '{print $1 + $2*256 + $3*65536 + $4*16777216}')
			[ -n "$_size" ] && [ -n "$_ptr" ] && [ "$_size" != 0 ] || return 1
			tail -c +$((_ptr + 1)) "$_file" 2>/dev/null | head -c "$_size" > "$_dest" || true
			[ "$(wc -c < "$_dest" | awk '{print $1}')" = "$_size" ] || return 1
			return 0
		fi
		_i=$((_i + 1))
	done
	return 1
}
uki_initrd_sha256() {
	_tmp=$(mktemp) || return 1
	uki_extract_initrd "$1" "$_tmp" || { rm -f "$_tmp"; return 1; }
	_hash=$(sha256sum "$_tmp" | awk '{print $1}')
	rm -f "$_tmp"
	[ -n "$_hash" ] || return 1
	printf '%s\n' "$_hash"
}
uki_signed "$INSTALLED_UKI" || fail "installed UKI is unsigned: $INSTALLED_UKI; refusing to partition $DISK"
if command -v sbverify >/dev/null 2>&1 && [ -s /bulba/rootfs/usr/share/bulba/secureboot/db.crt ]; then
	sbverify --cert /bulba/rootfs/usr/share/bulba/secureboot/db.crt "$INSTALLED_UKI" >/dev/null 2>&1 || fail "installed UKI signature verification failed: $INSTALLED_UKI"
fi
# Same fail-closed prereq for the signed recovery UKI (B06/B07), staged
# by mkiso like the installed UKI with the squashfs fallback. Recovery
# must never be the only way back in if it is missing or unsigned, so
# refuse before partitioning rather than installing a broken entry.
RECOVERY_UKI=/bulba/bootmnt/EFI/Linux/bulbaos-recovery.efi
[ -s "$RECOVERY_UKI" ] || RECOVERY_UKI=/bulba/rootfs/usr/share/bulba/bulbaos-recovery.efi
[ -s "$RECOVERY_UKI" ] || fail "signed recovery UKI is missing on the live medium (expected /bulba/bootmnt/EFI/Linux/bulbaos-recovery.efi); refusing to partition $DISK"
uki_signed "$RECOVERY_UKI" || fail "recovery UKI is unsigned: $RECOVERY_UKI; refusing to partition $DISK"
if command -v sbverify >/dev/null 2>&1 && [ -s /bulba/rootfs/usr/share/bulba/secureboot/db.crt ]; then
	sbverify --cert /bulba/rootfs/usr/share/bulba/secureboot/db.crt "$RECOVERY_UKI" >/dev/null 2>&1 || fail "recovery UKI signature verification failed: $RECOVERY_UKI"
fi
# Slot B UKI (A/B updates, docs/AB-UPDATES.md): same kernel/initramfs but
# rootflags=subvol=@root-next, so the candidate slot boots without rebuilding
# or signing a UKI on the target. Only systemd-boot uses it (bulb os update
# writes the counted B entry); other loaders would just show a dead entry, so
# it is required and installed only in the systemd-boot branch.
INSTALLED_UKI_B=/bulba/bootmnt/EFI/Linux/bulbaos-installed-b.efi
[ -s "$INSTALLED_UKI_B" ] || INSTALLED_UKI_B=/bulba/rootfs/usr/share/bulba/bulbaos-installed-b.efi
if [ "$BOOTLOADER" = systemd-boot ]; then
	[ -s "$INSTALLED_UKI_B" ] || fail "signed slot B UKI is missing on the live medium (expected /bulba/bootmnt/EFI/Linux/bulbaos-installed-b.efi or /bulba/rootfs/usr/share/bulba/bulbaos-installed-b.efi); refusing to partition $DISK"
	uki_signed "$INSTALLED_UKI_B" || fail "slot B UKI is unsigned: $INSTALLED_UKI_B; refusing to partition $DISK"
	if command -v sbverify >/dev/null 2>&1 && [ -s /bulba/rootfs/usr/share/bulba/secureboot/db.crt ]; then
		sbverify --cert /bulba/rootfs/usr/share/bulba/secureboot/db.crt "$INSTALLED_UKI_B" >/dev/null 2>&1 || fail "slot B UKI signature verification failed: $INSTALLED_UKI_B"
	fi
fi
# Same fail-closed prereq for the recovery password gate payload
# (overlay/etc/bulba/recovery/, shipped in the live rootfs): without
# it the recovery entry would boot to rescue.target whose sulogin
# dead-ends on the locked root account. Refuse before partitioning
# rather than installing a recovery entry with no usable shell.
RECOVERY_GATE=/bulba/rootfs/etc/bulba/recovery/bulba-recovery-gate.sh
RECOVERY_GATE_DROPIN=/bulba/rootfs/etc/bulba/recovery/10-bulba-gate.conf
[ -x "$RECOVERY_GATE" ] || fail "recovery password gate script is missing or not executable on the live medium (expected $RECOVERY_GATE); refusing to partition $DISK"
[ -s "$RECOVERY_GATE_DROPIN" ] || fail "recovery password gate drop-in is missing on the live medium (expected $RECOVERY_GATE_DROPIN); refusing to partition $DISK"
# Same fail-closed prereq for the bulba-boot manager (B10), still before
# wipefs: present and signed on the live medium, or this branch refuses
# to partition. Sources in order: the ISO tree staged next to the UKIs
# (/bulba/bootmnt/EFI/Linux/bulba-boot.efi) and the squashfs fallback
# (/bulba/rootfs/usr/share/bulba/bulba-boot.efi, the recovery-UKI
# pattern). The UEFI ISO also ships the same signed binary as its ESP
# fallback loader, but that FAT image is not readable from the live
# system (no mtools in the live image), so it is not a source here.
BULBA_BOOT_EFI=""
if [ "$BOOTLOADER" = bulba-boot ]; then
	BULBA_BOOT_EFI=/bulba/bootmnt/EFI/Linux/bulba-boot.efi
	[ -s "$BULBA_BOOT_EFI" ] || BULBA_BOOT_EFI=/bulba/rootfs/usr/share/bulba/bulba-boot.efi
	[ -s "$BULBA_BOOT_EFI" ] || fail "bulba-boot.efi is missing on the live medium (expected /bulba/bootmnt/EFI/Linux/bulba-boot.efi or /bulba/rootfs/usr/share/bulba/bulba-boot.efi); refusing to partition $DISK"
	uki_signed "$BULBA_BOOT_EFI" || fail "bulba-boot.efi is unsigned: $BULBA_BOOT_EFI; refusing to partition $DISK"
	if command -v sbverify >/dev/null 2>&1 && [ -s /bulba/rootfs/usr/share/bulba/secureboot/db.crt ]; then
		sbverify --cert /bulba/rootfs/usr/share/bulba/secureboot/db.crt "$BULBA_BOOT_EFI" >/dev/null 2>&1 || fail "bulba-boot.efi signature verification failed: $BULBA_BOOT_EFI"
	fi
fi

MOUNTED_ROOT=0
MOUNTED_ESP=0
cleanup() {
	rc=$?
	trap - EXIT
	if [ "$MOUNTED_ESP" -eq 1 ]; then umount -R "$TARGET/boot/efi" 2>/dev/null || true; fi
	if [ "$MOUNTED_ROOT" -eq 1 ]; then umount -R "$TARGET" 2>/dev/null || true; fi
	rm -f /run/bulba-luks.key /run/bulba-recovery.key 2>/dev/null || true
	if [ "$ENCRYPT" -eq 1 ] && [ -e /dev/mapper/cryptroot ]; then cryptsetup close cryptroot 2>/dev/null || true; fi
	exit "$rc"
}
trap cleanup EXIT

log "partitioning $DISK"
MEM_KB=$(awk '/^MemTotal:/{print $2}' /proc/meminfo)
SWAP_MB=$((MEM_KB / 1024 + 512))
[ "$SWAP_MB" -lt 2048 ] && SWAP_MB=2048
[ "$SWAP_MB" -gt 32768 ] && SWAP_MB=32768
# LUKS2 sector size follows the disk's logical block size: 4096 avoids a
# double split on 4Kn NVMe, 512 is the safe default otherwise.
LUKS_SECTOR_SIZE=512
[ "$(cat "/sys/class/block/${DISK_REAL#/dev}/queue/logical_block_size" 2>/dev/null)" = 4096 ] && LUKS_SECTOR_SIZE=4096
if [ "$DRY_RUN" -eq 1 ]; then
	log "dry run: nothing is written to $DISK"
	log "  disk: $DISK ($(lsblk -dn -o SIZE "$DISK" 2>/dev/null))"
	log "  bootloader: $BOOTLOADER"
	if [ "$ENCRYPT" -eq 1 ]; then
		tpm="no TPM present"
		if [ -e /dev/tpmrm0 ] || [ -e /dev/tpm0 ]; then tpm="TPM present"; fi
		[ "$TPM2" -eq 1 ] || tpm="TPM2 disabled (--no-tpm2)"
		log "  encryption: LUKS2 aes-xts-plain64 512-bit key, argon2id, sector $LUKS_SECTOR_SIZE, mapper cryptroot, $tpm"
		log "  partitions: 512M ESP + rest root (btrfs BULBAOS-A on /dev/mapper/cryptroot)"
		log "  swap: none (zram only)"
		log "  boot entries: systemd-boot kernel+initrd (Plymouth unlock) + recovery entry"
	else
		log "  encryption: none"
		log "  partitions: 512M ESP + ${SWAP_MB}M swap + rest root (btrfs BULBAOS-A)"
		log "  boot entries: signed prebuilt UKIs"
	fi
	log "  user: $USERNAME@$HOSTNAME (OOBE mode $OOBE_MODE)"
	if [ "$ENCRYPT" -eq 1 ]; then
		if [ "$ENCRYPT_PASSWORD_STDIN" -eq 1 ]; then
			log "  passphrase: would be read from stdin"
		else
			log "  passphrase: would be asked twice on the terminal"
		fi
	fi
	exit 0
fi
wipefs -a "$DISK" >/dev/null
if [ "$ENCRYPT" -eq 1 ]; then
	# No swap partition: encrypted installs use zram only (no hibernate).
	sfdisk --wipe always --wipe-partitions always "$DISK" >/dev/null <<EOF
label: gpt
,512M,U
,,L
EOF
else
	sfdisk --wipe always --wipe-partitions always "$DISK" >/dev/null <<EOF
label: gpt
,512M,U
,${SWAP_MB}M,S
,,L
EOF
fi
partx -u "$DISK" 2>/dev/null || true
udevadm settle 2>/dev/null || true
sleep 1

case "$DISK" in
*[0-9]) SEP=p ;;
*) SEP= ;;
esac
ESP_PART="${DISK}${SEP}1"
if [ "$ENCRYPT" -eq 1 ]; then
	SWAP_PART=""
	ROOT_PART="${DISK}${SEP}2"
else
	SWAP_PART="${DISK}${SEP}2"
	ROOT_PART="${DISK}${SEP}3"
fi
[ -b "$ESP_PART" ] && [ -b "$ROOT_PART" ] || fail "partitions did not appear"
[ -z "$SWAP_PART" ] || [ -b "$SWAP_PART" ] || fail "swap partition did not appear"

mkfs.fat -F32 -n BULBAOS-ESP "$ESP_PART" >/dev/null
if [ "$ENCRYPT" -eq 1 ]; then
	# The live initramfs does not carry dm-crypt (only the installed one
	# does), but the live rootfs has the full module tree: load it before
	# touching the LUKS device.
	if command -v modprobe >/dev/null 2>&1; then
		modprobe dm_mod 2>/dev/null || true
		modprobe dm_crypt 2>/dev/null || true
	fi
	[ -e /dev/mapper/control ] || fail "dm-crypt is unavailable in the live environment; cannot create a LUKS mapper"
	log "creating LUKS2 container and encrypted btrfs root"
	LUKS_KEYFILE=/run/bulba-luks.key
	(umask 077; printf '%s' "$ENC_PASS" > "$LUKS_KEYFILE")
	cryptsetup luksFormat --batch-mode --type luks2 --cipher aes-xts-plain64 --key-size 512 \
		--pbkdf argon2id --sector-size "$LUKS_SECTOR_SIZE" --label BULBAOS-LUKS \
		--key-file "$LUKS_KEYFILE" "$ROOT_PART" || fail "luksFormat failed on $ROOT_PART"
	LUKS_UUID=$(blkid -s UUID -o value "$ROOT_PART")
	[ -n "$LUKS_UUID" ] || fail "cannot read the LUKS UUID of $ROOT_PART"
	RECOVERY_KEY=$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
	[ -n "$RECOVERY_KEY" ] || fail "cannot generate a recovery key"
	(umask 077; printf '%s\n' "$RECOVERY_KEY" > /run/bulba-recovery.key)
	cryptsetup luksAddKey --key-file "$LUKS_KEYFILE" "$ROOT_PART" /run/bulba-recovery.key || fail "cannot add the recovery keyslot"
	rm -f /run/bulba-recovery.key
	announce_recovery_key
	# TPM2 auto-unlock (optional, non-fatal). PCR 7 only: without a UKI,
	# PCR 11 has no stable meaning for this boot path.
	if [ "$TPM2" -eq 1 ]; then
		if [ -e /dev/tpmrm0 ] || [ -e /dev/tpm0 ]; then
			if command -v systemd-cryptenroll >/dev/null 2>&1; then
				log "enrolling TPM2 unlock (PCR 7)"
				if systemd-cryptenroll --unlock-key-file="$LUKS_KEYFILE" --tpm2-device=auto --tpm2-pcrs=7 "$ROOT_PART"; then
					TPM2_ENROLLED=1
				else
					log "warning: TPM2 enrollment failed; the passphrase and the recovery key still unlock"
				fi
			else
				log "warning: systemd-cryptenroll is missing; skipping TPM2 enrollment"
			fi
		else
			log "no TPM detected; TPM2 auto-unlock is not enrolled"
		fi
	else
		log "TPM2 enrollment disabled (--no-tpm2)"
	fi
	cryptsetup open --key-file "$LUKS_KEYFILE" "$ROOT_PART" cryptroot || fail "cannot open the LUKS container"
	rm -f "$LUKS_KEYFILE"
	mkfs.btrfs -f -L BULBAOS-A /dev/mapper/cryptroot >/dev/null
else
	log "creating filesystems (btrfs root + swap)"
	mkswap -L BULBAOS-SWAP "$SWAP_PART" >/dev/null
	# Label must match the installed UKI cmdline (root=LABEL=BULBAOS-A in
	# scripts/build-uki.sh); fstab uses PARTUUID, so nothing else keys on it.
	mkfs.btrfs -f -L BULBAOS-A "$ROOT_PART" >/dev/null
fi

ROOT_DEV=$ROOT_PART
[ "$ENCRYPT" -eq 1 ] && ROOT_DEV=/dev/mapper/cryptroot
log "creating btrfs subvolumes (@root, @root-next, @home, @var, @snapshots)"
mkdir -p "$TARGET"
mount "$ROOT_DEV" "$TARGET"
btrfs subvolume create "$TARGET/@root" "$TARGET/@root-next" "$TARGET/@home" "$TARGET/@var" "$TARGET/@snapshots" >/dev/null
umount "$TARGET"
BTRFS_OPTS="noatime,compress=zstd:15,ssd,discard=async,space_cache=v2,commit=120"
mount -o "subvol=@root,$BTRFS_OPTS" "$ROOT_DEV" "$TARGET"
MOUNTED_ROOT=1
mkdir -p "$TARGET/home" "$TARGET/var" "$TARGET/.snapshots"
mount -o "subvol=@home,$BTRFS_OPTS" "$ROOT_DEV" "$TARGET/home"
mount -o "subvol=@var,$BTRFS_OPTS" "$ROOT_DEV" "$TARGET/var"
mount -o "subvol=@snapshots,$BTRFS_OPTS" "$ROOT_DEV" "$TARGET/.snapshots"

log "extracting BulbaOS to $TARGET"
if ! { command -v unsquashfs >/dev/null 2>&1 && [ -f /bulba/bootmnt/bulba/rootfs.squashfs ] && unsquashfs -f -d "$TARGET" -p "$(nproc)" /bulba/bootmnt/bulba/rootfs.squashfs >/dev/null; }; then
	log "unsquashfs failed, falling back to a plain copy"
	cp -a /bulba/rootfs/. "$TARGET/"
fi
mkdir -p "$TARGET/boot/efi"
mount "$ESP_PART" "$TARGET/boot/efi"
MOUNTED_ESP=1

ROOT_UUID=$(blkid -s PARTUUID -o value "$ROOT_PART")
ESP_UUID=$(blkid -s PARTUUID -o value "$ESP_PART")
SWAP_UUID=""
[ -z "$SWAP_PART" ] || SWAP_UUID=$(blkid -s PARTUUID -o value "$SWAP_PART")
ZONEINFO_ROOT=$(readlink -f "$TARGET/usr/share/zoneinfo")
ZONEINFO=$(readlink -f "$TARGET/usr/share/zoneinfo/$SYS_TZ")
[[ "$ZONEINFO" == "$ZONEINFO_ROOT/"* && -f "$ZONEINFO" ]] || fail "unknown timezone: $SYS_TZ"
if [ "$ENCRYPT" -eq 1 ]; then
	cat > "$TARGET/etc/crypttab" <<EOF
# <name> <device> <keyfile> <options>
# x-initrd.attach: Booster bundles this entry into the installed initramfs,
# and the main system does not try to unlock the already-open device again.
cryptroot UUID=$LUKS_UUID none luks,x-initrd.attach
EOF
	cat > "$TARGET/etc/fstab" <<EOF
# BulbaOS - encrypted install (LUKS2, mapper cryptroot)
# /home, /var and /.snapshots are subvolumes of the single encrypted root.
/dev/mapper/cryptroot / btrfs rw,subvol=@root,$BTRFS_OPTS 0 0
/dev/mapper/cryptroot /home btrfs rw,subvol=@home,$BTRFS_OPTS 0 0
/dev/mapper/cryptroot /var btrfs rw,subvol=@var,$BTRFS_OPTS 0 0
/dev/mapper/cryptroot /.snapshots btrfs rw,subvol=@snapshots,$BTRFS_OPTS 0 0
PARTUUID=$ESP_UUID /boot/efi vfat umask=0077 0 2
EOF
else
	cat > "$TARGET/etc/fstab" <<EOF
# BulbaOS
# / keeps subvol=@root here (slot A). 'bulb os update' strips that option
# from @root-next/etc/fstab before the candidate boots, so slot B mounts the
# subvolume its rootflags names instead of being pulled back to @root on the
# systemd remount. /home, /var and /.snapshots are shared by both slots.
PARTUUID=$ROOT_UUID / btrfs rw,subvol=@root,$BTRFS_OPTS 0 0
PARTUUID=$ROOT_UUID /home btrfs rw,subvol=@home,$BTRFS_OPTS 0 0
PARTUUID=$ROOT_UUID /var btrfs rw,subvol=@var,$BTRFS_OPTS 0 0
PARTUUID=$ROOT_UUID /.snapshots btrfs rw,subvol=@snapshots,$BTRFS_OPTS 0 0
PARTUUID=$ESP_UUID /boot/efi vfat umask=0077 0 2
PARTUUID=$SWAP_UUID none swap sw 0 0
EOF
fi

for d in dev proc sys run; do mount --bind "/$d" "$TARGET/$d"; done

log "building installed initramfs with Booster"
KERNEL_RELEASE=""
for module_dir in "$TARGET"/usr/lib/modules/*; do
	[ -d "$module_dir" ] && KERNEL_RELEASE=${module_dir##*/} && break
done
[ -n "$KERNEL_RELEASE" ] || fail "target kernel modules not found"
if [ "$ENCRYPT" -eq 1 ]; then
	# Graphical unlock only: Booster starts Plymouth in the initrd when
	# 'splash' is on the cmdline, bundles the Bulba theme and asks for the
	# passphrase there. The installed system keeps plymouth.enable=0, so
	# there is no splash after the unlock (docs/DISK-ENCRYPTION.md).
	GPU_MODULES=""
	for card in /sys/class/drm/card[0-9]*; do
		[ -e "$card" ] || continue
		case "${card##*/}" in *-*) continue ;; esac
		driver=$(readlink -f "$card/device/driver" 2>/dev/null) || continue
		[ "${driver##*/}" = simple-framebuffer ] && continue
		module=$(readlink -f "$card/device/driver/module" 2>/dev/null) || continue
		name=${module##*/}
		case ",$GPU_MODULES," in *",$name,"*) continue ;; esac
		# Include built-in drivers too (/sys/module exists either way):
		# Booster disables Plymouth when a bound GPU driver is not in
		# modules_force_load, and it filters built-ins out of the initrd
		# itself. A loadable module is only listed when it is really there.
		if [ -d "/sys/module/$name" ]; then
			GPU_MODULES="$GPU_MODULES${GPU_MODULES:+,}$name"
		fi
	done
	{
		printf 'enable_plymouth: true\n'
		[ -z "$GPU_MODULES" ] || printf 'modules_force_load: %s\n' "$GPU_MODULES"
		# Try a TPM2 token for a few seconds, then show the prompt as well.
		printf 'token_timeout: 10s\n'
	} >> "$TARGET/etc/booster.yaml"
	log "Booster LUKS/Plymouth config: enable_plymouth=true modules_force_load=${GPU_MODULES:-none}"
fi
INITRAMFS="$TARGET/boot/initramfs-linux.img"
rm -f "$INITRAMFS"
chroot "$TARGET" /usr/bin/booster build -f --compression=zstd --kernel-version="$KERNEL_RELEASE" /boot/initramfs-linux.img || fail "Booster failed to generate $INITRAMFS"
[ -s "$INITRAMFS" ] || fail "Booster generated an empty initramfs: $INITRAMFS"

if [ "$ENCRYPT" -eq 1 ]; then
	# The encrypted entry boots exactly this target-built Booster image
	# (crypttab, TPM2 tokens, Plymouth theme), so the UKI-embedded initrd
	# is not what boots and the B03 byte-identity gate does not apply.
	log "encrypted install: using the Booster initramfs built on the target"
else
# B03 freshness gate: $INITRAMFS must be byte-identical to the .initrd
# section embedded in the signed installed UKI. The Booster build above
# stays as a fail-closed generator check (its `|| fail` is unchanged),
# but its output is not byte-stable against the ISO build (a QEMU gate
# run measured a different regenerated sha256), and the embedded copy
# is what actually boots. So install the embedded section itself:
# extract it over the regenerated file, then verify both hashes and
# fail closed here - before the UKI is copied to the ESP or any loader
# entry is written - on any extraction or hash failure.
log "extracting embedded .initrd from the installed UKI (B03)"
uki_extract_initrd "$INSTALLED_UKI" "$INITRAMFS" || fail "cannot extract the .initrd section from $INSTALLED_UKI (B03); refusing to install an unverifiable initramfs"
log "verifying installed initramfs matches the embedded UKI .initrd (B03)"
INITRD_SHA256=$(sha256sum "$INITRAMFS" | awk '{print $1}') || fail "cannot hash $INITRAMFS (B03)"
UKI_INITRD_SHA256=$(uki_initrd_sha256 "$INSTALLED_UKI") || fail "cannot extract the .initrd section from $INSTALLED_UKI (B03); refusing to install an unverifiable initramfs"
[ -n "$INITRD_SHA256" ] && [ "$INITRD_SHA256" = "$UKI_INITRD_SHA256" ] || fail "B03 freshness gate failed: $INITRAMFS sha256=$INITRD_SHA256 != embedded .initrd sha256=$UKI_INITRD_SHA256 in $INSTALLED_UKI; refusing to install a mismatched initramfs"
log "B03 initramfs freshness verified: sha256=$INITRD_SHA256"
fi

log "installing $BOOTLOADER and the signed UKI"
BOOT="$TARGET/boot/efi"
if [ -d "$TARGET/usr/share/bulba/secureboot" ]; then
	mkdir -p "$BOOT/EFI/bulba/secureboot"
	cp -a "$TARGET/usr/share/bulba/secureboot/." "$BOOT/EFI/bulba/secureboot/" 2>/dev/null || true
fi
# Opt-in firmware enrollment (B08): PK -> KEK -> db via the public .auth
# payloads just copied to the ESP. Non-fatal by design: on refusal or
# firmware rejection the certs stay on the ESP for manual enrollment and
# the install itself is not failed.
if [ "$ENROLL_SECUREBOOT" -eq 1 ]; then
	ENROLL_TOOL="$TARGET/usr/bin/bulba-secureboot-enroll"
	[ -x "$ENROLL_TOOL" ] || ENROLL_TOOL=$(command -v bulba-secureboot-enroll || true)
	if [ -n "$ENROLL_TOOL" ] && [ -x "$ENROLL_TOOL" ]; then
		log "enrolling BulbaOS Secure Boot keys in firmware (PK -> KEK -> db)"
		BULBA_SECUREBOOT_DIR="$BOOT/EFI/bulba/secureboot" "$ENROLL_TOOL" || log "Secure Boot enrollment failed or refused; certs remain on the ESP at /EFI/bulba/secureboot for manual enrollment (bulba-secureboot-enroll --check)"
	else
		log "bulba-secureboot-enroll not found in the live image; skipping firmware Secure Boot enrollment"
	fi
fi
# UKI-first: copy only the prebuilt signed installed UKI. Raw kernel and
# initrd are deliberately not copied to the ESP; the installed
# $TARGET/boot/initramfs-linux.img (the .initrd section extracted from
# the UKI above, B03) stays for in-system use. Loader entries below
# reference the UKI only, with no initrd=/options lines.
# Encrypted installs do the opposite on purpose: the machine-specific
# crypttab/TPM2 data cannot live in a prebuilt UKI, so they boot the signed
# kernel plus the target-built Booster initrd (docs/DISK-ENCRYPTION.md).
if [ "$ENCRYPT" -eq 0 ]; then
	install -Dm644 "$INSTALLED_UKI" "$BOOT/EFI/Linux/bulbaos.efi"
	install -Dm644 "$RECOVERY_UKI" "$BOOT/EFI/Linux/bulbaos-recovery.efi"
fi

case "$BOOTLOADER" in
systemd-boot)
	mkdir -p "$BOOT/loader/entries"
	SB="$TARGET/usr/lib/systemd/boot/efi/systemd-bootx64.efi"
	[ -f "$SB" ] || fail "systemd-boot binary not found in the live image"
	install -Dm644 "$SB" "$BOOT/EFI/systemd/systemd-bootx64.efi"
	install -Dm644 "$SB" "$BOOT/EFI/BOOT/BOOTX64.EFI"
	# Slot B candidate UKI; its counted entry is written by 'bulb os update'
	# only when an update is actually staged, so no dead entry exists here.
	# Encrypted installs have no slot B: the A/B flow writes UKI entries,
	# which cannot unlock a LUKS root (docs/DISK-ENCRYPTION.md).
	if [ "$ENCRYPT" -eq 0 ]; then
		install -Dm644 "$INSTALLED_UKI_B" "$BOOT/EFI/Linux/bulbaos-b.efi"
	fi
	# Boot counting (B12), systemd-boot 258 semantics (in-tree
	# man/systemd-boot.xml "Automatic Boot Assessment" + src/boot/boot.c):
	# a name `+<tries-left>[-<tries-done>]` before .conf is counted, the
	# loader decrements left (and increments done) on each boot attempt,
	# e.g. bulba+3.conf -> bulba+2-1.conf -> bulba+1-2.conf ->
	# bulba+0-3.conf, and tries-left 0 is `bad`. Bad entries sort after
	# good/indeterminate ones. The entry *id* seen by loader.conf glob
	# matching has the counters stripped (boot.c entry id = prefix +
	# suffix), so `bulba*.conf` below matches both entry ids in every
	# counter state; config_find_entry returns the first glob match in
	# sorted order, which is the normal entry while it is good or
	# indeterminate and the recovery entry once the normal entry is bad.
	# (Pinning `default bulba.conf` alone would still match the bad
	# bulba+0-*.conf id and defeat the fallback.) On a successful boot
	# systemd-bless-boot-generator (pulled in from basic.target when
	# LoaderBootCountPath is set; no symlink needed) runs
	# systemd-bless-boot.service, which renames the counted entry to
	# plain bulba.conf = `good`, counting off, until the next install.
	cat > "$BOOT/loader/loader.conf" <<'EOF'
default bulba*.conf
timeout 0
editor no
EOF
	if [ "$ENCRYPT" -eq 1 ]; then
		# Conventional entry: the signed kernel (PE, Secure Boot can verify
		# it) plus the target-built Booster initrd. The initrd is not covered
		# by a signature; the LUKS passphrase/TPM2 is what protects the data.
		# 'splash' starts Booster's Plymouth unlock dialog; plymouth.enable=0
		# keeps the installed system's own splash off (plymouth-quit still
		# stops the initrd daemon after switch-root).
		install -Dm644 "$TARGET/boot/bzImage" "$BOOT/EFI/bulba/bzImage"
		install -Dm644 "$INITRAMFS" "$BOOT/EFI/bulba/initramfs-linux.img"
		CMDLINE_ENC="root=/dev/mapper/cryptroot rootflags=subvol=@root rw quiet loglevel=3 splash plymouth.enable=0 systemd.show_status=0 vt.global_cursor_default=0 fbcon=logo-pos:center fbcon=nodefer nvidia-drm.modeset=1 console=tty0 console=ttyS0,115200 zswap.enabled=0 split_lock_detect=off nowatchdog amd_pstate=active mem_sleep_default=deep"
		{
			printf 'title BulbaOS\n'
			printf 'linux /EFI/bulba/bzImage\n'
			printf 'initrd /EFI/bulba/initramfs-linux.img\n'
			printf 'options %s\n' "$CMDLINE_ENC"
		} > "$BOOT/loader/entries/bulba+3.conf"
		# Recovery is the same kernel/initrd (it must unlock the root too)
		# with rescue.target. Uncounted, like the UKI recovery entry.
		{
			printf 'title BulbaOS recovery\n'
			printf 'linux /EFI/bulba/bzImage\n'
			printf 'initrd /EFI/bulba/initramfs-linux.img\n'
			printf 'options %s systemd.unit=rescue.target\n' "$CMDLINE_ENC"
		} > "$BOOT/loader/entries/bulba-recovery.conf"
	else
	{
		printf 'title BulbaOS\n'
		printf 'linux /EFI/Linux/bulbaos.efi\n'
	} > "$BOOT/loader/entries/bulba+3.conf"
	# Recovery entry (B07): UKI carries rescue.target in its cmdline, so
	# no initrd=/options lines. Deliberately UNCOUNTED (no +N): the
	# bless-boot generator never pulls systemd-bless-boot.service into
	# rescue.target, so a counted recovery entry would burn one try per
	# rescue boot and never reset to good, turning the last-resort entry
	# bad after 3 rescues. Uncounted it stays `good` and is always the
	# eligible fallback when the counted entry above goes bad. rEFInd
	# (below) has no boot counting; its entry names are unchanged.
	{
		printf 'title BulbaOS recovery\n'
		printf 'linux /EFI/Linux/bulbaos-recovery.efi\n'
	} > "$BOOT/loader/entries/bulba-recovery.conf"
	fi
	;;
refind)
	REFIND="$TARGET/usr/lib/refind"
	[ -f "$REFIND/refind_x64.efi" ] || fail "rEFInd binary not found in the live image"
	mkdir -p "$BOOT/EFI/refind"
	cp -a "$REFIND/." "$BOOT/EFI/refind/"
	install -Dm644 "$REFIND/refind_x64.efi" "$BOOT/EFI/BOOT/BOOTX64.EFI"
	{
		printf 'timeout 5\ndefault_selection bulbaos.efi\nmenuentry "BulbaOS" {\n'
		printf '    loader /EFI/Linux/bulbaos.efi\n'
		printf '}\n'
		# Recovery entry (B07): UKI carries rescue.target itself; no options.
		# Explicit default_selection by loader filename: without it rEFInd's
		# scan/default picked bulbaos-recovery.efi first on the installed boot
		# (serial evidence), and the title "BulbaOS" substring-matches the
		# recovery title too. bulbaos.efi occurs only in the normal loader
		# path. A later default_selection line appended by a user/test wins.
		printf 'menuentry "BulbaOS recovery" {\n'
		printf '    loader /EFI/Linux/bulbaos-recovery.efi\n'
		printf '}\n'
	} > "$BOOT/EFI/refind/refind.conf"
	# rEFInd resolves refind.conf next to its own binary; the fallback copy in
	# EFI/BOOT needs one too, otherwise it starts text-only with no menu entry.
	cp "$BOOT/EFI/refind/refind.conf" "$BOOT/EFI/BOOT/refind.conf"
	;;
bulba-boot)
	# bulba-boot enumerates \EFI\Linux\*.efi on this ESP itself and
	# prefers bulbaos.efi over the other non-recovery entries
	# (boot/bulba-boot/src/logic.rs sort_entries), with
	# bulbaos-recovery.efi last, so this branch needs no loader.conf
	# or loader entries: decided, write none - the manager ignores
	# loader/ entirely and dead entries would only mislead. The
	# fallback copy below is what firmware boots when no NVRAM entry
	# is present; the matching entry is created at the end.
	[ -s "$BULBA_BOOT_EFI" ] || fail "bulba-boot.efi source missing at install time: $BULBA_BOOT_EFI"
	install -Dm644 "$BULBA_BOOT_EFI" "$BOOT/EFI/BOOT/BOOTX64.EFI"
	;;
esac

log "configuring the installed system"
printf '%s\n' "$HOSTNAME" > "$TARGET/etc/hostname"
cat > "$TARGET/etc/hosts" <<EOF
127.0.0.1 localhost
::1 localhost
127.0.1.1 $HOSTNAME.localdomain $HOSTNAME
EOF
printf 'LANG=%s\n' "$SYS_LANG" > "$TARGET/etc/locale.conf"
printf 'KEYMAP=%s\n' "$SYS_KEYMAP" > "$TARGET/etc/vconsole.conf"
ln -sf "/usr/share/zoneinfo/$SYS_TZ" "$TARGET/etc/localtime"
printf '%s\n' "$SYS_TZ" > "$TARGET/etc/timezone"
XKB_LAYOUT=$SYS_KEYMAP
XKB_VARIANT=""
case "$SYS_KEYMAP" in
	dvorak) XKB_LAYOUT=us; XKB_VARIANT=dvorak ;;
	colemak) XKB_LAYOUT=us; XKB_VARIANT=colemak ;;
esac
mkdir -p "$TARGET/etc/sway/config.d"
cat > "$TARGET/etc/sway/config.d/10-keyboard.conf" <<EOF
input "type:keyboard" {
    xkb_layout $XKB_LAYOUT
EOF
[ -n "$XKB_VARIANT" ] && printf '    xkb_variant %s\n' "$XKB_VARIANT" >> "$TARGET/etc/sway/config.d/10-keyboard.conf"
printf '}\n' >> "$TARGET/etc/sway/config.d/10-keyboard.conf"
mkdir -p "$TARGET/etc/X11/xorg.conf.d"
cat > "$TARGET/etc/X11/xorg.conf.d/00-keyboard.conf" <<EOF
Section "InputClass"
    Identifier "system-keyboard"
    MatchIsKeyboard "on"
    Option "XkbLayout" "$XKB_LAYOUT"
    Option "XkbVariant" "$XKB_VARIANT"
EndSection
EOF

cat > "$TARGET/tmp/bulba-setup.sh" <<'EOS'
#!/bin/bash
set -e
for g in wheel video render audio input; do
	grep -q "^$g:" /etc/group || groupadd "$g"
done
if id "$BULBA_USER" >/dev/null 2>&1; then
	echo "refusing existing account: $BULBA_USER" >&2
	exit 1
fi
if getent group "$BULBA_USER" >/dev/null 2>&1; then
	echo "account name collides with an existing group: $BULBA_USER" >&2
	exit 1
fi
useradd -m -U -K HOME_MODE=0700 -G wheel,video,render,audio,input -s /bin/bash "$BULBA_USER"
mkdir -p /var/lib/bulba
chown "$BULBA_USER:$BULBA_USER" /var/lib/bulba
chmod 700 /var/lib/bulba
if [ "$BULBA_OOBE" = 1 ]; then
	usermod -L "$BULBA_USER"
	rm -f /etc/bulba/oobe-done /var/lib/bulba/oobe-done /var/lib/bulba/oobe-request.json
	touch /etc/bulba/oobe-pending
else
	printf '%s:%s\n' "$BULBA_USER" "$BULBA_PASSWORD" | chpasswd -c SHA512 -s 100000
	touch /etc/bulba/oobe-done
	rm -f /etc/bulba/oobe-pending
fi
passwd -l root >/dev/null 2>&1 || true
mkdir -p /etc/sudoers.d /etc/systemd/system/bulba-session.service.d
printf '%%wheel ALL=(ALL:ALL) ALL\n' > /etc/sudoers.d/wheel
chmod 440 /etc/sudoers.d/wheel
PRIMARY_GROUP=$(id -gn "$BULBA_USER")
printf '%s ALL=(root) NOPASSWD: /usr/bin/systemctl start bulba-oobe-apply.service, /usr/bin/systemctl restart --no-block bulba-session.service\n' "$BULBA_USER" > /etc/sudoers.d/50-bulba-oobe
chmod 440 /etc/sudoers.d/50-bulba-oobe
printf '[Service]\nUser=%s\nGroup=%s\nEnvironment=HOME=/home/%s\nEnvironment=USER=%s\nEnvironment=LOGNAME=%s\n' "$BULBA_USER" "$PRIMARY_GROUP" "$BULBA_USER" "$BULBA_USER" "$BULBA_USER" > /etc/systemd/system/bulba-session.service.d/10-install-user.conf
if [ -f /etc/sudoers ] && ! grep -q '@includedir /etc/sudoers.d' /etc/sudoers; then
	printf '@includedir /etc/sudoers.d\n' >> /etc/sudoers
fi
rm -f /etc/machine-id /var/lib/dbus/machine-id
systemd-machine-id-setup
systemctl enable NetworkManager systemd-resolved bulba-session.service bulba-ab-fallback.service >/dev/null 2>&1 || true
systemctl set-default graphical.target >/dev/null 2>&1 || true
EOS
chmod 755 "$TARGET/tmp/bulba-setup.sh"
chroot "$TARGET" /usr/bin/env BULBA_USER="$USERNAME" BULBA_PASSWORD="$PASSWORD" BULBA_OOBE="$OOBE_MODE" /bin/bash /tmp/bulba-setup.sh
rm -f "$TARGET/tmp/bulba-setup.sh"

if [ "$ENCRYPT" -eq 1 ]; then
	# The key also lives on the encrypted disk: that covers a forgotten
	# passphrase, not a lost disk. The copy printed above is the real backup.
	install -d -m 700 "$TARGET/root"
	{
		printf 'BulbaOS disk encryption recovery key\n\n'
		printf 'RECOVERY KEY: %s\n\n' "$RECOVERY_KEY"
		printf 'Use it at the boot passphrase prompt if the passphrase is lost or the TPM is reset.\n'
		printf 'Store it OFF this disk: anyone who has it can read your data, and a reinstall wipes this file.\n'
	} > "$TARGET/root/recovery-key.txt"
	chmod 600 "$TARGET/root/recovery-key.txt"
	chown 0:0 "$TARGET/root/recovery-key.txt"
	mkdir -p "$TARGET/etc/bulba"
	cat > "$TARGET/etc/bulba/disk-encryption.conf" <<EOF
# Written by bulba-install --encrypt (docs/DISK-ENCRYPTION.md).
encrypted=1
mapper=cryptroot
luks_uuid=$LUKS_UUID
tpm2_enrolled=$TPM2_ENROLLED
recovery_key_file=/root/recovery-key.txt
EOF
fi

# Recovery password gate payload: rescue.service runs the gate script
# instead of sulogin (root stays locked; the gate verifies against a
# wheel user's shadow hash and only then execs a root shell). The
# gate script itself arrives via the squashfs/overlay copy above;
# install its drop-in where systemd reads rescue overrides.
mkdir -p "$TARGET/etc/systemd/system/rescue.service.d"
install -Dm644 "$RECOVERY_GATE_DROPIN" "$TARGET/etc/systemd/system/rescue.service.d/10-bulba-gate.conf"
chmod 755 "$TARGET/etc/bulba/recovery/bulba-recovery-gate.sh"

# The installed system must not start the live installer.
rm -f "$TARGET/var/lib/dbus/machine-id"
cp -f "$TARGET/etc/machine-id" "$TARGET/var/lib/dbus/machine-id"
rm -f "$TARGET/etc/bulba/live"
rm -f "$TARGET/usr/bin/bulba-installer" "$TARGET/usr/bin/bulba-install" "$TARGET/usr/bin/cage"
rm -f "$TARGET/etc/systemd/system/serial-getty@.service.d/autologin.conf"
rm -f "$TARGET/etc/systemd/system/getty@.service.d/autologin.conf"
rm -f "$TARGET/etc/profile.d/99-bulba-live.sh"
rm -f "$TARGET/etc/systemd/system/multi-user.target.wants/bulba-onboarding.service"
# tty1 getty stays: the session takes DRM master on the VT it provides. A rescue
# console is available on tty2 and on the serial port.
mkdir -p "$TARGET/etc/systemd/system/getty.target.wants"
ln -sf /usr/lib/systemd/system/getty@.service "$TARGET/etc/systemd/system/getty.target.wants/getty@tty2.service"
rm -f "$TARGET/etc/systemd/system/graphical.target.wants/bulba-oobe.service"
rm -f "$TARGET/etc/systemd/system/bulba-oobe.service"
rm -f "$TARGET/etc/systemd/journald.conf.d/99-bulba.conf"
rmdir "$TARGET/etc/systemd/system/serial-getty@.service.d" 2>/dev/null || true

# Hardware profile for the store and the first-boot service.
mkdir -p "$TARGET/etc/bulba"
if [ -x /usr/bin/bulba-hwdetect ]; then
	/usr/bin/bulba-hwdetect > "$TARGET/etc/bulba/hardware.conf" || true
fi
if [ -x /usr/bin/bulba-hw-prune ]; then
	/usr/bin/bulba-hw-prune --root "$TARGET" || true
fi

if [ -x /usr/bin/bulb ]; then
	install -Dm755 /usr/bin/bulb "$TARGET/usr/bin/bulb"
fi
mkdir -p "$TARGET/etc/bulb" "$TARGET/var/lib/bulb" "$TARGET/var/cache/bulb"
[ -f "$TARGET/etc/bulb/repos.conf" ] || : > "$TARGET/etc/bulb/repos.conf"

for d in run sys proc dev; do umount -R "$TARGET/$d" 2>/dev/null || true; done
sync
umount "$TARGET/boot/efi" || fail "failed to unmount the installed ESP"
MOUNTED_ESP=0
umount -R "$TARGET" || fail "failed to unmount the installed root"
MOUNTED_ROOT=0

if [ "$BOOTLOADER" = refind ]; then
	efibootmgr -c -d "$DISK" -p 1 -L "BulbaOS" -l '\EFI\refind\refind_x64.efi'
elif [ "$BOOTLOADER" = bulba-boot ]; then
	# Ordering (B10): the fallback copy at \EFI\BOOT\BOOTX64.EFI was
	# already installed on the ESP in the bootloader branch above and
	# the ESP is unmounted now, so firmware can boot bulba-boot via
	# the fallback path even if this entry fails. The entry is still
	# not optional: fail here, before the INSTALL_DONE success line
	# (deliberately no || true swallow).
	efibootmgr -c -d "$DISK" -p 1 -L "BulbaOS" -l '\EFI\BOOT\BOOTX64.EFI' || fail "failed to create the BulbaOS UEFI NVRAM boot entry for bulba-boot (fallback \\EFI\\BOOT\\BOOTX64.EFI is present on the ESP, but refusing to report success without the NVRAM entry)"
else
	efibootmgr -c -d "$DISK" -p 1 -L "BulbaOS" -l '\EFI\BOOT\BOOTX64.EFI'
fi
efibootmgr -v | grep -q 'BulbaOS' || fail "UEFI boot entry was not created"

if [ "$ENCRYPT" -eq 1 ]; then
	log "disk encryption enabled: mapper cryptroot, TPM2 $([ "$TPM2_ENROLLED" -eq 1 ] && echo enrolled || echo 'not enrolled (passphrase prompt)'), recovery key at /root/recovery-key.txt"
	log "INSTALL_DONE disk=$DISK root=luks-UUID:$LUKS_UUID mapper=/dev/mapper/cryptroot"
else
	log "INSTALL_DONE disk=$DISK root=PARTUUID=$ROOT_UUID"
fi
