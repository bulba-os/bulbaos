# hosting-doc i1 — implementer report

Created docs/HOSTING.md (170 lines, new file only; no code/config edited). Disk guard df 21G avail (>15G). Branch develop.

Commands: curl -s api.github.com/repos/bulba-os/bulbaos/releases/tags/v0.2.0 → HTTP 200; bulbaos-uefi.iso 1824927744, bulbaos.iso 1636366336, downloads 0. Sizes match .bulba/state.md:28-31 exactly (2/2). Docs URL check (7 URLs): 6x HTTP 200, about-storage-and-bandwidth-usage 301. All present in doc. Python source check: 30 numeric lines; every table row carrying a limit now has in-row source (URL, state.md:28-31, repo.rs:NNN, or (r22 estimate)). 6 prose lines restate numbers with §3/§6 cross-ref. git status docs/HOSTING.md → ?? only from this task (tree dirty 26 files other work untouched). aft_inspect scoped refused broad root; skipped no diagnostics claim.

Agent: i1
Status: PASS
Evidence: df 21G avail; curl API 200 sizes == state (2/2); 7 URLs verified (6x200,1x301); numeric-source check 30 lines 0 unsourced table rows; git status only docs/HOSTING.md new from task; aft_inspect skipped refusal.
Report: docs/HOSTING.md created 170 lines: decision matrix (ISOs→Releases; .bulb→own static HTTPS; recipes→git; indexes same origin; debug symbols short-retention prefix; LFS never), GitHub limits table source URLs, repo-server contract (index.json 16MiB cap repo.rs:275, .sig verify, whole-RAM BLAKE3 download, recipes.json, publish files-then-index), growth 100 pkgs×10 versions r22 scenarios, triggers (ISO ≥1.9GiB, 16MiB shard, >500MiB streaming, AUP, egress >80%), org-tier verification, Q02/Q03/Q04 follow-ons TASKS:357-359. Open: canonical recipes DECISION NEEDED both options (r22 lean bulba-os/recipes canonical but §1 both identical drift risk unresolved); org tier assumed Free-for-org pending billing check. Risks dirty tree untouched; Q02/Q03/Q04 documented only not done.
