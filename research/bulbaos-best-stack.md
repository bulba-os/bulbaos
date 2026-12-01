# Лучший стек для BulbaOS: глубокий разбор

Дата: 2026-12-01. Все числа — из источников, открытых при подготовке; ссылки внизу.

## TL;DR

Оптимальный стек для нашего продукта (игры + рабочий стол, x86-64, свой пакетник):
**Linux + systemd + glibc, btrfs для чтения-записи, EROFS + fs-verity для read-only базы,
UKI + systemd-sysupdate для A/B, ядро Clang ThinLTO + AutoFDO, gamescope + NTSync для игр,
per-model питание в духе BOP, и UX, построенный на порогах 0.1 / 1 / 10 секунд.**

BCacheFS, bootc/OCI, TLP и BORE — не берём: причины ниже.

## 1. Файловые системы: что подтверждено числами

| ФС | Сильные стороны | Что говорят данные |
|---|---|---|
| **btrfs** | снапшоты, CoW, контрольные суммы, сжатие | на SQLite при 1 потоке — последняя, при 8 потоках обгоняет bcachefs [1]; сжатие zstd:15 — максимум, который принимает ядро |
| **bcachefs** | ZFS-подобные фичи в ядре | в Linux 6.17 стабильно последняя в SQLite на 2/4/8 потоках [1]; в тесте копирования заняла на **7% больше** блоков, чем btrfs [2] |
| **XFS** | скорость, зрелость | стабильно в лидерах вместе с ext4 [1]; нет снапшотов и сжатия |
| **OpenZFS** | целостность, снапшоты | первая в SQLite [1], но вне ядра и тяжелее по памяти |
| **EROFS** | сжатые экстенты по 4 КиБ, предсказуемое чтение | random-read тест: **848 мс** при extent 4K против **941 мс** у squashfs с блоком 128K [3] |

Два независимых вывода, которые важны для решений:

1. **Контрольные суммы решают.** В тесте с имитацией тихой порчи данных все
   checksumming-ФС (btrfs, bcachefs, OpenZFS, NTFS, ReFS) вернули файл целым,
   а XFS и ext4 поверх md/LVM отдали повреждённые данные с кодом 0 [4].
2. **EROFS — не «меньше размером», а «предсказуемее по чтению».** У squashfs
   сжатие идёт блоками по 128 КиБ: чтобы прочитать 300-байтовый файл, ядро
   разжимает весь блок. У EROFS экстенты по 4 КиБ [3][5]. Цена — размер:
   Fedora при переходе live-образов на EROFS получила **2.7 ГиБ против 2.0 ГиБ**
   у squashfs+xz [5].

**Решение**: btrfs + zstd:15 для установленной системы (снапшоты, откат,
контрольные суммы), EROFS для read-only базы и live. Размер ISO вырастет,
поэтому уровень сжатия проверяем отдельно (см. раздел 9).

## 2. Загрузка: где реально уходит время

Типичный профиль современной системы (openSUSE, холодный старт):

```
3.200 s firmware + 0.458 s loader + 0.325 s kernel + 1.379 s initrd + 2.435 s userspace
```

То есть **прошивка — самый большой кусок**, и она вне нашего контроля [6].
Отсюда следствие: спорить о 100 мс загрузчика бессмысленно, пока мы не убрали
лишний initramfs и лишние юниты.

Что даёт systemd-sysupdate (systemd 262, статус **experimental**):

- обновляет **набор** ресурсов как одно целое: корневой раздел + verity-раздел +
  образ ядра [7];
- A/B (и A/B/C) — новая версия пишется в отдельный слот, активируется после
  полной записи [7];
- проверяет загрузки криптографически (`--verify=yes` по умолчанию) и умеет
  докачивать недокачанное при следующем запуске [7];
- разделы сам не создаёт — для этого `systemd-repart` [7].

**Ловушка, которую надо не допустить**: если initramfs встроен в ядро и уже
сжат, не надо сжимать его второй раз — иначе образ растёт, а распаковка
удваивается [8].

**Решение**: установленная система — без initramfs (Booster только при
LUKS/resume); live — свой busybox-initramfs с zstd; загрузчик — UKI +
`bulba-boot`, таймаут 0.

## 3. Производительность: ядро и юзерленд

CachyOS как ориентир (их собственные описания пакетов и блог):

- ядро собирается с **ThinLTO + AutoFDO + Propeller** [9];
- с ноября 2026 — сборка ядра **Rust вместе с ThinLTO**, готовые модули NVIDIA
  под свои ядра, `mutter` с патчами tearing [10].

Что это даёт на практике: AutoFDO использует профиль реальной нагрузки, а не
синтетику; выигрыш заметен на планировщике, сетевом стеке и ФС. Требует
инфраструктуры: снять профиль → пересобрать → проверить регрессии.

**Решение**: P1 — ThinLTO+AutoFDO для нашего ядра, с приёмкой «boot −10%,
1% low не хуже». Юзерленд — варианты x86-64-v3/v4 с fallback на v1.

## 4. Игры: минимум задержки

- **gamescope** устраняет разрыв и tearing одновременно — это стандарт для
  SteamOS-подобного режима [11].
- **NTSync** — драйвер в ядре, нативная реализация Windows-примитивов
  синхронизации; заменяет esync/fsync и считается главным улучшением 2026 для
  Wine/Proton [12].
- VRR нужно включать отдельно: gamescope сам его не активирует [11].

**Решение**: gamescope + NTSync + Proton обязательны; VRR — переключатель в
настройках, а не «по умолчанию везде».

## 5. Питание и сон: самое недооценённое

Проект BOP (Framework 16, Ryzen 7940HS, 61 Вт·ч) даёт **−4…−8 Вт** и рост
автономности с **5–6 до 8–12 часов**; ключевые находки [13]:

| Что | До | После | Эффект |
|---|---|---|---|
| `acpi.ec_no_wakeup=1` | не задан | задан | −5…7% слива в сне |
| platform_profile | performance | low-power | −1…−2 Вт в простое |
| EPP | balance_performance | balance_power | −1…−3 Вт |
| ASPM | default | powersupersave | −0.5…−1 Вт |
| runtime PM PCI | 36 устройств «on» | все «auto» | −0.5 Вт |
| Wi-Fi power save | off | on | −0.5 Вт |
| дискретная GPU не в D3cold | — | D3cold | −5…−8 Вт |

И отдельно: **TLP на AMD вреден** — его дефолты настроены под Intel и воюют с
`amd-pstate`; Framework и инженеры AMD прямо не рекомендуют его [13].

`s2idle` против `deep`: s2idle безопаснее, но на части прошивок сливает больше;
выбор обязан быть **по модели**, а не глобально [14].

**Решение**: перенести логику BOP в наш `bulba-power`: аудит → применение →
откат, профили по DMI, EPP по уровню заряда, `acpi.ec_no_wakeup=1` и
`rtc_cmos.use_acpi_alarm=1` в cmdline, замер `%/ч` на реальном ноутбуке.

## 6. Целостность: от подписи загрузчика к подписи всей системы

Модель Fedora/bootc «sealed image»:

- образ собирается как composefs-репозиторий с **fs-verity**;
- digest образа **вшивается в cmdline UKI** и обязателен при загрузке;
- подписаны и UKI, и systemd-boot, поэтому подпись покрывает каждый файл [15][16].

Это следующий шаг после нашего текущего «подписан UKI и загрузчик»: сейчас
подпись не защищает содержимое `/usr`, только код загрузки.

**Решение**: P1 — `dm-verity + veritysig` как дешёвый шаг (хеш в cmdline,
проверка блоков), затем composefs для полной модели. TPM2 (PCR 7 + 11) — для
авторазблокировки LUKS только при неизменной цепочке.

## 7. UX: пороги, которые нельзя нарушать

Нильсен: **0.1 с** — ощущение «это сделал я»; **1 с** — сохраняется поток
мышления; **10 с** — предел удержания внимания, дальше человек теряет контекст
[17].

Отсюда жёсткие следствия для дистрибутива:

| Порог | Что обязан уложиться |
|---|---|
| 0.1 с | отклик на клик, переключение воркспейса, открытие Spotlight |
| 1 с | открытие настроек, переключение вкладки в Center, старт терминала |
| 10 с | установка до первого интерактивного экрана; загрузка до рабочего стола |

Наши цели (live ≤5 с, installed ≤3 с) укладываются в «поток», а не в «предел
внимания» — это правильный уровень для 2026.

Правила, которые проверяются скриншотами и секундомером:

- ни одной строки текста при загрузке;
- один образ (картошка) на загрузке, в установщике и в шелле;
- установка ≤6 действий, все личные вопросы — в OOBE;
- восстановление — удержание `R`, независимо от состояния системы;
- любая настройка ≤2 клика;
- ошибка = человеческая фраза + что делать.

## 8. Проблемы Linux, которые мы можем решить первыми

| Проблема | Наше решение | Проверка |
|---|---|---|
| Доверие к пакетам (AUR-инциденты) | `bulb`: рецепты, BLAKE3, подписи, sandbox без сети | e2e с подменой хеша |
| Secure Boot требует ручного enroll | свои ключи + один шаг в установщике, затем проверка | загрузка с включённым SB |
| Батарея и сон «как получится» | per-model профили в духе BOP | `%/ч` на ноутбуке |
| Драйверы «повезёт/не повезёт» | полный firmware + prune по железу | установка на 3 разных машинах |
| HDR только в экспериментах | ждём: протокол color-management уже влит, KDE/GNOME/gamescope реализуют [18] | HDR-монитор, gamescope |
| Обновления ломают систему | A/B + sysupdate + откат | обрыв питания в середине записи |
| Нет «одной кнопки» восстановления | recovery-раздел + пункт меню | загрузка в recovery без носителя |

## 9. Приоритеты и приёмка

| Шаг | Работа | Приёмка |
|---|---|---|
| P0 | EROFS для live и базы | random-read 4K не хуже squashfs, установка не дольше, размер зафиксирован |
| P0 | A/B + `systemd-sysupdate` + `repart` | обрыв питания на любом шаге → система грузится в старую или новую версию |
| P1 | ThinLTO + AutoFDO | boot −10%, 1% low не хуже |
| P1 | dm-verity/veritysig → composefs | подмена файла в `/usr` → отказ загрузки |
| P1 | BOP-профили питания | −4 Вт и больше в простое на тестовом ноутбуке |
| P2 | TPM2-авторазблокировка | LUKS открывается без пароля только на неизменной цепочке |
| P2 | gamescope + NTSync + VRR | frame-time и input-to-photon измерены |
| P3 | HDR, fractional scaling | по готовности протоколов и нашего композитора |

## 10. Что осталось неизвестным

- Реальный выигрыш AutoFDO на нашем ядре и нашем железе — не измерен.
- Цена EROFS по размеру именно для нашего rootfs (у Fedora +35% к squashfs+xz).
- Поведение s2idle на конкретных моделях ноутбуков — нужен hardware-парк.
- Влияние `acpi.ec_no_wakeup=1` на пробуждение по клавиатуре у разных прошивок.
- HDR в нашем композиторе: протокол есть, реализации нет.

## Ссылки

1. Phoronix, Linux 6.17 filesystem benchmarks — https://www.phoronix.com/review/linux-617-filesystems/2
2. r/bcachefs, small benchmark (7% больше блоков) — https://reddit.com/r/bcachefs/comments/1n6z8st/small_bcachefs_testbench
3. erofs-utils PERFORMANCE.md — https://android.googlesource.com/platform/external/erofs-utils/+/refs/heads/main/docs/PERFORMANCE.md
4. Checksums Won (2026) — https://wordpress.padoka.org/2026/09/25/checksums-won-btrfs-bcachefs-openzfs-xfs-ntfs-and-refs-in-late-2026
5. Fedora live: squashfs → EROFS — https://prohoster.info/en/blog/news/live-sborki-fedora-namereny-perevesti-so-squashfs-na-erofs
6. openSUSE forum: профиль загрузки — https://forums.opensuse.org/t/whats-your-systemd-analyze-boot-time/190995
7. systemd-sysupdate(8), systemd 262 — https://www.freedesktop.org/software/systemd/man/latest/systemd-sysupdate.html
8. Bootlin, boot-time training (двойное сжатие initramfs) — https://bootlin.com/doc/training/boot-time/boot-time-slides.pdf
9. CachyOS kernel package description — https://packages.cachyos.org/package/cachyos-v3/x86_64_v3/linux-cachyos
10. CachyOS November 2026 release — https://cachyos.org/blog/2611-november-release
11. gamescope deep dive (VRR, tearing) — https://github.com/dsrtfbbg379/gamescope-deep-dive
12. NTSync в Linux-играх 2026 — https://www.digitnaut.com/2026/05/ntsync-linux-gaming.html
13. BOP: Battery Optimization Project — https://github.com/yv-was-taken/bop
14. Linux power management, s2idle vs deep — https://linuxdork.com/blog/linux-power-management-battery-life
15. Fedora Magazine, sealed atomic desktops — https://fedoramagazine.org/sealed-atomic-desktops-test-images/
16. Red Hat, sealed images и fs-verity — https://redhat.com/en/blog/how-sealed-images-red-hat-enterprise-linux-extend-os-integrity-boot-runtime
17. Jakob Nielsen, Time Scales of UX — https://jakobnielsenphd.substack.com/p/time-scale-ux
18. Wayland color management / HDR timeline — https://youngju.dev/blog/2026-07-17-wayland-color-management-hdr-shipping-timeline-xserver.en

## 11. Измерено на нашем дереве (2026-12-01)

Сравнение на одном и том же rootfs (`buildroot/output/target`, 190 МБ `libxul.so`,
холодный кэш, случайное чтение 4 КиБ, iodepth 16):

| Образ | Размер | IOPS (4К, cold) | p50 | p99 |
|---|---:|---:|---:|---:|
| **squashfs zstd-22, блок 1 МиБ** | **1.58 ГБ** | **10 215** | **57.6 µs** | 44 ms |
| EROFS lz4hc-12 | 2.02 ГБ (+28%) | 3 104 | 2.0 ms | 22 ms |
| EROFS lzma-9 | 1.73 ГБ (+9%) | 1 062 | 13.0 ms | 33 ms |
| EROFS zstd-19 | 1.77 ГБ (+12%) | 12 755 | 823 µs | **3.0 ms** |

Вывод: **на нашем сжатии EROFS проигрывает squashfs в 3–10 раз по холодному
случайному чтению и при этом больше по размеру.** Причина — squashfs с блоками
1 МиБ и zstd-22 разжимает быстрее, чем EROFS с lz4hc/lzma при большем объёме
чтения с диска. Ранние ожидания «EROFS быстрее» опирались на чужие замеры с
lz4 и 4К-экстентами на eMMC, а не на NVMe с агрессивным zstd.

Решение: **squashfs остаётся** для live и read-only базы. EROFS пересматриваем
только если zstd-вариант в ядре покажет иной результат; сейчас проверяем именно
его (`CONFIG_EROFS_FS_ZIP_ZSTD=y`, пересборка ядра).

### Уточнение по EROFS zstd

После включения `CONFIG_EROFS_FS_ZIP_ZSTD` вариант zstd-19 дал **12 755 IOPS**
(лучше squashfs на 25%) и **p99 3.0 мс против 44 мс** у squashfs — то есть в
15 раз лучше худший случай. Но медиана хуже (823 µs против 58 µs), а размер
**+12%** (1.77 против 1.58 ГБ).

Практический вывод: squashfs с блоками 1 МиБ хорош на последовательном чтении и
на медиане, EROFS zstd — на хвосте задержек, который и создаёт видимые
подтормаживания при старте приложений. Поэтому:

- **live-ISO остаётся на squashfs** (важны размер и последовательная загрузка);
- **EROFS zstd — кандидат для read-only базы установленной системы**, когда
  появится composefs; выигрыш платим размером, поэтому включаем только вместе
  с этой моделью, а не отдельно.
