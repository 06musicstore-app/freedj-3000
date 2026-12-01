//! AES67 network audio, the sending side.
//!
//! A deck that plays to a networked mixer instead of a sound card:
//!
//! - [`rtp`]: the audio, as RTP packets of 24-bit linear PCM (L24), 48 kHz,
//!   1 ms each (48 frames), the AES67 default;
//! - [`sdp`]: the stream's description (SDP), announced over SAP so mixers
//!   and PipeWire find it by name;
//! - [`ptp`]: a PTPv2 (IEEE 1588-2008) follower.  The mixer is normally the
//!   network's grandmaster clock; the RTP timestamps are its time in
//!   samples (`mediaclk:direct=0`), so the deck plays at the mixer's rate
//!   and no rate conversion is needed on either side.
//!
//! With no grandmaster on the network the clock runs free from the host's
//! own, so a receiver that doesn't need PTP (PipeWire, GStreamer) still
//! plays the stream.

pub mod ptp;
pub mod rtp;
pub mod sdp;
mod stream;

pub use ptp::{Clock, ClockState, PtpConfig};
pub use stream::{Stream, StreamConfig};

/// The AES67 media rate.
pub const SAMPLE_RATE: u32 = 48_000;
/// Frames per packet at the default packet time, 1 ms.
pub const FRAMES_PER_PACKET: usize = 48;
