# comp-primary-panic v2 — behaviour under secondary GPU failure missing device

Findings (udev.rs diff +42/-4 only file de/bulba-comp/):
- Primary-fail continues no panic: :400-410 logs Failed to initialize primary instead two removed expects, secondary loop :413-424 unchanged (skips primary_device_id only) Skipping device... per failure. Secondary success initializes after primary failure.
- Empty-backends panic-free: device_added inserts backends only :972-991 after allocator gate :921-940 (PrimaryGpuMissing no renderer), so :444-448 is_empty return before unwraps :479/:488. Clean return drops state/event_loop no dispatch (loop :615), outputs connector_connected:1105 + idle callbacks :1199-1201 never reach clients no ghost. Socket state.rs:722 dropped; bulba-session scans -S sockets (:40-46) stale ≠ live.
- Renderer fallback shadow sound: first :429-438 is_ok only. Shadow :444-471 keeps if resolvable else find_map inserted backends render_node single_renderer ok (:456-460), else logs returns (:467-470) not panic :479/488. Primary-fail consistent device_added: backend inserted render_node=Some(r) only after add_node(r) ok (:906-910), None backend only allocator fallback requiring existing backend node in gpus; internal unwraps :952-953,:1010-1015 resolve. :472 writes shadow backend_data.primary_gpu read dmabuf_imported:180-185 early_import:212 syncobj:563-576 render_surface:1592-1602. find_map HashMap nondeterministic multiple secondaries, any pick verified-resolvable renderer + logged (:461-464), not panic/hang.
- No hang: no new loops/waits; clean return exits, bulba-session:33 kill-0 death retry TRIES=30 :31. Panic(101) vs clean indistinguishable script.
- Cold-boot race honestly unchanged: no VT/DRM-master takeover, no retry device_added, primary-first :388-398 untouched, bulba-session no diff HEAD. Comment :439-443 ponytail blind relaunch matches bulba-session:28-29.
- Stale primary_gpu honestly untouched disclosed: :530 default feedback original primary dev_id but formats fallback renderer, :548-557 original primary get_surface_dmabuf_feedback :788 single_renderer.ok()? None when primary failed → per-surface None. No panic, clients default feedback naming failed device new fallback path. Matches partition exclusion r9 task6.
- Residual pre-existing panics outside scope not worsened: selection expect/unwrap :243-261 (Invalid drm path, No GPU!) panic before init same relaunch. Claim scoped former :400-405 accurate.
- No tampering: diff only udev.rs, no test files task diff.

Agent: v2
Status: PASS
Evidence: df avail 58G (>18G) reran cargo test -p bulba-comp --release EXIT:0 lib 4 passed/0 failed/0 ignored main0 doc0; 1 pre-existing dead_code DeviceAddError::NoRenderNode udev:776 no errors. git diff read full traced device_added:856-996 connector_connected bulba-session (no diff HEAD). No new udev tests (existing 4 ipc/input_handler), fallback compile-verified only disclosed.
Issues: 1. Disclosed out-of-scope residual non-blocking: stale local primary_gpu dmabuf feedback udev:530,551 advertises failed primary when fallback succeeds; fix r9 task6 partition.
