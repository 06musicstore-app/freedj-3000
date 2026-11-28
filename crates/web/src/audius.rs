//! Audius (https://audius.co) as the browser version's online catalogue: a
//! SOURCE row on the deck, browsed like a stick (`opendeck_app::catalog`).
//!
//! Its API is free and open to the browser (CORS allows any origin, the
//! audio too), so a static page can list, search and load from it. Only
//! tracks that stream freely are listed (not gated ones). Playing them in a
//! third-party app is under Audius's API Terms and Open Music License.

use opendeck_app::catalog::{Catalog, CatalogList, CatalogTrack, Done};
use serde::Deserialize;

const API: &str = "https://api.audius.co/v1";
/// Audius asks every request to name its app.
const APP: &str = "OpenDeck";
/// Tracks per list.
const LIMIT: u32 = 50;

/// The genres at the top, after TRENDING (all of them): Audius's own names,
/// the ones a DJ deck is most likely to be asked for.
const GENRES: &[&str] = &[
    "Electronic", "House", "Deep House", "Tech House", "Progressive House", "Techno", "Trance",
    "Drum & Bass", "Jungle", "Dubstep", "Trap", "Future Bass", "Hardstyle", "Moombahton",
    "Disco", "Downtempo", "Ambient", "Lo-Fi", "Hip-Hop/Rap",
];

pub struct Audius;

#[derive(Deserialize)]
struct Page { data: Vec<Track> }

#[derive(Deserialize)]
struct Track {
    id: String,
    title: String,
    user: User,
    bpm: Option<f32>,
    musical_key: Option<String>,
    genre: Option<String>,
    #[serde(default)]
    is_streamable: bool,
    #[serde(default)]
    is_stream_gated: bool,
}

#[derive(Deserialize)]
struct User { name: String }

fn enc(s: &str) -> String { js_sys::encode_uri_component(s).into() }

/// The tracks of an Audius list that stream freely.
async fn tracks(url: String) -> Result<Vec<CatalogTrack>, String> {
    let bytes = crate::fetch(&url).await?;
    let page: Page = serde_json::from_slice(&bytes).map_err(|e| format!("unexpected answer: {e}"))?;
    Ok(page.data.into_iter().filter(|t| t.is_streamable && !t.is_stream_gated).map(|t| CatalogTrack {
        id: t.id, title: t.title, artist: t.user.name, bpm: t.bpm.filter(|b| *b > 0.0),
        key: t.musical_key.filter(|k| !k.is_empty()), genre: t.genre,
    }).collect())
}

impl Catalog for Audius {
    fn name(&self) -> &str { "AUDIUS" }

    fn list(&self, id: &str, done: Done<CatalogList>) {
        if id.is_empty() {
            let mut rows = vec![("trending".to_string(), "TRENDING".to_string())];
            rows.extend(GENRES.iter().map(|g| (format!("genre:{g}"), g.to_uppercase())));
            done(Ok(CatalogList::Folders(rows)));
            return;
        }
        let url = match id.strip_prefix("genre:") {
            Some(g) => format!("{API}/tracks/trending?app_name={APP}&time=week&limit={LIMIT}&genre={}", enc(g)),
            None => format!("{API}/tracks/trending?app_name={APP}&time=week&limit={LIMIT}"),
        };
        wasm_bindgen_futures::spawn_local(async move { done(tracks(url).await.map(CatalogList::Tracks)) });
    }

    fn search(&self, query: &str, done: Done<Vec<CatalogTrack>>) {
        let url = format!("{API}/tracks/search?app_name={APP}&limit={LIMIT}&query={}", enc(query));
        wasm_bindgen_futures::spawn_local(async move { done(tracks(url).await) });
    }

    fn fetch(&self, id: &str, done: Done<Vec<u8>>) {
        let url = format!("{API}/tracks/{}/stream?app_name={APP}", enc(id));
        wasm_bindgen_futures::spawn_local(async move { done(crate::fetch(&url).await) });
    }
}
