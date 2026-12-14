#!/bin/sh
# BulbaOS size budget gate: hard limits on built artifacts plus an advisory
# inventory. Docs and rationale: docs/PERFORMANCE-BUDGETS.md.
# Run by `make check` through the budget-check target.
# Usage: ./test/budgets.sh [--advisory]
#   --advisory   never fail: over-budget rows print WARN, exit status is 0.
set -eu
cd "$(dirname "$0")/.."

MIB=1048576
ADVISORY=0
case "${1:-}" in
	'') ;;
	--advisory) ADVISORY=1 ;;
	*) echo "usage: $0 [--advisory]" >&2; exit 2 ;;
esac

fail=0

# check NAME LIMIT_MIB PATH [required]
# Directories are measured recursively (du -sb), files by exact byte size.
check() {
	name=$1 limit=$2 path=$3 required=${4:-}
	if [ ! -e "$path" ]; then
		if [ "$required" = required ] && [ "$ADVISORY" -eq 0 ]; then
			printf 'FAIL %-22s missing: %s\n' "$name" "$path"
			fail=$((fail + 1))
		else
			printf 'SKIP %-22s missing: %s\n' "$name" "$path"
		fi
		return 0
	fi
	if [ -d "$path" ]; then
		size=$(du -sb "$path" | cut -f1)
	else
		size=$(stat -c %s "$path")
	fi
	if [ "$size" -gt $((limit * MIB)) ]; then
		if [ "$ADVISORY" -eq 1 ]; then
			printf 'WARN %-22s %d B > %d MiB: %s\n' "$name" "$size" "$limit" "$path"
		else
			printf 'FAIL %-22s %d B > %d MiB: %s\n' "$name" "$size" "$limit" "$path"
			fail=$((fail + 1))
		fi
	else
		printf 'PASS %-22s %d B <= %d MiB: %s\n' "$name" "$size" "$limit" "$path"
	fi
}

# Hard budgets: the 2026-12-14 measurement plus 11-39% slack, see the doc.
check iso      2252 build/bulbaos.iso required
if [ -e build/iso/bulba/rootfs.squashfs ]; then
	check squashfs 1945 build/iso/bulba/rootfs.squashfs
else
	check squashfs 1945 buildroot/output/images/rootfs.squashfs
fi
check modules   150 buildroot/output/target/lib/modules
check firmware  950 buildroot/output/target/lib/firmware
check bzImage    21 buildroot/output/images/bzImage
check bulb        6 build/bulb

de_found=0
for bin in de/target/release/bulba-*; do
	[ -f "$bin" ] || continue
	case $bin in *.d|*.rlib) continue ;; esac
	check "de:${bin##*/}" 30 "$bin"
	de_found=1
done
[ "$de_found" -eq 1 ] || printf 'SKIP %-22s missing: de/target/release/bulba-*\n' 'de binaries'

echo
echo 'Advisory inventory (not enforced):'
if [ -d buildroot/output/target ]; then
	echo '  rootfs top entries:'
	du -sb buildroot/output/target/* 2>/dev/null | sort -rn | head -n 8 |
		awk '{printf "    %12d B  %s\n", $1, $2}'
	echo '  largest /usr/lib entries:'
	du -sb buildroot/output/target/usr/lib/* 2>/dev/null | sort -rn | head -n 8 |
		awk '{printf "    %12d B  %s\n", $1, $2}'
else
	echo '  SKIP rootfs inventory: buildroot/output/target missing'
fi
if [ -d buildroot/output/target/usr/bin ]; then
	echo '  installed DE binaries:'
	find buildroot/output/target/usr/bin -maxdepth 1 -type f -name 'bulba-*' \
		-exec stat -c '    %12s B  %n' {} \; | sort -rn | head -n 10
fi
echo '  ISO artifacts:'
for iso in build/*.iso; do
	[ -e "$iso" ] || continue
	stat -c '    %12s B  %n' "$iso"
done
if [ -d buildroot/output-min ]; then
	echo '  minimal edition: buildroot/output-min present (no budget defined yet)'
else
	echo '  SKIP minimal edition image: buildroot/output-min absent (config/bulba_minimal_defconfig exists)'
fi

echo
if [ "$ADVISORY" -eq 1 ]; then
	echo 'budget-check: advisory mode, never fails'
	exit 0
fi
if [ "$fail" -gt 0 ]; then
	echo "budget-check: $fail over budget" >&2
	exit 1
fi
echo 'budget-check: all enforced budgets pass'
