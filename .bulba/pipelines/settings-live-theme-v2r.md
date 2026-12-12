# settings-live-theme reverify v2 — behaviour under light mode restart persistence

- GIR Adw-1.gir:13543 ForceLight "Always use light appearance"; :13572 ForceDark "Always use dark". Contrast PreferLight :13552 unless system dark, PreferDark :13562 unless system light. Force* ignore system pref matching explicit intent.
- main.rs:33-38 light→ForceLight dark→ForceDark other→Default; explicit opposite-system cannot flip.
- :75-79 handler applies set_color_scheme only inside if write_user success; else eprintln failed write theme {mode} no scheme call previous kept. write_user :8-23 false mkdir/write/rename failure true only after rename.
- Restart preserved: :66-68 reads ~/.config/bulba/theme trims sets selection startup-applies theme_color_scheme(saved) before handler (:69), saved light\n reapplies ForceLight launch. File format unchanged writes "{mode}\n" (:75 diff only gating wrapper).
- Out-of-scope confirmed other write_user discard :90 blur :121 topbar :141 dock not fix.

Agent: v2
Status: PASS
Evidence: GIR grep/sed Adw-1.gir 13532-13572; code read main.rs:8-79,90,121,141; cargo test -p bulba-settings --release exit0 2 passed (maps..., restores...); fmt --check exit0; df73G free.
Issues: none
