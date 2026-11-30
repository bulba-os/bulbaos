.PHONY: all bulb base de initramfs iso installer test test-uefi clean configure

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
		if git -C buildroot apply --check "$$p" 2>/dev/null; then \
			git -C buildroot apply "$$p"; \
		elif ! git -C buildroot apply --reverse --check "$$p" 2>/dev/null; then \
			echo "Cannot apply or verify already-applied patch: $$p" >&2; \
			exit 1; \
		fi; \
	done
	$(MAKE) -C "$(ROOT)/buildroot" bulba_defconfig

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

clean:
	rm -rf build
