//! A music catalogue online as a source: the SOURCE screen lists it beside
//! the local library, the sticks and LINK, and BROWSE walks it like one.
//!
//! The platform provides it ([`crate::Platform::catalog`]); the native apps
//! provide none, so none of this is reachable there.  The browser version
//! provides Audius (`crates/web`).  Everything is asynchronous: an answer
//! comes back through the callback, on the deck's own thread, a frame or
//! more later.

/// A track the catalogue lists.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogTrack {
    /// The catalogue's own id: what [`Catalog::fetch`] takes.
    pub id:     String,
    pub title:  String,
    pub artist: String,
    pub bpm:    Option<f32>,
    pub key:    Option<String>,
    pub genre:  Option<String>,
}

/// What a catalogue list holds: places to go into (id, label), or tracks.
#[derive(Clone, Debug, PartialEq)]
pub enum CatalogList {
    Folders(Vec<(String, String)>),
    Tracks(Vec<CatalogTrack>),
}

/// An answer, through its callback.
pub type Done<T> = Box<dyn FnOnce(Result<T, String>)>;

/// A music catalogue online.
pub trait Catalog {
    /// Its name on the SOURCE screen ("AUDIUS").
    fn name(&self) -> &str;
    /// The list at `id`; "" is the top (its categories).
    fn list(&self, id: &str, done: Done<CatalogList>);
    /// Tracks matching `query`.
    fn search(&self, query: &str, done: Done<Vec<CatalogTrack>>);
    /// A track's audio file, whole (its format by `extension`).
    fn fetch(&self, id: &str, done: Done<Vec<u8>>);
    /// The audio's file extension, so the decoder knows the format.
    fn extension(&self) -> &str { "mp3" }
}
