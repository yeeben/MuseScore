//! Naming the chord that a set of notes makes.

use crate::chord::{spell_root, Chord, ChordTone, Degree, Family, Quality};
use crate::key::Key;
use crate::pitch::{Pitch, PitchClass};

/// One possible name for a set of notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identification {
    /// The chord, with a slash bass when the lowest note is not the root.
    pub chord: Chord,
    /// The chord tones that are present among the notes, root first, with their spellings.
    pub tones: Vec<ChordTone>,
    /// Chord tones that are part of the chord but were not played, such as a missing fifth.
    pub omitted: Vec<Degree>,
    /// A short explanation of the reading, for example "first inversion, 3 in the bass".
    pub reason: String,
}

/// A candidate before ranking, with the facts that decide its place in the list.
struct Candidate {
    identification: Identification,
    /// False when the lowest note is the root.
    inverted: bool,
    omissions: usize,
    complexity: u8,
    /// 0 when the root is the tonic of the key in force, 1 when it is another scale note,
    /// 2 otherwise or when there is no key.
    distance_from_key: u8,
    /// How far the root is above the bass, to keep the order stable when all else is equal.
    root_above_bass: u8,
}

/// Names the chord made by a set of notes, most likely reading first.
///
/// Every reading accounts for all the notes. The lowest note matters: C–E–G–A is `C6` with C
/// at the bottom and the same notes are also offered as `Am7/C`. The fifth may be missing from
/// seventh and extended chords, and the ninth from thirteenths. Fewer than three different
/// notes do not make a chord, so the result is empty.
///
/// A key, when given, decides how roots are spelled (G♯ or A♭) and breaks ties between
/// readings that are otherwise equally good.
///
/// ```
/// use muse_theory::{identify, Pitch};
///
/// let notes: Vec<Pitch> = ["C3", "E3", "G3", "A3"]
///     .iter()
///     .map(|name| name.parse().unwrap())
///     .collect();
/// let names: Vec<String> = identify(&notes, None)
///     .iter()
///     .map(|reading| reading.chord.to_string())
///     .collect();
/// assert_eq!(names, ["C6", "Am7/C"]);
/// ```
pub fn identify(notes: &[Pitch], key: Option<&Key>) -> Vec<Identification> {
    let Some(lowest) = notes.iter().min() else {
        return Vec::new();
    };
    let bass = lowest.pitch_class();

    let mut present = [false; 12];
    for note in notes {
        present[usize::from(note.pitch_class().value())] = true;
    }
    let distinct = present.iter().filter(|&&is_present| is_present).count();
    if distinct < 3 {
        return Vec::new();
    }

    let mut candidates = Vec::new();
    for root_value in 0..12 {
        if !present[root_value] {
            continue;
        }
        let root = PitchClass::new(root_value as i32);
        for &quality in Quality::ALL {
            if let Some(candidate) = read_as(root, quality, &present, bass, key) {
                candidates.push(candidate);
            }
        }
    }

    candidates.sort_by_key(|candidate| {
        (
            candidate.inverted,
            candidate.omissions,
            candidate.complexity,
            candidate.distance_from_key,
            candidate.root_above_bass,
        )
    });
    candidates
        .into_iter()
        .map(|candidate| candidate.identification)
        .collect()
}

/// Tries to read the notes as one particular chord. Succeeds when every required tone of the
/// chord is present and every note present is a tone of the chord.
fn read_as(
    root: PitchClass,
    quality: Quality,
    present: &[bool; 12],
    bass: PitchClass,
    key: Option<&Key>,
) -> Option<Candidate> {
    let inverted = root != bass;
    // Diminished sevenths and augmented triads are the same shape from every one of their
    // notes, so only the reading with the root at the bottom is worth showing.
    let symmetrical = matches!(quality, Quality::Diminished7 | Quality::Augmented);
    if symmetrical && inverted {
        return None;
    }

    let is_present = |pitch_class: PitchClass| present[usize::from(pitch_class.value())];
    let chord = Chord::new(spell_root(root, quality, key), quality);

    let mut tones = Vec::new();
    let mut omitted = Vec::new();
    let mut accounted_for = [false; 12];
    for (formula_tone, chord_tone) in quality.formula().into_iter().zip(chord.tones()) {
        let pitch_class = chord_tone.note.pitch_class();
        if is_present(pitch_class) {
            accounted_for[usize::from(pitch_class.value())] = true;
            tones.push(chord_tone);
        } else if formula_tone.optional {
            omitted.push(formula_tone.degree);
        } else {
            return None;
        }
    }
    if *present != accounted_for {
        return None;
    }

    let bass_tone = tones
        .iter()
        .find(|tone| tone.note.pitch_class() == bass)
        .copied()?;
    let chord = chord.with_bass(bass_tone.note);

    let distance_from_key = match key {
        Some(key) if key.tonic().pitch_class() == root => 0,
        Some(key) if key.contains(root) => 1,
        _ => 2,
    };
    let reason = describe(quality, bass_tone.degree, &omitted);

    Some(Candidate {
        inverted,
        omissions: omitted.len(),
        complexity: quality.complexity(),
        distance_from_key,
        root_above_bass: bass.semitones_up_to(root),
        identification: Identification {
            chord,
            tones,
            omitted,
            reason,
        },
    })
}

/// Explains a reading in a few words: where the bass sits and what is left out.
fn describe(quality: Quality, bass: Degree, omitted: &[Degree]) -> String {
    let has_third = quality.degree(3).is_some();
    let position = if bass.is_root() {
        "root position".to_string()
    } else if bass.number() == 3 && has_third {
        format!("first inversion, {bass} in the bass")
    } else if bass.number() == 5 && has_third {
        format!("second inversion, {bass} in the bass")
    } else if bass.number() == 7 && has_third && quality.family() != Family::Suspended {
        format!("third inversion, {bass} in the bass")
    } else {
        format!("{bass} in the bass")
    };

    if omitted.is_empty() {
        return position;
    }
    let missing: Vec<String> = omitted.iter().map(|degree| degree.label()).collect();
    format!("{position}, no {}", missing.join(" or "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pitches(names: &[&str]) -> Vec<Pitch> {
        names.iter().map(|name| name.parse().unwrap()).collect()
    }

    fn readings(names: &[&str]) -> Vec<String> {
        identify(&pitches(names), None)
            .iter()
            .map(|reading| reading.chord.to_string())
            .collect()
    }

    fn readings_in(names: &[&str], key: &str) -> Vec<String> {
        let key: Key = key.parse().unwrap();
        identify(&pitches(names), Some(&key))
            .iter()
            .map(|reading| reading.chord.to_string())
            .collect()
    }

    #[test]
    fn sixth_chord_and_its_minor_seventh_reading() {
        assert_eq!(readings(&["C3", "E3", "G3", "A3"]), ["C6", "Am7/C"]);
    }

    #[test]
    fn the_lowest_note_decides_which_reading_comes_first() {
        assert_eq!(readings(&["A2", "C3", "E3", "G3"]), ["Am7", "C6/A"]);
    }

    #[test]
    fn first_inversion_triad_is_a_slash_chord_spelled_from_the_root() {
        assert_eq!(readings(&["F#3", "A3", "D4"]), ["D/F♯"]);
    }

    #[test]
    fn flat_roots_keep_flat_spelling() {
        assert_eq!(readings(&["Db3", "F3", "Ab3", "Bb3"]), ["D♭6", "B♭m7/D♭"]);
    }

    #[test]
    fn half_diminished_and_its_minor_sixth_reading() {
        assert_eq!(readings(&["B2", "D3", "F3", "A3"]), ["Bm7♭5", "Dm6/B"]);
    }

    #[test]
    fn dominant_seventh() {
        assert_eq!(readings(&["E3", "G#3", "B3", "D4"]), ["E7"]);
    }

    #[test]
    fn too_few_notes_make_no_chord() {
        assert!(readings(&[]).is_empty());
        assert!(readings(&["C4"]).is_empty());
        assert!(readings(&["C4", "G4"]).is_empty());
        assert!(readings(&["C3", "C4", "C5"]).is_empty());
    }

    #[test]
    fn octave_doublings_do_not_change_the_name() {
        assert_eq!(readings(&["C2", "C3", "E3", "G3", "C4", "E4"]), ["C"]);
    }

    #[test]
    fn triads_in_every_position() {
        assert_eq!(readings(&["C3", "E3", "G3"]), ["C"]);
        assert_eq!(readings(&["E3", "G3", "C4"]), ["C/E"]);
        assert_eq!(readings(&["G3", "C4", "E4"]), ["C/G"]);
        assert_eq!(readings(&["A3", "C4", "E4"]), ["Am"]);
        assert_eq!(readings(&["B3", "D4", "F4"]), ["Bdim"]);
    }

    #[test]
    fn seventh_chords_without_the_fifth() {
        assert_eq!(readings(&["G2", "B2", "F3"]), ["G7"]);
        assert_eq!(readings(&["D3", "F3", "C4"]), ["Dm7"]);
        assert_eq!(readings(&["C3", "E3", "B3"]), ["Cmaj7"]);
        let shell = identify(&pitches(&["G2", "B2", "F3"]), None);
        assert_eq!(shell[0].omitted, [Degree::new(5, 0)]);
        assert_eq!(shell[0].reason, "root position, no 5");
    }

    #[test]
    fn sixth_chords_need_their_fifth() {
        // Without the G this is A minor over C, not C6.
        assert_eq!(readings(&["C3", "E3", "A3"]), ["Am/C"]);
    }

    #[test]
    fn extended_and_altered_dominants() {
        assert_eq!(readings(&["C3", "E3", "G3", "Bb3", "D4"])[0], "C9");
        assert_eq!(readings(&["G2", "F3", "B3", "E4"])[0], "G13");
        assert_eq!(readings(&["C3", "E3", "Bb3", "Db4"])[0], "C7♭9");
        assert_eq!(readings(&["C3", "E3", "Bb3", "D#4"])[0], "C7♯9");
        assert_eq!(readings(&["C3", "E3", "Bb3", "Eb4", "Ab4"])[0], "C7♯9♭13");
        assert_eq!(readings(&["C3", "E3", "G#3", "Bb3"])[0], "C7♯5");
        assert_eq!(readings(&["C3", "E3", "Gb3", "Bb3"])[0], "C7♭5");
        assert_eq!(readings(&["C3", "F3", "G3", "Bb3"])[0], "C7sus4");
    }

    #[test]
    fn major_and_minor_extensions() {
        assert_eq!(readings(&["C3", "E3", "G3", "B3", "D4"])[0], "Cmaj9");
        assert_eq!(readings(&["D3", "F3", "A3", "C4", "E4"])[0], "Dm9");
        assert_eq!(readings(&["C3", "E3", "G3", "D4"])[0], "Cadd9");
        assert_eq!(readings(&["C3", "E3", "G3", "A3", "D4"])[0], "C6/9");
        assert_eq!(readings(&["F3", "A3", "C4", "E4", "B4"])[0], "Fmaj7♯11");
        assert_eq!(readings(&["C3", "Eb3", "G3", "B3"])[0], "CmMaj7");
    }

    #[test]
    fn symmetrical_chords_are_named_from_the_bass_only() {
        assert_eq!(readings(&["C3", "Eb3", "Gb3", "A3"]), ["Cdim7"]);
        assert_eq!(readings(&["Eb3", "Gb3", "A3", "C4"]), ["E♭dim7"]);
        assert_eq!(readings(&["C3", "E3", "G#3"]), ["Caug"]);
    }

    #[test]
    fn tones_carry_their_degrees() {
        let reading = &identify(&pitches(&["C3", "E3", "G3", "A3"]), None)[1];
        let described: Vec<String> = reading
            .tones
            .iter()
            .map(|tone| format!("{} {}", tone.note, tone.degree))
            .collect();
        assert_eq!(described, ["A R", "C ♭3", "E 5", "G ♭7"]);
        assert_eq!(reading.reason, "first inversion, ♭3 in the bass");
    }

    #[test]
    fn the_key_decides_spelling() {
        assert_eq!(readings_in(&["G#3", "B3", "D#4"], "E"), ["G♯m"]);
        assert_eq!(readings_in(&["Ab3", "C4", "Eb4"], "Eb"), ["A♭"]);
        assert_eq!(readings_in(&["F#3", "A#3", "C#4"], "Db"), ["G♭"]);
        assert_eq!(readings_in(&["F#3", "A#3", "C#4"], "B"), ["F♯"]);
    }

    #[test]
    fn the_key_breaks_ties_between_slash_readings() {
        let notes = ["G2", "A2", "C3", "E3"];
        assert_eq!(readings_in(&notes, "C"), ["C6/G", "Am7/G"]);
        assert_eq!(readings_in(&notes, "Am"), ["Am7/G", "C6/G"]);
    }

    #[test]
    fn notes_that_fit_no_chord_give_nothing() {
        assert!(readings(&["C3", "Db3", "D3"]).is_empty());
    }
}
