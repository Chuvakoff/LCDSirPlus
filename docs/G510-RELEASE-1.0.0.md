# LCDSirPlus G510 Edition 1.0.0

Stable fork release based on LCDSirPlus 0.4.31. The Windows x64 executable is the exact user-tested Large Display TEST 2 build (8 automated checks passed; layout confirmed on a physical Logitech G510). Upstream version and MIT license are retained.

## Что нового

- Кириллица на LCD, русские сокращения дней недели: ПН, ВТ, СР, ЧТ, ПТ, СБ, ВС.
- Крупные дата и 24-часовые часы, компактные CPU/RAM/GPU/VRAM полосы.
- Температуры CPU/GPU: крупные цифры ×3 и вертикальные подписи; более длинные значения автоматически уменьшаются.
- Переключение между JBL Quantum 400 Game и Realtek через третью LCD-кнопку, иконки наушников/колонок, громкость, индикация Mute.
- Сетевой график с обновлением раз в секунду.
- Классические раскладки 1–3 сохранены.

## Установка / Installation

Close LCDSirPlus, back up the existing EXE, extract the archive and replace LCDSirPlus.exe in your existing installation. Keep your existing configuration; change these settings if the large layout is not already active:

```ini
main_display 4
slot_0 CPU_TEMP
slot_1 GPU_TEMP
slot_2 AUDIO_SWITCH
slot_3 NET_IN_GRAPH
network_graph_ceiling_download_mbps 200
```

The archive includes the original executable checksum and MIT license. This is a community fork release, not an official upstream release.
