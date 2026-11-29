#!/bin/sh
# Build the two distributable packages: bulb (runtime) and bulb-dev (tools).
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/build/repo/x86_64"
STAGE="$ROOT/build/pkg-stage"
mkdir -p "$OUT" "$STAGE/bulb/usr/bin" "$STAGE/bulb-dev/usr/bin"

cd "$ROOT/rust"
cargo build --release
cd "$ROOT"
install -m755 rust/target/release/bulb "$STAGE/bulb/usr/bin/bulb"
install -m755 rust/target/release/bulb-dev "$STAGE/bulb-dev/usr/bin/bulb-dev"
cp rust/target/release/bulb build/bulb
cp rust/target/release/bulb-dev build/bulb-dev

cat > "$STAGE/bulb.json" <<'EOF'
{"name":"bulb","version":"0.2.0","arch":"x86_64","desc":"BulbaOS package manager (runtime)","provides":["bulb"]}
EOF
cat > "$STAGE/bulb-dev.json" <<'EOF'
{"name":"bulb-dev","version":"0.2.0","arch":"x86_64","desc":"bulb pack/repo/convert tools","deps":["bulb"]}
EOF

./build/bulb-dev pack --stage "$STAGE/bulb" --meta "$STAGE/bulb.json" --out "$OUT/bulb-0.2.0.bulb"
./build/bulb-dev pack --stage "$STAGE/bulb-dev" --meta "$STAGE/bulb-dev.json" --out "$OUT/bulb-dev-0.2.0.bulb"

[ -f build/bulb.key ] || ./build/bulb-dev keygen build/bulb.key > build/bulb.pub
./build/bulb-dev repo-add --key build/bulb.key "$OUT" "$OUT/bulb-0.2.0.bulb" "$OUT/bulb-dev-0.2.0.bulb"
ls -lh "$OUT"/*.bulb
