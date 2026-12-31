//! Generated, non-musical test data. No file, URL, or device is opened here.

use crate::{Pcm, Provider};

pub struct TestSignal;

impl Provider for TestSignal {
    fn load(&mut self, track: &str) -> Result<Pcm, String> {
        let mut state: u32 = match track {
            "noise-a" => 1,
            "noise-b" => 2,
            _ => return Err("unknown synthetic signal".into()),
        };
        let frames = Pcm::SAMPLE_RATE / 4;
        let ramp = Pcm::SAMPLE_RATE / 100;
        let samples = (0..frames)
            .map(|frame| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = ((state >> 21) as i32) - 1024;
                let envelope = frame.min(frames - 1 - frame).min(ramp);
                (noise * envelope as i32 / ramp as i32) as i16
            })
            .collect();
        Ok(Pcm::new(samples).expect("fixed-size test signal"))
    }
}
