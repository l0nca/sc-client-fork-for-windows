use sc_player::{Backend, Clock, Event, Pcm, PlaybackError, Player, Provider, Repeat, State};
use std::cell::{Cell, RefCell};
use std::time::Duration;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[derive(Default)]
struct TestClock(Cell<Duration>);

impl Clock for &TestClock {
    fn now(&self) -> Duration {
        self.0.get()
    }
}

struct Source;

impl Provider for Source {
    fn load(&mut self, track: &str) -> Result<Pcm, String> {
        if track == "missing" {
            return Err("test source unavailable".into());
        }
        Ok(Pcm::new(vec![0; Pcm::SAMPLE_RATE as usize]).unwrap())
    }
}

#[derive(Debug, PartialEq)]
enum Output {
    Start(Duration, f32),
    Stop,
}

#[derive(Default)]
struct Device {
    calls: RefCell<Vec<Output>>,
    fail_start: Cell<bool>,
    fail_stop: Cell<bool>,
}

impl Backend for &Device {
    fn start(&mut self, _: &Pcm, position: Duration, volume: f32) -> Result<(), String> {
        self.calls
            .borrow_mut()
            .push(Output::Start(position, volume));
        if self.fail_start.replace(false) {
            Err("test start failed".into())
        } else {
            Ok(())
        }
    }

    fn stop(&mut self) -> Result<(), String> {
        self.calls.borrow_mut().push(Output::Stop);
        if self.fail_stop.replace(false) {
            Err("test stop failed".into())
        } else {
            Ok(())
        }
    }
}

fn player<'a>(
    device: &'a Device,
    clock: &'a TestClock,
    tracks: &[&str],
) -> Player<Source, &'a Device, &'a TestClock> {
    Player::new(
        Source,
        device,
        clock,
        tracks.iter().map(|track| (*track).to_owned()).collect(),
    )
}

#[test]
fn empty_queue_transport_is_idle() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &[]);
    player.set_repeat(Repeat::All);
    player.set_shuffle(Some(0));
    player.play().unwrap();
    player.pause().unwrap();
    player.resume().unwrap();
    player.next().unwrap();
    player.prev().unwrap();
    player.seek(ms(500)).unwrap();
    player.tick().unwrap();

    let snapshot = player.snapshot();
    assert_eq!(snapshot.state, State::Stopped);
    assert_eq!(snapshot.current, None);
    assert_eq!(snapshot.position, Duration::ZERO);
    assert!(device.calls.borrow().is_empty());
}

#[test]
fn pause_seek_volume_and_resume_use_the_expected_offset() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a"]);
    player.play().unwrap();
    clock.0.set(ms(200));
    player.pause().unwrap();
    clock.0.set(ms(600));
    player.tick().unwrap();
    assert_eq!(player.snapshot().position, ms(200));
    assert_eq!(player.snapshot().duration, ms(1000));

    player.seek(ms(400)).unwrap();
    player.set_volume(0.25).unwrap();
    player.resume().unwrap();
    clock.0.set(ms(700));
    player.set_volume(0.5).unwrap();
    assert_eq!(player.snapshot().position, ms(500));
    assert_eq!(
        player.set_volume(f32::NAN),
        Err(PlaybackError::InvalidVolume)
    );

    assert_eq!(
        *device.calls.borrow(),
        [
            Output::Stop,
            Output::Start(ms(0), 1.0),
            Output::Stop,
            Output::Start(ms(400), 0.25),
            Output::Start(ms(500), 0.5),
        ]
    );
    assert!(player
        .drain_events()
        .any(|event| event == Event::Seeked(ms(400))));
}

#[test]
fn end_advances_once_and_seek_past_end_stops_at_queue_boundary() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a", "b"]);
    player.play().unwrap();
    clock.0.set(ms(1_500));
    player.tick().unwrap();
    player.tick().unwrap();
    assert_eq!(player.snapshot().current, Some(1));
    assert_eq!(player.snapshot().position, ms(0));

    player.seek(ms(5000)).unwrap();
    assert_eq!(player.snapshot().position, ms(1000));
    player.tick().unwrap();
    player.tick().unwrap();
    assert_eq!(player.snapshot().state, State::Stopped);
    assert_eq!(player.snapshot().position, ms(1000));
    let finishes: Vec<_> = player
        .drain_events()
        .filter(|event| matches!(event, Event::Finished(_)))
        .collect();
    assert_eq!(finishes, [Event::Finished(0), Event::Finished(1)]);
}

#[test]
fn repeat_one_for_end_and_repeat_all_for_wrap() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a", "b"]);
    player.set_repeat(Repeat::One);
    player.play().unwrap();
    clock.0.set(ms(1000));
    player.tick().unwrap();
    assert_eq!(player.snapshot().current, Some(0));
    assert_eq!(player.snapshot().position, ms(0));
    player.next().unwrap();
    assert_eq!(player.snapshot().current, Some(1));
    player.next().unwrap();
    assert_eq!(player.snapshot().current, Some(1));

    player.set_repeat(Repeat::All);
    clock.0.set(ms(2000));
    player.tick().unwrap();
    assert_eq!(player.snapshot().current, Some(0));
    player.prev().unwrap();
    assert_eq!(player.snapshot().current, Some(1));
}

#[test]
fn shuffle_keeps_playing_entry_and_visits_duplicate_ids_by_index() {
    let order_for_seed = |seed| {
        let device = Device::default();
        let clock = TestClock::default();
        let mut player = player(&device, &clock, &["a", "a", "b", "c", "d"]);
        player.play().unwrap();
        player.next().unwrap();
        clock.0.set(ms(100));
        player.set_shuffle(Some(seed));
        assert!(player.snapshot().shuffled);
        assert_eq!(player.snapshot().current, Some(1));
        assert_eq!(player.snapshot().position, ms(100));
        let mut order = vec![1];
        for _ in 1..5 {
            player.next().unwrap();
            order.push(player.snapshot().current.unwrap());
        }
        player.prev().unwrap();
        assert_eq!(player.snapshot().current, Some(order[3]));
        player.set_shuffle(None);
        assert!(!player.snapshot().shuffled);
        assert_eq!(player.snapshot().current, Some(order[3]));
        order
    };
    let mut order = order_for_seed(5);
    assert_eq!(order, order_for_seed(5));
    order.sort_unstable();
    assert_eq!(order, [0, 1, 2, 3, 4]);
}

#[test]
fn queue_edits_preserve_running_audio_and_advance_in_the_new_order() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a", "b"]);
    player.set_volume(0.35).unwrap();
    player.set_repeat(Repeat::All);
    player.play().unwrap();
    player.set_shuffle(Some(17));
    player.drain_events().for_each(drop);
    device.calls.borrow_mut().clear();
    clock.0.set(ms(200));
    player.edit_queue(vec!["c".into(), "a".into()]).unwrap();
    clock.0.set(ms(700));
    let status = player.snapshot();
    assert_eq!(status.current, Some(1));
    assert_eq!(status.queue, ["c", "a"]);
    assert_eq!(status.play_order, [0, 1]);
    assert!(!status.shuffled);
    assert_eq!(status.position, ms(700));
    assert_eq!(status.volume, 0.35);
    assert_eq!(status.repeat, Repeat::All);
    assert_eq!(status.state, State::Playing);
    assert!(player.drain_events().next().is_none());
    assert!(device.calls.borrow().is_empty());
    clock.0.set(ms(1000));
    player.tick().unwrap();
    assert_eq!(player.snapshot().current, Some(0));
    assert_eq!(player.snapshot().position, ms(0));
}

#[test]
fn invalid_edits_do_not_change_queue_or_pause_state() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a", "b"]);
    player.edit_queue(vec!["b".into(), "c".into()]).unwrap();
    assert_eq!(player.snapshot().current, None);
    player.play().unwrap();
    player.pause().unwrap();
    player.seek(ms(325)).unwrap();
    player.set_shuffle(Some(17));
    device.calls.borrow_mut().clear();
    for next in [vec![], vec!["a".into()], vec!["b".into(), "b".into()]] {
        assert_eq!(player.edit_queue(next), Err(PlaybackError::InvalidQueue));
        let status = player.snapshot();
        assert_eq!(status.queue, ["b", "c"]);
        assert_eq!(status.current, Some(0));
        assert!(status.shuffled);
        assert_eq!(status.position, ms(325));
        assert_eq!(status.state, State::Paused);
    }
    assert!(device.calls.borrow().is_empty());
}

#[test]
fn output_failures_leave_selection_stopped_and_allow_manual_retry() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a", "b"]);
    device.fail_start.set(true);
    let error = PlaybackError::Output("test start failed".into());
    assert_eq!(player.play(), Err(error.clone()));
    assert_eq!(player.snapshot().state, State::Stopped);
    assert_eq!(player.snapshot().current, Some(0));
    assert!(player
        .drain_events()
        .any(|event| event == Event::Failed(error.clone())));

    player.play().unwrap();
    clock.0.set(ms(200));
    device.fail_stop.set(true);
    let error = PlaybackError::Output("test stop failed".into());
    assert_eq!(player.pause(), Err(error));
    assert_eq!(player.snapshot().state, State::Stopped);
    assert_eq!(player.snapshot().position, ms(200));
    assert_eq!(device.calls.borrow().last(), Some(&Output::Stop));
}

#[test]
fn missing_next_source_stops_and_emits_an_error_without_skipping() {
    let device = Device::default();
    let clock = TestClock::default();
    let mut player = player(&device, &clock, &["a", "missing", "c"]);
    player.play().unwrap();
    clock.0.set(ms(1000));
    let error = PlaybackError::Source("test source unavailable".into());
    assert_eq!(player.tick(), Err(error.clone()));
    assert_eq!(player.snapshot().state, State::Stopped);
    assert_eq!(player.snapshot().current, Some(1));
    assert_eq!(player.snapshot().duration, Duration::ZERO);
    assert!(player
        .drain_events()
        .any(|event| event == Event::Failed(error.clone())));
    player.tick().unwrap();
    assert_eq!(player.snapshot().current, Some(1));
    player.next().unwrap();
    assert_eq!(player.snapshot().current, Some(2));
    assert_eq!(player.snapshot().state, State::Playing);
}
