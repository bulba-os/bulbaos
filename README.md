![BulbaOS](assets/banner.png)

# BulbaOS

**BulbaOS — независимая Linux-система на glibc и systemd со своим пакетным менеджером, собственным Wayland-композитором и GTK4/libadwaita-интерфейсом.**

Проект находится в стадии **development preview**: live ISO, установка, загрузка установленной системы, сеть и графическая сессия проверяются в QEMU. На реальном оборудовании ещё не пройден полный regression-тест, поэтому BulbaOS пока не позиционируется как production-ready замена Ubuntu, Fedora или Arch.

## Что уже работает

- **Live ISO**: загрузка BIOS и UEFI, GTK4-установщик, NetworkManager, DHCP, ping.
- **Установка**: GPT, 512 MiB ESP, swap, btrfs `compress=zstd:15`, systemd-boot, EFI-stub kernel.
- **Установленная система**: systemd, логин, сеть, seatd, Wayland-сессия.
- **Свой DE**: `bulba-comp` на Rust + Smithay, `bulba-shell`, `bulba-settings`, `bulba-palette`.
- **OOBE**: язык, раскладка, время, сеть, аккаунт и пароль после установки.
- **Brauzer**: Zen Browser, GTK3 и необходимые runtime-библиотеки.
- **GPU**: Mesa RADV/ANV/Lavapipe, **NVK**, Zink; отдельно собирается proprietary NVIDIA 620.73.04.
- **Audio**: PipeWire, WirePlumber, ALSA, PulseAudio- и JACK-совместимость.
- **Package manager**: `bulb` + `bulb-dev`, собственный формат `.bulb`, подписанные репозитории, sandbox-сборка рецептов.
- **Secure Boot**: собственные PK/KEK/db-ключи, подпись systemd-boot, ядра и NVIDIA-модулей.

## Архитектура

| Слой | Решение |
|---|---|
| libc | glibc 2.44 |
| Init / services | systemd |
| Base system | Buildroot, конфиг `config/bulba_defconfig` |
| Kernel | Linux 7.3.6, конфиг `kernel/config`; исходники не хранятся в git |
| Filesystem | btrfs, `noatime`, `compress=zstd:15`, `discard=async` |
| Boot | UEFI-only, systemd-boot + EFI-stub; UKI поддерживается |
| Installed initramfs | Booster 0.13, zstd |
| Compositor | Rust + Smithay, `de/bulba-comp` |
| Shell / settings / installer / OOBE | GTK4 + libadwaita |
| Session / DRM | seatd |
| Network | NetworkManager + wpa_supplicant |
| Audio | PipeWire + WirePlumber |
| GPU | Mesa, NVK, Zink; proprietary NVIDIA opt-in |
| Packages | `bulb`, `.bulb`, ed25519 repository index |
| Recipes | TOML, BLAKE3 source pins, bwrap sandbox |

Исходники Linux, Buildroot, скачанные firmware-архивы, ISO, диски, приватные ключи и NVIDIA `.run` **не входят в репозиторий**. Они скачиваются или генерируются локально.

## Две редакции

### Minimal

Консольная glibc/systemd-система без GTK, Mesa, PipeWire, firmware и DE. Конфиг: `config/bulba_minimal_defconfig`.

Измерено в QEMU:

- idle RAM: **67 MB**;
- rootfs: **229 MB**;
- `systemctl --failed`: **0**;
- bzImage: **19 MB**.

### Full

Полная система с собственным DE, GTK4/libadwaita, Zen, Mesa, NVK, NVIDIA, PipeWire, NetworkManager и полным `linux-firmware` в live-образе. Установщик удаляет firmware для отсутствующего оборудования.

Текущий `build/bulbaos.iso`: **1.61 GB**. Это цена полного набора драйверов, браузера и desktop-стека; уменьшение ISO — отдельная незакрытая задача.

## Пакетный менеджер `bulb`

```sh
bulb discord                 # найти и установить пакет
bulb search browser          # поиск с опечатками и транслитерацией
bulb info firefox
bulb install firefox
bulb install ./firefox.deb   # импорт через конвертер
bulb remove firefox
bulb list
bulb verify
bulb sync
```

Если имя неоднозначно, `bulb` открывает ratatui-список: выбор цифрой, Enter, установка. Отдельный `yay`/`paru` не нужен.

### Формат `.bulb`

Детерминированный zstd-tar, zstd level 22:

```text
meta.json       имя, версия, архитектура, зависимости
manifest.json   пути, режимы, BLAKE3, symlink/hardlink
payload/        содержимое файлов
```

Свойства:

- BLAKE3 для манифеста и хеша пакета;
- ed25519-подпись индекса репозитория;
- preflight всех пакетов и манифестов до записи;
- temp + rename вместо записи поверх рабочего файла;
- журнал созданных файлов и откат неудачной транзакции;
- защита reverse dependencies;
- проверка symlink/hardlink и прав;
- отдельные runtime (`bulb`) и developer (`bulb-dev`) пакеты.

Измерено на хосте: `bulb` + `bulb-dev` устанавливаются за **25 ms**, 3.5 MB zstd-payload распаковывается за **15 ms**. zstd-22 влияет на время упаковки, но не на скорость распаковки.

## Рецепты и BUR

Официальные и community-рецепты используют **один и тот же формат и те же инструменты**:

```sh
bulb-dev hash source.tar.xz
bulb-dev build recipes/jq/recipe.toml --out repo/x86_64 --cache .cache
bulb-dev build-all recipes --out repo/x86_64 --cache .cache --toolchain buildroot/output/host
bulb-dev repo-add --key keys/repo.key repo/x86_64 repo/x86_64/*.bulb
```

В `recipes/` сейчас **29 рецептов**: 9 official и 20 community. Каталог — `recipes/INDEX.toml`, формат и политика — `recipes/README.md`.

Рецепт описывает:

- BLAKE3-pinned upstream sources;
- локальные patches;
- `prepare`, `build`, `check`, `install`;
- зависимости, provides, conflicts, license;
- binary cache и lockfile;
- `[[subpackage]]` для разделения пакета;
- CPU-варианты v1/v2/v3/v4 через отдельные репозитории.

Сборка идёт в одноразовом каталоге и через `DESTDIR`. По умолчанию используется `bwrap`: read-only host root, без сети, скрытые `/home`/`/root`, приватные PID/IPC/UTS namespaces. Это **не полный syscall sandbox**: untrusted recipe пока нельзя считать безопасным на уровне Flatpak/виртуальной машины.

## Desktop

`de/` содержит нативный desktop-стек:

- `bulba-comp` — Smithay-композитор: DRM/udev, libinput, xdg-shell, layer-shell, workspaces, focus, animations;
- `bulba-shell` — плавающая панель, dock, workspace overview, Spotlight, control center;
- `bulba-settings` — libadwaita settings с Adwaita-геометрией;
- `bulba-palette` — палитра из обоев;
- `bulba-oobe` / `bulba-oobe-apply` — первичная настройка;
- `bulba-installer` — GTK4/libadwaita установщик.

Референс — GNOME/Adwaita и поведение Noctalia. Qt6, Quickshell и QML в desktop не используются. GTK4 отвечает за интерфейс, но не заменяет compositor.

## Загрузка и Secure Boot

Основной путь:

```text
UEFI → systemd-boot → EFI-stub kernel → Booster initramfs → systemd
```

GRUB в основном пути не используется. BIOS поддерживается только live-образом; установленная система рассчитана на UEFI.

Secure Boot использует собственные ключи BulbaOS:

```sh
./scripts/gen-secureboot-keys.sh
make iso
```

- PK/KEK/db: RSA-4096;
- systemd-boot и ядро подписываются db-ключом;
- NVIDIA-модули подписываются тем же ключом;
- приватные ключи лежат в `keys/` и не попадают в git;
- сертификаты копируются на ESP для однократной enrollment.

Это **не shim**. На машине с включёнными Microsoft keys потребуется один раз enroll сертификаты BulbaOS. Потеря приватных ключей означает невозможность подписывать будущие обновления.

## Сборка

Требуется Arch-подобный host с установленными Buildroot dependencies, Rust, QEMU, OVMF, `sbsigntools`, `ukify`, `btrfs-progs`, `squashfs-tools`, `mtools` и `bwrap`.

```sh
make bulb        # bulb + bulb-dev
make base        # Buildroot target
make initramfs   # live BusyBox initramfs
make iso         # build/bulbaos.iso
make installer   # GTK installer
make test        # Rust tests + bulb e2e
make test-uefi   # установка и загрузка установленного диска в QEMU
```

`make configure` применяет tracked Buildroot-патчи из `patches/buildroot/`. Само дерево `buildroot/` gitignored и должно быть подготовлено отдельно.

Перед первой сборкой Secure Boot:

```sh
./scripts/gen-secureboot-keys.sh
```

Для proprietary NVIDIA нужен официальный установщик в `nvidia/`; он не хранится в git.

## Проверки

```sh
make test
cd de && cargo test --release -p bulba-oobe -p bulba-oobe-apply -p bulba-installer
python3 -m py_compile test/uefi-install.py
sh -n installer/bulba-install.sh scripts/mkiso.sh scripts/post-build.sh
```

`test/uefi-install.py` проверяет:

- установку из live ISO;
- создание UEFI boot entry;
- сохранение OVMF NVRAM между live и installed boot;
- загрузку через systemd-boot;
- `root=PARTUUID`;
- seatd, NetworkManager и graphical session;
- Wayland socket и процессы comp/shell;
- Zen;
- уникальный machine-id;
- home mode `0700`;
- отсутствие live-only installer/cage в установленной системе;
- zero failed units.

## Структура

```text
rust/                    bulb package manager
recipes/                 official и community recipes
config/                  Minimal и Full defconfig
kernel/config            kernel configuration
kernel/mkconfig.sh       генерация конфига
patches/buildroot/       tracked Buildroot patches
buildroot/               gitignored Buildroot tree
overlay/                 rootfs overlay и systemd units
de/                      compositor, shell, settings, OOBE, installer
installer/               disk install backend
boot/                    собственный UEFI boot manager prototype
live/                    live initramfs
scripts/                 сборка ISO, UKI, Secure Boot, initramfs
test/                    e2e и UEFI install tests
docs/                    design, recipes, variants, Booster
assets/                  логотип и boot splash
```

## Известные ограничения

- Полный тест на реальном GPU, ноутбуке, Wi-Fi, Bluetooth, suspend и peripheral-устройствах ещё не выполнен.
- NVK и proprietary NVIDIA собраны, но на реальной NVIDIA пока не проверены.
- Steam/Proton, 32-bit и gamescope отложены по решению пользователя.
- Принтеры, сканеры, камеры и отпечатки пока не включены.
- UKI A/B, recovery-раздел, offline USB update и migration assistant не завершены.
- Recipe sandbox пока bwrap, не syscall-level.
- Live ISO пока велик из-за полного firmware, Zen и desktop-стека.
- Собственный boot manager в `boot/` — prototype, не основной загрузчик.

## Организация

- [BulbaOS](https://github.com/bulba-os/bulbaos)
- [bulb](https://github.com/bulba-os/bulb)
- [recipes](https://github.com/bulba-os/recipes)
- [bulba-desktop](https://github.com/bulba-os/bulba-desktop)
- [bulba-boot](https://github.com/bulba-os/bulba-boot)
- [website](https://github.com/bulba-os/website)
