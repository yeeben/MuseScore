//! Reading a recording: the chord of each bar, and the notes of a single line.
//!
//! **Chords.** [`find_chords`] takes a spectrogram from `muse-analysis` and answers with the
//! bars of the recording and the likely chord of each. It works for any recording whose
//! harmony can be heard, because it never follows individual notes; see [`chords`].
//!
//! **Notes.** For one instrument that sounds one note at a time, such as the alto saxophone:
//!
//! 1. [`track_pitch`] follows the pitch through the recording, 100 times a second.
//! 2. [`find_notes`] turns that curve into notes, coping with vibrato, scoops and tonguing.
//! 3. [`find_rhythm`] finds the beat and each note's place and value.
//! 4. [`midi_file`] writes the notes as a MIDI file, so that the result can be listened to.
//!
//! Times are in seconds.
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
pub mod chords;
pub mod midi;
pub mod notes;
pub mod pitch;
pub mod rhythm;
pub mod testing;

pub use beat::Beats;
pub use chords::{
    find_chords, find_onsets, Alternative, BarChord, ChordChart, ChordSettings, Onset,
};
pub use midi::{midi_file, score_midi_file};
pub use notes::{estimate_tuning, find_notes, DetectedNote, NoteSettings, Transcription};
pub use pitch::{track_pitch, PitchFrame, PitchSettings, PitchTrack};
pub use rhythm::{
    beat_label, find_rhythm, value_label, value_name, written_values, Feel, Placed, Rhythm,
    RhythmSettings, TICKS_PER_BEAT,
};
