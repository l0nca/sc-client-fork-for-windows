//! Development-only catalog backed by embedded synthetic fixtures.

pub mod session;

use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    hash::Hash,
};

use sc_core::{
    Album, Catalog, CatalogError, Page, PageRequest, Playlist, PlaylistId, SearchHit, Track,
    TrackId, User, UserId,
};
use serde::Deserialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FixtureError {
    #[error("invalid fixture JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("duplicate {0} ID in fixture")]
    DuplicateId(&'static str),
    #[error("zero track duration in fixture")]
    InvalidDuration,
    #[error("missing {0} reference in fixture")]
    MissingReference(&'static str),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFixture {
    tracks: Vec<Track>,
    users: Vec<User>,
    playlists: Vec<Playlist>,
    #[serde(default)]
    albums: Vec<Album>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Home,
    Feed,
    Library,
    Search,
    Profile,
    Messages,
    Notifications,
    Settings,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuEntry {
    pub section: Section,
    pub label: String,
}

pub struct StubCatalog {
    catalog: CatalogFixture,
    menu: Vec<MenuEntry>,
    error: Option<CatalogError>,
    scripted_errors: RefCell<VecDeque<CatalogError>>,
    attempts: Cell<u64>,
}

impl StubCatalog {
    pub fn from_fixtures() -> Result<Self, FixtureError> {
        let catalog: CatalogFixture =
            serde_json::from_str(include_str!("../../../fixtures/catalog.json"))?;
        catalog.validate()?;
        Ok(Self {
            catalog,
            menu: serde_json::from_str(include_str!("../../../fixtures/menu.json"))?,
            error: None,
            scripted_errors: RefCell::default(),
            attempts: Cell::new(0),
        })
    }

    /// Simulates a persistent catalog failure without doing any I/O.
    pub fn with_error(mut self, error: CatalogError) -> Self {
        self.error = Some(error);
        self
    }

    pub fn with_scripted_errors(mut self, errors: impl IntoIterator<Item = CatalogError>) -> Self {
        *self.scripted_errors.get_mut() = errors.into_iter().collect();
        self
    }

    pub fn attempts(&self) -> u64 {
        self.attempts.get()
    }

    pub fn menu(&self) -> &[MenuEntry] {
        &self.menu
    }

    fn attempt(&self) -> Result<(), CatalogError> {
        self.attempts.set(self.attempts.get().saturating_add(1));
        self.scripted_errors
            .borrow_mut()
            .pop_front()
            .or(self.error)
            .map_or(Ok(()), Err)
    }

    fn request<T>(
        &self,
        read: impl FnOnce() -> Result<T, CatalogError>,
    ) -> Result<T, CatalogError> {
        match self.attempt() {
            Err(CatalogError::Network) => self.attempt()?,
            result => result?,
        }
        read()
    }
}

fn page<T>(items: impl Iterator<Item = T>, request: PageRequest) -> Page<T> {
    let mut remaining = items.skip(request.offset());
    let items: Vec<_> = remaining.by_ref().take(request.size()).collect();
    let next_offset = remaining
        .next()
        .and_then(|_| request.offset().checked_add(items.len()));
    Page { items, next_offset }
}

impl Catalog for StubCatalog {
    fn tracks(&self, request: PageRequest) -> Result<Page<Track>, CatalogError> {
        self.request(|| Ok(page(self.catalog.tracks.iter().cloned(), request)))
    }

    fn users(&self, request: PageRequest) -> Result<Page<User>, CatalogError> {
        self.request(|| Ok(page(self.catalog.users.iter().cloned(), request)))
    }

    fn playlists(&self, request: PageRequest) -> Result<Page<Playlist>, CatalogError> {
        self.request(|| Ok(page(self.catalog.playlists.iter().cloned(), request)))
    }

    fn albums(&self, request: PageRequest) -> Result<Page<Album>, CatalogError> {
        self.request(|| Ok(page(self.catalog.albums.iter().cloned(), request)))
    }

    fn track(&self, id: &TrackId) -> Result<Track, CatalogError> {
        self.request(|| {
            self.catalog
                .tracks
                .iter()
                .find(|row| &row.id == id)
                .cloned()
                .ok_or(CatalogError::NotFound)
        })
    }

    fn user(&self, id: &UserId) -> Result<User, CatalogError> {
        self.request(|| {
            self.catalog
                .users
                .iter()
                .find(|row| &row.id == id)
                .cloned()
                .ok_or(CatalogError::NotFound)
        })
    }

    fn playlist(&self, id: &PlaylistId) -> Result<Playlist, CatalogError> {
        self.request(|| {
            self.catalog
                .playlists
                .iter()
                .find(|row| &row.id == id)
                .cloned()
                .ok_or(CatalogError::NotFound)
        })
    }

    fn search(&self, query: &str, request: PageRequest) -> Result<Page<SearchHit>, CatalogError> {
        self.request(|| {
            let query = query.trim().to_lowercase();
            let matches = |text: &str| !query.is_empty() && text.to_lowercase().contains(&query);
            let tracks = self
                .catalog
                .tracks
                .iter()
                .filter(|row| matches(&row.title))
                .cloned()
                .map(SearchHit::Track);
            let users = self
                .catalog
                .users
                .iter()
                .filter(|row| matches(&row.display_name))
                .cloned()
                .map(SearchHit::User);
            let playlists = self
                .catalog
                .playlists
                .iter()
                .filter(|row| matches(&row.title))
                .cloned()
                .map(SearchHit::Playlist);
            let albums = self
                .catalog
                .albums
                .iter()
                .filter(|row| matches(&row.title))
                .cloned()
                .map(SearchHit::Album);
            Ok(page(
                tracks.chain(users).chain(playlists).chain(albums),
                request,
            ))
        })
    }
}

fn unique_ids<'a, T: Eq + Hash>(
    ids: impl Iterator<Item = &'a T>,
    kind: &'static str,
) -> Result<HashSet<&'a T>, FixtureError> {
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(FixtureError::DuplicateId(kind));
        }
    }
    Ok(seen)
}

impl CatalogFixture {
    fn validate(&self) -> Result<(), FixtureError> {
        let users = unique_ids(self.users.iter().map(|row| &row.id), "user")?;
        let tracks = unique_ids(self.tracks.iter().map(|row| &row.id), "track")?;
        unique_ids(self.playlists.iter().map(|row| &row.id), "playlist")?;
        unique_ids(self.albums.iter().map(|row| &row.id.0), "album")?;
        for album in &self.albums {
            if !users.contains(&album.creator_id) {
                return Err(FixtureError::MissingReference("album creator"));
            }
            if album.track_ids.iter().any(|id| !tracks.contains(id)) {
                return Err(FixtureError::MissingReference("album track"));
            }
        }
        for track in &self.tracks {
            if track.duration_ms == 0 {
                return Err(FixtureError::InvalidDuration);
            }
            if !users.contains(&track.creator_id) {
                return Err(FixtureError::MissingReference("creator"));
            }
        }
        for playlist in &self.playlists {
            if !users.contains(&playlist.owner_id) {
                return Err(FixtureError::MissingReference("playlist owner"));
            }
            if playlist.track_ids.iter().any(|id| !tracks.contains(id)) {
                return Err(FixtureError::MissingReference("playlist track"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> CatalogFixture {
        serde_json::from_str(include_str!("../../../fixtures/catalog.json")).unwrap()
    }

    #[test]
    fn validation_rejects_duplicate_ids_zero_duration_and_dangling_references() {
        let mut duplicate = fixture();
        duplicate.tracks[1].id = duplicate.tracks[0].id.clone();
        assert!(matches!(
            duplicate.validate(),
            Err(FixtureError::DuplicateId("track"))
        ));

        let mut zero = fixture();
        zero.tracks[0].duration_ms = 0;
        assert!(matches!(
            zero.validate(),
            Err(FixtureError::InvalidDuration)
        ));

        let mut dangling = fixture();
        dangling.playlists[0]
            .track_ids
            .insert(0, TrackId("fixture-missing".into()));
        assert!(matches!(
            dangling.validate(),
            Err(FixtureError::MissingReference("playlist track"))
        ));
    }
}
