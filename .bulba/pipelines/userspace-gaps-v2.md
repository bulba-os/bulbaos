# userspace-gaps v2 — behaviour under package symbols absent deps dropped

- iio-sensor-proxy absence honest buildroot/package/Config.in:1860 only iio source line (package/libiio/Config.in) ls buildroot/package/iio* -> No such file ls buildroot/package/iio-sensor-proxy -> No such file libiio exists separate package dir (Config.in/libiio.mk) is not proxy buildroot/.config:2395 LIBIIO not set target find sensor-proxy=0 Enabling needs vendored package not defconfig line.
- evdi absence honest \bevdi\b buildroot/package=0/12032 files EVDI kernel/config=0/1 file config/=0/3 files ls package/*evdi* none target find *evdi*=0 Substring-only grep hits udevdir false positives word-boundary claim stands Kernel path present instead kernel/config:7183 CONFIG_DRM_UDL=m udl.ko.zst target matching docs/HARDWARE.md:88.
- tvheadend exists-but-skipped honest buildroot/package/tvheadend/ exists (Config.in tvheadend.mk S99tvheadend) sourced buildroot/package/Config.in:2665 but buildroot/.config:3280 # BR2_PACKAGE_TVHEADEND is not set no TVHEADEND line config/bulba_defconfig (grep rc1).
- LIBV4L gating justified buildroot/package/libv4l/Config.in:16 if BR2_PACKAGE_LIBV4L :21 BR2_PACKAGE_LIBV4L_UTILS inside :42 endif Parent line config/bulba_defconfig:203 required or Kconfig drops utils symbol both :203-204 present both =y buildroot/.config.
- Non-existent symbols honest BR2_PACKAGE_DVB_APPS|BR2_PACKAGE_V4L_UTILS|BR2_PACKAGE_IIO_SENSOR_PROXY=0/12032 buildroot/package.
- can-utils deps resolved nothing dropped buildroot/package/can-utils/Config.in:1 no depends/select can-utils.mk:12 no dependencies .config CAN_UTILS LIBV4L LIBV4L_UTILS HAS_LIBUDEV ALSA_LIB JPEG ZLIB all =y Note HAS_LIBUDEV/ALSA/JPEG are libv4l conditional deps (libv4l.mk:23-47) not can-utils deps.
- Binary smoke stat sizes match i1 exactly all7 (cansend29952 candump39864 cangen47712 dvbv5-zap48304 dvbv5-scan30888 dvb-fe-tool22384 v4l2-ctl607696) file=ELF64-bit x86-64 pie v4l2-ctl --help rc0 dvb-fe-tool --help rc0 cansend --help prints usage rc1 (tool usage exit not loader failure) Git diff defconfig now empty (lines202-204 already HEAD) present state verified directly.

Agent: v2
Status: PASS
Evidence: ls/grep/glob/stat/file/help run fresh read-only enabled symbols verified2/2 packages (CAN_UTILS LIBV4L+LIBV4L_UTILS defconfig:202-204+.config) absence proofs3/3 (iio-sensor-proxy evdi package+kernel DVB_APPS/V4L_UTILS symbols0 hits) exists-but-skipped1/1 (tvheadend) binaries exact-size7/7 smoke rc0 2/3 (cansend rc1 usage-exit noted) PASS all v2-angle claims skipped-by-design3 (iio-sensor-proxy evdi tvheadend) correctly not claimed enabled.
Issues: none
