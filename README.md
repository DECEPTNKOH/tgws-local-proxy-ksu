# TG WS Local Proxy for KernelSU

Локальный MTProto → WebSocket прокси для Telegram под KernelSU (только arm64).

Модуль разрабатывался с учётом особенностей OnePlus 15 / ColorOS 17 (16 KiB page size, поведение сети при переключении Wi-Fi/мобильный). Полная приёмка на всех устройствах не проводилась.

## Возможности

- Слушает только `127.0.0.1:1443`
- Маршрут через Cloudflare Workers (`cf-ws`) с fallback на TCP
- Автоматическое переподключение при смене сети
- WebUI: старт/стоп, подключение Telegram, диагностика
- Уменьшенные таймауты для более быстрого cold-start
- Нет APK, нет Zygisk, нет лишних разрешений

## Установка

1. Скачай `TG-WS-Local-Proxy-KSU-*-arm64.zip` из [Releases](https://github.com/DECEPTNKOH/tgws-local-proxy-ksu/releases)
2. Установи через KernelSU Manager
3. Перезагрузись
4. Открой WebUI модуля

## Диагностика

```sh
logcat -s TgWsProxy
/data/adb/modules/tgws_local_proxy/control.sh status
/data/adb/modules/tgws_local_proxy/control.sh diagnostics
Супервизор перезапускает процесс с экспоненциальной задержкой (2–30 с).
Флаг manual.stop сохраняется после перезагрузки — прокси не поднимется сам, пока не нажмёшь «Старт» в WebUI.
Обновления
update.json + updateJson в module.prop позволяют KernelSU предлагать обновления.
Сборка
export ANDROID_NDK_ROOT=/path/to/ndk
./build/build-native.sh
./build/package.sh
Лицензия
GPLv3 (модуль и Android-порт) + MIT (части из Flowseal/tg-ws-proxy).
