# Boot splash

## Current state

The boot chain is silent and reaches the desktop without text:

1. `bulba-boot` (our UEFI loader) draws a black screen and auto-boots after 1.2 s.
2. Kernel runs with `quiet loglevel=0 splash systemd.show_status=0`.
3. Plymouth starts on the active VT (`boot-tty=/dev/tty1`, `plymouth.ignore-serial-consoles`).
4. Plymouth quits when `graphical.target` is reached.

## Why the logo and progress bar are not visible

Plymouth is running and healthy, but its DRM renderer does not paint:

- `journalctl -u plymouth-start` shows the theme loading and
  `Adding displays for 1 heads ... pixel display added 1280x800`.
- Plymouth switches the display to 1280x800, then the framebuffer stays
  uniformly black. Screenshots sampled over several seconds contain exactly
  one colour: `#000000`.
- Switching to the built-in `spinner` theme produces the same black frame,
  so the theme assets are not the cause.
- Changing the compiled background colour (`-Dbackground-color=0x102030`) does
  not change the captured frame either, so the renderer never presents a frame.
- With `-Dtracing=true`, Plymouth's debug output appears on the VT as text,
  which means it owns the VT — only pixel presentation fails.

Conclusion: Plymouth's DRM/GBM renderer path does not work in this image
(QEMU virtio-gpu; untested on hardware). The fault is below the theme.

## Next step: own splash renderer

The compositor already proves that our own code can take DRM and present
frames in this environment (`bulba-comp` brings up `Virtual-1 1280×800`).
The splash should therefore be ours, not Plymouth:

- new crate `de/bulba-splash` (root, no session needed at boot);
- open `/dev/dri/card0`, create a dumb buffer, `drmModeSetCrtc` with the
  preferred mode, blit a pre-rendered XRGB image (logo) and animate a progress
  bar by rewriting the buffer and calling `drmModeDirtyFB`;
- progress source: `systemctl list-jobs` count (finished/total), polled every
  50 ms;
- exit on `bulba-session` start, or after a 15 s cap;
- systemd unit ordered `After=systemd-udev-settle.service`, `Before=graphical.target`.

Plymouth stays in the image as a fallback for hardware where it works.

## bulba-splash implementation status

`de/bulba-splash` exists: it opens `/dev/dri/card0`, picks the connected
connector's preferred mode, creates a dumb buffer (XRGB8888, pitch 5120 =
1280x4), decodes the embedded `assets/boot-splash.bmp` (unit test renders the
frame to `/tmp/bulba-splash-frame.ppm` and matches the asset), draws the logo
and an animated bar, and exits when a Wayland socket appears or after 20 s.

Observed on QEMU virtio-gpu (OVMF, 1280x800):

- `set_crtc` succeeds, pitch is correct, frames are written;
- the captured display stays uniform black — the same symptom as Plymouth.

So in this VM the scanout path does not present frames written through a dumb
buffer, even though the compositor (GBM/EGL) does present. Next attempt should
reuse the compositor's renderer: start `bulba-comp` early with a splash window
and hand the session over when ready, instead of writing DRM directly.

The framebuffer depth was `24` with 32 bpp; `add_framebuffer(&buf, 32, 32)`
returns `EINVAL` on this driver.

## 2026-11-30 findings

- The framebuffer is scanned (screen changes when the splash sets the CRTC), but
  pixels written through the dumb-buffer mapping never appear, on both
  `virtio-vga` and `std` VGA. Plymouth fails identically, so it is not our theme
  or our blitting code: the decoded frame is verified by a unit test.
- Keeping the framebuffer alive after exit (`mem::forget`) does not help.
- `drmModeDirtyFB` on the whole frame does not help.
- The live image therefore ships with the splash unit installed but not enabled,
  so the boot shows the loader's logo band instead of a black takeover.

Next: instrument the write path (kmsg dump of the first pixels read back from the
mapping) to separate "memory not written" from "scanout not refreshed".
