//! Minimal WinMM output for offline PCM. Gain applies to the sample buffer.

use crate::{Backend, Pcm};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

const SND_ASYNC: u32 = 0x0001;
const SND_NODEFAULT: u32 = 0x0002;
const SND_MEMORY: u32 = 0x0004;

#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(sound: *const u16, module: *mut std::ffi::c_void, flags: u32) -> i32;
}

// PlaySound owns one asynchronous sound per process.
static OUTPUT: Mutex<()> = Mutex::new(());

pub struct Winmm {
    output: Option<MutexGuard<'static, ()>>,
    wave: Option<Vec<u8>>,
}

impl Winmm {
    pub fn open() -> Result<Self, String> {
        let output = OUTPUT
            .try_lock()
            .map_err(|_| "WinMM output is already in use")?;
        Ok(Self {
            output: Some(output),
            wave: None,
        })
    }
}

impl Backend for Winmm {
    fn start(&mut self, pcm: &Pcm, position: Duration, volume: f32) -> Result<(), String> {
        self.stop()?;
        let offset = (position.as_nanos() * u128::from(Pcm::SAMPLE_RATE) / 1_000_000_000)
            .min(pcm.samples().len() as u128) as usize;
        let samples = &pcm.samples()[offset..];
        if samples.is_empty() || volume == 0.0 {
            return Ok(());
        }
        let wave = make_wave(samples, volume);
        // SAFETY: SND_MEMORY interprets this pointer as a WAV buffer. Moving the
        // Vec leaves the allocation stable, and stop keeps it alive until WinMM
        // confirms cancellation. This backend holds the process output guard.
        let accepted = unsafe {
            PlaySoundW(
                wave.as_ptr().cast(),
                std::ptr::null_mut(),
                SND_ASYNC | SND_NODEFAULT | SND_MEMORY,
            )
        };
        if accepted == 0 {
            return Err("WinMM could not start the PCM buffer".into());
        }
        self.wave = Some(wave);
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        if self.wave.is_some() {
            // SAFETY: A null sound and zero flags stop this process's sound.
            let stopped = unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
            if stopped == 0 {
                return Err("WinMM could not confirm cancellation".into());
            }
            self.wave = None;
        }
        Ok(())
    }
}

impl Drop for Winmm {
    fn drop(&mut self) {
        if self.stop().is_err() {
            // WinMM might still reference the buffer. Leave it valid and keep
            // the guard locked until process exit rather than restart output.
            if let Some(wave) = self.wave.take() {
                std::mem::forget(wave);
            }
            if let Some(guard) = self.output.take() {
                std::mem::forget(guard);
            }
        }
    }
}

fn make_wave(samples: &[i16], volume: f32) -> Vec<u8> {
    let size = (samples.len() * 2) as u32;
    let mut wave = Vec::with_capacity(size as usize + 44);
    wave.extend_from_slice(b"RIFF");
    wave.extend_from_slice(&(size + 36).to_le_bytes());
    wave.extend_from_slice(b"WAVEfmt ");
    wave.extend_from_slice(&16_u32.to_le_bytes());
    wave.extend_from_slice(&1_u16.to_le_bytes()); // linear PCM
    wave.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wave.extend_from_slice(&Pcm::SAMPLE_RATE.to_le_bytes());
    wave.extend_from_slice(&(2 * Pcm::SAMPLE_RATE).to_le_bytes());
    wave.extend_from_slice(&2_u16.to_le_bytes());
    wave.extend_from_slice(&16_u16.to_le_bytes());
    wave.extend_from_slice(b"data");
    wave.extend_from_slice(&size.to_le_bytes());
    for sample in samples {
        wave.extend_from_slice(&((f32::from(*sample) * volume).round() as i16).to_le_bytes());
    }
    wave
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_encodes_pcm_header_and_scales_only_samples() {
        let wave = make_wave(&[1000, -1000], 0.25);
        assert_eq!(&wave[..12], b"RIFF\x28\0\0\0WAVE");
        assert_eq!(&wave[24..28], &16_000_u32.to_le_bytes());
        assert_eq!(&wave[36..44], b"data\x04\0\0\0");
        assert_eq!(&wave[44..], &[250, 0, 6, 255]);
    }
}
