// Per-attempt timings; the snapshot is generated only on a diagnostics request.
use std::{collections::BTreeMap, future::Future, io, sync::Mutex, time::Instant};
use once_cell::sync::Lazy;
use tokio::{io::AsyncWriteExt, net::UnixListener};

const SOCKET: &str = "/dev/.tgws_local_proxy/attempts.sock";
const PHASES: [&str; 6] = ["queue", "dns", "tcp", "tls", "ws", "doh"];
pub enum Phase { Queue, Dns, Tcp, Tls, Ws, Doh }
struct Attempt {
    kind: &'static str,
    began: Instant,
    changed: Instant,
    phase: usize,
    elapsed: [u128; 6],
}
#[derive(Default)]
struct State {
    serial: u64,
    handoff: Option<Instant>,
    handoff_ms: Option<u128>,
    first_ws_ms: [Option<u128>; 2],
    active: BTreeMap<u64, Attempt>,
    last: BTreeMap<&'static str, String>,
}
static STATE: Lazy<Mutex<State>> = Lazy::new(|| Mutex::new(State::default()));
struct Entry(u64);
tokio::task_local! { static ENTRY: Entry; }
impl Drop for Entry {
    fn drop(&mut self) { STATE.lock().unwrap().active.remove(&self.0); }
}
pub async fn track<T>(kind: &'static str, work: impl Future<Output=T>) -> T {
    let id = {
        let mut state = STATE.lock().unwrap();
        state.serial += 1;
        let id = state.serial;
        let now = Instant::now();
        state.active.insert(id, Attempt { kind, began: now, changed: now, phase: Phase::Queue as usize, elapsed: [0;6] });
        id
    };
    ENTRY.scope(Entry(id), work).await
}
pub fn phase(next: Phase) {
    let _ = ENTRY.try_with(|entry| {
        if let Some(a) = STATE.lock().unwrap().active.get_mut(&entry.0) {
            a.elapsed[a.phase] += a.changed.elapsed().as_millis();
            a.changed = Instant::now();
            a.phase = next as usize;
        }
    });
}
pub fn completed(ok: bool) {
    let _ = ENTRY.try_with(|entry| {
        let mut state = STATE.lock().unwrap();
        if let Some(mut a) = state.active.remove(&entry.0) {
            a.elapsed[a.phase] += a.changed.elapsed().as_millis();
            let detail = PHASES.iter().zip(a.elapsed).map(|(phase, ms)| format!("{phase}:{ms}")).collect::<Vec<_>>().join(",");
            state.last.insert(a.kind, format!("{} {}", if ok {"ok"} else {"failed"}, detail));
        }
    });
}
pub fn network_changed() {
    let mut state = STATE.lock().unwrap();
    state.handoff = Some(Instant::now());
    state.handoff_ms = None;
}
pub fn relay_ready() {
    let mut state = STATE.lock().unwrap();
    if let Some(started) = state.handoff.take() {
        state.handoff_ms = Some(started.elapsed().as_millis());
    }
}
pub fn first_payload(media: bool, began: Instant) {
    STATE.lock().unwrap().first_ws_ms[media as usize] = Some(began.elapsed().as_millis());
}
fn snapshot() -> String {
    use std::fmt::Write;
    let state = STATE.lock().unwrap();
    let mut out = format!("cf_active={}\n", state.active.len());
    if let Some(began) = state.handoff {
        let _ = writeln!(out, "handoff_waiting_ms={}", began.elapsed().as_millis());
    } else if let Some(ms) = state.handoff_ms {
        let _ = writeln!(out, "handoff_relay_ms={ms}");
    }
    for (name, sample) in ["ws_first_payload_ms", "ws_media_first_payload_ms"].iter().zip(state.first_ws_ms) {
        if let Some(ms) = sample { let _ = writeln!(out, "{name}={ms}"); }
    }
    for (i, a) in state.active.values().take(8).enumerate() {
        let _ = writeln!(out, "cf_active_{}={} {} stage_ms={} total_ms={}", i+1, a.kind, PHASES[a.phase], a.changed.elapsed().as_millis(), a.began.elapsed().as_millis());
    }
    for (kind, detail) in &state.last { let _ = writeln!(out, "cf_last_{kind}={detail}"); }
    out
}
pub fn listen() -> io::Result<()> {
    let _ = std::fs::remove_file(SOCKET);
    let listener = UnixListener::bind(SOCKET)?;
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let output = snapshot();
            let _ = tokio::time::timeout(std::time::Duration::from_millis(300), stream.write_all(output.as_bytes())).await;
        }
    });
    Ok(())
}
pub fn read() -> io::Result<String> {
    use std::io::Read;
    let socket = std::os::unix::net::UnixStream::connect(SOCKET)?;
    socket.set_read_timeout(Some(std::time::Duration::from_millis(500)))?;
    let mut text = String::new();
    socket.take(8192).read_to_string(&mut text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn snapshot_tracks_phase_and_removes_cancelled_attempts() {
        let attempt = track("test", async { phase(Phase::Tls); std::future::pending::<()>().await });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(10), async {
            tokio::join!(attempt, async { assert!(snapshot().contains("test tls stage_ms=")); });
        }).await.is_err());
        assert!(!snapshot().contains("test tls"));
        track("test", async { phase(Phase::Ws); completed(true); }).await;
        assert!(snapshot().contains("cf_last_test=ok queue:"));
    }
}
