use sc_player::synthetic::TestSignal;
use sc_player::{Backend, Clock, Event, Pcm, Player, State};
use std::cell::Cell;
use std::error::Error;
use std::time::Duration;

#[derive(Default)]
struct ManualClock(Cell<Duration>);

impl Clock for &ManualClock {
    fn now(&self) -> Duration {
        self.0.get()
    }
}

struct Silent;

impl Backend for Silent {
    fn start(&mut self, _: &Pcm, _: Duration, _: f32) -> Result<(), String> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => silent_smoke(),
        [arg] if arg == "--audible" => audible_smoke(),
        _ => Err("usage: cli_player [--audible]".into()),
    }
}

fn silent_smoke() -> Result<(), Box<dyn Error>> {
    let clock = ManualClock::default();
    let mut player = Player::new(
        TestSignal,
        Silent,
        &clock,
        vec!["noise-a".into(), "noise-b".into()],
    );
    player.play()?;
    player.pause()?;
    player.seek(Duration::from_millis(125))?;
    player.set_volume(0.2)?;
    player.resume()?;

    clock.0.set(Duration::from_millis(125));
    player.tick()?;
    clock.0.set(Duration::from_millis(375));
    player.tick()?;

    let finished = player
        .drain_events()
        .filter(|event| matches!(event, Event::Finished(_)))
        .count();
    assert_eq!(player.snapshot().state, State::Stopped);
    assert_eq!(finished, 2);
    println!("Offline player smoke: 2 synthetic clips finished (silent output)");
    Ok(())
}

#[cfg(windows)]
fn audible_smoke() -> Result<(), Box<dyn Error>> {
    use sc_player::{windows::Winmm, SystemClock};

    let mut player = Player::new(
        TestSignal,
        Winmm::open().map_err(sc_player::PlaybackError::Output)?,
        SystemClock::default(),
        vec!["noise-a".into()],
    );
    player.set_volume(0.2)?;
    player.play()?;
    std::thread::sleep(Duration::from_millis(300));
    player.tick()?;
    assert_eq!(player.snapshot().state, State::Stopped);
    println!("WinMM accepted the synthetic PCM clip");
    Ok(())
}

#[cfg(not(windows))]
fn audible_smoke() -> Result<(), Box<dyn Error>> {
    Err("the audible smoke requires Windows; omit --audible for silent mode".into())
}
