#!/bin/bash
# Import the Buildroot-produced base system into the bulb repository and
# adopt the packages into the target's local database.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TARGET="$ROOT/buildroot/output/target"
LIST="$ROOT/buildroot/output/build/packages-file-list.txt"
BUILD="$ROOT/buildroot/output/build"
REPO="$ROOT/repo/x86_64"
KEY="$ROOT/repo/key"
PUB="$ROOT/repo/pub"
BULB="$ROOT/build/bulb"
DEV="$ROOT/build/bulb-dev"

[ -d "$TARGET" ] || { echo "target rootfs missing" >&2; exit 1; }
[ -s "$LIST" ] || { echo "packages-file-list.txt missing" >&2; exit 1; }

mkdir -p "$REPO" "$ROOT/build/import"
if [ ! -f "$KEY" ]; then
	"$DEV" keygen "$KEY" > "$PUB"
fi
PUBKEY=$(cat "$PUB")

version_of() {
	local pkg=$1 d b v
	for d in "$BUILD/$pkg"-*; do
		[ -d "$d" ] || continue
		b=$(basename "$d")
		v=${b#"$pkg"-}
		case "$v" in
		[0-9]*) echo "$v"; return ;;
		esac
	done
	echo 0
}

stage_root="$ROOT/build/import"
rm -rf "$stage_root"
mkdir -p "$stage_root"

# Group the per-file entries ("pkg,./path") by package.
while IFS=, read -r pkg path; do
	[ -n "$pkg" ] || continue
	path=${path#./}
	[ -n "$path" ] || continue
	if [ -e "$TARGET/$path" ] || [ -L "$TARGET/$path" ]; then
		dst="$stage_root/$pkg/$path"
		mkdir -p "$(dirname "$dst")"
		cp -a "$TARGET/$path" "$dst"
	fi
done < "$LIST"

names=()
for dir in "$stage_root"/*; do
	[ -d "$dir" ] || continue
	name=$(basename "$dir")
	ver=$(version_of "$name")
	out="$REPO/$name-$ver.bulb"
	cat > "$stage_root/meta.json" <<EOF
{"name":"$name","version":"$ver","desc":"BulbaOS base package","arch":"x86_64"}
EOF
	"$DEV" pack --stage "$dir" --meta "$stage_root/meta.json" --out "$out" >/dev/null
	names+=("$name")
done

echo "packaged ${#names[@]} packages into $REPO"
"$DEV" repo-add --key "$KEY" "$REPO" "$REPO"/*.bulb >/dev/null

printf 'core file://%s x86_64 %s\n' "$REPO" "$PUBKEY" > "$TARGET/etc/bulb/repos.conf"
"$BULB" --root "$TARGET" sync
"$BULB" --root "$TARGET" adopt "${names[@]}"
rm -rf "$TARGET/var/cache/bulb"/* 2>/dev/null || true
: > "$TARGET/etc/bulb/repos.conf"
echo "base adopted: $(ls "$TARGET/var/lib/bulb" 2>/dev/null | wc -l) db entries"
