//! Chord shapes for the guitar in standard tuning: which fret of which string, and which finger
//! presses it.
//!
//! [`guitar_shapes`] searches the neck for every playable way to sound a chord and keeps a few
//! good ones at different places on the neck. A shape is playable when its lowest note is the
//! chord's bass, it holds every tone the chord cannot do without, it fits under four fingers
//! (with the first finger laid across the strings as a barre where that helps) and it reaches
//! across no more than four frets. [`progression_shapes`] then picks one shape for each chord of
//! a progression so that the hand moves as little as it can.

use std::collections::HashSet;

use crate::chord::{Chord, Degree};
use crate::pitch::{NoteName, Pitch, PitchClass};

/// The open strings in standard tuning, as MIDI notes, lowest string first: E2 A2 D3 G3 B3 E4.
pub const STANDARD_TUNING: [u8; 6] = [40, 45, 50, 55, 59, 64];
/// The strings' names, lowest first, as tab writes them.
pub const STRING_NAMES: [&str; 6] = ["E", "A", "D", "G", "B", "e"];

/// The highest fret a shape may use.
const HIGHEST_FRET: u8 = 15;
/// How far the hand stretches: the highest fretted note is at most this many frets above the
/// lowest.
const STRETCH: u8 = 3;
/// Open strings are used only when no fret above this one is pressed.
const OPEN_UP_TO: u8 = 4;
/// How many shapes are given for a chord.
const MAX_SHAPES: usize = 5;
/// The fewest strings a shape sounds.
const FEWEST_STRINGS: usize = 4;

/// The first finger laid flat across several strings at one fret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Barre {
    /// The fret.
    pub fret: u8,
    /// The lowest string it covers, counting from 0 for the low E.
    pub from: usize,
    /// The highest string it covers.
    pub to: usize,
}

/// One string of a shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuitarString {
    /// The fret pressed: 0 for the open string, `None` when the string is not played.
    pub fret: Option<u8>,
    /// The finger that presses it, 1 (first finger) to 4 (little finger); `None` for an open
    /// or unplayed string.
    pub finger: Option<u8>,
    /// The note it sounds, spelled for the chord.
    pub note: Option<NoteName>,
    /// Which chord tone it is; `None` for a slash bass that is not a chord tone.
    pub degree: Option<Degree>,
    /// The note as a pitch.
    pub pitch: Option<Pitch>,
}

/// A way to play a chord on the guitar.
#[derive(Debug, Clone, PartialEq)]
pub struct GuitarShape {
    /// The six strings, the low E first.
    pub strings: [GuitarString; 6],
    /// The barre, when the first finger covers more than one string.
    pub barre: Option<Barre>,
    /// How good a shape it is: lower is better. Full, easy shapes holding every chord tone
    /// score lowest.
    pub cost: f32,
}

impl GuitarShape {
    /// The frets, the low E first; `None` for a string that is not played.
    pub fn frets(&self) -> [Option<u8>; 6] {
        self.strings.map(|string| string.fret)
    }

    /// The lowest fret pressed, or 0 when every string played is open.
    pub fn lowest_fret(&self) -> u8 {
        self.strings
            .iter()
            .filter_map(|string| string.fret)
            .filter(|&fret| fret > 0)
            .min()
            .unwrap_or(0)
    }

    /// The highest fret pressed.
    pub fn highest_fret(&self) -> u8 {
        self.strings
            .iter()
            .filter_map(|string| string.fret)
            .max()
            .unwrap_or(0)
    }

    /// Whether any string is played open.
    pub fn has_open_strings(&self) -> bool {
        self.strings.iter().any(|string| string.fret == Some(0))
    }

    /// Where the hand is on the neck: 0 for an open-position shape, or else the fret of the
    /// first finger.
    pub fn position(&self) -> u8 {
        if self.has_open_strings() {
            0
        } else {
            self.lowest_fret()
        }
    }

    /// The notes sounded, lowest string first.
    pub fn pitches(&self) -> Vec<Pitch> {
        self.strings
            .iter()
            .filter_map(|string| string.pitch)
            .collect()
    }

    /// A short description: "Open position", "Barre at fret 3" (when the first finger lies
    /// across four strings or more) or "Fret 5".
    pub fn label(&self) -> String {
        if self.has_open_strings() {
            "Open position".to_string()
        } else if let Some(barre) = self.barre.filter(|barre| barre.to - barre.from >= 3) {
            format!("Barre at fret {}", barre.fret)
        } else {
            format!("Fret {}", self.lowest_fret())
        }
    }

    /// The shape as chord charts write it, low E first: `x32010` for open C. Frets above 9 are
    /// put in brackets.
    pub fn diagram(&self) -> String {
        self.strings
            .iter()
            .map(|string| match string.fret {
                None => "x".to_string(),
                Some(fret) if fret > 9 => format!("({fret})"),
                Some(fret) => fret.to_string(),
            })
            .collect()
    }
}

/// The tones of a chord a shape must hold, and those it may hold.
struct Wanted {
    bass: PitchClass,
    /// Every tone the shape may sound, with its spelling and degree.
    allowed: Vec<(PitchClass, NoteName, Option<Degree>)>,
    /// The tones it must sound.
    required: Vec<PitchClass>,
    /// Tones it may leave out, counted against it when it does.
    optional: Vec<PitchClass>,
}

impl Wanted {
    fn new(chord: &Chord, strict: bool) -> Wanted {
        let tones = chord.tones();
        let formula = chord.quality().formula();
        let mut allowed: Vec<(PitchClass, NoteName, Option<Degree>)> = tones
            .iter()
            .map(|tone| (tone.note.pitch_class(), tone.note, Some(tone.degree)))
            .collect();
        let mut required = Vec::new();
        let mut optional = Vec::new();
        for (tone, formula_tone) in tones.iter().zip(&formula) {
            let degree = tone.degree;
            // When nothing fits, keep only what says what the chord is: the root, the third
            // (or suspended fourth), the seventh or sixth, and any altered tone.
            let essential = degree.is_root()
                || matches!(degree.number(), 3 | 6 | 7)
                || (degree.number() == 4 && !tones.iter().any(|t| t.degree.number() == 3))
                || (degree.number() == 2 && !tones.iter().any(|t| t.degree.number() == 3))
                || degree.alteration() != 0;
            let must = if strict {
                !formula_tone.optional
            } else {
                essential
            };
            if must {
                required.push(tone.note.pitch_class());
            } else {
                optional.push(tone.note.pitch_class());
            }
        }
        let bass = chord.bass_pitch_class();
        if let Some(name) = chord.bass() {
            if !allowed.iter().any(|(pc, _, _)| *pc == bass) {
                allowed.push((bass, name, None));
            }
            if !required.contains(&bass) {
                required.push(bass);
            }
        }
        Wanted {
            bass,
            allowed,
            required,
            optional,
        }
    }

    fn allows(&self, pitch_class: PitchClass) -> bool {
        self.allowed.iter().any(|(pc, _, _)| *pc == pitch_class)
    }

    fn spelling(&self, pitch_class: PitchClass) -> Option<(NoteName, Option<Degree>)> {
        self.allowed
            .iter()
            .find(|(pc, _, _)| *pc == pitch_class)
            .map(|&(_, name, degree)| (name, degree))
    }
}

/// Good ways to play a chord in standard tuning, from the bottom of the neck up.
///
/// Up to five shapes come back, each at a different place on the neck. A chord with too many
/// tones for any shape to hold them all is given shapes that keep the tones that matter (root,
/// third, seventh, any altered tone). The list is empty only for a chord no shape can play.
pub fn guitar_shapes(chord: &Chord) -> Vec<GuitarShape> {
    let mut found = search(&Wanted::new(chord, true));
    if found.is_empty() {
        found = search(&Wanted::new(chord, false));
    }
    found.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    // The best shape at each place on the neck, best first, two frets apart at least.
    let mut chosen: Vec<GuitarShape> = Vec::new();
    for shape in found {
        let position = i32::from(shape.position());
        if chosen
            .iter()
            .all(|other| (i32::from(other.position()) - position).abs() >= 2)
        {
            chosen.push(shape);
        }
        if chosen.len() == MAX_SHAPES {
            break;
        }
    }
    chosen.sort_by_key(|shape| (shape.position(), shape.lowest_fret()));
    chosen
}

/// Every playable shape for the chord, scored.
fn search(wanted: &Wanted) -> Vec<GuitarShape> {
    let mut seen: HashSet<[Option<u8>; 6]> = HashSet::new();
    let mut shapes = Vec::new();
    for start in 1..=HIGHEST_FRET - STRETCH {
        // What each string can play with the hand here: nothing, its open string when the
        // hand is low enough, or a chord tone within reach.
        let options: Vec<Vec<Option<u8>>> = STANDARD_TUNING
            .iter()
            .map(|&open| {
                let mut choices = vec![None];
                let sounds = |fret: u8| wanted.allows(PitchClass::new(i32::from(open + fret)));
                if start <= OPEN_UP_TO && sounds(0) {
                    choices.push(Some(0));
                }
                for fret in start..=start + STRETCH {
                    if sounds(fret) {
                        choices.push(Some(fret));
                    }
                }
                choices
            })
            .collect();
        let mut frets = [None; 6];
        walk(&options, 0, &mut frets, &mut |frets| {
            if seen.contains(frets) {
                return;
            }
            if let Some(shape) = shape_of(frets, wanted) {
                seen.insert(*frets);
                shapes.push(shape);
            }
        });
    }
    shapes
}

/// Tries every combination of the strings' options.
fn walk(
    options: &[Vec<Option<u8>>],
    string: usize,
    frets: &mut [Option<u8>; 6],
    found: &mut dyn FnMut(&[Option<u8>; 6]),
) {
    if string == options.len() {
        found(frets);
        return;
    }
    for &choice in &options[string] {
        frets[string] = choice;
        walk(options, string + 1, frets, found);
    }
}

/// The shape for a set of frets, if it is playable and holds the chord.
fn shape_of(frets: &[Option<u8>; 6], wanted: &Wanted) -> Option<GuitarShape> {
    let played: Vec<usize> = (0..6).filter(|&string| frets[string].is_some()).collect();
    if played.len() < FEWEST_STRINGS {
        return None;
    }
    let (low, high) = (played[0], played[played.len() - 1]);
    // At most one string left out between the lowest and highest strings played.
    let gaps = (high - low + 1) - played.len();
    if gaps > 1 {
        return None;
    }
    let pitch_class = |string: usize| {
        PitchClass::new(i32::from(
            STANDARD_TUNING[string] + frets[string].unwrap_or(0),
        ))
    };
    if pitch_class(low) != wanted.bass {
        return None;
    }
    let sounded: Vec<PitchClass> = played.iter().map(|&string| pitch_class(string)).collect();
    if !wanted.required.iter().all(|pc| sounded.contains(pc)) {
        return None;
    }

    // The fretted strings, and whether they fit under the hand.
    let fretted: Vec<(usize, u8)> = played
        .iter()
        .map(|&string| (string, frets[string].unwrap_or(0)))
        .filter(|&(_, fret)| fret > 0)
        .collect();
    let mut fingers = [None; 6];
    let mut barre = None;
    if let Some(&lowest) = fretted.iter().map(|(_, fret)| fret).min() {
        let highest = fretted
            .iter()
            .map(|&(_, fret)| fret)
            .max()
            .unwrap_or(lowest);
        if highest - lowest > STRETCH {
            return None;
        }
        // Open strings ring under a hand at the bottom of the neck, not under one higher up.
        if highest > OPEN_UP_TO && played.iter().any(|&string| frets[string] == Some(0)) {
            return None;
        }
        let at_lowest: Vec<usize> = fretted
            .iter()
            .filter(|&&(_, fret)| fret == lowest)
            .map(|&(string, _)| string)
            .collect();
        // The first finger can lie across the strings at the lowest fret when every string
        // between them is pressed at that fret or higher.
        let can_barre = at_lowest.len() > 1
            && (at_lowest[0]..=at_lowest[at_lowest.len() - 1])
                .all(|string| frets[string].is_some_and(|fret| fret >= lowest));
        let mut rest: Vec<(usize, u8)> = if can_barre {
            barre = Some(Barre {
                fret: lowest,
                from: at_lowest[0],
                to: at_lowest[at_lowest.len() - 1],
            });
            for &string in &at_lowest {
                fingers[string] = Some(1);
            }
            fretted
                .iter()
                .copied()
                .filter(|&(_, fret)| fret != lowest)
                .collect()
        } else {
            fretted.clone()
        };
        let first = if can_barre { 2 } else { 1 };
        if first as usize + rest.len() > 5 {
            return None;
        }
        // Fingers go up with the frets; on one fret, from the low string up. Each finger sits
        // over its own fret where it can.
        rest.sort_by_key(|&(string, fret)| (fret, string));
        let mut previous = first - 1;
        for (index, &(string, fret)) in rest.iter().enumerate() {
            let left = (rest.len() - index - 1) as u8;
            let natural = 1 + fret - lowest;
            let finger = natural.max(previous + 1).min(4 - left);
            fingers[string] = Some(finger);
            previous = finger;
        }
    }

    // The score: lower is better.
    let mut cost = 0.0_f32;
    cost -= 2.0 * played.len() as f32;
    cost += 3.0 * gaps as f32;
    cost += wanted
        .optional
        .iter()
        .filter(|pc| !sounded.contains(pc))
        .count() as f32;
    if barre.is_some() {
        cost += 1.0;
    }
    let pressed = fingers.iter().flatten().count();
    let distinct_fingers = {
        let mut used: Vec<u8> = fingers.iter().flatten().copied().collect();
        used.dedup();
        used.sort_unstable();
        used.dedup();
        used.len()
    };
    cost += 0.5 * distinct_fingers as f32 + 0.1 * pressed as f32;
    if let (Some(lowest), Some(highest)) = (
        fretted.iter().map(|&(_, fret)| fret).min(),
        fretted.iter().map(|&(_, fret)| fret).max(),
    ) {
        // The frets are wider at the bottom of the neck, so a stretch there is harder.
        let reach = if lowest < 5 { 1.0 } else { 0.5 };
        cost += reach * f32::from(highest - lowest);
    }
    // A bass note doubled an octave up on the next string is muddy; strings left out at the
    // top thin the sound a little.
    cost += 0.3 * (5 - high) as f32;

    let strings = std::array::from_fn(|string| match frets[string] {
        None => GuitarString {
            fret: None,
            finger: None,
            note: None,
            degree: None,
            pitch: None,
        },
        Some(fret) => {
            let pitch_class = pitch_class(string);
            let (note, degree) = wanted
                .spelling(pitch_class)
                .map_or((pitch_class.default_name(), None), |(n, d)| (n, d));
            GuitarString {
                fret: Some(fret),
                finger: fingers[string],
                note: Some(note),
                degree,
                pitch: Pitch::new(i32::from(STANDARD_TUNING[string] + fret)),
            }
        }
    });
    Some(GuitarShape {
        strings,
        barre,
        cost,
    })
}

/// For each chord of a progression, its shapes and which of them to play, chosen so that the
/// hand moves as little as it can from chord to chord while playing good shapes.
///
/// Each item is the chord's shapes (as [`guitar_shapes`] gives them) and the index of the one
/// chosen; a chord with no shape has `None`.
pub fn progression_shapes(chords: &[Chord]) -> Vec<(Vec<GuitarShape>, Option<usize>)> {
    let shapes: Vec<Vec<GuitarShape>> = chords.iter().map(guitar_shapes).collect();
    // The cheapest way to reach each shape of each chord: (total cost, shape before it).
    let centre = |shape: &GuitarShape| {
        let frets: Vec<f32> = shape
            .strings
            .iter()
            .filter_map(|string| string.fret)
            .map(f32::from)
            .collect();
        frets.iter().sum::<f32>() / frets.len().max(1) as f32
    };
    let mut best: Vec<Vec<(f32, Option<usize>)>> = Vec::with_capacity(chords.len());
    let mut last_with_shapes: Option<usize> = None;
    for (index, options) in shapes.iter().enumerate() {
        let row: Vec<(f32, Option<usize>)> = options
            .iter()
            .map(|shape| match last_with_shapes {
                None => (shape.cost, None),
                Some(before) => shapes[before]
                    .iter()
                    .enumerate()
                    .map(|(from, other)| {
                        let moved = (centre(shape) - centre(other)).abs();
                        (best[before][from].0 + shape.cost + 1.5 * moved, Some(from))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap_or((shape.cost, None)),
            })
            .collect();
        if !row.is_empty() {
            last_with_shapes = Some(index);
        }
        best.push(row);
    }
    // Walk back from the cheapest last shape.
    let mut chosen: Vec<Option<usize>> = vec![None; chords.len()];
    let mut at = last_with_shapes.and_then(|index| {
        best[index]
            .iter()
            .enumerate()
            .min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))
            .map(|(shape, _)| (index, shape))
    });
    while let Some((index, shape)) = at {
        chosen[index] = Some(shape);
        at = best[index][shape].1.and_then(|from| {
            (0..index)
                .rev()
                .find(|&before| !shapes[before].is_empty())
                .map(|before| (before, from))
        });
    }
    shapes.into_iter().zip(chosen).collect()
}

/// A progression written as guitar tab, four chords to a line: for each line, the chord
/// symbols above and then the six strings, high e first.
///
/// `columns` gives each chord's symbol and the frets of its chosen shape (low E first), or
/// `None` when it has no shape; such a chord is written over empty strings.
pub fn tab(columns: &[(String, Option<[Option<u8>; 6]>)]) -> Vec<Vec<String>> {
    const PER_LINE: usize = 4;
    columns
        .chunks(PER_LINE)
        .map(|line| {
            let width = |symbol: &str| symbol.chars().count().max(2) + 4;
            let mut names = String::from("  ");
            let mut strings: Vec<String> = (0..6)
                .rev()
                .map(|string| format!("{}|", STRING_NAMES[string]))
                .collect();
            for (symbol, frets) in line {
                let wide = width(symbol);
                names.push_str(&format!(" {symbol:<w$}", w = wide + 1));
                for (row, string) in (0..6).rev().enumerate() {
                    let mark = match frets {
                        Some(frets) => {
                            frets[string].map_or("x".to_string(), |fret| fret.to_string())
                        }
                        None => "-".to_string(),
                    };
                    let dashes = wide - mark.chars().count();
                    strings[row].push('-');
                    strings[row].push_str(&mark);
                    strings[row].push_str(&"-".repeat(dashes));
                    strings[row].push('|');
                }
            }
            let mut lines = vec![names.trim_end().to_string()];
            lines.extend(strings);
            lines
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(symbol: &str) -> Chord {
        symbol.parse().unwrap()
    }

    fn diagrams(symbol: &str) -> Vec<String> {
        guitar_shapes(&chord(symbol))
            .iter()
            .map(GuitarShape::diagram)
            .collect()
    }

    #[test]
    fn open_chords_come_first() {
        assert_eq!(diagrams("C")[0], "x32010");
        assert_eq!(diagrams("G")[0], "320003");
        assert_eq!(diagrams("D")[0].trim_start_matches('x'), "0232");
        assert_eq!(diagrams("E")[0], "022100");
        assert_eq!(diagrams("Am")[0], "x02210");
    }

    #[test]
    fn barre_chords_are_found_higher_up() {
        let shapes = guitar_shapes(&chord("F"));
        let barre = shapes
            .iter()
            .find(|shape| shape.diagram() == "133211")
            .expect("the E-shape barre F");
        assert_eq!(
            barre.barre,
            Some(Barre {
                fret: 1,
                from: 0,
                to: 5
            })
        );
        let fingers: Vec<Option<u8>> = barre.strings.iter().map(|string| string.finger).collect();
        assert_eq!(
            fingers,
            [Some(1), Some(3), Some(4), Some(2), Some(1), Some(1)]
        );
        assert_eq!(barre.label(), "Barre at fret 1");
    }

    #[test]
    fn open_shapes_get_the_usual_fingers() {
        let c = &guitar_shapes(&chord("C"))[0];
        let fingers: Vec<Option<u8>> = c.strings.iter().map(|string| string.finger).collect();
        assert_eq!(fingers, [None, Some(3), Some(2), None, Some(1), None]);
        assert_eq!(c.label(), "Open position");
    }

    #[test]
    fn every_shape_starts_on_the_bass_and_holds_the_chord() {
        for symbol in [
            "Cmaj7", "Dm7", "G7", "Bm7♭5", "F♯dim7", "E♭6", "A♭maj7", "C/E", "G13", "D7♯9",
        ] {
            let chord = chord(symbol);
            let shapes = guitar_shapes(&chord);
            assert!(!shapes.is_empty(), "{symbol} has shapes");
            for shape in &shapes {
                let pitches = shape.pitches();
                assert_eq!(
                    pitches[0].pitch_class(),
                    chord.bass_pitch_class(),
                    "{symbol} {}",
                    shape.diagram()
                );
                assert!(pitches.len() >= 4);
                assert!(shape.highest_fret() <= HIGHEST_FRET);
                let fingers = shape
                    .strings
                    .iter()
                    .filter_map(|string| string.finger)
                    .max()
                    .unwrap_or(0);
                assert!(fingers <= 4, "{symbol} {}", shape.diagram());
                for pitch in pitches {
                    assert!(
                        chord.contains(pitch.pitch_class())
                            || pitch.pitch_class() == chord.bass_pitch_class(),
                        "{symbol} {}",
                        shape.diagram()
                    );
                }
            }
        }
    }

    #[test]
    fn shapes_spread_up_the_neck() {
        let positions: Vec<u8> = guitar_shapes(&chord("Cmaj7"))
            .iter()
            .map(GuitarShape::position)
            .collect();
        assert!(positions.len() >= 3, "{positions:?}");
        assert!(
            positions.windows(2).all(|pair| pair[1] >= pair[0] + 2),
            "{positions:?}"
        );
    }

    #[test]
    fn a_progression_stays_in_one_place() {
        let chords = [chord("Dm7"), chord("G7"), chord("Cmaj7")];
        let chosen = progression_shapes(&chords);
        let positions: Vec<i32> = chosen
            .iter()
            .map(|(shapes, index)| i32::from(shapes[index.unwrap()].lowest_fret()))
            .collect();
        assert!(
            positions
                .windows(2)
                .all(|pair| (pair[1] - pair[0]).abs() <= 3),
            "{positions:?}"
        );
    }

    #[test]
    fn tab_writes_four_chords_a_line() {
        let c = guitar_shapes(&chord("C"))[0].frets();
        let g = guitar_shapes(&chord("G"))[0].frets();
        let lines = tab(&[
            ("C".to_string(), Some(c)),
            ("G".to_string(), Some(g)),
            ("C".to_string(), Some(c)),
            ("G".to_string(), Some(g)),
            ("C".to_string(), None),
        ]);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0][1], "e|-0-----|-3-----|-0-----|-3-----|");
        assert_eq!(lines[0][6], "E|-x-----|-3-----|-x-----|-3-----|");
        assert!(lines[0][0].starts_with("   C"));
        // Each chord's name sits over its own bar.
        let bar = lines[0][1].match_indices('|').nth(1).unwrap().0;
        assert_eq!(lines[0][0].find('G'), Some(bar + 2));
        assert_eq!(lines[1][1], "e|-------|");
    }
}
