#!/bin/sh
# Generate BulbaOS Secure Boot keys and firmware enrollment files.
# Private keys stay in keys/ (gitignored); only *.crt/*.auth go into the image.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
KEYS=${BULBA_KEYS:-$ROOT/keys}
mkdir -p "$KEYS"
cd "$KEYS"

make_key() {
	name=$1
	[ -s "$name.key" ] && [ -s "$name.crt" ] && return 0
	openssl req -new -x509 -newkey rsa:4096 -nodes -sha256 -days 3650 \
		-subj "/CN=BulbaOS $name/" \
		-addext "basicConstraints=critical,CA:TRUE" \
		-addext "keyUsage=critical,digitalSignature,keyCertSign,cRLSign" \
		-keyout "$name.key" -out "$name.crt" >/dev/null 2>&1
}

make_key PK
make_key KEK
make_key db

# The kernel signer expects the private key and certificate in one PEM file.
umask 077
cat db.key db.crt > db.pem.tmp
chmod 600 db.pem.tmp
mv db.pem.tmp db.pem

[ -s PK.esl ] || cert-to-efi-sig-list PK.crt PK.esl
[ -s KEK.esl ] || cert-to-efi-sig-list KEK.crt KEK.esl
[ -s db.esl ] || cert-to-efi-sig-list db.crt db.esl
[ -s PK.auth ] || sign-efi-sig-list -k PK.key -c PK.crt PK PK.esl PK.auth
[ -s KEK.auth ] || sign-efi-sig-list -k PK.key -c PK.crt KEK KEK.esl KEK.auth
[ -s db.auth ] || sign-efi-sig-list -k KEK.key -c KEK.crt db db.esl db.auth

echo "Secure Boot keys: $KEYS"
