![BulbaOS](assets/banner.png)

# BulbaOS

**BulbaOS — независимая Linux-система на glibc и systemd со своим пакетным менеджером, собственным Wayland-композитором и GTK4/libadwaita-интерфейсом.**

Проект находится в стадии **development preview**: live ISO, установка, загрузка установленной системы, сеть и графическая сессия проверяются в QEMU. На реальном оборудовании ещё не пройден полный regression-тест, поэтому BulbaOS пока не позиционируется как production-ready замена Ubuntu, Fedora или Arch.

## Что уже работает

**Релиз [0.2.0](https://github.com/bulba-os/bulbaos/releases/tag/v0.2.0)** — ISO 1.6 GB, проверено в QEMU (BIOS и UEFI).

| Проверка | Результат |
|---|---|
| Live ISO с обычного CD и с Ventoy | BIOS + UEFI — OK |
| GTK-установщик | запускается, ставит систему |
| Установленная система | грузится из своей NVRAM-записи `BulbaOS` |
| systemd / сеть | 0 failed units, NetworkManager DHCP |
| Своя графическая сессия | `bulba-comp` (DRM, seatd) + `bulba-shell` на Wayland |
| Zen Browser | `1.24.3b` запускается в установленной системе |
| Secure Boot | подписи systemd-boot, kernel, UKI и NVIDIA-модулей проверены |

- **Live ISO**: загрузка BIOS и UEFI, GTK4-установщик, NetworkManager, DHCP, ping.
- **Установка**: GPT, 512 MiB ESP, swap, btrfs `compress=zstd:15`, systemd-boot или rEFInd, EFI-stub kernel.
- **Установленная система**: systemd, логин, сеть, seatd, Wayland-сессия.
- **Свой DE**: `bulba-comp` на Rust + Smithay, `bulba-shell`, `bulba-settings`, `bulba-palette`.
- **OOBE**: язык, раскладка, время, сеть, аккаунт и пароль после установки.
- **Brauzer**: Zen Browser, GTK3 и необходимые runtime-библиотеки.
- **GPU**: Mesa RADV/ANV/Lavapipe, **NVK**, Zink и proprietary userspace NVIDIA 620.73.04. По умолчанию собирается открытый `kernel-open` модуль; NVK и NVIDIA stack не работают одновременно.
- **Audio**: PipeWire, WirePlumber, ALSA, PulseAudio- и JACK-совместимость.
- **Package manager**: `bulb` + `bulb-dev`, собственный формат `.bulb`, ed25519-подписи репозиториев при настроенных ключах, sandbox-сборка и best-effort откат текущей транзакции.
- **Secure Boot**: собственные PK/KEK/db-ключи; скрипты подписывают systemd-boot, rEFInd, EFI-stub kernel, UKI, live GRUB и NVIDIA modules, затем проверяют каждую подпись db-сертификатом.

## Архитектура

| Слой | Решение |
|---|---|
| libc | glibc 2.44 |
| Init / services | systemd |
| Base system | Buildroot, конфиг `config/bulba_defconfig` |
| Kernel | Linux 7.3.6, конфиг `kernel/config`; исходники не хранятся в git |
| Filesystem | btrfs, `noatime`, `compress=zstd:15`, `discard=async` |
| Boot | UEFI install: systemd-boot или rEFInd + EFI-stub; BIOS live fallback; UKI поддерживается |
| Installed initramfs | Booster 0.13, zstd; NVIDIA-модули только при явном указании в `booster.yaml` |
| Compositor | Rust + Smithay, `de/bulba-comp` |
| Shell / settings / installer / OOBE | GTK4 + libadwaita |
| Session / DRM | seatd |
| Network | NetworkManager + wpa_supplicant |
| Audio | PipeWire + WirePlumber |
| GPU | Mesa, NVK, Zink; proprietary userspace NVIDIA 620.73.04, open kernel module по умолчанию |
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
- in-memory список созданных путей и backup-файлы для best-effort отката неудачной install/remove-транзакции;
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

В `recipes/` сейчас **43 рецепта: 9 official и 34 community**. Каталог — `recipes/INDEX.toml`, формат и политика — `recipes/README.md`. Все рецепты имеют upstream source pin и SPDX license. Фаза `check` необязательна: в текущем дереве её определяют 36 из 43 рецептов.

Рецепт описывает:

- BLAKE3-pinned upstream sources;
- локальные patches;
- `prepare`, `build`, `check`, `install`;
- зависимости, provides, conflicts, license;
- binary cache и lockfile;
- `[[subpackage]]` для разделения пакета;
- CPU-варианты v1/v2/v3/v4 через отдельные репозитории.

Package и recipe repositories настраиваются в `/etc/bulb/repos.json`. Remote recipe repo использует `kind = "recipe"` и ed25519-подпись `recipes.json` (`recipes.json.sig`). При настроенном ключе `bulb` проверяет подпись каталога, затем размер и BLAKE3 каждого скачанного `recipe.toml`; без ключа remote recipe repo отклоняется, если не указан `--insecure`. Community-сборка требует `--allow-community` или интерактивного подтверждения, локальная сборка через `bulb build` — `--allow-local`.

Сборка идёт в одноразовом каталоге и через `DESTDIR`. `bulb build` всегда использует `bwrap` и отклоняет `sandbox = false`; `bulb-dev build` имеет явный `--no-sandbox` для доверенной bootstrap-сборки. В `bwrap` доступны read-only bind для `/usr`, `/bin`, `/sbin`, `/lib`, `/lib64` и loader config, сеть отсутствует, `/home` и `/root` не пробрасываются, PID/IPC/UTS namespaces приватные. Это **не полный syscall sandbox**: untrusted recipe пока нельзя считать безопасным на уровне Flatpak/виртуальной машины.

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

GRUB используется для live ISO в BIOS и UEFI, а также внутри Ventoy. Установленная система UEFI-only: `systemd-boot` по умолчанию или `rEFInd` через скрытый Advanced-блок установщика. Оба варианта используют EFI-stub kernel и подключают Booster initramfs, если он собран.

Secure Boot использует собственные ключи BulbaOS:

```sh
./scripts/gen-secureboot-keys.sh
make iso
```

- PK/KEK/db: RSA-4096. `db.pem` содержит приватный db-ключ и тот же сертификат, что `db.crt`;
- Buildroot копирует `db.pem` и `db.crt` в `certs/` исходников kernel перед сборкой. Изменение ключей повторно запускает сборку kernel;
- `kernel/config` задаёт `CONFIG_MODULE_SIG_KEY="certs/db.pem"`, `CONFIG_SYSTEM_TRUSTED_KEYS="certs/db.crt"`, `CONFIG_MODULE_SIG_FORCE=y` и `CONFIG_MODULE_SIG_ALL=y`. Kernel modpost подписывает встроенные и NVIDIA open modules db-ключом, а сертификат из `db.pem` встраивается в доверенное кольцо kernel;
- release-скрипт удаляет старые подписи NVIDIA `.ko.zst`, распаковывает модули, подписывает их `scripts/sign-file sha512`, снова сжимает zstd и проверяет CMS-подпись и отпечаток сертификата подписанта;
- PE-файлы подписываются через временный файл после удаления старых подписей. Каждый результат проверяется `sbverify --cert keys/db.crt`. Live ISO дополнительно проверяет GRUB в `efi.img` и `/efi/boot`, а также live kernel после повторного извлечения;
- отсутствие ключей, инструментов, обязательных файлов, trust-настроек kernel или корректной подписи прерывает release-сборку;
- приватные ключи лежат в `keys/` и не попадают в git. Сертификаты копируются на ESP для однократной enrollment.

Проверка release inputs без подписи:

```sh
./scripts/sign-secureboot.sh --check-release buildroot/output/target buildroot/output/images
./scripts/sign-secureboot.sh --check-kernel buildroot/output/images
```

Это **не shim**. На машине с включёнными Microsoft keys потребуется один раз enroll сертификаты BulbaOS. Потеря приватных ключей означает невозможность подписывать будущие обновления. Проверка прошивки и загрузки с включённым Secure Boot на реальном оборудовании остаётся отдельным этапом.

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

Для NVIDIA userspace нужен официальный установщик в `nvidia/`; он не хранится в git. По умолчанию собирается открытый `kernel-open` модуль; закрытый модуль остаётся явным fallback для GPU до Turing.

## Проверки

```sh
make test
cd de && cargo test --release -p bulba-oobe -p bulba-oobe-apply -p bulba-installer
python3 -m py_compile test/uefi-install.py test/ventoy-boot.py
sh -n installer/bulba-install.sh scripts/mkiso.sh scripts/post-build.sh
```

`test/uefi-install.py` проверяет:

- установку из live ISO;
- создание UEFI boot entry;
- сохранение OVMF NVRAM между live и installed boot;
- загрузку через выбранный systemd-boot или rEFInd;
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
- NVK и NVIDIA собраны, но на реальной NVIDIA пока не проверены. Открытый kernel module не заменяет proprietary userspace и не включает NVK: пакет NVIDIA blacklist-ит `nouveau`, поэтому для NVK нужно отключить NVIDIA stack и разрешить `nouveau`.
- Steam/Proton, 32-bit и gamescope отложены по решению пользователя.
- Принтеры, сканеры, камеры и отпечатки пока не включены.
- UKI A/B, recovery-раздел, offline USB update и migration assistant не завершены.
- Откат `bulb` хранит изменения и backup только в памяти текущего процесса. Он восстанавливает пути при ошибке install/remove, но не защищает от crash и не работает после успешного commit; `bulb update` пока не подключён к транзакциям.
- Recipe sandbox пока bwrap, не syscall-level.
- Live ISO пока велик из-за полного firmware, Zen и desktop-стека.
- Собственный `bulba-boot` прошёл unit-тесты и UEFI-target сборку, но ещё не интегрирован как основной загрузчик.

## Организация

- [BulbaOS](https://github.com/bulba-os/bulbaos)
- [bulb](https://github.com/bulba-os/bulb)
- [recipes](https://github.com/bulba-os/recipes)
- [bulba-desktop](https://github.com/bulba-os/bulba-desktop)
- [bulba-boot](https://github.com/bulba-os/bulba-boot)
- [website](https://github.com/bulba-os/website)
