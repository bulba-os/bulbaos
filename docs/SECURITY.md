# BulbaOS package supply-chain security

Status: incident review and proposed design, 2026-11-29.

Scope: Arch Linux and AUR incidents from 2024 through 2026, related npm/PyPI incidents, and the BulbaOS `bulb` package manager. This document does not claim that proposed controls exist. The "Current BulbaOS audit" section records only behavior verified in this repository.

## TL;DR

- Arch confirmed a high-volume AUR malicious-adoption incident on 2026-06-12. IFIN counted 408 or more affected packages on June 12, while LWN reported more than 1,500 by June 19. These are dated snapshots, not one fixed "400-1500" count. Official Arch repositories were not affected. [S1] [S3] [S4]
- The June campaign moved malware outside the packaged application. Modified AUR install metadata invoked npm or Bun, whose install hooks executed a Linux infostealer with root-only eBPF/rootkit capability. [S5] [S6]
- A second AUR wave beginning 2026-07-29 placed a dropper in `build()`. Arch disabled adoption on July 30 and all AUR pushes by August 3. The payload was a stealer, RAT, and SSH worm. [S15] [S16] [S17]
- On 2026-10-13, typosquatted `yay`/`paru` packages used a top-level `.install` scriptlet to fetch and execute an unpinned remote shell script as root during pacman install or upgrade. [S18] [S19]
- The xz-utils backdoor shows why source hashes and reproducibility are not enough. A malicious upstream release can be hashed, signed by a compromised publisher, and rebuilt identically. [S12] [S13] [S24]
- BulbaOS already has useful foundations: TOML recipes, BLAKE3 source pins, default bubblewrap isolation, `DESTDIR`, deterministic packages, manifests, an SBOM sidecar, and optional ed25519 repository-index signatures. The audit below identifies where those foundations are not yet fail-closed security boundaries.
- Highest priority: reject install scripts in the format, prohibit root builds, remove sandbox bypasses for trusted recipes, hide host secrets from builds, re-check source hashes on every cache read, and require signed recipes with an explicit publisher identity.

Confidence: high for the sourced incident facts and repository audit. The proposed controls have not been implemented or benchmarked here.

## Verified (sourced)

### Incident list

| Date | Incident | Vector and execution privileges | Verified impact | Source and evidence |
|---|---|---|---|---|
| 2024-02-24 to 2024-03-29 | xz-utils 5.6.0/5.6.1 backdoor, CVE-2024-3094 | A long-term contributor gained upstream trust. Release tarballs contained an extra build macro that extracted a prebuilt object during configuration. The build-time script ran as the build user. The resulting `liblzma` code interfered with OpenSSH authentication in a pre-authentication context on affected systemd-based builds. | Fedora development builds and Debian unstable were affected. Red Hat said no RHEL versions were affected. No exploitation was confirmed in Freund's initial disclosure. CISA recommended downgrading to an uncompromised release and hunting for malicious activity. | Primary disclosure and vendor/CISA records. [S12] [S13] [S14] |
| 2024-10-10 and 2024-10-16, reported 2024-11-22 | MUT-8694 npm/PyPI typosquat campaign | PyPI `setup.py` command classes and npm post-install hooks downloaded and ran Windows PE infostealers through PowerShell. Execution used the installing developer's privileges. | Datadog identified 42 malicious PyPI packages and 18 malicious npm packages. Payloads were Blank Grabber and Skuld Stealer. | Direct package and malware analysis by Datadog Security Labs. [S10] |
| 2025-07-16, advisory 2025-07-18 | Three malicious AUR browser-package variants | `librewolf-fix-bin`, `firefox-patch-bin`, and `zen-browser-patched-bin` installed a script from a GitHub repository identified as a RAT. The advisory does not establish whether execution occurred in a user build phase or a root install hook. | Arch deleted the packages and warned installers to treat their systems as potentially compromised. Exact victim count and privilege level are not verified. | Official Arch AUR security advisory. [S7] |
| 2025-09-08 takeover, CISA alert 2025-09-23 | npm Shai-Hulud worm | A phishing account takeover enabled malicious package publication. Install-time malware harvested GitHub, cloud, and registry credentials, then used them to publish more malicious packages. Execution used developer/CI privileges. | CISA reported more than 500 compromised npm packages. The `color-convert` advisory documented account takeover and malware in version 3.1.1. | Government alert plus upstream maintainer advisory. [S8] [S9] |
| March 2026, report 2026-04-02 | LiteLLM and Telnyx PyPI releases | An exposed API token traced to an exploited Trivy dependency was used to publish credential-harvesting malware. It ran on install and exfiltrated credentials and files with the installing user's privileges. | Malicious LiteLLM versions were downloaded more than 119,000 times during the attack window. Upload-to-quarantine exposure was 2 hours 32 minutes for LiteLLM and 3 hours 42 minutes for Telnyx. | Official PyPI incident report. [S11] |
| 2026-05-27 to 2026-06-19 | Atomic Arch AUR campaign | Attackers adopted orphaned packages or spoofed maintainer identity, then changed PKGBUILD/install files to invoke npm or Bun. Pacman install hooks run as root, so the install-time chain ran as root; PKGBUILD build functions themselves run as the invoking user. | IFIN reported 408 or more packages on June 12. LWN reported more than 1,500 affected packages on June 19. The payload was an infostealer with optional root-only eBPF/rootkit capability. Official repositories were unaffected. Victim count is unknown. | Arch news and mailing list, LWN, IFIN, and Sonatype technical analysis. [S1] [S2] [S3] [S4] [S5] [S6] |
| 2026-07-29 to 2026-08-03 | AUR adoption wave with Tor-delivered RAT | The first confirmed package, `openconnect-sso`, carried a dropper in `build()`. That code ran as the build user. The loader established persistence where permissions allowed and fetched a second stage over Tor. No verified local root-escalation primitive is established by the cited reporting. | Arch disabled package adoption on July 30 and all pushes by August 3. The second stage stole credentials and provided remote command execution and SSH-worm behavior. The reported "200+ packages" figure was not independently confirmed and is excluded from the verified count. | IFIN technical report, Arch DevOps notice, and BleepingComputer reporting. [S15] [S16] [S17] |
| 2026-10-13, reported 2026-10-15 | Fake `yay`/`paru` AUR packages | Packages such as `yyay` reused legitimate upstream source but added a malicious top-level `.install` scriptlet. It piped an unpinned remote script into a shell at pacman install/upgrade time, outside the declared hook functions, with root privileges. | The AUR team banned the uploader and removed packages. Reporting advised affected users to assume compromise. The exact number of malicious uploads and victims is not verified. | Arch maintainer message reproduced by Mail Archive, plus BleepingComputer. [S18] [S19] |

The June 2026 counts are not contradictory. IFIN's 408+ figure was current on June 12, while LWN's more-than-1,500 figure was current on June 19. [S3] [S4]

### Root causes that apply to AUR

| Root cause | Verified mechanism | Consequence for BulbaOS |
|---|---|---|
| Arbitrary shell in `PKGBUILD` | Arch defines `makepkg` as automation around a custom build script. Its error list explicitly includes failure of a user-supplied PKGBUILD function. [S22] | TOML can make recipes easier to review, but `build`, `check`, and `install` entries still execute through `sh -c` in BulbaOS. Recipe syntax alone is not a sandbox. |
| Network access during build or install | The June and October AUR campaigns fetched npm/Bun payloads or a remote shell script during installation. The July loader used Tor for its second stage. [S5] [S15] [S18] | Source fetching and build execution must be separate phases. A build that can open a network connection can replace pinned inputs or fetch a payload after review. |
| Access to `$HOME`, credentials, and host services | The June payload targeted browser data, GitHub credentials, SSH material, Vault tokens, and chat-application stores. The July payload also targeted SSH keys and used reachable SSH hosts. [S5] [S17] | Read-only host access is still secret access. A build must not see the invoking user's home, agent sockets, cloud configuration, registry tokens, or environment. |
| Root install scripts | Arch package-specific `.install` functions run at install, remove, or upgrade. The October `yyay` script ran arbitrary downloaded code as root outside those functions. [S20] [S18] | A package format that accepts install hooks recreates the AUR failure mode even when the build is isolated. |
| Weak reproducibility guarantees | Reproducible Builds defines reproducibility as bit-for-bit recreation from the same sources, environment, and instructions. Arch's `SOURCE_DATE_EPOCH` support helps but does not prove that two independent builds match. [S24] [S22] | Deterministic archive creation is useful, but BulbaOS needs independent rebuilds and provenance before calling a package reproducible. |
| Account takeover and adoption | LWN reported that AUR had no formal review for new packages or updates and that orphaned packages could be adopted without vetting during the June incident. Current Arch documentation describes an adoption request and cooldown, but identity continuity remained valuable to attackers. [S3] [S26] | Package trust must bind to a publisher identity and key, not just a shared name. A new owner must not inherit the old owner's trust. |
| Typosquatting and name confusion | The October AUR packages impersonated `yay` and `paru`; MUT-8694 used typosquats across npm and PyPI. [S18] [S19] [S10] | Fuzzy search helps users find packages, but it must never make a lower-trust lookalike the silent default. |

Arch's own AUR guide tells users to inspect PKGBUILDs and install files and warns that scanners are not substitutes for manual review. That is a useful last layer, not an enforcement mechanism. [S21]

### Current BulbaOS audit

All rows below were verified from the listed repository files on 2026-11-29.

| Capability | Current verified behavior | Gap | Evidence |
|---|---|---|---|
| TOML recipes | `Recipe`, `Source`, and `Build` deserialize from TOML. Phase arrays contain shell command strings. | Parsing does not evaluate shell, but execution still uses `sh -c`. | `rust/src/recipe.rs:18-89`, `rust/src/recipe.rs:498-537` |
| BLAKE3 source pins | Sources require a 64-character BLAKE3 value. Newly fetched or copied files are hashed before use. The helper named `sha256_file` actually computes BLAKE3. | A cache hit returns the stored file without hashing it again. A modified cache can therefore bypass the pin. | `rust/src/recipe.rs:60-73`, `rust/src/recipe.rs:111-126`, `rust/src/recipe.rs:304-343`, `rust/src/util.rs:30-35` |
| Sandboxed build | Bubblewrap is the default. `--unshare-all` includes a network namespace, and source/stage are writable while the host root is bound read-only. | The whole host root remains readable, including home directories. The environment starts with all host variables. Recipes can set `sandbox = false`, and the CLI exposes `--no-sandbox`. | `rust/src/recipe.rs:185-190`, `rust/src/recipe.rs:374-421`, `rust/src/recipe.rs:498-537`, `rust/src/bin/bulb-dev.rs:95-142`, bubblewrap semantics [S23] |
| No root in build | `makepkg` rejects root execution, but BulbaOS has no equivalent UID check in the build library or CLI. | A user can run `bulb-dev build` as root. With sandbox disabled, recipe commands inherit root's full host access. | `rust/src/recipe.rs:128-238`, `rust/src/bin/bulb-dev.rs:95-142`; Arch behavior [S22] |
| `DESTDIR`-only install | The build environment sets `DESTDIR`, `PREFIX=/usr`, and `STAGE_DIR`. Packaging reads the staging tree. | `DESTDIR` is a convention, not a write restriction. A recipe can ignore it. Sandbox-disabled builds can write anywhere root or the user can write. | `rust/src/recipe.rs:185-190`, `rust/src/recipe.rs:374-421`, `rust/src/recipe.rs:453-497` |
| No install-script execution | `Installer::install` extracts files and updates state. It does not execute `Meta.scripts`. Arch conversion reads `.INSTALL`; Debian conversion imports maintainer scripts. | The format still accepts and transports install-script metadata. There is no schema rejection at pack, repository publication, or extraction. | `rust/src/install.rs:45-84`, `rust/src/model.rs:20-38`, `rust/src/convert.rs:135-152`, `rust/src/convert.rs:227-244`, `rust/src/pkg.rs:26-125` |
| Package manifests and path checks | Packages contain sorted manifests with BLAKE3 file hashes. Extraction verifies payload bytes. `safe_rel` rejects absolute paths and `..`. | `root_path` does not reject symlinked parent components or protected prefixes such as `home` and `var`. The README statement that transactions never touch `/home` and `/var` is stronger than the code. | `rust/src/pkg.rs:157-260`, `rust/src/util.rs:6-28`, `README.md:96-103` |
| SBOM | Each recipe-built package gets a `.sbom.json` sidecar with recipe/source/file hashes and an SPDX version string. | The sidecar is not referenced or authenticated by the repository index. The structure omits full SPDX creation/package/relationship data, and the recipe license is emitted as an empty string even though the recipe has a license field. | `rust/src/recipe.rs:40-58`, `rust/src/recipe.rs:101-109`, `rust/src/recipe.rs:453-497`, `rust/src/model.rs:45-59` |
| Signed repository index | `repo-add` signs `index.json` with ed25519. Clients verify it when a public key is configured. Package hashes are checked before extraction. | Repository keys are optional in `repos.conf`. Recipes and SBOMs are not signed. There are no publisher identities, trust tiers, key-rotation records, or rollback protection. | `rust/src/repo.rs:18-81`, `rust/src/repo.rs:93-132`, `rust/src/repo.rs:140-180` |
| Two-builder reproducibility | Packaging is deterministic, and `SOURCE_DATE_EPOCH=0` is set. | No independent builder comparison, builder identity, environment attestation, or reproducibility gate exists. | `rust/src/recipe.rs:374-421`, `rust/src/pkg.rs:26-125`, `recipes/README.md:69-75` |
| Transparency log | None found. | A valid older signed index can be replayed. Key and trust changes are not publicly auditable. | Repository search and `rust/src/repo.rs` |
| Typosquat detection | Search normalizes names, transliterates Cyrillic, and uses edit distance/Jaro-Winkler ranking. | There is no collision warning, reserved-name policy, publisher check, or trust-aware selection. | `rust/src/search.rs:49-160`, `rust/src/bin/bulb.rs:181-207` |

## Proposed BulbaOS design

Everything in this section is a design decision or implementation requirement. It is not current behavior unless the audit above says otherwise.

### Control comparison

| Root cause | Proposed decision | Enforcement point | Effort | Verification |
|---|---|---|---|---|
| Arbitrary recipe code | Keep canonical TOML for review, but treat every recipe as untrusted code. Require a valid recipe signature and run phases only as a non-root user in a disposable sandbox. | `rust/src/recipe.rs`, `rust/src/bin/bulb-dev.rs` | Medium | Root invocation fails. Unsigned recipes cannot enter official/verified builds. A command that reads a host canary fails. |
| Network in build | Fetch pinned sources outside the sandbox. Inside build/check/install, create a network namespace with no interfaces and no fallback to host networking. | `rust/src/recipe.rs` | Medium | A build containing `curl`, `npm install`, or a socket connection fails without host traffic. |
| `$HOME` and credential access | Replace the read-only host-root bind with a minimal build sysroot. Mount only toolchain, source, and staging paths. Use a private temporary `HOME` and an environment allowlist. Do not mount home directories, agent sockets, cloud config, registry credentials, or host `/run/user`. | `rust/src/recipe.rs`, build-image configuration | High | Canaries in fake home, SSH-agent, npm, PyPI, cloud, and proxy settings are unreadable and absent from the environment. |
| Root build and install hooks | Reject UID 0 in the library and CLI. Remove `Meta.scripts` from the accepted format. Converters must reject packages with hooks or record their removal and require an explicit local-only conversion policy. | `rust/src/recipe.rs`, `rust/src/model.rs`, `rust/src/pkg.rs`, `rust/src/convert.rs`, `rust/src/install.rs` | Medium | `bulb-dev build` as root fails. A package containing any install hook fails pack, repo-add, and extraction. |
| `DESTDIR` escape | Make host paths read-only in the sandbox and expose only the staging tree as writable. Validate every staged path before packaging. Reject package paths under protected runtime prefixes unless an explicit package class allows them. | `rust/src/recipe.rs`, `rust/src/pkg.rs`, `rust/src/util.rs` | Medium | A recipe writing to `/`, `/home`, `/etc`, or another host path fails. A package with traversal or symlink-parent escape fails. |
| Source substitution | Verify BLAKE3 on every cache read and after every copy/download. Treat the cache as untrusted. Require signed recipes and verify upstream signatures where upstream provides them. | `rust/src/recipe.rs`, new `rust/src/sign.rs` or equivalent module | Medium | Changing a cached source, recipe pin, or recipe byte invalidates verification. |
| Adoption and publisher takeover | Bind package identity to `(name, publisher_id, version)`. A publisher change creates a new identity and loses the old trust, review history, and update authority. | `rust/src/model.rs`, `rust/src/repo.rs`, `rust/src/resolve.rs`, `rust/src/install.rs` | High | A new publisher cannot silently replace an installed official/verified package or inherit its key. |
| Unsigned or weakly signed metadata | Sign canonical recipe bytes and the repository index with distinct publisher and repository keys. Sign or hash the SBOM and provenance into the index. Support revocation and rotation. | `rust/src/recipe.rs`, `rust/src/repo.rs`, `rust/src/model.rs`, `docs/KEY-MANAGEMENT.md` | High | Missing, malformed, revoked, or wrong-publisher signatures fail closed. |
| Typosquatting | Reserve official names and normalized variants. Detect edit-distance, homoglyph, separator, `-bin`, `-git`, and suffix collisions at repository ingestion. Show publisher and trust in search/TUI. Require an exact name for unattended installs. | `rust/src/repo.rs`, `rust/src/search.rs`, `rust/src/tui.rs`, `rust/src/resolve.rs` | Medium | `yyay` cannot be selected as a fuzzy substitute for `yay`. A lookalike from a new publisher requires explicit confirmation. |
| Incomplete SBOM | Emit a complete SPDX 2.3 or CycloneDX document. Include recipe, sources, build toolchain, builder identity, output files, licenses, and relationships. Authenticate it with the package/index signature. | `rust/src/recipe.rs`, `rust/src/pkg.rs`, `rust/src/model.rs`, `docs/SBOM.md` | Medium | Schema validation passes, license data is populated, and changing the SBOM invalidates publication. |
| Non-reproducible builds | Build each official/verified release on two independent workers with pinned environments. Compare the `.bulb` hash and normalized SBOM. Block promotion on mismatch and publish both attestations. | `rust/src/recipe.rs`, `rust/src/pkg.rs`, `scripts/repro-check.sh`, `docs/REPRODUCIBILITY.md` | High | Two clean builders produce the same package hash. A seeded timestamp/path/randomness difference blocks release. |
| Index rollback and invisible trust changes | Publish recipe, index, key, revocation, and trust-tier changes to an append-only transparency log. Clients verify inclusion and a monotonic signed tree head. Use an independent witness or mirror. | New `rust/src/transparency.rs`, `rust/src/repo.rs`, `scripts/publish-repo.sh`, `docs/TRANSPARENCY.md` | High | Replaying an older valid index fails. Key rotation and revocation are visible and independently checkable. |

### Trust levels

| Level | Who may publish | Default client behavior | Rules |
|---|---|---|---|
| `official` | BulbaOS-controlled publisher keys | Preinstalled trust; eligible for automatic updates after signature, provenance, and log checks | Reserved package names. Separate offline root key from online signing key. Releases require two-builder match. |
| `verified` | External maintainers whose identity and key were reviewed | Not enabled until the user or image policy trusts that publisher | Publisher change is a new identity. Key rotation requires an authenticated review. |
| `community` | Self-published or registry-published identities | Explicit per-publisher consent; never silently overrides official/verified names | Show publisher, age, source, and collision warnings. Apply an update cooldown for new publishers. |
| `local` | Packages built on the user's machine | Explicit path/name install only; no automatic updates | Local trust never grants repository-wide authority. Record the recipe and builder in local state. |

Repository configuration should carry publisher identity and trust metadata, not only a URL, architecture, and optional key. The current empty default `/etc/bulb/repos.conf` created by `scripts/post-build.sh:18-19` is not itself a trust policy.

### Recipe and build boundary

1. Parse TOML without executing it. Canonicalize the parsed recipe for signing, while retaining the original bytes for review.
2. Require a detached recipe signature from an allowed publisher before any network fetch or command execution.
3. Reject UID 0 before creating work directories. Bubblewrap should run with an unprivileged user namespace, no capabilities, a new session, and parent-death cleanup.
4. Use explicit `--unshare-net`, not a best-effort namespace choice, for the security boundary. Failure to create the namespace aborts the build.
5. Bind a minimal sysroot read-only. Bind source and staging separately. Provide a temporary home and cache inside the sandbox.
6. Start from an empty environment. Allow only documented variables such as `PATH`, `HOME`, `DESTDIR`, `PREFIX`, `SRC_DIR`, `STAGE_DIR`, locale, `SOURCE_DATE_EPOCH`, and job count. Recipe-supplied environment entries cannot override security variables.
7. Disable `sandbox = false` and `--no-sandbox` for official, verified, and remotely sourced community recipes. If a local bootstrap genuinely needs host access, require an explicit local-only mode and mark the output ineligible for publication.

Bubblewrap's manual confirms that `--unshare-all` includes networking, `--ro-bind` exposes a path read-only, `--clearenv` removes inherited variables, and capabilities are dropped by default for a privileged invocation. The proposed boundary uses those semantics but removes the current host-root bind and bypass paths. [S23]

### Package and install boundary

- Remove install-script support from the package schema. A package is files plus metadata, not executable install policy.
- Reject non-empty script metadata at pack, repository indexing, conversion, and extraction. Do not rely on the installer happening not to call it.
- Extract through a staging directory with descriptor-relative operations where possible. Reject absolute paths, `..`, protected prefixes, and any path whose existing parent is a symlink outside the destination.
- Apply file ownership, mode, setuid, and file-capability policy before committing a transaction. Legitimate privileged packages need an explicit reviewed class, not a blanket ban.
- Keep the current preflight that downloads and verifies every package before touching the target root. [Repository: `rust/src/install.rs:45-84`]

### Identity, discovery, and updates

- A package name is not an identity. The index must name the publisher and its trust level.
- Official names and normalized variants are reserved. Community publishers cannot publish a package that normalizes to an official or verified name without an explicit alias review.
- Search results show publisher, trust, source origin, first-seen time, and last publisher change. The TUI uses the same data as the CLI.
- Non-interactive installs require an exact name and an already trusted publisher. Fuzzy matching may suggest results, but it may not choose one.
- A publisher change, new key, or newly verified package triggers review and an update cooldown. This reduces the race seen in the PyPI incident, where malicious LiteLLM versions were downloaded more than 119,000 times before quarantine. [S11]

### SBOM, reproducibility, and transparency

- An SBOM describes what was built. It does not prove that the code is benign.
- Reproducibility compares artifacts from independent builds. It detects environment-dependent insertion or corruption, but two builders can still reproduce malicious upstream code identically. The xz incident is the direct example. [S12] [S13] [S24]
- A transparency log makes publication, key, and trust changes auditable and prevents silent rollback. Rekor documents the same append-only, inclusion-proof model for signed supply-chain metadata. [S25]
- Publication should require all three: valid publisher signature, matching two-builder provenance, and a transparency-log inclusion proof.

## Threat model

| Attacker capability | Current defense | Current gap |
|---|---|---|
| Modify a source in transit or in the build cache | BLAKE3 source pin on first fetch; package payload manifest hashes | Cache hits are not re-verified. An unsigned recipe controls the expected pin. |
| Publish a malicious recipe or package under a familiar name | Optional signed repository index and package hash | No recipe signature, publisher identity, trust tier, reserved-name policy, or collision warning. |
| Execute arbitrary commands in a recipe | TOML parsing, default bubblewrap, network namespace, writable source/stage only | Shell command strings remain arbitrary code. Host root is readable, host environment is inherited, and sandbox bypasses exist. |
| Read developer credentials during a build | Network namespace and read-only host-root bind | Read-only access still exposes home directories and files. Environment and agent/socket access are not filtered. |
| Add a root install hook | Installer does not execute `Meta.scripts` | Schema and converters still accept/import hooks. Extraction has no fail-closed rejection. |
| Serve a tampered or rolled-back repository index | Ed25519 index signature when configured; BLAKE3 package checks | Keyless repositories are accepted by index loading. No recipe signature, revocation, transparency inclusion, or rollback check. |
| Craft a package path or symlink escape | `safe_rel` rejects absolute paths and `..`; payload hashes and temporary-file renames | Parent symlink components and protected prefixes are not rejected. |
| Compromise a release or publisher key | ed25519 signatures detect later unsigned changes | No threshold signing, independent builder, rotation/revocation workflow, or public audit trail was found. |
| Compromise upstream source | BLAKE3 pin, signed recipe, SBOM, proposed reproducibility | None establishes benign intent. Malicious upstream code can satisfy every integrity check. |
| Exploit a zero-day in the kernel, bubblewrap, compiler, or `bulb` | Namespaces, capability drop, package verification, staged transactions | No design eliminates zero-days. Sandbox and parser bugs remain in scope. |
| Typosquat or socially engineer a user | Fuzzy search, exact-name unattended install path | No trust-aware result display, publisher confirmation, or reserved normalized names. |

## Residual risks

These risks remain after the proposed controls.

1. Malicious upstream source. A maintainer can publish malicious code with a valid hash, signature, SBOM, and reproducible build. The xz backdoor demonstrates this class. [S12] [S13]
2. Compromised trusted maintainer or signing key. Signatures prove which key approved an artifact, not that the key holder acted correctly.
3. Zero-days. The kernel, bubblewrap, compiler, libc, archive parsers, and package manager can contain exploitable bugs.
4. Social engineering. A user can explicitly trust a community publisher, install a local package, or run software that performs malicious behavior after installation.
5. Proprietary and prebuilt inputs. Source review and source reproducibility do not apply to opaque binaries. BulbaOS's Arch converter makes this boundary important.
6. Resource exhaustion and denial of service. A recipe can consume CPU, memory, disk, or build time even without network or host access. Build quotas and timeouts are still required.
7. False trust signals. Package age, popularity, an SBOM, and reproducibility are not proof of safety.
8. Detection limits. Typosquat normalization and malware scanning will miss novel obfuscation. The June AUR attackers already obfuscated package-manager commands to evade string scanners. [S3]

## Implementation checklist, ordered by impact

No item below is marked complete. Paths marked "new" do not exist yet.

### P0: stop direct host and root compromise

- [ ] **Reject install scripts end to end.** Remove `Meta.scripts`; reject non-empty script metadata in `pkg::write_package`, `repo_add`, and `extract_package`; make Arch/Debian conversion fail or require an explicit local-only drop policy. Files: `rust/src/model.rs`, `rust/src/pkg.rs`, `rust/src/repo.rs`, `rust/src/convert.rs`, `rust/src/install.rs`. Check: `test/security.sh` (new) proves a package with `pre_install`, `post_install`, `.INSTALL`, or Debian maintainer scripts cannot be published or installed.
- [ ] **Reject root builds in the shared library and CLI.** Files: `rust/src/recipe.rs`, `rust/src/bin/bulb-dev.rs`, `recipes/README.md`. Check: running `bulb-dev build` as UID 0 exits before creating a work directory.
- [ ] **Make the sandbox fail closed.** Remove `sandbox = false` and `--no-sandbox` for publishable recipes. Require a network namespace, user namespace, capability drop, and no host-network fallback. Files: `rust/src/recipe.rs`, `rust/src/bin/bulb-dev.rs`, `recipes/README.md`. Check: a recipe that attempts outbound HTTP or a socket connection fails and produces no host traffic.
- [ ] **Remove host secrets from builds.** Replace `--ro-bind / /` with a minimal sysroot. Start from an empty environment, set a sandbox-local `HOME`, and expose only toolchain/source/stage paths. Files: `rust/src/recipe.rs`, build-image configuration, `test/security.sh` (new). Check: canaries in home, SSH-agent, npm, PyPI, cloud, and proxy settings cannot be read or observed.
- [ ] **Verify sources on every cache hit.** Hash before returning a cached object and after local copies. Treat a mismatch as cache corruption, remove the object, and fail the build. Files: `rust/src/recipe.rs`, `rust/src/util.rs`, `test/security.sh` (new). Check: modifying a cached source after one successful build causes the next build to fail.
- [ ] **Enforce extraction path safety.** Reject protected prefixes and symlinked parent components, and extract through a controlled staging path. Files: `rust/src/util.rs`, `rust/src/pkg.rs`, `rust/src/install.rs`, `test/security.sh` (new). Check: traversal, absolute paths, and a package path beneath a pre-existing external symlink all fail without writes outside the target.

### P1: bind trust to identity and artifacts

- [ ] **Add signed recipes and publisher identities.** Sign canonical recipe content, bind it to source pins and publisher ID, and verify before fetch/build. Files: `rust/src/recipe.rs`, `rust/src/model.rs`, new `rust/src/sign.rs`, `docs/RECIPE-SIGNING.md` (new). Check: changing one recipe byte or using another publisher's signature fails.
- [ ] **Implement official/verified/community/local trust.** Extend repository and package metadata, enforce trust during resolution and installation, and show it in CLI/TUI output. Files: `rust/src/model.rs`, `rust/src/repo.rs`, `rust/src/resolve.rs`, `rust/src/install.rs`, `rust/src/search.rs`, `rust/src/tui.rs`, `scripts/post-build.sh`, `docs/TRUST.md` (new). Check: community cannot silently replace an official name; a publisher change does not inherit trust.
- [ ] **Add typosquat and reserved-name checks.** Normalize separators, common suffixes, edit distance, and Unicode confusables at repository ingestion. Require exact names for unattended installs. Files: `rust/src/repo.rs`, `rust/src/search.rs`, `rust/src/resolve.rs`, `rust/src/tui.rs`, `test/security.sh` (new). Check: `yyay` versus `yay`, `paru-bin` versus `paru`, and Cyrillic/Latin lookalikes trigger a block or explicit publisher confirmation.
- [ ] **Make repository signatures mandatory by default.** Reject keyless repositories unless the user explicitly selects a named local/insecure mode. Files: `rust/src/repo.rs`, `rust/src/bin/bulb.rs`, `docs/TRUST.md` (new). Check: a three-field `repos.conf` entry cannot supply installable metadata without an explicit override.
- [ ] **Publish key rotation and revocation.** Separate offline root keys from online publisher/repository keys. Document threshold approval, revocation, and compromised-key response. Files: `rust/src/repo.rs`, `scripts/publish-repo.sh` (new), `docs/KEY-MANAGEMENT.md` (new). Check: a revoked key cannot publish or update; a rotation signed by the old key is rejected after revocation.
- [ ] **Complete and authenticate the SBOM.** Emit schema-valid SPDX or CycloneDX with recipe license, toolchain, builder, relationships, and source/output hashes. Include its hash in signed metadata. Files: `rust/src/recipe.rs`, `rust/src/pkg.rs`, `rust/src/model.rs`, `docs/SBOM.md` (new). Check: schema validation passes and sidecar modification invalidates publication.

### P2: detect coordinated or environmental compromise

- [ ] **Add two-builder reproducibility gates.** Run independent clean workers, compare package hashes and normalized SBOMs, and store both attestations. Files: `rust/src/recipe.rs`, `rust/src/pkg.rs`, `scripts/repro-check.sh` (new), `docs/REPRODUCIBILITY.md` (new), `Makefile`. Check: identical builds pass; seeded timestamp, path, locale, or randomness drift blocks promotion.
- [ ] **Add a transparency log and rollback check.** Log recipe, index, key, revocation, and trust changes. Verify inclusion and monotonic tree heads on clients. Files: `rust/src/transparency.rs` (new), `rust/src/repo.rs`, `scripts/publish-repo.sh` (new), `docs/TRANSPARENCY.md` (new). Check: replaying an older valid index fails, and an independently witnessed tree head verifies.
- [ ] **Wire update policy and cooldowns.** The CLI currently prints that updates are not wired to transactions. Add publisher-change review and a configurable cooldown for new community/verified releases. Files: `rust/src/install.rs`, `rust/src/resolve.rs`, `rust/src/bin/bulb.rs`, `docs/UPDATE-POLICY.md` (new). Check: a just-published or newly adopted package is held for review while already trusted updates continue.
- [ ] **Add build resource limits.** Apply CPU, memory, disk, process, and wall-clock limits to untrusted recipes. Files: `rust/src/recipe.rs`, build-worker configuration, `test/security.sh` (new). Check: fork bombs, disk fills, and runaway builds are terminated without affecting the host.

## Rejected or narrowed leads

- **"AUR RAT in 2024": not verified.** The official three-package AUR RAT advisory found here is dated 2025-07-18. No primary 2024 AUR RAT incident was confirmed. [S7]
- **"400-1500 packages" as one fixed count: rejected.** The verified figures are 408+ on June 12 and more than 1,500 on June 19. [S3] [S4]
- **"More than 200 packages" in the July 2026 wave: not promoted to fact.** BleepingComputer attributed that figure to a Reddit tracker and said the affected-package list was not independently confirmed. [S17]
- **DirtyBlanket/CHAOS and the October `yay`/`paru` packages as one operation: not established.** Reporting found shared infrastructure indicators but explicitly said the relationship was unconfirmed. [S19]
- **2018 AUR data-harvesting packages: outside the requested 2024-2026 window.** LWN mentions the incident, but it is not used as a primary modern case here. [S3]

## SPECULATION (my inference)

- No direct benchmark of the proposed BulbaOS controls exists in this repository. Based on the incident chain and the audited code, I expect non-root builds, no-network execution, secret isolation, signed recipes, and no install hooks to remove the direct paths used in the June and October AUR campaigns. This remains an inference until the acceptance tests pass.
- If unprivileged user namespaces are unavailable on a target kernel, I expect bubblewrap to fail closed. The fallback for publishable builds should be a disposable VM worker, not `--no-sandbox`. This is an architectural inference, not a measured result.
- Two-builder reproducibility should catch accidental or single-builder environment tampering. It will not catch malicious upstream code inserted before both builds. That limitation follows from the xz incident and the reproducibility definition. [S12] [S24]
- The confidence rating in this document applies only to the verified incidents and current-code audit. It does not rate the effectiveness of unimplemented controls.

## Open questions

1. How many AUR victims were actually compromised in each 2026 campaign? The sources count affected packages, not confirmed infections.
2. What was the final independently verified package count for the July 2026 wave?
3. Are the DirtyBlanket and October AUR operations related beyond shared hosting infrastructure?
4. Which BulbaOS signing keys, reviewers, and independent witnesses will operate official and verified repositories?
5. Which package classes genuinely need setuid bits, file capabilities, or writes to protected runtime prefixes?
6. Can the supported BulbaOS kernels run unprivileged user namespaces with the required bwrap configuration on all target architectures?

## Sources

[S1] Arch Linux, "Active AUR malicious packages incident", 2026-06-12. https://archlinux.org/news/active-aur-malicious-packages-incident/

[S2] Arch Linux AUR mailing list, "AUR registration disabled", 2026-06-15. https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/thread/4JRS73YVTE7JUYHHE3ZDUIHXYHXZ3YQQ/

[S3] LWN, "AURpocalypse now: a look at the recent AUR attacks", 2026-06-19. https://lwn.net/Articles/1077619/

[S4] IFIN, "400+ AUR Packages Compromised with Infostealer and Rootkit", 2026-06-12, updated 2026-06-15. https://ifin.network/t/400-aur-packages-compromised-with-infostealer-and-rootkit/577

[S5] Sonatype, "Atomic Arch: Attackers Hijack Trusted AUR Packages to Deliver Rootkit-Like Malware", 2026-06-11, updated 2026-06-12. https://www.sonatype.com/blog/atomic-arch-npm-campaign-adds-malicious-dependency

[S6] Arch Linux AUR mailing list, "Malicious update to gnome-randr-rust", 2026-06-11. https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/message/L2JXQNYBGWOQQQXDEPEAICBHKFEFANUC/

[S7] Arch Linux AUR mailing list, "[SECURITY] firefox-patch-bin, librewolf-fix-bin and zen-browser-patched-bin AUR packages contain malware", 2025-07-18. https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/thread/7EZTJXLIAQLARQNTMEW2HBWZYE626IFJ/

[S8] CISA, "Widespread Supply Chain Compromise Impacting npm Ecosystem", 2025-09-23. https://www.cisa.gov/news-events/alerts/2025/09/23/widespread-supply-chain-compromise-impacting-npm-ecosystem

[S9] Qix-, "color-convert@3.1.1 contains malware after npm account takeover", 2025-09-15. https://github.com/Qix-/color-convert/security/advisories/GHSA-pxx3-g568-hxr4

[S10] Datadog Security Labs, "MUT-8694: An NPM and PyPI Malicious Campaign Targeting Windows Users", 2024-11-22. https://securitylabs.datadoghq.com/articles/mut-8964-an-npm-and-pypi-malicious-campaign-targeting-windows-users/

[S11] PyPI, "Incident Report: LiteLLM/Telnyx supply-chain attacks, with guidance", 2026-04-02. https://blog.pypi.org/posts/2026-04-02-incident-report-litellm-telnyx-supply-chain-attack/

[S12] Andres Freund, "backdoor in upstream xz/liblzma leading to ssh server compromise", oss-security, 2024-03-29. https://openwall.com/lists/oss-security/2024/03/29/4

[S13] Red Hat, CVE-2024-3094 description and statement. https://access.redhat.com/security/cve/cve-2024-3094

[S14] CISA, "Reported Supply Chain Compromise Affecting XZ Utils Data Compression Library, CVE-2024-3094", 2024-03-29. https://www.cisa.gov/news-events/alerts/2024/03/29/reported-supply-chain-compromise-affecting-xz-utils-data-compression-library-cve-2024-3094

[S15] IFIN, "New AUR Attack Prompts Adoption Lock", 2026-07-30, updated 2026-08-03. https://discourse.ifin.network/t/new-aur-attack-prompts-adoption-lock/698

[S16] Arch Linux AUR mailing list, "AUR packages adoption disabled", 2026-07-30. https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/thread/DRDEU3JUSC72CB265XHXPFA3DFSLXPBP/

[S17] BleepingComputer, "Arch Linux disables AUR package adoption to stop malware flood", 2026-07-31. https://www.bleepingcomputer.com/news/security/arch-linux-disables-aur-package-adoption-to-stop-malware-flood/

[S18] Andreas Reichel on the Arch AUR mailing list, "Re: hundreds of aur packages were mass uploaded with malware", 2026-10-13, reproduced by Mail Archive. https://mail-archive.com/aur-general%40lists.archlinux.org/msg02984.html

[S19] BleepingComputer, "Fake Arch Linux packages push malware with root privileges", 2026-10-15. https://www.bleepingcomputer.com/news/security/fake-arch-linux-packages-push-malware-with-root-privileges/

[S20] Arch Wiki, "PKGBUILD", install-script section. Accessed 2026-11-29. https://wiki.archlinux.org/title/PKGBUILD#install

[S21] Arch Wiki, "Arch User Repository", verification and build sections. Accessed 2026-11-29. https://wiki.archlinux.org/title/Arch_User_Repository#Verify_the_PKGBUILD

[S22] Arch Linux manual, `makepkg(8)`, description, reproducibility, and errors. Accessed 2026-11-29. https://man.archlinux.org/man/makepkg.8.en

[S23] Arch Linux manual, `bwrap(1)`, namespace, environment, filesystem, and capability options. Accessed 2026-11-29. https://man.archlinux.org/man/bwrap.1.en

[S24] Reproducible Builds, "Definitions". Accessed 2026-11-29. https://reproducible-builds.org/docs/definition/

[S25] Sigstore documentation, "Rekor". Accessed 2026-11-29. https://docs.sigstore.dev/logging/overview/

[S26] Arch Wiki, "AUR submission guidelines", authentication, publication, and orphan sections. Accessed 2026-11-29. https://wiki.archlinux.org/title/AUR_submission_guidelines

[S1]: https://archlinux.org/news/active-aur-malicious-packages-incident/
[S2]: https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/thread/4JRS73YVTE7JUYHHE3ZDUIHXYHXZ3YQQ/
[S3]: https://lwn.net/Articles/1077619/
[S4]: https://ifin.network/t/400-aur-packages-compromised-with-infostealer-and-rootkit/577
[S5]: https://www.sonatype.com/blog/atomic-arch-npm-campaign-adds-malicious-dependency
[S6]: https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/message/L2JXQNYBGWOQQQXDEPEAICBHKFEFANUC/
[S7]: https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/thread/7EZTJXLIAQLARQNTMEW2HBWZYE626IFJ/
[S8]: https://www.cisa.gov/news-events/alerts/2025/09/23/widespread-supply-chain-compromise-impacting-npm-ecosystem
[S9]: https://github.com/Qix-/color-convert/security/advisories/GHSA-pxx3-g568-hxr4
[S10]: https://securitylabs.datadoghq.com/articles/mut-8964-an-npm-and-pypi-malicious-campaign-targeting-windows-users/
[S11]: https://blog.pypi.org/posts/2026-04-02-incident-report-litellm-telnyx-supply-chain-attack/
[S12]: https://openwall.com/lists/oss-security/2024/03/29/4
[S13]: https://access.redhat.com/security/cve/cve-2024-3094
[S14]: https://www.cisa.gov/news-events/alerts/2024/03/29/reported-supply-chain-compromise-affecting-xz-utils-data-compression-library-cve-2024-3094
[S15]: https://discourse.ifin.network/t/new-aur-attack-prompts-adoption-lock/698
[S16]: https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/thread/DRDEU3JUSC72CB265XHXPFA3DFSLXPBP/
[S17]: https://www.bleepingcomputer.com/news/security/arch-linux-disables-aur-package-adoption-to-stop-malware-flood/
[S18]: https://mail-archive.com/aur-general%40lists.archlinux.org/msg02984.html
[S19]: https://www.bleepingcomputer.com/news/security/fake-arch-linux-packages-push-malware-with-root-privileges/
[S20]: https://wiki.archlinux.org/title/PKGBUILD#install
[S21]: https://wiki.archlinux.org/title/Arch_User_Repository#Verify_the_PKGBUILD
[S22]: https://man.archlinux.org/man/makepkg.8.en
[S23]: https://man.archlinux.org/man/bwrap.1.en
[S24]: https://reproducible-builds.org/docs/definition/
[S25]: https://docs.sigstore.dev/logging/overview/
[S26]: https://wiki.archlinux.org/title/AUR_submission_guidelines
