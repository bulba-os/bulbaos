# installer-ideal fix f1 (general) — implementer report

Fixed and verified.
- Two-disk launch before fix Continue enabled immediately (2904 accent px) one Continue click reached Confirm naming /dev/vda zero row clicks.
- Two-disk launch after fix Continue insensitive (0 accent px) Continue click stays Welcome (0 accent px) One row click enables (2896 accent px) Confirm names clicked disk row0→Erase /dev/vda? row1→Erase /dev/sda? =3 pointer clicks select row Continue Erase & Install.
- One disk unchanged preselected launch (2904 accent px) Continue→Erase /dev/vda? 2 clicks.
- Keyboard measured Down selects row1 Space selects focused row0 either one key explicit choice.
- cargo test -p bulba-installer8 passed0 failed0 ignored cargo fmt -p bulba-installer -- --check only pre-existing diffs main:212,252,264,295 none changed regions.
Agent: f1
Status: PASS
Evidence: cargo test8 passed/0 failed/0 ignored Xvfb:73 1280x800 two-disk stub lsblk probe (/tmp/f1-probe/post4) launch Continue0 accent px dead Continue click stays Welcome0 px row0 click2896 px then Confirm Erase /dev/vda? row1 Confirm Erase /dev/sda?=3 clicks (row+Continue+Erase & Install) one-disk launch2904 px preselected Confirm /dev/vda=2 clicks keyboard Down→/dev/sda Space→/dev/vda 1 key.
Report de/bulba-installer/src/main.rs only row-selected handler discards single selection list focus causes when no sole disk preselected list keeps focus keyboard use Continue insensitive until real pick click model/test assert measured2-vs-3 flow Risk suppression consumes exactly one selection event (measured always focus event) Back from BULBA_INSTALLER_PAGE=2 no selection can still focus-select row0 outside startup angle.
