use sc_api_stub::StubCatalog;
use sc_core::{Album, Catalog, Page, PageRequest, Playlist, SearchHit, Track, User};
use sc_player::{Backend, Pcm, Player, Provider, Repeat, State, SystemClock};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

const DEMO_MS: usize = 12_000;

#[derive(Serialize)]
pub struct CatalogView {
    tracks: Vec<Track>,
    users: Vec<User>,
    playlists: Vec<Playlist>,
    albums: Vec<Album>,
}

struct SilentSource;

impl Provider for SilentSource {
    fn load(&mut self, _: &str) -> Result<Pcm, String> {
        let frames = Pcm::SAMPLE_RATE as usize * DEMO_MS / 1000;
        Pcm::new(vec![0; frames]).ok_or_else(|| "Invalid synthetic PCM".into())
    }
}

struct SilentOutput;

impl Backend for SilentOutput {
    fn start(&mut self, _: &Pcm, _: Duration, _: f32) -> Result<(), String> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        Ok(())
    }
}

pub struct Preview {
    catalog: Mutex<StubCatalog>,
    tracks: Vec<String>,
    playback: Mutex<Playback>,
}

type DemoPlayer = Player<SilentSource, SilentOutput, SystemClock>;

struct Playback {
    player: DemoPlayer,
    indices: Vec<usize>,
}

impl Playback {
    fn new(tracks: &[String], indices: Vec<usize>) -> Self {
        let queue = indices.iter().map(|index| tracks[*index].clone()).collect();
        Self {
            player: Player::new(SilentSource, SilentOutput, SystemClock::default(), queue),
            indices,
        }
    }

    fn replace(
        &mut self,
        tracks: &[String],
        indices: Vec<usize>,
        shuffled: bool,
    ) -> Result<(), String> {
        if indices.is_empty()
            || indices.len() > tracks.len()
            || indices.iter().any(|index| *index >= tracks.len())
            || indices.iter().collect::<HashSet<_>>().len() != indices.len()
        {
            return Err("Invalid fixture collection".into());
        }

        let previous = self.player.snapshot();
        let mut next = Self::new(tracks, indices);
        next.player
            .set_volume(previous.volume)
            .map_err(|error| error.to_string())?;
        next.player.set_repeat(previous.repeat);
        next.player.set_shuffle(shuffled.then_some(17));
        next.player.play().map_err(|error| error.to_string())?;
        *self = next;
        Ok(())
    }
}

// The preview materializes a whole collection before displaying it.
const MAX_PREVIEW_PAGES: usize = 200;

fn all<T: PartialEq>(
    get: impl Fn(PageRequest) -> Result<Page<T>, sc_core::CatalogError>,
) -> Result<Vec<T>, String> {
    let mut items = Vec::new();
    let mut offset = 0;
    let mut last_len = 0;
    for _ in 0..MAX_PREVIEW_PAGES {
        let request =
            PageRequest::new(offset, sc_core::MAX_PAGE_SIZE).map_err(|error| error.to_string())?;
        let page = get(request).map_err(|error| error.to_string())?;
        if page.items.len() > request.size()
            || (last_len != 0 && last_len == page.items.len() && items.ends_with(&page.items))
            || (page.items.is_empty() && page.next_offset.is_some())
        {
            return Err("Invalid or repeated catalog page".into());
        }
        last_len = page.items.len();
        items.extend(page.items);
        match page.next_offset {
            Some(next) if next > offset => offset = next,
            Some(_) => return Err("Catalog did not advance".into()),
            None => return Ok(items),
        }
    }
    Err("Collection exceeds the preview limit".into())
}

impl Preview {
    pub fn new() -> Result<Self, String> {
        let catalog = StubCatalog::from_fixtures().map_err(|error| error.to_string())?;
        let tracks: Vec<_> = all(|page| catalog.tracks(page))?
            .into_iter()
            .map(|track| track.id.0)
            .collect();
        let mut playback = Playback::new(&tracks, (0..tracks.len()).collect());
        playback
            .player
            .set_volume(0.2)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            catalog: Mutex::new(catalog),
            tracks,
            playback: Mutex::new(playback),
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum CatalogAction {
    Browse {},
    Search { query: String },
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum CatalogResult {
    Browse(CatalogView),
    Search(Vec<SearchHit>),
}

#[tauri::command]
pub fn preview_catalog(
    action: CatalogAction,
    preview: tauri::State<'_, Preview>,
) -> Result<CatalogResult, String> {
    let catalog = preview.catalog.lock().map_err(|_| "Catalog unavailable")?;
    match action {
        CatalogAction::Browse {} => Ok(CatalogResult::Browse(CatalogView {
            tracks: all(|page| catalog.tracks(page))?,
            users: all(|page| catalog.users(page))?,
            playlists: all(|page| catalog.playlists(page))?,
            albums: all(|page| catalog.albums(page))?,
        })),
        CatalogAction::Search { query } if query.chars().count() <= 120 => {
            all(|page| catalog.search(&query, page)).map(CatalogResult::Search)
        }
        CatalogAction::Search { .. } => Err("Search is limited to 120 characters".into()),
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Snapshot {},
    Select { index: usize },
    PlayCollection { indices: Vec<usize>, shuffled: bool },
    EditQueue { indices: Vec<usize> },
    Toggle {},
    Next {},
    Prev {},
    Seek { position_ms: u64 },
    Volume { volume: f32 },
    Shuffle { enabled: bool },
    Repeat { mode: RepeatMode },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatMode {
    Off,
    All,
    One,
}

#[derive(Serialize)]
pub struct Transport {
    state: &'static str,
    current: Option<usize>,
    position_ms: u128,
    duration_ms: u128,
    volume: f32,
    repeat: RepeatMode,
    shuffled: bool,
    play_order: Vec<usize>,
}

#[tauri::command]
pub fn preview_transport(
    action: Action,
    preview: tauri::State<'_, Preview>,
) -> Result<Transport, String> {
    preview.transport(action)
}

impl Preview {
    fn transport(&self, action: Action) -> Result<Transport, String> {
        let mut playback = self.playback.lock().map_err(|_| "Preview unavailable")?;
        let action = match action {
            Action::PlayCollection { indices, shuffled } => {
                playback.replace(&self.tracks, indices, shuffled)?;
                Action::Snapshot {}
            }
            Action::Select { index }
                if index < self.tracks.len() && !playback.indices.contains(&index) =>
            {
                let shuffled = playback.player.snapshot().shuffled;
                playback.replace(&self.tracks, (0..self.tracks.len()).collect(), shuffled)?;
                Action::Select { index }
            }
            action => action,
        };
        let Playback { player, indices } = &mut *playback;
        player.tick().map_err(|error| error.to_string())?;
        let result = match action {
            Action::Snapshot {} => Ok(()),
            Action::PlayCollection { .. } => unreachable!("collection action was handled above"),
            Action::EditQueue { indices: next } => {
                if next.len() > self.tracks.len() {
                    return Err("Invalid fixture collection".into());
                }
                let tracks = next
                    .iter()
                    .map(|&index| self.tracks.get(index).cloned())
                    .collect::<Option<Vec<_>>>()
                    .ok_or("Invalid fixture index")?;
                player.edit_queue(tracks).map(|()| *indices = next)
            }
            Action::Select { index } => {
                let index = indices
                    .iter()
                    .position(|entry| *entry == index)
                    .ok_or("Invalid fixture index")?;
                player.play_index(index).map(|_| ())
            }
            Action::Toggle {} => match player.snapshot().state {
                State::Playing => player.pause(),
                State::Paused => player.resume(),
                State::Stopped => player.play(),
            },
            Action::Next {} => player.next(),
            Action::Prev {} => player.prev(),
            Action::Seek { position_ms } => player.seek(Duration::from_millis(position_ms)),
            Action::Volume { volume } => player.set_volume(volume),
            Action::Shuffle { enabled } => {
                player.set_shuffle(enabled.then_some(17));
                Ok(())
            }
            Action::Repeat { mode } => {
                player.set_repeat(match mode {
                    RepeatMode::Off => Repeat::Off,
                    RepeatMode::All => Repeat::All,
                    RepeatMode::One => Repeat::One,
                });
                Ok(())
            }
        };
        player.drain_events().for_each(drop);
        result.map_err(|error| error.to_string())?;
        let status = player.snapshot();
        Ok(Transport {
            state: match status.state {
                State::Stopped => "stopped",
                State::Playing => "playing",
                State::Paused => "paused",
            },
            current: status.current.map(|index| indices[index]),
            position_ms: status.position.as_millis(),
            duration_ms: status.duration.as_millis(),
            volume: status.volume,
            repeat: match status.repeat {
                Repeat::Off => RepeatMode::Off,
                Repeat::All => RepeatMode::All,
                Repeat::One => RepeatMode::One,
            },
            shuffled: status.shuffled,
            play_order: status
                .play_order
                .iter()
                .map(|index| indices[*index])
                .collect(),
        })
    }
}

#[tauri::command]
pub async fn preview_test_sound() -> Result<(), String> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(|| {
            use sc_player::synthetic::TestSignal;
            use sc_player::windows::Winmm;

            let pcm = TestSignal.load("noise-a")?;
            let mut output = Winmm::open()?;
            output.start(&pcm, Duration::ZERO, 0.2)?;
            std::thread::sleep(pcm.duration() + Duration::from_millis(50));
            output.stop()
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(windows))]
    Err("Test sound requires Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_requires_progress_and_stops_on_repeated_data() {
        let valid = all(|request| {
            Ok(Page {
                items: vec![request.offset()],
                next_offset: (request.offset() == 0).then_some(1),
            })
        });
        assert_eq!(valid.unwrap(), [0, 1]);
        for items in [vec![], vec![1], vec![1; sc_core::MAX_PAGE_SIZE + 1]] {
            let result = all(|request| {
                assert!(request.offset() <= 1);
                Ok(Page {
                    items: items.clone(),
                    next_offset: Some(request.offset() + 1),
                })
            });
            assert!(result.is_err());
        }
        let stalled = all(|request| {
            Ok(Page {
                items: vec![request.offset()],
                next_offset: Some(0),
            })
        });
        assert!(stalled.is_err());
    }

    #[test]
    fn catalog_bounds_an_unending_sequence_of_distinct_pages() {
        let result = all(|request| {
            assert!(request.offset() < MAX_PREVIEW_PAGES);
            Ok(Page {
                items: vec![request.offset()],
                next_offset: Some(request.offset() + 1),
            })
        });
        assert!(result.is_err());
    }

    #[test]
    fn preview_binds_transport_to_fixture_indices() {
        let preview = Preview::new().unwrap();
        assert!(preview.transport(Action::Select { index: 99 }).is_err());
        let playing = preview.transport(Action::Select { index: 1 }).unwrap();
        assert_eq!(playing.current, Some(1));
        assert_eq!(playing.duration_ms, 12_000);
        let paused = preview.transport(Action::Toggle {}).unwrap();
        assert_eq!(paused.state, "paused");
        let seek = preview
            .transport(Action::Seek { position_ms: 5_000 })
            .unwrap();
        assert_eq!(seek.position_ms, 5_000);
        let next = preview.transport(Action::Next {}).unwrap();
        assert_eq!(next.current, Some(2));
    }

    #[test]
    fn collection_limits_transport_to_unique_fixture_indices() {
        let preview = Preview::new().unwrap();
        for indices in [vec![], vec![1, 1], vec![0, 99]] {
            assert!(preview
                .transport(Action::PlayCollection {
                    indices,
                    shuffled: false
                })
                .is_err());
        }
        let state = preview
            .transport(Action::PlayCollection {
                indices: vec![2, 0],
                shuffled: false,
            })
            .unwrap();
        assert_eq!(state.current, Some(2));
        assert_eq!(state.play_order, [2, 0]);
        assert_eq!(preview.transport(Action::Next {}).unwrap().current, Some(0));
        let restored = preview.transport(Action::Select { index: 1 }).unwrap();
        assert_eq!(restored.current, Some(1));
        assert_eq!(restored.play_order, [0, 1, 2]);
    }

    #[test]
    fn queue_edits_use_catalog_indices_and_keep_the_paused_track() {
        let preview = Preview::new().unwrap();
        preview
            .transport(Action::PlayCollection {
                indices: vec![2, 0],
                shuffled: false,
            })
            .unwrap();
        preview.transport(Action::Toggle {}).unwrap();
        preview
            .transport(Action::Seek { position_ms: 5_000 })
            .unwrap();
        preview
            .transport(Action::Shuffle { enabled: true })
            .unwrap();
        for indices in [
            vec![],
            vec![0, 1],
            vec![2, 2],
            vec![2, 99],
            vec![2, 1, 0, 2],
        ] {
            assert!(preview.transport(Action::EditQueue { indices }).is_err());
            let unchanged = preview.transport(Action::Snapshot {}).unwrap();
            assert_eq!(unchanged.play_order, [2, 0]);
            assert!(unchanged.shuffled);
        }
        let action = serde_json::from_str(r#"{"op":"edit_queue","indices":[1,2]}"#).unwrap();
        let edited = preview.transport(action).unwrap();
        assert_eq!(edited.play_order, [1, 2]);
        assert_eq!(edited.current, Some(2));
        assert_eq!(edited.position_ms, 5_000);
        assert_eq!(edited.state, "paused");
        assert!(!edited.shuffled);
        assert_eq!(preview.transport(Action::Prev {}).unwrap().current, Some(1));
    }

    #[test]
    fn commands_reject_unexpected_fields() {
        assert!(serde_json::from_str::<CatalogAction>(
            r#"{"op":"browse","url":"https://example.test"}"#
        )
        .is_err());
        assert!(serde_json::from_str::<Action>(r#"{"op":"next","index":1}"#).is_err());
    }
}
