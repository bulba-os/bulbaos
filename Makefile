.PHONY: all bulb base initramfs iso installer test test-uefi clean configure

all: bulb base iso

bulb:
	cd rust && cargo build --release
	cp rust/target/release/bulb build/bulb
	cp rust/target/release/bulb-dev build/bulb-dev
	chmod 755 build/bulb build/bulb-dev

configure:
	cp config/bulba_defconfig buildroot/configs/bulba_defconfig
	@for p in $(wildcard $(CURDIR)/patches/buildroot/*.patch); do \
		if git -C buildroot apply --check "$$p" 2>/dev/null; then \
			git -C buildroot apply "$$p"; \
		elif ! git -C buildroot apply --reverse --check "$$p" 2>/dev/null; then \
			echo "Cannot apply or verify already-applied patch: $$p" >&2; \
			exit 1; \
		fi; \
	done
	$(MAKE) -C buildroot bulba_defconfig

base: configure
	$(MAKE) -C buildroot -j$$(nproc)

initramfs:
	./scripts/mkinitramfs.sh

iso: initramfs
	./scripts/mkiso.sh

installer:
	./scripts/build-installer.sh

test: bulb
	cd rust && cargo test --release
	./test/e2e.sh

test-uefi:
	python3 test/uefi-install.py

clean:
	rm -rf build
