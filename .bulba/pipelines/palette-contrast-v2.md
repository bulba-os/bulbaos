# palette-contrast v2 (retry) — behaviour under monochrome vivid invalid input

No behavioural break found angle monochrome/vivid/invalid/no-op/border/light accent/determinism:
- Monochrome (/tmp/wp-mono.png) fallback orange survives clamp dark accent ffa62b exact light accent cb7500 hue delta vs orange0.23°.
- Vivid extremes (pure red/pure blue) own hue deltas after clamp0.0° both sections (red chosen ff5959→light ff2c2c both hue0° blue 5959ff unchanged) Contrasts stay ≥3:1.
- Invalid/missing wallpaper (main:391 image::open(&wallpaper)?) invalid PNG+missing path both exit1 Error: Decoding(...)/Error: IoError(...) stderr byte-identical across runs0 panic lines no output file written.
- No-op already compliant main:138-140 returns fg unchanged unit test clamp_is_a_noop_when_contrast_is_enough passes exact tuple equality runtime red-dark accent (ff5959 5.38:1)+blue accents emitted unchanged.
- Border not clamped main:314+353 compute border never passed ensure_contrast/clamp_for_contrast de/bulba-shell/src/main.rs:1280 exposes @borders every use SHELL_CSS border stroke (border:1px solid @borders border-right) never text colour/indicator fill.
- Light accent darkening real shipped wallpaper (overlay/usr/share/backgrounds/bulbaos.png) [light] bg=e1e6e9 accent=c07000 3.00:1 previously ffa62b 1.55:1 Consumer observation not contract failure stated3:1 target c07000 as text light panel f1f3f5=3.40:1 accent_fg (white luminance120.9<165) on c07000=3.78:1 both below4.5 normal-text AA → residual noted for next contrast pass (accent text usage on light). 
- Determinism two runs cmp identical mono red blue light shipped wallpaper.

Agent: v2
Status: PASS
Evidence: cargo build -p bulba-palette --offline CARGO_TARGET_DIR=/tmp/bulba-verify-target ok cargo test -p bulba-palette --offline9 passed0 failed0 ignored (3 pre-existing+6 new) binary runs5 wallpapers exit0 5/5 two-run cmp identical invalid+missing input2/2 exit1 stderr deterministic0 panics no output file computed emitted palettes accent/bg3.00–8.04 muted/bg3.00–3.61 fg/bg8.70–18.56 hue deltas0.0–0.23°.
Issues: none
