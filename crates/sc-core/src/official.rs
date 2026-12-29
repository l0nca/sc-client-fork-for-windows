//! Authorized adapter for the official SoundCloud web API (api-v2).
//!
//! Credentials come from the environment (`.env` locally, CI secrets elsewhere)
//! and are sent as `Authorization: OAuth <token>`; the web `client_id` is a
//! query parameter. Playback URLs are resolved through `media.transcodings`,
//! because `/tracks/{id}/streams` no longer answers (see docs/api-map.md).

use crate::{
    session::{OfficialToken, SessionProvider, SessionStatus},
    Album, AlbumId, Catalog, CatalogError, Page, PageRequest, Playlist, PlaylistId, SearchHit,
    Track, TrackId, User, UserId,
};
use serde::Deserialize;
use std::env;

const API: &str = "https://api-v2.soundcloud.com";
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36";

/// Credentials required by the official adapter.
///
/// `token` is the **web session access token**: the `access_token` field of
/// `localStorage['OAuth.2.']` on soundcloud.com, sent as
/// `Authorization: OAuth <token>`. It is not an OAuth2 bearer token and not a
/// cookie. `refresh_token` is the paired `refresh_token` from the same object;
/// it only works against a registered application's client id/secret.
#[derive(Debug, Clone)]
pub struct OfficialConfig {
    pub client_id: String,
    pub token: OfficialToken,
    pub refresh_token: Option<String>,
    /// Resolved once from `/me`; the session port needs an id without a request.
    user_id: UserId,
}

impl OfficialConfig {
    /// Read `SC_CLIENT_ID` and `SC_OAUTH_TOKEN` from the environment.
    /// Performs one `/me` request to bind the session to a concrete user.
    pub fn from_env() -> Result<Self, CatalogError> {
        // .env files may carry CRLF endings; a stray \r breaks the header.
        let client_id = env::var("SC_CLIENT_ID")
            .map_err(|_| CatalogError::Auth)?
            .trim()
            .to_string();
        let token = env::var("SC_OAUTH_TOKEN")
            .map_err(|_| CatalogError::Auth)?
            .trim()
            .to_string();
        if client_id.is_empty() || token.is_empty() {
            return Err(CatalogError::Auth);
        }
        let refresh_token = env::var("SC_OAUTH_REFRESH_TOKEN")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        let config = Self {
            client_id,
            token: OfficialToken::from_official_provider(token),
            refresh_token,
            user_id: UserId(String::new()),
        };
        let user_id = config.fetch_user_id()?;
        Ok(Self { user_id, ..config })
    }

    /// One `/me` round trip that binds the session to a concrete user.
    fn fetch_user_id(&self) -> Result<UserId, CatalogError> {
        let me = self.get("/me", &[])?;
        let id = me
            .get("id")
            .and_then(|id| id.as_str())
            .ok_or(CatalogError::Auth)?;
        Ok(UserId(id.to_string()))
    }

    /// Exchange `SC_OAUTH_REFRESH_TOKEN` for a fresh access token.
    ///
    /// SoundCloud answers `400 invalid_grant` for the web client id, so this
    /// succeeds only with a registered application's credentials; on failure
    /// the caller keeps the current token and falls back to re-login.
    pub fn refresh(&mut self) -> Result<(), CatalogError> {
        let refresh = self
            .refresh_token
            .clone()
            .ok_or(CatalogError::Auth)?;
        let body = [
            ("grant_type", "refresh_token".to_string()),
            ("client_id", self.client_id.clone()),
            ("refresh_token", refresh),
        ];
        let response = self
            .client()?
            .post("https://api.soundcloud.com/oauth2/token")
            .header(USER_AGENT, USER_AGENT)
            .form(&body)
            .send()
            .map_err(|_| CatalogError::Network)?;
        let status = response.status();
        let value: serde_json::Value = response.json().map_err(|_| CatalogError::Network)?;
        match status.as_u16() {
            200 => {
                let token = value
                    .get("access_token")
                    .and_then(|token| token.as_str())
                    .ok_or(CatalogError::Auth)?;
                self.token = OfficialToken::from_official_provider(token.to_string());
                if let Some(next) = value.get("refresh_token").and_then(|token| token.as_str()) {
                    self.refresh_token = Some(next.to_string());
                }
                Ok(())
            }
            401 | 403 => Err(CatalogError::Auth),
            429 => Err(CatalogError::RateLimit),
            _ => Err(CatalogError::Unavailable),
        }
    }

    /// Refresh once, then re-bind the session; used when a call returns Auth.
    pub fn renew(&mut self) -> Result<(), CatalogError> {
        self.refresh()?;
        self.user_id = self.fetch_user_id()?;
        Ok(())
    }

    fn client(&self) -> Result<reqwest::blocking::Client, CatalogError> {
        reqwest::blocking::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|_| CatalogError::Network)
    }

    fn get(&self, path: &str, query: &[(&str, String)]) -> Result<serde_json::Value, CatalogError> {
        let mut url =
            reqwest::Url::parse(&format!("{API}{path}")).map_err(|_| CatalogError::Network)?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("client_id", &self.client_id);
            for (key, value) in query {
                pairs.append_pair(key, value);
            }
        }
        // One retry, per TZ §4.1; Auth/RateLimit/NotFound are returned as-is.
        let mut last = CatalogError::Network;
        for _ in 0..2 {
            let response = self
                .client()?
                .get(url.clone())
                .header("Authorization", format!("OAuth {}", self.token.expose()))
                .send();
            match response {
                Ok(response) => {
                    let status = response.status();
                    return match response.json() {
                        Ok(value) if status.is_success() => Ok(value),
                        Ok(_) => Err(match status.as_u16() {
                            401 | 403 => CatalogError::Auth,
                            404 => CatalogError::NotFound,
                            429 => CatalogError::RateLimit,
                            _ => CatalogError::Unavailable,
                        }),
                        Err(_) => Err(CatalogError::Network),
                    };
                }
                Err(_) => last = CatalogError::Network,
            }
        }
        Err(last)
    }
}

impl SessionProvider for OfficialConfig {
    fn status(&self) -> SessionStatus {
        SessionStatus::Authorized {
            user_id: self.user_id.clone(),
        }
    }
}

#[derive(Deserialize)]
struct Collection {
    #[serde(default)]
    collection: Vec<Item>,
    #[serde(default)]
    next_href: Option<String>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    permalink: Option<String>,
    #[serde(default)]
    user: Option<Box<Item>>,
    #[serde(default)]
    duration: Option<u64>,
    #[serde(default)]
    full_duration: Option<u64>,
    #[serde(default)]
    tracks: Option<Vec<Item>>,
}

impl Item {
    fn title(&self) -> String {
        self.title.clone().unwrap_or_default()
    }

    fn duration_ms(&self) -> u32 {
        if let Some(ms) = self.full_duration {
            return ms as u32;
        }
        (self.duration.unwrap_or(0) * 1000) as u32
    }

    fn owner(&self) -> UserId {
        match &self.user {
            Some(user) => UserId(user.id.clone()),
            None => UserId(self.id.clone()),
        }
    }
}

fn page<T>(items: Vec<T>, next_href: Option<String>, request: PageRequest) -> Page<T> {
    Page {
        items,
        next_offset: next_href
            .filter(|href| !href.is_empty())
            .map(|_| request.offset() + request.size()),
    }
}

/// Read-only official catalog. Synchronous by design: the `Catalog` port is
/// synchronous and the Tauri commands call it from the main thread.
pub struct OfficialCatalog {
    config: std::sync::Mutex<OfficialConfig>,
}

impl OfficialCatalog {
    pub fn new(config: OfficialConfig) -> Self {
        Self {
            config: std::sync::Mutex::new(config),
        }
    }

    /// Credentials backing this catalog; also the session port.
    pub fn config(&self) -> std::sync::MutexGuard<'_, OfficialConfig> {
        self.config.lock().expect("official config poisoned")
    }

    /// One refresh attempt after an Auth failure; keeps the old token on error.
    pub fn renew(&self) -> Result<(), CatalogError> {
        self.config.lock().expect("official config poisoned").renew()
    }

    /// Request with one automatic token renewal on Auth, per TZ §4.4.
    fn request(
        &self,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<serde_json::Value, CatalogError> {
        match self.config().get(path, query) {
            Err(CatalogError::Auth) => {
                self.renew()?;
                self.config().get(path, query)
            }
            other => other,
        }
    }

    pub fn from_env() -> Result<Self, CatalogError> {
        Ok(Self::new(OfficialConfig::from_env()?))
    }

    /// Resolve a playable URL for a track. Returns the progressive/HLS pointer
    /// from `media.transcodings`; the player follows it to the media host.
    pub fn stream_url(&self, id: &TrackId) -> Result<String, CatalogError> {
        let track = self.request(&format!("/tracks/{}", id.0), &[])?;
        let transcodings = track
            .get("media")
            .and_then(|media| media.get("transcodings"))
            .and_then(|list| list.as_array())
            .ok_or(CatalogError::NotFound)?;
        for transcoding in transcodings {
            if let Some(url) = transcoding.get("url").and_then(|url| url.as_str()) {
                return Ok(url.to_string());
            }
        }
        Err(CatalogError::NotFound)
    }
}

impl Catalog for OfficialCatalog {
    fn tracks(&self, request: PageRequest) -> Result<Page<Track>, CatalogError> {
        let body = self
            .config()
            .get("/me/likes/tracks", &[("limit", request.size().to_string())])?;
        let parsed: Collection = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        Ok(page(
            parsed
                .collection
                .iter()
                .map(|item| Track {
                    id: TrackId(item.id.clone()),
                    title: item.title(),
                    creator_id: item.owner(),
                    duration_ms: item.duration_ms(),
                })
                .collect(),
            parsed.next_href,
            request,
        ))
    }

    fn users(&self, request: PageRequest) -> Result<Page<User>, CatalogError> {
        let body = self.request(
            "/me/followings/users",
            &[("limit", request.size().to_string())],
        )?;
        let parsed: Collection = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        Ok(page(
            parsed
                .collection
                .iter()
                .map(|item| User {
                    id: UserId(item.id.clone()),
                    display_name: item
                        .username
                        .clone()
                        .or_else(|| item.title.clone())
                        .unwrap_or_default(),
                })
                .collect(),
            parsed.next_href,
            request,
        ))
    }

    fn playlists(&self, request: PageRequest) -> Result<Page<Playlist>, CatalogError> {
        let body = self
            .config()
            .get("/me/playlists", &[("limit", request.size().to_string())])?;
        let parsed: Collection = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        Ok(page(
            parsed
                .collection
                .iter()
                .map(|item| Playlist {
                    id: PlaylistId(item.id.clone()),
                    title: item.title(),
                    owner_id: item.owner(),
                    track_ids: item
                        .tracks
                        .iter()
                        .flatten()
                        .map(|track| TrackId(track.id.clone()))
                        .collect(),
                })
                .collect(),
            parsed.next_href,
            request,
        ))
    }

    fn albums(&self, request: PageRequest) -> Result<Page<Album>, CatalogError> {
        let body = self.request(
            "/me/followings/albums",
            &[("limit", request.size().to_string())],
        )?;
        let parsed: Collection = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        Ok(page(
            parsed
                .collection
                .iter()
                .map(|item| Album {
                    id: AlbumId(item.id.clone()),
                    title: item.title(),
                    creator_id: item.owner(),
                    track_ids: item
                        .tracks
                        .iter()
                        .flatten()
                        .map(|track| TrackId(track.id.clone()))
                        .collect(),
                })
                .collect(),
            parsed.next_href,
            request,
        ))
    }

    fn track(&self, id: &TrackId) -> Result<Track, CatalogError> {
        let body = self.request(&format!("/tracks/{}", id.0), &[])?;
        let item: Item = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        let title = item.title();
        let creator_id = item.owner();
        let duration_ms = item.duration_ms();
        Ok(Track {
            id: TrackId(item.id),
            title,
            creator_id,
            duration_ms,
        })
    }

    fn user(&self, id: &UserId) -> Result<User, CatalogError> {
        let body = self.request(&format!("/users/{}", id.0), &[])?;
        let item: Item = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        Ok(User {
            id: UserId(item.id),
            display_name: item
                .username
                .unwrap_or_else(|| item.permalink.unwrap_or_default()),
        })
    }

    fn playlist(&self, id: &PlaylistId) -> Result<Playlist, CatalogError> {
        let body = self.request(&format!("/playlists/{}", id.0), &[])?;
        let item: Item = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        let title = item.title();
        let owner_id = item.owner();
        let track_ids: Vec<TrackId> = item
            .tracks
            .iter()
            .flatten()
            .map(|track| TrackId(track.id.clone()))
            .collect();
        Ok(Playlist {
            id: PlaylistId(item.id),
            title,
            owner_id,
            track_ids,
        })
    }

    fn search(&self, query: &str, request: PageRequest) -> Result<Page<SearchHit>, CatalogError> {
        let body = self.request(
            "/search/tracks",
            &[
                ("q", query.to_string()),
                ("limit", request.size().to_string()),
            ],
        )?;
        let parsed: Collection = serde_json::from_value(body).map_err(|_| CatalogError::Network)?;
        Ok(page(
            parsed
                .collection
                .iter()
                .map(|item| {
                    SearchHit::Track(Track {
                        id: TrackId(item.id.clone()),
                        title: item.title(),
                        creator_id: item.owner(),
                        duration_ms: item.duration_ms(),
                    })
                })
                .collect(),
            parsed.next_href,
            request,
        ))
    }
}
