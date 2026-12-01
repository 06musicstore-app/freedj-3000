//! The stream's SDP (RFC 4566, AES67 §8) and its SAP announcement
//! (RFC 2974), which is how mixers and PipeWire discover it.

use std::net::{Ipv4Addr, SocketAddrV4};

/// SAP's well-known group and port (the AES67 / Dante / PipeWire one:
/// administratively scoped, 239.255.255.255).
pub const SAP_ADDR: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 255), 9875);

/// What the SDP says about the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefClock {
    /// Locked to a PTP grandmaster: its identity and domain.
    Ptp { grandmaster: [u8; 8], domain: u8 },
    /// No grandmaster: the sender's own clock, named by its MAC.
    Local { mac: [u8; 6] },
}

/// Everything in the SDP.
#[derive(Clone, Debug)]
pub struct Description {
    pub name: String,
    /// Changes only when a new session starts.
    pub session_id: u64,
    /// Bumped whenever the description changes (a new grandmaster).
    pub version: u64,
    pub source: Ipv4Addr,
    pub dest: SocketAddrV4,
    pub channels: u16,
    pub frames_per_packet: usize,
    pub clock: RefClock,
}

impl Description {
    /// The SDP text.  CRLF line ends, as RFC 4566 asks.
    pub fn sdp(&self) -> String {
        let ip = self.dest.ip();
        // A multicast connection address carries a TTL.
        let conn = if ip.is_multicast() { format!("{ip}/32") } else { ip.to_string() };
        let ptime = self.frames_per_packet as f64 * 1000.0 / crate::SAMPLE_RATE as f64;
        let mut s = String::new();
        let mut line = |l: String| { s.push_str(&l); s.push_str("\r\n"); };
        line("v=0".into());
        line(format!("o=- {} {} IN IP4 {}", self.session_id, self.version, self.source));
        line(format!("s={}", self.name.replace(['\r', '\n'], " ")));
        line(format!("c=IN IP4 {conn}"));
        line("t=0 0".into());
        match self.clock {
            RefClock::Ptp { domain, .. } => line(format!("a=clock-domain:PTPv2 {domain}")),
            RefClock::Local { .. } => {}
        }
        line(format!("m=audio {} RTP/AVP {}", self.dest.port(), crate::rtp::PAYLOAD_TYPE));
        line(format!("i={} channels", self.channels));
        line(format!("a=rtpmap:{} L24/{}/{}", crate::rtp::PAYLOAD_TYPE, crate::SAMPLE_RATE, self.channels));
        line("a=sendonly".into());
        line(format!("a=ptime:{}", trim(ptime)));
        line(format!("a=framecount:{}", self.frames_per_packet));
        match self.clock {
            RefClock::Ptp { grandmaster, domain } =>
                line(format!("a=ts-refclk:ptp=IEEE1588-2008:{}:{domain}", hex(&grandmaster))),
            RefClock::Local { mac } => line(format!("a=ts-refclk:localmac={}", hex(&mac))),
        }
        line("a=mediaclk:direct=0".into());
        s
    }
}

fn trim(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join("-")
}

/// A SAP packet announcing (or, `delete`, withdrawing) `sdp` from `source`.
pub fn sap(source: Ipv4Addr, sdp: &str, delete: bool) -> Vec<u8> {
    let mut p = Vec::with_capacity(24 + sdp.len());
    p.push(if delete { 0x24 } else { 0x20 });   // V=1, IPv4, T = announce / delete
    p.push(0);                                  // no authentication
    p.extend_from_slice(&hash16(sdp).to_be_bytes());
    p.extend_from_slice(&source.octets());
    p.extend_from_slice(b"application/sdp\0");
    p.extend_from_slice(sdp.as_bytes());
    p
}

/// The SAP message id: any 16-bit hash that changes with the SDP.
fn hash16(s: &str) -> u16 {
    // FNV-1a, folded.
    let mut h: u32 = 0x811c_9dc5;
    for b in s.bytes() { h = (h ^ b as u32).wrapping_mul(0x0100_0193); }
    ((h >> 16) ^ h) as u16
}

/// A received SAP packet: whether it is a deletion, and its SDP text.
pub fn parse_sap(p: &[u8]) -> Option<(bool, &str)> {
    if p.len() < 8 || p[0] >> 5 != 1 { return None; }
    let delete = p[0] & 0x04 != 0;
    let ipv6 = p[0] & 0x10 != 0;
    let auth = p[1] as usize * 4;
    let mut i = 4 + if ipv6 { 16 } else { 4 } + auth;
    let rest = p.get(i..)?;
    if rest.starts_with(b"v=0") {
        // No payload type: SDP is implied.
    } else {
        let nul = rest.iter().position(|&b| b == 0)?;
        i += nul + 1;
    }
    Some((delete, std::str::from_utf8(p.get(i..)?).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desc(clock: RefClock, dest: SocketAddrV4) -> Description {
        Description {
            name: "OpenDeck test".into(), session_id: 42, version: 1,
            source: Ipv4Addr::new(192, 168, 1, 20), dest, channels: 2,
            frames_per_packet: 48, clock,
        }
    }

    #[test]
    fn the_sdp_is_an_aes67_one() {
        let d = desc(RefClock::Ptp { grandmaster: [0, 0x1d, 0xc1, 0xff, 0xfe, 1, 2, 3], domain: 0 },
                     SocketAddrV4::new(Ipv4Addr::new(239, 69, 1, 20), 5004));
        let s = d.sdp();
        for want in [
            "o=- 42 1 IN IP4 192.168.1.20\r\n",
            "s=OpenDeck test\r\n",
            "c=IN IP4 239.69.1.20/32\r\n",
            "m=audio 5004 RTP/AVP 96\r\n",
            "a=rtpmap:96 L24/48000/2\r\n",
            "a=ptime:1\r\n",
            "a=ts-refclk:ptp=IEEE1588-2008:00-1D-C1-FF-FE-01-02-03:0\r\n",
            "a=mediaclk:direct=0\r\n",
            "a=clock-domain:PTPv2 0\r\n",
        ] {
            assert!(s.contains(want), "missing {want:?} in\n{s}");
        }
    }

    #[test]
    fn a_unicast_stream_has_no_ttl_and_a_free_clock_names_its_mac() {
        let d = desc(RefClock::Local { mac: [2, 0, 0, 0, 0, 9] },
                     SocketAddrV4::new(Ipv4Addr::LOCALHOST, 6000));
        let s = d.sdp();
        assert!(s.contains("c=IN IP4 127.0.0.1\r\n"));
        assert!(s.contains("a=ts-refclk:localmac=02-00-00-00-00-09\r\n"));
        assert!(!s.contains("clock-domain"));
    }

    #[test]
    fn sap_round_trips() {
        let sdp = "v=0\r\ns=x\r\n";
        let p = sap(Ipv4Addr::new(10, 0, 0, 1), sdp, false);
        assert_eq!(parse_sap(&p), Some((false, sdp)));
        let p = sap(Ipv4Addr::new(10, 0, 0, 1), sdp, true);
        assert_eq!(parse_sap(&p), Some((true, sdp)));
        assert_ne!(hash16("a"), hash16("b"));
    }
}
