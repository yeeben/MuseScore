//! The piano that every screen plays: notes rendered from a SoundFont of a real piano.
//!
//! The SoundFont is the FreePats "Upright Piano KW", recordings of a Kawai upright piano
//! published under CC0 (public domain); its readme and licence sit beside it in
//! `app/src-tauri/sounds`. [`rustysynth`] plays it.
//!
//! The web view still does the playing, because it owns the clock that every screen's playback
//! keeps time by. What it gets from here is the sound of one key: [`Piano::note`] renders a key
//! held for [`HOLD_SECONDS`] and then let go, as a WAV file, which the web view decodes once,
//! keeps, and plays as often as it likes, cutting it short with the damper when the note is
//! shorter.

use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

/// The SoundFont's file name, in `app/src-tauri/sounds` and in the bundle's resources.
pub const SOUND_FONT: &str = "UprightPianoKW-20220221.sf2";

/// Samples a second in the rendered notes.
pub const SAMPLE_RATE: u32 = 44_100;

/// How long a rendered key is held before it is let go. A note longer than this ends when its
/// sound does; by then a piano note has mostly died away.
pub const HOLD_SECONDS: f32 = 5.0;

/// How much is rendered after the key is let go, for the damper's own release.
pub const RELEASE_SECONDS: f32 = 0.5;

/// Why a note could not be rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PianoError {
    /// The SoundFont file could not be found or read.
    Missing(String),
    /// The file was read but is not a SoundFont rustysynth can play.
    Unreadable(String),
    /// The key is not one of a piano's 88.
    NotAKey(u8),
}

impl fmt::Display for PianoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PianoError::Missing(why) => write!(f, "the piano's sounds could not be found: {why}"),
            PianoError::Unreadable(why) => write!(f, "the piano's sounds could not be read: {why}"),
            PianoError::NotAKey(midi) => write!(f, "MIDI note {midi} is not a key on a piano"),
        }
    }
}

impl std::error::Error for PianoError {}

/// A loaded SoundFont, ready to render keys.
pub struct Piano {
    font: Arc<SoundFont>,
}

impl Piano {
    /// Loads the SoundFont at `path`.
    ///
    /// # Errors
    ///
    /// [`PianoError::Missing`] if the file cannot be opened, [`PianoError::Unreadable`] if it
    /// is not a SoundFont.
    pub fn load(path: &Path) -> Result<Piano, PianoError> {
        let file = File::open(path)
            .map_err(|error| PianoError::Missing(format!("{}: {error}", path.display())))?;
        let font = SoundFont::new(&mut BufReader::new(file))
            .map_err(|error| PianoError::Unreadable(format!("{}: {error}", path.display())))?;
        Ok(Piano {
            font: Arc::new(font),
        })
    }

    /// The sound of one key, `midi` (21 to 108), struck at `velocity` (1 to 127), held for
    /// [`HOLD_SECONDS`] and let go: a 16-bit stereo WAV file at [`SAMPLE_RATE`]. Silence at
    /// the end is cut off.
    ///
    /// # Errors
    ///
    /// [`PianoError::NotAKey`] for a note outside the piano's range.
    pub fn note(&self, midi: u8, velocity: u8) -> Result<Vec<u8>, PianoError> {
        if !(21..=108).contains(&midi) {
            return Err(PianoError::NotAKey(midi));
        }
        let mut settings = SynthesizerSettings::new(SAMPLE_RATE as i32);
        // The web view adds its own room, shared by every note.
        settings.enable_reverb_and_chorus = false;
        let mut synth = Synthesizer::new(&self.font, &settings)
            .map_err(|error| PianoError::Unreadable(error.to_string()))?;

        let held = (HOLD_SECONDS * SAMPLE_RATE as f32) as usize;
        let released = (RELEASE_SECONDS * SAMPLE_RATE as f32) as usize;
        let mut left = vec![0.0f32; held + released];
        let mut right = vec![0.0f32; held + released];
        synth.note_on(0, i32::from(midi), i32::from(velocity.clamp(1, 127)));
        synth.render(&mut left[..held], &mut right[..held]);
        synth.note_off(0, i32::from(midi));
        synth.render(&mut left[held..], &mut right[held..]);

        // Cut the silence the release leaves at the end.
        let quiet = 1.0 / 32768.0;
        let length = left
            .iter()
            .zip(&right)
            .rposition(|(l, r)| l.abs() > quiet || r.abs() > quiet)
            .map_or(0, |last| last + 1);
        Ok(wav(&left[..length], &right[..length]))
    }
}

/// Two channels of samples as a 16-bit stereo WAV file at [`SAMPLE_RATE`].
fn wav(left: &[f32], right: &[f32]) -> Vec<u8> {
    let data = (left.len() * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // whole-number samples
    bytes.extend_from_slice(&2u16.to_le_bytes()); // two channels
    bytes.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    bytes.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes()); // bytes a second
    bytes.extend_from_slice(&4u16.to_le_bytes()); // bytes a frame
    bytes.extend_from_slice(&16u16.to_le_bytes()); // bits a sample
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for (l, r) in left.iter().zip(right) {
        for sample in [l, r] {
            let whole = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            bytes.extend_from_slice(&whole.to_le_bytes());
        }
    }
    bytes
}

/// The piano as the application keeps it: loaded the first time a note is asked for, from the
/// first of a list of places where the SoundFont may be.
#[derive(Default)]
pub struct PianoState {
    loaded: Mutex<Option<Arc<Piano>>>,
}

impl PianoState {
    /// The piano, loading it from the first of `places` that holds [`SOUND_FONT`] if it is not
    /// loaded yet.
    ///
    /// # Errors
    ///
    /// As [`Piano::load`]; [`PianoError::Missing`] if no place holds the file.
    pub fn piano(&self, places: &[PathBuf]) -> Result<Arc<Piano>, PianoError> {
        let mut loaded = self
            .loaded
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(piano) = loaded.as_ref() {
            return Ok(Arc::clone(piano));
        }
        let path = places
            .iter()
            .map(|place| place.join(SOUND_FONT))
            .find(|path| path.is_file())
            .ok_or_else(|| PianoError::Missing(format!("{SOUND_FONT} is in none of {places:?}")))?;
        let piano = Arc::new(Piano::load(&path)?);
        *loaded = Some(Arc::clone(&piano));
        Ok(piano)
    }
}

/// Where the SoundFont is while working on the code: beside this crate's sources.
pub fn source_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piano() -> Arc<Piano> {
        PianoState::default()
            .piano(&[source_folder()])
            .expect("the SoundFont should load")
    }

    fn samples(wav: &[u8]) -> Vec<i16> {
        wav[44..]
            .chunks(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect()
    }

    #[test]
    fn a_key_is_rendered_as_a_stereo_wav_that_sounds_and_then_dies_away() {
        let wav = piano().note(60, 90).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            SAMPLE_RATE
        );
        let data = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
        assert_eq!(wav.len(), 44 + data);

        let samples = samples(&wav);
        let seconds = samples.len() as f32 / 2.0 / SAMPLE_RATE as f32;
        assert!(
            seconds > HOLD_SECONDS && seconds <= HOLD_SECONDS + RELEASE_SECONDS,
            "{seconds}"
        );
        let loudest = |from: f32, to: f32| {
            let range =
                (from * SAMPLE_RATE as f32) as usize * 2..(to * SAMPLE_RATE as f32) as usize * 2;
            samples[range]
                .iter()
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap()
        };
        let strike = loudest(0.0, 0.3);
        assert!(strike > 3000, "the strike is heard: {strike}");
        assert!(
            loudest(4.5, 5.0) < strike / 2,
            "the note dies away while it is held"
        );
    }

    #[test]
    fn a_harder_strike_is_louder() {
        let piano = piano();
        let peak = |velocity| {
            samples(&piano.note(52, velocity).unwrap())
                .iter()
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap()
        };
        assert!(peak(110) > peak(40));
    }

    #[test]
    fn notes_off_the_keyboard_and_a_missing_font_are_refused() {
        assert_eq!(piano().note(20, 90).err(), Some(PianoError::NotAKey(20)));
        assert_eq!(piano().note(109, 90).err(), Some(PianoError::NotAKey(109)));
        let nowhere = PianoState::default().piano(&[PathBuf::from("/no/such/folder")]);
        assert!(matches!(nowhere, Err(PianoError::Missing(_))));
    }
}
