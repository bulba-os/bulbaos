# timedated-pack fix2 reverify v1 — claims against code tests tampering

Findings none. split-systemd.sh:47 systemd-hostnamed inside pack core (36-66); :60-63 timedate1/hostname1 companions same pack.

Agent: v1
Status: PASS
Evidence: git diff HEAD split-systemd.sh 1 file 12+/2- hostnamed :47 plus pre-disclosed companions; bash -n exit0 sh -n exit0; grep systemd-hostnamed 1 hit :47; stub fixture ROOT=buildroot/output/target OUT=/tmp/opencode/v1-verify3/out TOOL=stub sh script exit0 9 TOOLCALL; check.sh pass6 fail0 skipped0 (hostnamed-binary timedated-binary hostname1-service/conf timedate1-service/conf cmp-identical real target); real target sha256 systemd-hostnamed before=after 8f453c03…ff0 unchanged.
Issues: none
