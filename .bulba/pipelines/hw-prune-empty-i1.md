# hw-prune-empty i1 (general) — implementer report

Fixed overlay/usr/bin/bulba-hw-prune (only repo file touched) empty/unknown GPU or Wi-Fi detection keeps every firmware dir logs kept all (unknown hardware) stderr explicit values (none virtio amd intel realtek…) prune as before Also fixed singular fallback hwdetect empty gpus=/wifis= not silently converted gpu=none/wifi=none (${gpus-${gpu-}} instead :-).
Agent: i1
Status: PASS
Evidence: bash -n+sh -n OK Fixture harness /tmp/opencode/hw-prune-test.sh (real script own --root no copy/env override)19 cases pass=287 fail=0 Matrix gpus="" keeps all PASS intel keeps i915/xe PASS none prunes all GPU PASS wifis="" keeps all PASS none prunes all wifi PASS intel keeps iwlwifi PASS amd keeps amdgpu/radeon PASS Shellcheck only pre-existing SC1090/SC2115 warnings No git ops.
Report Discrepancy requested matrix line "amd prunes intel+nvidia" does not match pre-fix code Non-matching GPU vendors deleted only none/virtio/empty (hw-gaps-v2.md pre-existing safe waste) amd present i915/xe/nvidia kept Per "explicit known lists keep current pruning semantics" preserved making matrix authoritative 4-line change same loop if wanted Verified hwdetect-style gpus=+gpu=none keeps all (2 log lines) explicit gpus=none prunes all Risk log repeats twice when both GPU+Wi-Fi unknown acceptable/noisy only install.
