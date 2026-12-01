//! RTP packets of L24 audio (RFC 3550, RFC 3190).

/// The dynamic payload type the SDP maps to L24/48000.
pub const PAYLOAD_TYPE: u8 = 96;
/// The fixed RTP header, no CSRCs or extensions.
pub const HEADER_LEN: usize = 12;

/// Write one RTP packet into `out` (cleared first): the header, then
/// `samples` (interleaved, -1..1) as big-endian 24-bit integers, clipped.
pub fn packet(out: &mut Vec<u8>, seq: u16, ts: u32, ssrc: u32, samples: &[f32]) {
    out.clear();
    out.push(0x80);                 // V=2, no padding, extension or CSRCs
    out.push(PAYLOAD_TYPE);         // marker 0
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&ts.to_be_bytes());
    out.extend_from_slice(&ssrc.to_be_bytes());
    for &s in samples {
        out.extend_from_slice(&l24(s));
    }
}

/// One sample as L24: big-endian two's complement, full scale ±8 388 607.
pub fn l24(s: f32) -> [u8; 3] {
    let v = if s.is_nan() { 0.0 } else { s.clamp(-1.0, 1.0) };
    let i = (v * 8_388_607.0).round() as i32;
    let b = i.to_be_bytes();
    [b[1], b[2], b[3]]
}

/// The header fields of a received packet, and its payload.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed<'a> {
    pub payload_type: u8,
    pub seq: u16,
    pub ts: u32,
    pub ssrc: u32,
    pub payload: &'a [u8],
}

/// Read an RTP packet (for tests and receivers).  `None` if it isn't one.
pub fn parse(p: &[u8]) -> Option<Parsed<'_>> {
    if p.len() < HEADER_LEN || p[0] >> 6 != 2 { return None; }
    let cc = (p[0] & 0x0f) as usize;
    let start = HEADER_LEN + 4 * cc;
    if p.len() < start { return None; }
    Some(Parsed {
        payload_type: p[1] & 0x7f,
        seq: u16::from_be_bytes([p[2], p[3]]),
        ts: u32::from_be_bytes([p[4], p[5], p[6], p[7]]),
        ssrc: u32::from_be_bytes([p[8], p[9], p[10], p[11]]),
        payload: &p[start..],
    })
}

/// L24 payload back to samples.
pub fn samples(payload: &[u8]) -> Vec<f32> {
    payload.chunks_exact(3)
        .map(|b| (i32::from_be_bytes([b[0], b[1], b[2], 0]) >> 8) as f32 / 8_388_607.0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_round_trips() {
        let mut out = Vec::new();
        let s = [0.0, 0.5, -0.5, 1.0, -1.0, 2.0];
        packet(&mut out, 65_535, 0xdead_beef, 7, &s);
        assert_eq!(out.len(), HEADER_LEN + 3 * s.len());
        let p = parse(&out).unwrap();
        assert_eq!((p.payload_type, p.seq, p.ts, p.ssrc), (96, 65_535, 0xdead_beef, 7));
        let back = samples(p.payload);
        for (a, b) in back.iter().zip([0.0, 0.5, -0.5, 1.0, -1.0, 1.0]) {
            assert!((a - b).abs() < 1e-6, "{a} vs {b}");
        }
    }

    #[test]
    fn l24_is_big_endian_twos_complement() {
        assert_eq!(l24(0.0), [0, 0, 0]);
        assert_eq!(l24(1.0), [0x7f, 0xff, 0xff]);
        assert_eq!(l24(-1.0), [0x80, 0x00, 0x01]);
        assert_eq!(l24(f32::NAN), [0, 0, 0]);
    }
}
