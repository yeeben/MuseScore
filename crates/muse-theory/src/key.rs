//! Major and minor keys: signatures, scales, and how notes are spelled in a key.

use std::fmt;
use std::str::FromStr;

use crate::chord::{Chord, Quality};
use crate::error::ParseError;
use crate::pitch::{NoteName, PitchClass};

/// Whether a key is major or minor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// A major key.
    Major,
    /// A minor key. Its scale here is the natural minor.
    Minor,
}

/// A major or minor key.
///
/// ```
/// use muse_theory::{Key, PitchClass};
///
/// let key: Key = "Eb".parse().unwrap();
/// assert_eq!(key.to_string(), "E♭ major");
/// assert_eq!(key.signature(), -3);
/// // The black key between G and A is A♭ in this key, not G♯.
/// assert_eq!(key.spell(PitchClass::new(8)).to_string(), "A♭");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    tonic: NoteName,
    mode: Mode,
}

impl Key {
    /// A key from its tonic and mode.
    pub fn new(tonic: NoteName, mode: Mode) -> Key {
        Key { tonic, mode }
    }

    /// The major key on this tonic.
    pub fn major(tonic: NoteName) -> Key {
        Key::new(tonic, Mode::Major)
    }

    /// The minor key on this tonic.
    pub fn minor(tonic: NoteName) -> Key {
        Key::new(tonic, Mode::Minor)
    }

    /// The home note of the key.
    pub fn tonic(&self) -> NoteName {
        self.tonic
    }

    /// Major or minor.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The key signature: the number of sharps, or the number of flats as a negative number.
    pub fn signature(&self) -> i32 {
        match self.mode {
            Mode::Major => self.tonic.fifths(),
            // A minor key shares the signature of the major key a minor third above it.
            Mode::Minor => self.tonic.fifths() - 3,
        }
    }

    /// The sharps or flats of the key signature, in the order they are written on the staff.
    pub fn signature_notes(&self) -> Vec<NoteName> {
        let signature = self.signature();
        // Sharps are added from F♯ upwards in fifths; flats from B♭ downwards.
        let positions: Vec<i32> = if signature >= 0 {
            (0..signature).map(|index| 6 + index).collect()
        } else {
            (0..-signature).map(|index| -2 - index).collect()
        };
        positions
            .into_iter()
            .filter_map(NoteName::from_fifths)
            .collect()
    }

    /// The seven notes of the scale, starting from the tonic.
    pub fn scale(&self) -> [NoteName; 7] {
        const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        const NATURAL_MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
        let semitones = match self.mode {
            Mode::Major => MAJOR,
            Mode::Minor => NATURAL_MINOR,
        };
        let mut notes = [self.tonic; 7];
        for (step, note) in notes.iter_mut().enumerate() {
            *note = self.tonic.shifted(step as i32, semitones[step]);
        }
        notes
    }

    /// Whether a pitch class is one of the seven scale notes.
    pub fn contains(&self, pitch_class: PitchClass) -> bool {
        self.degree_of(pitch_class).is_some()
    }

    /// The scale degree (1 to 7) of a pitch class, if it is in the scale.
    pub fn degree_of(&self, pitch_class: PitchClass) -> Option<u8> {
        self.scale()
            .iter()
            .position(|note| note.pitch_class() == pitch_class)
            .map(|index| index as u8 + 1)
    }

    /// How a pitch class is written in this key.
    ///
    /// Scale notes take their scale spelling (G♯ in E major, A♭ in E♭ major). Notes outside the
    /// scale are spelled the way they most often appear in the key: lowered second, third, sixth
    /// and seventh, and raised fourth. In C major that gives D♭, E♭, F♯, A♭ and B♭.
    pub fn spell(&self, pitch_class: PitchClass) -> NoteName {
        // On the line of fifths, those twelve spellings are the twelve positions from five
        // below the tonic to six above it.
        let centre = self.tonic.fifths();
        let wanted = i32::from(pitch_class.value());
        (centre - 5..=centre + 6)
            .find(|position| (position * 7).rem_euclid(12) == wanted)
            .and_then(NoteName::from_fifths)
            .unwrap_or_else(|| pitch_class.default_name())
    }

    /// The same key under its simpler name, when the signature would need more than six sharps
    /// or flats: A♯ major (ten sharps) becomes B♭ major (two flats).
    pub fn simplest(self) -> Key {
        let signature = self.signature();
        let respelled = if signature > 6 {
            NoteName::from_fifths(self.tonic.fifths() - 12)
        } else if signature < -6 {
            NoteName::from_fifths(self.tonic.fifths() + 12)
        } else {
            None
        };
        match respelled {
            Some(tonic) => Key::new(tonic, self.mode),
            None => self,
        }
    }

    /// The key with the same signature in the other mode: C major and A minor.
    pub fn relative(&self) -> Key {
        match self.mode {
            Mode::Major => Key::minor(self.tonic.shifted(-2, -3)),
            Mode::Minor => Key::major(self.tonic.shifted(2, 3)),
        }
    }

    /// The key with the same tonic in the other mode: C major and C minor.
    pub fn parallel(&self) -> Key {
        match self.mode {
            Mode::Major => Key::minor(self.tonic),
            Mode::Minor => Key::major(self.tonic),
        }
    }

    /// The seventh chord built on each scale degree, first degree first.
    ///
    /// In a minor key the chord on the fifth degree is given as a dominant seventh, with its
    /// raised third, because that is the chord jazz harmony uses there.
    pub fn diatonic_sevenths(&self) -> Vec<Chord> {
        let qualities = match self.mode {
            Mode::Major => [
                Quality::Major7,
                Quality::Minor7,
                Quality::Minor7,
                Quality::Major7,
                Quality::Dominant7,
                Quality::Minor7,
                Quality::HalfDiminished7,
            ],
            Mode::Minor => [
                Quality::Minor7,
                Quality::HalfDiminished7,
                Quality::Major7,
                Quality::Minor7,
                Quality::Dominant7,
                Quality::Major7,
                Quality::Dominant7,
            ],
        };
        self.scale()
            .into_iter()
            .zip(qualities)
            .map(|(root, quality)| Chord::new(root, quality))
            .collect()
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mode = match self.mode {
            Mode::Major => "major",
            Mode::Minor => "minor",
        };
        write!(f, "{} {}", self.tonic, mode)
    }
}

impl FromStr for Key {
    type Err = ParseError;

    /// Reads `Eb`, `Eb major`, `Ebmaj`, `EbM`, `Cm`, `C minor`, `Cmin` or `C-`.
    fn from_str(text: &str) -> Result<Key, ParseError> {
        let error = || ParseError::Key(text.to_string());
        let (tonic, rest) = NoteName::parse_prefix(text.trim(), 2).ok_or_else(error)?;
        let rest = rest.trim();
        // A lone capital M means major and a lone small m means minor, so check before
        // ignoring case.
        let mode = match rest {
            "" | "M" => Mode::Major,
            "m" | "-" => Mode::Minor,
            other => match other.to_lowercase().as_str() {
                "maj" | "major" => Mode::Major,
                "min" | "minor" => Mode::Minor,
                _ => return Err(error()),
            },
        };
        Ok(Key::new(tonic, mode))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        text.parse().unwrap()
    }

    fn names(notes: &[NoteName]) -> String {
        let names: Vec<String> = notes.iter().map(NoteName::to_string).collect();
        names.join(" ")
    }

    #[test]
    fn parses_the_forms_people_type() {
        assert_eq!(key("Eb").to_string(), "E♭ major");
        assert_eq!(key("E♭ major").to_string(), "E♭ major");
        assert_eq!(key("Ebmaj").to_string(), "E♭ major");
        assert_eq!(key("F#M").to_string(), "F♯ major");
        assert_eq!(key("Cm").to_string(), "C minor");
        assert_eq!(key("c minor").to_string(), "C minor");
        assert_eq!(key("C#min").to_string(), "C♯ minor");
        assert_eq!(key("Bb-").to_string(), "B♭ minor");
        assert_eq!(key("bbm").to_string(), "B♭ minor");
        for text in ["", "H", "Eb7", "C dorian"] {
            assert!(text.parse::<Key>().is_err(), "{text} should not parse");
        }
    }

    #[test]
    fn signatures_of_major_keys() {
        let expected = [
            ("C", 0),
            ("G", 1),
            ("D", 2),
            ("A", 3),
            ("E", 4),
            ("B", 5),
            ("F#", 6),
            ("F", -1),
            ("Bb", -2),
            ("Eb", -3),
            ("Ab", -4),
            ("Db", -5),
            ("Gb", -6),
        ];
        for (name, signature) in expected {
            assert_eq!(key(name).signature(), signature, "{name} major");
        }
    }

    #[test]
    fn signatures_of_minor_keys() {
        assert_eq!(key("Am").signature(), 0);
        assert_eq!(key("Em").signature(), 1);
        assert_eq!(key("Cm").signature(), -3);
        assert_eq!(key("F#m").signature(), 3);
        assert_eq!(key("Bbm").signature(), -5);
    }

    #[test]
    fn signature_notes_are_in_written_order() {
        assert_eq!(names(&key("Eb").signature_notes()), "B♭ E♭ A♭");
        assert_eq!(names(&key("A").signature_notes()), "F♯ C♯ G♯");
        assert_eq!(names(&key("C").signature_notes()), "");
        assert_eq!(names(&key("Cm").signature_notes()), "B♭ E♭ A♭");
    }

    #[test]
    fn scales_are_spelled_one_letter_each() {
        assert_eq!(names(&key("Eb").scale()), "E♭ F G A♭ B♭ C D");
        assert_eq!(names(&key("E").scale()), "E F♯ G♯ A B C♯ D♯");
        assert_eq!(names(&key("F#").scale()), "F♯ G♯ A♯ B C♯ D♯ E♯");
        assert_eq!(names(&key("Cm").scale()), "C D E♭ F G A♭ B♭");
        assert_eq!(names(&key("Gb").scale()), "G♭ A♭ B♭ C♭ D♭ E♭ F");
    }

    #[test]
    fn spells_scale_notes_by_the_key() {
        assert_eq!(key("E").spell(PitchClass::new(8)).to_string(), "G♯");
        assert_eq!(key("Eb").spell(PitchClass::new(8)).to_string(), "A♭");
        assert_eq!(key("D").spell(PitchClass::new(6)).to_string(), "F♯");
        assert_eq!(key("D").spell(PitchClass::new(1)).to_string(), "C♯");
        assert_eq!(key("Gb").spell(PitchClass::new(11)).to_string(), "C♭");
    }

    #[test]
    fn spells_notes_outside_the_scale_the_usual_way() {
        let c_major = key("C");
        let outside: Vec<String> = [1, 3, 6, 8, 10]
            .into_iter()
            .map(|value| c_major.spell(PitchClass::new(value)).to_string())
            .collect();
        assert_eq!(outside, ["D♭", "E♭", "F♯", "A♭", "B♭"]);

        // In A minor the raised notes of the harmonic and melodic minor are sharps.
        let a_minor = key("Am");
        assert_eq!(a_minor.spell(PitchClass::new(8)).to_string(), "G♯");
        assert_eq!(a_minor.spell(PitchClass::new(6)).to_string(), "F♯");
        assert_eq!(a_minor.spell(PitchClass::new(10)).to_string(), "B♭");
    }

    #[test]
    fn degrees_and_membership() {
        let e_flat = key("Eb");
        assert_eq!(e_flat.degree_of(PitchClass::new(3)), Some(1));
        assert_eq!(e_flat.degree_of(PitchClass::new(10)), Some(5));
        assert_eq!(e_flat.degree_of(PitchClass::new(4)), None);
        assert!(e_flat.contains(PitchClass::new(8)));
        assert!(!e_flat.contains(PitchClass::new(9)));
    }

    #[test]
    fn prefers_the_key_with_fewer_accidentals() {
        assert_eq!(key("A#").simplest(), key("Bb"));
        assert_eq!(key("G#").simplest(), key("Ab"));
        assert_eq!(key("D#").simplest(), key("Eb"));
        assert_eq!(key("C#").simplest(), key("Db"));
        assert_eq!(key("Fb").simplest(), key("E"));
        assert_eq!(key("A#m").simplest(), key("Bbm"));
        // Six sharps and six flats are equally simple, so both are left alone.
        assert_eq!(key("F#").simplest(), key("F#"));
        assert_eq!(key("Gb").simplest(), key("Gb"));
        assert_eq!(key("Eb").simplest(), key("Eb"));
    }

    #[test]
    fn relative_and_parallel_keys() {
        assert_eq!(key("Eb").relative(), key("Cm"));
        assert_eq!(key("Cm").relative(), key("Eb"));
        assert_eq!(key("A").relative(), key("F#m"));
        assert_eq!(key("C").parallel(), key("Cm"));
    }

    #[test]
    fn seventh_chords_on_each_degree() {
        let symbols = |key: Key| -> Vec<String> {
            key.diatonic_sevenths()
                .iter()
                .map(Chord::to_string)
                .collect()
        };
        assert_eq!(
            symbols(key("Eb")),
            ["E♭maj7", "Fm7", "Gm7", "A♭maj7", "B♭7", "Cm7", "Dm7♭5"]
        );
        assert_eq!(
            symbols(key("Cm")),
            ["Cm7", "Dm7♭5", "E♭maj7", "Fm7", "G7", "A♭maj7", "B♭7"]
        );
    }
}
