//! Pioneer CDJ-400 (and the rest of the CDJ-HID family) over the deck's
//! **local USB HID** port.
//!
//! `lanhid` speaks the CDJ-3000 protocol over a socket: the deck is the host
//! and has to pass a vendor handshake. This is the other case — a CDJ-400 (or
//! an older CDJ/XDJ) plugged into the machine's own USB port, which puts a
//! plain vendor HID collection on the wire and needs **no handshake at all**.
//!
//! ## What the deck sends
//!
//! Report descriptor, read from the unit itself:
//!
//! ```text
//! 06 a0 ff 09 01 a1 01                           usage page 0xFFA0, usage 1
//! 09 02 a1 00                                    report ID 2
//! 06 a1 ff 09 03 09 04 15 80 25 7f 35 00 45 ff    usage page 0xFFA1
//! 75 08 95 14 81 02                              input:  20 bytes, i8
//! 09 05 09 06 ... 95 24 91 02                    output: 36 bytes (lamps)
//! ```
//!
//! One 20-byte input report; hidraw strips the report ID, so `read` hands
//! over the 20 payload bytes. The field layout is the family's, as Mixxx
//! documents it for the CDJ-2000Nexus / CDJ-900Nexus (`res/controllers/
//! Pioneer CDJ HID.hid.xml`, `Pioneer-CDJ-HID.js`) — the same 20-byte vendor
//! report — and it was confirmed byte for byte on a CDJ-400 with a captured
//! session (see `docs/hardware/cdj-400-hid.md`):
//!
//! | byte | bits / type | control |
//! |---|---|---|
//! | 0 | `0x01` `0x04` `0x08` `0x10` `0x20` `0x40` `0x80` | EJECT . PREV . NEXT . SEEK BACK . SEEK FWD . CUE . PLAY |
//! | 1 | `0x20` `0x40` `0x80` | RELOOP . LOOP OUT . LOOP IN |
//! | 2 | `0x08` `0x10` `0x20` `0x40` `0x80` | TIME . DELETE . CALL BACK . CALL FWD . MEMORY |
//! | 3 | `0x02` `0x08` `0x40` | JOG MODE . MASTER TEMPO . BACK |
//! | 4 | `0x10` `0x20` `0x40` `0x80` | 16 . 8 . 4 . 2-beat loop |
//! | 5 | `0x20` `0x40` `0x80` | hot cue 3 . 2 . 1 |
//! | 6 | `0x01` | TAG TRACK |
//! | 7 | `0x01` `0x20` | REV . platter touch (`0x40` = direction, `0x80` = moving) |
//! | 10 | u16 LE | browse knob |
//! | 12 | **i16 LE** | tempo fader, plus/minus 1000 end to end |
//! | 14 | **i16 LE** | jog counter, 4 counts per detent, ~16000 per turn |
//! | 18 | i16 LE | needle search |
//!
//! Verified on the CDJ-400 hardware: byte 0 (PLAY `0x80`, CUE `0x40`), byte 7
//! touch `0x20` against the direction/move bits, byte 12 tempo (-1000 .. +1000
//! exactly, positive toward the top) and byte 14 jog (4 counts per detent,
//! ~16000 per revolution). The rest of the table is Mixxx's for the family
//! and is untested on a 400.
//!
//! ## Why bother, when the unit also speaks MIDI
//!
//! MIDI gives 7-bit jog and 7-bit tempo. HID carries the platter at its full
//! resolution, its touch sensor and needle search, and it is the port the
//! deck's own lamps listen on (the 36-byte output report — not implemented
//! yet).
//!
//! ## Wiring
//!
//! Off by default; set the device in the environment:
//!
//! ```text
//! OPENDECK_CDJ400_HID=auto           # first 08e4:0143 on the bus
//! OPENDECK_CDJ400_HID=/dev/hidraw3   # a specific node
//! ```
//!
//! A hidraw node is root-only by default; udev must hand it to the deck's user
//! (rule in `docs/hardware/cdj-400-hid.md`).

use super::lanhid::JogScaler;
use super::Indicators;
use crate::input::{Event, UiEvent};
use opendeck_protocol::ControlEvent as CE;
use std::io::Read;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

/// Vendor/product of a CDJ-400 in PC (control) mode.
const CDJ400_VID: u16 = 0x08e4;
const CDJ400_PID: u16 = 0x0143;

/// Payload bytes in one input report (the descriptor says 20).
const REPORT_LEN: usize = 20;

/// Jog counts per platter revolution. Measured on the unit: a hand turn moved
/// the counter by ~16000, four counts per detent (4000 detents per turn).
/// This is the number to re-measure on a different model.
const JOG_COUNTS_PER_REV: f64 = 16_000.0;

/// Tempo fader end to end (bytes 12..13), as a signed value.
const TEMPO_RAW_SPAN: f32 = 1000.0;

/// One bit of a report that means a control was pressed.
struct Bit {
    byte: usize,
    mask: u8,
    act: Act,
}

/// What a control does. Held controls (CUE, hot cues, beat loops) fire on
/// both edges; everything else acts on the press.
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Play,
    Cue,
    Eject,
    LoopIn,
    LoopOut,
    Reloop,
    /// LOOP 1/2X: halve the running loop's length.
    LoopHalve,
    /// LOOP 2X: double it.
    LoopDouble,
    Reverse,
    JogMode,
    KeyLock,
    TimeMode,
    MemorySet,
    MemoryPrev,
    MemoryNext,
    MemoryDelete,
    /// TAG LIST: the deck's own key for this app's tag screen.
    TagListScreen,
    Back,
    SeekBack,
    SeekForward,
    TrackPrev,
    TrackNext,
    HotCue(u8),
    BeatLoop(f32),
    TempoReset,
    TempoRange,
    KnobPush,
    /// A key this app has no action for (the deck's FX keys, its LOCK, BEAT
    /// SELECT and TEXT MODE): the bit is watched so it can be logged, not
    /// swallowed silently.
    Ignored(&'static str),
}

/// The button table, bytes 0-7, from `janisso/cdj_400_hid`
/// (`controllers/Pioneer-CDJ-400-HID.js`), the map debugged on this deck.
/// Where it differs from Mixxx's family map it wins: byte 6 `0x01` is FX 1,
/// not TAG TRACK, and LOOP 1/2X and 2X live at byte 1 `0x04`/`0x08`.
const BITS: &[Bit] = &[
    // byte 0
    Bit { byte: 0, mask: 0x01, act: Act::Eject },
    Bit { byte: 0, mask: 0x04, act: Act::TrackPrev },
    Bit { byte: 0, mask: 0x08, act: Act::TrackNext },
    Bit { byte: 0, mask: 0x10, act: Act::SeekBack },
    Bit { byte: 0, mask: 0x20, act: Act::SeekForward },
    Bit { byte: 0, mask: 0x40, act: Act::Cue },
    Bit { byte: 0, mask: 0x80, act: Act::Play },
    // byte 1
    Bit { byte: 1, mask: 0x04, act: Act::LoopHalve },
    Bit { byte: 1, mask: 0x08, act: Act::LoopDouble },
    Bit { byte: 1, mask: 0x20, act: Act::Reloop },
    Bit { byte: 1, mask: 0x40, act: Act::LoopOut },
    Bit { byte: 1, mask: 0x80, act: Act::LoopIn },
    // byte 2
    Bit { byte: 2, mask: 0x04, act: Act::Ignored("TEXT MODE") },
    Bit { byte: 2, mask: 0x08, act: Act::TimeMode },
    Bit { byte: 2, mask: 0x10, act: Act::MemoryDelete },
    Bit { byte: 2, mask: 0x20, act: Act::MemoryPrev },
    Bit { byte: 2, mask: 0x40, act: Act::MemoryNext },
    Bit { byte: 2, mask: 0x80, act: Act::MemorySet },
    // byte 3
    Bit { byte: 3, mask: 0x02, act: Act::JogMode },
    Bit { byte: 3, mask: 0x04, act: Act::TempoReset },
    Bit { byte: 3, mask: 0x08, act: Act::KeyLock },
    Bit { byte: 3, mask: 0x10, act: Act::TempoRange },
    Bit { byte: 3, mask: 0x20, act: Act::KnobPush },
    Bit { byte: 3, mask: 0x40, act: Act::Back },
    // byte 4
    Bit { byte: 4, mask: 0x08, act: Act::Ignored("BEAT SELECT") },
    Bit { byte: 4, mask: 0x10, act: Act::BeatLoop(16.0) },
    Bit { byte: 4, mask: 0x20, act: Act::BeatLoop(8.0) },
    Bit { byte: 4, mask: 0x40, act: Act::BeatLoop(4.0) },
    Bit { byte: 4, mask: 0x80, act: Act::BeatLoop(2.0) },
    // byte 5: hot cues 1-3 (A-C)
    Bit { byte: 5, mask: 0x80, act: Act::HotCue(0) },
    Bit { byte: 5, mask: 0x40, act: Act::HotCue(1) },
    Bit { byte: 5, mask: 0x20, act: Act::HotCue(2) },
    // byte 6: the deck's FX keys and LOCK, then TAG LIST
    Bit { byte: 6, mask: 0x01, act: Act::Ignored("FX 1") },
    Bit { byte: 6, mask: 0x02, act: Act::Ignored("FX 2") },
    Bit { byte: 6, mask: 0x04, act: Act::Ignored("FX 3") },
    Bit { byte: 6, mask: 0x08, act: Act::Ignored("FX HOLD") },
    Bit { byte: 6, mask: 0x40, act: Act::Ignored("LOCK") },
    Bit { byte: 6, mask: 0x80, act: Act::TagListScreen },
    // byte 7
    Bit { byte: 7, mask: 0x01, act: Act::Reverse },
];

/// Bits the table above already owns, per byte (0-7). Anything else that
/// moves is logged, which is how a control nobody has identified yet gets
/// found from one press without a capture session.
const MAPPED: [u8; 8] = [
    0xFF, // 0: eject, prev, next, seek x2, cue, play
    0xEC, // 1: loop halve/double, reloop, loop out, loop in
    0xFC, // 2: text mode, time, delete, call x2, memory
    0x7E, // 3: jog mode, tempo reset, master tempo, tempo range, enter, back
    0xF8, // 4: beat select, beat loops
    0xE0, // 5: hot cues 3, 2, 1
    0xCF, // 6: fx 1-3, fx hold, lock, tag list
    0x21, // 7: reverse, platter touch
];

/// The platter touch sensor (byte 7). `0x40` (direction) and `0x80` (moving)
/// are reported while the jog turns and are not a touch.
const TOUCH_MASK: u8 = 0x20;

/// What the last report said, so edges and deltas can be worked out.
pub struct State {
    buttons: [u8; 8],
    jog_raw: i16,
    touch: bool,
    jog: JogScaler,
    last_tempo: Option<f32>,
    last_needle: Option<f32>,
    /// Browse knob position (bytes 10..11, u16 LE), so a turn becomes a delta.
    encoder_raw: Option<u16>,
    /// The previous report verbatim, to report bits nothing has mapped yet.
    raw: [u8; REPORT_LEN],
    /// The loop length this surface last asked the deck for. LOOP 1/2X and 2X
    /// work from it, because a surface owns no deck state and the app's loop
    /// length is not on the bus.
    loop_beats: f32,
    /// LOOP IN pressed and LOOP OUT not yet: the LOOP OUT lamp blinks until
    /// the loop is closed, as it does on the unit. Shared with the lamp
    /// thread, which is the one that blinks it.
    loop_pending: Arc<std::sync::atomic::AtomicBool>,
}

impl Default for State {
    fn default() -> Self {
        State {
            buttons: [0; 8],
            jog_raw: 0,
            touch: false,
            jog: JogScaler::per_rev(JOG_COUNTS_PER_REV),
            last_tempo: None,
            last_needle: None,
            encoder_raw: None,
            raw: [0; REPORT_LEN],
            loop_beats: 4.0,
            loop_pending: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }
}

impl State {
    pub fn new() -> Self {
        State::default()
    }

    /// A state that shares the loop-pending flag with the lamp thread.
    pub fn with_loop_flag(loop_pending: Arc<std::sync::atomic::AtomicBool>) -> Self {
        State { loop_pending, ..State::default() }
    }
}

/// One 20-byte report in, deck events out.
///
/// Pure apart from the `State` it is handed, so recorded reports can be
/// replayed in a test (see the bottom of the file).
pub fn decode(st: &mut State, r: &[u8]) -> Vec<Event> {
    if r.len() < REPORT_LEN {
        return Vec::new();
    }
    let mut out = Vec::new();

    // Every change in bytes 0..=8, mapped or not, with the bit: this is how a
    // key nobody has identified yet gets named from a single press (the bit
    // that moves while the others stay put is the key), and how a key whose
    // mapping is wrong gets spotted.
    if st.raw != [0; REPORT_LEN] {
        for i in 0..9 {
            let moved = r[i] ^ st.raw[i];
            if moved != 0 {
                log::debug!(
                    "cdj400-hid: byte {i} 0x{:02x} -> 0x{:02x} (bit 0x{moved:02x}{})",
                    st.raw[i],
                    r[i],
                    if moved & !MAPPED.get(i).copied().unwrap_or(0) != 0 { ", NOT MAPPED" } else { "" }
                );
            }
        }
    }
    st.raw.copy_from_slice(&r[..REPORT_LEN]);

    // Buttons, bytes 0-7: edges only.
    for b in BITS {
        let now = r[b.byte] & b.mask != 0;
        let was = st.buttons[b.byte] & b.mask != 0;
        if now {
            st.buttons[b.byte] |= b.mask;
        } else {
            st.buttons[b.byte] &= !b.mask;
        }
        if now == was {
            continue;
        }
        match b.act {
            // A held control: both edges matter.
            Act::Cue => out.push(Event::Deck(CE::Cue { pressed: now })),
            Act::HotCue(slot) => out.push(Event::Deck(if now {
                CE::HotCueTrigger { slot, held: true }
            } else {
                CE::HotCueRelease { slot }
            })),
            Act::BeatLoop(beats) => {
                st.loop_beats = beats;
                out.push(Event::Deck(CE::BeatLoop { beats, held: now }));
            }
            // Everything else acts on the press.
            _ if !now => continue,
            Act::Play => out.push(Event::Deck(CE::PlayPause)),
            Act::Eject => out.push(Event::Deck(CE::Eject)),
            Act::LoopIn => {
                st.loop_pending.store(true, std::sync::atomic::Ordering::Relaxed);
                out.push(Event::Deck(CE::LoopIn));
            }
            Act::LoopOut => {
                st.loop_pending.store(false, std::sync::atomic::Ordering::Relaxed);
                out.push(Event::Deck(CE::LoopOut));
            }
            Act::Reloop => {
                st.loop_pending.store(false, std::sync::atomic::Ordering::Relaxed);
                out.push(Event::Deck(CE::Reloop));
            }
            Act::Reverse => out.push(Event::Deck(CE::ReverseToggle)),
            Act::JogMode => out.push(Event::Deck(CE::JogModeToggle)),
            Act::KeyLock => out.push(Event::Deck(CE::KeyLockToggle)),
            Act::TimeMode => out.push(Event::Ui(UiEvent::TimeMode)),
            Act::MemorySet => out.push(Event::Deck(CE::MemoryCueSet)),
            Act::MemoryPrev => out.push(Event::Deck(CE::MemoryCueCall { next: false })),
            Act::MemoryNext => out.push(Event::Deck(CE::MemoryCueCall { next: true })),
            Act::MemoryDelete => out.push(Event::Deck(CE::MemoryCueDelete)),
            // TEMPO RESET: back to 0 %, i.e. the middle of the fader's travel.
            Act::TempoReset => out.push(Event::Deck(CE::TempoFader { position: 0.5 })),
            // TEMPO: the range key, 6 % -> 10 % -> 16 % -> WIDE and round
            // again, which is the app's own TEMPO RANGE setting.
            Act::TempoRange => out.push(Event::Ui(UiEvent::CycleSetting(
                crate::settings::Setting::TempoRange,
            ))),
            // The browse knob's push is ENTER: descend into the highlighted
            // folder, or load the highlighted track and go back to the deck
            // (`DeckApp` does exactly that with `Load` in BROWSE). BACK
            // (byte 3, 0x40) walks back up the tree.
            Act::KnobPush => out.push(Event::Deck(CE::Load)),
            Act::TagListScreen => out.push(Event::Ui(UiEvent::Screen(crate::input::Screen::TagList))),
            // LOOP 1/2X and 2X scale the length this surface last asked for.
            Act::LoopHalve => {
                st.loop_beats = (st.loop_beats / 2.0).clamp(1.0 / 32.0, 512.0);
                out.push(Event::Deck(CE::BeatLoop { beats: st.loop_beats, held: false }));
            }
            Act::LoopDouble => {
                st.loop_beats = (st.loop_beats * 2.0).clamp(1.0 / 32.0, 512.0);
                out.push(Event::Deck(CE::BeatLoop { beats: st.loop_beats, held: false }));
            }
            Act::Ignored(name) => log::debug!("cdj400-hid: {name} pressed, no action mapped"),
            Act::Back => out.push(Event::Deck(CE::Back)),
            Act::SeekBack => out.push(Event::Ui(UiEvent::TrackSearch { next: false })),
            Act::SeekForward => out.push(Event::Ui(UiEvent::TrackSearch { next: true })),
            Act::TrackPrev => out.push(Event::Deck(CE::BeatJumpKey { forward: false })),
            Act::TrackNext => out.push(Event::Deck(CE::BeatJumpKey { forward: true })),
        }
    }

    // Platter touch (byte 7).
    let touch = r[7] & TOUCH_MASK != 0;
    if touch != st.touch {
        out.push(Event::Deck(CE::JogTouch { touched: touch }));
        st.touch = touch;
    }

    // Jog (bytes 14..15, i16 LE).
    let jog_raw = i16::from_le_bytes([r[14], r[15]]);
    let native = jog_raw.wrapping_sub(st.jog_raw) as i32;
    st.jog_raw = jog_raw;
    if native != 0 {
        // Native counts to the engine's canonical tick, carrying the
        // remainder so a slow turn still scrubs.
        let delta = st.jog.step(native);
        if delta != 0 {
            // The firmware's velocity field is not calibrated to true rpm;
            // left 0 exactly as `lanhid` does.
            out.push(Event::Deck(CE::JogDelta { delta, velocity_rpm: 0.0 }));
        }
    }

    // Tempo fader (bytes 12..13, i16 LE).
    // Deck geometry: position 0 is the bottom of travel (fastest), 1 the top
    // (slowest). The unit raises the value to +1000 with the fader pushed UP,
    // and up is the slow end, so position = 0.5 - raw/2span. (First written
    // with a plus and reported backwards on the hardware — this is the sign.)
    let raw = i16::from_le_bytes([r[12], r[13]]) as f32;
    let position = (0.5 - raw / (2.0 * TEMPO_RAW_SPAN)).clamp(0.0, 1.0);
    // The deck repeats the fader in most reports; only a real move is an event.
    if st.last_tempo != Some(position) {
        st.last_tempo = Some(position);
        out.push(Event::Deck(CE::TempoFader { position }));
    }

    // Browse knob (bytes 10..11, u16 LE): one count per detent, so the
    // difference is the number of clicks. Wrapping, like the jog.
    let encoder_raw = u16::from_le_bytes([r[10], r[11]]);
    if let Some(prev) = st.encoder_raw {
        let delta = encoder_raw.wrapping_sub(prev) as i16 as i32;
        if delta != 0 {
            out.push(Event::Deck(CE::BrowseEncoderDelta { delta }));
        }
    }
    st.encoder_raw = Some(encoder_raw);

    // Needle search (bytes 18..19, i16 LE).
    let needle = ((i16::from_le_bytes([r[18], r[19]]) as f32 + 1.0) / 2.0).clamp(0.0, 1.0);
    if (needle - 0.5).abs() > 0.02 {
        if st.last_needle != Some(needle) {
            st.last_needle = Some(needle);
            out.push(Event::Deck(CE::NeedleSearch { position: needle }));
        }
    } else {
        st.last_needle = Some(needle);
    }

    out
}

/// Start the transport when `OPENDECK_CDJ400_HID` is set. Returns at once; the
/// device is watched for on its own thread, so plugging the deck in after
/// launch (or re-plugging it) just starts working.
/// Is a CDJ-400 attached right now?  The app mirrors the deck's live status
/// (`lanhid::Feed`) only while a CDJ in Control Mode is on the network; the
/// lamp thread needs it too, for the time the jog ring is drawn from.
static ATTACHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True while the deck is open.
pub fn attached() -> bool {
    ATTACHED.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn spawn_from_env(tx: Sender<Event>, ind: Arc<Indicators>) {
    let Ok(target) = std::env::var("OPENDECK_CDJ400_HID") else {
        return;
    };
    if target.trim().is_empty() {
        return;
    }
    if let Err(e) = std::thread::Builder::new()
        .name("cdj400-hid".into())
        .spawn(move || run(&target, tx, ind))
    {
        log::warn!("cdj400-hid: {e}");
    }
}

fn run(target: &str, tx: Sender<Event>, ind: Arc<Indicators>) {
    let mut announced = false;
    let mut leds_started = false;
    // LOOP IN pressed, LOOP OUT not yet: the lamp thread blinks LOOP OUT.
    let loop_pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
    loop {
        let (mut dev, name) = match open(target) {
            Ok(d) => d,
            Err(e) => {
                if !announced {
                    log::info!("cdj400-hid: waiting for the deck ({e})");
                    announced = true;
                }
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        log::info!("cdj400-hid: {name} is a PIONEER CDJ-400");
        announced = false;
        ATTACHED.store(true, std::sync::atomic::Ordering::Relaxed);

        // The lamps are opt-in: the output report's layout is Mixxx's guess
        // for the family, never confirmed on a CDJ-400.
        if !leds_started && std::env::var("OPENDECK_CDJ400_LEDS").is_ok() {
            leds_started = true;
            spawn_leds(name.clone(), Arc::clone(&ind), Arc::clone(&loop_pending));
        }

        let mut st = State::with_loop_flag(Arc::clone(&loop_pending));
        let mut buf = [0u8; REPORT_LEN];
        loop {
            match dev.read(&mut buf) {
                Ok(0) => continue,
                Ok(n) => {
                    log::trace!("cdj400-hid rx: {:02X?}", &buf[..n]);
                    for ev in decode(&mut st, &buf[..n]) {
                        if tx.send(ev).is_err() {
                            return;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    log::info!("cdj400-hid: {name} gone ({e}), watching for it");
                    ATTACHED.store(false, std::sync::atomic::Ordering::Relaxed);
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Open the deck's hidraw node: the one named, or the first one on the bus
/// whose HID_ID is `0003:000008E4:00000143`.
///
/// The kernel hands a hidraw reader whole reports, exactly the 20 payload
/// bytes the descriptor declares, so plain `std::fs` is all the transport
/// needs — no HID library, and nothing to cross-compile.
fn open(target: &str) -> Result<(std::fs::File, String), String> {
    if target != "auto" {
        let f = std::fs::File::open(target).map_err(|e| format!("{target}: {e}"))?;
        return Ok((f, target.to_string()));
    }
    let want = format!("HID_ID=0003:{CDJ400_VID:08X}:{CDJ400_PID:08X}");
    let dir = std::fs::read_dir("/sys/class/hidraw").map_err(|e| e.to_string())?;
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let uevent = format!("/sys/class/hidraw/{name}/device/uevent");
        let Ok(text) = std::fs::read_to_string(&uevent) else { continue };
        if text.lines().any(|l| l.trim() == want) {
            let node = format!("/dev/{name}");
            let f = std::fs::File::open(&node).map_err(|e| format!("{node}: {e}"))?;
            return Ok((f, node));
        }
    }
    Err(format!("no {CDJ400_VID:04x}:{CDJ400_PID:04x} on the bus"))
}

/// The lights report as the deck takes it: 36 bytes in all, the first being
/// report ID **1**, and the lamps at the very indices Mixxx lists.
///
/// Taken from `janisso/cdj_400_hid` (`controllers/python/cdj400_led_interactive.py`),
/// a project written for this deck and debugged on hardware: `REPORT_ID = 0x01`
/// — "confirmed working for LEDs" — and `REPORT_LENGTH = 36`, the OUT endpoint's
/// `wMaxPacketSize`. Writing report ID 2, or shifting the lamps by one to make
/// room for an ID, lights nothing at all on the unit.
const LIGHTS_LEN: usize = 36;
const REPORT_ID_LIGHTS: u8 = 1;

/// Build the 36-byte lights report: report ID 1, then the lamp bits at the
/// family's indices (4 play/cue/loop, 5 master tempo, 6 jog mode/reverse,
/// 7 hot cues, 8 browse). Lamps OpenDeck has no indicator for stay at 0.
fn led_frame(
    ind: &Indicators,
    loop_pending: bool,
    blink_on: bool,
    time: (u8, u8, u8),
) -> [u8; LIGHTS_LEN] {
    use super::config::Indicator as I;
    let mut f = [0u8; LIGHTS_LEN];
    f[0] = REPORT_ID_LIGHTS;
    let on = |i: I| ind.is_on(i, |_| None);

    // byte 4: the transport lamps.
    // The loop pair behaves as it does on the unit: LOOP IN lights when the
    // loop is opened, LOOP OUT blinks until it is closed, and both are steady
    // while the loop runs. The blink is ours: the deck follows the bit, and a
    // bit rewritten while already set would blink *every* lamp (measured).
    let looping = on(I::Loop);
    if looping && !loop_pending { f[4] |= 0x08; }        // reloop_exit
    if loop_pending { if blink_on { f[4] |= 0x10; } }    // loop_out: blinking
    else if looping { f[4] |= 0x10; }                    // loop_out: steady
    if looping || loop_pending { f[4] |= 0x20; }         // loop_in
    // Steady only: the deck blinks a lamp whose bit is written again while it
    // is already set, so any blinking bit here blinks every other lamp with it
    // (measured on the unit).
    if on(I::Cue) { f[4] |= 0x40; }
    if on(I::Playing) { f[4] |= 0x80; }

    // byte 5: MASTER TEMPO (the deck's key lock)
    if on(I::KeyLock) { f[5] |= 0x80; }

    // byte 6: the JOG MODE lamp and REV.
    // 0x40 alone lights the button's LED *and* the ring around the platter;
    // 0x20 and 0x80 light the ring only, and setting all three shows the ring
    // with the button dark. Measured on the unit, one bit at a time.
    if on(I::Slip) { f[6] |= 0x10; }        // reverse
    if on(I::Vinyl) { f[6] |= 0x40; }       // jog mode: button + ring

    // byte 7: the three hot cues, green when set and red when empty
    let cue_lamp = |set: bool, red: u8, green: u8, f: &mut [u8; LIGHTS_LEN]| {
        if set { f[7] |= green } else { f[7] |= red }
    };
    cue_lamp(on(I::HotCue2), 0x08, 0x04, &mut f);
    cue_lamp(on(I::HotCue1), 0x20, 0x10, &mut f);
    cue_lamp(on(I::HotCue0), 0x80, 0x40, &mut f);

    // byte 8: BROWSE, always available while the browser exists
    f[8] |= 0x01;

    // bytes 12-14: the time (minutes, seconds, hundredths).  The deck draws the
    // jog ring from it: with the seconds running the lit wedge travels round
    // the platter.  Captured from VirtualDJ driving this deck — it sends ~64
    // frames a second, the time advancing, and nothing else that changes.
    f[12] = time.0;
    f[13] = time.1;
    f[14] = time.2;
    f
}

/// Push the lamps to the deck, writing only when a lamp really changes:
/// rewriting an unchanged frame makes the deck blink the bits that are set
/// (measured on the unit).
fn spawn_leds(node: String, ind: Arc<Indicators>, loop_pending: Arc<std::sync::atomic::AtomicBool>) {
    if let Err(e) = std::thread::Builder::new().name("cdj400-leds".into()).spawn(move || {
        log::info!("cdj400-hid: driving the lamps on {node}");
        loop {
            let Ok(mut dev) = std::fs::OpenOptions::new().write(true).open(&node) else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            let mut last = [0xFFu8; LIGHTS_LEN];
            let mut first = true;
            let mut ticks = 0u32;
            loop {
                // 250 ms on, 250 ms off: the LOOP OUT blink while the loop is
                // still open. Nothing else in the frame moves, so the other
                // lamps stay steady.
                let pending = loop_pending.load(std::sync::atomic::Ordering::Relaxed);
                let blink_on = (ticks / 5).is_multiple_of(2);
                // The time the deck shows: elapsed minutes, seconds, hundredths.
                // It only moves while a track plays, so a paused deck writes
                // nothing and the ring stands still.
                let live = ind.cdj.live();
                let time = if live.loaded {
                    let ms = live.position_ms;
                    let s = ms / 1000;
                    (((s / 60) % 60) as u8, (s % 60) as u8, ((ms % 1000) / 10) as u8)
                } else {
                    (0, 0, 0)
                };
                if ticks % 20 == 0 {
                    log::debug!(
                        "cdj400-hid: ring time {:02}:{:02}.{:02} loaded={} pos_ms={} attached={}",
                        time.0, time.1, time.2, live.loaded, live.position_ms, attached()
                    );
                }
                let frame = led_frame(&ind, pending, blink_on, time);
                ticks = ticks.wrapping_add(1);
                if frame != last {
                    use std::io::Write;
                    // The deck wants the report prefixed with a zero byte: it is
                    // what VirtualDJ writes (37 bytes), and without it the time
                    // bytes are read one place off and the jog ring does not
                    // move (measured: 36 bytes = still, 37 with the zero = the
                    // wedge travels with the seconds).
                    let mut out = [0u8; LIGHTS_LEN + 1];
                    out[1..].copy_from_slice(&frame);
                    match dev.write_all(&out) {
                        Ok(()) => {
                            if first {
                                log::info!(
                                    "cdj400-hid: first lamp frame written ({} bytes): {:02X?}",
                                    out.len(),
                                    out
                                );
                                first = false;
                            }
                            last = frame;
                        }
                        Err(e) => {
                            log::info!("cdj400-hid: lamp write failed ({e}), reopening");
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }) {
        log::warn!("cdj400-leds: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report with the fields set the way the capture showed them.
    fn report(byte0: u8, byte7: u8, tempo: i16, jog: i16) -> Vec<u8> {
        let mut r = vec![0u8; REPORT_LEN];
        r[0] = byte0;
        r[7] = byte7;
        r[12..14].copy_from_slice(&tempo.to_le_bytes());
        r[14..16].copy_from_slice(&jog.to_le_bytes());
        r
    }

    fn deck(evs: &[Event]) -> Vec<CE> {
        evs.iter()
            .filter_map(|e| match e {
                Event::Deck(c) => Some(*c),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn play_is_one_edge_not_a_level() {
        let mut st = State::new();
        let evs = deck(&decode(&mut st, &report(0x80, 0, 0, 0)));
        assert!(matches!(evs.as_slice(), [CE::PlayPause]), "{evs:?}");
        assert!(
            deck(&decode(&mut st, &report(0x80, 0, 0, 0))).is_empty(),
            "holding it is not another press"
        );
        assert!(
            deck(&decode(&mut st, &report(0, 0, 0, 0))).is_empty(),
            "release is not a press"
        );
        let evs = deck(&decode(&mut st, &report(0x80, 0, 0, 0)));
        assert!(matches!(evs.as_slice(), [CE::PlayPause]), "{evs:?}");
    }

    #[test]
    fn cue_is_momentary() {
        let mut st = State::new();
        let evs = deck(&decode(&mut st, &report(0x40, 0, 0, 0)));
        assert!(matches!(evs.as_slice(), [CE::Cue { pressed: true }]), "{evs:?}");
        let evs = deck(&decode(&mut st, &report(0, 0, 0, 0)));
        assert!(matches!(evs.as_slice(), [CE::Cue { pressed: false }]), "{evs:?}");
    }

    #[test]
    fn tempo_ends_are_0_and_1() {
        let mut st = State::new();
        let top = deck(&decode(&mut st, &report(0, 0, 1000, 0)));
        let bottom = deck(&decode(&mut st, &report(0, 0, -1000, 0)));
        match (&top[0], &bottom[0]) {
            (CE::TempoFader { position: t }, CE::TempoFader { position: b }) => {
                // +1000 is the fader pushed up, which is the slow end: 0.0.
                assert!((t - 0.0).abs() < 1e-6, "up is 0.0, got {t}");
                assert!((b - 1.0).abs() < 1e-6, "down is 1.0, got {b}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_repeated_fader_readout_is_not_an_event() {
        let mut st = State::new();
        decode(&mut st, &report(0, 0, 100, 0));
        assert!(deck(&decode(&mut st, &report(0, 0, 100, 0))).is_empty());
    }

    #[test]
    fn a_full_turn_scrubs_one_and_a_half_seconds() {
        let mut st = State::new();
        decode(&mut st, &report(0, 0, 0, 0));
        let mut total = 0;
        let mut raw: i16 = 0;
        // One platter revolution, in the four-count steps the deck reports.
        for _ in 0..(JOG_COUNTS_PER_REV as i32 / 4) {
            raw = raw.wrapping_add(4);
            for ev in decode(&mut st, &report(0, 0, 0, raw)) {
                if let Event::Deck(CE::JogDelta { delta, .. }) = ev {
                    total += delta;
                }
            }
        }
        // 1.8 s of audio at JOG_SECS_PER_TICK = 0.020 gives 90 canonical ticks.
        assert!((85..=95).contains(&total), "canonical ticks per turn: {total}");
    }

    #[test]
    fn the_platter_touch_is_the_touch_bit_not_the_movement_bits() {
        let mut st = State::new();
        // Turning the platter without touching the top plate: direction and
        // movement bits, no touch.
        let evs = deck(&decode(&mut st, &report(0, 0xC0, 0, 0)));
        assert!(evs.is_empty(), "not a touch: {evs:?}");
        let evs = deck(&decode(&mut st, &report(0, 0xE0, 0, 0)));
        assert!(matches!(evs.as_slice(), [CE::JogTouch { touched: true }]), "{evs:?}");
    }

    #[test]
    fn loop_halve_and_double_scale_the_length() {
        // Byte 1 0x04 / 0x08, from the map debugged on this deck: they were
        // missing entirely, which is why the LOOP 1/2X and 2X keys did nothing.
        let mut st = State::new();
        let mut r = report(0, 0, 0, 0);
        r[1] = 0x08;
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::BeatLoop { beats, .. }] if (beats - 8.0).abs() < 1e-6), "{evs:?}");
        r[1] = 0;
        decode(&mut st, &r);
        r[1] = 0x04;
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::BeatLoop { beats, .. }] if (beats - 4.0).abs() < 1e-6), "{evs:?}");
    }

    #[test]
    fn the_tag_list_key_opens_the_tag_screen() {
        // Byte 6 0x80. Byte 6 0x01 is FX 1 on this deck, not TAG TRACK.
        let mut st = State::new();
        let mut r = report(0, 0, 0, 0);
        r[6] = 0x80;
        let evs = decode(&mut st, &r);
        assert!(
            matches!(evs.as_slice(), [Event::Ui(UiEvent::Screen(crate::input::Screen::TagList))]),
            "{evs:?}"
        );
        // FX 1 must not be mistaken for it.
        let mut st = State::new();
        let mut r = report(0, 0, 0, 0);
        r[6] = 0x01;
        assert!(deck(&decode(&mut st, &r)).is_empty());
    }

    #[test]
    fn the_time_goes_in_bytes_12_to_14() {
        // The deck draws the jog ring from the time: minutes, seconds,
        // hundredths.  Captured from VirtualDJ driving this deck.
        let f = led_frame(&Indicators::default(), false, true, (2, 34, 56));
        assert_eq!((f[12], f[13], f[14]), (2, 34, 56));
    }

    #[test]
    fn the_loop_out_lamp_blinks_until_the_loop_is_closed() {
        use super::super::bit;
        let ind = Indicators::default();
        // LOOP IN pressed, LOOP OUT not yet: IN steady, OUT blinking.
        assert_eq!(led_frame(&ind, true, true, (0, 0, 0))[4] & 0x20, 0x20, "loop in lit");
        assert_eq!(led_frame(&ind, true, true, (0, 0, 0))[4] & 0x10, 0x10, "loop out on in phase");
        assert_eq!(led_frame(&ind, true, false, (0, 0, 0))[4] & 0x10, 0, "loop out off in the other phase");
        // Closed and running: both steady, reloop lit.
        ind.store(bit::LOOP);
        let f = led_frame(&ind, false, false, (0, 0, 0));
        assert_eq!(f[4] & 0x20, 0x20, "loop in steady");
        assert_eq!(f[4] & 0x10, 0x10, "loop out steady");
        assert_eq!(f[4] & 0x08, 0x08, "reloop lit");
    }

    #[test]
    fn hot_cues_are_held() {
        let mut st = State::new();
        assert!(deck(&decode(&mut st, &report(0, 0, 0, 0))).is_empty());
        let mut r = report(0, 0, 0, 0);
        r[5] = 0x80; // hot cue 1
        let evs = deck(&decode(&mut st, &r));
        assert!(
            matches!(evs.as_slice(), [CE::HotCueTrigger { slot: 0, held: true }]),
            "{evs:?}"
        );
        r[5] = 0;
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::HotCueRelease { slot: 0 }]), "{evs:?}");
    }

    #[test]
    fn the_tempo_key_cycles_the_range() {
        let mut st = State::new();
        let mut r = report(0, 0, 0, 0);
        r[3] = 0x10; // TEMPO, as the deck reports it
        let evs = decode(&mut st, &r);
        assert!(
            matches!(
                evs.as_slice(),
                [Event::Ui(UiEvent::CycleSetting(crate::settings::Setting::TempoRange))]
            ),
            "{evs:?}"
        );
        // Held: no repeat, one press one step.
        assert!(decode(&mut st, &r).is_empty());
    }

    #[test]
    fn the_knob_push_is_enter() {
        let mut st = State::new();
        let mut r = report(0, 0, 0, 0);
        r[3] = 0x20; // browse knob pressed
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::Load]), "{evs:?}");
        // BACK sits next door on byte 3 and must not be confused with it.
        let mut r = report(0, 0, 0, 0);
        r[3] = 0x40;
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::Back]), "{evs:?}");
    }

    #[test]
    fn the_browse_knob_reports_clicks() {
        // Measured on the unit: byte 10 counts one per detent in both
        // directions, and the rest of the report carries it unchanged.
        let mut st = State::new();
        let mut r = report(0, 0, 0, 0);
        r[10] = 0x32;
        decode(&mut st, &r);
        r[10] = 0x35;
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::BrowseEncoderDelta { delta: 3 }]), "{evs:?}");
        r[10] = 0x33;
        let evs = deck(&decode(&mut st, &r));
        assert!(matches!(evs.as_slice(), [CE::BrowseEncoderDelta { delta: -2 }]), "{evs:?}");
        // No turn, no event.
        assert!(deck(&decode(&mut st, &r)).is_empty());
    }

    #[test]
    fn the_lamp_frame_is_36_bytes_starting_with_report_id_1() {
        // Exactly what cdj400_led_interactive.py writes: REPORT_ID 0x01 and a
        // 36-byte packet, the OUT endpoint's wMaxPacketSize.
        let f = led_frame(&Indicators::default(), false, true, (0, 0, 0));
        assert_eq!(f.len(), 36);
        assert_eq!(f[0], 1, "report ID 1 is the one the deck takes");
        assert_eq!(f[1..4], [0, 0, 0], "the dummies stay zero");
        assert_eq!(f[8] & 0x01, 0x01, "the BROWSE lamp is on");
    }

    #[test]
    fn the_master_tempo_and_vinyl_lamps_follow_the_deck() {
        use super::super::bit;
        let ind = Indicators::default();
        assert_eq!(led_frame(&ind, false, true, (0, 0, 0))[5] & 0x80, 0, "master tempo dark");
        assert_eq!(led_frame(&ind, false, true, (0, 0, 0))[6] & 0x40, 0, "vinyl dark");
        ind.store(bit::KEY_LOCK);
        assert_eq!(led_frame(&ind, false, true, (0, 0, 0))[5] & 0x80, 0x80, "master tempo lit");
        ind.store(bit::KEY_LOCK | bit::VINYL);
        // 0x40 is the bit that lights the JOG MODE button together with the
        // ring; the family's 0x20/0x80 light the ring alone, so they stay off.
        assert_eq!(led_frame(&ind, false, true, (0, 0, 0))[6], 0x40, "jog mode button + ring, nothing else");
    }

    #[test]
    fn a_short_report_is_ignored() {
        let mut st = State::new();
        assert!(decode(&mut st, &[0u8; 8]).is_empty());
    }
}
