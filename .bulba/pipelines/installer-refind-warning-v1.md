# installer-refind-warning v1 — claims against code tests tampering

No findings scoped diff main.rs vs HEAD: only lines295,298 changed (2+/2-); warning strings verified recommended/EXPERIMENTAL/may not boot at295, rEFInd (EXPERIMENTAL) 298. Default unchanged :244 Bootloader::SystemdBoot, options order :298 systemd-boot index0 rEFInd1, selected()==1->Refind else SystemdBoot :304-310 untouched, name() :28-33 (systemd-boot/refind) untouched, backend argv :125 --bootloader <name()> untouched; no test/assert lines diff.

Agent: v1
Status: PASS
Evidence: git diff HEAD main.rs 1 hunk @292 2+/2- lines295/298 only; grep EXPERIMENTAL|may not boot|verified recommended →295,298; cargo test -p bulba-installer --release de/ 3 passed/0 failed/0 ignored exit0.
Issues: none
