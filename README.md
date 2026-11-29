# TG WS Local Proxy for KernelSU

Локальный MTProto → WebSocket прокси для Telegram под KernelSU (только arm64).

**Модуль оптимизирован и протестирован под OnePlus 15 / ColorOS 17.**  
На других устройствах может потребоваться дополнительная проверка таймаутов и поведения сети.

## Возможности

- Слушает только `127.0.0.1:1443`
- Маршрут через Cloudflare Workers (`cf-ws`) с fallback на обычный TCP
- Автоматическое переподключение при смене сети (Wi-Fi ↔ мобильный)
- WebUI: запуск/остановка, подключение Telegram, копирование ссылки, диагностика
- Уменьшенные таймауты подключения для более быстрого cold-start
- Нет APK, нет лишних разрешений, нет Zygisk

## Установка

1. Скачай последний `TG-WS-Local-Proxy-KSU-*-arm64.zip` из [Releases](https://github.com/DECEPTNKOH/tgws-local-proxy-ksu/releases)
2. Установи через KernelSU Manager
3. Перезагрузи устройство
4. Открой WebUI модуля → «Открыть Telegram»

## Обновление через KernelSU

Модуль поддерживает `update.json`. После появления релиза KernelSU Manager сможет предложить обновление.

## Сборка

```sh
export ANDROID_NDK_ROOT=/path/to/android-ndk
./build/build-native.sh
./build/package.sh
На Termux сборка возможна с обёрткой clang (см. историю).
Лицензия
Модуль и Android-порт — GPLv3
Портированные части из Flowseal/tg-ws-proxy — MIT
Автор
Локальный модуль KernelSU, оптимизированный под OnePlus 15 / ColorOS 17.
