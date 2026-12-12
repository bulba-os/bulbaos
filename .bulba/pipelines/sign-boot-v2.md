# sign-boot v2 — behaviour under missing keys unsigned fallback release mode

Findings:
1. Scope: git HEAD mkiso-uefi still old silent-skip (UKI only, bulba-boot never signed). Probes ran working-tree i1 candidate; PASS applies to diff pending commit, not HEAD alone.
2. Stated rule matches code: mkiso-uefi:23-29 SIGN_EFI=1 iff [ -f "$ROOT/keys/db.key" ], command -v sbsign+sbverify exits 1. No release signal: no $1/$@, no release env/flag (only ISO_STAGE:6 ISO_OUT:7; "release" comment:21 cargo --release:17). Hardcoded $ROOT/keys ignoring BULBA_KEYS (sign-secureboot:8) fails closed as claimed.
3. All failure modes exit1 before ESP (:51) ISO (:60): missing sbsign, missing sbverify (:27), failing sbsign (sign:162→mkiso:42), db.key present db.pem absent (sign:35-36 require_keys→:42), failing sbverify (sign:153→:42), empty db.key (sign:36 -s). Missing-tool before ukify (:35). Pre-existing ISO_OUT sentinel byte-identical, no "built" claim (:66 success only) — non-deletion confirmed not falsely claimed.
4. No accumulation: strip loop sign:151-159 (sbattach cap64) + exact-one :139-141. Re-sign x3 copy stayed 1; fakeroot mkiso x2 bulba-boot+UKI exactly1 cert-verified.
5. Keys-absent dev not silent: mkiso:47-49 warns stderr exit0 proceeds ESP/ISO unsigned 0 sigs (fakeroot db.key removed copy only).
6. Risk confirmed real: test:69 throwaway BULBA_KEYS (1-day cert :44), :99-100 default mode x2, sign:416 hardcodes $ROOT/boot/... no redirect — real artifact re-signed throwaway, no restore. Did NOT run test (mutates real artifact, read-only); mechanism verified reading 187 lines. Current real artifact unchanged probes: 1 sig CN=BulbaOS db cert OK.
7. No tampering git diff HEAD -- test/ empty. Unrelated concurrent split-systemd +1 appeared 01:44 not touched.

Agent: v2
Status: PASS
Evidence: Probe1 real scripts /tmp PATH tricks 28 pass/0 fail/0 skipped — missing sbsign/sbverify exit1 no-ESP sentinel unchanged, failing sbsign exit1, db.pem absent exit1, failing sbverify exit1, re-sign x3 count1 verify cert OK. Probe2 fakeroot copies stubbed ukify/mkfs/mmd/mcopy/xorriso 14 pass/0/0 — signed x2 exit0 exactly1 sig cert OK ESP+ISO only after signing; keys-absent exit0 stderr warning x1 (0 stdout) 0 sigs xorriso invoked. Empty db.key exit1 no ESP/ISO. sh -n OK. test/secureboot.sh not re-run by design (see finding6). Skipped 0.
Issues: none
