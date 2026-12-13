//! The error returned when text cannot be read as a note, pitch, chord, key or instrument.

use std::fmt;

/// Why a piece of text could not be parsed.
///
/// Each variant carries the text that was rejected, so a message can show it back to the person
/// who typed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// Not a note name such as `Eb` or `F#`.
    Note(String),
    /// Not a pitch such as `C4` or `Eb3`.
    Pitch(String),
    /// Not a chord symbol such as `Ebmaj7` or `F#m7b5/A`.
    Chord(String),
    /// Not a key such as `Eb`, `Eb major` or `Cm`.
    Key(String),
    /// Not one of the instruments Muse can write a score for.
    Instrument(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Note(text) => {
                write!(f, "'{text}' is not a note name (try Eb, F# or C)")
            }
            ParseError::Pitch(text) => {
                write!(f, "'{text}' is not a pitch (try C4 or Eb3)")
            }
            ParseError::Chord(text) => {
                write!(
                    f,
                    "'{text}' is not a chord symbol (try Ebmaj7, Cm7 or F#m7b5/A)"
                )
            }
            ParseError::Key(text) => {
                write!(f, "'{text}' is not a key (try Eb, 'Eb major' or Cm)")
            }
            ParseError::Instrument(text) => write!(
                f,
                "'{text}' is not an instrument (try concert, alto, tenor, bflat or baritone)"
            ),
        }
    }
}

impl std::error::Error for ParseError {}
