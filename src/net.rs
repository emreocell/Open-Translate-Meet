//! The media port. All rooms share one UDP socket and one TCP listener.
//!
//! A browser proves which peer it is with the ICE user name in its first STUN packet. After that
//! its address is enough to route packets to the right room.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use anyhow::Context;
use bytes::Bytes;
use str0m::ice::StunMessage;
use str0m::net::{Protocol, TcpType, Transmit};
use str0m::{Candidate, IceCreds};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{Semaphore, mpsc, watch};

use crate::room::PeerId;
use crate::tailnet;

const ROUTE_IDLE: Duration = Duration::from_secs(60);
const MAX_TCP_CLIENTS: usize = 2048;
const STUN_COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];

pub struct Packet {
    /// When it reached the socket. Browsers judge the connection by this, and a busy meeting must not
    /// look like a slow network to them.
    pub at: Instant,
    pub peer: PeerId,
    pub proto: Protocol,
    pub source: SocketAddr,
    pub data: Bytes,
}

#[derive(Clone)]
struct Route {
    peer: PeerId,
    room: mpsc::Sender<Packet>,
}

pub struct MediaNet {
    udp: UdpSocket,
    /// Address reported to str0m for every packet. The socket listens on all interfaces, so the
    /// exact one does not matter as long as it matches a candidate in the offer.
    pub local: SocketAddr,
    candidates: Vec<IpAddr>,
    /// Where the internet sees the media port, once a STUN server told us
    external: watch::Sender<Option<SocketAddr>>,
    /// Whether guests may come from our Tailscale network
    tailnet: bool,
    stun_id: [u8; 12],
    peers: RwLock<HashMap<String, Route>>,
    tcp: RwLock<HashMap<SocketAddr, mpsc::Sender<Bytes>>>,
}

impl MediaNet {
    pub async fn bind(port: u16, ips: Vec<IpAddr>, tailnet: bool) -> anyhow::Result<Arc<Self>> {
        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::DGRAM,
            Some(socket2::Protocol::UDP),
        )?;
        // Video arrives in bursts. The default buffers of some systems drop packets.
        let _ = socket.set_recv_buffer_size(4 << 20);
        let _ = socket.set_send_buffer_size(4 << 20);
        socket.set_nonblocking(true)?;
        socket
            .bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())
            .with_context(|| format!("media port {port}/udp is not available"))?;
        let udp = UdpSocket::from_std(socket.into())?;
        let port = udp.local_addr()?.port();
        let ips = if ips.is_empty() { interface_ips() } else { ips };
        let net = Arc::new(Self {
            udp,
            local: SocketAddr::new(ips[0], port),
            candidates: ips,
            external: watch::Sender::new(None),
            tailnet,
            stun_id: rand::random(),
            peers: RwLock::default(),
            tcp: RwLock::default(),
        });
        tokio::spawn(net.clone().run_udp());
        match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
            Ok(listener) => {
                tokio::spawn(net.clone().run_tcp(listener));
            }
            Err(e) => tracing::warn!("media port {port}/tcp is not available: {e}"),
        }
        Ok(net)
    }

    pub fn addresses(&self) -> &[IpAddr] {
        &self.candidates
    }

    pub fn candidates(&self) -> Vec<Candidate> {
        let port = self.local.port();
        let mut out = Vec::new();
        for ip in &self.candidates {
            let addr = SocketAddr::new(*ip, port);
            out.extend(Candidate::host(addr, "udp"));
            out.extend(
                Candidate::builder()
                    .tcp()
                    .host(addr)
                    .tcptype(TcpType::Passive)
                    .build(),
            );
        }
        if let Some(addr) = *self.external.borrow() {
            out.extend(Candidate::host(addr, "udp"));
        }
        out
    }

    /// Makes the media port reachable behind a home router, without any setting there. Asking a
    /// STUN server opens a way in and tells us its public address. Asking again keeps it open.
    /// Returns that address, or None when the server did not answer in time.
    pub async fn keep_open(self: &Arc<Self>, server: String) -> Option<SocketAddr> {
        let net = self.clone();
        tokio::spawn(async move {
            let mut request = vec![0, 1, 0, 0];
            request.extend(STUN_COOKIE);
            request.extend(net.stun_id);
            loop {
                let found = tokio::net::lookup_host(&server).await;
                match found.map(|mut all| all.find(SocketAddr::is_ipv4)) {
                    Ok(Some(addr)) => drop(net.udp.send_to(&request, addr).await),
                    _ => tracing::warn!("cannot find the STUN server {server}"),
                }
                let known = net.external.borrow().is_some();
                tokio::time::sleep(Duration::from_secs(if known { 20 } else { 1 })).await;
            }
        });
        let mut external = self.external.subscribe();
        let answer = external.wait_for(Option::is_some);
        let answer = tokio::time::timeout(Duration::from_secs(4), answer).await;
        answer.ok()?.ok().and_then(|addr| *addr)
    }

    /// Lets packets from this address through our router and firewall, by sending some there first.
    /// The packets are tiny and few, so nobody can use this to flood somebody else.
    pub fn punch(self: &Arc<Self>, to: SocketAddr) {
        if !self.may_reach(to) {
            return;
        }
        let net = self.clone();
        tokio::spawn(async move {
            // A STUN indication: valid, and nobody answers it.
            let mut hello = vec![0, 0x11, 0, 0];
            hello.extend(STUN_COOKIE);
            hello.extend(rand::random::<[u8; 12]>());
            for _ in 0..20 {
                let _ = net.udp.try_send_to(&hello, to);
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
        });
    }

    fn may_reach(&self, to: SocketAddr) -> bool {
        if in_tailnet(to) {
            self.tailnet
        } else {
            self.external.borrow().is_some() && is_public(to)
        }
    }

    pub fn register(&self, creds: &IceCreds, peer: PeerId, room: mpsc::Sender<Packet>) {
        let route = Route { peer, room };
        self.peers
            .write()
            .unwrap()
            .insert(creds.ufrag.clone(), route);
    }

    pub fn unregister(&self, ufrag: &str) {
        self.peers.write().unwrap().remove(ufrag);
    }

    /// Sends without waiting. A full socket buffer drops the packet, which is what a congested
    /// network would do anyway, and the media protocols recover from it.
    pub fn send(&self, t: &Transmit) {
        if t.proto == Protocol::Udp {
            let _ = self.udp.try_send_to(&t.contents, t.destination);
        } else if let Some(tx) = self.tcp.read().unwrap().get(&t.destination) {
            let mut framed = Vec::with_capacity(t.contents.len() + 2);
            framed.extend_from_slice(&(t.contents.len() as u16).to_be_bytes());
            framed.extend_from_slice(&t.contents);
            let _ = tx.try_send(framed.into());
        }
    }

    fn route_for(&self, data: &[u8]) -> Option<Route> {
        // STUN packets start with 0..=3, see RFC 7983.
        if data.first().is_none_or(|b| *b > 3) {
            return None;
        }
        let message = StunMessage::parse(data).ok()?;
        let (local, _) = message.split_username()?;
        self.peers.read().unwrap().get(local).cloned()
    }

    async fn run_udp(self: Arc<Self>) {
        let mut routes: HashMap<SocketAddr, (Route, Instant)> = HashMap::new();
        let mut buf = vec![0u8; 2048];
        let mut swept = Instant::now();
        loop {
            let (len, source) = match self.udp.recv_from(&mut buf).await {
                Ok(v) => v,
                // Windows reports ICMP "port unreachable" from an earlier send here.
                Err(e) => {
                    tracing::trace!("udp receive: {e}");
                    continue;
                }
            };
            let data = &buf[..len];
            if let Some(addr) = mapped_address(data, &self.stun_id) {
                let changed = |known: &mut Option<SocketAddr>| known.replace(addr) != Some(addr);
                if self.external.send_if_modified(changed) {
                    tracing::debug!("the internet sees the media port as {addr}");
                }
                continue;
            }
            let now = Instant::now();
            if let Some(route) = self.route_for(data) {
                routes.insert(source, (route, now));
            }
            if let Some((route, seen)) = routes.get_mut(&source) {
                *seen = now;
                let packet = Packet {
                    at: now,
                    peer: route.peer,
                    proto: Protocol::Udp,
                    source,
                    data: Bytes::copy_from_slice(data),
                };
                let _ = route.room.try_send(packet);
            }
            if now - swept > ROUTE_IDLE {
                swept = now;
                routes.retain(|_, (r, seen)| now - *seen < ROUTE_IDLE && !r.room.is_closed());
            }
        }
    }

    async fn run_tcp(self: Arc<Self>, listener: TcpListener) {
        let slots = Arc::new(Semaphore::new(MAX_TCP_CLIENTS));
        loop {
            let Ok((stream, source)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            };
            let Ok(slot) = slots.clone().try_acquire_owned() else {
                continue;
            };
            let net = self.clone();
            tokio::spawn(async move {
                let _slot = slot;
                let _ = net.serve_tcp(stream, source).await;
                net.tcp.write().unwrap().remove(&source);
            });
        }
    }

    /// RFC 4571 framing: every packet is prefixed with its length.
    async fn serve_tcp(&self, stream: TcpStream, source: SocketAddr) -> std::io::Result<()> {
        stream.set_nodelay(true)?;
        let (mut rx, mut tx) = stream.into_split();
        let (out, mut queue) = mpsc::channel::<Bytes>(256);
        self.tcp.write().unwrap().insert(source, out);
        let writer = tokio::spawn(async move {
            while let Some(frame) = queue.recv().await {
                if tx.write_all(&frame).await.is_err() {
                    break;
                }
            }
        });
        let mut route: Option<Route> = None;
        let mut buf = vec![0u8; 2048];
        let result = loop {
            let read = tokio::time::timeout(ROUTE_IDLE, async {
                let len = rx.read_u16().await? as usize;
                if len > buf.len() {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                rx.read_exact(&mut buf[..len]).await?;
                Ok::<_, std::io::Error>(len)
            });
            let len = match read.await {
                Ok(Ok(len)) => len,
                Ok(Err(e)) => break Err(e),
                Err(_) => break Ok(()),
            };
            route = self.route_for(&buf[..len]).or(route);
            // The first packet has to identify a peer. Anything else is not a browser.
            let Some(route) = &route else { break Ok(()) };
            let packet = Packet {
                at: Instant::now(),
                peer: route.peer,
                proto: Protocol::Tcp,
                source,
                data: Bytes::copy_from_slice(&buf[..len]),
            };
            let _ = route.room.try_send(packet);
        };
        writer.abort();
        result
    }
}

/// Reads the answer to our own STUN question: XOR-MAPPED-ADDRESS, RFC 8489 section 14.2.
fn mapped_address(data: &[u8], id: &[u8; 12]) -> Option<SocketAddr> {
    let (header, mut rest) = data.split_at_checked(20)?;
    if header[..2] != [1, 1] || header[4..8] != STUN_COOKIE || header[8..] != id[..] {
        return None;
    }
    while let Some(([k0, k1, l0, l1], body)) = rest.split_first_chunk::<4>() {
        let len = u16::from_be_bytes([*l0, *l1]) as usize;
        let value = body.get(..len)?;
        if let ([0, 0x20], [_, 1, p0, p1, ip @ ..]) = ([*k0, *k1], value) {
            let ip: [u8; 4] = ip.try_into().ok()?;
            let ip = std::array::from_fn::<u8, 4, _>(|i| ip[i] ^ STUN_COOKIE[i]);
            let port = u16::from_be_bytes([p0 ^ STUN_COOKIE[0], p1 ^ STUN_COOKIE[1]]);
            return Some((ip, port).into());
        }
        rest = body.get(len.next_multiple_of(4)..)?;
    }
    None
}

/// A place on the internet. Guests must not make us send into our own network.
fn is_public(addr: SocketAddr) -> bool {
    let IpAddr::V4(ip) = addr.ip() else {
        return false;
    };
    let [a, ..] = ip.octets();
    addr.port() != 0
        && (1..224).contains(&a)
        && !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || in_tailnet(addr))
}

pub fn in_tailnet(addr: SocketAddr) -> bool {
    matches!(addr.ip(), IpAddr::V4(ip) if addr.port() != 0 && tailnet::contains(ip))
}

fn interface_ips() -> Vec<IpAddr> {
    let mut ips: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .map(|i| i.ip())
        .filter(|ip| matches!(ip, IpAddr::V4(v4) if !v4.is_link_local()))
        .collect();
    // The address the system would use to reach the internet goes first.
    if let Some(main) = default_route_ip() {
        ips.retain(|ip| *ip != main);
        ips.insert(0, main);
    }
    if ips.is_empty() {
        ips.push(Ipv4Addr::LOCALHOST.into());
    }
    ips
}

/// Connecting a UDP socket picks a route without sending anything.
fn default_route_ip() -> Option<IpAddr> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// A cloud server often only sees a private address. Its domain tells us the public one.
pub async fn resolve_public_ips(configured: &[IpAddr], domain: Option<&str>) -> Vec<IpAddr> {
    if !configured.is_empty() {
        return configured.to_vec();
    }
    let mut ips = Vec::new();
    if let Some(domain) = domain
        && let Ok(found) = tokio::net::lookup_host((domain, 443)).await
    {
        ips.extend(found.map(|a| a.ip()).filter(IpAddr::is_ipv4));
    }
    for ip in interface_ips() {
        if !ips.contains(&ip) {
            ips.push(ip);
        }
    }
    ips
}

/// Counts attempts per address in fixed windows. Enough to slow down guessing.
#[derive(Default)]
pub struct RateLimit {
    hits: Mutex<HashMap<(IpAddr, &'static str), Window>>,
}

/// When it started, and the attempts since
type Window = (Instant, u32);

impl RateLimit {
    pub fn allow(&self, ip: IpAddr, what: &'static str, max: u32, window: Duration) -> bool {
        let mut hits = self.hits.lock().unwrap();
        let now = Instant::now();
        if hits.len() > 10_000 {
            hits.retain(|_, (since, _)| now - *since < window);
        }
        let entry = hits.entry((ip, what)).or_insert((now, 0));
        if now - entry.0 >= window {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= max
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_blocks_then_recovers() {
        let limit = RateLimit::default();
        let ip = IpAddr::from([10, 0, 0, 1]);
        let window = Duration::from_millis(40);
        assert!(limit.allow(ip, "join", 2, window));
        assert!(limit.allow(ip, "join", 2, window));
        assert!(!limit.allow(ip, "join", 2, window));
        assert!(limit.allow(ip, "create", 2, window));
        std::thread::sleep(window * 2);
        assert!(limit.allow(ip, "join", 2, window));
    }

    #[tokio::test]
    async fn a_stun_server_tells_the_public_address() {
        let net = MediaNet::bind(0, vec![Ipv4Addr::LOCALHOST.into()], false)
            .await
            .unwrap();
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let address = server.local_addr().unwrap().to_string();
        let stun = tokio::spawn(async move {
            let mut buf = [0u8; 64];
            let (len, from) = server.recv_from(&mut buf).await.unwrap();
            assert_eq!((len, &buf[..2]), (20, &[0u8, 1][..]));
            let mut answer = vec![1, 1, 0, 20];
            answer.extend(&buf[4..20]);
            // An attribute we do not know, with padding, then 203.0.113.9:40000
            answer.extend([0x80, 0x22, 0, 2, b'h', b'i', 0, 0]);
            answer.extend([0, 0x20, 0, 8, 0, 1]);
            answer.extend((40000u16 ^ 0x2112).to_be_bytes());
            answer.extend([203 ^ 0x21, 0x12, 113 ^ 0xA4, 9 ^ 0x42]);
            // Somebody who guesses must not get through.
            let mut forged = answer.clone();
            forged[10] ^= 1;
            forged[39] ^= 1;
            server.send_to(&forged, from).await.unwrap();
            server.send_to(&answer, from).await.unwrap();
        });
        let found = net.keep_open(address).await;
        stun.await.unwrap();
        assert_eq!(found, Some("203.0.113.9:40000".parse().unwrap()));
        let offered = net.candidates();
        assert!(offered.iter().any(|c| Some(c.addr()) == found));
    }

    #[test]
    fn guests_cannot_point_us_at_our_own_network() {
        for no in [
            "192.168.1.1:80",
            "10.0.0.1:53",
            "127.0.0.1:9",
            "169.254.169.254:80",
            "100.64.0.1:1",
            "224.0.0.1:5",
            "255.255.255.255:9",
            "0.0.0.0:1",
            "8.8.8.8:0",
            "[::1]:80",
        ] {
            assert!(!is_public(no.parse().unwrap()), "{no}");
        }
        assert!(is_public("203.0.113.9:40000".parse().unwrap()));
    }

    #[tokio::test]
    async fn only_a_tailscale_server_answers_tailscale_addresses() {
        let guest: SocketAddr = "100.64.0.1:40000".parse().unwrap();
        for tailnet in [false, true] {
            let net = MediaNet::bind(0, vec![Ipv4Addr::LOCALHOST.into()], tailnet)
                .await
                .unwrap();
            assert_eq!(net.may_reach(guest), tailnet);
            // Without a STUN server nobody asked us to open the router.
            assert!(!net.may_reach("203.0.113.9:40000".parse().unwrap()));
            assert!(!net.may_reach("192.168.1.1:80".parse().unwrap()));
        }
    }

    #[tokio::test]
    async fn packets_reach_the_room_named_in_the_stun_user_name() {
        let net = MediaNet::bind(0, vec![Ipv4Addr::LOCALHOST.into()], false)
            .await
            .unwrap();
        let (tx, mut rx) = mpsc::channel(4);
        let creds = IceCreds {
            ufrag: "srv1".into(),
            pass: "secretsecretsecretsecret".into(),
        };
        net.register(&creds, PeerId(7), tx);

        let user = b"srv1:cli1";
        let mut stun = vec![0, 1, 0, 0, 0x21, 0x12, 0xA4, 0x42];
        stun.extend([9u8; 12]);
        stun.extend([0, 6, 0, user.len() as u8]);
        stun.extend(user);
        stun.extend([0u8; 3]);
        // Priority, then a message integrity that only has to be present at this stage.
        stun.extend([0, 0x24, 0, 4, 0, 0, 0, 1]);
        stun.extend([0, 8, 0, 20]);
        stun.extend([0u8; 20]);
        let len = (stun.len() - 20) as u8;
        stun[3] = len;

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let to = (Ipv4Addr::LOCALHOST, net.local.port());
        client.send_to(&[200, 1, 2], to).await.unwrap();
        client.send_to(&stun, to).await.unwrap();
        client.send_to(&[200, 1, 2], to).await.unwrap();
        let mut next = async || {
            tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await
                .expect("no packet arrived")
                .unwrap()
        };
        let first = next().await;
        assert_eq!(first.peer, PeerId(7));
        assert_eq!(first.data[..], stun[..]);
        assert_eq!(next().await.data[..], [200, 1, 2]);
        assert!(
            rx.try_recv().is_err(),
            "the packet sent before STUN must be dropped"
        );
    }
}
