//! Note letters, accidentals, note names, pitch classes and pitches.
//!
//! A [`NoteName`] is how a note is written (`E♭` and `D♯` are different names). A
//! [`PitchClass`] is which of the twelve keys in an octave it is (`E♭` and `D♯` are the same
//! pitch class). A [`Pitch`] is one particular key on the piano, stored as a MIDI number.

use std::fmt;
use std::str::FromStr;

use crate::error::ParseError;

/// Semitones above C of the seven natural notes, C first.
const NATURAL_SEMITONES: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];

/// One of the seven note letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Letter {
    /// C
    C,
    /// D
    D,
    /// E
    E,
    /// F
    F,
    /// G
    G,
    /// A
    A,
    /// B
    B,
}

impl Letter {
    /// The seven letters in order, starting from C.
    pub const ALL: [Letter; 7] = [
        Letter::C,
        Letter::D,
        Letter::E,
        Letter::F,
        Letter::G,
        Letter::A,
        Letter::B,
    ];

    /// Position in the sequence C, D, E, F, G, A, B, counting from zero.
    pub fn index(self) -> u8 {
        match self {
            Letter::C => 0,
            Letter::D => 1,
            Letter::E => 2,
            Letter::F => 3,
            Letter::G => 4,
            Letter::A => 5,
            Letter::B => 6,
        }
    }

    /// Semitones above C of the natural note with this letter.
    pub fn semitones(self) -> u8 {
        NATURAL_SEMITONES[usize::from(self.index())]
    }

    /// The letter a number of letter steps away, wrapping round after B. Steps may be negative.
    pub fn stepped(self, steps: i32) -> Letter {
        let index = (i32::from(self.index()) + steps).rem_euclid(7);
        Letter::ALL[index as usize]
    }

    /// Reads a letter from a character, in either case.
    pub fn from_char(character: char) -> Option<Letter> {
        match character.to_ascii_uppercase() {
            'C' => Some(Letter::C),
            'D' => Some(Letter::D),
            'E' => Some(Letter::E),
            'F' => Some(Letter::F),
            'G' => Some(Letter::G),
            'A' => Some(Letter::A),
            'B' => Some(Letter::B),
            _ => None,
        }
    }

    /// The letter as an upper-case character.
    pub fn as_char(self) -> char {
        match self {
            Letter::C => 'C',
            Letter::D => 'D',
            Letter::E => 'E',
            Letter::F => 'F',
            Letter::G => 'G',
            Letter::A => 'A',
            Letter::B => 'B',
        }
    }
}

/// A sharp or flat sign in front of a note, from double flat to double sharp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Accidental {
    /// Two semitones lower.
    DoubleFlat,
    /// One semitone lower.
    Flat,
    /// The plain letter.
    Natural,
    /// One semitone higher.
    Sharp,
    /// Two semitones higher.
    DoubleSharp,
}

impl Accidental {
    /// How many semitones the accidental moves the note; negative for flats.
    pub fn semitones(self) -> i8 {
        match self {
            Accidental::DoubleFlat => -2,
            Accidental::Flat => -1,
            Accidental::Natural => 0,
            Accidental::Sharp => 1,
            Accidental::DoubleSharp => 2,
        }
    }

    /// The accidental that moves a note by this many semitones, if there is one.
    pub fn from_semitones(semitones: i32) -> Option<Accidental> {
        match semitones {
            -2 => Some(Accidental::DoubleFlat),
            -1 => Some(Accidental::Flat),
            0 => Some(Accidental::Natural),
            1 => Some(Accidental::Sharp),
            2 => Some(Accidental::DoubleSharp),
            _ => None,
        }
    }

    /// The printed sign: `♭`, `♯`, doubled for double accidentals, empty for a natural.
    pub fn symbol(self) -> &'static str {
        match self {
            Accidental::DoubleFlat => "♭♭",
            Accidental::Flat => "♭",
            Accidental::Natural => "",
            Accidental::Sharp => "♯",
            Accidental::DoubleSharp => "♯♯",
        }
    }
}

/// A written note without an octave: a letter and an accidental.
///
/// ```
/// use muse_theory::NoteName;
///
/// let note: NoteName = "Eb".parse().unwrap();
/// assert_eq!(note.to_string(), "E♭");
/// assert_eq!(note.pitch_class().value(), 3);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NoteName {
    /// The note letter.
    pub letter: Letter,
    /// The sharp or flat applied to the letter.
    pub accidental: Accidental,
}

impl NoteName {
    /// A note from its letter and accidental.
    pub fn new(letter: Letter, accidental: Accidental) -> NoteName {
        NoteName { letter, accidental }
    }

    /// The natural note with this letter.
    pub fn natural(letter: Letter) -> NoteName {
        NoteName::new(letter, Accidental::Natural)
    }

    /// Which of the twelve keys in an octave this note is.
    pub fn pitch_class(self) -> PitchClass {
        let semitones = i32::from(self.letter.semitones()) + i32::from(self.accidental.semitones());
        PitchClass::new(semitones)
    }

    /// Position on the line of fifths, where C is 0, G is 1, F is -1, B♭ is -2 and so on.
    ///
    /// Notes that are close together on this line belong to the same keys, which is what makes
    /// it useful for key signatures and for choosing between enharmonic spellings.
    pub fn fifths(self) -> i32 {
        let letter_position = match self.letter {
            Letter::F => -1,
            Letter::C => 0,
            Letter::G => 1,
            Letter::D => 2,
            Letter::A => 3,
            Letter::E => 4,
            Letter::B => 5,
        };
        letter_position + 7 * i32::from(self.accidental.semitones())
    }

    /// The note at a position on the line of fifths, if it needs no more than a double accidental.
    pub fn from_fifths(position: i32) -> Option<NoteName> {
        const LETTERS_BY_FIFTHS: [Letter; 7] = [
            Letter::F,
            Letter::C,
            Letter::G,
            Letter::D,
            Letter::A,
            Letter::E,
            Letter::B,
        ];
        let shifted = position + 1;
        let letter = LETTERS_BY_FIFTHS[shifted.rem_euclid(7) as usize];
        let accidental = Accidental::from_semitones(shifted.div_euclid(7))?;
        Some(NoteName::new(letter, accidental))
    }

    /// The same key written the everyday way: double accidentals, C♭, F♭, E♯ and B♯ are replaced
    /// by their plain equivalents (C♭ becomes B). Other notes are returned unchanged.
    pub fn simplified(self) -> NoteName {
        let awkward = matches!(
            (self.letter, self.accidental),
            (_, Accidental::DoubleFlat)
                | (_, Accidental::DoubleSharp)
                | (Letter::C, Accidental::Flat)
                | (Letter::F, Accidental::Flat)
                | (Letter::E, Accidental::Sharp)
                | (Letter::B, Accidental::Sharp)
        );
        if awkward {
            self.pitch_class().default_name()
        } else {
            self
        }
    }

    /// The same key with any double accidental replaced by a plain equivalent. Single
    /// accidentals, including C♭ and E♯, are kept because they can be the correct spelling.
    pub fn without_doubles(self) -> NoteName {
        match self.accidental {
            Accidental::DoubleFlat | Accidental::DoubleSharp => self.pitch_class().default_name(),
            _ => self,
        }
    }

    /// The other everyday spelling of the same key, if there is one: `D♭` for `C♯`, `C♯` for
    /// `D♭`, nothing for `D`. An awkward spelling such as `C♭` gives its plain form (`B`).
    pub fn enharmonic(self) -> Option<NoteName> {
        let pitch_class = self.pitch_class();
        let sharp = pitch_class.sharp_name();
        let flat = pitch_class.flat_name();
        if self == sharp && sharp != flat {
            Some(flat)
        } else if self == flat && sharp != flat {
            Some(sharp)
        } else if self != sharp {
            Some(pitch_class.default_name())
        } else {
            None
        }
    }

    /// The note a number of letter steps and semitones away, spelled on the right letter.
    ///
    /// Moving `E♭` by five letter steps and nine semitones gives `C`; this is how intervals and
    /// chord tones keep their correct spelling. If the result would need more than a double
    /// accidental, the everyday name of the key is used instead.
    pub fn shifted(self, steps: i32, semitones: i32) -> NoteName {
        let (letter, offset) = self.raw_shift(steps, semitones);
        match Accidental::from_semitones(offset) {
            Some(accidental) => NoteName::new(letter, accidental),
            None => {
                let target = i32::from(self.pitch_class().value()) + semitones;
                PitchClass::new(target).default_name()
            }
        }
    }

    /// The letter reached by a shift and how many semitones of accidental it would need.
    /// Used to measure how awkward a spelling is before committing to it.
    pub(crate) fn raw_shift(self, steps: i32, semitones: i32) -> (Letter, i32) {
        let letter = self.letter.stepped(steps);
        let target = (i32::from(self.pitch_class().value()) + semitones).rem_euclid(12);
        let mut offset = (target - i32::from(letter.semitones())).rem_euclid(12);
        if offset > 6 {
            offset -= 12;
        }
        (letter, offset)
    }

    /// Reads a note name from the start of some text and returns it with what follows.
    ///
    /// At most `max_accidentals` sharp or flat signs are taken, so a chord parser can try
    /// `B♭` + `7` as well as `B` + `b7`.
    pub(crate) fn parse_prefix(text: &str, max_accidentals: usize) -> Option<(NoteName, &str)> {
        let mut characters = text.char_indices();
        let (_, first) = characters.next()?;
        let letter = Letter::from_char(first)?;

        let mut offset: i32 = 0;
        let mut end = first.len_utf8();
        for (index, character) in characters.take(max_accidentals) {
            let step: i32 = match character {
                'b' | '♭' => -1,
                '#' | '♯' => 1,
                '𝄫' => -2,
                '𝄪' => 2,
                _ => break,
            };
            let mixes_sharps_and_flats = offset != 0 && offset.signum() != step.signum();
            if mixes_sharps_and_flats || (offset + step).abs() > 2 {
                break;
            }
            offset += step;
            end = index + character.len_utf8();
        }

        let accidental = Accidental::from_semitones(offset)?;
        Some((NoteName::new(letter, accidental), &text[end..]))
    }
}

impl fmt::Display for NoteName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.letter.as_char(), self.accidental.symbol())
    }
}

impl FromStr for NoteName {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<NoteName, ParseError> {
        let trimmed = text.trim();
        match NoteName::parse_prefix(trimmed, 2) {
            Some((note, "")) => Ok(note),
            _ => Err(ParseError::Note(text.to_string())),
        }
    }
}

/// One of the twelve keys in an octave, numbered from C = 0 to B = 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PitchClass(u8);

impl PitchClass {
    /// The pitch class a number of semitones above C. Any integer is accepted and wrapped.
    pub fn new(semitones: i32) -> PitchClass {
        PitchClass(semitones.rem_euclid(12) as u8)
    }

    /// Semitones above C, from 0 to 11.
    pub fn value(self) -> u8 {
        self.0
    }

    /// The pitch class a number of semitones higher (or lower, if negative).
    pub fn transposed(self, semitones: i32) -> PitchClass {
        PitchClass::new(i32::from(self.0) + semitones)
    }

    /// Semitones from this pitch class up to another, from 0 to 11.
    pub fn semitones_up_to(self, other: PitchClass) -> u8 {
        PitchClass::new(i32::from(other.0) - i32::from(self.0)).value()
    }

    /// The name used when nothing else decides the spelling: flats for the black keys, except
    /// F♯.
    pub fn default_name(self) -> NoteName {
        if self.0 == 6 {
            self.sharp_name()
        } else {
            self.flat_name()
        }
    }

    /// The name using a sharp for black keys (`C♯`), or the natural for white keys.
    pub fn sharp_name(self) -> NoteName {
        self.name_from(-1, Accidental::Sharp)
    }

    /// The name using a flat for black keys (`D♭`), or the natural for white keys.
    pub fn flat_name(self) -> NoteName {
        self.name_from(1, Accidental::Flat)
    }

    /// For a black key, borrows the letter a semitone away and applies the accidental.
    fn name_from(self, neighbour: i32, accidental: Accidental) -> NoteName {
        let natural = |value: u8| {
            Letter::ALL
                .into_iter()
                .find(|letter| letter.semitones() == value)
        };
        if let Some(letter) = natural(self.0) {
            return NoteName::natural(letter);
        }
        let neighbour_value = PitchClass::new(i32::from(self.0) + neighbour).value();
        match natural(neighbour_value) {
            Some(letter) => NoteName::new(letter, accidental),
            // Unreachable: every black key has a white key a semitone to each side.
            None => NoteName::natural(Letter::C),
        }
    }
}

/// One key on the piano, stored as a MIDI note number (0 to 127). Middle C is 60, named `C4`.
///
/// ```
/// use muse_theory::Pitch;
///
/// let pitch: Pitch = "Eb4".parse().unwrap();
/// assert_eq!(pitch.midi(), 63);
/// assert_eq!(pitch.to_string(), "E♭4");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pitch(u8);

impl Pitch {
    /// The pitch with this MIDI number, if it is in the range 0 to 127.
    pub fn new(midi: i32) -> Option<Pitch> {
        if (0..=127).contains(&midi) {
            Some(Pitch(midi as u8))
        } else {
            None
        }
    }

    /// The pitch for a note name in an octave, where `C4` is middle C. `C♭4` is the B below
    /// middle C, as written.
    pub fn from_name(name: NoteName, octave: i32) -> Option<Pitch> {
        let midi = (octave + 1) * 12
            + i32::from(name.letter.semitones())
            + i32::from(name.accidental.semitones());
        Pitch::new(midi)
    }

    /// The MIDI note number.
    pub fn midi(self) -> u8 {
        self.0
    }

    /// Which of the twelve keys in an octave this is.
    pub fn pitch_class(self) -> PitchClass {
        PitchClass::new(i32::from(self.0))
    }

    /// The octave number, where middle C starts octave 4.
    pub fn octave(self) -> i32 {
        i32::from(self.0) / 12 - 1
    }

    /// The pitch a number of semitones higher (or lower), if it stays on the keyboard.
    pub fn transposed(self, semitones: i32) -> Option<Pitch> {
        Pitch::new(i32::from(self.0) + semitones)
    }

    /// The pitch written with a particular note name, for example `D♯4` in place of `E♭4`.
    ///
    /// If the name is for a different key, the default spelling is used.
    pub fn spelled(self, name: NoteName) -> String {
        if name.pitch_class() != self.pitch_class() {
            return self.to_string();
        }
        // The octave number belongs to the letter: C♭4 is written in octave 4 although it
        // sounds as B3.
        let natural_midi = i32::from(self.0) - i32::from(name.accidental.semitones());
        let octave = natural_midi.div_euclid(12) - 1;
        format!("{name}{octave}")
    }
}

impl fmt::Display for Pitch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.pitch_class().default_name(), self.octave())
    }
}

impl FromStr for Pitch {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Pitch, ParseError> {
        let trimmed = text.trim();
        let error = || ParseError::Pitch(text.to_string());
        let (name, rest) = NoteName::parse_prefix(trimmed, 2).ok_or_else(error)?;
        let octave: i32 = rest.parse().map_err(|_| error())?;
        Pitch::from_name(name, octave).ok_or_else(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> NoteName {
        text.parse().unwrap()
    }

    #[test]
    fn parses_ascii_and_unicode_accidentals() {
        assert_eq!(note("Eb"), NoteName::new(Letter::E, Accidental::Flat));
        assert_eq!(note("E♭"), note("Eb"));
        assert_eq!(note("F#"), NoteName::new(Letter::F, Accidental::Sharp));
        assert_eq!(note("F♯"), note("F#"));
        assert_eq!(note("bb"), NoteName::new(Letter::B, Accidental::Flat));
        assert_eq!(
            note("Bbb"),
            NoteName::new(Letter::B, Accidental::DoubleFlat)
        );
        assert_eq!(
            note("c##"),
            NoteName::new(Letter::C, Accidental::DoubleSharp)
        );
        assert_eq!(note(" A "), NoteName::natural(Letter::A));
    }

    #[test]
    fn rejects_text_that_is_not_a_note() {
        for text in ["", "H", "Ebm", "C#b", "Cbbb", "7"] {
            assert!(text.parse::<NoteName>().is_err(), "{text} should not parse");
        }
    }

    #[test]
    fn displays_with_music_signs() {
        assert_eq!(note("Eb").to_string(), "E♭");
        assert_eq!(note("F#").to_string(), "F♯");
        assert_eq!(note("C").to_string(), "C");
        assert_eq!(note("Bbb").to_string(), "B♭♭");
    }

    #[test]
    fn every_pitch_class_round_trips_through_its_names() {
        for value in 0..12 {
            let pitch_class = PitchClass::new(value);
            for name in [
                pitch_class.default_name(),
                pitch_class.sharp_name(),
                pitch_class.flat_name(),
            ] {
                assert_eq!(name.pitch_class(), pitch_class);
                assert_eq!(note(&name.to_string()), name);
            }
        }
    }

    #[test]
    fn default_names_use_flats_except_f_sharp() {
        let names: Vec<String> = (0..12)
            .map(|value| PitchClass::new(value).default_name().to_string())
            .collect();
        assert_eq!(
            names,
            ["C", "D♭", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"]
        );
    }

    #[test]
    fn line_of_fifths_round_trips() {
        for position in -8..=12 {
            let name = NoteName::from_fifths(position).unwrap();
            assert_eq!(name.fifths(), position);
        }
        assert_eq!(NoteName::from_fifths(0), Some(note("C")));
        assert_eq!(NoteName::from_fifths(-3), Some(note("Eb")));
        assert_eq!(NoteName::from_fifths(6), Some(note("F#")));
        assert_eq!(NoteName::from_fifths(40), None);
    }

    #[test]
    fn simplifies_awkward_spellings_only() {
        assert_eq!(note("Cb").simplified(), note("B"));
        assert_eq!(note("Fb").simplified(), note("E"));
        assert_eq!(note("E#").simplified(), note("F"));
        assert_eq!(note("B#").simplified(), note("C"));
        assert_eq!(note("Bbb").simplified(), note("A"));
        assert_eq!(note("F#").simplified(), note("F#"));
        assert_eq!(note("Cb").without_doubles(), note("Cb"));
        assert_eq!(note("C##").without_doubles(), note("D"));
    }

    #[test]
    fn finds_the_other_everyday_spelling() {
        assert_eq!(note("C#").enharmonic(), Some(note("Db")));
        assert_eq!(note("Db").enharmonic(), Some(note("C#")));
        assert_eq!(note("D").enharmonic(), None);
        assert_eq!(note("Cb").enharmonic(), Some(note("B")));
    }

    #[test]
    fn shifting_keeps_the_right_letter() {
        assert_eq!(note("Eb").shifted(5, 9), note("C"));
        assert_eq!(note("C").shifted(1, 2), note("D"));
        assert_eq!(note("F#").shifted(2, 4), note("A#"));
        assert_eq!(note("C").shifted(-1, -1), note("B"));
        assert_eq!(note("D").shifted(2, 4), note("F#"));
    }

    #[test]
    fn pitches_parse_and_display() {
        let middle_c: Pitch = "C4".parse().unwrap();
        assert_eq!(middle_c.midi(), 60);
        assert_eq!(middle_c.octave(), 4);
        assert_eq!("Eb3".parse::<Pitch>().unwrap().midi(), 51);
        assert_eq!("F#-1".parse::<Pitch>().unwrap().midi(), 6);
        assert_eq!("A0".parse::<Pitch>().unwrap().midi(), 21);
        assert_eq!(Pitch::new(63).unwrap().to_string(), "E♭4");
        assert!("C".parse::<Pitch>().is_err());
        assert!("C99".parse::<Pitch>().is_err());
        assert!("X4".parse::<Pitch>().is_err());
    }

    #[test]
    fn spelled_pitches_take_their_octave_from_the_letter() {
        let b3 = Pitch::new(59).unwrap();
        assert_eq!(b3.spelled(note("Cb")), "C♭4");
        assert_eq!(b3.spelled(note("B")), "B3");
        let c4 = Pitch::new(60).unwrap();
        assert_eq!(c4.spelled(note("B#")), "B♯3");
        assert_eq!(c4.spelled(note("D")), "C4");
    }

    #[test]
    fn pitches_stay_on_the_keyboard() {
        assert!(Pitch::new(128).is_none());
        assert!(Pitch::new(-1).is_none());
        assert_eq!(Pitch::new(127).unwrap().transposed(1), None);
        assert_eq!(Pitch::new(60).unwrap().transposed(-12).unwrap().midi(), 48);
    }
}
