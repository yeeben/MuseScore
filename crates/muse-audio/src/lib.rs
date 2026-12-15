//! Reading a recording for Muse.
//!
//! The application only ever opens MP3 files, so that is all this crate reads. A recording is
//! turned into one channel of plain samples at the file's own sample rate, which is what the
//! note detectors and the spectrogram work from.
//!
//! It also slows a recording down without lowering its pitch, for practising along with it:
//! [`stretch::slow_down`].

pub mod stretch;

use std::fmt;
use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// A recording as one channel of samples.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Samples per second.
    pub sample_rate: u32,
    /// The sound, between -1 and 1. Stereo files are mixed down to one channel.
    pub samples: Vec<f32>,
    /// How many channels the file had before mixing down.
    pub channels: usize,
}

impl Recording {
    /// Length in seconds.
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.sample_rate.max(1))
    }
}

/// Why a recording could not be read.
#[derive(Debug)]
pub enum AudioError {
    /// The file could not be opened.
    Open(std::io::Error),
    /// The file is not an MP3, or is too damaged to read.
    NotMp3(String),
    /// The file was read but had no sound in it.
    Empty,
}

impl fmt::Display for AudioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Open(error) => write!(formatter, "the file could not be opened: {error}"),
            AudioError::NotMp3(detail) => {
                write!(formatter, "the file could not be read as an MP3 ({detail})")
            }
            AudioError::Empty => write!(formatter, "the file has no sound in it"),
        }
    }
}

impl std::error::Error for AudioError {}

/// Reads an MP3 file into one channel of samples.
///
/// Damaged frames inside the file are skipped, as a player would skip them.
pub fn read_mp3(path: &Path) -> Result<Recording, AudioError> {
    let file = File::open(path).map_err(AudioError::Open)?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    hint.with_extension("mp3");

    let not_mp3 = |error: DecodeError| AudioError::NotMp3(error.to_string());

    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(not_mp3)?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| AudioError::NotMp3("no audio track".to_string()))?;
    let track_id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or_else(|| AudioError::NotMp3("no audio settings".to_string()))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(not_mp3)?;

    let mut sample_rate = 0;
    let mut channels = 0;
    let mut samples = Vec::new();
    let mut interleaved: Vec<f32> = Vec::new();

    // A read error part-way through means the file was cut short: keep what was decoded.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(DecodeError::DecodeError(_)) => continue,
            Err(_) => break,
        };

        let packet_channels = buffer.spec().channels().count();
        if packet_channels == 0 {
            continue;
        }
        sample_rate = buffer.spec().rate();
        channels = packet_channels;

        buffer.copy_to_vec_interleaved(&mut interleaved);
        samples.extend(
            interleaved
                .chunks_exact(packet_channels)
                .map(|frame| frame.iter().sum::<f32>() / packet_channels as f32),
        );
    }

    if samples.is_empty() || sample_rate == 0 {
        return Err(AudioError::Empty);
    }
    Ok(Recording {
        sample_rate,
        samples,
        channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_file_is_reported() {
        let error = read_mp3(Path::new("/definitely/not/here.mp3")).unwrap_err();
        assert!(matches!(error, AudioError::Open(_)));
        assert!(error.to_string().contains("could not be opened"));
    }

    #[test]
    fn a_file_that_is_not_an_mp3_is_reported() {
        let path = std::env::temp_dir().join("muse-audio-not-an-mp3.mp3");
        std::fs::write(&path, b"This is a text file, not a recording.").unwrap();
        let result = read_mp3(&path);
        let _ = std::fs::remove_file(&path);
        assert!(matches!(
            result,
            Err(AudioError::NotMp3(_)) | Err(AudioError::Empty)
        ));
    }

    #[test]
    fn length_is_samples_over_rate() {
        let recording = Recording {
            sample_rate: 44_100,
            samples: vec![0.0; 22_050],
            channels: 1,
        };
        assert!((recording.seconds() - 0.5).abs() < 1e-9);
    }
}
