# installer-refind-warning i1 — implementer report

Files changed: de/bulba-installer/src/main.rs only (+2/-2). Advanced description now: "systemd-boot is the verified recommended default. Warning: rEFInd is EXPERIMENTAL and may not boot the installed system (root= does not reliably reach the kernel, a known issue)." Combo choice now "rEFInd (EXPERIMENTAL)". Default Bootloader::SystemdBoot, index/selected mapping, name() and backend argv unchanged. No i18n added.
Commands: df -h → 73G avail; baseline grep EXPERIMENTAL|may not boot|verified recommended → absent; after edit grep → lines 295,298 present; cargo test -p bulba-installer --release in de/ → 3 passed; 0 failed; 0 ignored; git diff --stat main.rs → 1 file 2+/2-.
Risks skipped: strings inline GTK UI, no new unit test (kept existing 3 per spec; grep test-first). Other dirty files pre-existing untouched.

Agent: i1
Status: PASS
Evidence: cargo test -p bulba-installer --release → 3 passed/0 failed/0 skipped; grep warning strings main.rs:295,298; git diff confined main.rs (1 file +2/-2); df 73G free before/after.
Report: B09 warning text-only Advanced description + rEFInd choice; systemd-boot verified recommended default; no behaviour/argv/i18n change.
