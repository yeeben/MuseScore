//! Finding the notes in a recording of one instrument.
//!
//! So far this covers the alto saxophone, which sounds one note at a time:
//!
//! 1. [`track_pitch`] follows the pitch through the recording, 100 times a second.
//! 2. [`find_notes`] turns that curve into notes, coping with vibrato, scoops and tonguing.
//! 3. [`midi_file`] writes the notes as a MIDI file, so that the result can be listened to.
//!
//! Times are in seconds. Working out the beat, and from it the rhythm on the page, is a later
//! stage and is not in this crate yet. Nor is the piano, which needs a trained model.
//!
//! # Example
//!
//! ```
//! use muse_transcribe::testing::{render, SaxLike, SynthNote};
//! use muse_transcribe::{find_notes, track_pitch, NoteSettings, PitchSettings};
//!
//! // Half a second of a saxophone-like tone on the A above middle C.
//! let rate = 44_100;
//! let sound = render(&[SynthNote::new(0.1, 0.5, 69.0)], 0.8, &SaxLike::plain(rate));
//!
//! let curve = track_pitch(&sound, rate, &PitchSettings::alto_sax());
//! let found = find_notes(&curve, &NoteSettings::alto_sax());
//!
//! assert_eq!(found.notes.len(), 1);
//! assert_eq!(found.notes[0].pitch.to_string(), "A4");
//! ```

pub mod beat;
pub mod midi;
pub mod notes;
pub mod pitch;
pub mod rhythm;
pub mod testing;

pub use beat::Beats;
pub use midi::{midi_file, score_midi_file};
pub use notes::{estimate_tuning, find_notes, DetectedNote, NoteSettings, Transcription};
pub use pitch::{track_pitch, PitchFrame, PitchSettings, PitchTrack};
pub use rhythm::{
    beat_label, find_rhythm, value_label, value_name, written_values, Feel, Placed, Rhythm,
    RhythmSettings, TICKS_PER_BEAT,
};
