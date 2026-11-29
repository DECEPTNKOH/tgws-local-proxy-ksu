use crate::config::{log_debug, log_warn, STATS};
use hmac::{Hmac, Mac};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use rand::RngCore;
use sha2::Sha256;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;

pub const TLS_RECORD_HANDSHAKE: u8 = 0x16;
pub const TLS_RECORD_CCS: u8 = 0x14;
pub const TLS_RECORD_APPDATA: u8 = 0x17;

const CLIENT_RANDOM_OFFSET: usize = 11;
const CLIENT_RANDOM_LEN: usize = 32;
const SESSION_ID_OFFSET: usize = 44;
const SESSION_ID_LEN: usize = 32;

const TIMESTAMP_TOLERANCE: i64 = 120;
const REPLAY_WINDOW: Duration = Duration::from_secs(2 * TIMESTAMP_TOLERANCE as u64 + 1);
// A bounded cache prevents replay probes while keeping the mobile runtime's
// memory use substantially below the desktop upstream default.
const REPLAY_CACHE_SIZE: usize = 8192;
const TLS_APPDATA_MAX: usize = 16384;
const EXT_KEY_SHARE: u16 = 0x0033;
const GROUP_X25519: u16 = 0x001d;
const GROUP_X25519_MLKEM768: u16 = 0x11ec;
const X25519_MLKEM768_CLIENT_SHARE_LEN: usize = 1216;
const MLKEM768_CIPHERTEXT_LEN: usize = 1088;

const READ_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const READ_RECORD_TIMEOUT: Duration = Duration::from_secs(10);
const MASKING_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const CCS_FRAME: [u8; 6] = [0x14, 0x03, 0x03, 0x00, 0x01, 0x01];

const SH_RANDOM_OFF: usize = 11;

type HmacSha256 = Hmac<Sha256>;

struct ReplayCache {
    expiry: HashMap<[u8; 32], Instant>,
    order: VecDeque<([u8; 32], Instant)>,
}

impl ReplayCache {
    fn new() -> Self {
        Self {
            expiry: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn first_seen(&mut self, client_random: [u8; 32]) -> bool {
        let now = Instant::now();
        while let Some((random, expires)) = self.order.front().copied() {
            if expires > now {
                break;
            }
            self.order.pop_front();
            if self.expiry.get(&random) == Some(&expires) {
                self.expiry.remove(&random);
            }
        }
        if self.expiry.contains_key(&client_random) {
            return false;
        }
        while self.expiry.len() >= REPLAY_CACHE_SIZE {
            if let Some((random, expires)) = self.order.pop_front() {
                if self.expiry.get(&random) == Some(&expires) {
                    self.expiry.remove(&random);
                }
            } else {
                break;
            }
        }
        let expires = now + REPLAY_WINDOW;
        self.expiry.insert(client_random, expires);
        self.order.push_back((client_random, expires));
        true
    }
}

static REPLAY_CACHE: Lazy<Mutex<ReplayCache>> = Lazy::new(|| Mutex::new(ReplayCache::new()));

pub struct FakeTlsStream {
    pub read: Box<dyn AsyncRead + Send + Unpin>,
    pub write: Box<dyn AsyncWrite + Send + Unpin>,
}

fn verify_client_hello(data: &[u8], secret: &[u8]) -> Option<([u8; 32], [u8; 32], i64)> {
    if data.len() < 43 {
        return None;
    }
    if data[0] != TLS_RECORD_HANDSHAKE {
        return None;
    }
    if data[5] != 0x01 {
        return None;
    }

    let mut client_random = [0u8; 32];
    client_random
        .copy_from_slice(&data[CLIENT_RANDOM_OFFSET..CLIENT_RANDOM_OFFSET + CLIENT_RANDOM_LEN]);

    let mut zeroed = data.to_vec();
    for b in &mut zeroed[CLIENT_RANDOM_OFFSET..CLIENT_RANDOM_OFFSET + CLIENT_RANDOM_LEN] {
        *b = 0;
    }

    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    mac.update(&zeroed);
    let expected = mac.finalize().into_bytes();

    let mismatch = expected[..28]
        .iter()
        .zip(&client_random[..28])
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    if mismatch != 0 {
        return None;
    }

    let mut ts_bytes = [0u8; 4];
    for i in 0..4 {
        ts_bytes[i] = client_random[28 + i] ^ expected[28 + i];
    }
    let timestamp = u32::from_le_bytes(ts_bytes) as i64;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if (now - timestamp).abs() > TIMESTAMP_TOLERANCE {
        return None;
    }
    if !REPLAY_CACHE.lock().first_seen(client_random) {
        return None;
    }

    let mut session_id = [0u8; 32];
    if data.len() >= SESSION_ID_OFFSET + SESSION_ID_LEN && data[43] == 0x20 {
        session_id
            .copy_from_slice(&data[SESSION_ID_OFFSET..SESSION_ID_OFFSET + SESSION_ID_LEN]);
    }

    Some((client_random, session_id, timestamp))
}

fn read_u16(data: &[u8], pos: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*data.get(pos)?, *data.get(pos + 1)?]))
}

fn client_hello_preferences(data: &[u8]) -> (Vec<u16>, Option<(u16, usize)>) {
    let mut pos = CLIENT_RANDOM_OFFSET + CLIENT_RANDOM_LEN;
    let Some(session_len) = data.get(pos).copied() else { return (Vec::new(), None) };
    pos += 1 + session_len as usize;

    let Some(suites_len) = read_u16(data, pos).map(usize::from) else { return (Vec::new(), None) };
    pos += 2;
    let Some(suites) = data.get(pos..pos.saturating_add(suites_len)) else { return (Vec::new(), None) };
    let ciphers = suites.chunks_exact(2)
        .map(|v| u16::from_be_bytes([v[0], v[1]]))
        .collect();
    pos += suites_len;

    let Some(compression_len) = data.get(pos).copied() else { return (ciphers, None) };
    pos += 1 + compression_len as usize;
    let Some(extensions_len) = read_u16(data, pos).map(usize::from) else { return (ciphers, None) };
    pos += 2;
    let Some(extensions) = data.get(pos..pos.saturating_add(extensions_len)) else { return (ciphers, None) };

    let mut off = 0usize;
    let mut key_share = None;
    while off + 4 <= extensions.len() {
        let ext_type = u16::from_be_bytes([extensions[off], extensions[off + 1]]);
        let ext_len = u16::from_be_bytes([extensions[off + 2], extensions[off + 3]]) as usize;
        off += 4;
        let Some(ext) = extensions.get(off..off.saturating_add(ext_len)) else { break };
        if ext_type == EXT_KEY_SHARE {
            if let Some(list_len) = read_u16(ext, 0).map(usize::from) {
                let end = 2usize.saturating_add(list_len).min(ext.len());
                let mut share_off = 2usize;
                while share_off + 4 <= end {
                    let group = u16::from_be_bytes([ext[share_off], ext[share_off + 1]]);
                    let key_len = u16::from_be_bytes([ext[share_off + 2], ext[share_off + 3]]) as usize;
                    share_off += 4;
                    if share_off + key_len > end { break; }
                    if group == GROUP_X25519_MLKEM768 && key_len == X25519_MLKEM768_CLIENT_SHARE_LEN {
                        key_share = Some((group, key_len));
                        break;
                    }
                    if group == GROUP_X25519 && key_len == 32 && key_share.is_none() {
                        key_share = Some((group, key_len));
                    }
                    share_off += key_len;
                }
            }
        }
        off += ext_len;
    }
    (ciphers, key_share)
}

fn build_server_hello(
    secret: &[u8],
    client_hello: &[u8],
    client_random: &[u8; 32],
    session_id: &[u8; 32],
) -> Vec<u8> {
    let (ciphers, offered_share) = client_hello_preferences(client_hello);
    let cipher = [0x1301u16, 0x1303, 0x1302]
        .into_iter()
        .find(|candidate| ciphers.contains(candidate))
        .unwrap_or(0x1301);

    let (group, mut key_exchange) = match offered_share {
        Some((GROUP_X25519_MLKEM768, _)) => (GROUP_X25519_MLKEM768, vec![0u8; MLKEM768_CIPHERTEXT_LEN + 32]),
        _ => (GROUP_X25519, vec![0u8; 32]),
    };
    rand::thread_rng().fill_bytes(&mut key_exchange);
    if group == GROUP_X25519 {
        key_exchange[31] &= 0x7f;
    } else {
        key_exchange[MLKEM768_CIPHERTEXT_LEN + 31] &= 0x7f;
    }

    let mut extensions = Vec::with_capacity(key_exchange.len() + 16);
    extensions.extend_from_slice(&[0x00, 0x2b, 0x00, 0x02, 0x03, 0x04]);
    let key_share_len = 4 + key_exchange.len();
    let key_share_extension_len = 2 + key_share_len;
    extensions.extend_from_slice(&EXT_KEY_SHARE.to_be_bytes());
    extensions.extend_from_slice(&(key_share_extension_len as u16).to_be_bytes());
    extensions.extend_from_slice(&(key_share_len as u16).to_be_bytes());
    extensions.extend_from_slice(&group.to_be_bytes());
    extensions.extend_from_slice(&(key_exchange.len() as u16).to_be_bytes());
    extensions.extend_from_slice(&key_exchange);

    let mut hello_body = Vec::with_capacity(42 + extensions.len());
    hello_body.extend_from_slice(&[0x03, 0x03]);
    hello_body.extend_from_slice(&[0u8; 32]);
    hello_body.push(32);
    hello_body.extend_from_slice(session_id);
    hello_body.extend_from_slice(&cipher.to_be_bytes());
    hello_body.push(0);
    hello_body.extend_from_slice(&(extensions.len() as u16).to_be_bytes());
    hello_body.extend_from_slice(&extensions);

    let handshake_len = 4 + hello_body.len();
    let mut response = Vec::with_capacity(5 + handshake_len + 6 + 5 + 160);
    response.extend_from_slice(&[TLS_RECORD_HANDSHAKE, 0x03, 0x03, 0, 0]);
    response.push(0x02);
    response.extend_from_slice(&[(hello_body.len() >> 16) as u8, (hello_body.len() >> 8) as u8, hello_body.len() as u8]);
    response.extend_from_slice(&hello_body);
    let record_len = (response.len() - 5) as u16;
    response[3..5].copy_from_slice(&record_len.to_be_bytes());
    response.extend_from_slice(&CCS_FRAME);

    let encrypted_size = 64 + (rand::thread_rng().next_u32() % 97) as usize;
    let mut encrypted_data = vec![0u8; encrypted_size];
    rand::thread_rng().fill_bytes(&mut encrypted_data);
    response.push(TLS_RECORD_APPDATA);
    response.extend_from_slice(&[0x03, 0x03]);
    response.extend_from_slice(&(encrypted_size as u16).to_be_bytes());
    response.extend_from_slice(&encrypted_data);

    let mut mac = HmacSha256::new_from_slice(secret).unwrap();
    mac.update(client_random);
    mac.update(&response);
    let server_random = mac.finalize().into_bytes();

    let mut final_bytes = response;
    final_bytes[SH_RANDOM_OFF..SH_RANDOM_OFF + 32].copy_from_slice(&server_random);
    final_bytes
}

fn wrap_tls_record(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 5 * (data.len() / TLS_APPDATA_MAX + 1));
    let mut offset = 0;
    while offset < data.len() {
        let end = std::cmp::min(offset + TLS_APPDATA_MAX, data.len());
        let chunk = &data[offset..end];
        out.push(TLS_RECORD_APPDATA);
        out.push(0x03);
        out.push(0x03);
        out.push((chunk.len() >> 8) as u8);
        out.push(chunk.len() as u8);
        out.extend_from_slice(chunk);
        offset = end;
    }
    out
}

struct TlsRecordReader {
    inner: ReadHalf<TcpStream>,
    buf: Vec<u8>,
    pos: usize,
    read_left: usize,
}

impl TlsRecordReader {
    fn new(inner: ReadHalf<TcpStream>) -> Self {
        TlsRecordReader {
            inner,
            buf: Vec::new(),
            pos: 0,
            read_left: 0,
        }
    }

    fn compact(&mut self) {
        if self.pos > 0 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
    }

    fn next_payload(
        &mut self,
    ) -> Pin<Box<dyn Future<Output = std::io::Result<Vec<u8>>> + Send + '_>> {
        Box::pin(async move {
            loop {
                if self.read_left > 0 {
                    let want = std::cmp::min(self.read_left, 16384);
                    let mut chunk = vec![0u8; want];
                    let n = self.inner.read(&mut chunk).await?;
                    if n == 0 {
                        return Ok(Vec::new());
                    }
                    chunk.truncate(n);
                    self.read_left -= n;
                    return Ok(chunk);
                }

                let mut hdr = [0u8; 5];
                self.inner.read_exact(&mut hdr).await?;
                let rtype = hdr[0];
                let rec_len = u16::from_be_bytes([hdr[3], hdr[4]]) as usize;

                if rtype == TLS_RECORD_CCS {
                    if rec_len > 0 {
                        let mut junk = vec![0u8; rec_len];
                        self.inner.read_exact(&mut junk).await?;
                    }
                    continue;
                }

                if rtype != TLS_RECORD_APPDATA {
                    return Ok(Vec::new());
                }

                let want = std::cmp::min(rec_len, 65536);
                let mut chunk = vec![0u8; want];
                let n = self.inner.read(&mut chunk).await?;
                if n == 0 {
                    return Ok(Vec::new());
                }
                chunk.truncate(n);
                if rec_len > n {
                    self.read_left = rec_len - n;
                }
                return Ok(chunk);
            }
        })
    }
}

impl AsyncRead for TlsRecordReader {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let this = self.get_mut();

        loop {
            let avail = this.buf.len() - this.pos;
            if avail > 0 {
                let n = std::cmp::min(avail, buf.remaining());
                let src = &this.buf[this.pos..this.pos + n];
                buf.put_slice(src);
                this.pos += n;
                if this.pos == this.buf.len() {
                    this.buf.clear();
                    this.pos = 0;
                }
                return std::task::Poll::Ready(Ok(()));
            }

            this.compact();
            let polled = {
                let mut fut = this.next_payload();
                Pin::new(&mut fut).poll(cx)
            };
            match polled {
                std::task::Poll::Pending => return std::task::Poll::Pending,
                std::task::Poll::Ready(Err(e)) => {
                    return std::task::Poll::Ready(Err(
                        if e.kind() == std::io::ErrorKind::UnexpectedEof {
                            std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "faketls eof")
                        } else {
                            e
                        },
                    ))
                }
                std::task::Poll::Ready(Ok(payload)) => {
                    if payload.is_empty() {
                        return std::task::Poll::Ready(Ok(()));
                    }
                    this.buf = payload;
                    this.pos = 0;
                }
            }
        }
    }
}

struct TlsRecordWriter {
    inner: WriteHalf<TcpStream>,
}

impl TlsRecordWriter {
    fn new(inner: WriteHalf<TcpStream>) -> Self {
        TlsRecordWriter { inner }
    }
}

impl AsyncWrite for TlsRecordWriter {
    fn poll_write(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        let wrapped = wrap_tls_record(buf);
        match Pin::new(&mut this.inner).poll_write(cx, &wrapped) {
            std::task::Poll::Pending => std::task::Poll::Pending,
            std::task::Poll::Ready(Ok(n)) => {
                std::task::Poll::Ready(Ok(if n >= buf.len() { buf.len() } else { n }))
            }
            std::task::Poll::Ready(Err(e)) => std::task::Poll::Ready(Err(e)),
        }
    }

    fn poll_flush(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

pub async fn server_handshake(
    mut conn: TcpStream,
    first: u8,
    secret: &[u8],
    masking: &str,
    label: &str,
) -> Option<FakeTlsStream> {
    let mut hdr_rest = [0u8; 4];
    match tokio::time::timeout(READ_HANDSHAKE_TIMEOUT, conn.read_exact(&mut hdr_rest)).await {
        Ok(Ok(_)) => {}
        _ => {
            log_debug(&format!("[{}] incomplete TLS record header", label));
            return None;
        }
    }

    let mut tls_header = [0u8; 5];
    tls_header[0] = first;
    tls_header[1..5].copy_from_slice(&hdr_rest);
    let record_len = u16::from_be_bytes([tls_header[3], tls_header[4]]) as usize;

    let mut body = vec![0u8; record_len];
    match tokio::time::timeout(READ_RECORD_TIMEOUT, conn.read_exact(&mut body)).await {
        Ok(Ok(_)) => {}
        _ => {
            log_debug(&format!("[{}] incomplete TLS record body", label));
            return None;
        }
    }

    let mut client_hello = Vec::with_capacity(5 + record_len);
    client_hello.extend_from_slice(&tls_header);
    client_hello.extend_from_slice(&body);

    match verify_client_hello(&client_hello, secret) {
        Some((client_random, session_id, ts)) => {
            log_debug(&format!("[{}] Fake TLS handshake ok (ts={})", label, ts));
            let server_hello = build_server_hello(secret, &client_hello, &client_random, &session_id);
            if conn.write_all(&server_hello).await.is_err() {
                return None;
            }
            let _ = conn.flush().await;

            let (r, w) = tokio::io::split(conn);
            Some(FakeTlsStream {
                read: Box::new(TlsRecordReader::new(r)),
                write: Box::new(TlsRecordWriter::new(w)),
            })
        }
        None => {
            log_debug(&format!(
                "[{}] Fake TLS verify failed (size={} rec={}) -> masking",
                label,
                client_hello.len(),
                record_len
            ));
            proxy_to_masking_domain(conn, client_hello, masking, label).await;
            None
        }
    }
}

async fn proxy_to_masking_domain(conn: TcpStream, initial: Vec<u8>, domain: &str, label: &str) {
    let upstream = match tokio::time::timeout(
        MASKING_CONNECT_TIMEOUT,
        TcpStream::connect((domain, 443u16)),
    )
    .await
    {
        Ok(Ok(s)) => s,
        _ => {
            log_warn(&format!(
                "[{}] masking: cannot connect to {}:443",
                label, domain
            ));
            return;
        }
    };

    log_debug(&format!("[{}] masking -> {}:443", label, domain));
    STATS
        .connections_masked
        .fetch_add(1, Ordering::Relaxed);

    let mut upstream = upstream;
    if upstream.write_all(&initial).await.is_err() {
        return;
    }

    let (mut c_read, mut c_write) = tokio::io::split(conn);
    let (mut u_read, mut u_write) = tokio::io::split(upstream);

    let up = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut c_read, &mut u_write).await;
        let _ = u_write.shutdown().await;
    });
    let down = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut u_read, &mut c_write).await;
        let _ = c_write.shutdown().await;
    });

    let _ = tokio::join!(up, down);
}
