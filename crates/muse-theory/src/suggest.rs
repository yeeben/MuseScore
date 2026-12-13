//! Suggesting the next chord of a progression, with the reason for each suggestion.
//!
//! This is the first of the three layers in the design: rules from jazz harmony, with no data
//! behind them. Each rule says "after this kind of chord, that chord is a good move, because…".
//!
//! Two later layers are meant to re-rank what the rules propose, and both would slot in where
//! [`suggest`] sorts its ideas by weight:
//!
//! - **Statistics:** scale each idea's weight by how often that move occurs in a corpus of real
//!   progressions, so that common moves rise above merely legal ones.
//! - **Voice leading:** scale each idea's weight by how smoothly it can be reached from the
//!   voicing currently on the keyboard.

use crate::chord::{spell_root, Chord, Family, Quality};
use crate::key::{Key, Mode};
use crate::roman::roman_numeral;

/// One suggested next chord.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// The chord, spelled for the key.
    pub chord: Chord,
    /// Its roman numeral in the key, for example `V7` or `V7/ii`.
    pub numeral: String,
    /// Why it works here, in plain words.
    pub reason: String,
}

/// Suggests chords to follow a progression in a key, best first.
///
/// Only the last chord, and sometimes the one before it, decides the suggestions. With an
/// empty progression the suggestions are good chords to start on. The chord just played is
/// never suggested again, and no chord appears twice.
///
/// ```
/// use muse_theory::{suggest, Chord, Key};
///
/// let key: Key = "Eb".parse().unwrap();
/// let so_far: Vec<Chord> = ["Ebmaj7", "Cm7", "Fm7"]
///     .iter()
///     .map(|symbol| symbol.parse().unwrap())
///     .collect();
/// let best = &suggest(&key, &so_far)[0];
/// assert_eq!(best.chord.to_string(), "B♭7");
/// assert_eq!(best.numeral, "V7");
/// ```
pub fn suggest(key: &Key, progression: &[Chord]) -> Vec<Suggestion> {
    let mut ideas = Ideas::new(key);

    let Some(last) = progression.last() else {
        match key.mode() {
            Mode::Major => opening_in_major(&mut ideas),
            Mode::Minor => opening_in_minor(&mut ideas),
        }
        return ideas.ranked();
    };
    let previous = progression.iter().rev().nth(1);

    match key.mode() {
        Mode::Major => after_in_major(&mut ideas, last, previous),
        Mode::Minor => after_in_minor(&mut ideas, last, previous),
    }
    general_moves(&mut ideas, last);
    ideas.drop_repeats_of(last);

    // A chord the rules know nothing about still deserves a way back to the key.
    if ideas.list.len() < 3 {
        ways_home(&mut ideas);
        ideas.drop_repeats_of(last);
    }
    ideas.ranked()
}

/// A suggestion being collected, with the weight that will decide its rank.
struct Idea {
    weight: u32,
    chord: Chord,
    reason: String,
}

/// The suggestions collected so far for one key.
struct Ideas<'a> {
    key: &'a Key,
    list: Vec<Idea>,
}

impl<'a> Ideas<'a> {
    fn new(key: &'a Key) -> Ideas<'a> {
        Ideas {
            key,
            list: Vec::new(),
        }
    }

    /// Semitones from the tonic up to a chord's root.
    fn offset_of(&self, chord: &Chord) -> u8 {
        let tonic = self.key.tonic().pitch_class();
        tonic.semitones_up_to(chord.root().pitch_class())
    }

    /// The chord of a given quality whose root is a number of semitones above the tonic.
    fn chord_at(&self, offset: u8, quality: Quality) -> Chord {
        let root = self.key.tonic().pitch_class().transposed(i32::from(offset));
        Chord::new(spell_root(root, quality, Some(self.key)), quality)
    }

    /// The key's own seventh chord on the root a number of semitones above the tonic, if that
    /// root is in the scale.
    fn scale_chord_at(&self, offset: u8) -> Option<Chord> {
        let root = self.key.tonic().pitch_class().transposed(i32::from(offset));
        let degree = self.key.degree_of(root)?;
        self.key
            .diatonic_sevenths()
            .get(usize::from(degree - 1))
            .copied()
    }

    fn numeral(&self, chord: &Chord) -> String {
        roman_numeral(chord, self.key)
    }

    /// Proposes the chord a number of semitones above the tonic.
    fn offer(&mut self, offset: u8, quality: Quality, weight: u32, reason: impl Into<String>) {
        let chord = self.chord_at(offset, quality);
        self.offer_chord(chord, weight, reason);
    }

    /// Proposes a chord. If it has been proposed already, the stronger case wins.
    fn offer_chord(&mut self, chord: Chord, weight: u32, reason: impl Into<String>) {
        let same_chord = |idea: &&mut Idea| {
            idea.chord.root().pitch_class() == chord.root().pitch_class()
                && idea.chord.quality() == chord.quality()
        };
        match self.list.iter_mut().find(same_chord) {
            Some(existing) if weight > existing.weight => {
                existing.weight = weight;
                existing.reason = reason.into();
            }
            Some(_) => {}
            None => self.list.push(Idea {
                weight,
                chord,
                reason: reason.into(),
            }),
        }
    }

    /// Removes ideas that would only repeat the chord just played: the same root with the same
    /// kind of sound.
    fn drop_repeats_of(&mut self, last: &Chord) {
        self.list.retain(|idea| {
            let same_root = idea.chord.root().pitch_class() == last.root().pitch_class();
            let same_family = idea.chord.quality().family() == last.quality().family();
            !(same_root && same_family)
        });
    }

    /// The ideas as suggestions, strongest first. Equal weights keep the order they were
    /// proposed in.
    fn ranked(mut self) -> Vec<Suggestion> {
        self.list.sort_by(|a, b| b.weight.cmp(&a.weight));
        let key = self.key;
        self.list
            .into_iter()
            .map(|idea| Suggestion {
                numeral: roman_numeral(&idea.chord, key),
                chord: idea.chord,
                reason: idea.reason,
            })
            .collect()
    }
}

/// Whether two chords have the same root and the same kind of sound.
fn is_chord_on(ideas: &Ideas, chord: Option<&Chord>, offset: u8, family: Family) -> bool {
    chord
        .is_some_and(|chord| ideas.offset_of(chord) == offset && chord.quality().family() == family)
}

fn opening_in_major(ideas: &mut Ideas) {
    ideas.offer(0, Quality::Major7, 100, "Tonic: start at home");
    ideas.offer(2, Quality::Minor7, 90, "Start with a ii–V–I into the key");
    ideas.offer(9, Quality::Minor7, 70, "Relative minor: a darker start");
    ideas.offer(5, Quality::Major7, 60, "Subdominant: start away from home");
}

fn opening_in_minor(ideas: &mut Ideas) {
    ideas.offer(0, Quality::Minor7, 100, "Tonic: start at home");
    ideas.offer(
        2,
        Quality::HalfDiminished7,
        85,
        "Start with a minor ii–V–i into the key",
    );
    ideas.offer(5, Quality::Minor7, 60, "Subdominant: start away from home");
    ideas.offer(
        8,
        Quality::Major7,
        55,
        "♭VI: start on the bright side of the key",
    );
}

/// Moves that follow each chord of a major key.
fn after_in_major(ideas: &mut Ideas, last: &Chord, previous: Option<&Chord>) {
    let offset = ideas.offset_of(last);
    let key_name = ideas.key.to_string();

    match (offset, last.quality().family()) {
        // I
        (0, Family::Major) => {
            ideas.offer(
                9,
                Quality::Minor7,
                90,
                "Turnaround: I–vi–ii–V brings the tune back round",
            );
            ideas.offer(2, Quality::Minor7, 85, "Predominant: starts a ii–V–I");
            ideas.offer(
                5,
                Quality::Major7,
                80,
                "Subdominant: the first step away from home",
            );
            ideas.offer(
                9,
                Quality::Dominant7,
                75,
                "Secondary dominant: V7 of ii, a stronger pull than vi",
            );
            ideas.offer(
                7,
                Quality::Dominant7,
                60,
                "Dominant: leads straight back home",
            );
            ideas.offer(
                4,
                Quality::Minor7,
                55,
                "Tonic substitute: same mood, new bass note",
            );
            ideas.offer(7, Quality::Minor7, 50, "Starts a ii–V into IV (v–I7–IV)");
            ideas.offer(
                0,
                Quality::Dominant7,
                48,
                "Secondary dominant: V7 of IV, turns home into a springboard",
            );
            ideas.offer(
                1,
                Quality::Diminished7,
                40,
                "Passing diminished: climbs by semitone to ii",
            );
            ideas.offer(
                10,
                Quality::Dominant7,
                38,
                "Backdoor dominant, borrowed from the parallel minor",
            );
        }
        // ii
        (2, Family::Minor) => {
            ideas.offer(
                7,
                Quality::Dominant7,
                100,
                format!("Completes the ii–V: the dominant of {key_name}"),
            );
            ideas.offer(
                1,
                Quality::Dominant7,
                80,
                "Tritone substitution for V7: slides down a semitone to I",
            );
            ideas.offer(
                10,
                Quality::Dominant7,
                50,
                "Backdoor dominant: reaches I from a tone below instead of from V",
            );
            ideas.offer(
                2,
                Quality::Dominant7,
                45,
                "Turns ii into a dominant: V7 of V",
            );
            ideas.offer(4, Quality::Minor7, 40, "Walks up the scale: ii–iii–IV");
            ideas.offer(
                0,
                Quality::Major7,
                30,
                "Skips the dominant for a gentle return home",
            );
        }
        // iii
        (4, Family::Minor) => {
            ideas.offer(9, Quality::Minor7, 90, "Down a fifth: iii–vi–ii–V");
            ideas.offer(
                9,
                Quality::Dominant7,
                85,
                "V7 of ii: makes the turnaround pull harder",
            );
            ideas.offer(5, Quality::Major7, 55, "Steps up to the subdominant");
            ideas.offer(
                3,
                Quality::Diminished7,
                50,
                "Passing diminished: slides down by semitone to ii",
            );
            ideas.offer(2, Quality::Minor7, 45, "Steps down to ii");
        }
        // IV
        (5, Family::Major) => {
            ideas.offer(
                7,
                Quality::Dominant7,
                85,
                "Dominant: IV–V–I, the plain cadence",
            );
            ideas.offer(
                5,
                Quality::Minor7,
                75,
                "Borrowed from the parallel minor: IV turns to iv before going home",
            );
            ideas.offer(10, Quality::Dominant7, 72, "Backdoor dominant: IV–♭VII7–I");
            ideas.offer(4, Quality::Minor7, 65, "Steps down: IV–iii–ii");
            ideas.offer(2, Quality::Minor7, 60, "Predominant: sets up the ii–V");
            ideas.offer(0, Quality::Major7, 55, "Plagal return home");
            ideas.offer(
                6,
                Quality::Diminished7,
                45,
                "Passing diminished: climbs by semitone to V",
            );
        }
        // iv, borrowed from the parallel minor
        (5, Family::Minor) => {
            ideas.offer(10, Quality::Dominant7, 90, "Backdoor ii–V: iv–♭VII7–I");
            ideas.offer(
                0,
                Quality::Major7,
                85,
                "Minor plagal cadence: resolves home",
            );
            ideas.offer(
                7,
                Quality::Dominant7,
                60,
                "Dominant: back to the ordinary cadence",
            );
        }
        // V
        (7, Family::Dominant) => {
            let after_two = is_chord_on(ideas, previous, 2, Family::Minor);
            let resolution = if after_two {
                "Completes the ii–V–I"
            } else {
                "Resolves home: V–I"
            };
            ideas.offer(0, Quality::Major7, 100, resolution);
            ideas.offer(
                9,
                Quality::Minor7,
                75,
                "Deceptive resolution: V goes to vi instead of I",
            );
            ideas.offer(
                4,
                Quality::Minor7,
                60,
                "Tonic substitute: avoids a full stop",
            );
            ideas.offer(
                1,
                Quality::Dominant7,
                55,
                "Tritone substitution: one more dominant before home",
            );
            ideas.offer(
                8,
                Quality::Major7,
                45,
                "Deceptive resolution to a borrowed chord",
            );
            ideas.offer(
                5,
                Quality::Major7,
                40,
                "Steps back to the subdominant, as in a blues",
            );
        }
        // vi
        (9, Family::Minor) => {
            let after_one = is_chord_on(ideas, previous, 0, Family::Major);
            let onward = if after_one {
                "Continues the turnaround: I–vi–ii–V"
            } else {
                "Down a fifth to ii, on the way to V"
            };
            ideas.offer(2, Quality::Minor7, 100, onward);
            ideas.offer(2, Quality::Dominant7, 70, "Secondary dominant: V7 of V");
            ideas.offer(5, Quality::Major7, 65, "Drops to the subdominant");
            ideas.offer(7, Quality::Dominant7, 50, "Goes straight to the dominant");
            ideas.offer(4, Quality::Minor7, 40, "Steps down to iii");
        }
        // vii
        (11, Family::HalfDiminished) => {
            ideas.offer(
                4,
                Quality::Dominant7Flat9,
                100,
                "Minor ii–V into vi, the relative minor",
            );
            ideas.offer(0, Quality::Major7, 50, "Resolves up a semitone to home");
            ideas.offer(4, Quality::Minor7, 45, "Down a fifth through the scale");
        }
        // ♭II7, the tritone substitute for V7
        (1, Family::Dominant) => {
            ideas.offer(
                0,
                Quality::Major7,
                100,
                "Tritone substitute resolves down a semitone to home",
            );
        }
        // ♭VII7, the backdoor dominant
        (10, Family::Dominant) => {
            ideas.offer(
                0,
                Quality::Major7,
                100,
                "Backdoor resolution: ♭VII7 rises a tone to home",
            );
            ideas.offer(9, Quality::Minor7, 50, "Slides down a semitone to vi");
        }
        // ♭VI, borrowed from the parallel minor
        (8, Family::Major) => {
            ideas.offer(
                10,
                Quality::Dominant7,
                80,
                "♭VI–♭VII–I: borrowed chords climbing home",
            );
            ideas.offer(
                7,
                Quality::Dominant7,
                75,
                "Drops a semitone to the dominant",
            );
            ideas.offer(
                1,
                Quality::Major7,
                50,
                "Down a fifth, further into the borrowed chords",
            );
            ideas.offer(
                0,
                Quality::Major7,
                40,
                "Straight home from the borrowed ♭VI",
            );
        }
        // ♭III, borrowed from the parallel minor
        (3, Family::Major) => {
            ideas.offer(
                8,
                Quality::Major7,
                80,
                "Down a fifth through the borrowed chords",
            );
            ideas.offer(2, Quality::Minor7, 60, "Slides down a semitone to ii");
            ideas.offer(5, Quality::Major7, 50, "Steps up to the subdominant");
        }
        _ => {}
    }
}

/// Moves that follow each chord of a minor key.
fn after_in_minor(ideas: &mut Ideas, last: &Chord, previous: Option<&Chord>) {
    let offset = ideas.offset_of(last);
    let key_name = ideas.key.to_string();

    match (offset, last.quality().family()) {
        // i
        (0, Family::Minor) => {
            ideas.offer(
                2,
                Quality::HalfDiminished7,
                90,
                "Predominant: starts a minor ii–V–i",
            );
            ideas.offer(
                5,
                Quality::Minor7,
                80,
                "Subdominant: the first step away from home",
            );
            ideas.offer(8, Quality::Major7, 75, "Drops a third to ♭VI");
            ideas.offer(
                7,
                Quality::Dominant7,
                70,
                "Dominant: leads straight back home",
            );
            ideas.offer(
                10,
                Quality::Dominant7,
                60,
                "Dominant of the relative major: heads for ♭III",
            );
            ideas.offer(
                3,
                Quality::Major7,
                55,
                "Relative major: the brighter side of the key",
            );
            ideas.offer(0, Quality::Dominant7, 45, "Secondary dominant: V7 of iv");
        }
        // ii
        (2, Family::HalfDiminished) => {
            ideas.offer(
                7,
                Quality::Dominant7Flat9,
                100,
                format!("Completes the minor ii–V: the dominant of {key_name}"),
            );
            ideas.offer(
                1,
                Quality::Dominant7,
                70,
                "Tritone substitution for V7: slides down a semitone to i",
            );
            ideas.offer(5, Quality::Minor7, 40, "Steps up to the subdominant");
        }
        // ♭III
        (3, Family::Major) => {
            ideas.offer(8, Quality::Major7, 80, "Down a fifth: ♭III–♭VI");
            ideas.offer(
                2,
                Quality::HalfDiminished7,
                75,
                "Back toward the minor ii–V",
            );
            ideas.offer(5, Quality::Minor7, 70, "Steps up to the subdominant");
            ideas.offer(7, Quality::Dominant7, 50, "Goes straight to the dominant");
        }
        // iv
        (5, Family::Minor) => {
            ideas.offer(7, Quality::Dominant7, 85, "Dominant: iv–V–i");
            ideas.offer(
                10,
                Quality::Dominant7,
                80,
                "ii–V into the relative major: iv–♭VII7–♭III",
            );
            ideas.offer(0, Quality::Minor7, 60, "Plagal return home");
            ideas.offer(
                2,
                Quality::HalfDiminished7,
                50,
                "Predominant: sets up the minor ii–V",
            );
        }
        // V
        (7, Family::Dominant) => {
            let after_two = is_chord_on(ideas, previous, 2, Family::HalfDiminished);
            let resolution = if after_two {
                "Completes the minor ii–V–i"
            } else {
                "Resolves home: V–i"
            };
            ideas.offer(0, Quality::Minor7, 100, resolution);
            ideas.offer(
                8,
                Quality::Major7,
                70,
                "Deceptive resolution: V goes to ♭VI instead of i",
            );
            ideas.offer(
                1,
                Quality::Dominant7,
                50,
                "Tritone substitution: one more dominant before home",
            );
        }
        // ♭VI
        (8, Family::Major) => {
            ideas.offer(
                7,
                Quality::Dominant7,
                85,
                "Drops a semitone to the dominant: the classic minor cadence",
            );
            ideas.offer(
                2,
                Quality::HalfDiminished7,
                70,
                "Predominant: sets up the minor ii–V",
            );
            ideas.offer(10, Quality::Dominant7, 55, "Steps up to ♭VII");
            ideas.offer(5, Quality::Minor7, 45, "Drops to the subdominant");
        }
        // ♭VII
        (10, Family::Dominant) => {
            ideas.offer(3, Quality::Major7, 100, "Resolves to the relative major");
            ideas.offer(0, Quality::Minor7, 55, "Steps up a tone to home");
            ideas.offer(8, Quality::Major7, 50, "Steps down to ♭VI");
        }
        // ♭II7, the tritone substitute for V7
        (1, Family::Dominant) => {
            ideas.offer(
                0,
                Quality::Minor7,
                100,
                "Tritone substitute resolves down a semitone to home",
            );
        }
        _ => {}
    }
}

/// Moves that work from a kind of chord wherever it sits, in or out of the key. These are what
/// make sense of secondary dominants and of ii–V pairs aimed at chords other than the tonic.
fn general_moves(ideas: &mut Ideas, last: &Chord) {
    let offset = ideas.offset_of(last);
    let quality = last.quality();
    let fifth_below = (offset + 5) % 12;
    let semitone_below = (offset + 11) % 12;
    let semitone_above = (offset + 1) % 12;

    match quality.family() {
        Family::Dominant => {
            match ideas.scale_chord_at(fifth_below) {
                Some(target) => {
                    let reason = format!(
                        "Resolves down a fifth: {} goes to {}",
                        ideas.numeral(last),
                        ideas.numeral(&target)
                    );
                    let target_is_dominant = target.quality().family() == Family::Dominant;
                    ideas.offer_chord(target, 95, reason);
                    // Away from the tonic, the chord a fifth down can be made a dominant in
                    // its turn, as in the bridge of "I Got Rhythm".
                    if fifth_below != 0 && !target_is_dominant {
                        ideas.offer(
                            fifth_below,
                            Quality::Dominant7,
                            60,
                            "Chain of dominants: keeps the cycle of fifths turning",
                        );
                    }
                }
                None => ideas.offer(
                    fifth_below,
                    Quality::Major7,
                    55,
                    "Resolves down a fifth, out of the key",
                ),
            }
            if let Some(target) = ideas.scale_chord_at(semitone_below) {
                let reason = format!(
                    "Works as a tritone substitute: slides down a semitone to {}",
                    ideas.numeral(&target)
                );
                ideas.offer_chord(target, 70, reason);
            }
        }
        Family::Minor if quality.has_seventh() => {
            // Any minor seventh can be the ii of a ii–V. The V is a fourth above it and the
            // chord they aim at is a tone below it.
            let aim = (offset + 10) % 12;
            match ideas.scale_chord_at(aim) {
                Some(target) => {
                    let reason = format!("Makes a ii–V into {}", ideas.numeral(&target));
                    ideas.offer(fifth_below, Quality::Dominant7, 60, reason);
                }
                None => ideas.offer(
                    fifth_below,
                    Quality::Dominant7,
                    35,
                    "Makes a ii–V that leaves the key",
                ),
            }
        }
        Family::HalfDiminished => {
            let aim = (offset + 10) % 12;
            match ideas.scale_chord_at(aim) {
                Some(target) => {
                    let reason = format!("Minor ii–V into {}", ideas.numeral(&target));
                    ideas.offer(fifth_below, Quality::Dominant7Flat9, 85, reason);
                }
                None => ideas.offer(
                    fifth_below,
                    Quality::Dominant7Flat9,
                    45,
                    "Minor ii–V that leaves the key",
                ),
            }
        }
        Family::Diminished => {
            if let Some(target) = ideas.scale_chord_at(semitone_above) {
                let reason = format!(
                    "Passing diminished resolves up a semitone to {}",
                    ideas.numeral(&target)
                );
                ideas.offer_chord(target, 90, reason);
            }
            if let Some(target) = ideas.scale_chord_at(semitone_below) {
                let reason = format!(
                    "Passing diminished slides down a semitone to {}",
                    ideas.numeral(&target)
                );
                ideas.offer_chord(target, 60, reason);
            }
        }
        Family::Major | Family::Minor | Family::Augmented | Family::Suspended => {}
    }
}

/// Ways back to the key, for when the rules have little to say about the last chord.
fn ways_home(ideas: &mut Ideas) {
    let key_name = ideas.key.to_string();
    let (two, tonic) = match ideas.key.mode() {
        Mode::Major => (Quality::Minor7, Quality::Major7),
        Mode::Minor => (Quality::HalfDiminished7, Quality::Minor7),
    };
    ideas.offer(
        2,
        two,
        30,
        format!("Heads back toward {key_name} with a ii–V"),
    );
    ideas.offer(
        7,
        Quality::Dominant7,
        28,
        format!("The dominant of {key_name}: one step from home"),
    );
    ideas.offer(0, tonic, 25, "Straight back home");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chords(symbols: &[&str]) -> Vec<Chord> {
        symbols
            .iter()
            .map(|symbol| symbol.parse().unwrap())
            .collect()
    }

    fn suggestions(key: &str, symbols: &[&str]) -> Vec<Suggestion> {
        let key: Key = key.parse().unwrap();
        suggest(&key, &chords(symbols))
    }

    fn names(key: &str, symbols: &[&str]) -> Vec<String> {
        suggestions(key, symbols)
            .iter()
            .map(|suggestion| suggestion.chord.to_string())
            .collect()
    }

    fn first(key: &str, symbols: &[&str]) -> (String, String) {
        let best = suggestions(key, symbols).remove(0);
        (best.chord.to_string(), best.numeral)
    }

    #[test]
    fn an_empty_progression_gets_starting_chords() {
        assert_eq!(names("C", &[]), ["Cmaj7", "Dm7", "Am7", "Fmaj7"]);
        assert_eq!(names("Cm", &[]), ["Cm7", "Dm7♭5", "Fm7", "A♭maj7"]);
    }

    #[test]
    fn two_goes_to_five_and_five_goes_to_one() {
        assert_eq!(first("C", &["Dm7"]), ("G7".into(), "V7".into()));
        assert_eq!(first("C", &["Dm7", "G7"]), ("Cmaj7".into(), "Imaj7".into()));
        assert_eq!(
            first("Eb", &["Ebmaj7", "Cm7", "Fm7"]),
            ("B♭7".into(), "V7".into())
        );
        let after_five = suggestions("C", &["Dm7", "G7"]);
        assert_eq!(after_five[0].reason, "Completes the ii–V–I");
        let without_two = suggestions("C", &["G7"]);
        assert_eq!(without_two[0].reason, "Resolves home: V–I");
    }

    #[test]
    fn the_tritone_substitute_follows_two() {
        let after_two = suggestions("Eb", &["Fm7"]);
        assert_eq!(after_two[1].chord.to_string(), "E7");
        assert_eq!(after_two[1].numeral, "♭II7");
        assert!(after_two[1].reason.contains("Tritone substitution"));
    }

    #[test]
    fn the_turnaround_is_recognised() {
        assert_eq!(first("C", &["Cmaj7"]), ("Am7".into(), "vi7".into()));
        let after_six = suggestions("C", &["Cmaj7", "Am7"]);
        assert_eq!(after_six[0].chord.to_string(), "Dm7");
        assert_eq!(after_six[0].reason, "Continues the turnaround: I–vi–ii–V");
    }

    #[test]
    fn secondary_dominants_resolve_to_their_targets() {
        // A7 in C is V7 of ii, so Dm7 comes first.
        let after_a7 = suggestions("C", &["Cmaj7", "A7"]);
        assert_eq!(after_a7[0].chord.to_string(), "Dm7");
        assert_eq!(
            after_a7[0].reason,
            "Resolves down a fifth: V7/ii goes to ii7"
        );
        assert_eq!(first("C", &["E7"]), ("Am7".into(), "vi7".into()));
        assert_eq!(first("C", &["C7"]), ("Fmaj7".into(), "IVmaj7".into()));
        assert_eq!(first("C", &["D7"]), ("G7".into(), "V7".into()));
    }

    #[test]
    fn dominants_can_chain_round_the_cycle_of_fifths() {
        let after_a7 = suggestions("C", &["A7"]);
        assert_eq!(after_a7[1].chord.to_string(), "D7");
        assert_eq!(after_a7[1].numeral, "V7/V");
        assert!(after_a7[1].reason.contains("Chain of dominants"));
        // The dominant of the key resolves; it is not turned into a chain.
        let after_g7 = names("C", &["G7"]);
        assert!(!after_g7.contains(&"C7".to_string()));
    }

    #[test]
    fn secondary_dominants_are_offered_with_their_numerals() {
        let after_one = suggestions("C", &["Cmaj7"]);
        let a7 = after_one
            .iter()
            .find(|suggestion| suggestion.chord.to_string() == "A7")
            .unwrap();
        assert_eq!(a7.numeral, "V7/ii");
        let gm7 = after_one
            .iter()
            .find(|suggestion| suggestion.chord.to_string() == "Gm7")
            .unwrap();
        assert!(gm7.reason.contains("ii–V into IV"));
    }

    #[test]
    fn a_minor_seventh_anywhere_can_start_a_two_five() {
        // Gm7 in C is the ii of a ii–V into F.
        let after = suggestions("C", &["Cmaj7", "Gm7"]);
        assert_eq!(after[0].chord.to_string(), "C7");
        assert_eq!(after[0].reason, "Makes a ii–V into IVmaj7");
    }

    #[test]
    fn tritone_substitute_and_backdoor_resolve_home() {
        assert_eq!(first("C", &["Db7"]), ("Cmaj7".into(), "Imaj7".into()));
        assert_eq!(first("C", &["Bb7"]), ("Cmaj7".into(), "Imaj7".into()));
        assert_eq!(first("C", &["Fm7"]), ("B♭7".into(), "♭VII7".into()));
    }

    #[test]
    fn borrowed_chords_are_suggested_after_four() {
        let after_four = names("C", &["Fmaj7"]);
        assert_eq!(after_four[0], "G7");
        assert!(after_four.contains(&"Fm7".to_string()));
        assert!(after_four.contains(&"B♭7".to_string()));
    }

    #[test]
    fn deceptive_resolution_is_offered_after_five() {
        let after_five = suggestions("C", &["G7"]);
        let am7 = after_five
            .iter()
            .find(|suggestion| suggestion.chord.to_string() == "Am7")
            .unwrap();
        assert!(am7.reason.contains("Deceptive"));
    }

    #[test]
    fn half_diminished_chords_start_a_minor_two_five() {
        assert_eq!(first("C", &["Bm7b5"]), ("E7♭9".into(), "V7♭9/vi".into()));
        assert_eq!(first("Cm", &["Dm7b5"]), ("G7♭9".into(), "V7♭9".into()));
        assert_eq!(first("Cm", &["Dm7b5", "G7b9"]), ("Cm7".into(), "i7".into()));
    }

    #[test]
    fn passing_diminished_chords_resolve_by_semitone() {
        let after_one = suggestions("C", &["Cmaj7"]);
        let passing = after_one
            .iter()
            .find(|suggestion| suggestion.chord.quality() == Quality::Diminished7)
            .unwrap();
        assert_eq!(passing.chord.to_string(), "C♯dim7");
        assert_eq!(passing.numeral, "♯i°7");
        assert_eq!(first("C", &["C#dim7"]), ("Dm7".into(), "ii7".into()));
    }

    #[test]
    fn minor_keys_have_their_own_moves() {
        assert_eq!(first("Cm", &["Cm7"]), ("Dm7♭5".into(), "iiø7".into()));
        assert_eq!(first("Cm", &["Bb7"]), ("E♭maj7".into(), "♭IIImaj7".into()));
        assert_eq!(first("Cm", &["Abmaj7"]), ("G7".into(), "V7".into()));
        assert_eq!(first("Cm", &["Fm7"]), ("G7".into(), "V7".into()));
    }

    #[test]
    fn the_chord_just_played_is_never_suggested() {
        for key in ["C", "Eb", "F#", "Am", "Cm"] {
            let parsed: Key = key.parse().unwrap();
            for last in parsed.diatonic_sevenths() {
                for suggestion in suggest(&parsed, &[last]) {
                    let same_root =
                        suggestion.chord.root().pitch_class() == last.root().pitch_class();
                    let same_family =
                        suggestion.chord.quality().family() == last.quality().family();
                    assert!(
                        !(same_root && same_family),
                        "{} suggested after {last} in {key}",
                        suggestion.chord
                    );
                }
            }
        }
    }

    #[test]
    fn no_chord_is_suggested_twice() {
        for key in ["C", "Eb", "Bb", "Am", "Cm"] {
            let parsed: Key = key.parse().unwrap();
            for last in parsed.diatonic_sevenths() {
                let list = suggest(&parsed, &[last]);
                assert!(list.len() >= 3, "only {} ideas after {last}", list.len());
                for (index, suggestion) in list.iter().enumerate() {
                    assert!(!suggestion.reason.is_empty());
                    assert!(!suggestion.numeral.is_empty());
                    let repeated = list[index + 1..]
                        .iter()
                        .any(|other| other.chord == suggestion.chord);
                    assert!(!repeated, "{} appears twice after {last}", suggestion.chord);
                }
            }
        }
    }

    #[test]
    fn a_chord_from_nowhere_still_gets_a_way_home() {
        let after = names("C", &["F#maj7"]);
        assert_eq!(after, ["Dm7", "G7", "Cmaj7"]);
        let after_sus = names("C", &["Esus4"]);
        assert!(after_sus.len() >= 3);
    }

    #[test]
    fn chords_are_spelled_for_the_key() {
        let after_two = names("Eb", &["Fm7"]);
        assert_eq!(after_two[0], "B♭7");
        assert!(after_two.contains(&"D♭7".to_string()));
        let in_sharps = names("E", &["F#m7"]);
        assert_eq!(in_sharps[0], "B7");
    }
}
