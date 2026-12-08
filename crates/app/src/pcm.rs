//! A deck's decoded track (`docs/design/paged-track.md`).
//!
//! Today it holds the whole track, interleaved f32, and reads as a slice.
//! It carries an id that stays the same while a streaming load grows it, so
//! the stems bank and DVS know the track by its id, not by the address of
//! whichever buffer holds it now (each grow is a new buffer).  The ring
//! mode (`OPENDECK_TRACK_BUFFER=ring`) keeps only windows of the track and
//! is read through this type instead of a slice.

use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A new track's id: never 0 (no track), never reused in this process.
pub fn new_id() -> u64 { NEXT_ID.fetch_add(1, Ordering::Relaxed) }

pub struct Pcm {
    id:   u64,
    data: Vec<f32>,
}

impl Pcm {
    /// A track of its own.
    pub fn new(data: Vec<f32>) -> Pcm { Pcm { id: new_id(), data } }
    /// More (or all) of track `id`, still loading.
    pub fn of(id: u64, data: Vec<f32>) -> Pcm { Pcm { id, data } }
    /// No track.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn empty() -> Pcm { Pcm { id: 0, data: Vec::new() } }
    /// Which track this is.
    pub fn id(&self) -> u64 { self.id }
}

impl std::ops::Deref for Pcm {
    type Target = [f32];
    fn deref(&self) -> &[f32] { &self.data }
}

impl std::fmt::Debug for Pcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pcm(track {}, {} samples)", self.id, self.data.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_keeps_its_id_as_it_grows_and_a_new_one_gets_its_own() {
        let a = Pcm::new(vec![0.0; 4]);
        let grown = Pcm::of(a.id(), vec![0.0; 8]);
        assert_eq!(grown.id(), a.id());
        assert_eq!(grown.len(), 8);
        let b = Pcm::new(vec![0.0; 4]);
        assert_ne!(b.id(), a.id());
        assert_ne!(a.id(), 0);
        assert_eq!(Pcm::empty().id(), 0);
    }
}
