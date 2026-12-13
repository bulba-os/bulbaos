# mode-pin-handoff v2 — behaviour under GOP mode mismatch EDID preferred differs

GOP pin logic.rs:139-156 main.rs:123-129:
- No modes capped pass+uncapped pass both return None caller skips set_mode re-reads current_mode_info() (main:129) draws logo firmware current mode Fallback intact.
- Single mode Some(0) (test tests/logic.rs:139) equals current no set_mode call (main:125).
- >4K-only cap per-dimension (width>3840||height>2160 skipped logic:144) second uncapped pass picks largest overall test passes Ties first wins (strict> logic:148).
- set_mode failure ignored let _= (main:126) dimensions re-read actual current mode main:129 logo draws real mode not target Claim holds.
pick_initial_mode udev.rs:262-305 caller1495-1523:
- Saved valid wins exact (udev:268-271) saved invalid never reaches pure function stale target caller resolves via ipc::find_mode (ipc:242-264 same size nearest within1500mHz) None falls through current/preferred scale1.0 (udev:1524-1527) Pure-function stale branch also tested (udev:2697-2701).
- Multi-refresh same size exact-spec first (udev:274) else progressive-beats-interlaced then highest refresh earliest tie (udev:282-293) 50kHz unmatched current picks75kHz progressive over120kHz interlaced (udev:2682-2685).
- CRTC valid get_crtc(crtc).ok().and_then(|info|info.mode()) (udev:1504-1509) Verified drm-0.14.1 source (control/mod.rs:246-249) mode_valid==0 converts None QEMU case correctly falls fb0 branch (udev:1510-1517) refresh-0 sentinel.
- Refresh-0 sentinel exact match fails against real EDID refreshes size branch picks highest progressive refresh fb0 size Code-read (50kHz test proxies branch no explicit refresh-0 test).
- fb0 absent/malformed current_framebuffer_size() returns None (udev:320-323)→preferred (udev:299-304).
- fb0 reports0,0 parse_virtual_size no positivity check (udev:308-311) yielding0x0@0 current spec no advertised mode matches size falls through clamped preferred No zero-size modeset (caller guards connector.modes().get(mode_id) udev:1530) Handled→preferred code-read only (no0,0 test).
- Current size not advertised at all→preferred (tested udev:2693-2696).
M07 pending_finish splash.rs:270-345 udev.rs:2196-2241,2483-2529 shell/xdg.rs:46-74:
- Map only pends new_toplevel (xdg:64)→udev:418-422→splash:293-300 Poll path likewise only pends first_mapped/done-file (splash:327-336) Finish requires has_rendered&&has_client_elements after frame queues (udev:2237-2240) splash drawn under frame (udev:2396-2409 client test udev:2487-2492) Holds.
- Mapped-then-destroyed before first frame pending NOT cleared toplevel_destroyed (xdg:71-74) touches only workspace_windows pending_finish cleared only finish() (splash:273) no splash destroy hook Effect safe-direction splash stays up until next real client frame presents stale pending cannot produce premature bare frame only ends splash on that next presented frame X11 first clients covered via Space poll (shell/x11.rs:83 maps into Space udev:2197).
- Done-file race done file sets pending only (splash:331-335) splash keeps rendering (udev:2199-2212) exits after first rendered+queued client frame Tested splash:482-489.
- Timeout interaction update_state returns first_mapped/done-file branches (splash:327-336) before60s branch (:338-344) while pending "no client mapped" warning suppressed rendering continues indefinitely TIMEOUT log-only by design (splash:30-32,309-310) is_active() stays true Behaviour claim (keeps rendering splash past60s) holds only log line lost pending case No clock injection branch code-read only.
- Note finish comp-global (splash:284 takes no output) one output's client frame ends splash all outputs Pre-existing global semantics strictly later than old map-time finish.
Black-segment honesty Report (mode-pin-i1.md:6) states segment2 pre-comp kernel→comp gap constant1280x800 "not improved here…no black-gap improvement claimed" (3.76s before vs9.04s after2 under load) No code comment claims gap removal main:112 "no stage re-modesets" comment mode-continuity rationale literally overstated against report's own disclosed risks (fb0 max-refresh may refresh-modeset initialize_output still atomic-commits udev:1615) but report discloses both Segment2 timing sits before first compositor surface outside GOP-pin/pick_initial_mode reach Honest.

Agent: v2
Status: PASS
Evidence: Fresh runs cargo test --test logic gop_pin (bulba-boot)→2 passed8 filtered cargo test initial_pick (bulba-comp)→3 passed37 filtered cargo test virtual_size→1 passed cargo test splash::→9 passed31 filtered First comp attempt fresh/tmp target failed ENOSPC (tmpfs100% full) reran successfully against existing on-disk de/target cache drm mode_valid=0→None verified reading drm-0.14.1 src/control/mod.rs:246-249 Code-read only (no fresh test) GOP no-mode fallback set_mode failure path refresh-0 sentinel branch fb0 0,0→preferred timeout-keeps-rendering.
Issues: none
