# recovery-environment v2 — behaviour under locked root wrong password normal UKI unaffected

- No failure-path break. gate.sh:14 ignores INT/QUIT before prompt:60 (runtime SIGINT+SIGQUIT at prompt then correct password unlocked).
- Wrong-password exhaustion loop:57-83 counts EOF/read-failure failure (:60-63) prints attempt1/3,2/3,3/3 then "authentication exhausted; no shell offered"+exit1 (:82-83). Fixture 3 wrong→exit1 no unlocked no bulba-recovery#.
- Locked/no-credential fail-closed wheel_hashes (:41-43) only $6$ hashes (locked !/!$6$ filtered) empty→exit1 no-password message before prompt (:51-54). Fixtures locked-only wheel missing wheel group empty wheel members.
- yescrypt fail-closed $y$ hashes match neither :41-43 nor verify() (:18-19) yescrypt-only exit1 no match attempt yescrypt+valid-$6$ wrong still exhausts. Note exit-1 message "no wheel user password is set" unsupported-hash case too wording conflation fail-closed both shipped creators force SHA512 (bulba-install:480 oobe-apply/main:147) gate header (:3-5) discloses $6$-only.
- Malformed tolerated garbage/blank/colon-only group+shadow lines before valid wheel entry → wrong attempt1/3 then correct unlocked. Missing group/shadow→exit1 no shell. Empty-salt $6$$… verify() rejects (:23) exhausted exit1.
- Positive control shipped busybox mkpasswd $6$rounds=5000$… wheel hash unlocked salt-extraction (:21-24) rounds= format chpasswd -c SHA512 -s100000 handled same binary shipped target rootfs.
- Root stays locked bulba-install:484 passwd -l root after both OOBE+password branches (:475-484) drop-in 10-bulba-gate.conf:5-7 only clears ExecStart points gate (0 passwd/usermod/chpasswd gate/drop-in). Fixture root's own correct $6$ ×3 (root not wheel)→exhausted exit1.
- Pre-OOBE disclosed design OOBE installs lock wheel user (usermod -L :476 no chpasswd) gate fails closed "complete first-boot setup, then retry" (:52 disclosed:7-9) locked-wheel fixture reproduces exactly.
- Password hygiene stdin only (printf %s "$2"|mkpasswd … -P0 :24 argv only salt) read -s (:60) unset pw (:73) echo lines static (:52,62,75,79,82). Fixture outputs + /proc/<pid>/cmdline at prompt none entered tokens.
- Normal UKI unaffected git diff build-uki 7 changed lines 0 non-comment live/installed/recovery cmdlines (:107-117) build_one calls (:160-165) untouched.

Agent: v2
Status: PASS
Evidence: python3 /tmp/opencode/gate-v2-verify/harness.py (sed-copied gate /tmp only fixture group/shadow shipped buildroot busybox mkpasswd shim real /etc never touched) SUMMARY pass20 fail0 rc0 cases wrong3×3 rounds= positive control locked-only no-wheel wheel-empty yescrypt-only yescrypt+valid wrong3×3 malformed-then-unlock root-password-rejected EOF missing-files empty-salt INT/QUIT-ignored cmdline-clean passwords-absent-all-outputs bash -n gate OK Serial artifact bulba-uefi-test-xvfcktoj/recovery.serial.log harness-password0 wrong-token0 prompt2 failure(1/3)1 unlocked1 uid=0(root)1 build-uki diff7 changed0 non-comment Greps installer passwd -l root×1 gate/drop-in passwd|usermod|chpasswd word-boundary calls0.
Issues: none
