# recipes-wave v1 — claims against code tests tampering

- recipe.rs:461-470 (HEAD) let raw_rel=path.components().skip(strip as usize).collect() computes stripped path validates rel then entry.unpack_in(dst)? ignores rel unpacks full archive path Empirically reproduced bulb-dev build recipes/jq exit1 ./configure: No such file or directory configure actually .../src/jq-1.7.1/configure All12 new recipes correctly extract=false+bsdtar --strip-components1 prepare unaffected Fix extract() now working tree (uncommitted other agent) not counted for/against wave.
- INDEX.toml cross-check (script all55) 0 name/version/license mismatches recipe.toml sorted no dupes dirs=index entries Counts55=9 official+46 community README updated43→55 9/46 check-phase count48 matches recipe scan.
- BLAKE3 downloaded all12 tarballs /tmp/v1src recipe URLs bulb-dev hash recompute12/12 match pins sizes23K–2.7MB all HTTPS none>50MB.
- SPDX spot-checks(4) pv docs/COPYING GPLv3+README "GPLv3+: ...either version3...or (at your option) any later version"=GPL-3.0-or-later ✓ entr LICENSE ISC-style ✓ dos2unix COPYING.txt two-clause BSD=BSD-2-Clause ✓ detox BSD-3-Clause confirmed upstream GitHub LICENSE (3 conditions) pinned SourceForge tarball omits LICENSE file own headers reference upstream packaging gap SPDX value correct.
- Builds bulb-dev build (sandbox default /tmp out/cache) pv PASS→pv-1.9.27-r1-x86_64.bulb+SBOM+lock screen PASS→screen-5.0.1-r1-x86_64.bulb+SBOM+lock Host smoke pv --version exit0 ("pv1.9.27") screen manifest usr/bin/screen symlink→screen-5.0.1 (tar payload only real binary installer recreates symlinks manifest pkg.rs:699-701) recreated symlink --version exit0 ("Screen version5.0.1").
- Validate-all bulb-dev validate loop pass55 fail0.
- Tamper/scope during verification manager committed wave (c13664a) git diff 4f0d05c..HEAD -- recipes/ exactly14 files (12 new recipe.toml+INDEX.toml+README.md) working tree clean recipes/ Unrelated de/ overlay/ docs/ROADMAP.md changes outside recipes partition.

Agent: v1
Status: PASS
Evidence: INDEX script cross-check0/55 mismatches55=9+46 sorted BLAKE3 recompute12/12 match sizes23K-2.7MB<50MB all HTTPS validate55 pass/0 fail pv build PASS+smoke exit0 screen build PASS+manifest symlink+smoke exit0 jq build exit1 ./configure missing (extract bug reproduced) SPDX4/4 confirmed (detox via upstream repo tarball omits LICENSE) recipes diff vs4f0d05c exactly14 scoped files.
Issues: none
