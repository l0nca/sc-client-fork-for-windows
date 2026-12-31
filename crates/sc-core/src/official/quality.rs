use serde::{Deserialize, Serialize};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamQuality {
    #[default]
    Standard,
    High,
}

impl StreamQuality {
    pub fn from_preference(value: &str) -> Self {
        match value {
            "high" => Self::High,
            _ => Self::Standard,
        }
    }

    pub const fn preference(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::High => "high",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioCodec {
    Aac,
    Mp3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct AudioFormat {
    pub codec: Option<AudioCodec>,
    pub bitrate_kbps: Option<u16>,
    pub high_quality: bool,
}

impl AudioFormat {
    pub(super) const fn aac(bitrate_kbps: u16, high_quality: bool) -> Self {
        Self {
            codec: Some(AudioCodec::Aac),
            bitrate_kbps: Some(bitrate_kbps),
            high_quality,
        }
    }

    pub(super) fn from_transcoding(mime: &str, preset: &str, tier: &str) -> Self {
        let codec = if mime.contains("mp4") || mime.contains("aac") || preset.starts_with("aac_") {
            Some(AudioCodec::Aac)
        } else if mime.contains("mpeg") || preset.starts_with("mp3_") {
            Some(AudioCodec::Mp3)
        } else {
            None
        };
        // A preset like aac_160k names a nominal bitrate. Older presets such
        // as aac_0_1 do not specify a bitrate.
        let bitrate_kbps = preset
            .split('_')
            .filter_map(|part| part.strip_suffix('k')?.parse::<u16>().ok())
            .find(|bitrate| (32..=640).contains(bitrate));
        Self {
            codec,
            bitrate_kbps,
            high_quality: tier == "hq"
                || (codec == Some(AudioCodec::Aac) && bitrate_kbps.is_some_and(|rate| rate >= 256)),
        }
    }

    pub(super) fn priority(self, requested: StreamQuality) -> (bool, u8, Reverse<u16>) {
        let mismatched = self.high_quality != (requested == StreamQuality::High);
        let codec = match self.codec {
            Some(AudioCodec::Aac) => 0,
            Some(AudioCodec::Mp3) => 1,
            None => 2,
        };
        (mismatched, codec, Reverse(self.bitrate_kbps.unwrap_or(0)))
    }
}

#[derive(Serialize)]
pub struct ResolvedStream {
    pub url: String,
    pub format: AudioFormat,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bitrate_explicitly_named_by_the_preset_is_reported() {
        let format = AudioFormat::from_transcoding("audio/mp4", "aac_0_1", "hq");
        assert_eq!(format.bitrate_kbps, None);
        assert!(format.high_quality);
        assert_eq!(
            AudioFormat::from_transcoding("audio/mp4", "aac_256k", "sq"),
            AudioFormat::aac(256, true)
        );
    }
}
