//! Turning a chord into keys to press: block chords, inversions, shells, rootless voicings and
//! a two-handed split.

use std::fmt;

use crate::chord::{Chord, Degree, Family};
use crate::pitch::{NoteName, Pitch, PitchClass};

/// The lowest key a block chord's root may sit on: C3.
const BLOCK_ROOT_FLOOR: i32 = 48;
/// The lowest key a rootless voicing may start on: D3. This keeps the voicing in the middle of
/// the keyboard, where close-position chords sound clear.
const ROOTLESS_FLOOR: i32 = 50;
/// The lowest key the left-hand root of a split voicing may sit on: A2.
const SPLIT_ROOT_FLOOR: i32 = 45;
/// The right hand of a split voicing starts no lower than A3, clear of the left hand.
const SPLIT_RIGHT_FLOOR: i32 = 57;
/// Middle C. An inversion whose lowest note reaches it is dropped an octave.
const MIDDLE_C: i32 = 60;

/// The ways a chord can be laid out on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoicingKind {
    /// Every chord tone stacked upwards from the root. A slash chord puts its bass note at the
    /// bottom.
    Block,
    /// The block chord with its lowest notes moved to the top: 1 for first inversion, 2 for
    /// second, and so on.
    Inversion(u8),
    /// Root, third and seventh only, for the left hand. A sixth stands in for the seventh in
    /// sixth chords.
    Shell,
    /// Rootless voicing, type A: third, fifth, seventh, ninth from the bottom. On a dominant
    /// chord the thirteenth replaces the fifth.
    RootlessA,
    /// Rootless voicing, type B: seventh, ninth, third, fifth from the bottom.
    RootlessB,
    /// Root and seventh in the left hand, everything else in the right.
    Split,
}

impl fmt::Display for VoicingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VoicingKind::Block => write!(f, "block chord"),
            VoicingKind::Inversion(1) => write!(f, "first inversion"),
            VoicingKind::Inversion(2) => write!(f, "second inversion"),
            VoicingKind::Inversion(3) => write!(f, "third inversion"),
            VoicingKind::Inversion(number) => write!(f, "inversion {number}"),
            VoicingKind::Shell => write!(f, "shell voicing"),
            VoicingKind::RootlessA => write!(f, "rootless voicing, type A"),
            VoicingKind::RootlessB => write!(f, "rootless voicing, type B"),
            VoicingKind::Split => write!(f, "two-handed split"),
        }
    }
}

/// One key to press in a voicing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoicedNote {
    /// The key.
    pub pitch: Pitch,
    /// How the note is spelled in this chord.
    pub name: NoteName,
    /// Which chord tone it is. Empty for a slash bass note that is not part of the chord.
    pub degree: Option<Degree>,
}

/// A chord laid out on the keyboard, one list of keys per hand, each from the bottom up.
///
/// One-handed voicings use a single hand: block chords and inversions are given to the right
/// hand, shells and rootless voicings to the left, which is where they are played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voicing {
    /// Which layout this is.
    pub kind: VoicingKind,
    /// Keys for the left hand; may be empty.
    pub left: Vec<VoicedNote>,
    /// Keys for the right hand; may be empty.
    pub right: Vec<VoicedNote>,
}

impl Voicing {
    /// Every key in the voicing, lowest first.
    pub fn notes(&self) -> Vec<VoicedNote> {
        let mut notes: Vec<VoicedNote> = self.left.iter().chain(&self.right).copied().collect();
        notes.sort_by_key(|note| note.pitch);
        notes
    }

    /// Every key in the voicing as pitches, lowest first.
    pub fn pitches(&self) -> Vec<Pitch> {
        self.notes().into_iter().map(|note| note.pitch).collect()
    }
}

/// Why a chord could not be voiced in the way that was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoicingError {
    /// Shell and rootless voicings are built around the seventh (or sixth), and this chord has
    /// neither.
    NeedsSeventh {
        /// The chord that was asked for.
        chord: String,
        /// The voicing that was asked for.
        kind: VoicingKind,
    },
    /// The chord does not have that many inversions.
    NoSuchInversion {
        /// The inversion asked for.
        requested: u8,
        /// The highest inversion the chord has.
        highest: u8,
    },
    /// A note fell off the end of the keyboard.
    OutOfRange,
}

impl fmt::Display for VoicingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VoicingError::NeedsSeventh { chord, kind } => write!(
                f,
                "{chord} has no seventh or sixth, so it has no {kind}; try a seventh chord"
            ),
            VoicingError::NoSuchInversion { requested, highest } => write!(
                f,
                "there is no inversion {requested} of this chord; the highest is {highest}"
            ),
            VoicingError::OutOfRange => write!(f, "the voicing does not fit on the keyboard"),
        }
    }
}

impl std::error::Error for VoicingError {}

/// A note being placed, before it is checked against the range of the keyboard.
#[derive(Debug, Clone, Copy)]
struct Placed {
    midi: i32,
    name: NoteName,
    degree: Option<Degree>,
}

/// Lays a chord out on the keyboard.
///
/// ```
/// use muse_theory::{voice, Chord, VoicingKind};
///
/// let chord: Chord = "Dm7".parse().unwrap();
/// let voicing = voice(&chord, VoicingKind::RootlessB).unwrap();
/// let keys: Vec<String> = voicing.left.iter().map(|note| note.pitch.to_string()).collect();
/// assert_eq!(keys, ["C4", "E4", "F4", "A4"]);
/// ```
pub fn voice(chord: &Chord, kind: VoicingKind) -> Result<Voicing, VoicingError> {
    let (left, right) = match kind {
        VoicingKind::Block => (Vec::new(), block(chord, true)),
        VoicingKind::Inversion(number) => (Vec::new(), inversion(chord, number)?),
        VoicingKind::Shell => (shell(chord, kind)?, Vec::new()),
        VoicingKind::RootlessA | VoicingKind::RootlessB => (rootless(chord, kind)?, Vec::new()),
        VoicingKind::Split => split(chord),
    };
    Ok(Voicing {
        kind,
        left: finish(left)?,
        right: finish(right)?,
    })
}

fn finish(placed: Vec<Placed>) -> Result<Vec<VoicedNote>, VoicingError> {
    placed
        .into_iter()
        .map(|note| {
            let pitch = Pitch::new(note.midi).ok_or(VoicingError::OutOfRange)?;
            Ok(VoicedNote {
                pitch,
                name: note.name,
                degree: note.degree,
            })
        })
        .collect()
}

/// The lowest key at or above a floor that has the given pitch class.
fn at_or_above(floor: i32, pitch_class: PitchClass) -> i32 {
    let floor_class = PitchClass::new(floor);
    floor + i32::from(floor_class.semitones_up_to(pitch_class))
}

/// A chord tone placed at a key, named as the chord spells it.
fn place(chord: &Chord, degree: Degree, midi: i32) -> Placed {
    Placed {
        midi,
        name: chord.spell_degree(degree),
        degree: Some(degree),
    }
}

/// Places tones one above another: the first at or above the floor, each of the rest on the
/// next key above the one before.
fn stack(chord: &Chord, degrees: &[Degree], floor: i32) -> Vec<Placed> {
    let mut placed = Vec::new();
    let mut next_floor = floor;
    for &degree in degrees {
        let pitch_class = chord.spell_degree(degree).pitch_class();
        let midi = at_or_above(next_floor, pitch_class);
        placed.push(place(chord, degree, midi));
        next_floor = midi + 1;
    }
    placed
}

/// All chord tones stacked from the root. With `use_bass`, a slash chord's bass note goes to
/// the bottom: by inverting if it is a chord tone, or by adding it underneath if not.
fn block(chord: &Chord, use_bass: bool) -> Vec<Placed> {
    let root_midi = at_or_above(BLOCK_ROOT_FLOOR, chord.root().pitch_class());
    let mut placed: Vec<Placed> = chord
        .quality()
        .formula()
        .into_iter()
        .map(|tone| place(chord, tone.degree, root_midi + tone.degree.semitones()))
        .collect();

    let Some(bass) = chord.bass().filter(|_| use_bass) else {
        return placed;
    };
    let bass_class = bass.pitch_class();
    let chord_tone = placed
        .iter()
        .position(|note| PitchClass::new(note.midi) == bass_class);
    match chord_tone {
        Some(position) => rotate(placed, position),
        None => {
            let below_root = at_or_above(root_midi - 12, bass_class);
            placed.insert(
                0,
                Placed {
                    midi: below_root,
                    name: bass,
                    degree: None,
                },
            );
            placed
        }
    }
}

/// Moves the lowest `count` notes up an octave, then keeps the chord below middle C.
fn rotate(mut placed: Vec<Placed>, count: usize) -> Vec<Placed> {
    for note in placed.iter_mut().take(count) {
        note.midi += 12;
    }
    placed.sort_by_key(|note| note.midi);
    let lowest = placed.first().map_or(0, |note| note.midi);
    if lowest >= MIDDLE_C {
        for note in &mut placed {
            note.midi -= 12;
        }
    }
    placed
}

fn inversion(chord: &Chord, number: u8) -> Result<Vec<Placed>, VoicingError> {
    let placed = block(chord, false);
    let highest = placed.len().saturating_sub(1) as u8;
    if number > highest {
        return Err(VoicingError::NoSuchInversion {
            requested: number,
            highest,
        });
    }
    Ok(rotate(placed, usize::from(number)))
}

/// The tone that fills the "third" slot: the third, or the fourth or second of a sus chord.
fn third_like(chord: &Chord) -> Option<Degree> {
    let quality = chord.quality();
    quality
        .degree(3)
        .or_else(|| quality.degree(4))
        .or_else(|| quality.degree(2))
}

/// The tone that fills the "seventh" slot: the seventh, or the sixth of a sixth chord.
fn seventh_like(chord: &Chord) -> Option<Degree> {
    let quality = chord.quality();
    quality.degree(7).or_else(|| quality.degree(6))
}

fn needs_seventh(chord: &Chord, kind: VoicingKind) -> VoicingError {
    VoicingError::NeedsSeventh {
        chord: chord.without_bass().to_string(),
        kind,
    }
}

fn shell(chord: &Chord, kind: VoicingKind) -> Result<Vec<Placed>, VoicingError> {
    let third = third_like(chord).ok_or_else(|| needs_seventh(chord, kind))?;
    let seventh = seventh_like(chord).ok_or_else(|| needs_seventh(chord, kind))?;
    let root_midi = at_or_above(BLOCK_ROOT_FLOOR, chord.root().pitch_class());
    Ok([Degree::ROOT, third, seventh]
        .into_iter()
        .map(|degree| place(chord, degree, root_midi + degree.semitones()))
        .collect())
}

/// The four tones of a rootless voicing: third, fifth, seventh and ninth, each in the form
/// this chord calls for.
fn rootless_tones(chord: &Chord, kind: VoicingKind) -> Result<[Degree; 4], VoicingError> {
    let quality = chord.quality();
    let third = third_like(chord).ok_or_else(|| needs_seventh(chord, kind))?;
    let seventh = seventh_like(chord).ok_or_else(|| needs_seventh(chord, kind))?;
    let ninth = quality.degree(9).unwrap_or(Degree::new(9, 0));

    let natural_fifth = Degree::new(5, 0);
    let has_third = quality.degree(3).is_some();
    let fifth = match (quality.degree(13), quality.degree(5)) {
        // A chord with a thirteenth of its own uses it in place of the fifth.
        (Some(thirteenth), _) => thirteenth,
        // A plain dominant takes the thirteenth too: this is the standard jazz voicing, and it
        // keeps the hand away from the ninth.
        (None, Some(fifth)) if fifth == natural_fifth => {
            if quality.family() == Family::Dominant && has_third {
                Degree::new(13, 0)
            } else {
                fifth
            }
        }
        (None, Some(altered_fifth)) => altered_fifth,
        (None, None) => natural_fifth,
    };
    Ok([third, fifth, seventh, ninth])
}

fn rootless(chord: &Chord, kind: VoicingKind) -> Result<Vec<Placed>, VoicingError> {
    let [third, fifth, seventh, ninth] = rootless_tones(chord, kind)?;
    let order = match kind {
        VoicingKind::RootlessB => [seventh, ninth, third, fifth],
        _ => [third, fifth, seventh, ninth],
    };
    Ok(stack(chord, &order, ROOTLESS_FLOOR))
}

fn split(chord: &Chord) -> (Vec<Placed>, Vec<Placed>) {
    let root_midi = at_or_above(SPLIT_ROOT_FLOOR, chord.root().pitch_class());
    let seventh = seventh_like(chord);

    let mut left = vec![place(chord, Degree::ROOT, root_midi)];
    if let Some(seventh) = seventh {
        left.push(place(chord, seventh, root_midi + seventh.semitones()));
    }

    let remaining: Vec<Degree> = chord
        .quality()
        .formula()
        .into_iter()
        .map(|tone| tone.degree)
        .filter(|&degree| !degree.is_root() && Some(degree) != seventh)
        .collect();
    let left_top = left.last().map_or(root_midi, |note| note.midi);
    let right = stack(chord, &remaining, SPLIT_RIGHT_FLOOR.max(left_top + 1));
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        text.parse().unwrap()
    }

    fn keys(notes: &[VoicedNote]) -> String {
        let names: Vec<String> = notes
            .iter()
            .map(|note| note.pitch.spelled(note.name))
            .collect();
        names.join(" ")
    }

    fn right_hand(symbol: &str, kind: VoicingKind) -> String {
        keys(&voice(&chord(symbol), kind).unwrap().right)
    }

    fn left_hand(symbol: &str, kind: VoicingKind) -> String {
        keys(&voice(&chord(symbol), kind).unwrap().left)
    }

    #[test]
    fn block_chords_stack_from_the_root() {
        assert_eq!(right_hand("C", VoicingKind::Block), "C3 E3 G3");
        assert_eq!(right_hand("Ebmaj7", VoicingKind::Block), "E♭3 G3 B♭3 D4");
        assert_eq!(right_hand("Bm7b5", VoicingKind::Block), "B3 D4 F4 A4");
        assert_eq!(right_hand("C9", VoicingKind::Block), "C3 E3 G3 B♭3 D4");
        assert_eq!(right_hand("C13", VoicingKind::Block), "C3 E3 G3 B♭3 D4 A4");
        assert!(voice(&chord("C"), VoicingKind::Block)
            .unwrap()
            .left
            .is_empty());
    }

    #[test]
    fn block_chords_put_a_slash_bass_at_the_bottom() {
        // A chord tone in the bass is an inversion.
        assert_eq!(right_hand("C/E", VoicingKind::Block), "E3 G3 C4");
        assert_eq!(right_hand("D/F#", VoicingKind::Block), "F♯3 A3 D4");
        // Any other bass note is added underneath.
        assert_eq!(right_hand("C/D", VoicingKind::Block), "D2 C3 E3 G3");
        let voicing = voice(&chord("C/D"), VoicingKind::Block).unwrap();
        assert_eq!(voicing.right[0].degree, None);
    }

    #[test]
    fn inversions_move_the_bottom_notes_to_the_top() {
        assert_eq!(right_hand("C", VoicingKind::Inversion(0)), "C3 E3 G3");
        assert_eq!(right_hand("C", VoicingKind::Inversion(1)), "E3 G3 C4");
        assert_eq!(right_hand("C", VoicingKind::Inversion(2)), "G3 C4 E4");
        assert_eq!(
            right_hand("Bbm7", VoicingKind::Inversion(1)),
            "D♭3 F3 A♭3 B♭3"
        );
        assert_eq!(
            right_hand("Cmaj7", VoicingKind::Inversion(3)),
            "B3 C4 E4 G4"
        );
    }

    #[test]
    fn inversions_stay_below_middle_c_at_the_bottom() {
        // Third inversion of B7 would start on A4; it is dropped an octave.
        assert_eq!(right_hand("B7", VoicingKind::Inversion(3)), "A3 B3 D♯4 F♯4");
    }

    #[test]
    fn asking_for_an_inversion_the_chord_does_not_have_is_an_error() {
        let error = voice(&chord("C"), VoicingKind::Inversion(3)).unwrap_err();
        assert_eq!(
            error,
            VoicingError::NoSuchInversion {
                requested: 3,
                highest: 2
            }
        );
        assert!(voice(&chord("C7"), VoicingKind::Inversion(3)).is_ok());
    }

    #[test]
    fn shells_are_root_third_and_seventh() {
        assert_eq!(left_hand("Ebmaj7", VoicingKind::Shell), "E♭3 G3 D4");
        assert_eq!(left_hand("G7", VoicingKind::Shell), "G3 B3 F4");
        assert_eq!(left_hand("Dm9", VoicingKind::Shell), "D3 F3 C4");
        // A sixth chord uses its sixth; a sus chord uses its fourth.
        assert_eq!(left_hand("C6", VoicingKind::Shell), "C3 E3 A3");
        assert_eq!(left_hand("C7sus4", VoicingKind::Shell), "C3 F3 B♭3");
        let voicing = voice(&chord("G7"), VoicingKind::Shell).unwrap();
        assert!(voicing.right.is_empty());
    }

    #[test]
    fn shells_and_rootless_voicings_need_a_seventh() {
        for kind in [
            VoicingKind::Shell,
            VoicingKind::RootlessA,
            VoicingKind::RootlessB,
        ] {
            let error = voice(&chord("C"), kind).unwrap_err();
            assert!(matches!(error, VoicingError::NeedsSeventh { .. }));
            assert!(error.to_string().contains("no seventh"));
        }
    }

    #[test]
    fn rootless_type_a_is_three_five_seven_nine() {
        assert_eq!(left_hand("Cmaj7", VoicingKind::RootlessA), "E3 G3 B3 D4");
        assert_eq!(left_hand("Ebmaj7", VoicingKind::RootlessA), "G3 B♭3 D4 F4");
        assert_eq!(left_hand("Dm7", VoicingKind::RootlessA), "F3 A3 C4 E4");
        assert_eq!(left_hand("C6", VoicingKind::RootlessA), "E3 G3 A3 D4");
    }

    #[test]
    fn rootless_type_b_is_seven_nine_three_five() {
        assert_eq!(left_hand("Dm7", VoicingKind::RootlessB), "C4 E4 F4 A4");
        assert_eq!(left_hand("Cmaj7", VoicingKind::RootlessB), "B3 D4 E4 G4");
    }

    #[test]
    fn rootless_dominants_use_the_thirteenth() {
        // The classic ii-V-I in C: Dm7 (type B above), G7 type A, Cmaj7.
        assert_eq!(left_hand("G7", VoicingKind::RootlessA), "B3 E4 F4 A4");
        assert_eq!(left_hand("G7", VoicingKind::RootlessB), "F3 A3 B3 E4");
        assert_eq!(left_hand("G13", VoicingKind::RootlessB), "F3 A3 B3 E4");
    }

    #[test]
    fn rootless_voicings_keep_the_chord_s_alterations() {
        assert_eq!(left_hand("G7b9", VoicingKind::RootlessB), "F3 A♭3 B3 E4");
        assert_eq!(left_hand("G7alt", VoicingKind::RootlessB), "F3 A♯3 B3 E♭4");
        assert_eq!(left_hand("Dm7b5", VoicingKind::RootlessA), "F3 A♭3 C4 E4");
        assert_eq!(left_hand("G7#5", VoicingKind::RootlessA), "B3 D♯4 F4 A4");
    }

    #[test]
    fn split_puts_root_and_seventh_in_the_left_hand() {
        let voicing = voice(&chord("Ebmaj7"), VoicingKind::Split).unwrap();
        assert_eq!(keys(&voicing.left), "E♭3 D4");
        assert_eq!(keys(&voicing.right), "G4 B♭4");

        let ninth = voice(&chord("Dm9"), VoicingKind::Split).unwrap();
        assert_eq!(keys(&ninth.left), "D3 C4");
        assert_eq!(keys(&ninth.right), "F4 A4 E5");

        let triad = voice(&chord("C"), VoicingKind::Split).unwrap();
        assert_eq!(keys(&triad.left), "C3");
        assert_eq!(keys(&triad.right), "E4 G4");
    }

    #[test]
    fn all_notes_lists_both_hands_from_the_bottom() {
        let voicing = voice(&chord("Ebmaj7"), VoicingKind::Split).unwrap();
        let midi: Vec<u8> = voicing.pitches().iter().map(|pitch| pitch.midi()).collect();
        assert_eq!(midi, [51, 62, 67, 70]);
    }

    #[test]
    fn every_chord_can_be_voiced_on_every_root_within_the_keyboard() {
        use crate::chord::Quality;
        let kinds = [
            VoicingKind::Block,
            VoicingKind::Inversion(1),
            VoicingKind::Shell,
            VoicingKind::RootlessA,
            VoicingKind::RootlessB,
            VoicingKind::Split,
        ];
        for value in 0..12 {
            let root = PitchClass::new(value).default_name();
            for &quality in Quality::ALL {
                let chord = Chord::new(root, quality);
                for kind in kinds {
                    let Ok(voicing) = voice(&chord, kind) else {
                        // Only triads may be refused, and only for seventh-based voicings.
                        assert!(seventh_like(&chord).is_none(), "{chord} {kind}");
                        continue;
                    };
                    let pitches = voicing.pitches();
                    assert!(pitches.len() >= 3, "{chord} {kind}");
                    let lowest = pitches[0].midi();
                    let highest = pitches[pitches.len() - 1].midi();
                    assert!(lowest >= 36, "{chord} {kind} starts at {lowest}");
                    assert!(highest <= 96, "{chord} {kind} reaches {highest}");
                    for note in voicing.notes() {
                        assert_eq!(note.name.pitch_class(), note.pitch.pitch_class());
                    }
                }
            }
        }
    }
}
