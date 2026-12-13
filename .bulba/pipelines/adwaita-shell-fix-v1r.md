# adwaita-shell-fix reverify v1 — claims against code tests tampering

All f1 claims verified against code:
- main:6 import exactly use std::path::{Path,PathBuf}; (diff hunk @@ -3,7 +3,7 @@).
- main:918-946 IconChoice/icon_choice pure fn abs slot probed first (:935-939) then themed (:940-944) else Symbolic (:945).
- main:948-974 app_icon splits Icon= into abs (leading /) xor themed (:950-952) Verified caveat disclosed f1 design note production supplies one slot so prod abs-probe failure falls Symbolic directly abs→Themed transition verified pure-fn level only (both slots injected test) No broken/blank outcome either way.
- File probe:957-960 Path::new(p).is_file()&&gdk::Texture::from_filename(path).is_ok() (missing short-circuits corrupt/non-image existing file fails decode) Themed probe:961-964 gdk::Display::default().is_some_and(|d|gtk::IconTheme::for_display(&d).has_icon(name)) no display→false→Symbolic:969 application-x-executable-symbolic.
- Image::from_file count=1 sole hit:966 inside probe-guarded IconChoice::File arm no unconditional call remains.
- Callers unchanged i1 sizes :1066 app_icon(app,16) :1200 app_icon(app,24).
- Test icon_choice_fallback_chain:1730-1771 exactly7 injected-closure cases absent→Symbolic abs-exists→File abs-missing→Themed abs-corrupt→Themed abs-missing+themed-unknown→Symbolic themed-unknown→Symbolic themed-known→Themed.
- Tamper check git diff hunk list main.rs (vs HEAD) 30 hunks bulk i1's documented uncommitted work f1 test hunk @@ -1803,4 +1725,48 @@ purely additive (0 deleted lines) no #[ignore] anywhere file (only #[cfg(test)]:1661) no existing test weakened/deleted f1 hunks (import icon_choice/app_icon new test).

Agent: v1
Status: PASS
Evidence: cargo test -p bulba-shell (de/) rerun7 passed0 failed0 ignored incl icon_choice_fallback_chain ok grep -c 'Image::from_file'=1 (:966) grep -c 'from_file('=1 callers:1066(16)+:1200(24) test hunk deletions=0.
Issues: none
