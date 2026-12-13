# site-polish fix f1 (manager) — screenshots README corrected

site/assets/screenshots/README.md rewritten to match reality: two real Xvfb app-window captures published (settings-xvfb.png Appearance, installer-welcome-xvfb.png welcome), still pending live-desktop/installed-desktop (real seat/DRM) and center capture (host OS name under Xvfb, deliberately unpublished). Rules kept (real captures only, never mock/fake, QEMU labeled). Both verifiers' single issue (v1.md:1, v2.md:1) addressed; no other file touched.
Agent: f1
Status: PASS
Evidence: git diff --stat site/assets/screenshots/README.md (1 file); markdown parse; grep "captures pending"/"ships without screenshots" = 0 after edit.
Report: doc-only correction; verifiers re-check.
