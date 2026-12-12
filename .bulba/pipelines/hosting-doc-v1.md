# hosting-doc v1 — claims against code tests tampering

ISSUE: docs/HOSTING.md:67 "download count 0 each" stale. Fresh curl api v0.2.0 HTTP200 bulbaos.iso 1636366336 download_count=1, bulbaos-uefi.iso 1824927744 download_count=0. Sizes match; count claim doesn't. Remove count or update; volatile external state drifts again.

Agent: v1
Status: ISSUES
Evidence: curl api v0.2.0 HTTP200 sizes 2/2 match HOSTING:71-72 + state.md:28-31 (1636366336/1824927744), counts iso=1 uefi=0 vs doc:67 "0 each" (1 mismatch). HEAD-check 7 unique §3 URLs 6x200 1x301 (about-storage-and-bandwidth-usage → billing/concepts/product-billing/git-lfs); releases URL once lines52-53. Python numeric-source 30 digit-bearing table rows 0 unsourced (§3 8/8 §4 5/5 §5 4/4 §6 5/5 tags). Client contract vs HEAD repo.rs :275 16MiB cap :276 verify :242-250 verify_signature (no-op without pubkey) :340-363 download :357 whole-RAM read_url_limited :358-361 BLAKE3+size :289-294 recipe mandatory+cap+verify :385 download_recipe :459/:516 write_signed HEAD bulb.rs:23 CLI help — all exact HEAD (worktree repo.rs dirty shifts +3; verified HEAD per scope). Git HOSTING tracked 170 lines commit 4b0ca0a diff HEAD empty (already committed), diff '*test*' empty 0 test files that commit.
Issues: 1. HOSTING.md:67 download-count contradicted (iso count=1 not 0). Fix line; sizes/decision unaffected.
