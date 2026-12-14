//! Notes for a melodic line: which notes go well with each chord of a progression, and why.
//!
//! Nothing here chooses a rhythm or writes a line. For one chord, in its key and with the chord
//! that follows, [`note_choices`] gives:
//!
//! - **the scale that fits**, chosen from the chord's job in the key: Dorian on a ii, Mixolydian
//!   on a V, Phrygian dominant on a V going to a minor chord, Lydian dominant on a tritone
//!   substitute, and so on, each with its reason;
//! - **all twelve notes, sorted**: chord tones (with the 3rd and 7th marked as guide tones),
//!   tensions (9, 11, 13 and their altered forms), other notes of the scale, notes to avoid, and
//!   notes outside the scale;
//! - **approach notes** into each chord tone: the half step below and the scale note above;
//! - **leads into the next chord**: notes of this chord's scale a half or whole step from, or
//!   the same as, a note of the next chord;
//! - **guide-tone moves**: each guide tone and the nearest guide tone of the next chord.
//!
//! [`progression_choices`] does this for every chord of a progression at once.
//!
//! The rules are the chord-scale rules taught for jazz. A chord's scale must hold every one of
//! the chord's required tones; among the scales that may go with its quality, the one that keeps
//! most of the key wins, unless the chord's function names one outright (a dominant resolving to
//! a minor chord, a tritone substitute, a ii before its V).
//!
//! ```
//! use muse_theory::melody::{note_choices, NoteRole};
//! use muse_theory::{Chord, Key};
//!
//! let key: Key = "C".parse().unwrap();
//! let g7: Chord = "G7".parse().unwrap();
//! let c: Chord = "Cmaj7".parse().unwrap();
//! let choices = note_choices(&g7, &key, Some(&c));
//! assert_eq!(choices.scale.name, "G Mixolydian");
//! // C, the 11th, is a half step above the 3rd (B): the note to avoid holding.
//! let c_note = choices.notes.iter().find(|note| note.note.to_string() == "C").unwrap();
//! assert_eq!(c_note.role, NoteRole::Avoid);
//! // The 7th (F) falls a half step to the 3rd of Cmaj7 (E).
//! assert!(choices.guide_moves.iter().any(|m| m.from.to_string() == "F" && m.to.to_string() == "E"));
//! ```

use std::fmt;

use crate::chord::{Chord, Degree, Family, Quality};
use crate::key::Key;
use crate::pitch::{Accidental, NoteName, PitchClass};
use crate::roman::roman_numeral;

/// A scale that goes with a chord, built on the chord's root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScaleKind {
    /// The major scale: 1 2 3 4 5 6 7.
    Ionian,
    /// Minor with a major 6th: 1 2 ♭3 4 5 6 ♭7.
    Dorian,
    /// Minor with a ♭2: 1 ♭2 ♭3 4 5 ♭6 ♭7.
    Phrygian,
    /// Major with a ♯4: 1 2 3 ♯4 5 6 7.
    Lydian,
    /// Major with a ♭7: 1 2 3 4 5 6 ♭7.
    Mixolydian,
    /// The natural minor: 1 2 ♭3 4 5 ♭6 ♭7.
    Aeolian,
    /// 1 ♭2 ♭3 4 ♭5 ♭6 ♭7.
    Locrian,
    /// Locrian with a natural 2nd: 1 2 ♭3 4 ♭5 ♭6 ♭7.
    LocrianNatural2,
    /// The jazz melodic minor: 1 2 ♭3 4 5 6 7.
    MelodicMinor,
    /// Mixolydian with a ♯4: 1 2 3 ♯4 5 6 ♭7.
    LydianDominant,
    /// The altered scale: 1 ♭9 ♯9 3 ♯11 ♭13 ♭7.
    Altered,
    /// Mixolydian with ♭2 and ♭6: 1 ♭2 3 4 5 ♭6 ♭7.
    PhrygianDominant,
    /// Half step, whole step, from the root: 1 ♭9 ♯9 3 ♯11 5 13 ♭7.
    HalfWholeDiminished,
    /// Whole step, half step, from the root: 1 2 ♭3 4 ♭5 ♭6 6 7.
    WholeHalfDiminished,
    /// Whole steps: 1 2 3 ♯4 ♯5 ♭7.
    WholeTone,
}

impl ScaleKind {
    /// The scale's tones above its root as (number, alteration), lowest first. Numbers are
    /// 1 to 7; a number appears twice where the scale has both forms of it (the ♭9 and ♯9).
    fn tones(self) -> &'static [(u8, i8)] {
        match self {
            ScaleKind::Ionian => &[(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0)],
            ScaleKind::Dorian => &[(1, 0), (2, 0), (3, -1), (4, 0), (5, 0), (6, 0), (7, -1)],
            ScaleKind::Phrygian => &[(1, 0), (2, -1), (3, -1), (4, 0), (5, 0), (6, -1), (7, -1)],
            ScaleKind::Lydian => &[(1, 0), (2, 0), (3, 0), (4, 1), (5, 0), (6, 0), (7, 0)],
            ScaleKind::Mixolydian => &[(1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, -1)],
            ScaleKind::Aeolian => &[(1, 0), (2, 0), (3, -1), (4, 0), (5, 0), (6, -1), (7, -1)],
            ScaleKind::Locrian => &[(1, 0), (2, -1), (3, -1), (4, 0), (5, -1), (6, -1), (7, -1)],
            ScaleKind::LocrianNatural2 => {
                &[(1, 0), (2, 0), (3, -1), (4, 0), (5, -1), (6, -1), (7, -1)]
            }
            ScaleKind::MelodicMinor => &[(1, 0), (2, 0), (3, -1), (4, 0), (5, 0), (6, 0), (7, 0)],
            ScaleKind::LydianDominant => &[(1, 0), (2, 0), (3, 0), (4, 1), (5, 0), (6, 0), (7, -1)],
            ScaleKind::Altered => &[(1, 0), (2, -1), (2, 1), (3, 0), (4, 1), (6, -1), (7, -1)],
            ScaleKind::PhrygianDominant => {
                &[(1, 0), (2, -1), (3, 0), (4, 0), (5, 0), (6, -1), (7, -1)]
            }
            ScaleKind::HalfWholeDiminished => &[
                (1, 0),
                (2, -1),
                (2, 1),
                (3, 0),
                (4, 1),
                (5, 0),
                (6, 0),
                (7, -1),
            ],
            ScaleKind::WholeHalfDiminished => &[
                (1, 0),
                (2, 0),
                (3, -1),
                (4, 0),
                (5, -1),
                (6, -1),
                (7, -2),
                (7, 0),
            ],
            ScaleKind::WholeTone => &[(1, 0), (2, 0), (3, 0), (4, 1), (5, 1), (7, -1)],
        }
    }

    /// The scale's name as musicians say it: "Dorian", "Lydian dominant".
    pub fn name(self) -> &'static str {
        match self {
            ScaleKind::Ionian => "Ionian",
            ScaleKind::Dorian => "Dorian",
            ScaleKind::Phrygian => "Phrygian",
            ScaleKind::Lydian => "Lydian",
            ScaleKind::Mixolydian => "Mixolydian",
            ScaleKind::Aeolian => "Aeolian",
            ScaleKind::Locrian => "Locrian",
            ScaleKind::LocrianNatural2 => "Locrian ♮2",
            ScaleKind::MelodicMinor => "melodic minor",
            ScaleKind::LydianDominant => "Lydian dominant",
            ScaleKind::Altered => "altered",
            ScaleKind::PhrygianDominant => "Phrygian dominant",
            ScaleKind::HalfWholeDiminished => "half-whole diminished",
            ScaleKind::WholeHalfDiminished => "whole-half diminished",
            ScaleKind::WholeTone => "whole tone",
        }
    }

    /// The scale's degrees above a root.
    fn degrees(self) -> Vec<Degree> {
        self.tones()
            .iter()
            .map(|&(number, alteration)| Degree::new(number, alteration))
            .collect()
    }
}

impl fmt::Display for ScaleKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The scale chosen for a chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordScale {
    /// Which scale.
    pub kind: ScaleKind,
    /// The scale's notes from the chord's root, each spelled on its own letter.
    pub notes: Vec<NoteName>,
    /// For example "D Dorian".
    pub name: String,
    /// Why this scale, in a sentence.
    pub reason: String,
}

/// What a note is over a chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteRole {
    /// One of the chord's own notes. The safest choice, and the strongest to land on.
    ChordTone,
    /// A 9th, 11th or 13th of the chord's scale that is not in the chord: colour that fits.
    Tension,
    /// A note of the scale that is neither a chord tone nor a tension, such as the 7th over a
    /// triad: good for moving between chord tones.
    ScaleNote,
    /// A note of the scale that clashes with a chord tone when held, usually a half step above
    /// it. Fine in passing.
    Avoid,
    /// Not in the scale: for passing and approach notes only.
    Outside,
}

/// One of the twelve notes over a chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteChoice {
    /// The note, spelled for this chord.
    pub note: NoteName,
    /// What it is over the chord.
    pub role: NoteRole,
    /// Its name above the chord's root, for example `♭3`, `9` or `♯11`, for notes of the scale.
    pub degree: Option<Degree>,
    /// Whether it is a guide tone: the 3rd or 7th (or the 6th of a sixth chord, or the 4th of
    /// a suspended chord), the notes that say what the chord is.
    pub guide: bool,
    /// Why, in a short sentence.
    pub reason: String,
}

/// Notes leading into one chord tone: from the half step below, and from the scale note above.
/// Played one after the other, above then below, they enclose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approach {
    /// The chord tone approached.
    pub target: NoteName,
    /// The chord tone's degree, for example `3`.
    pub degree: Degree,
    /// The note a half step below.
    pub below: NoteName,
    /// The scale note above.
    pub above: NoteName,
}

/// A note of this chord's scale and the note of the next chord it leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lead {
    /// The note, over this chord.
    pub from: NoteName,
    /// What it is over this chord.
    pub from_degree: Degree,
    /// The note of the next chord.
    pub to: NoteName,
    /// What that is in the next chord.
    pub to_degree: Degree,
    /// How far it moves, in semitones: 0 for a common tone, negative for down.
    pub semitones: i8,
    /// Whether the note led to is a guide tone of the next chord.
    pub to_guide: bool,
}

/// A guide tone of this chord and the nearest guide tone of the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideMove {
    /// The guide tone here.
    pub from: NoteName,
    /// Its degree here, for example `♭7`.
    pub from_degree: Degree,
    /// The nearest guide tone of the next chord.
    pub to: NoteName,
    /// Its degree there, for example `3`.
    pub to_degree: Degree,
    /// How far it moves, in semitones: 0 if it stays, negative for down.
    pub semitones: i8,
}

/// The notes that go with one chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteChoices {
    /// The chord, without any slash bass.
    pub chord: Chord,
    /// The scale that fits it here.
    pub scale: ChordScale,
    /// All twelve notes, from the root upwards.
    pub notes: Vec<NoteChoice>,
    /// Ways into each chord tone.
    pub approaches: Vec<Approach>,
    /// Notes that lead into the next chord, guide tones of the next chord first. Empty when
    /// there is no next chord.
    pub leads: Vec<Lead>,
    /// Each guide tone and where it goes in the next chord. Empty when there is no next chord.
    pub guide_moves: Vec<GuideMove>,
}

/// The notes that go with `chord` in `key`, followed by `next` (if anything follows it).
pub fn note_choices(chord: &Chord, key: &Key, next: Option<&Chord>) -> NoteChoices {
    let chord = chord.without_bass();
    let next = next.map(|next| next.without_bass());
    let (kind, reason) = choose_scale(&chord, key, next.as_ref());
    let scale_degrees = kind.degrees();
    let scale_notes: Vec<NoteName> = scale_degrees
        .iter()
        .map(|&degree| chord.spell_degree(degree))
        .collect();
    let scale = ChordScale {
        kind,
        name: format!("{} {}", chord.root(), kind.name()),
        notes: scale_notes.clone(),
        reason,
    };

    let notes = sort_notes(&chord, key, &scale, &scale_degrees);
    let approaches = approaches(&chord, &scale_notes);
    let (leads, guide_moves) = match &next {
        Some(next) => (leads(&notes, next), guide_moves(&chord, next)),
        None => (Vec::new(), Vec::new()),
    };
    NoteChoices {
        chord,
        scale,
        notes,
        approaches,
        leads,
        guide_moves,
    }
}

/// The notes that go with every chord of a progression. Each chord's next chord is the one
/// after it; the last chord's is the first when the progression `loops`, and none otherwise.
pub fn progression_choices(key: &Key, chords: &[Chord], loops: bool) -> Vec<NoteChoices> {
    chords
        .iter()
        .enumerate()
        .map(|(index, chord)| {
            let next = chords
                .get(index + 1)
                .or_else(|| if loops { chords.first() } else { None });
            note_choices(chord, key, next)
        })
        .collect()
}

/* ---------- Choosing the scale ---------- */

/// The pitch classes of a scale built on a chord's root.
fn scale_pitch_classes(chord: &Chord, kind: ScaleKind) -> Vec<PitchClass> {
    let root = chord.root().pitch_class();
    kind.degrees()
        .into_iter()
        .map(|degree| root.transposed(degree.semitones()))
        .collect()
}

/// Whether a scale on the chord's root holds every tone the chord needs.
fn holds(chord: &Chord, kind: ScaleKind) -> bool {
    let scale = scale_pitch_classes(chord, kind);
    let root = chord.root().pitch_class();
    chord
        .quality()
        .formula()
        .into_iter()
        .filter(|tone| !tone.optional)
        .all(|tone| scale.contains(&root.transposed(tone.degree.semitones())))
}

/// How many of a scale's notes are in the key.
fn fit(chord: &Chord, kind: ScaleKind, key: &Key) -> usize {
    scale_pitch_classes(chord, kind)
        .into_iter()
        .filter(|&pitch_class| key.contains(pitch_class))
        .count()
}

/// Among `candidates`, the scale that holds the chord and keeps most of the key, the earlier
/// winning a tie; with the reason. `None` if none holds the chord.
fn best_fit(chord: &Chord, key: &Key, candidates: &[ScaleKind]) -> Option<(ScaleKind, String)> {
    let mut best: Option<(ScaleKind, usize)> = None;
    for &kind in candidates {
        if !holds(chord, kind) {
            continue;
        }
        let score = fit(chord, kind, key);
        if best.is_none_or(|(_, top)| score > top) {
            best = Some((kind, score));
        }
    }
    let (kind, score) = best?;
    let size = kind.tones().len();
    let numeral = roman_numeral(chord, key);
    let reason = if score == size {
        format!(
            "{chord} is {numeral} in {key}, and {} {} is the key's own notes starting from {}.",
            chord.root(),
            kind.name(),
            chord.root()
        )
    } else {
        format!(
            "{} {} holds every note of {chord} and keeps the most of {key}: {score} of its {size} notes.",
            chord.root(),
            kind.name()
        )
    };
    Some((kind, reason))
}

/// Whether a chord sounds minor, half-diminished or diminished: what a dominant resolving to it
/// takes a ♭9 and ♭13 for.
fn is_minor_sound(chord: &Chord) -> bool {
    matches!(
        chord.quality().family(),
        Family::Minor | Family::HalfDiminished | Family::Diminished
    )
}

/// The scale for a chord and why.
fn choose_scale(chord: &Chord, key: &Key, next: Option<&Chord>) -> (ScaleKind, String) {
    use ScaleKind::*;
    let named = |kind: ScaleKind, why: String| (kind, why);
    let root = chord.root();

    // Qualities whose own tensions name the scale.
    let by_quality = match chord.quality() {
        Quality::Major7Sharp11 => Some((Lydian, "The ♯11 in the chord asks for Lydian.")),
        Quality::Dominant7Sharp9Flat13 => Some((
            Altered,
            "An altered dominant: the altered scale has every altered tension, ♭9, ♯9, ♯11 and ♭13.",
        )),
        Quality::Dominant7Flat9 | Quality::Dominant13Flat9 | Quality::Dominant7Sharp9 => Some((
            HalfWholeDiminished,
            "The altered 9th with a plain 5th is the half-whole diminished sound: it adds ♭9, ♯9, ♯11 and 13.",
        )),
        Quality::Dominant7Flat9Flat13 | Quality::Dominant7Flat13 => Some((
            PhrygianDominant,
            "♭9 and ♭13 are Phrygian dominant, the sound of a V going to a minor chord.",
        )),
        Quality::Dominant7Sharp11 => {
            Some((LydianDominant, "The ♯11 in the chord asks for Lydian dominant."))
        }
        Quality::Dominant7Sharp5 | Quality::Dominant7Flat5 | Quality::Augmented => Some((
            WholeTone,
            "The altered 5th is the whole-tone sound: every step is a whole step.",
        )),
        Quality::Diminished7 => Some((
            WholeHalfDiminished,
            "A diminished seventh: the whole-half diminished scale adds a note a whole step above each chord tone.",
        )),
        Quality::MinorMajor7 => Some((
            MelodicMinor,
            "A minor chord with a major 7th is the melodic minor's own chord.",
        )),
        Quality::Dominant7Sus4 | Quality::Dominant9Sus4 => Some((
            Mixolydian,
            "A suspended dominant: Mixolydian, with the 4th in place of the 3rd.",
        )),
        _ => None,
    };
    if let Some((kind, why)) = by_quality {
        return named(kind, why.to_string());
    }

    let family = chord.quality().family();
    if family == Family::Dominant {
        return dominant_scale(chord, key, next);
    }

    // A minor 7th chord before the dominant a fourth above it is the ii of a ii–V.
    if family == Family::Minor && chord.quality().has_seventh() {
        if let Some(next) = next {
            let fourth_up = root.pitch_class().transposed(5);
            if next.quality().family() == Family::Dominant
                && next.root().pitch_class() == fourth_up
                && holds(chord, Dorian)
            {
                return named(
                    Dorian,
                    format!(
                        "{chord} is the ii of a ii–V into {next}: Dorian holds {}, the 3rd of {next}.",
                        next.spell_degree(Degree::new(3, 0))
                    ),
                );
            }
        }
    }

    let candidates: &[ScaleKind] = match chord.quality() {
        Quality::MinorSixth => &[Dorian, MelodicMinor],
        Quality::Diminished => &[Locrian, WholeHalfDiminished],
        Quality::Sus2 | Quality::Sus4 => &[Mixolydian, Ionian, Dorian],
        _ => match family {
            Family::Major => &[Ionian, Lydian],
            Family::Minor => &[Dorian, Aeolian, Phrygian, MelodicMinor],
            Family::HalfDiminished => &[LocrianNatural2, Locrian],
            Family::Diminished => &[WholeHalfDiminished],
            Family::Augmented => &[WholeTone],
            Family::Suspended => &[Mixolydian, Ionian, Dorian],
            Family::Dominant => &[Mixolydian],
        },
    };
    best_fit(chord, key, candidates).unwrap_or_else(|| {
        (
            Ionian,
            format!("No usual scale holds every note of {chord}; its own notes are the safest."),
        )
    })
}

/// The scale for a dominant chord without altered tensions, from where it goes.
fn dominant_scale(chord: &Chord, key: &Key, next: Option<&Chord>) -> (ScaleKind, String) {
    use ScaleKind::*;
    let root = chord.root().pitch_class();
    let fifth_down = root.transposed(5);
    let half_down = root.transposed(-1);
    let keep = |kind: ScaleKind, why: String| {
        if holds(chord, kind) {
            (kind, why)
        } else {
            (
                Mixolydian,
                format!("{why} The chord's own tensions keep it Mixolydian."),
            )
        }
    };

    if let Some(next) = next {
        let to = next.root().pitch_class();
        if to == fifth_down {
            return if is_minor_sound(next) {
                keep(
                    PhrygianDominant,
                    format!(
                        "{chord} resolves to the minor chord {next}: its ♭9 and ♭13 lead into it."
                    ),
                )
            } else {
                (
                    Mixolydian,
                    format!("{chord} resolves down a fifth to {next}: the plain dominant sound."),
                )
            };
        }
        if to == half_down {
            return keep(
                LydianDominant,
                format!(
                    "{chord} slides down a half step to {next}, as a tritone substitute does; its ♯11 keeps it bright."
                ),
            );
        }
    }

    // Where the key says it leads: the scale chord a fifth below.
    let tonic = key.tonic().pitch_class();
    if root == tonic.transposed(7) {
        return (
            Mixolydian,
            format!(
                "{chord} is the V of {key}: Mixolydian is the key's own notes from {}.",
                chord.root()
            ),
        );
    }
    let target = key
        .diatonic_sevenths()
        .into_iter()
        .find(|scale_chord| scale_chord.root().pitch_class() == fifth_down);
    if let Some(target) = target {
        if is_minor_sound(&target) && !key.contains(root.transposed(4)) {
            return keep(
                PhrygianDominant,
                format!(
                    "{chord} is {} in {key}, leading to the minor chord {target}: its ♭9 and ♭13 lead into it.",
                    roman_numeral(chord, key)
                ),
            );
        }
    }
    best_fit(chord, key, &[Mixolydian, LydianDominant]).unwrap_or_else(|| {
        (
            Mixolydian,
            format!("{chord} is a dominant chord: Mixolydian is its plain sound."),
        )
    })
}

/* ---------- Sorting the notes ---------- */

/// The chord's guide tones as degrees: its 3rd and 7th, or the 6th of a sixth chord, or the
/// 4th of a suspended chord.
fn guide_degrees(chord: &Chord) -> Vec<Degree> {
    let tones: Vec<Degree> = chord
        .quality()
        .formula()
        .into_iter()
        .map(|tone| tone.degree)
        .collect();
    let has = |number: u8| tones.iter().any(|degree| degree.number() == number);
    tones
        .iter()
        .copied()
        .filter(|degree| match degree.number() {
            3 | 7 => true,
            6 => !has(7),
            4 => !has(3),
            _ => false,
        })
        .collect()
}

/// A scale degree named as it is over a chord: 2, 4 and 6 become 9, 11 and 13.
fn as_tension(degree: Degree) -> Degree {
    match degree.number() {
        2 | 4 | 6 => Degree::new(degree.number() + 7, degree.alteration()),
        _ => degree,
    }
}

/// The ordinal of a degree in words, for reasons: "3rd", "♭9th".
fn ordinal(degree: Degree) -> String {
    if degree.is_root() {
        return "root".to_string();
    }
    let suffix = match degree.number() {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    };
    format!("{}{suffix}", degree.label())
}

fn sort_notes(
    chord: &Chord,
    key: &Key,
    scale: &ChordScale,
    scale_degrees: &[Degree],
) -> Vec<NoteChoice> {
    let root = chord.root().pitch_class();
    let tones = chord.tones();
    let guides = guide_degrees(chord);
    let suspended = matches!(
        chord.quality(),
        Quality::Sus2 | Quality::Sus4 | Quality::Dominant7Sus4 | Quality::Dominant9Sus4
    );
    let dominant = chord.quality().family() == Family::Dominant;
    let tone_at = |semitone: i32| {
        tones
            .iter()
            .find(|tone| root.semitones_up_to(tone.note.pitch_class()) as i32 == semitone % 12)
    };

    (0..12)
        .map(|semitone: i32| {
            let pitch_class = root.transposed(semitone);
            if let Some(tone) = tone_at(semitone) {
                let guide = guides.contains(&tone.degree);
                return NoteChoice {
                    note: tone.note,
                    role: NoteRole::ChordTone,
                    degree: Some(tone.degree),
                    guide,
                    reason: chord_tone_reason(tone.degree, guide),
                };
            }
            let in_scale = scale_degrees
                .iter()
                .find(|degree| degree.semitones().rem_euclid(12) == semitone);
            let Some(&degree) = in_scale else {
                return NoteChoice {
                    note: outside_spelling(pitch_class, key, tone_at(semitone + 1).map(|tone| tone.note)),
                    role: NoteRole::Outside,
                    degree: None,
                    guide: false,
                    reason: format!(
                        "Outside {}: use it in passing, or a half step below a chord tone to lead into it.",
                        scale.name
                    ),
                };
            };
            let note = chord.spell_degree(degree);
            let named = as_tension(degree);
            // A note a half step above a chord tone clashes with it when held, except the ♭9 and
            // ♭13 a dominant chord is made to carry.
            let below = tone_at(semitone + 11);
            let dominant_colour = dominant && matches!(semitone, 1 | 8);
            let (role, reason) = if suspended && degree.number() == 3 && degree.alteration() == 0 {
                (
                    NoteRole::Avoid,
                    "The major 3rd undoes the suspension: use it in passing, or to resolve the 4th.".to_string(),
                )
            } else if let (Some(clash), false) = (below, dominant_colour) {
                (
                    NoteRole::Avoid,
                    format!(
                        "A half step above the {} ({}): it clashes when held, so use it in passing.",
                        ordinal(clash.degree),
                        clash.note
                    ),
                )
            } else if matches!(degree.number(), 2 | 4 | 6) {
                (
                    NoteRole::Tension,
                    format!(
                        "The {}: colour from {} that sits well over the chord.",
                        ordinal(named),
                        scale.name
                    ),
                )
            } else {
                (
                    NoteRole::ScaleNote,
                    format!(
                        "The scale's {}: not in the chord, good for moving between chord tones.",
                        ordinal(named)
                    ),
                )
            };
            NoteChoice {
                note,
                role,
                degree: Some(named),
                guide: false,
                reason,
            }
        })
        .collect()
}

/// How a note outside the scale is written: as the key writes it, unless that puts a black key
/// on the same letter as the chord tone just above it (A♭ under the root of A7), when it is
/// written on the letter below as the half step leading up (G♯). White keys keep their names.
fn outside_spelling(pitch_class: PitchClass, key: &Key, tone_above: Option<NoteName>) -> NoteName {
    let spelled = key.spell(pitch_class);
    match tone_above {
        Some(above) if above.letter == spelled.letter && spelled.accidental.semitones() != 0 => {
            let leading = above.shifted(-1, -1);
            if leading.accidental.semitones().abs() <= 1 && leading.pitch_class() == pitch_class {
                leading
            } else {
                spelled
            }
        }
        _ => spelled,
    }
}

fn chord_tone_reason(degree: Degree, guide: bool) -> String {
    match (degree.number(), guide) {
        (1, _) => "The root: the most stable note, if plain when held.".to_string(),
        (3, true) => format!(
            "The {}: a guide tone, it says whether the chord is major or minor. A strong note to land on.",
            ordinal(degree)
        ),
        (7, true) => format!(
            "The {}: a guide tone, with the 3rd it gives the chord its sound.",
            ordinal(degree)
        ),
        (6, true) => "The 6th: a guide tone, in place of a 7th.".to_string(),
        (4, true) => "The 4th: a guide tone, in place of the 3rd.".to_string(),
        (5, _) => format!("The {}: a chord tone, steady and neutral.", ordinal(degree)),
        _ => format!(
            "The {}: part of this chord, so colourful and safe.",
            ordinal(as_tension(degree))
        ),
    }
}

/* ---------- Approaches, leads and guide tones ---------- */

fn approaches(chord: &Chord, scale_notes: &[NoteName]) -> Vec<Approach> {
    let root = chord.root().pitch_class();
    let up_from_root = |note: &NoteName| root.semitones_up_to(note.pitch_class());
    let mut scale: Vec<NoteName> = scale_notes.to_vec();
    scale.sort_by_key(up_from_root);
    chord
        .tones()
        .into_iter()
        .map(|tone| {
            let height = up_from_root(&tone.note);
            let above = scale
                .iter()
                .find(|note| up_from_root(note) > height)
                .or_else(|| scale.first())
                .copied()
                .unwrap_or(tone.note);
            // The half step below on the letter below (D♯ under E), except that a white key keeps
            // its own name (F under F♯, not E♯).
            let mut below = tone.note.shifted(-1, -1).without_doubles();
            let plain = below.pitch_class().default_name();
            if plain.accidental == Accidental::Natural {
                below = plain;
            }
            Approach {
                target: tone.note,
                degree: tone.degree,
                below,
                above,
            }
        })
        .collect()
}

/// The signed distance from one pitch class to another by the shorter way, -6 to 5.
fn nearest(from: PitchClass, to: PitchClass) -> i8 {
    let up = from.semitones_up_to(to) as i8;
    if up > 6 {
        up - 12
    } else if up == 6 {
        -6
    } else {
        up
    }
}

fn leads(notes: &[NoteChoice], next: &Chord) -> Vec<Lead> {
    let guides = guide_degrees(next);
    let mut leads: Vec<Lead> = Vec::new();
    for tone in next.tones() {
        let to_guide = guides.contains(&tone.degree);
        for note in notes {
            let Some(from_degree) = note.degree else {
                continue;
            };
            if note.role == NoteRole::Outside {
                continue;
            }
            let semitones = nearest(note.note.pitch_class(), tone.note.pitch_class());
            if semitones.abs() <= 2 {
                leads.push(Lead {
                    from: note.note,
                    from_degree,
                    to: tone.note,
                    to_degree: tone.degree,
                    semitones,
                    to_guide,
                });
            }
        }
    }
    leads.sort_by_key(|lead| (!lead.to_guide, lead.semitones.unsigned_abs()));
    leads
}

fn guide_moves(chord: &Chord, next: &Chord) -> Vec<GuideMove> {
    let next_guides: Vec<(Degree, NoteName)> = guide_degrees(next)
        .into_iter()
        .map(|degree| (degree, next.spell_degree(degree)))
        .collect();
    guide_degrees(chord)
        .into_iter()
        .filter_map(|degree| {
            let from = chord.spell_degree(degree);
            // The nearest; a tie goes down, the way guide tones usually resolve.
            next_guides
                .iter()
                .map(|&(to_degree, to)| {
                    (nearest(from.pitch_class(), to.pitch_class()), to_degree, to)
                })
                .min_by_key(|&(semitones, _, _)| (semitones.unsigned_abs(), semitones > 0))
                .map(|(semitones, to_degree, to)| GuideMove {
                    from,
                    from_degree: degree,
                    to,
                    to_degree,
                    semitones,
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(symbol: &str) -> Chord {
        symbol.parse().unwrap()
    }

    fn key(name: &str) -> Key {
        name.parse().unwrap()
    }

    fn choices(symbol: &str, in_key: &str, next: Option<&str>) -> NoteChoices {
        let next = next.map(chord);
        note_choices(&chord(symbol), &key(in_key), next.as_ref())
    }

    fn scale_of(symbol: &str, in_key: &str, next: Option<&str>) -> String {
        choices(symbol, in_key, next).scale.name
    }

    /// The notes with a role, as written, for example "F A C E".
    fn with_role(choices: &NoteChoices, role: NoteRole) -> String {
        choices
            .notes
            .iter()
            .filter(|note| note.role == role)
            .map(|note| note.note.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn guides(choices: &NoteChoices) -> String {
        choices
            .notes
            .iter()
            .filter(|note| note.guide)
            .map(|note| note.note.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn a_ii_v_i_takes_dorian_mixolydian_and_ionian() {
        assert_eq!(scale_of("Dm7", "C", Some("G7")), "D Dorian");
        assert_eq!(scale_of("G7", "C", Some("Cmaj7")), "G Mixolydian");
        assert_eq!(scale_of("Cmaj7", "C", None), "C Ionian");
        assert_eq!(
            choices("Dm7", "C", Some("G7"))
                .scale
                .notes
                .iter()
                .map(|n| n.to_string())
                .collect::<Vec<_>>(),
            ["D", "E", "F", "G", "A", "B", "C"]
        );
    }

    #[test]
    fn the_scale_follows_the_chords_job_in_the_key() {
        assert_eq!(scale_of("Em7", "C", None), "E Phrygian");
        assert_eq!(scale_of("Am7", "C", None), "A Aeolian");
        assert_eq!(scale_of("Fmaj7", "C", None), "F Lydian");
        assert_eq!(scale_of("Bm7b5", "C", None), "B Locrian");
        // In a key where the 2nd is natural, the half-diminished chord keeps it.
        assert_eq!(scale_of("Dm7b5", "Bb", None), "D Locrian");
        assert_eq!(scale_of("Am7b5", "G", None), "A Locrian ♮2");
        // A borrowed major chord keeps the most of the key with Lydian.
        assert_eq!(scale_of("Abmaj7", "C", None), "A♭ Lydian");
        // A ii before its V is Dorian even where the key alone would say Phrygian.
        assert_eq!(scale_of("Em7", "C", Some("A7")), "E Dorian");
        assert_eq!(scale_of("Dm9", "C", None), "D Dorian");
        assert_eq!(scale_of("Am13", "C", None), "A Dorian");
    }

    #[test]
    fn dominants_take_their_scale_from_where_they_go() {
        // To a minor chord: ♭9 and ♭13.
        assert_eq!(scale_of("A7", "C", Some("Dm7")), "A Phrygian dominant");
        assert_eq!(scale_of("E7", "C", None), "E Phrygian dominant");
        // To a major chord: plain.
        assert_eq!(scale_of("D7", "C", Some("G7")), "D Mixolydian");
        // A tritone substitute.
        assert_eq!(scale_of("Db7", "C", Some("Cmaj7")), "D♭ Lydian dominant");
        // The I7 and IV7 of a blues: the key decides.
        assert_eq!(scale_of("C7", "C", Some("F7")), "C Mixolydian");
        assert_eq!(scale_of("F7", "C", Some("C7")), "F Lydian dominant");
        assert_eq!(scale_of("Bb7", "C", Some("Cmaj7")), "B♭ Lydian dominant");
        // A 13th chord has a natural 13, so it stays Mixolydian even going to minor.
        assert_eq!(scale_of("A13", "C", Some("Dm7")), "A Mixolydian");
        assert!(choices("A13", "C", Some("Dm7"))
            .scale
            .reason
            .contains("keep it Mixolydian"));
    }

    #[test]
    fn altered_and_other_named_chords_take_their_own_scale() {
        let alt = choices("G7alt", "C", Some("Cmaj7"));
        assert_eq!(alt.scale.name, "G altered");
        let notes: Vec<String> = alt.scale.notes.iter().map(|n| n.to_string()).collect();
        assert_eq!(notes, ["G", "A♭", "A♯", "B", "C♯", "E♭", "F"]);
        assert_eq!(scale_of("G7b9", "C", None), "G half-whole diminished");
        assert_eq!(scale_of("G7#11", "C", None), "G Lydian dominant");
        assert_eq!(scale_of("G7#5", "C", None), "G whole tone");
        assert_eq!(scale_of("Cmaj7#11", "C", None), "C Lydian");
        assert_eq!(scale_of("CmMaj7", "C", None), "C melodic minor");
        assert_eq!(scale_of("G7sus4", "C", None), "G Mixolydian");
        let dim = choices("Bdim7", "C", None);
        assert_eq!(dim.scale.name, "B whole-half diminished");
        assert_eq!(dim.scale.notes.len(), 8);
        assert_eq!(with_role(&dim, NoteRole::Avoid), "");
    }

    #[test]
    fn notes_to_avoid_are_a_half_step_above_a_chord_tone() {
        let cmaj7 = choices("Cmaj7", "C", None);
        assert_eq!(with_role(&cmaj7, NoteRole::ChordTone), "C E G B");
        assert_eq!(with_role(&cmaj7, NoteRole::Tension), "D A");
        assert_eq!(with_role(&cmaj7, NoteRole::Avoid), "F");
        let f = cmaj7
            .notes
            .iter()
            .find(|n| n.role == NoteRole::Avoid)
            .unwrap();
        assert!(f.reason.contains("3rd (E)"), "{}", f.reason);
        // Outside notes under a chord tone are written as the half step leading up to it.
        assert_eq!(with_role(&cmaj7, NoteRole::Outside), "D♭ D♯ F♯ A♭ A♯");

        let g7 = choices("G7", "C", Some("Cmaj7"));
        assert_eq!(with_role(&g7, NoteRole::Avoid), "C");
        assert_eq!(with_role(&g7, NoteRole::Tension), "A E");

        // Dorian has nothing to avoid; Aeolian avoids the ♭13 and Phrygian the ♭9 too.
        assert_eq!(
            with_role(&choices("Dm7", "C", Some("G7")), NoteRole::Avoid),
            ""
        );
        assert_eq!(with_role(&choices("Am7", "C", None), NoteRole::Avoid), "F");
        assert_eq!(
            with_role(&choices("Em7", "C", None), NoteRole::Avoid),
            "F C"
        );

        // On a dominant, the ♭9 and ♭13 are tensions, not notes to avoid; the 11th still is.
        let a7 = choices("A7", "C", Some("Dm7"));
        assert_eq!(with_role(&a7, NoteRole::Tension), "B♭ F");
        assert_eq!(with_role(&a7, NoteRole::Avoid), "D");

        // A note outside the scale just under a chord tone of the same letter is written as
        // the half step leading up to it.
        assert_eq!(with_role(&a7, NoteRole::Outside), "B C D♯ F♯ G♯");

        // A suspended chord avoids its major 3rd.
        let sus = choices("G7sus4", "C", None);
        assert_eq!(with_role(&sus, NoteRole::Avoid), "B");
        assert!(sus
            .notes
            .iter()
            .any(|n| n.note.to_string() == "C" && n.guide));
    }

    #[test]
    fn guide_tones_are_the_3rd_and_7th_or_the_6th_of_a_sixth_chord() {
        assert_eq!(guides(&choices("Dm7", "C", None)), "F C");
        assert_eq!(guides(&choices("G7", "C", None)), "B F");
        assert_eq!(guides(&choices("C6", "C", None)), "E A");
        assert_eq!(guides(&choices("C", "C", None)), "E");
        // A triad's 7th from the scale is a scale note, not a tension.
        assert_eq!(
            with_role(&choices("C", "C", None), NoteRole::ScaleNote),
            "B"
        );
    }

    #[test]
    fn guide_tones_move_to_the_nearest_guide_tone_of_the_next_chord() {
        let moves = |symbol: &str, next: &str| {
            choices(symbol, "C", Some(next))
                .guide_moves
                .iter()
                .map(|m| {
                    format!(
                        "{}({})→{}({}) {}",
                        m.from, m.from_degree, m.to, m.to_degree, m.semitones
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(moves("Dm7", "G7"), ["F(♭3)→F(♭7) 0", "C(♭7)→B(3) -1"]);
        assert_eq!(moves("G7", "Cmaj7"), ["B(3)→B(7) 0", "F(♭7)→E(3) -1"]);
        assert!(choices("Cmaj7", "C", None).guide_moves.is_empty());
    }

    #[test]
    fn leads_reach_the_next_chords_guide_tones_first() {
        let g7 = choices("G7", "C", Some("Cmaj7"));
        let first = &g7.leads[0];
        assert!(first.to_guide);
        assert_eq!(first.semitones, 0, "a common tone first: {first:?}");
        assert!(g7.leads.iter().any(|lead| lead.from.to_string() == "F"
            && lead.to.to_string() == "E"
            && lead.semitones == -1));
        assert!(g7.leads.iter().all(|lead| lead.semitones.abs() <= 2));
        // Notes outside the scale do not lead anywhere.
        assert!(g7.leads.iter().all(|lead| lead.from.to_string() != "A♭"));
    }

    #[test]
    fn each_chord_tone_has_a_half_step_below_and_a_scale_note_above() {
        let cmaj7 = choices("Cmaj7", "C", None);
        let ways: Vec<String> = cmaj7
            .approaches
            .iter()
            .map(|a| format!("{}<{}>{}", a.below, a.target, a.above))
            .collect();
        assert_eq!(ways, ["B<C>D", "D♯<E>F", "F♯<G>A", "A♯<B>C"]);
        // A white key below keeps its own name.
        let bm7 = choices("Bm7", "A", None);
        let ways: Vec<String> = bm7
            .approaches
            .iter()
            .map(|a| format!("{}<{}", a.below, a.target))
            .collect();
        assert_eq!(ways, ["A♯<B", "C♯<D", "F<F♯", "G♯<A"]);
    }

    #[test]
    fn a_progression_leads_each_chord_into_the_next_and_round_a_loop() {
        let chords: Vec<Chord> = ["Dm7", "G7", "Cmaj7"].iter().map(|s| chord(s)).collect();
        let open = progression_choices(&key("C"), &chords, false);
        assert_eq!(open.len(), 3);
        assert!(open[2].leads.is_empty());
        let looped = progression_choices(&key("C"), &chords, true);
        // Cmaj7 back to Dm7: B rises a half step to C, the 7th of Dm7.
        assert!(looped[2]
            .leads
            .iter()
            .any(|lead| lead.from.to_string() == "B"
                && lead.to.to_string() == "C"
                && lead.semitones == 1));
    }

    #[test]
    fn a_slash_bass_is_ignored_and_flat_keys_spell_with_flats() {
        assert_eq!(scale_of("G7/B", "C", Some("C")), "G Mixolydian");
        let bb = choices("Ebmaj7", "Bb", None);
        assert_eq!(bb.scale.name, "E♭ Lydian");
        assert_eq!(with_role(&bb, NoteRole::ChordTone), "E♭ G B♭ D");
        assert!(bb
            .notes
            .iter()
            .all(|n| !n.note.to_string().contains('♯') || n.role == NoteRole::Outside));
    }

    #[test]
    fn every_quality_gets_a_scale_that_holds_its_tones() {
        for &quality in Quality::ALL {
            let symbol = format!("C{}", quality.suffix());
            let c = chord(&symbol);
            for in_key in ["C", "F", "Eb", "A minor"] {
                let found = note_choices(&c, &key(in_key), None);
                assert_eq!(found.notes.len(), 12, "{symbol}");
                let chord_tones = found
                    .notes
                    .iter()
                    .filter(|n| n.role == NoteRole::ChordTone)
                    .count();
                assert_eq!(chord_tones, c.tones().len(), "{symbol} in {in_key}");
                assert!(!found.scale.reason.is_empty());
                assert!(
                    holds(&c, found.scale.kind) || found.scale.reason.contains("No usual scale"),
                    "{symbol} in {in_key}: {}",
                    found.scale.name
                );
            }
        }
    }
}
