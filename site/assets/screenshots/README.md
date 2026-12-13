# Screenshots

Two real captures are published on the site so far, both app windows taken
under Xvfb (not a full desktop session):

- `settings-xvfb.png` — bulba-settings, Appearance page.
- `installer-welcome-xvfb.png` — bulba-installer, welcome page.

Still pending: live-desktop and installed-desktop captures
(`bulba-comp` + `bulba-shell` on a real seat/DRM session), and a
bulba-center capture (the Xvfb run renders the host OS name, so it is
deliberately not published).

Rules for anything added here:

- Capture from the **real** BulbaOS session only: live ISO desktop, the
  GTK installer, and the installed system (`bulba-comp` + `bulba-shell`).
  QEMU captures are fine and must be labeled as QEMU.
- **Never** generate mock/fake UI screenshots, AI-rendered desktops, or
  CSS-drawn imitations presented as screenshots.
- Suggested names: `live-desktop.png`, `installer.png`,
  `installed-desktop.png` (lowercase, no spaces).
- After adding captures, reference them from `../../index.html` with real
  `alt` text describing what each capture shows.
