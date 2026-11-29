// Re-evaluate the local source addresses only after kernel routing notifications.
// UDP connect performs local route selection without sending a datagram.
use std::io;
use std::net::{IpAddr, UdpSocket};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::Duration;
use tokio::io::unix::AsyncFd;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

fn source(bind: &str, destination: &str) -> Option<IpAddr> {
    let socket = UdpSocket::bind(bind).ok()?;
    socket.connect(destination).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

fn sources() -> [Option<IpAddr>; 2] {
    [source("0.0.0.0:0", "1.1.1.1:443"), source("[::]:0", "[2606:4700:4700::1111]:443")]
}

fn notifications() -> io::Result<AsyncFd<OwnedFd>> {
    let raw = unsafe { libc::socket(libc::AF_NETLINK,
        libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, libc::NETLINK_ROUTE) };
    if raw < 0 { return Err(io::Error::last_os_error()); }
    let fd = unsafe { OwnedFd::from_raw_fd(raw) };
    let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    addr.nl_family = libc::AF_NETLINK as _;
    // Linux UAPI rtnetlink.h: LINK, IPV4_IFADDR, IPV4_ROUTE, IPV6_IFADDR, IPV6_ROUTE.
    addr.nl_groups = 1 | 0x10 | 0x40 | 0x100 | 0x400;
    let rc = unsafe { libc::bind(raw, (&addr as *const libc::sockaddr_nl).cast(), std::mem::size_of_val(&addr) as _) };
    if rc < 0 { return Err(io::Error::last_os_error()); }
    AsyncFd::new(fd)
}

fn report(status: &str) {
    let _ = std::fs::write("/dev/.tgws_local_proxy/netwatch",
        format!("{} {}\n", std::process::id(), status));
}

fn update(previous: &mut [Option<IpAddr>; 2], current: [Option<IpAddr>; 2],
          tx: &watch::Sender<CancellationToken>, root: &CancellationToken) {
    if current != *previous {
        *previous = current;
        crate::attempts::network_changed();
        tx.send_replace(root.child_token()).cancel();
        crate::linfo!("Network path changed; reconnecting local sessions");
    }
}

pub fn sessions(root: CancellationToken) -> watch::Receiver<CancellationToken> {
    let (tx, rx) = watch::channel(root.child_token());
    let fd = match notifications() {
        Ok(fd) => fd,
        Err(e) => { report("unavailable"); crate::lwarn!("Network notifications unavailable: {}", e); return rx; }
    };
    report("active");
    let mut previous = sources();
    tokio::spawn(async move {
        let mut buf = [0u8; 4096];
        loop {
            tokio::select! {
                _ = root.cancelled() => break,
                ready = fd.readable() => {
                    let Ok(mut guard) = ready else { break };
                    match guard.try_io(|fd| {
                        let n = unsafe { libc::recv(fd.get_ref().as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
                        if n < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
                    }) {
                        Err(_) => continue,
                        Ok(Err(e)) if e.raw_os_error() != Some(libc::ENOBUFS) => {
                            crate::lwarn!("Network notifications stopped: {}", e);
                            break;
                        }
                        _ => {}
                    }
                }
            }
            // Coalesce messages from one handoff before making a decision.
            tokio::time::sleep(Duration::from_millis(180)).await;
            // The address probe below reflects the whole burst. Discard already queued
            // notifications so they do not each add another debounce delay.
            for _ in 0..128 {
                let n = unsafe { libc::recv(fd.get_ref().as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT) };
                if n <= 0 { break; }
            }
            update(&mut previous, sources(), &tx, &root);
        }
        report("stopped");
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_cancels_only_the_old_generation() {
        let root = CancellationToken::new();
        let (tx, rx) = watch::channel(root.child_token());
        let mut previous = [Some("192.0.2.1".parse().unwrap()), None];
        let old = rx.borrow().child_token();
        let same = previous;
        update(&mut previous, same, &tx, &root);
        assert!(!old.is_cancelled());
        update(&mut previous, [Some("198.51.100.2".parse().unwrap()), None], &tx, &root);
        assert!(old.is_cancelled());
        assert!(!rx.borrow().is_cancelled());
        assert!(!root.is_cancelled());
    }
}
