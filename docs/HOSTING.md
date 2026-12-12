# HOSTING — binary hosting decision record

Status: decided 2026-12-13, evidence `.bulba/reports/r22.md` (opened official
pages + live API size checks). Branch `develop`. Every number below traces to
r22's opened pages, its live curl checks, `.bulba/state.md:28-31`, or
`rust/src/repo.rs` as cited inline. No new figures are introduced here;
estimates are flagged as estimates.

Answer in one line: **ISOs on GitHub Releases; `.bulb` packages on our own
static HTTPS repo server; recipes in git; Git LFS never.**

## 1. Decision matrix

| Artifact | Home | Why |
|---|---|---|
| ISOs + `SHA256SUMS` | GitHub Releases, one-off downloads | Current assets fit the per-file cap with headroom (see §3); release discovery is built in. |
| `.bulb` packages | Own static HTTPS repo server (plain nginx/Caddy/object endpoint) | The client contract is plain signed-JSON GET over HTTPS (§4); stable URL, atomic signed index flip, no per-release churn, no per-GB fee. Dev disk cannot host long-term (r22). |
| Recipes (source `recipe.toml`) | git — canonical source **DECISION NEEDED** (§2) | 43 files, 31,927 B total today (r22); trivial in git, wrong shape for binaries. |
| `index.json` / `recipes.json` + `.sig` | Same origin as the packages/recipes they describe | Client verifies signature against the repo pubkey when one is configured (`rust/src/repo.rs:242-250,276`). |
| Debug symbols | Same origin, separate prefix, short retention | Estimated 2–5× binary size (r22 estimate); never on the ISO by default. |
| Git LFS | **Nothing. Ever.** | Free-tier LFS quota is exhausted by roughly 500 installs of a 20 MiB package (r22 estimate; quotas in §3). |

GitHub Pages is for the website + a tiny index only, not the corpus
(≤1 GB published, §3).

## 2. DECISION NEEDED — canonical recipes source

r22 did not resolve this; it recorded the duplication and a lean, not a
decision. Both sources are identical today, so either choice works now and
drift is the risk either way.

Measured today (r22): in-tree `recipes/` holds 43 `recipe.toml` files,
31,927 B total (avg 742 B, median 686 B, max 1,658 B); the separate org repo
`bulba-os/recipes` holds the same 43 `.toml` files, same 31,927 B
(34 community / 9 official; 67,024 B of blobs).

- **Option A — `bulba-os/recipes` canonical.** In-tree `recipes/` becomes a
  mirror or is generated from it. This is the lean in r22's matrix
  ("bulba-os/recipes canonical (in-tree mirror/generated)"). Cost: a sync or
  generation step, and in-tree reads go stale between syncs.
- **Option B — in-tree `recipes/` canonical.** `bulba-os/recipes` becomes the
  published mirror. Cost: the publish mirror step, and the standalone repo is
  never authoritative.

Pick one in Q02 (§7) before the repo-server layout locks, and record the
choice here. Until then: do not edit both copies independently.

## 3. GitHub limits (opened official pages, per r22)

| Limit | Value | Source |
|---|---|---|
| Release assets per release | ≤ 1,000 assets | https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases |
| Release asset size | Each file under 2 GiB; page states no limit on total size or bandwidth | https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases |
| Large-file guidance | The large-files page repeats "unlimited" total/bandwidth but ties each file to the plan LFS max (conflict with the releases page) → treat 2 GiB as the safe cap. Git blocks files > 100 MiB and warns > 50 MiB; repos ideally < 1 GB, < 5 GB strongly recommended | https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-large-files-on-github |
| LFS max file size by plan | Free/Pro 2 GB, Team 4 GB, Enterprise 5 GB; LFS does not work with Pages | https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-git-large-file-storage |
| LFS included quota | Free and Free-for-org: 10 GiB storage + 10 GiB bandwidth/month included; Team/Enterprise: 250 GiB each; metered overage beyond; a $0 budget blocks LFS for the rest of the month. Pricing calculator (opened by r22, estimates not binding): $0.07/GiB storage, $0.0875/GiB transfer | https://docs.github.com/en/repositories/working-with-files/managing-large-files/about-storage-and-bandwidth-usage |
| Pages limits | Published site ≤ 1 GB, soft bandwidth limit 100 GB/month, source ≤ 1 GB recommended | https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits |
| Acceptable Use Policy §9 | Usage judged "significantly excessive" can mean suspension, throttling, or deletion. "No bandwidth limit" on Releases is not a guarantee at CDN scale | https://docs.github.com/en/site-policy/acceptable-use-policies/github-acceptable-use-policies |
| R2 (alternative, for §5 triggers) | Standard storage $0.015/GB-month for existing subscriptions to 2027-03-15, $0.0185/GB-month for new subscriptions from 2027-01-01 (r22, opened pricing page); egress free; free tier 10 GB-month storage + 10M reads/month. At 20 GB stored: ≈ $0.15/month, egress $0 (r22 estimate) | https://developers.cloudflare.com/r2/pricing/ |

Two r22 fetch failures are recorded there and no numbers are cited from them:
two guessed doc URLs 404'd before correction, and the AWS S3 pricing page
timed out. Nothing from S3 is used in this decision.

### Current ISOs vs the 2 GiB cap (live-verified)

Live API check 2026-12-13 (`curl -s https://api.github.com/repos/bulba-os/bulbaos/releases/tags/v0.2.0`, HTTP 200) returns exactly the `.bulba/state.md:28-31` sizes, download count 0 each:

| Asset | Bytes (live API = state.md:28-31) | GiB | Headroom to 2 GiB |
|---|---|---|---|
| `bulbaos.iso` | 1,636,366,336 | 1.524 | 487 MiB (23.8%); `.bulba/state.md:28-31` |
| `bulbaos-uefi.iso` | 1,824,927,744 | 1.700 | 308 MiB (15.0%); `.bulba/state.md:28-31` |

Emergency (UEFI) headroom is the tight one: 308 MiB. See triggers in §6.

### Org-tier verification step (open)

r22 could not verify the org's GitHub plan tier and assumed Free-for-org
(the 10 GiB LFS quotas above) until checked. **Step for the org owner:** open
the org billing settings (GitHub org Settings → Billing) and record the plan
tier in `.bulba/state.md`. If the org is not Free-for-org, the LFS rows in
the table above change (Team/Enterprise: 250 GiB each) — the decision does
not: LFS is still never the home for `.bulb` packages (§1), because clones
would pull binaries to every developer machine.

## 4. Repo-server contract (client side, `rust/src/repo.rs`)

The server is dumb static HTTPS. Everything the client needs already exists:

| Endpoint / behaviour | Contract | Source |
|---|---|---|
| Package index | `GET {repo.url}/index.json`, hard cap 16 MiB (`16 * 1024 * 1024`); `index.json.sig` verified against the repo pubkey if one is configured | `rust/src/repo.rs:275-276,242-250` |
| Recipe catalog | `GET {repo.url}/recipes.json` + `.sig`, same 16 MiB cap; pubkey **mandatory** unless `--insecure` | `rust/src/repo.rs:293-294,289-292` |
| Package download | `GET {repo.url}/<file>`; whole file read into RAM capped at the indexed `size`, then BLAKE3 + size checked before use. A single `.bulb` > ~500 MiB needs streaming download first | `rust/src/repo.rs:340-363` (read at :357, hash at :358-361); trigger §6 |
| Recipe download | `<name>-<version>.toml` per catalog entry, same size + BLAKE3 check | `rust/src/repo.rs:385+` |
| Publisher side | Signed index and catalog writers already exist (`repo_add`, `recipe_add`); CLI: `bulb repo add --kind package\|recipe --trust --key` | `rust/src/repo.rs:459,516`; `bulb.rs:23` (per r22) |

Known gaps (r22): no shipped repo URL/pubkey yet — `overlay/etc/bulb` does
not exist in the image and `repos.conf` is empty (E07). Q02 closes this.

### Atomic publish order

Files first, index last:

1. Upload the new `.bulb` files and recipe `.toml` files to the repo dir.
2. Verify uploaded files (size + BLAKE3 against the new index entries).
3. Sign and swap `index.json` / `recipes.json` (and their `.sig`) **last**.
4. Keep the previous index on any failure; a failed publish must leave the
   live index byte-identical.

## 5. Growth estimate (100 packages × 10 versions)

No built `.bulb` exists in-tree, so average package size is unknown (r22).
Scenarios only — per version-set stores 100 packages; ×10 versions keeps ten:

| Avg `.bulb` size (assumed) | Per version-set (100 pkgs) | × 10 versions kept |
|---|---|---|
| 1 MiB | 0.10 GiB | 1.0 GiB (r22 estimate) |
| 5 MiB | 0.49 GiB | 4.9 GiB (r22 estimate) |
| 20 MiB | 1.95 GiB | 19.5 GiB (r22 estimate) |
| 50 MiB | 4.88 GiB | 48.8 GiB (r22 estimate) |

Recipes at 100 packages: 100 × ~0.74 KiB ≈ 74 KiB in git — trivial (r22).
Reading of the table: a static host or R2 carries every row easily; the
GitHub LFS free quota (10 GiB/month, §3) dies inside the 20 MiB row, and
Pages (≤1 GB published, §3) dies in every row. That is the whole hosting
decision in one table.

## 6. Migration triggers (hard)

Act on any one of these; do not wait for a second signal.

| Trigger | Threshold | Action |
|---|---|---|
| ISO growth | ISO ≥ 1.9 GiB, or a single release grows an ISO by > 200 MiB | Mirror or split ISOs off GitHub Releases (a release asset approaching 2 GiB must never land by surprise; UEFI headroom is 308 MiB, §3) |
| Index size | `index.json` approaching the 16 MiB client cap (`rust/src/repo.rs:275`) | Shard the index/channel layout before the cap, not after |
| Package size | Single `.bulb` > ~500 MiB | Streaming download in the client first (client reads whole packages into RAM, `rust/src/repo.rs:357`) |
| Platform notice | Any GitHub throttle or AUP notice (§3, AUP §9) | Move affected artifacts immediately; AUP remedy includes throttling/deletion |
| Egress (Pages/object) | Egress > 80% of any soft quota (e.g. Pages soft 100 GB/month, §3; r22) | Move to own static host or R2 (egress free, §3) |

## 7. Follow-on tasks (`docs/TASKS-100.md` Q01–Q04)

- **Q01 (this document, `docs/TASKS-100.md:356`):** hosting decision doc with
  measured limits/costs. Gate: r22 evidence cited, decision recorded, no
  invented numbers. The §2 canonical-recipes decision and §3 org-tier check
  are the two open items this doc hands over.
- **Q02 (`docs/TASKS-100.md:357`):** repo server — static HTTPS for `.bulb` +
  signed `index.json` per channel, layout `repo/<channel>/<arch>/`. Gate:
  `bulb repo add` + `bulb sync` + install from a clean VM against the real
  URL; corrupted `.sig` must fail. Decides §2.
- **Q03 (`docs/TASKS-100.md:358`):** publishing pipeline CI→repo — build on
  self-hosted runner, sign, upload files first and index last (§4), keep the
  previous index on failure. Gate: a deliberately failing recipe leaves the
  live index byte-identical.
- **Q04 (`docs/TASKS-100.md:359`):** GitHub policy fixed — ISOs +
  `SHA256SUMS` on Releases only, no `.bulb` in git/LFS ever. Gate: `.gitignore`
  (already covers `*.bulb`/`*.iso`) plus a CI check that rejects a planted
  > 100 MiB tracked blob and an ISO ≥ 1.9 GiB release (§6).

## Sources

- `.bulba/reports/r22.md` — research report; every table above traces to it.
- `https://api.github.com/repos/bulba-os/bulbaos/releases/tags/v0.2.0` — live
  asset sizes, re-checked 2026-12-13: 1,636,366,336 B and 1,824,927,744 B,
  matching `.bulba/state.md:28-31`.
- GitHub docs (URLs in §3): about-releases, about-large-files,
  about-git-large-file-storage, about-storage-and-bandwidth-usage,
  github-pages-limits, acceptable-use-policies.
- `https://developers.cloudflare.com/r2/pricing/` — R2 pricing (§3).
- `rust/src/repo.rs` — client contract (§4).
