.PHONY: all bulb base de initramfs iso installer test test-uefi check clean configure boot-timeline-check patch-audit budget-check

BOOT_TIMELINE_ISO ?= build/bulbaos-uefi.iso
BOOT_TIMELINE_REPORT ?= build/test-tmp/boot-timeline-gate/report.json

ROOT := $(CURDIR)

all: bulb base iso

bulb:
	cd rust && cargo build --release
	cp rust/target/release/bulb build/bulb
	cp rust/target/release/bulb-dev build/bulb-dev
	chmod 755 build/bulb build/bulb-dev

configure:
	cp "$(ROOT)/config/bulba_defconfig" "$(ROOT)/buildroot/configs/bulba_defconfig"
	@for p in $(wildcard $(CURDIR)/patches/buildroot/*.patch); do \
		if GIT_CEILING_DIRECTORIES="$(CURDIR)" git -C buildroot apply --check "$$p" 2>/dev/null; then \
			out=$$(GIT_CEILING_DIRECTORIES="$(CURDIR)" git -C buildroot apply --verbose "$$p" 2>&1) || { \
				printf "%s\n" "$$out" >&2; \
				echo "Failed to apply patch: $$p" >&2; \
				exit 1; \
			}; \
		elif ! out=$$(GIT_CEILING_DIRECTORIES="$(CURDIR)" git -C buildroot apply --reverse --check --verbose "$$p" 2>&1); then \
			printf "%s\n" "$$out" >&2; \
			echo "Cannot apply or verify already-applied patch: $$p" >&2; \
			exit 1; \
		fi; \
		case "$$out" in \
			*"Skipped patch"*) \
				printf "%s\n" "$$out" >&2; \
				echo "Patch was skipped, refusing hollow configure: $$p" >&2; \
				exit 1 ;; \
		esac; \
	done
	$(MAKE) -C "$(ROOT)/buildroot" bulba_defconfig

patch-audit:
	./scripts/patch-audit.sh

de: configure
	$(MAKE) -C "$(ROOT)/buildroot" -j"$$(nproc)" host-finalize
	"$(ROOT)/scripts/build-de-target.sh"

base: de
	$(MAKE) -C "$(ROOT)/buildroot" -j"$$(nproc)"

initramfs:
	./scripts/mkinitramfs.sh

iso: bulb base initramfs
	"$(ROOT)/scripts/mkiso.sh"

installer: de

test: bulb
	cd rust && cargo test --release
	./test/e2e.sh

test-uefi:
	python3 test/uefi-install.py

# M09 cheap release gate: shell syntax + py_compile first, then the
# boot-timeline verdict (separate target, reused as-is). Full cargo and
# QEMU install suites stay in `test` / `test-uefi`. Fails nonzero unless
# the boot-timeline verdict is PASS (FAIL/INCONCLUSIVE also fail).
check: budget-check
	@for f in scripts/*.sh test/*.sh; do sh -n "$$f" || exit 1; done; echo "check: shell syntax ok (scripts/*.sh test/*.sh)"
	@python3 -m py_compile test/*.py && echo "check: py_compile ok (test/*.py)"
	./test/firewall.sh
	$(MAKE) boot-timeline-check

budget-check:
	./test/budgets.sh

boot-timeline-check:
	@python3 test/boot-timeline.py --iso "$(BOOT_TIMELINE_ISO)" --out-dir build/test-tmp/boot-timeline-gate; rc=$$?; python3 -c "import json,sys; v=json.load(open('$(BOOT_TIMELINE_REPORT)'))['summary']['verdict']; print('boot-timeline-check verdict='+v); sys.exit(0 if v=='PASS' else 1)"; vrc=$$?; if [ $$rc -ne 0 ]; then exit $$rc; fi; exit $$vrc

clean:
	rm -rf build
