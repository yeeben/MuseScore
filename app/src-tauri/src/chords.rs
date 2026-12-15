//! What the Chords screen asks of [`muse_theory`], in the shapes the front end reads.
//!
//! The front end holds no music logic. It keeps a little state (which keys are pressed, which
//! chord is being built, the progression so far) and asks here for everything it shows: note
//! names, chord names, roman numerals, voicings, suggestions, even which keys are black.
//!
//! Nothing in this module depends on Tauri, so every function can be called from a test. The
//! Tauri commands in [`crate::commands`] are one-line wrappers around these functions.
//!
//! # How chords travel
//!
//! The front end stores a chord as a [`ChordRef`]: the pitch class of its root and the
//! quality as printed. The root is a pitch class, not a name, so that a progression is
//! respelled when the key changes: the chord on pitch class 3 is `E♭maj7` in B♭ major and
//! `D♯m7` in B major.

use std::fmt;

use muse_theory::backing::Style;
use muse_theory::{
    identify, roman_numeral, spell_root, suggest, voice, Accidental, Chord, Key, Mode, ParseError,
    Pitch, PitchClass, Quality, VoicedNote, Voicing, VoicingError, VoicingKind,
};
use serde::{Deserialize, Serialize};

/// The lowest and highest key of the keyboard as it is first shown: C2 to C7.
///
/// Every voicing the chord builder can produce fits inside this range; a test checks that.
pub const MIDDLE_RANGE: (u8, u8) = (36, 96);
/// The lowest and highest key of a full piano: A0 to C8, 88 keys.
pub const FULL_RANGE: (u8, u8) = (21, 108);

/// The qualities offered by the chord builder, jazz chords first.
///
/// [`identify_chord`] knows every quality in [`Quality::ALL`]; this shorter list is only what
/// the builder shows as buttons.
pub const BUILDER_QUALITIES: [Quality; 16] = [
    Quality::Major7,
    Quality::Minor7,
    Quality::Dominant7,
    Quality::HalfDiminished7,
    Quality::Diminished7,
    Quality::Sixth,
    Quality::MinorSixth,
    Quality::Dominant9,
    Quality::Major9,
    Quality::Minor9,
    Quality::Dominant13,
    Quality::Dominant7Flat9,
    Quality::Dominant7Sharp11,
    Quality::Dominant7Sus4,
    Quality::Major,
    Quality::Minor,
];

/// The voicings offered by the chord builder, with the name each goes by on the wire and the
/// label on its button.
const BUILDER_VOICINGS: [(VoicingKind, &str, &str); 8] = [
    (VoicingKind::Block, "block", "Root position"),
    (VoicingKind::Inversion(1), "inversion-1", "1st inversion"),
    (VoicingKind::Inversion(2), "inversion-2", "2nd inversion"),
    (VoicingKind::Inversion(3), "inversion-3", "3rd inversion"),
    (VoicingKind::Shell, "shell", "Shell"),
    (VoicingKind::RootlessA, "rootless-a", "Rootless A"),
    (VoicingKind::RootlessB, "rootless-b", "Rootless B"),
    (VoicingKind::Split, "split", "Two hands"),
];

/// Why a request from the front end could not be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChordsError {
    /// The key, or some other piece of text, could not be read.
    Parse(ParseError),
    /// A note number that is not a key on the piano (above 127).
    NotAPianoKey(u8),
    /// A chord root that is not a pitch class (above 11).
    NotAPitchClass(u8),
    /// A chord quality the theory library does not know.
    UnknownQuality(String),
    /// A voicing name that is not one of the builder's.
    UnknownVoicing(String),
    /// A keyboard range name other than `middle` or `full`.
    UnknownRange(String),
    /// A practice band style other than `swing`, `straight` or `ballad`.
    UnknownStyle(String),
    /// The chord could not be laid out on the keyboard.
    Voicing(VoicingError),
}

impl fmt::Display for ChordsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChordsError::Parse(error) => write!(f, "{error}"),
            ChordsError::NotAPianoKey(midi) => {
                write!(f, "note {midi} is not a key on the piano (0 to 127)")
            }
            ChordsError::NotAPitchClass(root) => {
                write!(
                    f,
                    "root {root} is not a pitch class (0 for C up to 11 for B)"
                )
            }
            ChordsError::UnknownQuality(quality) => {
                write!(f, "'{quality}' is not a chord quality (try maj7, m7 or 7)")
            }
            ChordsError::UnknownVoicing(voicing) => write!(
                f,
                "'{voicing}' is not a voicing (try block, inversion-1, shell, rootless-a, \
                 rootless-b or split)"
            ),
            ChordsError::UnknownRange(range) => {
                write!(f, "'{range}' is not a keyboard range (try middle or full)")
            }
            ChordsError::UnknownStyle(style) => {
                write!(
                    f,
                    "'{style}' is not a band style (try swing, straight or ballad)"
                )
            }
            ChordsError::Voicing(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for ChordsError {}

impl From<ParseError> for ChordsError {
    fn from(error: ParseError) -> ChordsError {
        ChordsError::Parse(error)
    }
}

impl From<VoicingError> for ChordsError {
    fn from(error: VoicingError) -> ChordsError {
        ChordsError::Voicing(error)
    }
}

/// A chord as the front end stores it: a root and a quality, with no spelling and no bass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordRef {
    /// The pitch class of the root: 0 for C up to 11 for B.
    pub root: u8,
    /// The quality as printed after the root: `maj7`, `m7♭5`, or nothing for a major triad.
    /// Typed forms such as `m7b5` are read too.
    pub quality: String,
}

impl ChordRef {
    /// The stored form of a chord. A slash bass is dropped.
    pub fn of(chord: &Chord) -> ChordRef {
        ChordRef {
            root: chord.root().pitch_class().value(),
            quality: chord.quality().suffix().to_string(),
        }
    }

    /// The chord this stands for, with its root spelled for the key if there is one.
    pub fn chord(&self, key: Option<&Key>) -> Result<Chord, ChordsError> {
        if self.root > 11 {
            return Err(ChordsError::NotAPitchClass(self.root));
        }
        let quality = Quality::from_suffix(&self.quality)
            .ok_or_else(|| ChordsError::UnknownQuality(self.quality.clone()))?;
        let root = spell_root(PitchClass::new(i32::from(self.root)), quality, key);
        Ok(Chord::new(root, quality))
    }
}

/// One key of the on-screen keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PianoKey {
    /// The MIDI note number. Middle C is 60.
    pub midi: u8,
    /// The key's everyday name with its octave, for example `E♭3`.
    pub name: String,
    /// Whether it is a black key.
    pub black: bool,
}

/// Which hand plays a key of a voicing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Hand {
    /// The left hand.
    Left,
    /// The right hand.
    Right,
}

/// What to write on a key that is lit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyLabel {
    /// The MIDI note number of the key.
    pub midi: u8,
    /// The note name, spelled as the chord (or failing that the key) spells it.
    pub name: String,
    /// Which chord tone the key is, for example `♭7`. Empty when no chord is named.
    pub degree: Option<String>,
    /// Which hand plays it. Only voicings say; keys the user clicked belong to no hand.
    pub hand: Option<Hand>,
}

/// One tone of a chord: its name and which tone it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tone {
    /// The note name, for example `B♭`.
    pub name: String,
    /// Which chord tone it is, for example `♭7`. Empty when no chord is named.
    pub degree: Option<String>,
}

/// One way of naming the keys that are pressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reading {
    /// The chord in the form the front end stores, without its slash bass.
    pub chord: ChordRef,
    /// The chord symbol, with a slash bass when the lowest key is not the root.
    pub symbol: String,
    /// The roman numeral in the key, when a key was given.
    pub numeral: Option<String>,
    /// A short explanation, for example "first inversion, 3 in the bass".
    pub reason: String,
    /// Tones the chord has that were not pressed, such as a missing `5`.
    pub omitted: Vec<String>,
    /// The different notes pressed, lowest first, named as this chord spells them.
    pub tones: Vec<Tone>,
    /// Every key pressed, lowest first, with the name and chord tone to show on it.
    pub keys: Vec<KeyLabel>,
}

/// The answer to "what chord are these keys?".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identified {
    /// Every key pressed, lowest first, under the name the key (or else plain usage) gives
    /// it. This is what to show when there is no reading.
    pub keys: Vec<KeyLabel>,
    /// The different notes pressed, lowest first, named the same way.
    pub tones: Vec<Tone>,
    /// Whether there are the three different notes a chord needs.
    pub enough_notes: bool,
    /// Every name the notes can take, most likely first. Empty when no chord fits.
    pub readings: Vec<Reading>,
}

/// A chord laid out on the keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltChord {
    /// The chord in the form the front end stores.
    pub chord: ChordRef,
    /// The chord symbol, spelled for the key.
    pub symbol: String,
    /// The roman numeral in the key, when a key was given.
    pub numeral: Option<String>,
    /// The voicing that was used. This is root position (`block`) when the voicing asked for
    /// does not exist for this chord.
    pub voicing: String,
    /// One sentence on what the voicing is, naming the tones it uses.
    pub description: String,
    /// The keys to light, lowest first, each with its hand.
    pub keys: Vec<KeyLabel>,
    /// The different notes in the voicing, lowest first.
    pub tones: Vec<Tone>,
    /// What the keys would be called by someone who did not know the chord, when that is a
    /// different name. A rootless Cmaj7, for example, reads as Em7.
    pub reads_as: Option<String>,
}

/// A chord with the names it takes in a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NamedChord {
    /// The chord in the form the front end stores.
    pub chord: ChordRef,
    /// The chord symbol, spelled for the key.
    pub symbol: String,
    /// The roman numeral in the key.
    pub numeral: String,
}

/// One suggested next chord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggested {
    /// The chord in the form the front end stores.
    pub chord: ChordRef,
    /// The chord symbol, spelled for the key.
    pub symbol: String,
    /// The roman numeral in the key.
    pub numeral: String,
    /// Why it works here, in plain words.
    pub reason: String,
}

/// A key the key selector offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyChoice {
    /// The key as every other command takes it, for example `E♭ major`.
    pub id: String,
    /// The short label for its button, for example `E♭`.
    pub label: String,
}

/// A root the chord builder offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RootChoice {
    /// The pitch class of the root.
    pub root: u8,
    /// The root as it would be spelled for the current key and quality.
    pub label: String,
}

/// A quality the chord builder offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QualityChoice {
    /// The quality as it is stored in a [`ChordRef`].
    pub id: String,
    /// The label for its button. A major triad, which prints as nothing, is labelled `maj`.
    pub label: String,
}

/// A voicing the chord builder offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VoicingChoice {
    /// The voicing as [`build_chord`] takes it, for example `rootless-a`.
    pub id: String,
    /// The label for its button.
    pub label: String,
    /// Whether the current chord can be voiced this way. A triad has no shell voicing.
    pub available: bool,
}

/// A well-known progression to start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preset {
    /// The label for its button.
    pub label: String,
    /// Its chords in the current key.
    pub chords: Vec<ChordRef>,
}

/// Everything the Chords screen offers to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChordOptions {
    /// The chord the roots and voicings below were worked out for: the one given, or the
    /// tonic major seventh when the builder has no chord yet.
    pub current: ChordRef,
    /// The keys of the key selector.
    pub keys: Vec<KeyChoice>,
    /// The twelve roots, spelled for the current key and quality.
    pub roots: Vec<RootChoice>,
    /// The builder's qualities.
    pub qualities: Vec<QualityChoice>,
    /// The builder's voicings, and which of them the current chord has.
    pub voicings: Vec<VoicingChoice>,
    /// Progressions to start from, in the current key.
    pub presets: Vec<Preset>,
}

fn parse_key(key: Option<&str>) -> Result<Option<Key>, ChordsError> {
    key.map(|text| text.parse::<Key>().map_err(ChordsError::from))
        .transpose()
}

fn parse_voicing(name: &str) -> Result<VoicingKind, ChordsError> {
    BUILDER_VOICINGS
        .iter()
        .find(|(_, id, _)| *id == name)
        .map(|(kind, _, _)| *kind)
        .ok_or_else(|| ChordsError::UnknownVoicing(name.to_string()))
}

fn voicing_id(kind: VoicingKind) -> &'static str {
    BUILDER_VOICINGS
        .iter()
        .find(|(candidate, _, _)| *candidate == kind)
        .map_or("block", |(_, id, _)| id)
}

/// The different notes among some labelled keys, in the order given.
fn distinct_tones(keys: &[KeyLabel]) -> Vec<Tone> {
    let mut seen = [false; 12];
    let mut tones = Vec::new();
    for key in keys {
        let pitch_class = usize::from(key.midi % 12);
        if !seen[pitch_class] {
            seen[pitch_class] = true;
            tones.push(Tone {
                name: key.name.clone(),
                degree: key.degree.clone(),
            });
        }
    }
    tones
}

/// The twelve major keys of the key selector, from C upwards.
///
/// Black-key tonics take their flat names, as jazz charts do: D♭, E♭, G♭, A♭ and B♭.
pub fn key_choices() -> Vec<KeyChoice> {
    (0..12)
        .map(|semitones| {
            let key = Key::major(PitchClass::new(semitones).flat_name());
            KeyChoice {
                id: key.to_string(),
                label: key.tonic().to_string(),
            }
        })
        .collect()
}

/// The keys of the on-screen keyboard for a named range, lowest first.
///
/// `middle` is C2 to C7 ([`MIDDLE_RANGE`]) and `full` is all 88 keys ([`FULL_RANGE`]).
pub fn keyboard(range: &str) -> Result<Vec<PianoKey>, ChordsError> {
    let (low, high) = match range {
        "middle" => MIDDLE_RANGE,
        "full" => FULL_RANGE,
        other => return Err(ChordsError::UnknownRange(other.to_string())),
    };
    Ok(keyboard_between(low, high))
}

/// The keys from MIDI note `low` to `high`, both included.
pub(crate) fn keyboard_between(low: u8, high: u8) -> Vec<PianoKey> {
    (low..=high)
        .filter_map(|midi| Pitch::new(i32::from(midi)))
        .map(|pitch| PianoKey {
            midi: pitch.midi(),
            name: pitch.to_string(),
            black: pitch.pitch_class().flat_name().accidental != Accidental::Natural,
        })
        .collect()
}

/// What the Chords screen offers to choose from, for a key and the chord being built.
///
/// The roots are spelled for the key and for the quality of `chord`, and the voicings are
/// marked available or not for `chord`. With no chord yet, the tonic major seventh stands in.
pub fn chord_options(key: &str, chord: Option<&ChordRef>) -> Result<ChordOptions, ChordsError> {
    let key: Key = key.parse()?;
    let current = match chord {
        Some(chord) => chord.chord(Some(&key))?,
        None => Chord::new(key.tonic(), Quality::Major7),
    };
    let quality = current.quality();

    let roots = (0..12u8)
        .map(|root| RootChoice {
            root,
            label: spell_root(PitchClass::new(i32::from(root)), quality, Some(&key)).to_string(),
        })
        .collect();
    let qualities = BUILDER_QUALITIES
        .iter()
        .map(|quality| QualityChoice {
            id: quality.suffix().to_string(),
            label: match quality.suffix() {
                "" => "maj".to_string(),
                suffix => suffix.to_string(),
            },
        })
        .collect();
    let voicings = BUILDER_VOICINGS
        .iter()
        .map(|(kind, id, label)| VoicingChoice {
            id: id.to_string(),
            label: label.to_string(),
            available: voice(&current, *kind).is_ok(),
        })
        .collect();

    Ok(ChordOptions {
        current: ChordRef::of(&current),
        keys: key_choices(),
        roots,
        qualities,
        voicings,
        presets: presets(&key),
    })
}

/// Well-known progressions in a key, one chord a bar: jazz cadences and turnarounds, blues,
/// and the common pop and classical patterns.
fn presets(key: &Key) -> Vec<Preset> {
    let sevenths = key.diatonic_sevenths();
    let tonic = key.tonic();
    // The seventh chord the key has on a scale degree, counting from 1.
    let on = |degree: usize| sevenths[degree - 1];
    // The triad under it: the pop and classical patterns use plain triads.
    let triad = |degree: usize| {
        let seventh = sevenths[degree - 1];
        let quality = match seventh.quality() {
            Quality::Minor7 => Quality::Minor,
            Quality::HalfDiminished7 => Quality::Diminished,
            _ => Quality::Major,
        };
        Chord::new(seventh.root(), quality)
    };
    // A chord of any quality on a scale degree, whatever the key has there.
    let with = |degree: usize, quality: Quality| Chord::new(sevenths[degree - 1].root(), quality);
    let dominant_on = |degree: usize| with(degree, Quality::Dominant7);
    // A dominant seventh a number of letters and half steps above the tonic: ♭II7, ♭VII7.
    let dominant_above = |steps: i32, semitones: i32| {
        Chord::new(tonic.shifted(steps, semitones), Quality::Dominant7)
    };

    let preset = |label: &str, chords: &[Chord]| Preset {
        label: label.to_string(),
        chords: chords.iter().map(ChordRef::of).collect(),
    };
    match key.mode() {
        Mode::Major => vec![
            preset("ii–V–I", &[on(2), on(5), on(1)]),
            preset("Turnaround", &[on(1), on(6), on(2), on(5)]),
            preset(
                "Tritone turnaround",
                &[on(1), dominant_on(6), on(2), dominant_above(1, 1)],
            ),
            preset(
                "Backdoor ii–V",
                &[with(4, Quality::Minor7), dominant_above(6, 10), on(1)],
            ),
            preset(
                "Circle of fifths",
                &[
                    on(2),
                    on(5),
                    on(1),
                    on(4),
                    on(7),
                    dominant_on(3),
                    on(6),
                    on(6),
                ],
            ),
            preset(
                "Rhythm changes",
                &[
                    on(1),
                    dominant_on(6),
                    on(2),
                    on(5),
                    on(3),
                    dominant_on(6),
                    on(2),
                    on(5),
                    with(5, Quality::Minor7),
                    dominant_on(1),
                    on(4),
                    dominant_above(6, 10),
                    on(3),
                    dominant_on(6),
                    on(2),
                    on(5),
                ],
            ),
            preset(
                "Jazz blues",
                &[
                    dominant_on(1),
                    dominant_on(4),
                    dominant_on(1),
                    dominant_on(1),
                    dominant_on(4),
                    dominant_on(4),
                    dominant_on(1),
                    dominant_on(6),
                    on(2),
                    on(5),
                    dominant_on(1),
                    on(5),
                ],
            ),
            preset(
                "Twelve-bar blues",
                &[
                    dominant_on(1),
                    dominant_on(1),
                    dominant_on(1),
                    dominant_on(1),
                    dominant_on(4),
                    dominant_on(4),
                    dominant_on(1),
                    dominant_on(1),
                    dominant_on(5),
                    dominant_on(4),
                    dominant_on(1),
                    dominant_on(5),
                ],
            ),
            preset("I–V–vi–IV", &[triad(1), triad(5), triad(6), triad(4)]),
            preset("I–vi–IV–V", &[triad(1), triad(6), triad(4), triad(5)]),
            preset(
                "Canon",
                &[
                    triad(1),
                    triad(5),
                    triad(6),
                    triad(3),
                    triad(4),
                    triad(1),
                    triad(4),
                    triad(5),
                ],
            ),
        ],
        Mode::Minor => vec![
            preset("ii–V–i", &[on(2), on(5), on(1)]),
            preset("Minor turnaround", &[on(1), on(6), on(2), on(5)]),
            preset(
                "Line cliché",
                &[
                    with(1, Quality::Minor),
                    with(1, Quality::MinorMajor7),
                    on(1),
                    with(1, Quality::MinorSixth),
                ],
            ),
            preset(
                "Circle of fifths",
                &[on(4), on(7), on(3), on(6), on(2), on(5), on(1), on(1)],
            ),
            preset(
                "Minor blues",
                &[
                    on(1),
                    on(4),
                    on(1),
                    on(1),
                    on(4),
                    on(4),
                    on(1),
                    on(1),
                    dominant_on(6),
                    on(5),
                    on(1),
                    on(5),
                ],
            ),
            preset(
                "Andalusian",
                &[triad(1), triad(7), triad(6), dominant_on(5)],
            ),
            preset("i–♭VI–♭III–♭VII", &[triad(1), triad(6), triad(3), triad(7)]),
            preset(
                "i–iv–v",
                &[triad(1), triad(4), with(5, Quality::Minor), triad(1)],
            ),
        ],
    }
}

/// Names the chord made by a set of keys, given as MIDI note numbers.
///
/// The order of the notes does not matter and repeats are ignored. A key, when given, decides
/// how notes are spelled and adds a roman numeral to each reading. Fewer than three different
/// notes give no readings; so does a set of notes that no chord fits.
pub fn identify_chord(notes: &[u8], key: Option<&str>) -> Result<Identified, ChordsError> {
    let key = parse_key(key)?;

    let mut pitches = Vec::new();
    for &midi in notes {
        let pitch = Pitch::new(i32::from(midi)).ok_or(ChordsError::NotAPianoKey(midi))?;
        pitches.push(pitch);
    }
    pitches.sort();
    pitches.dedup();

    let plain_keys: Vec<KeyLabel> = pitches
        .iter()
        .map(|pitch| {
            let name = match &key {
                Some(key) => key.spell(pitch.pitch_class()),
                None => pitch.pitch_class().default_name(),
            };
            KeyLabel {
                midi: pitch.midi(),
                name: name.to_string(),
                degree: None,
                hand: None,
            }
        })
        .collect();
    let plain_tones = distinct_tones(&plain_keys);

    let readings = identify(&pitches, key.as_ref())
        .into_iter()
        .map(|reading| {
            let keys: Vec<KeyLabel> = pitches
                .iter()
                .map(|pitch| {
                    // Every note pressed is a tone of the chord, or it would not be a reading.
                    let tone = reading
                        .tones
                        .iter()
                        .find(|tone| tone.note.pitch_class() == pitch.pitch_class());
                    KeyLabel {
                        midi: pitch.midi(),
                        name: tone.map_or_else(
                            || pitch.pitch_class().default_name().to_string(),
                            |tone| tone.note.to_string(),
                        ),
                        degree: tone.map(|tone| tone.degree.label()),
                        hand: None,
                    }
                })
                .collect();
            Reading {
                chord: ChordRef::of(&reading.chord),
                symbol: reading.chord.to_string(),
                numeral: key.as_ref().map(|key| roman_numeral(&reading.chord, key)),
                reason: reading.reason,
                omitted: reading
                    .omitted
                    .iter()
                    .map(|degree| degree.label())
                    .collect(),
                tones: distinct_tones(&keys),
                keys,
            }
        })
        .collect();

    Ok(Identified {
        enough_notes: plain_tones.len() >= 3,
        keys: plain_keys,
        tones: plain_tones,
        readings,
    })
}

/// Lays a chord out on the keyboard in one of the builder's voicings.
///
/// Shells and rootless voicings need a seventh (or sixth), and a triad has no third
/// inversion. When the voicing asked for does not exist for the chord, root position is used
/// instead, and [`BuiltChord::voicing`] says so: this lets the front end keep its voicing
/// selection while the user steps through qualities.
pub fn build_chord(
    chord: &ChordRef,
    voicing: &str,
    key: Option<&str>,
) -> Result<BuiltChord, ChordsError> {
    let key = parse_key(key)?;
    let chord = chord.chord(key.as_ref())?;
    let wanted = parse_voicing(voicing)?;

    let voiced = match voice(&chord, wanted) {
        Ok(voiced) => voiced,
        Err(VoicingError::NeedsSeventh { .. } | VoicingError::NoSuchInversion { .. }) => {
            voice(&chord, VoicingKind::Block)?
        }
        Err(error) => return Err(error.into()),
    };

    let label = |note: &VoicedNote, hand: Hand| KeyLabel {
        midi: note.pitch.midi(),
        name: note.name.to_string(),
        degree: note.degree.map(|degree| degree.label()),
        hand: Some(hand),
    };
    let mut keys: Vec<KeyLabel> = voiced
        .left
        .iter()
        .map(|note| label(note, Hand::Left))
        .chain(voiced.right.iter().map(|note| label(note, Hand::Right)))
        .collect();
    keys.sort_by_key(|key| key.midi);

    let symbol = chord.to_string();
    let reads_as = identify(&voiced.pitches(), key.as_ref())
        .first()
        .map(|reading| reading.chord.to_string())
        .filter(|reading| *reading != symbol);

    Ok(BuiltChord {
        chord: ChordRef::of(&chord),
        numeral: key.as_ref().map(|key| roman_numeral(&chord, key)),
        symbol,
        voicing: voicing_id(voiced.kind).to_string(),
        description: describe_voicing(&voiced),
        tones: distinct_tones(&keys),
        keys,
        reads_as,
    })
}

/// The chord tones of one hand as a phrase: `R, 3 and ♭7`.
fn tone_list(notes: &[VoicedNote]) -> String {
    let labels: Vec<String> = notes
        .iter()
        .map(|note| match note.degree {
            Some(degree) => degree.label(),
            None => note.name.to_string(),
        })
        .collect();
    match labels.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// One sentence on what a voicing is, naming the tones it actually uses.
fn describe_voicing(voicing: &Voicing) -> String {
    let left = tone_list(&voicing.left);
    let right = tone_list(&voicing.right);
    match voicing.kind {
        VoicingKind::Block | VoicingKind::Inversion(0) => {
            format!("Root position: {right}, stacked upwards from the root.")
        }
        VoicingKind::Inversion(number) => {
            let ordinal = match number {
                1 => "First",
                2 => "Second",
                3 => "Third",
                _ => "Higher",
            };
            let lowest = voicing
                .right
                .first()
                .map_or_else(String::new, |note| match note.degree {
                    Some(degree) => format!("{} ({})", note.name, degree.label()),
                    None => note.name.to_string(),
                });
            format!("{ordinal} inversion: {lowest} is the lowest note.")
        }
        VoicingKind::Shell => format!(
            "Shell voicing: {left} in the left hand. The fifth adds little, so it is left out."
        ),
        VoicingKind::RootlessA => format!(
            "Rootless A: {left} from the bottom, in the left hand. The bass player has the root."
        ),
        VoicingKind::RootlessB => format!(
            "Rootless B: {left} from the bottom, in the left hand. The bass player has the root."
        ),
        VoicingKind::Split => format!("Two hands: {left} in the left hand; {right} in the right."),
    }
}

/// The chord symbol and roman numeral of each chord of a progression in a key.
pub fn roman_numerals(key: &str, chords: &[ChordRef]) -> Result<Vec<NamedChord>, ChordsError> {
    let key: Key = key.parse()?;
    chords
        .iter()
        .map(|stored| {
            let chord = stored.chord(Some(&key))?;
            Ok(NamedChord {
                chord: ChordRef::of(&chord),
                symbol: chord.to_string(),
                numeral: roman_numeral(&chord, &key),
            })
        })
        .collect()
}

/// One chord of a progression as the front end keeps it: the chord and the voicing it is
/// played in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ProgressionChord {
    /// The chord.
    pub chord: ChordRef,
    /// One of the builder's voicings, for example `split`.
    pub voicing: String,
}

/// Every chord of a progression laid out on the keyboard in its own voicing, in a key, in one
/// answer, so the progression can be played without asking again for each chord.
///
/// Each chord is as [`build_chord`] gives it: spelled for the key, with its roman numeral, and
/// in root position when its voicing does not exist for it. A chord that comes more than
/// once is worked out once.
pub fn voice_progression(
    key: &str,
    chords: &[ProgressionChord],
) -> Result<Vec<BuiltChord>, ChordsError> {
    let mut done: Vec<(&ProgressionChord, BuiltChord)> = Vec::new();
    let mut voiced = Vec::with_capacity(chords.len());
    for wanted in chords {
        let built = match done.iter().find(|(other, _)| *other == wanted) {
            Some((_, built)) => built.clone(),
            None => {
                let built = build_chord(&wanted.chord, &wanted.voicing, Some(key))?;
                done.push((wanted, built.clone()));
                built
            }
        };
        voiced.push(built);
    }
    Ok(voiced)
}

/// One thing the practice band plays: see [`muse_theory::backing::Hit`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BandHit {
    /// Who plays it: `bass`, `chord`, `kick`, `snare`, `hihat` or `ride`.
    pub part: &'static str,
    /// When, in beats from the start of the bar.
    pub beat: f64,
    /// For how long, in beats.
    pub beats: f64,
    /// The bass's note as a MIDI number; none for the chord and the drums.
    pub midi: Option<u8>,
    /// How hard, from 0 to 1.
    pub velocity: f32,
}

/// What the practice band plays for each chord of a progression, in a style (`swing`,
/// `straight` or `ballad`): for each chord, the versions of its bar the playing takes in turn.
/// `next[i]` is the index of the chord that follows chord `i` as the progression plays,
/// looping or not, or none when the playing stops after it.
pub fn backing(
    key: &str,
    chords: &[ChordRef],
    next: &[Option<usize>],
    beats_per_bar: u8,
    style: &str,
) -> Result<Vec<Vec<Vec<BandHit>>>, ChordsError> {
    let key: Key = key.parse()?;
    let style = Style::named(style).ok_or_else(|| ChordsError::UnknownStyle(style.to_string()))?;
    let chords = chords
        .iter()
        .map(|stored| stored.chord(Some(&key)))
        .collect::<Result<Vec<Chord>, ChordsError>>()?;
    Ok(
        muse_theory::backing::backing(&chords, next, beats_per_bar, style)
            .into_iter()
            .map(|versions| {
                versions
                    .into_iter()
                    .map(|hits| {
                        hits.into_iter()
                            .map(|hit| BandHit {
                                part: hit.part.name(),
                                beat: hit.beat,
                                beats: hit.beats,
                                midi: hit.midi,
                                velocity: hit.velocity,
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect(),
    )
}

/// Chords that could follow a progression in a key, best first, each with its reason.
///
/// With an empty progression these are good chords to start on.
pub fn suggest_chords(key: &str, progression: &[ChordRef]) -> Result<Vec<Suggested>, ChordsError> {
    let key: Key = key.parse()?;
    let so_far = progression
        .iter()
        .map(|stored| stored.chord(Some(&key)))
        .collect::<Result<Vec<Chord>, ChordsError>>()?;
    Ok(suggest(&key, &so_far)
        .into_iter()
        .map(|suggestion| Suggested {
            chord: ChordRef::of(&suggestion.chord),
            symbol: suggestion.chord.to_string(),
            numeral: suggestion.numeral,
            reason: suggestion.reason,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(root: u8, quality: &str) -> ChordRef {
        ChordRef {
            root,
            quality: quality.to_string(),
        }
    }

    /// The stored form of a chord typed as a symbol, such as `Ebmaj7`.
    fn chord(symbol: &str) -> ChordRef {
        ChordRef::of(&symbol.parse::<Chord>().unwrap())
    }

    fn symbols(readings: &[Reading]) -> Vec<&str> {
        readings
            .iter()
            .map(|reading| reading.symbol.as_str())
            .collect()
    }

    fn key_names(keys: &[KeyLabel]) -> String {
        let names: Vec<&str> = keys.iter().map(|key| key.name.as_str()).collect();
        names.join(" ")
    }

    fn tone_names(tones: &[Tone]) -> String {
        let names: Vec<String> = tones
            .iter()
            .map(|tone| match &tone.degree {
                Some(degree) => format!("{}={degree}", tone.name),
                None => tone.name.clone(),
            })
            .collect();
        names.join(" ")
    }

    fn midi(keys: &[KeyLabel]) -> Vec<u8> {
        keys.iter().map(|key| key.midi).collect()
    }

    fn hand(keys: &[KeyLabel], hand: Hand) -> Vec<u8> {
        keys.iter()
            .filter(|key| key.hand == Some(hand))
            .map(|key| key.midi)
            .collect()
    }

    #[test]
    fn a_progression_is_voiced_chord_by_chord_in_one_answer() {
        let wanted = |symbol: &str, voicing: &str| ProgressionChord {
            chord: chord(symbol),
            voicing: voicing.to_string(),
        };
        let progression = [
            wanted("Dm7", "split"),
            wanted("G7", "shell"),
            wanted("C", "rootless-a"),
            wanted("Dm7", "split"),
        ];
        let voiced = voice_progression("C major", &progression).unwrap();
        let symbols: Vec<&str> = voiced.iter().map(|built| built.symbol.as_str()).collect();
        assert_eq!(symbols, ["Dm7", "G7", "C", "Dm7"]);
        let numerals: Vec<Option<&str>> = voiced
            .iter()
            .map(|built| built.numeral.as_deref())
            .collect();
        assert_eq!(numerals, [Some("ii7"), Some("V7"), Some("I"), Some("ii7")]);
        assert_eq!(voiced[0].voicing, "split");
        assert_eq!(voiced[1].voicing, "shell");
        // A triad has no rootless voicing, so it is played in root position.
        assert_eq!(voiced[2].voicing, "block");
        assert_eq!(midi(&voiced[2].keys), [48, 52, 55]);
        // The same chord in the same voicing is laid out the same way each time.
        assert_eq!(voiced[0], voiced[3]);
        assert_eq!(
            voiced[0],
            build_chord(&chord("Dm7"), "split", Some("C major")).unwrap()
        );

        assert!(voice_progression("C major", &[]).unwrap().is_empty());
        assert!(voice_progression("C major", &[wanted("Dm7", "spread")]).is_err());
        assert!(voice_progression("Q major", &progression).is_err());
    }

    #[test]
    fn key_selector_offers_the_twelve_major_keys_with_flat_names() {
        let keys = key_choices();
        let labels: Vec<&str> = keys.iter().map(|key| key.label.as_str()).collect();
        assert_eq!(
            labels,
            ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"]
        );
        assert_eq!(keys[3].id, "E♭ major");
        // Every id must be readable by the commands that take a key.
        for key in &keys {
            assert!(key.id.parse::<Key>().is_ok(), "{} should parse", key.id);
        }
    }

    #[test]
    fn keyboard_names_its_keys_and_knows_which_are_black() {
        let middle = keyboard("middle").unwrap();
        assert_eq!(middle.len(), 61);
        assert_eq!(middle[0].name, "C2");
        assert_eq!(middle[60].name, "C7");
        let black: Vec<&str> = middle[..12]
            .iter()
            .filter(|key| key.black)
            .map(|key| key.name.as_str())
            .collect();
        assert_eq!(black, ["D♭2", "E♭2", "F♯2", "A♭2", "B♭2"]);

        let full = keyboard("full").unwrap();
        assert_eq!(full.len(), 88);
        assert_eq!(full[0].name, "A0");
        assert_eq!(full[87].name, "C8");
        assert_eq!(full.iter().filter(|key| key.black).count(), 36);

        assert_eq!(
            keyboard("wide"),
            Err(ChordsError::UnknownRange("wide".to_string()))
        );
    }

    #[test]
    fn identify_names_the_keys_best_reading_first() {
        // C3 E3 G3 A3: the keys the screen starts with.
        let result = identify_chord(&[48, 52, 55, 57], Some("C major")).unwrap();
        assert!(result.enough_notes);
        assert_eq!(symbols(&result.readings), ["C6", "Am7/C"]);

        let best = &result.readings[0];
        assert_eq!(best.chord, stored(0, "6"));
        assert_eq!(best.numeral.as_deref(), Some("I6"));
        assert_eq!(best.reason, "root position");
        assert_eq!(tone_names(&best.tones), "C=R E=3 G=5 A=6");
        assert_eq!(midi(&best.keys), [48, 52, 55, 57]);
        assert!(best.keys.iter().all(|key| key.hand.is_none()));

        // The second reading keeps its slash bass in the symbol but not in the stored chord.
        let other = &result.readings[1];
        assert_eq!(other.chord, stored(9, "m7"));
        assert_eq!(other.numeral.as_deref(), Some("vi7"));
        assert_eq!(tone_names(&other.tones), "C=♭3 E=5 G=♭7 A=R");
    }

    #[test]
    fn identify_ignores_order_and_repeats() {
        let result = identify_chord(&[64, 48, 60, 55, 52, 48], None).unwrap();
        assert_eq!(symbols(&result.readings), ["C"]);
        assert_eq!(midi(&result.keys), [48, 52, 55, 60, 64]);
        // Two Cs and two Es are still three different notes.
        assert_eq!(tone_names(&result.tones), "C E G");
        assert_eq!(result.readings[0].numeral, None);
    }

    #[test]
    fn identify_spells_for_the_key() {
        // The same four keys are a G♯ chord in E major and an A♭ chord in E♭ major.
        let notes = [56, 60, 63, 66];
        let in_e = identify_chord(&notes, Some("E major")).unwrap();
        assert_eq!(in_e.readings[0].symbol, "G♯7");
        assert_eq!(key_names(&in_e.readings[0].keys), "G♯ B♯ D♯ F♯");
        let in_e_flat = identify_chord(&notes, Some("E♭ major")).unwrap();
        assert_eq!(in_e_flat.readings[0].symbol, "A♭7");
        assert_eq!(key_names(&in_e_flat.readings[0].keys), "A♭ C E♭ G♭");
    }

    #[test]
    fn identify_reports_a_missing_fifth() {
        // C3 E3 B♭3: a dominant seventh without its fifth.
        let result = identify_chord(&[48, 52, 58], Some("F major")).unwrap();
        assert_eq!(result.readings[0].symbol, "C7");
        assert_eq!(result.readings[0].omitted, ["5"]);
        assert_eq!(result.readings[0].numeral.as_deref(), Some("V7"));
    }

    #[test]
    fn identify_with_too_few_notes_still_names_the_keys() {
        let nothing = identify_chord(&[], Some("C major")).unwrap();
        assert!(!nothing.enough_notes);
        assert!(nothing.keys.is_empty());
        assert!(nothing.readings.is_empty());

        // E♭ and B♭ in B major are D♯ and A♯.
        let two = identify_chord(&[51, 58], Some("B major")).unwrap();
        assert!(!two.enough_notes);
        assert!(two.readings.is_empty());
        assert_eq!(key_names(&two.keys), "D♯ A♯");
        assert_eq!(tone_names(&two.tones), "D♯ A♯");

        // The same note in three octaves is one note, not a chord.
        let octaves = identify_chord(&[48, 60, 72], None).unwrap();
        assert!(!octaves.enough_notes);
        assert_eq!(tone_names(&octaves.tones), "C");
    }

    #[test]
    fn identify_says_when_no_chord_fits() {
        // C, D♭ and D: three different notes, but no chord.
        let cluster = identify_chord(&[60, 61, 62], None).unwrap();
        assert!(cluster.enough_notes);
        assert!(cluster.readings.is_empty());
        assert_eq!(key_names(&cluster.keys), "C D♭ D");
    }

    #[test]
    fn identify_rejects_bad_input() {
        assert_eq!(
            identify_chord(&[60, 200], None),
            Err(ChordsError::NotAPianoKey(200))
        );
        assert!(matches!(
            identify_chord(&[60, 64, 67], Some("H major")),
            Err(ChordsError::Parse(ParseError::Key(_)))
        ));
    }

    #[test]
    fn build_lights_a_block_chord_in_the_right_hand() {
        let built = build_chord(&chord("Ebmaj7"), "block", Some("E♭ major")).unwrap();
        assert_eq!(built.symbol, "E♭maj7");
        assert_eq!(built.numeral.as_deref(), Some("Imaj7"));
        assert_eq!(built.voicing, "block");
        assert_eq!(midi(&built.keys), [51, 55, 58, 62]);
        assert_eq!(hand(&built.keys, Hand::Right), [51, 55, 58, 62]);
        assert_eq!(tone_names(&built.tones), "E♭=R G=3 B♭=5 D=7");
        assert_eq!(built.reads_as, None);
        assert_eq!(
            built.description,
            "Root position: R, 3, 5 and 7, stacked upwards from the root."
        );
    }

    #[test]
    fn build_splits_a_chord_between_the_hands() {
        let built = build_chord(&chord("G7"), "split", Some("C major")).unwrap();
        assert_eq!(built.voicing, "split");
        assert_eq!(built.numeral.as_deref(), Some("V7"));
        // Root and seventh on the left, third and fifth on the right.
        assert_eq!(hand(&built.keys, Hand::Left), [55, 65]);
        assert_eq!(hand(&built.keys, Hand::Right), [71, 74]);
        assert_eq!(
            built.description,
            "Two hands: R and ♭7 in the left hand; 3 and 5 in the right."
        );
    }

    #[test]
    fn build_says_what_a_rootless_voicing_reads_as() {
        let built = build_chord(&chord("Cmaj7"), "rootless-a", Some("C major")).unwrap();
        assert_eq!(built.symbol, "Cmaj7");
        assert_eq!(tone_names(&built.tones), "E=3 G=5 B=7 D=9");
        assert_eq!(hand(&built.keys, Hand::Left), midi(&built.keys));
        // Without the root, the same four keys are an E minor seventh.
        assert_eq!(built.reads_as.as_deref(), Some("Em7"));
        assert_eq!(
            built.description,
            "Rootless A: 3, 5, 7 and 9 from the bottom, in the left hand. The bass player has \
             the root."
        );

        // A dominant takes the thirteenth in place of the fifth.
        let dominant = build_chord(&chord("G7"), "rootless-b", None).unwrap();
        assert_eq!(tone_names(&dominant.tones), "F=♭7 A=9 B=3 E=13");
    }

    #[test]
    fn build_describes_shells_and_inversions_by_their_tones() {
        let shell = build_chord(&chord("Dm7"), "shell", None).unwrap();
        assert_eq!(
            shell.description,
            "Shell voicing: R, ♭3 and ♭7 in the left hand. The fifth adds little, so it is \
             left out."
        );
        let inversion = build_chord(&chord("Dm7"), "inversion-1", None).unwrap();
        assert_eq!(
            inversion.description,
            "First inversion: F (♭3) is the lowest note."
        );
        assert_eq!(inversion.voicing, "inversion-1");
    }

    #[test]
    fn build_falls_back_to_root_position_when_the_voicing_does_not_exist() {
        // A triad has no seventh for a shell and no third inversion.
        for voicing in ["shell", "rootless-a", "rootless-b", "inversion-3"] {
            let built = build_chord(&chord("C"), voicing, None).unwrap();
            assert_eq!(built.voicing, "block", "{voicing}");
            assert_eq!(midi(&built.keys), [48, 52, 55], "{voicing}");
        }
        // It does have a second inversion, and a two-handed layout.
        assert_eq!(
            build_chord(&chord("C"), "inversion-2", None)
                .unwrap()
                .voicing,
            "inversion-2"
        );
        assert_eq!(
            build_chord(&chord("C"), "split", None).unwrap().voicing,
            "split"
        );
    }

    #[test]
    fn build_spells_the_root_for_the_key() {
        // Pitch class 3 is E♭ in B♭ major and D♯ in B major.
        let in_b_flat = build_chord(&stored(3, "maj7"), "block", Some("B♭ major")).unwrap();
        assert_eq!(in_b_flat.symbol, "E♭maj7");
        assert_eq!(in_b_flat.numeral.as_deref(), Some("IVmaj7"));
        let in_b = build_chord(&stored(3, "m7"), "block", Some("B major")).unwrap();
        assert_eq!(in_b.symbol, "D♯m7");
        assert_eq!(in_b.numeral.as_deref(), Some("iii7"));
        // The stored form is the same either way.
        assert_eq!(in_b_flat.chord.root, in_b.chord.root);
    }

    #[test]
    fn build_reads_typed_qualities() {
        let built = build_chord(&stored(11, "m7b5"), "block", Some("C major")).unwrap();
        assert_eq!(built.symbol, "Bm7♭5");
        assert_eq!(built.chord, stored(11, "m7♭5"));
        assert_eq!(built.numeral.as_deref(), Some("viiø7"));
    }

    #[test]
    fn build_rejects_bad_input() {
        assert_eq!(
            build_chord(&stored(12, "maj7"), "block", None),
            Err(ChordsError::NotAPitchClass(12))
        );
        assert_eq!(
            build_chord(&stored(0, "jazzy"), "block", None),
            Err(ChordsError::UnknownQuality("jazzy".to_string()))
        );
        assert_eq!(
            build_chord(&stored(0, "maj7"), "drop-2", None),
            Err(ChordsError::UnknownVoicing("drop-2".to_string()))
        );
        assert!(matches!(
            build_chord(&stored(0, "maj7"), "block", Some("nowhere")),
            Err(ChordsError::Parse(ParseError::Key(_)))
        ));
    }

    #[test]
    fn every_quality_survives_the_trip_to_the_front_end_and_back() {
        for &quality in Quality::ALL {
            let stored = stored(0, quality.suffix());
            let chord = stored.chord(None).unwrap();
            assert_eq!(chord.quality(), quality, "{}", quality.suffix());
            assert_eq!(ChordRef::of(&chord), stored);
        }
    }

    #[test]
    fn every_builder_voicing_fits_on_the_keyboard_as_first_shown() {
        let (low, high) = MIDDLE_RANGE;
        for quality in BUILDER_QUALITIES {
            for root in 0..12 {
                for (_, voicing, _) in BUILDER_VOICINGS {
                    let chord = stored(root, quality.suffix());
                    let built = build_chord(&chord, voicing, None).unwrap();
                    for key in &built.keys {
                        assert!(
                            (low..=high).contains(&key.midi),
                            "{} as {voicing} uses key {}",
                            built.symbol,
                            key.midi
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn options_spell_the_roots_for_the_key_and_quality() {
        let labels = |key: &str, chord: Option<&ChordRef>| -> String {
            let options = chord_options(key, chord).unwrap();
            let labels: Vec<String> = options.roots.into_iter().map(|root| root.label).collect();
            labels.join(" ")
        };
        // With no chord yet the roots are spelled for a major seventh: G♭maj7, not F♯maj7,
        // which would need an E♯.
        assert_eq!(labels("C major", None), "C D♭ D E♭ E F G♭ G A♭ A B♭ B");
        assert_eq!(
            labels("C major", Some(&stored(0, "7"))),
            "C D♭ D E♭ E F F♯ G A♭ A B♭ B"
        );
        assert_eq!(labels("E major", None), "C C♯ D D♯ E F F♯ G G♯ A B♭ B");
        // Outside the key, the root takes whichever name gives the chord fewer accidentals:
        // C♯m7♭5 is plainer than D♭m7♭5.
        assert!(labels("C major", Some(&stored(0, "m7♭5"))).starts_with("C C♯ D "));
    }

    #[test]
    fn options_list_the_qualities_and_mark_the_voicings_a_chord_has() {
        let available = |chord: &ChordRef| -> Vec<String> {
            chord_options("C major", Some(chord))
                .unwrap()
                .voicings
                .into_iter()
                .filter(|voicing| voicing.available)
                .map(|voicing| voicing.id)
                .collect()
        };
        assert_eq!(
            available(&chord("Cmaj7")),
            [
                "block",
                "inversion-1",
                "inversion-2",
                "inversion-3",
                "shell",
                "rootless-a",
                "rootless-b",
                "split"
            ]
        );
        assert_eq!(
            available(&chord("C")),
            ["block", "inversion-1", "inversion-2", "split"]
        );

        let options = chord_options("C major", None).unwrap();
        assert_eq!(options.current, stored(0, "maj7"));
        let in_e_flat = chord_options("E♭ major", None).unwrap();
        assert_eq!(in_e_flat.current, stored(3, "maj7"));
        let given = chord_options("E♭ major", Some(&stored(5, "m7b5"))).unwrap();
        assert_eq!(given.current, stored(5, "m7♭5"));
        assert_eq!(options.keys, key_choices());
        assert_eq!(options.qualities.len(), BUILDER_QUALITIES.len());
        assert_eq!(options.qualities[0].id, "maj7");
        // A major triad prints as nothing, so its button needs a label of its own.
        let triad = options
            .qualities
            .iter()
            .find(|quality| quality.id.is_empty());
        assert_eq!(triad.map(|quality| quality.label.as_str()), Some("maj"));
        // Every voicing on offer is one build_chord accepts.
        for voicing in &options.voicings {
            assert!(build_chord(&chord("Cmaj7"), &voicing.id, None).is_ok());
        }
    }

    #[test]
    fn presets_follow_the_key() {
        let names = |key: &str, preset: usize| -> String {
            let options = chord_options(key, None).unwrap();
            let named = roman_numerals(key, &options.presets[preset].chords).unwrap();
            let symbols: Vec<String> = named.into_iter().map(|chord| chord.symbol).collect();
            format!("{}: {}", options.presets[preset].label, symbols.join(" "))
        };
        assert_eq!(names("C major", 0), "ii–V–I: Dm7 G7 Cmaj7");
        assert_eq!(names("E♭ major", 0), "ii–V–I: Fm7 B♭7 E♭maj7");
        assert_eq!(names("E♭ major", 1), "Turnaround: E♭maj7 Cm7 Fm7 B♭7");
        assert_eq!(names("C major", 2), "Tritone turnaround: Cmaj7 A7 Dm7 D♭7");
        assert_eq!(names("C major", 3), "Backdoor ii–V: Fm7 B♭7 Cmaj7");
        assert_eq!(
            names("C major", 4),
            "Circle of fifths: Dm7 G7 Cmaj7 Fmaj7 Bm7♭5 E7 Am7 Am7"
        );
        assert_eq!(
            names("B♭ major", 5),
            "Rhythm changes: B♭maj7 G7 Cm7 F7 Dm7 G7 Cm7 F7 Fm7 B♭7 E♭maj7 A♭7 Dm7 G7 Cm7 F7"
        );
        assert_eq!(
            names("F major", 6),
            "Jazz blues: F7 B♭7 F7 F7 B♭7 B♭7 F7 D7 Gm7 C7 F7 C7"
        );
        assert_eq!(
            names("G major", 7),
            "Twelve-bar blues: G7 G7 G7 G7 C7 C7 G7 G7 D7 C7 G7 D7"
        );
        assert_eq!(names("C major", 8), "I–V–vi–IV: C G Am F");
        assert_eq!(names("D major", 10), "Canon: D A Bm F♯m G D G A");
        assert_eq!(names("C minor", 0), "ii–V–i: Dm7♭5 G7 Cm7");
        assert_eq!(names("C minor", 2), "Line cliché: Cm CmMaj7 Cm7 Cm6");
        assert_eq!(
            names("C minor", 4),
            "Minor blues: Cm7 Fm7 Cm7 Cm7 Fm7 Fm7 Cm7 Cm7 A♭7 G7 Cm7 G7"
        );
        assert_eq!(names("A minor", 5), "Andalusian: Am G F E7");
        assert_eq!(names("C minor", 6), "i–♭VI–♭III–♭VII: Cm A♭ E♭ B♭");
    }

    #[test]
    fn roman_numerals_name_a_progression_in_its_key() {
        let progression = [chord("Cmaj7"), chord("A7"), chord("Dm7"), chord("Db7")];
        let named = roman_numerals("C major", &progression).unwrap();
        let numerals: Vec<&str> = named.iter().map(|chord| chord.numeral.as_str()).collect();
        assert_eq!(numerals, ["Imaj7", "V7/ii", "ii7", "♭II7"]);
        let symbols: Vec<&str> = named.iter().map(|chord| chord.symbol.as_str()).collect();
        assert_eq!(symbols, ["Cmaj7", "A7", "Dm7", "D♭7"]);
        assert_eq!(named[1].chord, stored(9, "7"));

        // The same stored chords are respelled, and renumbered, in another key.
        let in_f = roman_numerals("F major", &progression).unwrap();
        assert_eq!(in_f[0].numeral, "Vmaj7");
        assert!(roman_numerals("C major", &[]).unwrap().is_empty());
    }

    #[test]
    fn suggestions_come_with_names_numerals_and_reasons() {
        let after_two = suggest_chords("C major", &[chord("Dm7")]).unwrap();
        let best = &after_two[0];
        assert_eq!(best.symbol, "G7");
        assert_eq!(best.numeral, "V7");
        assert_eq!(best.chord, stored(7, "7"));
        assert!(!best.reason.is_empty());

        let after_five = suggest_chords("E♭ major", &[chord("Fm7"), chord("Bb7")]).unwrap();
        assert_eq!(after_five[0].symbol, "E♭maj7");
        assert_eq!(after_five[0].reason, "Completes the ii–V–I");
        // No chord is offered twice.
        let mut seen: Vec<&ChordRef> = Vec::new();
        for suggestion in &after_five {
            assert!(!seen.contains(&&suggestion.chord), "{}", suggestion.symbol);
            seen.push(&suggestion.chord);
        }
    }

    #[test]
    fn suggestions_for_an_empty_progression_are_starting_chords() {
        let opening = suggest_chords("C major", &[]).unwrap();
        assert_eq!(opening[0].symbol, "Cmaj7");
        assert_eq!(opening[0].reason, "Tonic: start at home");
        assert!(opening.len() >= 3);
    }

    #[test]
    fn suggestions_reject_bad_input() {
        assert!(matches!(
            suggest_chords("", &[]),
            Err(ChordsError::Parse(ParseError::Key(_)))
        ));
        assert_eq!(
            suggest_chords("C major", &[stored(0, "wrong")]),
            Err(ChordsError::UnknownQuality("wrong".to_string()))
        );
    }

    #[test]
    fn errors_read_as_plain_sentences() {
        assert_eq!(
            ChordsError::NotAPianoKey(200).to_string(),
            "note 200 is not a key on the piano (0 to 127)"
        );
        assert_eq!(
            ChordsError::UnknownQuality("jazzy".to_string()).to_string(),
            "'jazzy' is not a chord quality (try maj7, m7 or 7)"
        );
        let key_error = identify_chord(&[], Some("H")).unwrap_err();
        assert!(key_error.to_string().contains("'H' is not a key"));
    }
}
