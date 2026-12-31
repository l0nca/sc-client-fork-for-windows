//! Public SoundCloud API. Only the small, typed view models below cross IPC.
mod quality;
mod web_session;
pub use quality::{AudioCodec, AudioFormat, ResolvedStream, StreamQuality};
use reqwest::{
    blocking::{Client, Response},
    header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE, LOCATION},
    redirect::Policy,
    Method, StatusCode, Url,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

const API: &str = "https://api.soundcloud.com";
const SESSION_API: &str = "https://api-v2.soundcloud.com";
const TOKEN: &str = "https://secure.soundcloud.com/oauth/token";
const NETWORK: &str = "SoundCloud — нет ответа от сервера. Проверьте подключение.";
const AUTH: &str =
    "SoundCloud — требуется повторный вход. Откройте настройки и подключите аккаунт заново.";
const REGISTRATION_REJECTED: &str =
    "SoundCloud отклонил ключи приложения. Проверьте Client ID и Client Secret в настройках.";
const ACCESS_DENIED: &str = "SoundCloud — доступ к этому действию ограничен.";
pub const IMPORTED_UNAUTHORIZED: &str = "oauth_session_expired";
pub const IMPORTED_FORBIDDEN: &str =
    "SoundCloud — этот OAuth-токен не даёт доступ к аккаунту (403).";
const INVALID: &str = "SoundCloud — не удалось прочитать данные сервера.";
const BLOCKED: &str = "SoundCloud — воспроизведение этого трека недоступно.";
const CHANGED: &str = "SoundCloud — состав плейлиста изменился. Обновите медиатеку.";
const PAGING: &str = "SoundCloud — не удалось получить коллекцию целиком.";
type Result<T> = std::result::Result<T, &'static str>;
type RememberGrant = fn(client_id: &str, refresh: &str) -> bool;

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
}

struct Registration {
    client_id: String,
    secret: String,
    remember: RememberGrant,
}

struct Credentials {
    registration: Option<Registration>,
    tokens: Mutex<Option<Tokens>>,
    remembered: AtomicBool,
    session_likes: Mutex<web_session::LikesPager>,
}

#[derive(Clone)]
pub struct Account {
    http: Client,
    credentials: Arc<Credentials>,
}

fn read(response: Response) -> Result<Value> {
    match response.status().as_u16() {
        204 => Ok(Value::Null),
        200..=299 => serde_json::from_reader(response.take(16 * 1024 * 1024)).map_err(|_| INVALID),
        401 => Err(AUTH),
        403 => Err(ACCESS_DENIED),
        429 => Err("SoundCloud — лимит запросов исчерпан. Попробуйте позже."),
        500..=599 => Err(NETWORK),
        _ => Err("SoundCloud — запрос отклонён."),
    }
}

fn exchange(http: &Client, id: &str, secret: &str, fields: &[(&str, &str)]) -> Result<Tokens> {
    let mut params = Url::parse(TOKEN).map_err(|_| INVALID)?;
    params
        .query_pairs_mut()
        .append_pair("client_id", id)
        .append_pair("client_secret", secret)
        .extend_pairs(fields.iter().copied());
    let response = http
        .post(TOKEN)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(params.query().ok_or(INVALID)?.to_string())
        .send()
        .map_err(|_| NETWORK)?;
    if matches!(response.status().as_u16(), 400 | 401 | 403) {
        return Err(exchange_rejection(response));
    }
    let tokens: Tokens = serde_json::from_value(read(response)?).map_err(|_| AUTH)?;
    if tokens.access_token.is_empty() || tokens.refresh_token.is_empty() {
        return Err(AUTH);
    }
    Ok(tokens)
}

fn exchange_rejection(body: impl Read) -> &'static str {
    #[derive(Deserialize)]
    struct OAuthError {
        error: String,
    }

    match serde_json::from_reader(body.take(16 * 1024)) {
        Ok(OAuthError { error }) if error == "invalid_client" => REGISTRATION_REJECTED,
        _ => AUTH,
    }
}

fn api_url(raw: &str) -> Result<Url> {
    service_url(raw, API)
}

fn service_url(raw: &str, origin: &str) -> Result<Url> {
    let url = Url::parse(raw).map_err(|_| INVALID)?;
    if url.origin().ascii_serialization() != origin
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(INVALID);
    }
    Ok(url)
}

fn cdn(raw: &str) -> bool {
    Url::parse(raw).is_ok_and(|url| {
        url.scheme() == "https"
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.host_str().is_some_and(|s| s.ends_with(".sndcdn.com"))
    })
}

fn stream_cdn(raw: &str) -> bool {
    cdn(raw)
        || Url::parse(raw).is_ok_and(|url| {
            url.scheme() == "https"
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && url
                    .host_str()
                    .is_some_and(|host| host.ends_with(".media-streaming.soundcloud.cloud"))
        })
}

fn delivered_stream(response: Response, format: AudioFormat) -> Result<Option<ResolvedStream>> {
    let url = match response.status() {
        StatusCode::NOT_FOUND | StatusCode::FORBIDDEN => None,
        status if status.is_redirection() => response
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned),
        status if status.is_success() => {
            let json_response = response
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| value.split(';').next() == Some("application/json"));
            if !json_response {
                return Ok(None);
            }
            read(response)?["url"].as_str().map(str::to_owned)
        }
        _ => {
            read(response)?;
            None
        }
    };
    Ok(url
        .filter(|url| stream_cdn(url))
        .map(|url| ResolvedStream { url, format }))
}

pub fn public_page(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(
            url.host_str(),
            Some("soundcloud.com" | "www.soundcloud.com")
        )
    {
        return None;
    }
    // Track permalinks must never forward sharing or authorization parameters.
    url.set_query(None);
    url.set_fragment(None);
    Some(url)
}

fn valid_urn(id: &str, kind: &str) -> bool {
    id.strip_prefix(&format!("soundcloud:{kind}:"))
        .is_some_and(|n| (1..=20).contains(&n.len()) && n.bytes().all(|c| c.is_ascii_digit()))
}

fn http_client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| NETWORK)
}

impl Account {
    pub fn from_access_token(access_token: String, remembered: bool) -> Result<Self> {
        if access_token.is_empty() || !access_token.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(IMPORTED_UNAUTHORIZED);
        }
        Ok(Self {
            http: http_client()?,
            credentials: Arc::new(Credentials {
                registration: None,
                tokens: Mutex::new(Some(Tokens {
                    access_token,
                    refresh_token: String::new(),
                })),
                remembered: AtomicBool::new(remembered),
                session_likes: Mutex::default(),
            }),
        })
    }

    pub fn uses_imported_token(&self) -> bool {
        self.credentials.registration.is_none()
    }

    pub fn set_remembered(&self, remembered: bool) {
        self.credentials
            .remembered
            .store(remembered, Ordering::Relaxed);
    }

    /// Called off the GUI thread after the browser confirms the registered redirect.
    pub fn authorize(
        id: String,
        secret: String,
        code: &str,
        verifier: &str,
        redirect: &str,
        remember: RememberGrant,
    ) -> Result<Self> {
        Self::open(
            id,
            secret,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect),
            ],
            remember,
        )
    }

    pub fn resume(
        id: String,
        secret: String,
        refresh: &str,
        remember: RememberGrant,
    ) -> Result<Option<Self>> {
        match Self::open(
            id,
            secret,
            &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
            remember,
        ) {
            Ok(account) => Ok(Some(account)),
            Err(AUTH) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn open(
        id: String,
        secret: String,
        fields: &[(&str, &str)],
        remember: RememberGrant,
    ) -> Result<Self> {
        let http = http_client()?;
        let tokens = exchange(&http, &id, &secret, fields)?;
        let remembered = remember(&id, &tokens.refresh_token);
        Ok(Self {
            http,
            credentials: Arc::new(Credentials {
                registration: Some(Registration {
                    client_id: id,
                    secret,
                    remember,
                }),
                tokens: Mutex::new(Some(tokens)),
                remembered: AtomicBool::new(remembered),
                session_likes: Mutex::default(),
            }),
        })
    }

    fn authenticated_request(
        &self,
        method: Method,
        url: &Url,
        body: Option<&Value>,
        access: &str,
    ) -> Result<Response> {
        let mut auth = HeaderValue::from_str(&format!("OAuth {access}")).map_err(|_| AUTH)?;
        auth.set_sensitive(true);
        let mut request = self
            .http
            .request(method, url.clone())
            .header(AUTHORIZATION, auth)
            .header("Accept", "application/json");
        if let Some(value) = body {
            request = request
                .header("Content-Type", "application/json")
                .body(value.to_string());
        }
        request.send().map_err(|_| NETWORK)
    }

    fn send(&self, method: Method, url: &Url, body: Option<&Value>) -> Result<Response> {
        let state = &self.credentials;
        let token = state
            .tokens
            .lock()
            .map_err(|_| AUTH)?
            .as_ref()
            .ok_or(AUTH)?
            .access_token
            .clone();
        let request = |access: &str| self.authenticated_request(method.clone(), url, body, access);
        let response = request(&token)?;
        if response.status() != StatusCode::UNAUTHORIZED {
            return Ok(response);
        }
        let Some(registration) = state.registration.as_ref() else {
            if url.path() == "/me" {
                return Err(IMPORTED_UNAUTHORIZED);
            }
            // The stream resolver can reject a single rendition while the
            // account's token remains valid.
            let profile = service_url(&format!("{SESSION_API}/me"), SESSION_API)?;
            let reply = self.authenticated_request(Method::GET, &profile, None, &token)?;
            return match reply.status() {
                StatusCode::UNAUTHORIZED => Err(IMPORTED_UNAUTHORIZED),
                StatusCode::FORBIDDEN => Err(IMPORTED_FORBIDDEN),
                status if status.is_success() => Err(ACCESS_DENIED),
                _ => {
                    read(reply)?;
                    Err(ACCESS_DENIED)
                }
            };
        };
        // Only one caller can rotate a single-use refresh token. Never hold the
        // guard during the original resource request or its one allowed retry.
        let renewed = {
            let mut lock = state.tokens.lock().map_err(|_| AUTH)?;
            let guard = lock.as_mut().ok_or(AUTH)?;
            if guard.access_token == token {
                *guard = exchange(
                    &self.http,
                    &registration.client_id,
                    &registration.secret,
                    &[
                        ("grant_type", "refresh_token"),
                        ("refresh_token", &guard.refresh_token),
                    ],
                )?;
                self.set_remembered((registration.remember)(
                    &registration.client_id,
                    &guard.refresh_token,
                ));
            }
            guard.access_token.clone()
        };
        request(&renewed)
    }

    fn get(&self, path: &str) -> Result<Value> {
        read(self.send(Method::GET, &api_url(&format!("{API}{path}"))?, None)?)
    }

    fn pages(&self, path: &str) -> Result<Vec<Value>> {
        collect_pages(api_url(&format!("{API}{path}"))?, |url| {
            read(self.send(Method::GET, url, None)?)
        })
    }

    fn full_playlist(&self, value: &Value) -> Result<List> {
        let mut list = playlist(value)?;
        if !list.complete {
            let path = format!(
                "/playlists/{}/tracks?linked_partitioning=true&access=playable,preview,blocked",
                list.id
            );
            list.tracks = songs(self.pages(&path)?)?;
            list.complete = value["track_count"].as_u64() == Some(list.tracks.len() as u64);
        }
        Ok(list)
    }

    pub fn library(&self) -> Result<Library> {
        if self.uses_imported_token() {
            return self.session_library();
        }
        let me = person(&self.get("/me")?)?;
        let likes = songs(self.pages("/me/likes/tracks?linked_partitioning=true&limit=200")?)?;
        let mut playlists =
            self.pages("/me/playlists?show_tracks=true&linked_partitioning=true&limit=50")?;
        playlists.extend(self.pages("/me/likes/playlists?linked_partitioning=true&limit=50")?);
        let mut unique = HashSet::new();
        let mut lists = Vec::new();
        for p in playlists {
            let id = urn(&p, "playlists")?;
            if !unique.insert(id.clone()) {
                continue;
            }
            lists.push(self.full_playlist(&p)?);
        }
        let following = self
            .pages("/me/followings?limit=200")?
            .iter()
            .map(person)
            .collect::<Result<_>>()?;
        let feed = self.get("/me/feed/tracks?limit=50")?;
        let feed = items(&feed)?
            .iter()
            .filter_map(|v| song(&v["origin"]).ok())
            .collect();
        let recent = self.get("/me/recently-played/tracks")?;
        let history = songs(items(&recent)?.to_vec())?;
        let uploads = songs(self.pages("/me/tracks?linked_partitioning=true&limit=100")?)?;
        Ok(Library {
            me,
            likes,
            lists,
            following,
            feed,
            history,
            uploads,
            remembered: self.credentials.remembered.load(Ordering::Relaxed),
            imported: self.uses_imported_token(),
            more_likes: false,
        })
    }

    pub fn search(&self, query: &str) -> Result<Search> {
        if query.trim().is_empty() || query.chars().count() > 120 {
            return Err(INVALID);
        }
        if self.uses_imported_token() {
            return self.session_search(query);
        }
        let fetch = |kind: &str| {
            let mut url = api_url(&format!("{API}/{kind}"))?;
            url.query_pairs_mut()
                .append_pair("q", query.trim())
                .append_pair("limit", "20");
            read(self.send(Method::GET, &url, None)?)
        };
        let tracks = songs(items(&fetch("tracks")?)?.to_vec())?;
        let users = items(&fetch("users")?)?
            .iter()
            .map(person)
            .collect::<Result<_>>()?;
        let lists = items(&fetch("playlists")?)?
            .iter()
            .map(playlist)
            .collect::<Result<_>>()?;
        Ok(Search {
            tracks,
            users,
            lists,
        })
    }

    pub fn collection(&self, id: &str) -> Result<List> {
        if self.uses_imported_token() {
            return self.session_collection(id);
        }
        if !valid_urn(id, "playlists") {
            return Err(INVALID);
        }
        self.full_playlist(&self.get(&format!("/playlists/{id}"))?)
    }

    pub fn more_likes(&self) -> Result<LikesPage> {
        if self.uses_imported_token() {
            return self.session_more_likes();
        }
        Ok(LikesPage {
            tracks: Vec::new(),
            more: false,
        })
    }

    pub fn like(&self, profile: &str, id: &str, liked: bool) -> Result<()> {
        if !valid_urn(id, "tracks") {
            return Err(INVALID);
        }
        if self.uses_imported_token() {
            return self.session_like(profile, id, liked);
        }
        let method = if liked { Method::POST } else { Method::DELETE };
        let response = self.send(method, &api_url(&format!("{API}/likes/tracks/{id}"))?, None)?;
        if response.status().is_success() {
            Ok(())
        } else {
            read(response).map(|_| ())
        }
    }

    pub fn reorder(
        &self,
        profile: &str,
        id: &str,
        before: &[String],
        after: &[String],
    ) -> Result<()> {
        if self.uses_imported_token() {
            return Err("SoundCloud — изменение порядка требует подключения через API приложения.");
        }
        if !valid_urn(id, "playlists") || !permutation(before, after) {
            return Err(CHANGED);
        }
        let path = format!("/playlists/{id}");
        let original = self.full_playlist(&self.get(&path)?)?;
        if !original.complete
            || original.user.id != profile
            || !original.tracks.iter().map(|t| &t.id).eq(before)
        {
            return Err(CHANGED);
        }
        let tracks = after.iter().map(|id| json!({"urn":id})).collect::<Vec<_>>();
        let response = self.send(
            Method::PUT,
            &api_url(&format!("{API}{path}"))?,
            Some(&json!({"playlist":{"tracks":tracks}})),
        )?;
        if response.status().is_success() {
            Ok(())
        } else {
            read(response).map(|_| ())
        }
    }

    pub fn stream(&self, id: &str, quality: StreamQuality) -> Result<ResolvedStream> {
        if !valid_urn(id, "tracks") {
            return Err(INVALID);
        }
        if self.uses_imported_token() {
            return self.session_stream(id, quality);
        }
        let track = self.get(&format!("/tracks/{id}"))?;
        if track["access"] != "playable" || track["streamable"] == false {
            return Err(BLOCKED);
        }
        let mut url = api_url(&format!("{API}/tracks/{id}/streams"))?;
        if let Some(secret) = track["secret_uri"]
            .as_str()
            .and_then(|raw| api_url(raw).ok())
            .and_then(|uri| {
                uri.query_pairs()
                    .find(|(key, _)| key == "secret_token")
                    .map(|(_, value)| value.into_owned())
            })
        {
            url.query_pairs_mut().append_pair("secret_token", &secret);
        }
        let streams = read(self.send(Method::GET, &url, None)?)?;
        let mut candidates = [
            ("hls_aac_256_url", AudioFormat::aac(256, true)),
            ("hls_aac_160_url", AudioFormat::aac(160, false)),
            ("hls_aac_96_url", AudioFormat::aac(96, false)),
            (
                "hls_mp3_128_url",
                AudioFormat {
                    codec: Some(AudioCodec::Mp3),
                    bitrate_kbps: Some(128),
                    high_quality: false,
                },
            ),
        ];
        candidates.sort_by_key(|(_, format)| format.priority(quality));
        for (key, format) in candidates {
            let Some(raw) = streams[key].as_str() else {
                continue;
            };
            if stream_cdn(raw) {
                return Ok(ResolvedStream {
                    url: raw.to_owned(),
                    format,
                });
            }
            let Ok(url) = api_url(raw) else { continue };
            if !url.path().starts_with("/tracks/") {
                continue;
            }
            if let Some(stream) = delivered_stream(self.send(Method::GET, &url, None)?, format)? {
                return Ok(stream);
            }
        }
        Err(BLOCKED)
    }

    pub fn disconnect(&self) -> Result<()> {
        if !self.uses_imported_token() {
            let url = api_url(&format!("{API}/disconnect"))?;
            let response = self.send(Method::POST, &url, None)?;
            if !response.status().is_success() {
                return read(response).map(|_| ());
            }
        }
        self.credentials.tokens.lock().map_err(|_| AUTH)?.take();
        Ok(())
    }
}

fn permutation(before: &[String], after: &[String]) -> bool {
    let ids: HashSet<_> = before.iter().collect();
    !ids.is_empty()
        && ids.len() == before.len()
        && before.len() == after.len()
        && after.iter().collect::<HashSet<_>>() == ids
}

fn items(page: &Value) -> Result<&[Value]> {
    page.as_array()
        .or_else(|| page["collection"].as_array())
        .map(Vec::as_slice)
        .ok_or(INVALID)
}

fn collect_pages(first: Url, mut fetch: impl FnMut(&Url) -> Result<Value>) -> Result<Vec<Value>> {
    let mut next = first.clone();
    let origin = first.origin().ascii_serialization();
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for _ in 0..100 {
        if next.path() != first.path() || !seen.insert(next.clone()) {
            return Err(PAGING);
        }
        let page = fetch(&next)?;
        let chunk = items(&page)?;
        if !chunk.is_empty() && all.ends_with(chunk) {
            return Err(PAGING);
        }
        all.extend_from_slice(chunk);
        if page["next_href"].is_null() {
            return Ok(all);
        }
        if chunk.is_empty() {
            return Err(PAGING);
        }
        next = service_url(page["next_href"].as_str().ok_or(PAGING)?, &origin)?;
    }
    Err(PAGING)
}

#[derive(Serialize)]
pub struct Library {
    pub me: Person,
    likes: Vec<Song>,
    lists: Vec<List>,
    following: Vec<Person>,
    feed: Vec<Song>,
    history: Vec<Song>,
    uploads: Vec<Song>,
    pub remembered: bool,
    imported: bool,
    more_likes: bool,
}

#[derive(Serialize)]
pub struct LikesPage {
    tracks: Vec<Song>,
    more: bool,
}
#[derive(Serialize)]
pub struct Search {
    tracks: Vec<Song>,
    users: Vec<Person>,
    lists: Vec<List>,
}
#[derive(Clone, Serialize)]
pub struct Person {
    pub id: String,
    display_name: String,
}
#[derive(Clone, Serialize)]
struct Song {
    id: String,
    title: String,
    user: Person,
    duration_ms: u64,
    artwork: Option<String>,
    permalink: Option<String>,
}
#[derive(Serialize)]
pub struct List {
    id: String,
    title: String,
    user: Person,
    tracks: Vec<Song>,
    album: bool,
    complete: bool,
    lazy: bool,
}

fn urn(value: &Value, kind: &str) -> Result<String> {
    if let Some(id) = value["urn"].as_str().filter(|s| valid_urn(s, kind)) {
        return Ok(id.to_owned());
    }
    value["id"]
        .as_u64()
        .filter(|id| *id != 0)
        .map(|id| format!("soundcloud:{kind}:{id}"))
        .ok_or(INVALID)
}
fn label(value: &Value) -> Result<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or(INVALID)
}
fn person(value: &Value) -> Result<Person> {
    Ok(Person {
        id: urn(value, "users")?,
        display_name: label(&value["username"])?,
    })
}
fn song(value: &Value) -> Result<Song> {
    let permalink = if value["sharing"] == "private" {
        &value["user"]["permalink_url"]
    } else {
        &value["permalink_url"]
    };
    Ok(Song {
        id: urn(value, "tracks")?,
        title: label(&value["title"])?,
        user: person(&value["user"])?,
        duration_ms: value["duration"].as_u64().ok_or(INVALID)?,
        artwork: value["artwork_url"]
            .as_str()
            .filter(|url| cdn(url))
            .map(str::to_owned),
        permalink: permalink.as_str().and_then(public_page).map(Into::into),
    })
}
fn songs(values: Vec<Value>) -> Result<Vec<Song>> {
    values.iter().map(song).collect()
}
fn playlist(value: &Value) -> Result<List> {
    let tracks: Vec<_> = value["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| song(v).ok())
        .collect();
    Ok(List {
        id: urn(value, "playlists")?,
        title: label(&value["title"])?,
        user: person(&value["user"])?,
        album: value["playlist_type"] == "album"
            || value["type"] == "album"
            || value["set_type"] == "album"
            || value["is_album"] == true,
        complete: value["track_count"].as_u64() == Some(tracks.len() as u64),
        lazy: false,
        tracks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_exchange_distinguishes_rejected_keys_from_an_expired_grant() {
        assert_eq!(
            exchange_rejection(br#"{"error":"invalid_client"}"#.as_slice()),
            REGISTRATION_REJECTED
        );
        assert_eq!(
            exchange_rejection(br#"{"error":"invalid_grant"}"#.as_slice()),
            AUTH
        );
        assert_eq!(exchange_rejection(b"<html>".as_slice()), AUTH);
    }

    #[test]
    fn consumes_the_next_cursor_then_stops() {
        let first = api_url("https://api.soundcloud.com/me/likes/tracks?limit=1").unwrap();
        let next = "https://api.soundcloud.com/me/likes/tracks?cursor=synthetic";
        let mut requests = Vec::new();
        let entries = collect_pages(first, |url| {
            requests.push(url.to_string());
            if url.as_str() == next {
                Ok(json!({ "collection": [2], "next_href": null }))
            } else {
                Ok(json!({ "collection": [1], "next_href": next }))
            }
        });
        assert_eq!(entries.unwrap(), vec![json!(1), json!(2)]);
        assert_eq!(
            requests,
            ["https://api.soundcloud.com/me/likes/tracks?limit=1", next]
        );
    }

    #[test]
    fn pagination_cannot_forward_the_account_to_another_origin_or_repeat_a_page() {
        let first = api_url("https://api.soundcloud.com/me/likes/tracks?limit=1").unwrap();
        for next in [
            "https://api.soundcloud.com.test.invalid/me/likes/tracks?cursor=a",
            "https://api.soundcloud.com/me/playlists?cursor=a",
            "https://api.soundcloud.com/me/likes/tracks?limit=1",
        ] {
            let mut requests = 0;
            let result = collect_pages(first.clone(), |_| {
                requests += 1;
                Ok(json!({ "collection": [1], "next_href": next }))
            });
            assert!(result.is_err());
            assert_eq!(requests, 1);
        }
        let result = collect_pages(first, |url| {
            let n = usize::from(url.query() == Some("cursor=synthetic"));
            Ok(json!({
                "collection": [1],
                "next_href": format!("https://api.soundcloud.com/me/likes/tracks?cursor={}", if n == 0 { "synthetic" } else { "next" }),
            }))
        });
        assert_eq!(result, Err(PAGING));
    }

    #[test]
    fn private_metadata_links_to_the_uploader_and_projects_only_public_artwork() {
        let track = json!({
            "urn": "soundcloud:tracks:1", "title": "Synthetic", "duration": 120,
            "sharing": "private",
            "permalink_url": "https://soundcloud.com/fixture/private-title",
            "artwork_url": "https://images.sndcdn.com.invalid/art.png",
            "user": {
                "urn": "soundcloud:users:2", "username": "Fixture",
                "permalink_url": "https://soundcloud.com/fixture?sharing=local#frag"
            }
        });
        let projected = song(&track).unwrap();
        assert_eq!(
            projected.permalink.as_deref(),
            Some("https://soundcloud.com/fixture")
        );
        assert!(projected.artwork.is_none());
        assert!(public_page("https://wrong@soundcloud.com/fixture").is_none());
        assert!(public_page("https://soundcloud.com.invalid/fixture").is_none());
    }
}
