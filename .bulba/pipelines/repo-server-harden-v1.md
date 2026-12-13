# repo-server-harden v1 (retry) — claims against code tests tampering

- publish.sh:221-227 key-inside-root check before first mkdir -p "$parent" Probe key <repo-root>/keys/k refuses ("signing key is inside repo-root") repo tree unchanged no <channel>/ dir created.
- :204,221-222 realpath preflight realpath -m nonexistent path exit0 creates nothing publish into not-yet-existing repo-root succeeds.
- :315 owner pid written <lock>/pid Observed mid-publish pid file exists equals publisher pid.
- :265-278 second publisher refused holder pid+lock age ("held by running pid N (age 2s)").
- :299-308 dead holder prints "stale publish lock" "holder pid N is not running" --break-lock <same arguments> hint rm -rf -- <lock> <staging...> line Evaluated printed rm -rf line verbatim removed lock+staging next publish succeeded.
- :285-298 --break-lock re-reads pid re-checks kill -0 immediately before removal Own SIGKILL probe refuses while holder alive (lock survives) after SIGKILL removes only lock+.<arch>.tmp.* planted .<arch>.old.9999 survived identical content still blocked publish by design Pid-less lock refused survived.
- :167-201 probe --dry-run --break-lock exits0 zero writes (lock+staging intact tree listing identical).
- README:45-46,67-72,102-146 usage pid file refusals row --break-lock recovery pid-less lock "never touches .old" "before anything is written" all match observed behavior.
- Tamper commit16e8cbf only removed old lock refusal old cd-based key resolution early mkdir stale doc lines index generation 128-hex sig check atomic swap/rollback refusal paths untouched Working tree identical16e8cbf server/repo/ suite script predates commit (mtime11:13 vs commit18:26) not edited.
- Residual risk not issue single-owner deployment kill -0 EPERM another user's process cross-user publisher reads dead --break-lock could evict live lock.

Agent: v1
Status: PASS
Evidence: bash -n publish.sh OK shellcheck exit0 /tmp/opencode/repo-server-test/run.sh fresh T=/tmp/opencode/repo-server-test.J5dVP5 pass=88 fail=0 skipped=0 own probe /tmp/opencode/v1-probe.sh T=/tmp/opencode/v1-probe.2rP3M3 pass=62 fail=0 diff review16e8cbf no test changes no weakening index/sig/atomic/refusal paths.
Issues: none
