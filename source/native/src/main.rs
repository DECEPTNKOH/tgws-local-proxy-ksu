use std::io::{self, ErrorKind};
use std::process::ExitCode;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Duration;

use tgwsproxy::{cfproxy, config::*, proxy};
use tokio::net::TcpListener;
use tokio::signal::unix::{signal, SignalKind};
use tokio_util::sync::CancellationToken;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (None, None, None) => match run() {
            Ok(code) => code,
            Err(error) => {
                tgwsproxy::config::log_error(&format!("tgws: {error}"));
                ExitCode::FAILURE
            }
        },
        (Some(command), Some(fd), None) if command == "lock-fd" || command == "check-lock-fd" => {
            let fd = match fd.to_str() {
                Some("8") => 8,
                Some("9") => 9,
                _ => return ExitCode::FAILURE,
            };
            // The caller opened this descriptor. The lock stays with its
            // open file description until the caller closes the descriptor.
            let probe = command == "check-lock-fd";
            let mut lock: libc::flock = unsafe { std::mem::zeroed() };
            lock.l_type = libc::F_WRLCK as _;
            lock.l_whence = libc::SEEK_SET as _;
            let op = if probe {
                libc::F_OFD_GETLK
            } else {
                libc::F_OFD_SETLK
            };
            if unsafe { libc::fcntl(fd, op, &mut lock) } == 0 {
                if probe && lock.l_type != libc::F_UNLCK as libc::c_short {
                    return ExitCode::from(75);
                }
                return ExitCode::SUCCESS;
            }
            let error = io::Error::last_os_error();
            if matches!(error.raw_os_error(), Some(libc::EAGAIN | libc::EACCES)) {
                ExitCode::from(75)
            } else {
                eprintln!("tgws: cannot lock descriptor {fd}: {error}");
                ExitCode::FAILURE
            }
        }
        (Some(command), None, None) if command == "attempts" => match tgwsproxy::attempts::read() {
            Ok(text) => { print!("{text}"); ExitCode::SUCCESS },
            Err(_) => ExitCode::FAILURE,
        },
        _ => ExitCode::FAILURE,
    }
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn run() -> io::Result<ExitCode> {
    let executable = std::env::current_exe()?;
    let module = executable.parent().ok_or_else(|| {
        io::Error::new(ErrorKind::InvalidInput, "Cannot determine module directory")
    })?;
    let mut key = match std::fs::read_to_string(module.join("secret.txt")) {
        Ok(key) => key,
        Err(error) => {
            log_error(&format!("Cannot read proxy key: {error}"));
            return Ok(ExitCode::from(78));
        }
    };
    if key.ends_with('\n') {
        key.pop();
        if key.ends_with('\r') {
            key.pop();
        }
    }
    if key.len() != 32 || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        log_error("Invalid proxy key");
        return Ok(ExitCode::from(78));
    }

    let mut term = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut hangup = signal(SignalKind::hangup())?;

    const HOST: &str = "127.0.0.1";
    let listener = match TcpListener::bind((HOST, DEFAULT_PORT)).await {
        Ok(listener) => listener,
        Err(error) if error.kind() == ErrorKind::AddrInUse => {
            log_error("Local proxy port is already in use");
            return Ok(ExitCode::from(98));
        }
        Err(error) => return Err(error),
    };
    if let Err(error) = tgwsproxy::attempts::listen() { log_warn(&format!("Diagnostics unavailable: {error}")); }
    *PROXY_SECRET.write() = key;
    POOL_SIZE.store(1, Relaxed);
    BUFFER_SIZE.store(0, Relaxed);
    RECV_BUF.store(128 * 1024, Relaxed);
    SEND_BUF.store(128 * 1024, Relaxed);
    DISABLE_SECURE.store(false, Relaxed);
    CFPROXY.write().cache_dir = module.join("cache").to_string_lossy().into_owned();
    init_logging(false);
    cfproxy::init_cfproxy_domains();

    let cancel = CancellationToken::new();
    let pools = Arc::new(proxy::ProxyPools::new(cancel.clone()));
    let proxy = proxy::run_proxy(
        pools,
        HOST.to_owned(),
        DEFAULT_PORT,
        Default::default(),
        cancel.clone(),
        listener,
    );
    tokio::pin!(proxy);
    tokio::select! {
        result = &mut proxy => return result.map(|_| ExitCode::SUCCESS),
        _ = term.recv() => {},
        _ = interrupt.recv() => {},
        _ = hangup.recv() => {},
    }
    cancel.cancel();
    match tokio::time::timeout(Duration::from_secs(2), proxy).await {
        Ok(result) => result.map(|_| ExitCode::SUCCESS),
        Err(_) => Ok(ExitCode::SUCCESS),
    }
}
