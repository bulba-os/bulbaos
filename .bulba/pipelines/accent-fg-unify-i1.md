# accent-fg-unify i1 (general) — implementer report

Implemented de/bulba-shell/src/main.rs only accent_fg_color parses accent computes WCAG relative luminance picks black when contrast_ratio(black,accent)>=contrast_ratio(white,accent) else white Added small pure helpers relative_luminance+contrast_ratio beside it Test accent_fg_follows_luminance replaced accent_fg_picks_best_contrast requested table plus767676 boundary assertion (both ratios compared black wins0.08)757575 flipping back white.
Commands de cargo test -p bulba-shell7 passed0 failed0 ignored (7 baseline count preserved new table test included) cargo fmt -p bulba-shell -- --check exit0.
Agent: i1
Status: PASS
Evidence: cargo test -p bulba-shell7 passed0 failed0 ignored cargo fmt --check exit0 Ratio table (black vs white) #ffa62b10.74/1.96→black #ff8a008.89/2.36→black (was white2.36:1) #0000001.00/21.00→white #ffffff21.00/1.00→black #3f3f482.02/10.42→white #7676764.62/4.54→black (crossover both compared) #7575754.56/4.61→white.
Report Files de/bulba-shell/src/main.rs (accent_fg_color fn+tests region only) No git ops Other shell behavior untouched Remaining inconsistency bulba-center/bulba-installer outside partition.
Risks: none shell behavior outside accent fg center/installer still own luminance rule (out partition) three consumers remain divergent until their angles land.
