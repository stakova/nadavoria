use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub album: String,
    pub album_id: Option<String>,
    pub duration_s: u32,
    pub plays: String,
    pub thumb: String,
    pub explicit: bool,
    /// Its place in the playlist that this is an answer of: what takes it out again.
    #[serde(skip)]
    pub entry: String,
    /// Whether the account likes it, where YouTube says so.
    #[serde(skip)]
    pub liked: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CardKind {
    Album,
    Artist,
    Playlist,
    Podcast,
}

/// Something that opens a page. A playlist's id has no `VL` prefix.
#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    pub kind: CardKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Item {
    Track(Track),
    Card(Card),
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
    /// YouTube shows it as covers side by side, not as a list.
    pub covers: bool,
    /// Whose it is, and their picture, where YouTube says so.
    pub who: String,
    pub face: String,
    /// The page that shows all of it, and what it wants to be asked with.
    pub more: Option<(String, String)>,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Page {
    pub title: String,
    pub subtitle: String,
    pub thumb: String,
    pub tracks: Vec<Track>,
    pub shelves: Vec<Shelf>,
    /// Asks for the tracks after these.
    pub more: Option<String>,
    /// A playlist that the account may change.
    pub own: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
    Podcasts,
    Episodes,
}

impl Filter {
    pub const ALL: [Filter; 7] = [
        Filter::Songs,
        Filter::Videos,
        Filter::Albums,
        Filter::Artists,
        Filter::Playlists,
        Filter::Podcasts,
        Filter::Episodes,
    ];

    pub fn params(self) -> &'static str {
        match self {
            Filter::Songs => "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D",
            Filter::Videos => "EgWKAQIQAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Albums => "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Artists => "EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D",
            Filter::Playlists => "EgeKAQQoAEABagoQCRAKEAUQAxAE",
            Filter::Podcasts => "EgWKAQJQAWoKEAkQBRAKEAMQBA%3D%3D",
            Filter::Episodes => "EgWKAQJIAWoKEAkQBRAKEAMQBA%3D%3D",
        }
    }
}
