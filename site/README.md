# BulbaOS website

Static site for BulbaOS (`bulbaos.org`): `index.html` + `style.css`, no
JavaScript, no webfonts, no CDN. System font stack only.

## Run locally

```sh
python3 -m http.server 8080 --directory site
# open http://localhost:8080
```

## Publish (planned)

GitHub Pages is the intended host for this directory: the published site
must stay ≤ 1 GB (and source ≤ 1 GB recommended) per
https://docs.github.com/en/pages/getting-started-with-github-pages/github-pages-limits

ISOs are **not** hosted here. They live on GitHub Releases
(`bulba-os/bulbaos`, one-off downloads) per `docs/HOSTING.md` §1 — the
download buttons link to:

- `https://github.com/bulba-os/bulbaos/releases/download/v0.2.0/bulbaos.iso`
  (1,636,366,336 B)
- `https://github.com/bulba-os/bulbaos/releases/download/v0.2.0/bulbaos-uefi.iso`
  (1,824,927,744 B)

SHA-256 hashes shown on the page come from `.bulba/state.md` (release
artifacts section) and were re-checked against the GitHub release API
(`https://api.github.com/repos/bulba-os/bulbaos/releases/tags/v0.2.0`) on
2026-12-13. Update both hashes, sizes, and the version label here
together on every release — never copy a hash from memory.

## Design source

Black / orange identity sampled from `assets/boot-splash.bmp` (dominant
black, orange ≈ `#ee9736`). No external images: the potato logo is inline
SVG, clearly a graphic, not a screenshot.

## Screenshots

`assets/screenshots/` holds real captures of the v0.2.0 GTK apps taken
under Xvfb on 2026-12-13: `settings-xvfb.png` (bulba-settings, Appearance
page) and `installer-welcome-xvfb.png` (bulba-installer, welcome page).
They are app windows at 1280×800, not a full desktop session, and the
page labels them that way. A bulba-center capture was taken but not
published: under Xvfb it renders the host's OS name, which would
misrepresent BulbaOS. Live-desktop and installed-desktop captures remain
pending (the Smithay session needs a real seat/DRM session); see
`assets/screenshots/README.md` for capture rules.

No mock or generated UI images are used anywhere on the site.

## Copy honesty rules

- Status is "development preview, verified in QEMU"; do not claim
  production-ready or real-hardware verified until that regression passes.
- Feature claims must match `README.md` / `docs/HOSTING.md`: own `bulb`
  package manager, own PK/KEK/db Secure Boot keys, btrfs `compress=zstd:15`,
  Smithay compositor, systemd-boot as the verified install path (rEFInd
  variant is not ready).
- Never invent download URLs, hashes, or sizes. Release asset URLs and
  sizes are checkable at
  `https://api.github.com/repos/bulba-os/bulbaos/releases/tags/v0.2.0`.
