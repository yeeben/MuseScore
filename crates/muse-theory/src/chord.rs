//! Chords: the table of chord qualities, chord symbols, and the notes of a chord.

use std::fmt;
use std::str::FromStr;

use crate::error::ParseError;
use crate::key::Key;
use crate::pitch::{NoteName, PitchClass};

/// A chord tone named by its distance from the root: the root itself, the ♭3, the ♯11.
///
/// The number counts scale steps from the root (1, 3, 5, 7, 9, 11, 13 and occasionally 2, 4
/// or 6). The alteration lowers or raises it relative to the major scale, so `7` is a major
/// seventh and `♭7` is the minor seventh found in dominant and minor chords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Degree {
    number: u8,
    alteration: i8,
}

impl Degree {
    /// The root of a chord.
    pub const ROOT: Degree = Degree::new(1, 0);

    /// A degree from its number and its alteration in semitones (-1 for flat, 1 for sharp).
    /// A number of zero is read as the root.
    pub const fn new(number: u8, alteration: i8) -> Degree {
        let number = if number == 0 { 1 } else { number };
        Degree { number, alteration }
    }

    /// The step number: 1 for the root, 3 for a third, 13 for a thirteenth.
    pub fn number(self) -> u8 {
        self.number
    }

    /// Semitones of alteration relative to the major scale; negative means flattened.
    pub fn alteration(self) -> i8 {
        self.alteration
    }

    /// Whether this is the root.
    pub fn is_root(self) -> bool {
        self.number == 1 && self.alteration == 0
    }

    /// Letter steps above the root.
    pub fn steps(self) -> i32 {
        i32::from(self.number) - 1
    }

    /// Semitones above the root. Ninths, elevenths and thirteenths are more than an octave.
    pub fn semitones(self) -> i32 {
        const MAJOR_SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let index = usize::from(self.number - 1);
        MAJOR_SCALE[index % 7] + 12 * (index / 7) as i32 + i32::from(self.alteration)
    }

    /// The short label musicians use: `R`, `♭3`, `5`, `♭7`, `♯11`.
    pub fn label(self) -> String {
        if self.is_root() {
            return "R".to_string();
        }
        let sign = match self.alteration {
            -2 => "♭♭",
            -1 => "♭",
            1 => "♯",
            2 => "♯♯",
            _ => "",
        };
        format!("{sign}{}", self.number)
    }
}

impl fmt::Display for Degree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

/// One tone in a chord quality's recipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormulaTone {
    /// Which tone it is.
    pub degree: Degree,
    /// Whether players routinely leave it out, as they do the fifth of a seventh chord. A chord
    /// is still recognised when its optional tones are missing.
    pub optional: bool,
}

/// One note of a particular chord: which tone it is and how it is spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordTone {
    /// Which tone of the chord this is.
    pub degree: Degree,
    /// The note, spelled from the root by letter.
    pub note: NoteName,
}

/// The broad kind of sound a chord has, which decides how it behaves in a progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Major third, and a major seventh or sixth if there is one: restful.
    Major,
    /// Minor third with a perfect fifth.
    Minor,
    /// Major third (or a suspended fourth) with a minor seventh: wants to resolve.
    Dominant,
    /// Minor seventh with a flattened fifth.
    HalfDiminished,
    /// Stacked minor thirds.
    Diminished,
    /// Major third with a raised fifth and no seventh.
    Augmented,
    /// The third replaced by a second or fourth, with no seventh.
    Suspended,
}

/// A chord quality: everything in a chord symbol apart from the root and the bass note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quality {
    /// Major triad, written with no suffix.
    Major,
    /// Minor triad, `m`.
    Minor,
    /// Diminished triad, `dim`.
    Diminished,
    /// Augmented triad, `aug`.
    Augmented,
    /// Suspended second, `sus2`.
    Sus2,
    /// Suspended fourth, `sus4`.
    Sus4,
    /// Major sixth, `6`.
    Sixth,
    /// Minor sixth, `m6`.
    MinorSixth,
    /// Six-nine, `6/9`.
    SixNine,
    /// Dominant seventh, `7`.
    Dominant7,
    /// Major seventh, `maj7`.
    Major7,
    /// Minor seventh, `m7`.
    Minor7,
    /// Half-diminished seventh, `m7♭5`.
    HalfDiminished7,
    /// Diminished seventh, `dim7`.
    Diminished7,
    /// Minor chord with a major seventh, `mMaj7`.
    MinorMajor7,
    /// Dominant seventh with a suspended fourth, `7sus4`.
    Dominant7Sus4,
    /// Dominant seventh with a raised fifth, `7♯5`.
    Dominant7Sharp5,
    /// Dominant seventh with a flattened fifth, `7♭5`.
    Dominant7Flat5,
    /// Dominant ninth, `9`.
    Dominant9,
    /// Major ninth, `maj9`.
    Major9,
    /// Minor ninth, `m9`.
    Minor9,
    /// Dominant ninth with a suspended fourth, `9sus4`.
    Dominant9Sus4,
    /// Dominant eleventh, `11`.
    Dominant11,
    /// Minor eleventh, `m11`.
    Minor11,
    /// Dominant thirteenth, `13`.
    Dominant13,
    /// Major thirteenth, `maj13`.
    Major13,
    /// Minor thirteenth, `m13`.
    Minor13,
    /// Dominant seventh with a flattened ninth, `7♭9`.
    Dominant7Flat9,
    /// Dominant seventh with a raised ninth, `7♯9`.
    Dominant7Sharp9,
    /// Dominant seventh with a raised eleventh, `7♯11`.
    Dominant7Sharp11,
    /// Dominant seventh with a flattened thirteenth, `7♭13`.
    Dominant7Flat13,
    /// The usual "altered" dominant, `7♯9♭13`. `7alt` is read as this chord.
    Dominant7Sharp9Flat13,
    /// Dominant seventh with flattened ninth and thirteenth, `7♭9♭13`.
    Dominant7Flat9Flat13,
    /// Dominant thirteenth with a flattened ninth, `13♭9`.
    Dominant13Flat9,
    /// Major triad with an added ninth, `add9`.
    Add9,
    /// Minor triad with an added ninth, `m(add9)`.
    MinorAdd9,
    /// Major seventh with a raised eleventh, `maj7♯11`.
    Major7Sharp11,
}

/// The fixed facts about one quality.
struct Spec {
    /// How the quality is printed after the root.
    suffix: &'static str,
    /// Typed forms that mean this quality, after [`normalize_suffix`].
    aliases: &'static [&'static str],
    /// The tones as (number, alteration, optional).
    tones: &'static [(u8, i8, bool)],
    family: Family,
    /// How unusual the chord is; plainer chords are preferred when naming a set of notes.
    complexity: u8,
}

const REQUIRED: bool = false;
const OPTIONAL: bool = true;

impl Quality {
    /// Every quality, simplest first.
    pub const ALL: &'static [Quality] = &[
        Quality::Major,
        Quality::Minor,
        Quality::Diminished,
        Quality::Augmented,
        Quality::Sus2,
        Quality::Sus4,
        Quality::Sixth,
        Quality::MinorSixth,
        Quality::SixNine,
        Quality::Dominant7,
        Quality::Major7,
        Quality::Minor7,
        Quality::HalfDiminished7,
        Quality::Diminished7,
        Quality::MinorMajor7,
        Quality::Dominant7Sus4,
        Quality::Dominant7Sharp5,
        Quality::Dominant7Flat5,
        Quality::Dominant9,
        Quality::Major9,
        Quality::Minor9,
        Quality::Dominant9Sus4,
        Quality::Dominant11,
        Quality::Minor11,
        Quality::Dominant13,
        Quality::Major13,
        Quality::Minor13,
        Quality::Dominant7Flat9,
        Quality::Dominant7Sharp9,
        Quality::Dominant7Sharp11,
        Quality::Dominant7Flat13,
        Quality::Dominant7Sharp9Flat13,
        Quality::Dominant7Flat9Flat13,
        Quality::Dominant13Flat9,
        Quality::Add9,
        Quality::MinorAdd9,
        Quality::Major7Sharp11,
    ];

    fn spec(self) -> Spec {
        match self {
            Quality::Major => Spec {
                suffix: "",
                aliases: &["", "maj"],
                tones: &[(1, 0, REQUIRED), (3, 0, REQUIRED), (5, 0, REQUIRED)],
                family: Family::Major,
                complexity: 0,
            },
            Quality::Minor => Spec {
                suffix: "m",
                aliases: &["m"],
                tones: &[(1, 0, REQUIRED), (3, -1, REQUIRED), (5, 0, REQUIRED)],
                family: Family::Minor,
                complexity: 0,
            },
            Quality::Diminished => Spec {
                suffix: "dim",
                aliases: &["dim", "o"],
                tones: &[(1, 0, REQUIRED), (3, -1, REQUIRED), (5, -1, REQUIRED)],
                family: Family::Diminished,
                complexity: 1,
            },
            Quality::Augmented => Spec {
                suffix: "aug",
                aliases: &["aug"],
                tones: &[(1, 0, REQUIRED), (3, 0, REQUIRED), (5, 1, REQUIRED)],
                family: Family::Augmented,
                complexity: 1,
            },
            Quality::Sus2 => Spec {
                suffix: "sus2",
                aliases: &["sus2"],
                tones: &[(1, 0, REQUIRED), (2, 0, REQUIRED), (5, 0, REQUIRED)],
                family: Family::Suspended,
                complexity: 1,
            },
            Quality::Sus4 => Spec {
                suffix: "sus4",
                aliases: &["sus4", "sus"],
                tones: &[(1, 0, REQUIRED), (4, 0, REQUIRED), (5, 0, REQUIRED)],
                family: Family::Suspended,
                complexity: 1,
            },
            Quality::Sixth => Spec {
                suffix: "6",
                aliases: &["6", "maj6"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, REQUIRED),
                    (6, 0, REQUIRED),
                ],
                family: Family::Major,
                complexity: 2,
            },
            Quality::MinorSixth => Spec {
                suffix: "m6",
                aliases: &["m6"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, REQUIRED),
                    (6, 0, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 2,
            },
            Quality::SixNine => Spec {
                suffix: "6/9",
                aliases: &["6/9", "69"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (6, 0, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Major,
                complexity: 4,
            },
            Quality::Dominant7 => Spec {
                suffix: "7",
                aliases: &["7", "dom7", "dom"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 2,
            },
            Quality::Major7 => Spec {
                suffix: "maj7",
                aliases: &["maj7", "ma7"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, 0, REQUIRED),
                ],
                family: Family::Major,
                complexity: 2,
            },
            Quality::Minor7 => Spec {
                suffix: "m7",
                aliases: &["m7", "mi7"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 2,
            },
            Quality::HalfDiminished7 => Spec {
                suffix: "m7♭5",
                aliases: &["m7b5", "m7-5"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, -1, REQUIRED),
                    (7, -1, REQUIRED),
                ],
                family: Family::HalfDiminished,
                complexity: 3,
            },
            Quality::Diminished7 => Spec {
                suffix: "dim7",
                aliases: &["dim7", "o7"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, -1, REQUIRED),
                    (7, -2, REQUIRED),
                ],
                family: Family::Diminished,
                complexity: 3,
            },
            Quality::MinorMajor7 => Spec {
                suffix: "mMaj7",
                aliases: &["mmaj7"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, 0, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 3,
            },
            Quality::Dominant7Sus4 => Spec {
                suffix: "7sus4",
                aliases: &["7sus4", "7sus"],
                tones: &[
                    (1, 0, REQUIRED),
                    (4, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 3,
            },
            Quality::Dominant7Sharp5 => Spec {
                suffix: "7♯5",
                aliases: &["7#5", "aug7", "7aug", "7+", "7+5"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 1, REQUIRED),
                    (7, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 5,
            },
            Quality::Dominant7Flat5 => Spec {
                suffix: "7♭5",
                aliases: &["7b5", "7-5"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, -1, REQUIRED),
                    (7, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 5,
            },
            Quality::Dominant9 => Spec {
                suffix: "9",
                aliases: &["9", "dom9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 4,
            },
            Quality::Major9 => Spec {
                suffix: "maj9",
                aliases: &["maj9", "ma9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, 0, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Major,
                complexity: 4,
            },
            Quality::Minor9 => Spec {
                suffix: "m9",
                aliases: &["m9", "mi9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 4,
            },
            Quality::Dominant9Sus4 => Spec {
                suffix: "9sus4",
                aliases: &["9sus4", "9sus"],
                tones: &[
                    (1, 0, REQUIRED),
                    (4, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 5,
            },
            Quality::Dominant11 => Spec {
                suffix: "11",
                aliases: &["11"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, REQUIRED),
                    (11, 0, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 6,
            },
            Quality::Minor11 => Spec {
                suffix: "m11",
                aliases: &["m11", "mi11"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, OPTIONAL),
                    (11, 0, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 5,
            },
            Quality::Dominant13 => Spec {
                suffix: "13",
                aliases: &["13"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, OPTIONAL),
                    (13, 0, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 5,
            },
            Quality::Major13 => Spec {
                suffix: "maj13",
                aliases: &["maj13", "ma13"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, 0, REQUIRED),
                    (9, 0, OPTIONAL),
                    (13, 0, REQUIRED),
                ],
                family: Family::Major,
                complexity: 5,
            },
            Quality::Minor13 => Spec {
                suffix: "m13",
                aliases: &["m13", "mi13"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, OPTIONAL),
                    (13, 0, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 5,
            },
            Quality::Dominant7Flat9 => Spec {
                suffix: "7♭9",
                aliases: &["7b9", "7-9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 6,
            },
            Quality::Dominant7Sharp9 => Spec {
                suffix: "7♯9",
                aliases: &["7#9", "7+9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 6,
            },
            Quality::Dominant7Sharp11 => Spec {
                suffix: "7♯11",
                aliases: &["7#11", "7+11", "9#11"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, OPTIONAL),
                    (11, 1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 6,
            },
            Quality::Dominant7Flat13 => Spec {
                suffix: "7♭13",
                aliases: &["7b13", "7-13"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, 0, OPTIONAL),
                    (13, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 6,
            },
            Quality::Dominant7Sharp9Flat13 => Spec {
                suffix: "7♯9♭13",
                aliases: &["7#9b13", "7b13#9", "7alt", "alt", "7#9#5", "7#5#9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (7, -1, REQUIRED),
                    (9, 1, REQUIRED),
                    (13, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 7,
            },
            Quality::Dominant7Flat9Flat13 => Spec {
                suffix: "7♭9♭13",
                aliases: &["7b9b13", "7b13b9", "7b9#5", "7#5b9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (7, -1, REQUIRED),
                    (9, -1, REQUIRED),
                    (13, -1, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 7,
            },
            Quality::Dominant13Flat9 => Spec {
                suffix: "13♭9",
                aliases: &["13b9", "13-9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, -1, REQUIRED),
                    (9, -1, REQUIRED),
                    (13, 0, REQUIRED),
                ],
                family: Family::Dominant,
                complexity: 7,
            },
            Quality::Add9 => Spec {
                suffix: "add9",
                aliases: &["add9", "add2", "majadd9"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Major,
                complexity: 3,
            },
            Quality::MinorAdd9 => Spec {
                suffix: "m(add9)",
                aliases: &["madd9", "madd2"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, -1, REQUIRED),
                    (5, 0, REQUIRED),
                    (9, 0, REQUIRED),
                ],
                family: Family::Minor,
                complexity: 3,
            },
            Quality::Major7Sharp11 => Spec {
                suffix: "maj7♯11",
                aliases: &["maj7#11", "maj7+11", "maj9#11"],
                tones: &[
                    (1, 0, REQUIRED),
                    (3, 0, REQUIRED),
                    (5, 0, OPTIONAL),
                    (7, 0, REQUIRED),
                    (9, 0, OPTIONAL),
                    (11, 1, REQUIRED),
                ],
                family: Family::Major,
                complexity: 6,
            },
        }
    }

    /// What is printed after the root: nothing for a major triad, `m7♭5`, `maj7` and so on.
    pub fn suffix(self) -> &'static str {
        self.spec().suffix
    }

    /// The tones of the chord, root first, and which of them may be left out.
    pub fn formula(self) -> Vec<FormulaTone> {
        self.spec()
            .tones
            .iter()
            .map(|&(number, alteration, optional)| FormulaTone {
                degree: Degree::new(number, alteration),
                optional,
            })
            .collect()
    }

    /// The broad kind of sound: major, minor, dominant and so on.
    pub fn family(self) -> Family {
        self.spec().family
    }

    /// The tone with this step number, whatever its alteration: `degree(7)` of a dominant
    /// seventh is its `♭7`.
    pub fn degree(self, number: u8) -> Option<Degree> {
        self.formula()
            .into_iter()
            .map(|tone| tone.degree)
            .find(|degree| degree.number() == number)
    }

    /// Whether the chord has a seventh of any kind.
    pub fn has_seventh(self) -> bool {
        self.degree(7).is_some()
    }

    /// How unusual the chord is, from 0 for plain triads upwards.
    pub(crate) fn complexity(self) -> u8 {
        self.spec().complexity
    }

    /// Reads the part of a chord symbol after the root: `maj7`, `m7b5`, `-7`, `Δ`, `ø`, `7alt`.
    pub fn from_suffix(suffix: &str) -> Option<Quality> {
        let normalized = normalize_suffix(suffix);
        Quality::ALL
            .iter()
            .copied()
            .find(|quality| quality.spec().aliases.contains(&normalized.as_str()))
    }
}

/// Reduces the many ways of typing a quality to one form for looking up.
///
/// Signs become `b` and `#`, `Δ` becomes `maj7`, `ø` becomes `m7b5`, a capital `M` becomes
/// `maj`, a leading `-` becomes `m` and a leading `+` becomes `aug`. Case is otherwise
/// ignored, and brackets and spaces are dropped.
fn normalize_suffix(raw: &str) -> String {
    let mut text: String = raw
        .chars()
        .filter(|character| !character.is_whitespace() && !matches!(character, '(' | ')' | ','))
        .collect();
    text = text.replace('♭', "b").replace('♯', "#").replace('△', "Δ");
    text = text.replace("ø7", "m7b5").replace('ø', "m7b5");
    text = text.replace('°', "dim");

    let characters: Vec<char> = text.chars().collect();
    let mut expanded = String::new();
    for (index, &character) in characters.iter().enumerate() {
        let next = characters.get(index + 1).copied();
        match character {
            // A triangle alone means a major seventh chord; before a number it just means major.
            'Δ' if next.is_some_and(|following| following.is_ascii_digit()) => {
                expanded.push_str("maj");
            }
            'Δ' => expanded.push_str("maj7"),
            // "M7" is major seventh. "Maj7" and "Min7" spell the word out and are left alone.
            'M' if !matches!(next, Some('a' | 'A' | 'i' | 'I')) => expanded.push_str("maj"),
            other => expanded.push(other),
        }
    }

    let mut text = expanded.to_lowercase();
    if let Some(rest) = text.strip_prefix('-') {
        text = format!("m{rest}");
    }
    if let Some(rest) = text.strip_prefix('+') {
        text = format!("aug{rest}");
    }
    text.replace("major", "maj")
        .replace("minor", "m")
        .replace("min", "m")
}

/// How many accidentals it takes to write a chord from a given root, counting the notes as
/// they are shown. Used to choose between two names for the same root, such as C♯ and D♭.
fn spelling_cost(root: NoteName, quality: Quality) -> i32 {
    Chord::new(root, quality)
        .tones()
        .into_iter()
        .map(|tone| i32::from(tone.note.accidental.semitones().abs()))
        .sum()
}

/// Keeps the preferred root name unless the other everyday name gives a chord with fewer
/// accidentals: C♯m7♭5 (one sharp) is chosen over D♭m7♭5 (which needs a double flat).
pub(crate) fn simpler_root_spelling(preferred: NoteName, quality: Quality) -> NoteName {
    match preferred.enharmonic() {
        Some(other) if spelling_cost(other, quality) < spelling_cost(preferred, quality) => other,
        _ => preferred,
    }
}

/// Chooses how to write the root of a chord from its pitch class.
///
/// With a key, a root in the scale takes the key's spelling. A root outside the scale, or any
/// root when there is no key, takes whichever everyday name gives the chord fewer accidentals.
pub fn spell_root(pitch_class: PitchClass, quality: Quality, key: Option<&Key>) -> NoteName {
    let preferred = match key {
        Some(key) if key.contains(pitch_class) => return key.spell(pitch_class),
        Some(key) => key.spell(pitch_class).simplified(),
        None => pitch_class.default_name(),
    };
    simpler_root_spelling(preferred, quality)
}

/// A chord: a root, a quality and, for slash chords, a bass note.
///
/// ```
/// use muse_theory::Chord;
///
/// let chord: Chord = "F#m7b5/A".parse().unwrap();
/// assert_eq!(chord.to_string(), "F♯m7♭5/A");
///
/// let notes: Vec<String> = chord.tones().iter().map(|tone| tone.note.to_string()).collect();
/// assert_eq!(notes, ["F♯", "A", "C", "E"]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Chord {
    root: NoteName,
    quality: Quality,
    bass: Option<NoteName>,
}

impl Chord {
    /// A chord in root position.
    pub fn new(root: NoteName, quality: Quality) -> Chord {
        Chord {
            root,
            quality,
            bass: None,
        }
    }

    /// The same chord over a bass note. A bass that is the root itself is not written.
    pub fn with_bass(self, bass: NoteName) -> Chord {
        let bass = if bass.pitch_class() == self.root.pitch_class() {
            None
        } else {
            Some(bass)
        };
        Chord { bass, ..self }
    }

    /// The same chord with no slash bass.
    pub fn without_bass(self) -> Chord {
        Chord { bass: None, ..self }
    }

    /// The root of the chord.
    pub fn root(&self) -> NoteName {
        self.root
    }

    /// The quality of the chord.
    pub fn quality(&self) -> Quality {
        self.quality
    }

    /// The written bass note of a slash chord, if any.
    pub fn bass(&self) -> Option<NoteName> {
        self.bass
    }

    /// The pitch class of the lowest note: the slash bass, or else the root.
    pub fn bass_pitch_class(&self) -> PitchClass {
        self.bass.unwrap_or(self.root).pitch_class()
    }

    /// The notes of the chord, root first, each spelled on its own letter above the root: the
    /// third of D is F♯, never G♭. A tone that would need a double accidental is written the
    /// everyday way instead.
    pub fn tones(&self) -> Vec<ChordTone> {
        self.quality
            .formula()
            .into_iter()
            .map(|tone| ChordTone {
                degree: tone.degree,
                note: self.spell_degree(tone.degree),
            })
            .collect()
    }

    /// How a tone above this chord's root is written, whether or not the chord contains it.
    pub fn spell_degree(&self, degree: Degree) -> NoteName {
        self.root
            .shifted(degree.steps(), degree.semitones())
            .without_doubles()
    }

    /// The pitch classes of the chord tones, root first. The slash bass is not included
    /// unless it is a chord tone.
    pub fn pitch_classes(&self) -> Vec<PitchClass> {
        self.tones()
            .into_iter()
            .map(|tone| tone.note.pitch_class())
            .collect()
    }

    /// Whether a pitch class is one of the chord tones.
    pub fn contains(&self, pitch_class: PitchClass) -> bool {
        self.pitch_classes().contains(&pitch_class)
    }

    /// The chord symbol in its one printed form, for example `E♭maj7` or `F♯m7♭5/A`.
    pub fn symbol(&self) -> String {
        match self.bass {
            Some(bass) => format!("{}{}/{}", self.root, self.quality.suffix(), bass),
            None => format!("{}{}", self.root, self.quality.suffix()),
        }
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.symbol())
    }
}

/// Reads what follows the root: a quality, optionally followed by `/` and a bass note.
fn parse_after_root(rest: &str) -> Option<(Quality, Option<NoteName>)> {
    // Try the whole text as a quality first, because "6/9" contains a slash of its own.
    if let Some(quality) = Quality::from_suffix(rest) {
        return Some((quality, None));
    }
    let (suffix, bass_text) = rest.rsplit_once('/')?;
    let quality = Quality::from_suffix(suffix)?;
    let bass = bass_text.parse().ok()?;
    Some((quality, Some(bass)))
}

impl FromStr for Chord {
    type Err = ParseError;

    /// Reads a chord symbol as a person types it: `Ebmaj7`, `E♭maj7`, `Bb7`, `Cm`, `C-7`,
    /// `CΔ7`, `CM7`, `Bø`, `F#m7b5/A`, `C6/9`.
    fn from_str(text: &str) -> Result<Chord, ParseError> {
        let trimmed = text.trim();
        // "Ab9" is read as A♭ with a ninth. If taking every flat sign into the root leaves
        // something that is not a quality, try again with fewer.
        for max_accidentals in (0..=2).rev() {
            let Some((root, rest)) = NoteName::parse_prefix(trimmed, max_accidentals) else {
                break;
            };
            if let Some((quality, bass)) = parse_after_root(rest) {
                let chord = Chord::new(root, quality);
                return Ok(match bass {
                    Some(bass) => chord.with_bass(bass),
                    None => chord,
                });
            }
        }
        Err(ParseError::Chord(text.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        text.parse()
            .unwrap_or_else(|_| panic!("{text} should parse"))
    }

    fn note_names(chord: &Chord) -> String {
        let names: Vec<String> = chord
            .tones()
            .iter()
            .map(|tone| tone.note.to_string())
            .collect();
        names.join(" ")
    }

    fn degree_labels(quality: Quality) -> String {
        let labels: Vec<String> = quality
            .formula()
            .iter()
            .map(|tone| tone.degree.label())
            .collect();
        labels.join(" ")
    }

    #[test]
    fn parses_and_prints_the_canonical_form() {
        let expected = [
            ("Ebmaj7", "E♭maj7"),
            ("E♭maj7", "E♭maj7"),
            ("F#m7b5/A", "F♯m7♭5/A"),
            ("Bb7", "B♭7"),
            ("Cm", "Cm"),
            ("C-7", "Cm7"),
            ("C-", "Cm"),
            ("CΔ7", "Cmaj7"),
            ("CΔ", "Cmaj7"),
            ("CΔ9", "Cmaj9"),
            ("CM7", "Cmaj7"),
            ("CMaj7", "Cmaj7"),
            ("Cmaj7", "Cmaj7"),
            ("Cma7", "Cmaj7"),
            ("Cmin7", "Cm7"),
            ("Cmi7", "Cm7"),
            ("Bø", "Bm7♭5"),
            ("Bø7", "Bm7♭5"),
            ("B°7", "Bdim7"),
            ("Bo7", "Bdim7"),
            ("Bdim", "Bdim"),
            ("C+", "Caug"),
            ("C+7", "C7♯5"),
            ("Caug7", "C7♯5"),
            ("C", "C"),
            ("CM", "C"),
            ("Csus", "Csus4"),
            ("C7sus", "C7sus4"),
            ("C6/9", "C6/9"),
            ("C69", "C6/9"),
            ("C6/9/E", "C6/9/E"),
            ("C/E", "C/E"),
            ("Ab9", "A♭9"),
            ("Bb7b9", "B♭7♭9"),
            ("G7alt", "G7♯9♭13"),
            ("G7(b9)", "G7♭9"),
            ("G7#9", "G7♯9"),
            ("G13b9", "G13♭9"),
            ("CmMaj7", "CmMaj7"),
            ("CmM7", "CmMaj7"),
            ("C-Δ7", "CmMaj7"),
            ("Cm(add9)", "Cm(add9)"),
            ("Cadd9", "Cadd9"),
            ("FΔ#11", "Fmaj7♯11"),
            ("dm7", "Dm7"),
            (" Eb7 ", "E♭7"),
        ];
        for (typed, printed) in expected {
            assert_eq!(chord(typed).to_string(), printed, "typed {typed}");
        }
    }

    #[test]
    fn rejects_text_that_is_not_a_chord() {
        for text in ["", "H7", "Cfoo", "C/", "C/H", "7", "Cmaj7/"] {
            assert!(text.parse::<Chord>().is_err(), "{text} should not parse");
        }
    }

    #[test]
    fn every_quality_round_trips_on_all_twelve_roots() {
        for value in 0..12 {
            let pitch_class = PitchClass::new(value);
            for root in [pitch_class.sharp_name(), pitch_class.flat_name()] {
                for &quality in Quality::ALL {
                    let original = Chord::new(root, quality);
                    let reparsed = chord(&original.to_string());
                    assert_eq!(reparsed, original, "{original}");
                }
            }
        }
    }

    #[test]
    fn slash_chords_round_trip() {
        let original = chord("Bbm7/Db");
        assert_eq!(original.to_string(), "B♭m7/D♭");
        assert_eq!(chord(&original.to_string()), original);
        assert_eq!(original.bass_pitch_class(), PitchClass::new(1));
        // A bass that is just the root is not a slash chord.
        assert_eq!(chord("C/C"), chord("C"));
        assert_eq!(original.without_bass(), chord("Bbm7"));
    }

    #[test]
    fn tones_are_spelled_by_letter_from_the_root() {
        let expected = [
            ("D", "D F♯ A"),
            ("Ebmaj7", "E♭ G B♭ D"),
            ("C7b9", "C E G B♭ D♭"),
            ("F#m7b5", "F♯ A C E"),
            ("Bb7", "B♭ D F A♭"),
            ("E7", "E G♯ B D"),
            ("C#", "C♯ E♯ G♯"),
            ("Gb7", "G♭ B♭ D♭ F♭"),
            ("Dm6", "D F A B"),
            ("C7#9", "C E G B♭ D♯"),
            ("C7#11", "C E G B♭ D F♯"),
            ("C13", "C E G B♭ D A"),
            ("Abmaj7", "A♭ C E♭ G"),
            ("Bm7b5", "B D F A"),
        ];
        for (symbol, notes) in expected {
            assert_eq!(note_names(&chord(symbol)), notes, "{symbol}");
        }
    }

    #[test]
    fn double_accidentals_are_written_the_everyday_way() {
        // The diminished seventh above C is B♭♭; it is shown as A.
        assert_eq!(note_names(&chord("Cdim7")), "C E♭ G♭ A");
    }

    #[test]
    fn degree_labels_explain_each_quality() {
        assert_eq!(degree_labels(Quality::Major), "R 3 5");
        assert_eq!(degree_labels(Quality::Minor7), "R ♭3 5 ♭7");
        assert_eq!(degree_labels(Quality::Major7), "R 3 5 7");
        assert_eq!(degree_labels(Quality::HalfDiminished7), "R ♭3 ♭5 ♭7");
        assert_eq!(degree_labels(Quality::Diminished7), "R ♭3 ♭5 ♭♭7");
        assert_eq!(degree_labels(Quality::Dominant13), "R 3 5 ♭7 9 13");
        assert_eq!(
            degree_labels(Quality::Dominant7Sharp9Flat13),
            "R 3 ♭7 ♯9 ♭13"
        );
        assert_eq!(degree_labels(Quality::Sus4), "R 4 5");
    }

    #[test]
    fn degrees_measure_semitones_from_the_root() {
        assert_eq!(Degree::ROOT.semitones(), 0);
        assert_eq!(Degree::new(3, -1).semitones(), 3);
        assert_eq!(Degree::new(5, 0).semitones(), 7);
        assert_eq!(Degree::new(7, -1).semitones(), 10);
        assert_eq!(Degree::new(7, -2).semitones(), 9);
        assert_eq!(Degree::new(9, 0).semitones(), 14);
        assert_eq!(Degree::new(11, 1).semitones(), 18);
        assert_eq!(Degree::new(13, -1).semitones(), 20);
        assert_eq!(Degree::new(0, 0), Degree::ROOT);
    }

    #[test]
    fn families_group_chords_by_how_they_behave() {
        assert_eq!(Quality::Major7.family(), Family::Major);
        assert_eq!(Quality::Sixth.family(), Family::Major);
        assert_eq!(Quality::Minor9.family(), Family::Minor);
        assert_eq!(Quality::Dominant13.family(), Family::Dominant);
        assert_eq!(Quality::Dominant7Sus4.family(), Family::Dominant);
        assert_eq!(Quality::HalfDiminished7.family(), Family::HalfDiminished);
        assert_eq!(Quality::Diminished7.family(), Family::Diminished);
        assert!(Quality::Minor7.has_seventh());
        assert!(!Quality::Sixth.has_seventh());
    }

    #[test]
    fn every_formula_starts_on_the_root_and_rises() {
        for &quality in Quality::ALL {
            let formula = quality.formula();
            assert!(formula[0].degree.is_root(), "{quality:?}");
            assert!(!formula[0].optional, "{quality:?}");
            let semitones: Vec<i32> = formula.iter().map(|tone| tone.degree.semitones()).collect();
            assert!(
                semitones.windows(2).all(|pair| pair[0] < pair[1]),
                "{quality:?} tones should rise: {semitones:?}"
            );
        }
    }

    #[test]
    fn no_two_qualities_share_an_alias() {
        let mut seen: Vec<&str> = Vec::new();
        for &quality in Quality::ALL {
            for &alias in quality.spec().aliases {
                assert!(!seen.contains(&alias), "alias {alias:?} is used twice");
                seen.push(alias);
            }
        }
    }

    #[test]
    fn chooses_the_root_name_with_fewer_accidentals() {
        let name = |value: i32, quality: Quality| {
            spell_root(PitchClass::new(value), quality, None).to_string()
        };
        assert_eq!(name(1, Quality::Sixth), "D♭");
        assert_eq!(name(1, Quality::HalfDiminished7), "C♯");
        assert_eq!(name(1, Quality::Minor), "C♯");
        assert_eq!(name(10, Quality::Minor7), "B♭");
        assert_eq!(name(8, Quality::Major), "A♭");
        assert_eq!(name(8, Quality::Minor), "G♯");
        assert_eq!(name(6, Quality::HalfDiminished7), "F♯");
        assert_eq!(name(3, Quality::Major7), "E♭");
    }

    #[test]
    fn the_key_decides_the_root_name_when_it_can() {
        let e_major: Key = "E".parse().unwrap();
        let e_flat_major: Key = "Eb".parse().unwrap();
        let g_flat_major: Key = "Gb".parse().unwrap();
        let spell = |value: i32, quality: Quality, key: &Key| {
            spell_root(PitchClass::new(value), quality, Some(key)).to_string()
        };
        assert_eq!(spell(8, Quality::Minor7, &e_major), "G♯");
        assert_eq!(spell(8, Quality::Major7, &e_flat_major), "A♭");
        // C♭ is the fourth note of G♭ major, so it keeps that name there.
        assert_eq!(spell(11, Quality::Major7, &g_flat_major), "C♭");
        // The tritone substitute in E♭ major is written E7, not F♭7.
        assert_eq!(spell(4, Quality::Dominant7, &e_flat_major), "E");
    }
}
