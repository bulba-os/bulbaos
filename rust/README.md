# bulb repository configuration

`bulb` reads `/etc/bulb/repos.json`, or `<root>/etc/bulb/repos.json` with
`--root`. Legacy `repos.conf` remains supported and is treated as an official
package repository.

## Package and recipe repositories

Both repository kinds use the same config file, Ed25519 keys, fingerprint
check, and trust policy. `kind` defaults to `"package"` when omitted.

```json
[
  {
    "name": "core",
    "url": "https://packages.example.org/core/x86_64",
    "kind": "package",
    "trust": "official",
    "enabled": true,
    "arch": "x86_64",
    "key": "<64-character hex Ed25519 public key>",
    "key_fingerprint": "<64-character hex BLAKE3 of the public key>"
  },
  {
    "name": "community-recipes",
    "url": "https://recipes.example.org",
    "kind": "recipe",
    "trust": "community",
    "enabled": true,
    "arch": "x86_64",
    "key": "<64-character hex Ed25519 public key>",
    "key_fingerprint": "<64-character hex BLAKE3 of the public key>"
  }
]
```

`key` and `key_fingerprint` are optional in the schema. A configured key must
match its fingerprint. Secure package downloads and recipe catalog reads
require a key unless `--insecure` is passed. Package indexes are read from
`index.json` and signatures from `index.json.sig`. Recipe catalogs are read
from `recipes.json` and signatures from `recipes.json.sig`.

## Recipe catalog

`bulb-dev recipe-repo-add` creates and signs this schema:

```json
{
  "version": 1,
  "recipes": [
    {
      "name": "hello",
      "version": "1.0",
      "desc": "Example package",
      "deps": [],
      "file": "hello.toml",
      "size": 123,
      "blake3": "<64-character hexadecimal BLAKE3 of hello.toml>"
    }
  ]
}
```

Catalog signatures cover the exact `recipes.json` bytes. Each recipe file is
also checked against its catalog size and BLAKE3 hash before parsing or
execution. `file` must be a single safe file name.

## Commands

```sh
# Add repositories. Existing package entries keep working without --kind.
bulb repo add core https://packages.example.org/core/x86_64 \
  --kind package --trust official --key "$PUBKEY"
bulb repo add community-recipes https://recipes.example.org \
  --kind recipe --trust community --key "$PUBKEY"

# Publish a signed recipe catalog.
bulb-dev recipe-repo-add --key "$SECRET_KEY" repo-dir hello.toml other.toml

# Inspect remote recipes.
bulb recipe search hello
bulb recipe info hello

# Build the highest-trust, newest exact-name recipe.
bulb build hello --out build
bulb --allow-community build community-hello --out build

# A local recipe keeps the existing command and requires local consent.
bulb --allow-local build recipe.toml --out build
```

Official and verified repositories need no extra consent. Community packages
and recipes require `--allow-community` or a yes response on a terminal.
Local repositories, local packages, and local recipe builds require
`--allow-local`. Unknown trust fails closed.

Remote recipes may use pinned HTTP(S) sources. Local `path` sources are
rejected for remote recipes. Recipe commands run under bubblewrap with no
network namespace access to the host, no read-only bind of the host root,
and no inherited secret environment variables.

## Verification

```sh
cd rust
cargo test --release
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cd ..
./test/e2e.sh
```
