//! Account catalogs associated with OAuth tokens issued for SoundCloud's own session API.

use super::*;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct LikesPager {
    next: Option<Url>,
    seen: HashSet<Url>,
}

fn session_url(path: &str) -> Result<Url> {
    service_url(&format!("{SESSION_API}{path}"), SESSION_API)
}

fn number<'a>(id: &'a str, kind: &str) -> Result<&'a str> {
    if !valid_urn(id, kind) {
        return Err(INVALID);
    }
    id.rsplit(':').next().ok_or(INVALID)
}

fn next_likes_page(current: &Url, page: &Value) -> Result<Option<Url>> {
    let Some(next) = page["next_href"].as_str().filter(|url| !url.is_empty()) else {
        return Ok(None);
    };
    let next = service_url(next, SESSION_API)?;
    if current.path() != next.path() || current == &next {
        return Err(PAGING);
    }
    Ok(Some(next))
}

fn listed_song(value: &Value) -> Result<Song> {
    if let Some(track) = value.get("track") {
        song(track)
    } else {
        song(value)
    }
}

fn full_stream_allowed(value: &Value) -> bool {
    !matches!(value["access"].as_str(), Some("preview" | "blocked"))
        && !matches!(value["policy"].as_str(), Some("SNIP" | "BLOCK"))
        && value["streamable"] != false
}

fn full_hls(value: &Value, quality: StreamQuality) -> Vec<(&Value, AudioFormat)> {
    let mut variants: Vec<_> = value["media"]["transcodings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|format| format["format"]["protocol"] == "hls" && format["snipped"] == false)
        .map(|variant| {
            let mime = variant["format"]["mime_type"].as_str().unwrap_or("");
            let preset = variant["preset"].as_str().unwrap_or("");
            let tier = variant["quality"].as_str().unwrap_or("");
            (variant, AudioFormat::from_transcoding(mime, preset, tier))
        })
        .collect();
    variants.sort_by_key(|(_, format)| format.priority(quality));
    variants
}

impl Account {
    fn session_get(&self, path: &str) -> Result<Value> {
        read(self.send(Method::GET, &session_url(path)?, None)?)
    }

    fn session_pages(&self, path: &str) -> Result<Vec<Value>> {
        collect_pages(session_url(path)?, |url| {
            read(self.send(Method::GET, url, None)?)
        })
    }

    pub(super) fn session_library(&self) -> Result<Library> {
        let result = self.session_get("/me").map_err(|error| {
            if error == ACCESS_DENIED {
                IMPORTED_FORBIDDEN
            } else {
                error
            }
        })?;
        let me = person(&result)?;
        let profile = number(&me.id, "users")?;
        let user = format!("/users/{profile}");
        let limit = "?limit=100&linked_partitioning=1";
        let first = session_url(&format!(
            "{user}/track_likes?limit=50&linked_partitioning=1"
        ))?;
        let first_page = read(self.send(Method::GET, &first, None)?)?;
        let likes = items(&first_page)?
            .iter()
            .filter_map(|value| listed_song(value).ok())
            .collect();
        let next = next_likes_page(&first, &first_page)?;
        let more_likes = next.is_some();
        *self.credentials.session_likes.lock().map_err(|_| PAGING)? = LikesPager {
            next,
            seen: HashSet::from([first]),
        };

        let mut lists = self.session_pages(&format!("{user}/playlists{limit}"))?;
        lists.extend(self.session_pages(&format!("{user}/playlist_likes{limit}"))?);
        let lists = self.session_lists(&lists, false)?;
        let following = self
            .session_pages(&format!("{user}/followings{limit}"))?
            .iter()
            .filter_map(|value| person(value).ok())
            .collect();
        let feed = self.session_get("/stream?limit=50&linked_partitioning=1")?;
        let feed = items(&feed)?
            .iter()
            .filter_map(|value| listed_song(value).ok())
            .collect();
        let recent = self.session_get("/me/play-history/tracks?limit=50&linked_partitioning=1")?;
        let history = items(&recent)?
            .iter()
            .filter_map(|value| listed_song(value).ok())
            .collect();
        let uploads = self
            .session_pages(&format!("{user}/tracks{limit}"))?
            .iter()
            .filter_map(|value| song(value).ok())
            .collect();

        Ok(Library {
            me,
            likes,
            lists,
            following,
            feed,
            history,
            uploads,
            remembered: self.credentials.remembered.load(Ordering::Relaxed),
            imported: true,
            more_likes,
        })
    }

    pub(super) fn session_more_likes(&self) -> Result<LikesPage> {
        let mut pager = self.credentials.session_likes.lock().map_err(|_| PAGING)?;
        let Some(url) = pager.next.clone() else {
            return Ok(LikesPage {
                tracks: Vec::new(),
                more: false,
            });
        };
        let page = read(self.send(Method::GET, &url, None)?)?;
        let tracks: Vec<_> = items(&page)?
            .iter()
            .filter_map(|value| listed_song(value).ok())
            .collect();
        pager.next = next_likes_page(&url, &page)?
            .filter(|next| !tracks.is_empty() && !pager.seen.contains(next));
        pager.seen.insert(url);
        Ok(LikesPage {
            tracks,
            more: pager.next.is_some(),
        })
    }

    fn session_lists(&self, values: &[Value], hydrate: bool) -> Result<Vec<List>> {
        let mut seen = HashSet::new();
        let mut results = Vec::new();
        let mut known = HashMap::new();
        let mut missing = HashSet::new();

        for value in values {
            let item = value.get("playlist").unwrap_or(value);
            let Ok(mut list) = playlist(item) else {
                continue;
            };
            if !seen.insert(list.id.clone()) {
                continue;
            }
            if !hydrate {
                list.tracks.clear();
                list.complete = false;
                list.lazy = true;
                results.push((list, Vec::new()));
                continue;
            }
            let detailed = if item
                .get("tracks")
                .is_none_or(|tracks| tracks.as_array().is_none())
                || (list.tracks.is_empty()
                    && item["tracks"].as_array().is_some_and(Vec::is_empty)
                    && item["track_count"].as_u64().unwrap_or_default() > 0)
            {
                let key = number(&list.id, "playlists")?;
                self.session_get(&format!("/playlists/{key}")).ok()
            } else {
                None
            };
            let tracks = detailed.as_ref().unwrap_or(item)["tracks"].as_array();
            let mut ids = Vec::new();
            for entry in tracks.into_iter().flatten() {
                let Ok(id) = urn(entry, "tracks") else {
                    continue;
                };
                if let Ok(track) = song(entry) {
                    known.insert(id.clone(), track);
                } else {
                    missing.insert(id.clone());
                }
                ids.push(id);
            }
            list.tracks.clear();
            // The account endpoint supplies playlist contents for listening.
            list.complete = false;
            results.push((list, ids));
        }

        let missing: Vec<_> = missing
            .iter()
            .filter(|id| !known.contains_key(*id))
            .filter_map(|id| number(id, "tracks").ok())
            .collect();
        for batch in missing.chunks(50) {
            let response = self.session_get(&format!("/tracks?ids={}", batch.join(",")))?;
            for track in items(&response)?.iter().filter_map(|item| song(item).ok()) {
                known.insert(track.id.clone(), track);
            }
        }

        Ok(results
            .into_iter()
            .map(|(mut list, ids)| {
                list.tracks = ids.iter().filter_map(|id| known.get(id).cloned()).collect();
                list
            })
            .collect())
    }

    pub(super) fn session_search(&self, query: &str) -> Result<Search> {
        let fetch = |kind: &str| {
            let mut url = session_url(&format!("/search/{kind}"))?;
            url.query_pairs_mut()
                .append_pair("q", query.trim())
                .append_pair("limit", "20")
                .append_pair("linked_partitioning", "1");
            read(self.send(Method::GET, &url, None)?)
        };
        let tracks = items(&fetch("tracks")?)?
            .iter()
            .filter_map(|entry| song(entry).ok())
            .collect();
        let users = items(&fetch("users")?)?
            .iter()
            .filter_map(|entry| person(entry).ok())
            .collect();
        let lists = self.session_lists(items(&fetch("playlists")?)?, false)?;
        Ok(Search {
            tracks,
            users,
            lists,
        })
    }

    pub(super) fn session_collection(&self, id: &str) -> Result<List> {
        let key = number(id, "playlists")?;
        let details = self.session_get(&format!("/playlists/{key}"))?;
        self.session_lists(&[details], true)?.pop().ok_or(INVALID)
    }

    pub(super) fn session_like(&self, profile: &str, id: &str, liked: bool) -> Result<()> {
        let profile = number(profile, "users")?;
        let id = number(id, "tracks")?;
        let url = session_url(&format!("/users/{profile}/track_likes/{id}"))?;
        let method = if liked { Method::PUT } else { Method::DELETE };
        let response = self.send(method, &url, None)?;
        if response.status().is_success() {
            Ok(())
        } else {
            read(response).map(|_| ())
        }
    }

    pub(super) fn session_stream(
        &self,
        id: &str,
        quality: StreamQuality,
    ) -> Result<ResolvedStream> {
        let key = number(id, "tracks")?;
        let track = self.session_get(&format!("/tracks/{key}"))?;
        if !full_stream_allowed(&track) {
            return Err(BLOCKED);
        }

        for (variant, format) in full_hls(&track, quality) {
            let Some(source) = variant["url"].as_str() else {
                continue;
            };
            let Ok(mut resolver) = service_url(source, SESSION_API) else {
                continue;
            };
            if !resolver.path().starts_with("/media/") || !resolver.path().ends_with("/stream/hls")
            {
                continue;
            }
            if let Some(authorization) = track["track_authorization"].as_str() {
                resolver
                    .query_pairs_mut()
                    .append_pair("track_authorization", authorization);
            }
            let response = match self.send(Method::GET, &resolver, None) {
                Err(ACCESS_DENIED) => continue,
                result => result?,
            };
            if let Some(stream) = delivered_stream(response, format)? {
                return Ok(stream);
            }
        }
        Err(BLOCKED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn likes_cursor_stays_on_the_same_account_endpoint() {
        let current = session_url("/users/12/track_likes?limit=50").unwrap();
        let next = format!("{SESSION_API}/users/12/track_likes?offset=50");
        assert_eq!(
            next_likes_page(&current, &json!({"next_href": next}))
                .unwrap()
                .unwrap()
                .as_str(),
            next
        );
        assert!(next_likes_page(
            &current,
            &json!({"next_href": format!("{SESSION_API}/users/7/track_likes?offset=50")})
        )
        .is_err());
        assert!(next_likes_page(
            &current,
            &json!({"next_href": "https://example.test/users/12/track_likes"})
        )
        .is_err());
    }

    #[test]
    fn only_full_authorized_transcodings_are_selected() {
        let input = json!({
            "access":"playable",
            "streamable":true,
            "media":{"transcodings":[
                {"snipped":false,"format":{"protocol":"progressive","mime_type":"audio/mpeg"}},
                {"snipped":true,"preset":"aac_320k","quality":"hq","format":{"protocol":"hls","mime_type":"audio/aac"}},
                {"snipped":false,"preset":"aac_96k","quality":"sq","format":{"protocol":"hls","mime_type":"audio/mp4"}},
                {"snipped":false,"preset":"aac_160k","quality":"sq","format":{"protocol":"hls","mime_type":"audio/mp4"}},
                {"snipped":false,"preset":"aac_256k","quality":"hq","format":{"protocol":"hls","mime_type":"audio/mp4"}}
            ]}
        });
        assert!(full_stream_allowed(&input));
        let rates = |quality| {
            full_hls(&input, quality)
                .into_iter()
                .filter_map(|(_, format)| format.bitrate_kbps)
                .collect::<Vec<_>>()
        };
        assert_eq!(rates(StreamQuality::Standard), [160, 96, 256]);
        assert_eq!(rates(StreamQuality::High), [256, 160, 96]);
        assert!(!full_stream_allowed(&json!({"access":"blocked"})));
        assert!(!full_stream_allowed(&json!({"policy":"SNIP"})));
        assert!(stream_cdn(
            "https://playback.media-streaming.soundcloud.cloud/fixture/playlist.m3u8"
        ));
        assert!(!stream_cdn(
            "https://playback.media-streaming.soundcloud.cloud.invalid/fixture/playlist.m3u8"
        ));
    }
}
