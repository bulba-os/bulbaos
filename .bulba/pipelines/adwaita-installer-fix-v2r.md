# adwaita-installer-fix v2 (retry) — behaviour under file overwritten same name

No issues behaviour angle all seven claim components hold:
1 Disk select retitles group main:440-444 Erase {model}? plus erase description row_selected Xvfb flow OCR Erase QEMU HARDDISK?/All data on /dev/sda (64G)... after switching rows Erase Samsung SSD 990?/All data on /dev/nvme0n1 (512G)...
2 Consent enables Install main:539-551 update_footer Install fill dim(145,100,41)→accent(255,166,43) checkbox gains290 accent pixels only after consent click (main:233-247 gates has_disk&&understood).
3 Disk change resets consent main:446 set_active(false) after Back+other disk checkbox0 accent pixels Install dim again.
4 Empty disk list main:405-411 renders No physical disks found/Connect a disk and restart the installer empty stub lsblk Continue insensitive clicks leave app alive Disk page (main:629-631 early return).
5 Light theme main:174-185,276-277 HOME theme=light window/header(250,250,251) vs dark(34,34,38).
6 Banner revealed confirm main:461-465 confirm page solid error-color block y55-115 (192,28,40 dark 224,27,36 light) warning text OCR readable.
7 Palette fallback main:213-224 returns #ffa62b (line223) file absent or valid_hex6 (187-189) rejects value measured button fill(255,166,43) both missing and accent=zzzzzz positive controls parse (00ff00→(0,255,0) light section 0000ff→(0,0,255)).
Minor observation not claim break theme auto theme_color_scheme follows system (Default main:170) but load_palette_accent(theme_mode.trim()=="light") (main:283) always reads [dark] section light system with auto gets dark accent.

Agent: v2
Status: PASS
Evidence: cargo test -p bulba-installer5 passed0 failed0 ignored cargo build -p bulba-installer up to date (0.15s no recompile probed binary matches source) Xvfb:99 stub-lsblk probes12 runs7/7 behaviour checks pass0 fail0 skip (OCR+pixel assertions above screenshots /tmp/v2-probe/shots).
Issues: none
