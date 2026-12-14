//! The Melody screen: which notes go well with each chord of the progression, for the
//! instrument the line is played on.
//!
//! The theory is [`muse_theory::melody`]. What is added here is the instrument: the chords and
//! the key are first written for it (an alto saxophone reads a concert B♭7 as G7), so that every
//! note name and every reason is in the player's own written pitch; and each chord's notes are
//! placed on the piano keys that sound within the instrument's range. The keyboard shows
//! sounding pitch, as it does everywhere in Muse; the names written on its keys are the
//! instrument's.

use muse_theory::melody::{note_choices, NoteChoices, NoteRole};
use muse_theory::{Chord, Instrument, Key, Pitch};
use serde::Serialize;
use std::fmt;

use crate::chords::{self, ChordRef, PianoKey};
use crate::score::{instrument_id, instrument_named, InstrumentChoice, INSTRUMENTS};

/// Each instrument's range as written, lowest and highest MIDI note: the saxophones from the
/// low B♭ to the top F♯, the B♭ instruments as a trumpet reads, and for concert pitch the
/// middle of the piano.
const WRITTEN_RANGES: [(Instrument, u8, u8); 5] = [
    (Instrument::Concert, 48, 84),
    (Instrument::AltoSax, 58, 90),
    (Instrument::TenorSax, 58, 90),
    (Instrument::BFlat, 54, 86),
    (Instrument::BaritoneSax, 58, 90),
];

/// Why the notes could not be found.
#[derive(Debug, Clone, PartialEq)]
pub enum MelodyError {
    /// A chord, key or instrument the commands do not know.
    BadValue(String),
}

impl fmt::Display for MelodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MelodyError::BadValue(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for MelodyError {}

impl From<chords::ChordsError> for MelodyError {
    fn from(error: chords::ChordsError) -> Self {
        MelodyError::BadValue(error.to_string())
    }
}

/// One of the twelve notes over a chord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MelodyNote {
    /// The note as the instrument writes it, for example `F♯`.
    pub name: String,
    /// What it is: `chord`, `tension`, `scale`, `avoid` or `outside`.
    pub role: &'static str,
    /// Its degree above the chord's root, for example `♭7` or `9`, for notes of the scale.
    pub degree: Option<String>,
    /// Whether it is a guide tone.
    pub guide: bool,
    /// Why, in a sentence, in written pitch.
    pub reason: String,
}

/// A key of the keyboard lit for a chord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MelodyKey {
    /// The sounding MIDI note.
    pub midi: u8,
    /// The note as the instrument writes it.
    pub name: String,
    /// Its degree above the chord's root.
    pub degree: Option<String>,
    /// Its role, as in [`MelodyNote`].
    pub role: &'static str,
    /// Whether it is a guide tone.
    pub guide: bool,
}

/// A note of this chord and the note it leads to: an approach, a lead or a guide-tone move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NoteStep {
    /// The note it starts from, written.
    pub from: String,
    /// What that note is.
    pub from_degree: String,
    /// The note it goes to, written.
    pub to: String,
    /// What that note is.
    pub to_degree: String,
    /// Semitones moved, negative for down.
    pub semitones: i8,
    /// Whether the note gone to is a guide tone.
    pub to_guide: bool,
}

/// Ways into one chord tone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MelodyApproach {
    /// The chord tone, written.
    pub target: String,
    /// Which tone it is.
    pub degree: String,
    /// The half step below, written.
    pub below: String,
    /// The scale note above, written.
    pub above: String,
}

/// Everything about one chord of the progression.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MelodyChord {
    /// The chord symbol as the instrument reads it.
    pub symbol: String,
    /// The chord symbol at concert pitch.
    pub sounding: String,
    /// Its roman numeral in the key.
    pub numeral: String,
    /// The scale's name, for example `G Mixolydian`, written.
    pub scale: String,
    /// The scale's notes, written.
    pub scale_notes: Vec<String>,
    /// Why that scale.
    pub scale_reason: String,
    /// All twelve notes, from the root up.
    pub notes: Vec<MelodyNote>,
    /// The keys within the instrument's range lit for the chord: every note but those outside
    /// the scale.
    pub keys: Vec<MelodyKey>,
    /// Ways into each chord tone.
    pub approaches: Vec<MelodyApproach>,
    /// Notes leading into the next chord, its guide tones first.
    pub leads: Vec<NoteStep>,
    /// Each guide tone and where it goes in the next chord.
    pub guide_moves: Vec<NoteStep>,
}

/// What the Melody screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MelodyView {
    /// The instrument's id, for example `alto`.
    pub instrument: String,
    /// The instruments to choose from.
    pub instruments: Vec<InstrumentChoice>,
    /// The key as the instrument writes it.
    pub key: String,
    /// The key at concert pitch.
    pub sounding_key: String,
    /// The keys of the keyboard: whole octaves around the instrument's range.
    pub piano: Vec<PianoKey>,
    /// The lowest and highest sounding MIDI notes the instrument plays.
    pub low: u8,
    pub high: u8,
    /// The range in words, written, for example `B♭3 to F♯6`.
    pub range: String,
    /// One entry for each chord, in order.
    pub chords: Vec<MelodyChord>,
}

fn role_name(role: NoteRole) -> &'static str {
    match role {
        NoteRole::ChordTone => "chord",
        NoteRole::Tension => "tension",
        NoteRole::ScaleNote => "scale",
        NoteRole::Avoid => "avoid",
        NoteRole::Outside => "outside",
    }
}

/// The notes that go with each chord of a progression in `key` (concert pitch), written for
/// `instrument`. When the progression `loops`, the last chord leads back to the first.
///
/// # Errors
///
/// [`MelodyError::BadValue`] for a key, chord or instrument that cannot be read.
pub fn melody_choices(
    key: &str,
    chords: &[ChordRef],
    loops: bool,
    instrument: &str,
) -> Result<MelodyView, MelodyError> {
    let sounding_key: Key = key
        .parse()
        .map_err(|error: muse_theory::ParseError| MelodyError::BadValue(error.to_string()))?;
    let instrument =
        instrument_named(instrument).map_err(|error| MelodyError::BadValue(error.to_string()))?;
    let written_key = instrument.written_key(&sounding_key);
    let sounding: Vec<Chord> = chords
        .iter()
        .map(|chord| chord.chord(Some(&sounding_key)))
        .collect::<Result<_, _>>()?;
    let written: Vec<Chord> = sounding
        .iter()
        .map(|chord| instrument.written_chord(chord, Some(&written_key)))
        .collect();

    let (written_low, written_high) = WRITTEN_RANGES
        .iter()
        .find(|(candidate, _, _)| *candidate == instrument)
        .map(|(_, low, high)| (*low, *high))
        .unwrap_or((48, 84));
    let sounding_midi = |written: u8| {
        Pitch::new(i32::from(written))
            .and_then(|pitch| instrument.sounding_pitch(pitch))
            .map_or(written, Pitch::midi)
    };
    let (low, high) = (sounding_midi(written_low), sounding_midi(written_high));
    // The keyboard: from the C at or below the lowest note to the B at or above the highest,
    // or to the highest note itself when that is a C.
    let top = if high % 12 == 0 {
        high
    } else {
        high + (11 - high % 12)
    };
    let piano = chords::keyboard_between(low - low % 12, top);
    let shift = instrument.written_above_sounding().semitones();
    let written_name = |midi: u8| {
        Pitch::new(i32::from(midi))
            .map(|pitch| pitch.spelled(written_key.spell(pitch.pitch_class())))
            .unwrap_or_default()
    };

    let view_chords = written
        .iter()
        .enumerate()
        .map(|(index, chord)| {
            let next = written
                .get(index + 1)
                .or_else(|| if loops { written.first() } else { None });
            let choices = note_choices(chord, &written_key, next);
            chord_view(&choices, &sounding[index], &written_key, low, high, shift)
        })
        .collect();

    Ok(MelodyView {
        instrument: instrument_id(instrument).to_string(),
        instruments: INSTRUMENTS
            .iter()
            .map(|(_, id, label)| InstrumentChoice {
                id: id.to_string(),
                label: label.to_string(),
            })
            .collect(),
        key: written_key.to_string(),
        sounding_key: sounding_key.to_string(),
        piano,
        low,
        high,
        range: format!(
            "{} to {}",
            written_name(written_low),
            written_name(written_high)
        ),
        chords: view_chords,
    })
}

fn chord_view(
    choices: &NoteChoices,
    sounding: &Chord,
    written_key: &Key,
    low: u8,
    high: u8,
    shift: i32,
) -> MelodyChord {
    let notes: Vec<MelodyNote> = choices
        .notes
        .iter()
        .map(|note| MelodyNote {
            name: note.note.to_string(),
            role: role_name(note.role),
            degree: note.degree.map(|degree| degree.label()),
            guide: note.guide,
            reason: note.reason.clone(),
        })
        .collect();
    // A sounding key's written note is `shift` semitones above it.
    let keys = (low..=high)
        .filter_map(|midi| {
            let written_class = muse_theory::PitchClass::new(i32::from(midi) + shift);
            let note = choices
                .notes
                .iter()
                .find(|note| note.note.pitch_class() == written_class)?;
            if note.role == NoteRole::Outside {
                return None;
            }
            Some(MelodyKey {
                midi,
                name: note.note.to_string(),
                degree: note.degree.map(|degree| degree.label()),
                role: role_name(note.role),
                guide: note.guide,
            })
        })
        .collect();
    let step = |from: String,
                from_degree: String,
                to: String,
                to_degree: String,
                semitones: i8,
                to_guide: bool| NoteStep {
        from,
        from_degree,
        to,
        to_degree,
        semitones,
        to_guide,
    };
    MelodyChord {
        symbol: choices.chord.symbol(),
        sounding: sounding.symbol(),
        numeral: muse_theory::roman_numeral(&choices.chord, written_key),
        scale: choices.scale.name.clone(),
        scale_notes: choices
            .scale
            .notes
            .iter()
            .map(ToString::to_string)
            .collect(),
        scale_reason: choices.scale.reason.clone(),
        notes,
        keys,
        approaches: choices
            .approaches
            .iter()
            .map(|approach| MelodyApproach {
                target: approach.target.to_string(),
                degree: approach.degree.label(),
                below: approach.below.to_string(),
                above: approach.above.to_string(),
            })
            .collect(),
        leads: choices
            .leads
            .iter()
            .map(|lead| {
                step(
                    lead.from.to_string(),
                    lead.from_degree.label(),
                    lead.to.to_string(),
                    lead.to_degree.label(),
                    lead.semitones,
                    lead.to_guide,
                )
            })
            .collect(),
        guide_moves: choices
            .guide_moves
            .iter()
            .map(|move_| {
                step(
                    move_.from.to_string(),
                    move_.from_degree.label(),
                    move_.to.to_string(),
                    move_.to_degree.label(),
                    move_.semitones,
                    true,
                )
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs(chords: &[(u8, &str)]) -> Vec<ChordRef> {
        chords
            .iter()
            .map(|&(root, quality)| ChordRef {
                root,
                quality: quality.to_string(),
            })
            .collect()
    }

    /// A ii–V–I in B♭ concert: Cm7 F7 B♭maj7.
    fn two_five_one() -> Vec<ChordRef> {
        refs(&[(0, "m7"), (5, "7"), (10, "maj7")])
    }

    #[test]
    fn at_concert_pitch_the_names_are_the_chords_own() {
        let view = melody_choices("B♭ major", &two_five_one(), false, "concert").unwrap();
        assert_eq!(view.key, "B♭ major");
        let symbols: Vec<&str> = view.chords.iter().map(|c| c.symbol.as_str()).collect();
        assert_eq!(symbols, ["Cm7", "F7", "B♭maj7"]);
        assert_eq!(view.chords[0].scale, "C Dorian");
        assert_eq!(view.chords[1].scale, "F Mixolydian");
        assert_eq!(view.chords[2].scale, "B♭ Ionian");
        assert_eq!(view.chords[0].numeral, "ii7");
        assert_eq!(view.chords[2].notes.len(), 12);
    }

    #[test]
    fn for_the_alto_every_name_and_reason_is_written_pitch() {
        let view = melody_choices("B♭ major", &two_five_one(), false, "alto").unwrap();
        assert_eq!(view.key, "G major");
        assert_eq!(view.sounding_key, "B♭ major");
        let first = &view.chords[0];
        assert_eq!(first.symbol, "Am7");
        assert_eq!(first.sounding, "Cm7");
        assert_eq!(first.scale, "A Dorian");
        assert!(first.scale_reason.contains("D7"), "{}", first.scale_reason);
        // Avoid notes and guide moves are in written pitch too.
        let d7 = &view.chords[1];
        let avoid: Vec<&str> = d7
            .notes
            .iter()
            .filter(|n| n.role == "avoid")
            .map(|n| n.name.as_str())
            .collect();
        assert_eq!(avoid, ["G"]);
        assert!(d7
            .guide_moves
            .iter()
            .any(|m| m.from == "C" && m.to == "B" && m.semitones == -1));
    }

    #[test]
    fn the_keys_lit_are_the_sounding_keys_within_the_instruments_range() {
        let view = melody_choices("B♭ major", &two_five_one(), false, "alto").unwrap();
        // The alto's written B♭3 to F♯6 sounds D♭3 to A5.
        assert_eq!((view.low, view.high), (49, 81));
        assert_eq!(view.range, "B♭3 to F♯6");
        assert_eq!(view.piano.first().unwrap().name, "C3");
        assert_eq!(view.piano.last().unwrap().name, "B5");
        let am7 = &view.chords[0];
        assert!(am7.keys.iter().all(|key| (49..=81).contains(&key.midi)));
        assert!(am7.keys.iter().all(|key| key.role != "outside"));
        // Sounding C4 (60) is the root of the concert Cm7: written A, the chord's root.
        let c4 = am7.keys.iter().find(|key| key.midi == 60).unwrap();
        assert_eq!(
            (c4.name.as_str(), c4.role, c4.degree.as_deref()),
            ("A", "chord", Some("R"))
        );
        // Sounding E♭4 (63) is the minor 3rd: written C, a guide tone.
        let eb4 = am7.keys.iter().find(|key| key.midi == 63).unwrap();
        assert_eq!(eb4.name, "C");
        assert!(eb4.guide);
    }

    #[test]
    fn at_concert_pitch_the_keyboard_ends_on_the_top_c() {
        let view = melody_choices("C major", &two_five_one(), false, "concert").unwrap();
        assert_eq!(view.piano.first().unwrap().name, "C3");
        assert_eq!(view.piano.last().unwrap().name, "C6");
        assert_eq!(view.range, "C3 to C6");
    }

    #[test]
    fn the_last_chord_leads_round_only_when_the_progression_loops() {
        let open = melody_choices(
            "C major",
            &refs(&[(2, "m7"), (7, "7"), (0, "maj7")]),
            false,
            "concert",
        )
        .unwrap();
        assert!(open.chords[2].leads.is_empty());
        let looped = melody_choices(
            "C major",
            &refs(&[(2, "m7"), (7, "7"), (0, "maj7")]),
            true,
            "concert",
        )
        .unwrap();
        assert!(!looped.chords[2].leads.is_empty());
        assert!(!looped.chords[2].guide_moves.is_empty());
    }

    #[test]
    fn bad_values_are_refused_with_a_sentence() {
        assert!(melody_choices("Q major", &[], false, "alto").is_err());
        assert!(melody_choices("C major", &[], false, "kazoo").is_err());
        assert!(melody_choices("C major", &refs(&[(12, "m7")]), false, "alto").is_err());
        let empty = melody_choices("C major", &[], false, "alto").unwrap();
        assert!(empty.chords.is_empty());
    }
}
