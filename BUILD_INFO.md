# Build record

- Android source repository: `https://github.com/amurcanov/tg-ws-proxy-android`
- Android source commit: `540e588d15fbdf806f694fbe0b952ff044d39a07`
- Flowseal upstream: `https://github.com/Flowseal/tg-ws-proxy`, v1.12.0 commit `3fc8b9ee984fc36f52d59b2323735dc8d681864d`
- Ported upstream changes: `7fb01a7d0515155550f3df801c539480c2fe94bd` (FakeTLS handshake shaping), `0970820f1feb75fc79b652fdc008e0598f4c35e0` (Worker cooldown), `219f38c07d9e17a67553ae0660eb755e0c563db3` and `4a338a0f5f58b1d11360df0b023d2f13eaf1d742` (TLS timeout fallback), `dbc8b7811a1b39f5fd99f3994a8cdfc58e899916` (FakeTLS replay protection)
- Target: `aarch64-linux-android`, API 24, 16 KiB ELF segment alignment
- Compiler: Rust `1.100.1`, Android NDK `r27c` (`27.2.12479018`)
- Native release profile: upstream Cargo release profile (`opt-level=z`, LTO, one codegen unit, panic abort, stripped)
- Module revision: `0.3.10`. Native source matches 0.3.8. On-demand CF phase, handoff and first WS payload diagnostics.
- Local native changes: Tokio runtime workers reduced from four to two; Worker pool refill and failure cooldown ported; CF connects retry over plain WebSocket after a TLS timeout; FakeTLS mirrors cipher/key-share shape, uses compact TLS records, and rejects duplicate ClientHello values using an 8,192-entry cache; the executable limits pool size to one and uses system-managed WS socket buffers.
- Reference 0.3.8 native SHA-256: `9b2219b74b505559bf625402becfc491795a01fe9c6a4a7f6d16eafb642d4db1`
- Device acceptance: not performed; requires OnePlus 15 / exact ColorOS 17 and KernelSU build.
