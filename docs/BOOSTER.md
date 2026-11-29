# Booster initramfs

Booster 0.13 generates the initramfs for the installed system. The installer
runs it inside the target chroot after mounting the target root and ESP, while
`/proc`, `/sys`, `/dev`, and `/run` are bind-mounted from the live system:

```sh
chroot "$TARGET" /usr/bin/booster build -f --compression=zstd /boot/initramfs-linux.img
```

A successful image is copied to `/boot/efi/EFI/bulba/initramfs-linux.img`, and
the installed systemd-boot entry loads it with:

```text
initrd /EFI/bulba/initramfs-linux.img
```

If Booster fails, the installer logs the error, removes the incomplete image,
and continues with the EFI-stub kernel without an initramfs.

## Configuration

The installed configuration is `/etc/booster.yaml`. It selects the kernel
modules needed to reach the Btrfs root, common storage, LUKS/TPM, and NVIDIA,
plus the binaries and files included in the image. Update it when the installed
system needs additional early-boot drivers or userspace.

## Regenerating

From the installed system, with `/boot/efi` mounted:

```sh
sudo booster build -f --compression=zstd /boot/initramfs-linux.img
sudo install -Dm644 /boot/initramfs-linux.img /boot/efi/EFI/bulba/initramfs-linux.img
```

`scripts/build-uki.sh` also passes the image to `ukify --initrd` when
`/boot/initramfs-linux.img` exists at UKI build time. UKI generation remains
optional and falls back to the EFI-stub boot path when `ukify` or the systemd
stub is unavailable.

## Limits

- The live ISO still uses the BusyBox initramfs built by
  `scripts/mkinitramfs.sh`; Booster does not replace it.
- Plymouth is not integrated yet, so there is no graphical early-boot splash.
- An initramfs generated during installation is not retroactively embedded in
  a UKI that was built earlier; regenerate the UKI to include it.
