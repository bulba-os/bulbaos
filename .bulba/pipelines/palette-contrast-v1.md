# palette-contrast v1 (retry) — claims against code tests tampering

No blocking findings de/bulba-palette/src/main.rs (clean vs HEAD palette change commit75a7f45):
- relative_luminance main:49-59 matches WCAG2.x sRGB exactly 0.03928 threshold /12.92 ((v+0.055)/1.055)^2.4 coefficients0.2126/0.7152/0.0722 Independent Python recompute white L=1.0000000000 black0.0000000000 red0.2126000000 Test table recomputed3.949440 (claimed3.9494)5.317210 (5.3172)10.741371 (10.7414)2.100291 (2.1003).
- contrast_ratio main:61-65 sorts hi/lo symmetry structural test asserts both orders8 pairs Python symmetry True.
- clamp_for_contrast main:137-170 keeps h+s (hsl_to_rgb(h,s,pass)) searches both directions[0.0,1.0]24 iterations picks smaller |pass−l| Test main:556-589 asserts ratio>=4.5<4.6 deltaE<30 below white delta gray saturation preserved hue shift<5.
- ensure_contrast main:172-200 clamps worst background len+1 rounds rechecks all backgrounds then best-extreme guard main:188-199.
- Application points after accent selection make_dark main:320-322 (fg bg/panel/panel2 4.5 muted3.0 accent3.0) make_light main:354-361 (same accent darkening main:356-360 before clamping).
- Monochrome choose_accent untouched diff fallback main:273-275 test main:604-616 asserts fallback AA contract orange hue<5 both sections.
- Output contract emitted file exactly [dark] [light] 7 keys each 6-hex values consumer expects6 hex without # (valid_hex bulba-shell/src/main.rs:1178-1215 contract comment:1259-1261) format! blocks unchanged diff.
- Determinism only fs/PathBuf/image imports no rand/time two runs same wallpaper byte-identical (cmp).
- Tamper 75a7f45^..75a7f45 removed only3 lines (old fg/muted assignments) original3 tests unchanged 6 new tests real asserts.
Minor claim drift non-blocking report cites choose_accent fallback main:265-267 it is main:273-275.

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-palette9 passed0 failed0 ignored cargo clippy -q -p bulba-palette --all-targets exit0 no warnings rustfmt --edition2021 --check exit0 Binary run overlay/usr/share/backgrounds/bulbaos.png dark bg010307 accent ffa62b18.44/17.01/17.80/3.65/10.56 light bg e1e6e9 accent c0700015.01/16.98/13.82/3.00/3.00 independent Python WCAG recompute matching report table rounding two runs cmp identical.
Issues: none
