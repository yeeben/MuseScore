//! The read-only score model for a lead sheet, written out as MusicXML.
//!
//! Muse never edits notation. A score is *built*, from a melody whose rhythm has already been
//! worked out, and then *written out* for the engraver to draw. This crate does those two
//! things and nothing else:
//!
//! 1. [`Score::from_melody`] lays a melody out in bars: it fills the gaps with rests, splits
//!    notes into tied values at bar lines and beats, and works out the key if none is given
//!    ([`estimate_key`]).
//! 2. [`Score::set_chord`] puts chord symbols above the staff.
//! 3. [`Score::to_musicxml`] writes the score as MusicXML for a reading instrument, choosing
//!    each note's spelling, accidentals, beams and triplet brackets on the way.
//! 4. [`Score::to_midi`] writes it as a MIDI file, and [`Score::melody`] gives the notes back
//!    as they sound, for playing.
//!
//! The score is kept at sounding pitch. Writing it for a transposing instrument moves the
//! notes, the key signature and the chord symbols together, only on output, so nothing is
//! ever transposed twice.
//!
//! Lengths and positions are counted in ticks of a twelfth of a beat ([`TICKS_PER_BEAT`]),
//! the same grid `muse-transcribe` quantises to. The beat is always a quarter note.
//!
//! A chord chart needs none of that: [`chart_musicxml`] writes one chord a bar over bars of
//! slashes, straight from a list of chords.
//!
//! The model is far smaller than MusicXML: one staff, one voice, one key and one time
//! signature, with notes, rests, ties, triplets and chord symbols. It has no way to read a
//! MusicXML file back in.
//!
//! # Example
//!
//! A bar of E♭ major with a chord symbol, written for piano and for the alto saxophone:
//!
//! ```
//! use muse_score::{MelodyNote, Score, ScoreSettings, TICKS_PER_BEAT};
//! use muse_theory::{Instrument, Pitch};
//!
//! // E♭, G and B♭ as quarter notes, then a rest.
//! let melody: Vec<MelodyNote> = ["Eb4", "G4", "Bb4"]
//!     .iter()
//!     .enumerate()
//!     .map(|(beat, name)| MelodyNote {
//!         tick: beat as u32 * TICKS_PER_BEAT,
//!         ticks: TICKS_PER_BEAT,
//!         pitch: name.parse::<Pitch>().unwrap(),
//!     })
//!     .collect();
//! let settings = ScoreSettings {
//!     title: "Three notes".to_string(),
//!     tempo_bpm: 132.0,
//!     swing: true,
//!     ..ScoreSettings::default()
//! };
//! let mut score = Score::from_melody(&melody, &settings);
//! assert_eq!(score.key().to_string(), "E♭ major");
//! score.set_chord(1, 1, "Ebmaj7".parse().unwrap());
//!
//! let for_piano = score.to_musicxml(Instrument::Concert);
//! assert!(for_piano.contains("<fifths>-3</fifths>"));
//! assert!(for_piano.contains("<step>E</step><alter>-1</alter><octave>4</octave>"));
//!
//! // The alto reads a major sixth higher: C major, starting on the C above.
//! let for_alto = score.to_musicxml(Instrument::AltoSax);
//! assert!(for_alto.contains("<fifths>0</fifths>"));
//! assert!(for_alto.contains("<step>C</step><octave>5</octave>"));
//! assert!(for_alto.contains("<root-step>C</root-step>"));
//! ```

pub mod chart;
pub mod key;
pub mod midi;
pub mod model;
pub mod musicxml;
mod spell;
pub mod values;

pub use chart::{chart_musicxml, ChartSettings};
pub use key::estimate_key;
pub use model::{Bar, ChordSymbol, Item, ItemKind, MelodyNote, Score, ScoreSettings, MOST_BARS};
pub use values::{notated, note_values, rest_values, value_name, Notated, TICKS_PER_BEAT};
