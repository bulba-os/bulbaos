# uki-freshness v1 — claims against code tests tampering

All verified current code HEAD untracked diff only two scoped files:
1. bulba-install:104 preflight sha256sum tail head wc mktemp all present target/{bin,usr/bin} objcopy/ukify/python3 absent od route required not optional.
2. bulba-install:147-171 PE parse correct e_lfanew@60 NumberOfSections@pe+6 SizeOfOptionalHeader@pe+20 section table@pe+24+optsz .initrd VirtualSize@hdr+8 content length not SizeOfRawData@hdr+16 padded raw pointer@hdr+20 tail -c +ptr+1|head -c size exact wc -c check. Independent Python parse ISO UKI .initrd VirtualSize0x1ace377(=28107639 exact objcopy output) vs SizeOfRawData0x1ace400. Verbatim functions (147-179) host-side extraction cmp-identical objcopy sha256 a93d2a53… truncated UKI exits1.
3. bulba-install:282-300 Booster ||fail+empty preserved verbatim B03 block after build before ESP copy (:327) all loader entries (:330+) every failure ||fail-closed. Extract-over-regenerated semantics claimed (:295 extracts embedded over $INITRAMFS :297-299 hash-compare) disclosed design non-vacuous e2e test ties both hashes externally.
4. test:115-161 b03_expected_hashes osirrox primary objcopy run_dir copy explicit output (-O binary --only-section=.initrd uki initrd) empty-section guard:159. :225-235 ESP whole-file sha tie serial :248,:266 initrdhash= needed. Images-fallback disclosed docstring:121-125 (whole-file None ESP tie skipped initrd hash enforced) i1 risks not exercised here (osirrox present).
5. Tamper audit removed lines vs HEAD only superseded preflight line 3 comment lines needed line replaced strict superset tuple (10→11 tokens). No assert/check removed/weakened.

Agent: v1
Status: PASS
Evidence: bash -n+py_compile OK recomputed copies (osirrox→objcopy explicit): ISO UKI sha2d63baf4…0403 embedded .initrd a93d2a53…0ae831 both match claims verbatim extractor byte-identical objcopy + truncated rc1 cleaned prior build/test-tmp (serial logs /tmp/opencode/b03v1/prior-serial-logs.tgz disk52G→59G) ONE fresh gate python3 test/uefi-install.py --bootloader systemd-boot exit0 attempt1: B03 ISO…2d63baf4… a93d2a53… ESP UKI sha==ISO sha B03 PASS installed /boot/initramfs-linux.img==embedded .initrd==a93d2a53… PASS live install…(systemd-boot)+recovery PASS in-guest serial all three B03 installer lines 0 skipped artifacts bulba-uefi-test-v8_o2biy tree still only 2 scoped files modified.
Issues: none
