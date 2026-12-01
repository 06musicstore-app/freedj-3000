//! A PTPv2 (IEEE 1588-2008) follower: the network's time, from its
//! grandmaster (normally the mixer), as the AES67 media clock.
//!
//! End-to-end delay measurement over UDP/IPv4, software timestamps (tens
//! of microseconds, plenty for audio: the receiver's link offset is a
//! millisecond or more).  The grandmaster is picked from its Announce
//! messages by the best-master comparison (priority 1, class, accuracy,
//! variance, priority 2, identity).  A least-squares fit over the last
//! few Sync exchanges gives offset and rate, so between Syncs, and after
//! the grandmaster goes away (holdover), the clock runs on at the rate it
//! learnt.
//!
//! This only follows; it never becomes a grandmaster.

use std::{
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// PTP's event port (Sync, Delay_Req) and general port (the rest).
pub const EVENT_PORT: u16 = 319;
pub const GENERAL_PORT: u16 = 320;
/// The primary PTP group.
pub const PTP_GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 1, 129);

/// Where and how to listen.
#[derive(Clone, Debug)]
pub struct PtpConfig {
    /// The PTP domain (AES67's media profile defaults to 0).
    pub domain: u8,
    /// The interface to join the group on.
    pub iface: Ipv4Addr,
    /// Where Delay_Req goes: the PTP group, or a master's address.
    pub addr: Ipv4Addr,
    /// Our event and general ports (319 and 320).
    pub event_port: u16,
    pub general_port: u16,
    /// The master's event port, where Delay_Req goes (319).
    pub master_event_port: u16,
    /// Our clock identity (EUI-64 from the interface's MAC).
    pub identity: [u8; 8],
}

impl PtpConfig {
    /// The standard ports and group on `iface`, domain 0.
    pub fn on(iface: Ipv4Addr, mac: [u8; 6]) -> PtpConfig {
        PtpConfig {
            domain: 0, iface, addr: PTP_GROUP,
            event_port: EVENT_PORT, general_port: GENERAL_PORT, master_event_port: EVENT_PORT,
            identity: eui64(mac),
        }
    }
}

/// A clock identity from a MAC: the EUI-48 with FF-FE in the middle.
pub fn eui64(m: [u8; 6]) -> [u8; 8] { [m[0], m[1], m[2], 0xff, 0xfe, m[3], m[4], m[5]] }

/// What the clock is following.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockState {
    /// No grandmaster heard: the host's own clock.
    Free,
    /// Following this grandmaster.
    Locked { grandmaster: [u8; 8], domain: u8 },
    /// It went quiet: running on at the rate learnt from it.
    Holdover { grandmaster: [u8; 8], domain: u8 },
}

impl ClockState {
    pub fn grandmaster(&self) -> Option<([u8; 8], u8)> {
        match *self {
            ClockState::Free => None,
            ClockState::Locked { grandmaster, domain } | ClockState::Holdover { grandmaster, domain } =>
                Some((grandmaster, domain)),
        }
    }
}

// ── The fit ─────────────────────────────────────────────────────────────────

/// Offset and rate from (local time, master time) pairs, both in ns.
#[derive(Clone, Debug, Default)]
pub struct Servo {
    pts: Vec<(i128, i128)>,
}

/// Pairs kept for the fit: 8 s of Syncs at AES67's 8 a second.
const FIT_POINTS: usize = 64;
/// A pair this far off the fit restarts it (a step: a new grandmaster, a
/// clock set): 1 ms.
const STEP_NS: f64 = 1_000_000.0;
/// The most a crystal is believed to be off: 500 ppm.
const MAX_RATE_ERR: f64 = 500e-6;

impl Servo {
    pub fn new() -> Servo { Servo::default() }

    pub fn len(&self) -> usize { self.pts.len() }
    pub fn is_empty(&self) -> bool { self.pts.is_empty() }
    pub fn clear(&mut self) { self.pts.clear() }

    /// Add one exchange: at local time `local` the master's clock read `master`.
    /// Returns true if the pair was a step and the fit restarted.
    pub fn add(&mut self, local: i128, master: i128) -> bool {
        let step = match self.map(local) {
            Some(p) => ((master - p) as f64).abs() > STEP_NS,
            None => false,
        };
        if step { self.pts.clear(); }
        if self.pts.len() == FIT_POINTS { self.pts.remove(0); }
        self.pts.push((local, master));
        step
    }

    /// The rate of the master's clock against ours, minus one.
    pub fn rate_err(&self) -> f64 {
        let n = self.pts.len();
        if n < 3 { return 0.0; }
        let (l0, m0) = self.pts[n - 1];
        // Offsets relative to the newest pair keep the numbers small.
        let xs: Vec<f64> = self.pts.iter().map(|&(l, _)| (l - l0) as f64).collect();
        let ys: Vec<f64> = self.pts.iter().map(|&(l, m)| ((m - m0) - (l - l0)) as f64).collect();
        let mx = xs.iter().sum::<f64>() / n as f64;
        let my = ys.iter().sum::<f64>() / n as f64;
        let (mut sxy, mut sxx) = (0.0, 0.0);
        for (x, y) in xs.iter().zip(&ys) { sxy += (x - mx) * (y - my); sxx += (x - mx) * (x - mx); }
        if sxx <= 0.0 { 0.0 } else { (sxy / sxx).clamp(-MAX_RATE_ERR, MAX_RATE_ERR) }
    }

    /// The master's time at local time `local`, once there is a pair.
    pub fn map(&self, local: i128) -> Option<i128> {
        let n = self.pts.len();
        if n == 0 { return None; }
        let r = self.rate_err();
        let (l0, m0) = self.pts[n - 1];
        // The fit's offset at its centre, carried to the newest pair, so
        // one noisy pair moves the clock by 1/n of its error, not all of it.
        let mean_dev = self.pts.iter().map(|&(l, m)| {
            let dx = (l - l0) as f64;
            ((m - m0) - (l - l0)) as f64 - r * dx
        }).sum::<f64>() / n as f64;
        let dl = local - l0;
        Some(m0 + dl + (mean_dev + r * dl as f64).round() as i128)
    }
}

// ── The wire ────────────────────────────────────────────────────────────────

/// PTP message types.
pub mod msg {
    pub const SYNC: u8 = 0x0;
    pub const DELAY_REQ: u8 = 0x1;
    pub const FOLLOW_UP: u8 = 0x8;
    pub const DELAY_RESP: u8 = 0x9;
    pub const ANNOUNCE: u8 = 0xB;
}

/// A port identity: clock identity and port number.
pub type PortId = ([u8; 8], u16);

/// The common header, and the body's timestamp where there is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    pub kind: u8,
    pub domain: u8,
    pub two_step: bool,
    /// correctionField, in ns (the wire's is ns × 2¹⁶).
    pub correction: i128,
    pub source: PortId,
    pub seq: u16,
}

/// A message, decoded as far as the follower needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Sync { origin: i128 },
    FollowUp { origin: i128 },
    DelayReq,
    DelayResp { receive: i128, requester: PortId },
    Announce(Announce),
}

/// The grandmaster's dataset an Announce carries, in comparison order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Announce {
    pub priority1: u8,
    pub class: u8,
    pub accuracy: u8,
    pub variance: u16,
    pub priority2: u8,
    pub grandmaster: [u8; 8],
    pub steps_removed: u16,
}

fn ts(b: &[u8]) -> i128 {
    let secs = u64::from_be_bytes([0, 0, b[0], b[1], b[2], b[3], b[4], b[5]]) as i128;
    let ns = u32::from_be_bytes([b[6], b[7], b[8], b[9]]) as i128;
    secs * 1_000_000_000 + ns
}

fn put_ts(out: &mut [u8], t: i128) {
    let t = t.max(0);
    let secs = (t / 1_000_000_000) as u64;
    let ns = (t % 1_000_000_000) as u32;
    out[0..6].copy_from_slice(&secs.to_be_bytes()[2..8]);
    out[6..10].copy_from_slice(&ns.to_be_bytes());
}

/// Decode a PTPv2 message.
pub fn parse(p: &[u8]) -> Option<(Header, Message)> {
    if p.len() < 34 || p[1] & 0x0f != 2 { return None; }
    let kind = p[0] & 0x0f;
    let len = u16::from_be_bytes([p[2], p[3]]) as usize;
    if p.len() < len { return None; }
    let corr = i64::from_be_bytes(p[8..16].try_into().ok()?) as i128;
    let h = Header {
        kind,
        domain: p[4],
        two_step: p[6] & 0x02 != 0,
        correction: corr >> 16,
        source: (p[20..28].try_into().ok()?, u16::from_be_bytes([p[28], p[29]])),
        seq: u16::from_be_bytes([p[30], p[31]]),
    };
    let body = &p[34..];
    let m = match kind {
        msg::SYNC if body.len() >= 10 => Message::Sync { origin: ts(body) },
        msg::FOLLOW_UP if body.len() >= 10 => Message::FollowUp { origin: ts(body) },
        msg::DELAY_REQ => Message::DelayReq,
        msg::DELAY_RESP if body.len() >= 20 => Message::DelayResp {
            receive: ts(body),
            requester: (body[10..18].try_into().ok()?, u16::from_be_bytes([body[18], body[19]])),
        },
        msg::ANNOUNCE if body.len() >= 30 => Message::Announce(Announce {
            priority1: body[13],
            class: body[14],
            accuracy: body[15],
            variance: u16::from_be_bytes([body[16], body[17]]),
            priority2: body[18],
            grandmaster: body[19..27].try_into().ok()?,
            steps_removed: u16::from_be_bytes([body[27], body[28]]),
        }),
        _ => return None,
    };
    Some((h, m))
}

/// Encode a message (the follower sends Delay_Req; tests play master).
pub fn encode(h: &Header, m: &Message) -> Vec<u8> {
    let (len, control, interval) = match m {
        Message::Sync { .. } => (44, 0, -3i8),
        Message::DelayReq => (44, 1, 0x7f),
        Message::FollowUp { .. } => (44, 2, -3),
        Message::DelayResp { .. } => (54, 3, 0),
        Message::Announce(_) => (64, 5, 1),
    };
    let mut p = vec![0u8; len];
    p[0] = h.kind & 0x0f;
    p[1] = 2;
    p[2..4].copy_from_slice(&(len as u16).to_be_bytes());
    p[4] = h.domain;
    if h.two_step { p[6] |= 0x02; }
    p[8..16].copy_from_slice(&((h.correction as i64) << 16).to_be_bytes());
    p[20..28].copy_from_slice(&h.source.0);
    p[28..30].copy_from_slice(&h.source.1.to_be_bytes());
    p[30..32].copy_from_slice(&h.seq.to_be_bytes());
    p[32] = control;
    p[33] = interval as u8;
    let b = &mut p[34..];
    match m {
        Message::Sync { origin } | Message::FollowUp { origin } => put_ts(b, *origin),
        Message::DelayReq => {}
        Message::DelayResp { receive, requester } => {
            put_ts(b, *receive);
            b[10..18].copy_from_slice(&requester.0);
            b[18..20].copy_from_slice(&requester.1.to_be_bytes());
        }
        Message::Announce(a) => {
            b[10..12].copy_from_slice(&37u16.to_be_bytes());   // UTC offset
            b[13] = a.priority1;
            b[14] = a.class;
            b[15] = a.accuracy;
            b[16..18].copy_from_slice(&a.variance.to_be_bytes());
            b[18] = a.priority2;
            b[19..27].copy_from_slice(&a.grandmaster);
            b[27..29].copy_from_slice(&a.steps_removed.to_be_bytes());
            b[29] = 0xA0;   // time source: internal oscillator
        }
    }
    p
}

// ── The clock ───────────────────────────────────────────────────────────────

/// The network's time.  Cheap to clone; the follower's threads stop when
/// the last clone is dropped.
#[derive(Clone)]
pub struct Clock {
    shared: Arc<Shared>,
    _guard: Arc<StopOnDrop>,
}

struct Shared {
    base: Instant,
    /// The free-running timeline: TAI-ish ns at local time 0.
    free_offset: i128,
    inner: Mutex<Inner>,
    stop: AtomicBool,
}

#[derive(Default)]
struct Inner {
    servo: Servo,
    /// The free (or held-over) timeline to fall back on: the last map, so
    /// losing the grandmaster never jumps the clock.
    fallback: Option<(i128, i128, f64)>,   // (local, master, rate_err)
    grandmaster: Option<([u8; 8], u8)>,
    last_sync: Option<i128>,
}

struct StopOnDrop(Arc<Shared>);
impl Drop for StopOnDrop {
    fn drop(&mut self) { self.0.stop.store(true, Ordering::Relaxed); }
}

/// A grandmaster silent this long is lost: holdover.
const LOST_NS: i128 = 3_000_000_000;
/// Pairs before calling it locked.
const LOCK_POINTS: usize = 4;

impl Clock {
    /// A clock that never hears a grandmaster: the host's own, on a TAI-ish
    /// timeline (Unix time plus 37 s) so timestamps look like PTP's.
    pub fn free() -> Clock {
        let unix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos() as i128;
        let shared = Arc::new(Shared {
            base: Instant::now(),
            free_offset: unix + 37_000_000_000,
            inner: Mutex::new(Inner::default()),
            stop: AtomicBool::new(false),
        });
        Clock { _guard: Arc::new(StopOnDrop(Arc::clone(&shared))), shared }
    }

    /// Follow the grandmaster on `cfg`'s network.  Fails if the PTP ports
    /// can't be bound (on Linux, ports below 1024 may need
    /// `net.ipv4.ip_unprivileged_port_start` lowered, or CAP_NET_BIND_SERVICE).
    pub fn follow(cfg: PtpConfig) -> io::Result<Clock> {
        let clock = Clock::free();
        let event = bind(cfg.event_port, &cfg)?;
        let general = bind(cfg.general_port, &cfg)?;
        let sender = event.try_clone()?;
        let shared = Arc::clone(&clock.shared);
        let follower = Arc::new(Mutex::new(Follower::new(cfg)));
        let (s2, f2) = (Arc::clone(&shared), Arc::clone(&follower));
        std::thread::Builder::new().name("ptp-event".into())
            .spawn(move || listen(event, s2, f2, None))?;
        std::thread::Builder::new().name("ptp-general".into())
            .spawn(move || listen(general, shared, follower, Some(sender)))?;
        Ok(clock)
    }

    /// Our monotonic time, ns since the clock was made.
    pub fn local_ns(&self) -> i128 { self.shared.local_ns() }

    /// The network's time now, ns (PTP's timescale when locked).
    pub fn now_ns(&self) -> i128 { self.at(self.local_ns()) }

    /// The network's time at local time `local`.
    pub fn at(&self, local: i128) -> i128 {
        let inner = self.shared.inner.lock().unwrap();
        self.shared.map(&inner, local)
    }

    pub fn state(&self) -> ClockState {
        let inner = self.shared.inner.lock().unwrap();
        let now = self.shared.local_ns();
        match inner.grandmaster {
            None => ClockState::Free,
            Some((grandmaster, domain)) => {
                let fresh = inner.last_sync.is_some_and(|t| now - t < LOST_NS);
                if fresh && inner.servo.len() >= LOCK_POINTS { ClockState::Locked { grandmaster, domain } }
                else if inner.fallback.is_some() || inner.servo.len() >= LOCK_POINTS { ClockState::Holdover { grandmaster, domain } }
                else { ClockState::Free }
            }
        }
    }

    /// The rate of the network's clock against ours, minus one (ppm × 1e-6).
    pub fn rate_err(&self) -> f64 { self.shared.inner.lock().unwrap().servo.rate_err() }
}

impl Shared {
    fn local_ns(&self) -> i128 { self.base.elapsed().as_nanos() as i128 }

    fn map(&self, inner: &Inner, local: i128) -> i128 {
        if inner.servo.len() >= LOCK_POINTS || (inner.fallback.is_none() && !inner.servo.is_empty()) {
            if let Some(t) = inner.servo.map(local) { return t; }
        }
        match inner.fallback {
            Some((l, m, r)) => m + (local - l) + ((local - l) as f64 * r).round() as i128,
            None => self.free_offset + local,
        }
    }
}

fn bind(port: u16, cfg: &PtpConfig) -> io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let raw = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    raw.set_reuse_address(true).ok();
    #[cfg(unix)]
    raw.set_reuse_port(true).ok();
    raw.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    if cfg.addr.is_multicast() {
        raw.join_multicast_v4(&cfg.addr, &cfg.iface)?;
        raw.set_multicast_if_v4(&cfg.iface)?;
        raw.set_multicast_loop_v4(false).ok();
    }
    raw.set_tos(46 << 2).ok();   // DSCP EF, AES67's class for PTP events
    raw.set_read_timeout(Some(Duration::from_millis(200)))?;
    Ok(raw.into())
}

/// The follower's protocol state (both threads share it).
struct Follower {
    cfg: PtpConfig,
    /// Grandmaster candidates: port id → (dataset, local time last heard).
    foreign: Vec<(PortId, Announce, i128)>,
    /// The master we take Sync from.
    master: Option<PortId>,
    /// A two-step Sync waiting for its Follow_Up: (seq, t2, correction).
    pending_sync: Option<(u16, i128, i128)>,
    /// The newest exchange: t2 − t1.
    ms_diff: Option<i128>,
    /// An outstanding Delay_Req: (seq, t3).
    pending_req: Option<(u16, i128)>,
    req_seq: u16,
    /// Recent path delays (ns); the smallest is used.
    delays: Vec<i128>,
}

const ANNOUNCE_TIMEOUT_NS: i128 = 6_000_000_000;

impl Follower {
    fn new(cfg: PtpConfig) -> Follower {
        Follower { cfg, foreign: Vec::new(), master: None, pending_sync: None, ms_diff: None,
                   pending_req: None, req_seq: 0, delays: Vec::new() }
    }

    fn delay(&self) -> i128 { self.delays.iter().copied().min().unwrap_or(0).max(0) }

    /// Pick the master from the Announces heard lately.
    fn choose(&mut self, now: i128) {
        self.foreign.retain(|&(_, _, t)| now - t < ANNOUNCE_TIMEOUT_NS);
        let best = self.foreign.iter().min_by_key(|(_, a, _)| *a).map(|(p, _, _)| *p);
        if best.is_some() && best != self.master {
            self.master = best;
            self.pending_sync = None;
            self.delays.clear();
        }
    }

    fn grandmaster(&self) -> Option<[u8; 8]> {
        let m = self.master?;
        Some(self.foreign.iter().find(|(p, _, _)| *p == m).map(|(_, a, _)| a.grandmaster).unwrap_or(m.0))
    }
}

fn listen(sock: UdpSocket, shared: Arc<Shared>, f: Arc<Mutex<Follower>>, sender: Option<UdpSocket>) {
    let mut buf = [0u8; 256];
    while !shared.stop.load(Ordering::Relaxed) {
        let n = match sock.recv_from(&mut buf) {
            Ok((n, _)) => n,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => continue,
            Err(e) => { log::warn!("ptp: {e}"); std::thread::sleep(Duration::from_millis(100)); continue; }
        };
        let t_rx = shared.local_ns();
        let Some((h, m)) = parse(&buf[..n]) else { continue };
        let mut fl = f.lock().unwrap();
        if h.domain != fl.cfg.domain || h.source.0 == fl.cfg.identity { continue; }
        match m {
            Message::Announce(a) => {
                match fl.foreign.iter_mut().find(|(p, _, _)| *p == h.source) {
                    Some(e) => { e.1 = a; e.2 = t_rx; }
                    None => fl.foreign.push((h.source, a, t_rx)),
                }
                fl.choose(t_rx);
            }
            Message::Sync { origin } => {
                if fl.master.is_none() && fl.foreign.is_empty() { fl.master = Some(h.source); }
                if fl.master != Some(h.source) { continue; }
                if h.two_step {
                    fl.pending_sync = Some((h.seq, t_rx, h.correction));
                } else {
                    exchange(&shared, &mut fl, origin + h.correction, t_rx);
                }
            }
            Message::FollowUp { origin } => {
                if fl.master != Some(h.source) { continue; }
                let Some((seq, t2, c)) = fl.pending_sync else { continue };
                if seq != h.seq { continue; }
                fl.pending_sync = None;
                exchange(&shared, &mut fl, origin + c + h.correction, t2);
                // One Delay_Req per exchange.
                if let Some(s) = &sender {
                    fl.req_seq = fl.req_seq.wrapping_add(1);
                    let req = Header { kind: msg::DELAY_REQ, domain: fl.cfg.domain, two_step: false,
                                       correction: 0, source: (fl.cfg.identity, 1), seq: fl.req_seq };
                    let pkt = encode(&req, &Message::DelayReq);
                    let to = SocketAddrV4::new(fl.cfg.addr, fl.cfg.master_event_port);
                    let t3 = shared.local_ns();
                    if s.send_to(&pkt, to).is_ok() { fl.pending_req = Some((fl.req_seq, t3)); }
                }
            }
            Message::DelayResp { receive, requester } => {
                if fl.master != Some(h.source) || requester != (fl.cfg.identity, 1) { continue; }
                let Some((seq, t3)) = fl.pending_req else { continue };
                if seq != h.seq { continue; }
                fl.pending_req = None;
                let Some(ms) = fl.ms_diff else { continue };
                let t4 = receive - h.correction;
                let delay = (ms + (t4 - t3)) / 2;
                if fl.delays.len() == 8 { fl.delays.remove(0); }
                fl.delays.push(delay);
            }
            Message::DelayReq => {}
        }
    }
}

/// One Sync exchange: the master read `t1` when it sent what we got at `t2`.
fn exchange(shared: &Shared, fl: &mut Follower, t1: i128, t2: i128) {
    fl.ms_diff = Some(t2 - t1);
    let master_at_t2 = t1 + fl.delay();
    let gm = fl.grandmaster();
    let domain = fl.cfg.domain;
    let mut inner = shared.inner.lock().unwrap();
    // Remember where the clock was, so a first lock (or a new master)
    // doesn't leave `at` without a timeline in between.
    let before = shared.map(&inner, t2);
    let rate = inner.servo.rate_err();
    if inner.servo.add(t2, master_at_t2) {
        log::info!("ptp: clock stepped {:.3} ms", (master_at_t2 - before) as f64 / 1e6);
    }
    inner.fallback = Some((t2, before, rate));
    if inner.servo.len() >= LOCK_POINTS {
        // Hold over from the fit, not the free clock.
        let m = inner.servo.map(t2).unwrap_or(master_at_t2);
        inner.fallback = Some((t2, m, inner.servo.rate_err()));
    }
    if inner.grandmaster.map(|g| g.0) != gm {
        if let Some(g) = gm { log::info!("ptp: following grandmaster {}", hex(&g)); }
    }
    inner.grandmaster = gm.map(|g| (g, domain));
    inner.last_sync = Some(t2);
}

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join("-") }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servo_learns_offset_and_rate() {
        // Master = 5 s ahead, running 50 ppm fast; Syncs every 125 ms with
        // ±20 µs of timestamp noise.
        let mut s = Servo::new();
        let master = |l: i128| 5_000_000_000 + l + l * 50 / 1_000_000;
        let mut noise = 12345u64;
        for i in 0..100 {
            let l = i * 125_000_000;
            noise = noise.wrapping_mul(6364136223846793005).wrapping_add(1);
            let n = ((noise >> 33) % 40_001) as i128 - 20_000;
            s.add(l, master(l) + n);
        }
        assert!((s.rate_err() - 50e-6).abs() < 5e-6, "rate {}", s.rate_err());
        let l = 100 * 125_000_000 + 500_000_000;   // half a second past the last Sync
        let err = s.map(l).unwrap() - master(l);
        assert!(err.abs() < 20_000, "off by {err} ns");
    }

    #[test]
    fn a_step_restarts_the_fit() {
        let mut s = Servo::new();
        for i in 0..10 { s.add(i * 1_000_000, i * 1_000_000); }
        assert!(s.add(10_000_000, 10_000_000 + 2_000_000_000));
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn messages_round_trip() {
        let h = |kind| Header { kind, domain: 0, two_step: true, correction: 1234,
                                source: ([1, 2, 3, 4, 5, 6, 7, 8], 1), seq: 99 };
        let a = Announce { priority1: 128, class: 248, accuracy: 0xfe, variance: 0xffff,
                           priority2: 128, grandmaster: [9; 8], steps_removed: 0 };
        for (k, m) in [
            (msg::SYNC, Message::Sync { origin: 1_700_000_000_123_456_789 }),
            (msg::FOLLOW_UP, Message::FollowUp { origin: 42 }),
            (msg::DELAY_REQ, Message::DelayReq),
            (msg::DELAY_RESP, Message::DelayResp { receive: 7, requester: ([3; 8], 1) }),
            (msg::ANNOUNCE, Message::Announce(a)),
        ] {
            let p = encode(&h(k), &m);
            assert_eq!(parse(&p), Some((h(k), m)));
        }
    }

    #[test]
    fn the_best_master_wins() {
        let a = |p1, gm| Announce { priority1: p1, class: 248, accuracy: 0xfe, variance: 0xffff,
                                    priority2: 128, grandmaster: [gm; 8], steps_removed: 0 };
        assert!(a(100, 9) < a(128, 1));
        assert!(a(128, 1) < a(128, 2));
    }

    /// A master on loopback: two-step Sync + Follow_Up every 50 ms and
    /// answers to Delay_Req, its clock 3 s ahead of ours and 100 ppm fast.
    /// The follower locks and reads its time within 100 µs.
    #[test]
    fn follows_a_master_on_loopback() {
        let (ev, gen) = (free_port(), free_port());
        let master_ev = UdpSocket::bind("127.0.0.1:0").unwrap();
        master_ev.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
        let cfg = PtpConfig {
            domain: 0, iface: Ipv4Addr::LOCALHOST, addr: Ipv4Addr::LOCALHOST,
            event_port: ev, general_port: gen,
            master_event_port: master_ev.local_addr().unwrap().port(),
            identity: [0xaa; 8],
        };
        let clock = Clock::follow(cfg).unwrap();
        assert_eq!(clock.state(), ClockState::Free);
        let t0 = Instant::now();
        let mtime = move || {
            let l = t0.elapsed().as_nanos() as i128;
            3_000_000_000 + l + l / 10_000
        };
        let me = ([0x11u8; 8], 1u16);
        let hdr = |kind, seq| Header { kind, domain: 0, two_step: kind == msg::SYNC, correction: 0, source: me, seq };
        let to_ev = SocketAddr::from((Ipv4Addr::LOCALHOST, ev));
        let to_gen = SocketAddr::from((Ipv4Addr::LOCALHOST, gen));
        let ann = Announce { priority1: 128, class: 248, accuracy: 0xfe, variance: 0xffff,
                             priority2: 128, grandmaster: me.0, steps_removed: 0 };
        let mut buf = [0u8; 128];
        for seq in 0..40u16 {
            if seq % 10 == 0 {
                master_ev.send_to(&encode(&hdr(msg::ANNOUNCE, seq), &Message::Announce(ann)), to_gen).unwrap();
            }
            let t1 = mtime();
            master_ev.send_to(&encode(&hdr(msg::SYNC, seq), &Message::Sync { origin: 0 }), to_ev).unwrap();
            master_ev.send_to(&encode(&hdr(msg::FOLLOW_UP, seq), &Message::FollowUp { origin: t1 }), to_gen).unwrap();
            let end = Instant::now() + Duration::from_millis(50);
            while Instant::now() < end {
                if let Ok((n, _)) = master_ev.recv_from(&mut buf) {
                    let t4 = mtime();
                    if let Some((h, Message::DelayReq)) = parse(&buf[..n]) {
                        let resp = Header { kind: msg::DELAY_RESP, domain: 0, two_step: false, correction: 0, source: me, seq: h.seq };
                        master_ev.send_to(&encode(&resp, &Message::DelayResp { receive: t4, requester: h.source }), to_gen).unwrap();
                    }
                }
            }
        }
        assert_eq!(clock.state(), ClockState::Locked { grandmaster: me.0, domain: 0 });
        let mut worst = 0i128;
        for _ in 0..20 {
            let err = clock.now_ns() - mtime();
            worst = worst.max(err.abs());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(worst < 100_000, "off by {worst} ns");
    }

    fn free_port() -> u16 { UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port() }
}
