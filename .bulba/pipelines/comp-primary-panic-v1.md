# comp-primary-panic v1 — claims against code tests tampering

Findings none blocking (all verified code):
1. udev.rs:400-410 two primary .expect() gone. Primary DrmNode::from_dev_id(...).map_err(DeviceAddError::DrmNode).and_then(device_added) error log byte-identical construction secondary :418-423 (log wording only). git diff HEAD only these + guard block changed.
2. :444-448 backends-empty sound: device_added inserts backends only :972-991 after every ? return (DeviceOpen:865 DrmDevice:870 GbmDevice:871 PrimaryGpuMissing:940), empty = nothing initialized. Return precedes primary_gpu assignment + downstream unwraps.
3. :479,488 unwrap single_renderer(&renderer_node) unreachable: every non-returning shadow branch (:449-465) requires is_ok(), empty/no-renderer return :448/:470. No mutation check→unwrap.
4. :429-471 shadow sound reading: original selection untouched (:429-438); shadow keeps resolves, else backend render_node filtered single_renderer.is_ok() (:456-465), else returns. Intended primary-fail+one-secondary deterministic; multiple survivors HashMap order any usable arbitrary. Compile+read only needs HW/QEMU boot.
5. :400-424 primary-first unchanged: primary before secondary loop, primary_device_id skip :412-416 untouched diff.
6. bulba-session:33 retry kill -0 liveness not exit code; clean return run_udev exits main.rs:48 death detected relaunched (:36-38) exactly panic exit. Same precedent session-init return udev:232-237.
7. Tampering: git diff HEAD --name-only de/bulba-comp/ only udev.rs (42/4 matches claim); no test changed/weakened/skipped. No new regression test (disclosed; no seam live seat/session), behavior compile+reading parent scope.

Agent: v1
Status: PASS
Evidence: df de/ before 67G free (>18G) after 69G; cargo test -p bulba-comp --release 4 passed/0 failed/0 ignored lib, main0 doc0 EXIT:0, 1 dead_code NoRenderNode udev:776; git diff HEAD --numstat udev.rs 42+/4-.
Issues: none
