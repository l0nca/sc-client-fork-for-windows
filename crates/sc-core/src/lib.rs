//! Shared metadata and ports. Network access is opt-in for the Windows client.

#[cfg(feature = "official")]
pub mod official;
pub mod session;
pub mod source;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UserId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlaylistId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Track {
    pub id: TrackId,
    pub title: String,
    pub creator_id: UserId,
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct User {
    pub id: UserId,
    pub display_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Playlist {
    pub id: PlaylistId,
    pub title: String,
    pub owner_id: UserId,
    pub track_ids: Vec<TrackId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "item", rename_all = "snake_case")]
pub enum SearchHit {
    Track(Track),
    User(User),
    Playlist(Playlist),
    Album(Album),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AlbumId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Album {
    pub id: AlbumId,
    pub title: String,
    pub creator_id: UserId,
    pub track_ids: Vec<TrackId>,
}

pub const MAX_PAGE_SIZE: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    offset: usize,
    size: usize,
}

impl PageRequest {
    pub fn new(offset: usize, size: usize) -> Result<Self, CatalogError> {
        if !(1..=MAX_PAGE_SIZE).contains(&size) {
            return Err(CatalogError::InvalidPageSize);
        }
        Ok(Self { offset, size })
    }

    pub const fn offset(self) -> usize {
        self.offset
    }

    pub const fn size(self) -> usize {
        self.size
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_offset: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum CatalogError {
    #[error("unsupported page size")]
    InvalidPageSize,
    #[error("sign-in is required")]
    Auth,
    #[error("catalog rate limit reached")]
    RateLimit,
    #[error("catalog is unavailable")]
    Unavailable,

    #[error("catalog item not found")]
    NotFound,
    #[error("catalog network error")]
    Network,
}

impl CatalogError {
    // Preserve the Phase 0 names for callers.
    #[allow(non_upper_case_globals)]
    pub const SignInRequired: Self = Self::Auth;
    #[allow(non_upper_case_globals)]
    pub const RateLimited: Self = Self::RateLimit;
}

/// Read-only metadata contract. The in-process adapter is local and synchronous.
pub trait Catalog {
    fn tracks(&self, page: PageRequest) -> Result<Page<Track>, CatalogError>;
    fn users(&self, page: PageRequest) -> Result<Page<User>, CatalogError>;
    fn playlists(&self, page: PageRequest) -> Result<Page<Playlist>, CatalogError>;

    fn albums(&self, page: PageRequest) -> Result<Page<Album>, CatalogError>;
    fn track(&self, id: &TrackId) -> Result<Track, CatalogError>;
    fn user(&self, id: &UserId) -> Result<User, CatalogError>;
    fn playlist(&self, id: &PlaylistId) -> Result<Playlist, CatalogError>;
    fn search(&self, query: &str, page: PageRequest) -> Result<Page<SearchHit>, CatalogError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("official authorization is unavailable")]
pub struct AuthorizationUnavailable;

/// Reserved for a user-initiated flow through an officially authorized adapter.
pub trait OfficialAuthorization {
    fn begin_sign_in(&self) -> Result<(), AuthorizationUnavailable>;
}
