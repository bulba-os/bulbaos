# sleep-delay-fix v1 — claims against code tests tampering

No findings. write_delay shared apply/apply-delay writes zz-bulba-local.conf removes 99-bulba-local.conf every call (bulba-sleep:34-42,59,63); effective_delay merges drop-ins LC_ALL=C last wins fallback local HIBERNATE_DELAY (:46-54); status quirk=none no quirk (:21-22,79); hook pre calls apply-delay both systemd suspend pre + legacy pre styles (99-bulba:5-13). Independent probes temp copies confirmed disclosed edges: empty HibernateDelaySec= unset, filename-with-space ignored, hook post exit0 log correct, report computes, bogus subcommand exit2. No repo test touched.

Agent: v1
Status: PASS
Evidence: git diff HEAD --name-only bulba-sleep+99-bulba+sleep.conf.d → exactly 2 scoped files; git diff HEAD sleep.conf.d empty shipped untouched; git diff '*test*' empty no weakened/skipped/deleted. sh /tmp/opencode/f25-test.sh RESULT 16 PASS/0 FAIL exit0 0 skipped. Same harness HEAD copies /tmp/opencode/v1-oldrepo RESULT 2 PASS/14 FAIL exit1 regression-sensitive matches claim. bash -n/sh -n both OK. shellcheck current 2xSC1090 (bulba-sleep:8,18) HEAD baseline identical no new codes. Fixture copies-only sed /tmp/opencode/f25-root only (f25-test.sh:17-35) real never executed. Worktree unrelated dirty outside scoped diff not assessed.
Issues: none
