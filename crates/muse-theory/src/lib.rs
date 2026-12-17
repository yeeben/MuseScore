//! Music theory for Muse: pitches, intervals, keys and chords, and the things the
//! application does with them.
//!
//! - **Name a chord** from the keys pressed: [`identify()`].
//! - **Show a chord** on the keyboard, in several voicings: [`voice`].
//! - **Rewrite** keys and chord symbols for a transposing instrument: [`Instrument`].
//! - **Suggest** what chord could come next, and why: [`suggest()`].
//! - **Choose notes** for a melodic line over each chord, and why: [`melody`].
//! - **Back a progression** with bass, chords and drums, to practise over: [`backing`].
//!
//! The crate has no dependencies and does no input or output, so everything in it can be tried
//! from a test or from the `muse` command-line tool.
//!
//! # Examples
//!
//! Naming the chord that a set of notes makes. The lowest note decides which reading comes
//! first:
//!
//! ```
//! use muse_theory::{identify, Pitch};
//!
//! let notes: Vec<Pitch> = ["C3", "E3", "G3", "A3"]
//!     .iter()
//!     .map(|name| name.parse().unwrap())
//!     .collect();
//! let readings = identify(&notes, None);
//! assert_eq!(readings[0].chord.to_string(), "C6");
//! assert_eq!(readings[1].chord.to_string(), "Am7/C");
//! ```
//!
//! Rewriting a progression that sounds in E♭ major for the alto saxophone:
//!
//! ```
//! use muse_theory::{Chord, Instrument, Key};
//!
//! let sounding_key: Key = "Eb".parse().unwrap();
//! let written_key = Instrument::AltoSax.written_key(&sounding_key);
//! assert_eq!(written_key.to_string(), "C major");
//!
//! let written: Vec<String> = ["Ebmaj7", "Cm7", "Fm7", "Bb7"]
//!     .iter()
//!     .map(|symbol| symbol.parse::<Chord>().unwrap())
//!     .map(|chord| Instrument::AltoSax.written_chord(&chord, Some(&written_key)).to_string())
//!     .collect();
//! assert_eq!(written, ["Cmaj7", "Am7", "Dm7", "G7"]);
//! ```
//!
//! Asking what could follow a ii chord, and laying the answer out as a rootless voicing:
//!
//! ```
//! use muse_theory::{suggest, voice, Chord, Key, VoicingKind};
//!
//! let key: Key = "C".parse().unwrap();
//! let so_far: Vec<Chord> = vec!["Dm7".parse().unwrap()];
//! let best = &suggest(&key, &so_far)[0];
//! assert_eq!(best.chord.to_string(), "G7");
//! assert_eq!(best.numeral, "V7");
//!
//! let voicing = voice(&best.chord, VoicingKind::RootlessA).unwrap();
//! let keys: Vec<String> = voicing.left.iter().map(|note| note.pitch.to_string()).collect();
//! assert_eq!(keys, ["B3", "E4", "F4", "A4"]);
//! ```

pub mod backing;
pub mod chord;
pub mod error;
pub mod guitar;
pub mod identify;
pub mod interval;
pub mod key;
pub mod melody;
pub mod pitch;
pub mod roman;
pub mod suggest;
pub mod transpose;
pub mod voicing;

pub use chord::{spell_root, Chord, ChordTone, Degree, Family, FormulaTone, Quality};
pub use error::ParseError;
pub use guitar::{guitar_shapes, progression_shapes, GuitarShape};
pub use identify::{identify, Identification};
pub use interval::{Interval, IntervalQuality};
pub use key::{Key, Mode};
pub use melody::{note_choices, progression_choices, NoteChoices, NoteRole, ScaleKind};
pub use pitch::{Accidental, Letter, NoteName, Pitch, PitchClass};
pub use roman::roman_numeral;
pub use suggest::{suggest, Suggestion};
pub use transpose::{convert_chord, convert_key, Instrument};
pub use voicing::{voice, VoicedNote, Voicing, VoicingError, VoicingKind};
