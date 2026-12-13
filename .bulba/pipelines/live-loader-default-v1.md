# live-loader-default v1 — claims against code tests tampering

- post-build:94-96 scope git diff HEAD --numstat 1/1 only hunk default bulba→bulba.conf timeout1 empty entries dir mkdir -p …/entries :93 unchanged nothing breaks no test/fixture touched hunk.
- mkiso:86 GRUB set default=0 intact mkiso-uefi zero loader.conf writes (ESP staging:80-95 only mcopies BOOTX64/UKIs) zero diff HEAD. Only live loader.conf writer scripts/ post-build (grep 1 hit :94).
- Bare default gone grep '^default bulba$' scripts/ 0 sole hit default bulba.conf post-build:95.
- ISO extracted /tmp/opencode/v1-verify-extract/ read-only source boot/loader/loader.conf squashfs exactly default bulba.conf+timeout1 grep -qx PASS bare absent entries empty bash -n 3/3 OK.
- Gate artifacts bulba-uefi-test-jhln6sgh/ live serial4/4 BULBA_DONE:0 installed3/3 :0 (incl marker after grep -qx default bulba.conf ESP/loader/loader.conf) B03 freshness line live serial recovery serial ends locked-root sulogin rescue. Harness PASS prints (test:300,379) stdout not persisted serial markers consistent. Note build/bulbaos.iso mtime07:27:38 between installed-serial end07:27:35 recovery end07:28:41 consistent concurrent sibling rebuild mid-gate current ISO loader.conf independently verified acceptance doesn't depend gate timing.
- Disclosed residuals verified read-only (1) buildroot/output/images/efi-part/loader/loader.conf default buildroot vs buildroot.conf upstream confirmed. (2) patches/buildroot/0005-plymouth.patch /tmp/opencode/patchcheck2 copy buildroot package dir forward git apply --check exit1 (plymouth files exist) reverse exit1 -p2 exit1 buildroot/package/plymouth/ present BR2_PACKAGE_PLYMOUTH=y .config pre-existing breakage confirmed.
- Scoped out per instruction observed not judged uncommitted sibling diffs scripts/mkiso.sh (splash comment) scripts/build-uki.sh test/uefi-install.py (bulba-boot) vs HEAD.

Agent: v1
Status: PASS
Evidence: git diff numstat post-build1/1 grep loader.conf scripts/1 hit post-build:94 ^default bulba$0 bash -n3/3 osirrox exit0 unsquashfs -cat exact default bulba.conf/timeout1 grep -qx PASS bare absent gate serial live4/4 installed3/3 recovery rescue 0 FAIL patchcheck apply/reverse/-p2 all exit1.
Issues: none
