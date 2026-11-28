//! Listen for WS / WSJT-X, and optionally repeat every datagram to other programs.
//!
//! WS sends to a single address. On Linux, two programs cannot both take a
//! full copy of those datagrams by sharing the port — the kernel would split
//! them. BandTime is the one listener. When sharing is on, it repeats the
//! original datagrams to each program and sends anything those programs
//! answer back to WS.

use crate::protocol::{self, Decode, Message};
use socket2::{Domain, Protocol, Socket, Type};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub enum NetEvent {
    Listening(SocketAddr),
    BindError(String),
    Heartbeat { id: String, version: String },
    Status { dial_hz: u64, mode: String, de_call: String },
    Decode(Decode),
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelaySnapshot {
    pub ws: Option<SocketAddr>,
    pub copies: u64,
    pub replies: u64,
    pub last_error: String,
}

#[derive(Clone)]
pub struct Relay {
    inner: Arc<RelayInner>,
}

struct RelayInner {
    enabled: AtomicBool,
    targets: Mutex<Vec<SocketAddr>>,
    ws: Mutex<Option<SocketAddr>>,
    copies: AtomicU64,
    replies: AtomicU64,
    last_error: Mutex<String>,
}

impl Relay {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RelayInner {
                enabled: AtomicBool::new(false),
                targets: Mutex::new(Vec::new()),
                ws: Mutex::new(None),
                copies: AtomicU64::new(0),
                replies: AtomicU64::new(0),
                last_error: Mutex::new(String::new()),
            }),
        }
    }

    pub fn set(&self, enabled: bool, targets: Vec<SocketAddr>) {
        self.inner.enabled.store(enabled, Ordering::Relaxed);
        *self.lock(&self.inner.targets) = targets;
    }

    pub fn reset_counts(&self) {
        *self.lock(&self.inner.ws) = None;
        self.inner.copies.store(0, Ordering::Relaxed);
        self.inner.replies.store(0, Ordering::Relaxed);
        *self.lock(&self.inner.last_error) = String::new();
    }

    pub fn snapshot(&self) -> RelaySnapshot {
        RelaySnapshot {
            ws: *self.lock(&self.inner.ws),
            copies: self.inner.copies.load(Ordering::Relaxed),
            replies: self.inner.replies.load(Ordering::Relaxed),
            last_error: self.lock(&self.inner.last_error).clone(),
        }
    }

    fn enabled(&self) -> bool {
        self.inner.enabled.load(Ordering::Relaxed)
    }

    fn targets(&self) -> Vec<SocketAddr> {
        self.lock(&self.inner.targets).clone()
    }

    fn set_ws(&self, addr: SocketAddr) {
        *self.lock(&self.inner.ws) = Some(addr);
    }

    fn ws(&self) -> Option<SocketAddr> {
        *self.lock(&self.inner.ws)
    }

    fn note_error(&self, msg: String) {
        *self.lock(&self.inner.last_error) = msg;
    }

    fn clear_error(&self) {
        self.lock(&self.inner.last_error).clear();
    }

    fn lock<'a, T>(&'a self, m: &'a Mutex<T>) -> std::sync::MutexGuard<'a, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Listener {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn spawn(
    addr: SocketAddr,
    multicast: Option<Ipv4Addr>,
    relay: Relay,
    tx: Sender<NetEvent>,
) -> Listener {
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let thread = thread::spawn(move || run(addr, multicast, relay, tx, stop_thread));
    Listener { stop, thread: Some(thread) }
}

fn run(
    addr: SocketAddr,
    multicast: Option<Ipv4Addr>,
    relay: Relay,
    tx: Sender<NetEvent>,
    stop: Arc<AtomicBool>,
) {
    let socket = match bind(addr, multicast) {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(NetEvent::BindError(e));
            return;
        }
    };
    let fanout = match UdpSocket::bind(fanout_addr(addr)) {
        Ok(s) => s,
        Err(e) => {
            let _ = tx.send(NetEvent::BindError(format!("Could not open the repeater: {e}")));
            return;
        }
    };
    if let Err(e) = fanout.set_nonblocking(true) {
        let _ = tx.send(NetEvent::BindError(format!("Could not open the repeater: {e}")));
        return;
    }
    let bound = socket.local_addr().unwrap_or(addr);
    let _ = tx.send(NetEvent::Listening(bound));
    let mut buf = vec![0u8; 65536];
    let mut back = vec![0u8; 65536];
    while !stop.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buf) {
            Ok((n, src)) if n > 0 => on_listen(&buf[..n], src, &socket, &fanout, &relay, &tx, bound),
            Ok(_) => {}
            Err(e) if timed_out(&e) => {}
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
                relay.note_error(
                    "WS is not accepting answers. Leave “Accept UDP requests” checked in WS.".into(),
                );
            }
            Err(_) if stop.load(Ordering::Relaxed) => break,
            Err(_) => {}
        }
        drain_answers(&fanout, &socket, &mut back, &relay);
    }
}

fn on_listen(
    bytes: &[u8],
    src: SocketAddr,
    socket: &UdpSocket,
    fanout: &UdpSocket,
    relay: &Relay,
    tx: &Sender<NetEvent>,
    listen: SocketAddr,
) {
    let Some(kind) = message_type(bytes) else {
        return;
    };
    let targets = relay.targets();
    if relay.enabled() && is_answer(kind, src, &targets, relay.ws()) {
        // A program answered on the WS port. Do not treat it as a new WS,
        // and do not repeat it back out to the other programs.
        if relay.ws() != Some(src) {
            return_to_ws(socket, bytes, relay);
        }
        return;
    }
    relay.set_ws(src);
    dispatch(bytes, src, socket, tx);
    if relay.enabled() {
        repeat_out(fanout, bytes, listen, &targets, relay);
    }
}

/// Outbound WS types are repeated. Inbound types (and a heartbeat from
/// anyone other than WS itself) are answers and go back to WS.
fn is_answer(kind: u32, src: SocketAddr, targets: &[SocketAddr], ws: Option<SocketAddr>) -> bool {
    if from_share(src, targets) {
        return true;
    }
    if matches!(kind, 4 | 7 | 8 | 9 | 11 | 13 | 14 | 15) {
        return true;
    }
    if kind == 0 {
        return match ws {
            Some(ws) => src != ws,
            None => false,
        };
    }
    false
}

fn repeat_out(fanout: &UdpSocket, bytes: &[u8], listen: SocketAddr, targets: &[SocketAddr], relay: &Relay) {
    if targets.is_empty() {
        return;
    }
    let mut failed = false;
    for target in targets {
        if same_machine_port(*target, listen) {
            relay.note_error(format!(
                "{target} is the port WS already uses. Give that program a different port."
            ));
            failed = true;
            continue;
        }
        match fanout.send_to(bytes, target) {
            Ok(_) => {
                relay.inner.copies.fetch_add(1, Ordering::Relaxed);
            }
            Err(e) => {
                failed = true;
                relay.note_error(format!("Could not reach {target}: {e}"));
            }
        }
    }
    if !failed {
        relay.clear_error();
    }
}

fn return_to_ws(socket: &UdpSocket, bytes: &[u8], relay: &Relay) {
    let Some(ws) = relay.ws() else {
        relay.note_error(
            "A program answered before WS was heard. It will be passed on once WS sends something."
                .into(),
        );
        return;
    };
    match socket.send_to(bytes, ws) {
        Ok(_) => {
            relay.inner.replies.fetch_add(1, Ordering::Relaxed);
        }
        Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
            relay.note_error(
                "WS is not accepting answers. Leave “Accept UDP requests” checked in WS.".into(),
            );
        }
        Err(e) => relay.note_error(format!("Could not answer WS: {e}")),
    }
}

fn drain_answers(fanout: &UdpSocket, listen: &UdpSocket, buf: &mut [u8], relay: &Relay) {
    let mut refused = 0u8;
    loop {
        match fanout.recv_from(buf) {
            Ok((n, _)) if n > 0 => return_to_ws(listen, &buf[..n], relay),
            Ok(_) => {}
            Err(e) if timed_out(&e) => break,
            Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
                refused += 1;
                relay.note_error(
                    "A program in the list is not running yet. It will receive messages when it starts."
                        .into(),
                );
                if refused > 8 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn message_type(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 12 {
        return None;
    }
    let magic = u32::from_be_bytes(bytes[0..4].try_into().ok()?);
    if magic != protocol::MAGIC {
        return None;
    }
    Some(u32::from_be_bytes(bytes[8..12].try_into().ok()?))
}

fn from_share(src: SocketAddr, targets: &[SocketAddr]) -> bool {
    targets.iter().any(|t| same_machine_port(src, *t))
}

/// True when both sockets are the same port on this computer.
/// 127.0.0.1 and 0.0.0.0 count as the same machine.
pub fn same_machine_port(a: SocketAddr, b: SocketAddr) -> bool {
    if a.port() == 0 || a.port() != b.port() {
        return false;
    }
    a.ip() == b.ip()
        || a.ip().is_unspecified()
        || b.ip().is_unspecified()
        || (a.ip().is_loopback() && b.ip().is_loopback())
}

fn fanout_addr(listen: SocketAddr) -> SocketAddr {
    let ip = if listen.ip().is_unspecified() {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        listen.ip()
    };
    SocketAddr::new(ip, 0)
}

fn timed_out(err: &std::io::Error) -> bool {
    err.kind() == ErrorKind::WouldBlock || err.kind() == ErrorKind::TimedOut
}

fn bind(addr: SocketAddr, multicast: Option<Ipv4Addr>) -> Result<UdpSocket, String> {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
        .map_err(|e| format!("socket: {e}"))?;
    socket.set_reuse_address(true).ok();
    // SO_REUSEPORT is intentionally not set. On Linux it would hand each
    // datagram to only one of the listeners, so the other program would see gaps.
    socket
        .set_read_timeout(Some(Duration::from_millis(80)))
        .map_err(|e| format!("timeout: {e}"))?;
    socket
        .bind(&addr.into())
        .map_err(|e| bind_message(addr, &e))?;
    if let Some(group) = multicast {
        socket
            .join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED)
            .map_err(|e| format!("could not join multicast {group}: {e}"))?;
    }
    Ok(socket.into())
}

fn bind_message(addr: SocketAddr, err: &std::io::Error) -> String {
    if err.kind() == ErrorKind::AddrInUse {
        format!(
            "Port {} is already taken by another program. Leave this port for BandTime, point WS at it, and add the other program under Other programs with its own port.",
            addr.port()
        )
    } else {
        format!("Could not listen on {addr}: {err}")
    }
}

fn dispatch(bytes: &[u8], src: SocketAddr, socket: &UdpSocket, tx: &Sender<NetEvent>) {
    let Ok(msg) = protocol::parse(bytes) else {
        return;
    };
    match msg {
        Message::Heartbeat { id, max_schema, version, .. } => {
            let schema = max_schema.unwrap_or(2).clamp(2, 3);
            let reply = protocol::encode_heartbeat(schema, "BandTime", VERSION);
            let _ = socket.send_to(&reply, src);
            let _ = tx.send(NetEvent::Heartbeat { id, version });
        }
        Message::Status { dial_hz, mode, de_call, .. } => {
            let _ = tx.send(NetEvent::Status { dial_hz, mode, de_call });
        }
        Message::Decode(d) => {
            let _ = tx.send(NetEvent::Decode(d));
        }
        Message::Clear { .. } => {
            let _ = tx.send(NetEvent::Clear);
        }
        Message::Other { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Decode;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn receives_a_decode_on_udp() {
        let (tx, rx) = mpsc::channel();
        let listener = spawn(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            None,
            Relay::new(),
            tx,
        );
        let bound = wait_listening(&rx);
        let packet = sample_decode();
        UdpSocket::bind("127.0.0.1:0").unwrap().send_to(&packet, bound).unwrap();
        let dt = wait_decode(&rx);
        assert!((dt + 0.25).abs() < 1e-9);
        drop(listener);
    }

    #[test]
    fn repeats_to_another_program_and_returns_its_answer() {
        let (tx, rx) = mpsc::channel();
        let relay = Relay::new();
        let listener = spawn(SocketAddr::from(([127, 0, 0, 1], 0)), None, relay.clone(), tx);
        let bound = wait_listening(&rx);

        let downstream = UdpSocket::bind("127.0.0.1:0").unwrap();
        downstream.set_read_timeout(Some(Duration::from_millis(800))).unwrap();
        let ws = UdpSocket::bind("127.0.0.1:0").unwrap();
        ws.set_read_timeout(Some(Duration::from_millis(800))).unwrap();
        relay.set(true, vec![downstream.local_addr().unwrap()]);

        let packet = sample_decode();
        ws.send_to(&packet, bound).unwrap();

        let mut buf = [0u8; 2048];
        let (n, from_repeater) = downstream.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], packet.as_slice());

        let answer = protocol::encode_heartbeat(3, "QSO Director", "1");
        downstream.send_to(&answer, from_repeater).unwrap();
        let (n, _) = ws.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], answer.as_slice());

        let dt = wait_decode(&rx);
        assert!((dt + 0.25).abs() < 1e-9);
        assert!(relay.snapshot().replies >= 1);
        drop(listener);
    }

    #[test]
    fn an_answer_sent_to_the_listen_port_goes_back_to_ws_only() {
        let (tx, rx) = mpsc::channel();
        let relay = Relay::new();
        let listener = spawn(SocketAddr::from(([127, 0, 0, 1], 0)), None, relay.clone(), tx);
        let bound = wait_listening(&rx);

        let downstream = UdpSocket::bind("127.0.0.1:0").unwrap();
        downstream.set_read_timeout(Some(Duration::from_millis(400))).unwrap();
        let ws = UdpSocket::bind("127.0.0.1:0").unwrap();
        ws.set_read_timeout(Some(Duration::from_millis(800))).unwrap();
        relay.set(true, vec![downstream.local_addr().unwrap()]);

        ws.send_to(&sample_decode(), bound).unwrap();
        let mut buf = [0u8; 2048];
        let _ = downstream.recv_from(&mut buf).unwrap();

        // Type 4 is Reply — a program telling WS what to transmit next.
        // It must reach WS and must not be copied back to the program.
        let reply = raw_type(4);
        let logger = UdpSocket::bind("127.0.0.1:0").unwrap();
        logger.send_to(&reply, bound).unwrap();

        let (n, _) = ws.recv_from(&mut buf).unwrap();
        assert_eq!(&buf[..n], reply.as_slice());
        assert!(downstream.recv_from(&mut buf).is_err());
        drop(listener);
        let _ = rx;
    }

    #[test]
    fn same_port_on_loopback_is_the_listen_port() {
        let any = SocketAddr::from(([0, 0, 0, 0], 2237));
        let local = SocketAddr::from(([127, 0, 0, 1], 2237));
        let other = SocketAddr::from(([127, 0, 0, 1], 2238));
        assert!(same_machine_port(any, local));
        assert!(!same_machine_port(local, other));
    }

    fn sample_decode() -> Vec<u8> {
        protocol::encode_decode(&Decode {
            id: "WSJT-X".into(),
            new: true,
            time_ms: 12_000,
            snr: -8,
            dt: -0.25,
            delta_freq: 800,
            mode: "FT8".into(),
            message: "CQ K1ABC FN42".into(),
            low_confidence: false,
            off_air: false,
        })
    }

    fn raw_type(kind: u32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend_from_slice(&protocol::MAGIC.to_be_bytes());
        b.extend_from_slice(&3u32.to_be_bytes());
        b.extend_from_slice(&kind.to_be_bytes());
        b.extend_from_slice(&0u32.to_be_bytes());
        b
    }

    fn wait_listening(rx: &mpsc::Receiver<NetEvent>) -> SocketAddr {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok(NetEvent::Listening(addr)) = rx.recv_timeout(Duration::from_millis(200)) {
                return addr;
            }
        }
        panic!("listener did not bind");
    }

    fn wait_decode(rx: &mpsc::Receiver<NetEvent>) -> f64 {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(200)) {
                if let NetEvent::Decode(d) = ev {
                    return d.dt;
                }
            }
        }
        panic!("decode not received");
    }
}
