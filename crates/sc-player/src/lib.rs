//! Offline playback of locally supplied PCM. The engine never opens URLs.

mod queue;
pub mod synthetic;
#[cfg(windows)]
pub mod windows;

use queue::Queue;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Mono 16-bit PCM at 16 kHz, enough for the offline test source.
pub struct Pcm(Box<[i16]>);

impl Pcm {
    pub const SAMPLE_RATE: u32 = 16_000;

    pub fn new(samples: Vec<i16>) -> Option<Self> {
        let max_samples = ((u32::MAX - 44) / 2) as usize;
        (!samples.is_empty() && samples.len() <= max_samples)
            .then(|| Self(samples.into_boxed_slice()))
    }

    pub fn samples(&self) -> &[i16] {
        &self.0
    }

    pub fn duration(&self) -> Duration {
        Duration::from_nanos(self.0.len() as u64 * 1_000_000_000 / u64::from(Self::SAMPLE_RATE))
    }
}

pub trait Provider {
    fn load(&mut self, track: &str) -> Result<Pcm, String>;
}

/// Starts or replaces a clip. Stopping an idle backend must succeed.
pub trait Backend {
    fn start(&mut self, pcm: &Pcm, position: Duration, volume: f32) -> Result<(), String>;
    fn stop(&mut self) -> Result<(), String>;
}

pub trait Clock {
    fn now(&self) -> Duration;
}

pub struct SystemClock(Instant);

impl Default for SystemClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackError {
    Source(String),
    Output(String),
    InvalidVolume,
    InvalidQueue,
}

impl std::fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source(reason) => write!(f, "PCM source: {reason}"),
            Self::Output(reason) => write!(f, "Audio output: {reason}"),
            Self::InvalidVolume => f.write_str("Volume must be between 0 and 1"),
            Self::InvalidQueue => f.write_str(
                "Expected a nonempty queue of unique tracks including the current track",
            ),
        }
    }
}

impl std::error::Error for PlaybackError {}

#[derive(Debug, PartialEq)]
pub enum Event {
    TrackChanged(usize),
    StateChanged(State),
    Seeked(Duration),
    VolumeChanged(f32),
    Finished(usize),
    Failed(PlaybackError),
}

#[derive(Debug, PartialEq)]
pub struct Snapshot<'a> {
    pub state: State,
    pub queue: &'a [String],
    pub current: Option<usize>,
    pub play_order: &'a [usize],
    pub position: Duration,
    pub duration: Duration,
    pub volume: f32,
    pub repeat: Repeat,
    pub shuffled: bool,
}

pub struct Player<P, B, C> {
    provider: P,
    backend: B,
    clock: C,
    queue: Queue,
    pcm: Option<Pcm>,
    position: Duration,
    started: Option<Duration>,
    state: State,
    repeat: Repeat,
    volume: f32,
    events: Vec<Event>,
}

impl<P: Provider, B: Backend, C: Clock> Player<P, B, C> {
    pub fn new(provider: P, backend: B, clock: C, tracks: Vec<String>) -> Self {
        Self {
            provider,
            backend,
            clock,
            queue: Queue::new(tracks),
            pcm: None,
            position: Duration::ZERO,
            started: None,
            state: State::Stopped,
            repeat: Repeat::Off,
            volume: 1.0,
            events: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> Snapshot<'_> {
        Snapshot {
            state: self.state,
            queue: &self.queue.tracks,
            current: self.queue.current,
            play_order: self.queue.play_order(),
            position: self.current_position(),
            duration: self.duration(),
            volume: self.volume,
            repeat: self.repeat,
            shuffled: self.queue.shuffled,
        }
    }

    pub fn drain_events(&mut self) -> impl Iterator<Item = Event> + '_ {
        self.events.drain(..)
    }

    pub fn set_repeat(&mut self, mode: Repeat) {
        self.repeat = mode;
    }

    pub fn set_shuffle(&mut self, seed: Option<u64>) {
        self.queue.set_shuffle(seed);
    }

    /// Apply an explicit order without touching the loaded PCM or the output clock.
    pub fn edit_queue(&mut self, tracks: Vec<String>) -> Result<(), PlaybackError> {
        if tracks.is_empty() || tracks.iter().collect::<HashSet<_>>().len() != tracks.len() {
            return Err(PlaybackError::InvalidQueue);
        }
        let mut next = Queue::new(tracks);
        if let Some(current) = self.queue.current {
            let id = &self.queue.tracks[current];
            let index = next
                .tracks
                .iter()
                .position(|track| track == id)
                .ok_or(PlaybackError::InvalidQueue)?;
            next.current = Some(index);
        }
        self.queue = next;
        Ok(())
    }

    pub fn play(&mut self) -> Result<(), PlaybackError> {
        if let Some(index) = self.queue.current.or_else(|| self.queue.first()) {
            self.select(index)?;
        }
        Ok(())
    }

    /// Selects an existing queue entry and starts playback.
    pub fn play_index(&mut self, index: usize) -> Result<bool, PlaybackError> {
        if index >= self.queue.tracks.len() {
            return Ok(false);
        }
        self.select(index)?;
        Ok(true)
    }

    pub fn pause(&mut self) -> Result<(), PlaybackError> {
        if self.state == State::Playing {
            self.stop_output()?;
            self.change_state(State::Paused);
        }
        Ok(())
    }

    pub fn resume(&mut self) -> Result<(), PlaybackError> {
        if self.state == State::Paused {
            self.start_output()?;
        }
        Ok(())
    }

    // These transport methods intentionally keep the current position at the
    // first/last queue boundary unless repeat-all permits a wrap.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<(), PlaybackError> {
        if let Some(index) = self.queue.next(self.repeat == Repeat::All) {
            self.select(index)?;
        }
        Ok(())
    }

    pub fn prev(&mut self) -> Result<(), PlaybackError> {
        if let Some(index) = self.queue.prev(self.repeat == Repeat::All) {
            self.select(index)?;
        }
        Ok(())
    }

    pub fn seek(&mut self, position: Duration) -> Result<(), PlaybackError> {
        if self.pcm.is_some() {
            self.position = position.min(self.duration());
            if self.state == State::Playing {
                self.start_output()?;
            }
            self.events.push(Event::Seeked(self.position));
        }
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f32) -> Result<(), PlaybackError> {
        if !(0.0..=1.0).contains(&volume) {
            return Err(PlaybackError::InvalidVolume);
        }
        if self.volume != volume {
            self.position = self.current_position();
            let old_volume = self.volume;
            self.volume = volume;
            if self.state == State::Playing {
                if let Err(error) = self.start_output() {
                    self.volume = old_volume;
                    return Err(error);
                }
            }
            self.events.push(Event::VolumeChanged(volume));
        }
        Ok(())
    }

    /// Poll from the owning event loop to emit completion and advance the queue.
    pub fn tick(&mut self) -> Result<(), PlaybackError> {
        let Some(index) = self.queue.current.filter(|_| self.state == State::Playing) else {
            return Ok(());
        };
        if self.current_position() < self.duration() {
            return Ok(());
        }

        self.position = self.duration();
        self.events.push(Event::Finished(index));
        if self.repeat == Repeat::One {
            self.position = Duration::ZERO;
            self.start_output()?;
        } else if let Some(next) = self.queue.next(self.repeat == Repeat::All) {
            self.select(next)?;
        } else {
            self.stop_output()?;
            self.change_state(State::Stopped);
        }
        Ok(())
    }

    fn select(&mut self, index: usize) -> Result<(), PlaybackError> {
        self.stop_output()?;
        let changed = self.queue.current != Some(index);
        self.queue.current = Some(index);
        self.position = Duration::ZERO;
        if changed {
            self.events.push(Event::TrackChanged(index));
        }

        match self.provider.load(&self.queue.tracks[index]) {
            Ok(pcm) => {
                self.pcm = Some(pcm);
                self.start_output()
            }
            Err(reason) => {
                self.pcm = None;
                let error = PlaybackError::Source(reason);
                self.report_failure(error.clone());
                Err(error)
            }
        }
    }

    fn duration(&self) -> Duration {
        self.pcm.as_ref().map_or(Duration::ZERO, Pcm::duration)
    }

    fn current_position(&self) -> Duration {
        let elapsed = self.started.map_or(Duration::ZERO, |start| {
            self.clock.now().saturating_sub(start)
        });
        self.position.saturating_add(elapsed).min(self.duration())
    }

    fn change_state(&mut self, state: State) {
        if self.state != state {
            self.state = state;
            self.events.push(Event::StateChanged(state));
        }
    }

    fn start_output(&mut self) -> Result<(), PlaybackError> {
        let pcm = self.pcm.as_ref().expect("selected clip");
        let result = if self.position < pcm.duration() {
            self.backend.start(pcm, self.position, self.volume)
        } else {
            self.backend.stop()
        };
        self.handle_output(result)?;
        self.started = Some(self.clock.now());
        self.change_state(State::Playing);
        Ok(())
    }

    fn stop_output(&mut self) -> Result<(), PlaybackError> {
        self.position = self.current_position();
        let result = self.backend.stop();
        self.handle_output(result)?;
        self.started = None;
        Ok(())
    }

    fn handle_output(&mut self, result: Result<(), String>) -> Result<(), PlaybackError> {
        if let Err(reason) = result {
            let error = PlaybackError::Output(reason);
            // The backend may have partially started before returning an error.
            let _ = self.backend.stop();
            self.report_failure(error.clone());
            return Err(error);
        }
        Ok(())
    }

    fn report_failure(&mut self, error: PlaybackError) {
        self.started = None;
        self.change_state(State::Stopped);
        self.events.push(Event::Failed(error));
    }
}
