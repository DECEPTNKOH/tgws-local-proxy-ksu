# TG WS Local Proxy for KernelSU

Small arm64 KernelSU module that runs the native runtime from the Android fork of TG WS Proxy as a standalone Rust executable. The module has no Android APK, app permissions, analytics, external WebView resources, or Zygisk component.

## Default behavior

- Binds only to `127.0.0.1:1443`.
- Uses the upstream MTProto secret format (`dd` plus 32 hexadecimal characters).
- Prefers TLS for Cloudflare routes and retries over plain WebSocket only after a TLS timeout, matching recent upstream behavior.
- Limits speculative WebSocket preconnect to one socket per active data center (upstream default: four).
- Uses system-managed WS socket buffers and two Tokio worker threads.
- Starts from KernelSU's `service.sh` stage, waits for boot completion, and restarts the native process with capped backoff if it exits.
- Checks the local listener through `/proc/net/tcp`; no periodic `ss` polling is used.
- Keeps process IDs and kernel-backed locks in `/dev/.tgws_local_proxy`. Locks are released when their owning processes exit.
- Backs off unavailable or rate-limited Cloudflare Workers instead of repeatedly dialing them.
- Mirrors the client's FakeTLS cipher and key-share shape, sends compact TLS records, and rejects recently replayed ClientHello values.
- Preserves the secret and manual stop flag during module updates.
- WebUI keeps start/stop, open Telegram, copy connection link, and on-demand diagnostics on one compact screen.

The proxy itself may make outbound connections to Telegram and upstream proxy-domain sources. The WebUI makes no network requests.

The standalone configuration supplies no direct DC IP overrides. Connections therefore enter fallback selection. On demand, diagnostics reports the last successfully opened relay from the current daemon from a PID-tagged record in tmpfs. WSS authenticates the SNI name with bundled Mozilla roots, including when HTTP Host differs. A TLS validation failure ends the attempt.

Network handoff uses Linux routing notifications and local IPv4/IPv6 source address selection. The probes send no payload. A change invalidates existing Telegram sessions while leaving the listener running. Devices that restrict route notifications fall back to normal socket failure detection. The diagnostics field `netwatch` reports monitor availability. The optional fields `cf_setup_ms` and `cf_media_setup_ms` measure selection through the initial relay write for the most recent successful CF connections, grouped by Telegram DC type. They exclude Telegram request processing, transfer time, and media playback.

Media CF connections can prepare one additional same-DC socket for 15 seconds after a successful cold setup. No periodic refill is scheduled. The setup mode reports `warm` for a reused socket and `cold` for a fresh connection. WS TCP dialing gives the alternate IP family a chance after 200 ms when both families are available.

On demand, the root-private diagnostics socket reports in-progress CF handshakes and elapsed stage times, the latest completed attempts, and the first inbound WS payload per session type. Handoff time runs from a detected local source address change until the next successful relay. Samples are per connection and do not identify individual Telegram files.

## Build

Android native baseline: `amurcanov/tg-ws-proxy-android` commit `540e588d15fbdf806f694fbe0b952ff044d39a07`. The Rust runtime is updated with selected server-side fixes from Flowseal `tg-ws-proxy` v1.12.0: Worker rate-limit/network cooldown, TLS-to-plain retry on timeout, and current FakeTLS handshake shaping and replay protection. Desktop-only GUI, H2 transport, and update code are omitted to keep the module small. The Android source and its GPLv3 license are included under `source/native/`; Flowseal's MIT license is included as well.

The Tokio runtime uses two worker threads. The executable limits speculative WebSocket preconnect to one socket per data center and configures system-managed WS socket buffers.

Build requirements include Rust stable with the `aarch64-linux-android` target, Cargo, Android NDK with the API 24 ARM64 clang wrapper, and `zip`.

```sh
export ANDROID_NDK_ROOT=/path/to/android-ndk
./build/build-native.sh
./build/package.sh
```

Packaging creates an `-arm64.zip` for installation through KernelSU Manager and a companion `-source.zip` with the source, lockfile, build scripts, and attribution.

## Install and use

Install the ARM64 ZIP in KernelSU Manager and reboot. The installer copies the secret and manual stop flag from the previous installation when upgrading. Open the module's WebUI to check status and connect Telegram. The Action button toggles the proxy. The listener and process checks establish local readiness. Confirm messaging and media transfer in Telegram.

This build targets arm64 KernelSU. It has not been accepted on a physical OnePlus 15 / ColorOS 17 device. KernelSU flavor/version, boot mode, SELinux behavior, network handoff, and Android WebView behavior still require device verification.

## ColorOS notes

KernelSU launches the proxy at boot through `service.sh`. Manual starts use a separate session when `setsid` is available. Session separation does not change cgroup membership. If the daemon stops after screen-off, inspect the WebUI diagnostics and the bounded Android system log with `logcat -d -s TgWsProxy`. The module creates no private log files.

Do not add a blanket `chcon` step. KernelSU applies module file permissions and SELinux contexts during installation; custom contexts should only be added to files that specifically require them.

## License and attribution

The native engine and Android fork are distributed under GPLv3. Flowseal's upstream project is MIT. See `LICENSE`, `LICENSE-FLOWSEAL`, and `source/native/LICENSE` for attribution and license texts.
