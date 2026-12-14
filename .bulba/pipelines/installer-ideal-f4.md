# installer-ideal fix4 f4 (general) — implementer report (post-encryption regression fix)

Agent: i1
Status: PASS
Evidence argv backend_invocation_selects_bootloader unconfirmed: bulba-install --disk /dev/nvme0n1 --yes --bootloader systemd-boot confirmed (Confirm page "Erase & Install"): bulba-install --disk /dev/nvme0n1 --yes --bootloader systemd-boot --confirm-erase
Tests: cargo test -p bulba-installer13 passed0 failed0 ignored0 filtered Both exact argv shapes asserted plus existing bulba-boot check Free space32G above30G guard.
Report changed only de/bulba-installer/src/main.rs installer_command and install now take erase_confirmed Confirm action handler passes true only caller install so no other path adds flag Backend --confirm-erase parsed order-independently (installer/bulba-install.sh:72) gates existing-content check :167-172 Read backend flag help no encryption row --encrypt plumbing added (separate queued change) Xvfb shot skipped optional No git operations run.
