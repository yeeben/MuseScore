//! A band to practise with: what the bass, the chords and the drums play in each bar of a
//! progression, in one of a few styles.
//!
//! [`backing()`] answers, for every chord of a progression, [`VERSIONS`] versions of its bar.
//! The playing takes them in turn, so that a chord repeated or looped does not sound the same
//! every time round. Each version is a list of [`Hit`]s: when in the bar something sounds, for
//! how long, and how hard.
//!
//! - The **bass**'s hits carry their notes. It plays the root, or the slash bass, on the first
//!   beat, and in the swing style walks a note a beat from there towards the next chord, which
//!   it reaches through a half step.
//! - The **chord**'s hits carry no notes: they are played with whatever keys the chord is shown
//!   with, its voicing on the piano or its shape on the guitar.
//! - The **drums** are named by their [`Part`].
//!
//! Times are in beats from the start of the bar. A swung eighth note falls two thirds of the
//! way through its beat.
//!
//! ```
//! use muse_theory::backing::{bar, Part, Style};
//! use muse_theory::Chord;
//!
//! let dm7: Chord = "Dm7".parse().unwrap();
//! let g7: Chord = "G7".parse().unwrap();
//! let hits = bar(&dm7, Some(&g7), 4, Style::Swing, 0);
//! let walk: Vec<u8> = hits
//!     .iter()
//!     .filter(|hit| hit.part == Part::Bass)
//!     .map(|hit| hit.midi.unwrap())
//!     .collect();
//! // D, F and A of the chord, then A♭, a half step above the G the next bar starts on.
//! assert_eq!(walk, [38, 41, 45, 32]);
//! ```

use crate::{Chord, PitchClass};

/// How many versions of each bar there are.
pub const VERSIONS: usize = 4;

/// Where a swung eighth note falls in its beat.
const SWING: f64 = 2.0 / 3.0;

/// The lowest root the bass plays, E1: its roots go from E1 to E♭2, the lowest octave of a
/// four-string bass, so that every chord's root is in the same place on the neck.
const LOWEST_ROOT: i32 = 28;

/// How the band plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    /// Jazz in four: a walking bass, chords in short off-beat stabs, and the ride cymbal's
    /// swung pattern with the hi-hat on two and four.
    Swing,
    /// Even eighth notes, as in pop and rock: the bass on the root and fifth, the chords on
    /// the beat and pushed ahead of it, and a backbeat on the snare.
    Straight,
    /// Slow and spacious: the bass in half notes, the chords held, and soft cymbals.
    Ballad,
}

impl Style {
    /// Every style, in the order they are offered.
    pub const ALL: [Style; 3] = [Style::Swing, Style::Straight, Style::Ballad];

    /// The style's name, as the front end sends it.
    pub fn name(self) -> &'static str {
        match self {
            Style::Swing => "swing",
            Style::Straight => "straight",
            Style::Ballad => "ballad",
        }
    }

    /// The style with this name, if there is one.
    pub fn named(name: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|style| style.name() == name)
    }
}

/// Who plays a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// The bass, on the note the hit carries.
    Bass,
    /// The chord, with the keys it is shown with.
    Chord,
    /// The bass drum.
    Kick,
    /// The snare drum.
    Snare,
    /// The hi-hat: closed when struck, or played with the foot.
    HiHat,
    /// The ride cymbal.
    Ride,
}

impl Part {
    /// The part's name, as the front end receives it.
    pub fn name(self) -> &'static str {
        match self {
            Part::Bass => "bass",
            Part::Chord => "chord",
            Part::Kick => "kick",
            Part::Snare => "snare",
            Part::HiHat => "hihat",
            Part::Ride => "ride",
        }
    }
}

/// One thing the band plays.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Who plays it.
    pub part: Part,
    /// When, in beats from the start of the bar.
    pub beat: f64,
    /// For how long, in beats.
    pub beats: f64,
    /// The note, as a MIDI number, for the bass; none for the chord and the drums.
    pub midi: Option<u8>,
    /// How hard, from 0 to 1.
    pub velocity: f32,
}

/// The band's part for every chord of a progression: for each chord, [`VERSIONS`] versions
/// of its bar. `next[i]` is the index of the chord played after chord `i`, which the bass
/// walks towards, or none when the playing stops after it.
pub fn backing(
    chords: &[Chord],
    next: &[Option<usize>],
    beats_per_bar: u8,
    style: Style,
) -> Vec<Vec<Vec<Hit>>> {
    chords
        .iter()
        .enumerate()
        .map(|(index, chord)| {
            let following = next
                .get(index)
                .copied()
                .flatten()
                .and_then(|after| chords.get(after));
            (0..VERSIONS)
                .map(|version| bar(chord, following, beats_per_bar, style, version))
                .collect()
        })
        .collect()
}

/// One bar of `chord`, followed by `next`, in `beats_per_bar` beats: the given version, from
/// 0 to [`VERSIONS`] − 1. The hits are in time order.
pub fn bar(
    chord: &Chord,
    next: Option<&Chord>,
    beats_per_bar: u8,
    style: Style,
    version: usize,
) -> Vec<Hit> {
    let beats = beats_per_bar.max(1);
    let version = version % VERSIONS;
    let mut hits = Vec::new();
    match style {
        Style::Swing => walking_bass(&mut hits, chord, next, beats, version),
        Style::Straight => straight_bass(&mut hits, chord, next, beats, version),
        Style::Ballad => ballad_bass(&mut hits, chord, next, beats, version),
    }
    chord_hits(&mut hits, style, beats, version);
    drums(&mut hits, style, beats, version);
    hits.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    hits
}

/* ---------- The bass ---------- */

/// Where the bass plays a pitch class as a root: between E1 and E♭2.
fn root_midi(pitch_class: PitchClass) -> i32 {
    LOWEST_ROOT + (i32::from(pitch_class.value()) - 4).rem_euclid(12)
}

/// The note the bass starts a bar of this chord on: the slash bass if there is one.
fn bass_root(chord: &Chord) -> i32 {
    root_midi(chord.bass_pitch_class())
}

/// The chord's tones the bass walks through, as semitones above the root within the octave,
/// lowest first and without the root: the third, fifth, sixth or seventh, and the second or
/// fourth of a suspended chord. Ninths and above are left to the chords.
fn line_tones(chord: &Chord) -> Vec<i32> {
    let root = chord.root().pitch_class();
    let mut tones: Vec<i32> = chord
        .tones()
        .into_iter()
        .filter(|tone| tone.degree.number() <= 7 && !tone.degree.is_root())
        .map(|tone| i32::from(root.semitones_up_to(tone.note.pitch_class())))
        .collect();
    tones.sort_unstable();
    tones.dedup();
    tones
}

/// The chord's fifth above its root, in semitones: the altered fifth of a diminished or
/// augmented chord, and a perfect fifth for a chord with none.
fn fifth(chord: &Chord) -> i32 {
    let root = chord.root().pitch_class();
    chord
        .tones()
        .into_iter()
        .find(|tone| tone.degree.number() == 5)
        .map(|tone| i32::from(root.semitones_up_to(tone.note.pitch_class())))
        .unwrap_or(7)
}

/// The note a half step from the next chord's first bass note, on the side the line comes
/// from, so that it leads in: from below when the line is lower, from above when higher.
fn approach(last: i32, next: &Chord) -> i32 {
    let target = bass_root(next);
    if last < target {
        target - 1
    } else {
        target + 1
    }
}

fn bass(hits: &mut Vec<Hit>, beat: f64, beats: f64, midi: i32, velocity: f32) {
    hits.push(Hit {
        part: Part::Bass,
        beat,
        beats,
        midi: Some(midi.clamp(0, 127) as u8),
        velocity,
    });
}

/// A note a beat: the root, chord tones going up (or down from the octave), and a half step
/// into the next chord on the last beat.
fn walking_bass(
    hits: &mut Vec<Hit>,
    chord: &Chord,
    next: Option<&Chord>,
    beats: u8,
    version: usize,
) {
    let root = bass_root(chord);
    // The chord's own root at or below the bass note, which the line's tones are measured
    // from: the bass note itself unless the chord has a slash bass.
    let chord_root = root - (root - root_midi(chord.root().pitch_class())).rem_euclid(12);
    let tones = line_tones(chord);
    let up: Vec<i32> = tones
        .iter()
        .map(|tone| chord_root + tone)
        .chain([chord_root + 12])
        .chain(tones.iter().map(|tone| chord_root + 12 + tone))
        .filter(|&note| note > root)
        .collect();
    let down: Vec<i32> = [chord_root + 12]
        .into_iter()
        .chain(tones.iter().rev().map(|tone| chord_root + tone))
        .filter(|&note| note > root)
        .collect();
    let walk: Vec<i32> = match version {
        0 => up.clone(),
        2 if up.len() >= 2 => [up[1], up[0]]
            .into_iter()
            .chain(up[2..].iter().copied())
            .collect(),
        _ => down.clone(),
    };
    let walk = if walk.is_empty() {
        vec![root + 7]
    } else {
        walk
    };

    bass(hits, 0.0, 0.9, root, 0.85);
    let middle = usize::from(beats.saturating_sub(2));
    let mut last = root;
    for index in 0..middle {
        let note = walk[index % walk.len()];
        bass(hits, (index + 1) as f64, 0.9, note, 0.72);
        last = note;
    }
    if beats >= 2 {
        let lead = match next {
            Some(next) => approach(last, next),
            None => chord_root + fifth(chord),
        };
        bass(hits, f64::from(beats - 1), 0.9, lead, 0.7);
    }
}

/// The root held and repeated on the eighth before the middle of the bar, then the fifth, and
/// a half step into the next chord when it changes.
fn straight_bass(
    hits: &mut Vec<Hit>,
    chord: &Chord,
    next: Option<&Chord>,
    beats: u8,
    version: usize,
) {
    let root = bass_root(chord);
    let fifth_note = root_midi(chord.root().pitch_class()) + fifth(chord);
    let fifth_note = if fifth_note < root {
        fifth_note + 12
    } else {
        fifth_note
    };
    let beats_f = f64::from(beats);
    if beats == 1 {
        bass(hits, 0.0, 0.9, root, 0.85);
        return;
    }
    bass(hits, 0.0, 1.4, root, 0.85);
    bass(hits, 1.5, 0.45, root, 0.65);
    for beat in 2..beats.saturating_sub(1) {
        let note = if (beat + version as u8) % 2 == 0 {
            fifth_note
        } else {
            root + 12
        };
        bass(hits, f64::from(beat), 0.9, note, 0.72);
    }
    if beats >= 3 {
        let changes = next.is_some_and(|next| bass_root(next) != root);
        let last = match next {
            Some(next) if changes => approach(fifth_note, next),
            _ => fifth_note,
        };
        bass(hits, beats_f - 1.0, 0.9, last, 0.7);
    }
}

/// The root for half the bar and the fifth for the other half, or the root alone in a bar
/// that does not halve; every other time round, a half step into the next chord to end on.
fn ballad_bass(
    hits: &mut Vec<Hit>,
    chord: &Chord,
    next: Option<&Chord>,
    beats: u8,
    version: usize,
) {
    let root = bass_root(chord);
    let beats_f = f64::from(beats);
    if beats < 4 || beats % 2 == 1 {
        bass(hits, 0.0, beats_f * 0.95, root, 0.8);
        return;
    }
    let half = beats_f / 2.0;
    bass(hits, 0.0, half * 0.95, root, 0.8);
    let fifth_note = root_midi(chord.root().pitch_class()) + fifth(chord);
    let fifth_note = if fifth_note < root {
        fifth_note + 12
    } else {
        fifth_note
    };
    match next {
        Some(next) if version % 2 == 1 && bass_root(next) != root => {
            bass(hits, half, (half - 1.0) * 0.95, fifth_note, 0.68);
            bass(hits, beats_f - 1.0, 0.9, approach(fifth_note, next), 0.66);
        }
        _ => bass(hits, half, half * 0.95, fifth_note, 0.7),
    }
}

/* ---------- The chords ---------- */

/// When the chord is struck in each version of a bar of four beats, and for how long: pairs of
/// beat and length.
fn comping(style: Style, version: usize) -> &'static [(f64, f64)] {
    match (style, version) {
        // The Charleston: on one, and on the and of two.
        (Style::Swing, 0) => &[(0.0, 0.6), (1.0 + SWING, 0.9)],
        // Two and four.
        (Style::Swing, 1) => &[(1.0, 0.5), (3.0, 0.5)],
        (Style::Swing, 2) => &[(0.0, 1.2), (2.0 + SWING, 0.8)],
        (Style::Swing, _) => &[(0.0, 0.4), (1.0 + SWING, 0.5), (3.0, 0.6)],
        (Style::Straight, 1) => &[(0.0, 1.4), (2.0, 1.4), (3.5, 0.45)],
        (Style::Straight, 3) => &[(0.0, 0.9), (1.5, 0.45), (2.5, 1.4)],
        (Style::Straight, _) => &[(0.0, 1.4), (1.5, 1.0), (3.0, 0.9)],
        (Style::Ballad, _) => &[],
    }
}

fn chord_hits(hits: &mut Vec<Hit>, style: Style, beats: u8, version: usize) {
    let beats_f = f64::from(beats);
    let chord = |beat: f64, length: f64, velocity: f32| Hit {
        part: Part::Chord,
        beat,
        beats: length.min(beats_f - beat),
        midi: None,
        velocity,
    };
    if style == Style::Ballad {
        if version % 2 == 1 && beats >= 4 {
            hits.push(chord(0.0, beats_f / 2.0, 0.55));
            hits.push(chord(beats_f / 2.0, beats_f / 2.0 * 0.95, 0.42));
        } else {
            hits.push(chord(0.0, beats_f * 0.98, 0.55));
        }
        return;
    }
    let velocity = if style == Style::Swing { 0.56 } else { 0.62 };
    let before = hits.len();
    for &(beat, length) in comping(style, version) {
        if beat < beats_f {
            hits.push(chord(beat, length, velocity));
        }
    }
    // A bar too short for the pattern still has its chord.
    if hits.len() == before {
        hits.push(chord(0.0, beats_f * 0.9, velocity));
    }
}

/* ---------- The drums ---------- */

fn drum(hits: &mut Vec<Hit>, part: Part, beat: f64, velocity: f32) {
    hits.push(Hit {
        part,
        beat,
        beats: 0.25,
        midi: None,
        velocity,
    });
}

fn drums(hits: &mut Vec<Hit>, style: Style, beats: u8, version: usize) {
    for beat in 0..beats {
        let at = f64::from(beat);
        // Two and four, counting from one, are the odd beats counting from nought.
        let backbeat = beat % 2 == 1;
        match style {
            Style::Swing => {
                drum(hits, Part::Ride, at, if backbeat { 0.6 } else { 0.5 });
                if backbeat {
                    drum(hits, Part::Ride, at + SWING, 0.38);
                    drum(hits, Part::HiHat, at, 0.5);
                }
                // A feathered bass drum, felt more than heard.
                drum(hits, Part::Kick, at, 0.2);
            }
            Style::Straight => {
                drum(hits, Part::HiHat, at, 0.45);
                drum(hits, Part::HiHat, at + 0.5, 0.3);
                if backbeat {
                    drum(hits, Part::Snare, at, 0.7);
                } else {
                    drum(hits, Part::Kick, at, 0.75);
                }
            }
            Style::Ballad => {
                drum(hits, Part::Ride, at, 0.32);
                if backbeat {
                    drum(hits, Part::HiHat, at, 0.4);
                }
            }
        }
    }
    match style {
        // A comment on the snare, every fourth bar.
        Style::Swing if version == 3 && beats >= 3 => drum(hits, Part::Snare, 2.0 + SWING, 0.3),
        // The bass drum pushed onto the and of three, every other bar.
        Style::Straight if version % 2 == 1 && beats >= 4 => drum(hits, Part::Kick, 2.5, 0.6),
        Style::Ballad => drum(hits, Part::Kick, 0.0, 0.3),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(symbol: &str) -> Chord {
        symbol.parse().unwrap()
    }

    fn of(hits: &[Hit], part: Part) -> Vec<Hit> {
        hits.iter()
            .copied()
            .filter(|hit| hit.part == part)
            .collect()
    }

    fn bass_notes(hits: &[Hit]) -> Vec<u8> {
        of(hits, Part::Bass)
            .iter()
            .map(|hit| hit.midi.unwrap())
            .collect()
    }

    #[test]
    fn the_swing_bass_walks_a_note_a_beat_into_the_next_chord() {
        let hits = bar(&chord("Dm7"), Some(&chord("G7")), 4, Style::Swing, 0);
        let bass = of(&hits, Part::Bass);
        let beats: Vec<f64> = bass.iter().map(|hit| hit.beat).collect();
        assert_eq!(beats, [0.0, 1.0, 2.0, 3.0]);
        // D2, F2, A2, then A♭1 into G1.
        assert_eq!(bass_notes(&hits), [38, 41, 45, 32]);
    }

    #[test]
    fn the_walk_comes_down_from_the_octave_in_another_version() {
        let hits = bar(&chord("Cmaj7"), Some(&chord("Fmaj7")), 4, Style::Swing, 1);
        // C2, C3, B2, then F♯1, from above into the F1 the next bar starts on.
        let notes = bass_notes(&hits);
        assert_eq!(notes[..3], [36, 48, 47]);
        assert_eq!(notes[3], 30);
    }

    #[test]
    fn every_walk_ends_a_half_step_from_the_next_bass_note() {
        let pairs = [
            ("Dm7", "G7"),
            ("G7", "Cmaj7"),
            ("Cmaj7", "A7"),
            ("Bm7b5", "E7"),
            ("E", "F"),
            ("C", "C"),
        ];
        for (from, to) in pairs {
            for version in 0..VERSIONS {
                let hits = bar(&chord(from), Some(&chord(to)), 4, Style::Swing, version);
                let last = i32::from(*bass_notes(&hits).last().unwrap());
                let target = bass_root(&chord(to));
                assert_eq!(
                    (last - target).abs(),
                    1,
                    "{from} to {to}, version {version}"
                );
            }
        }
    }

    #[test]
    fn the_bass_starts_every_bar_on_the_root_or_the_slash_bass() {
        for style in Style::ALL {
            for version in 0..VERSIONS {
                let hits = bar(&chord("C7"), None, 4, style, version);
                let first = of(&hits, Part::Bass)[0];
                assert_eq!((first.beat, first.midi), (0.0, Some(36)));
                let hits = bar(&chord("C/E"), None, 4, style, version);
                assert_eq!(of(&hits, Part::Bass)[0].midi, Some(28));
            }
        }
    }

    #[test]
    fn the_bass_stays_on_a_four_string_bass() {
        let symbols = [
            "C", "Dbmaj7", "D7", "Ebm7", "E", "F7sus4", "F#m7b5", "Gdim7", "Ab+", "A6", "Bb7",
            "B13",
        ];
        for from in symbols {
            for to in symbols {
                for style in Style::ALL {
                    for version in 0..VERSIONS {
                        for note in
                            bass_notes(&bar(&chord(from), Some(&chord(to)), 4, style, version))
                        {
                            assert!(
                                (27..=55).contains(&note),
                                "{from} to {to}, {style:?}: {note}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn at_the_end_the_walk_settles_on_the_fifth() {
        let hits = bar(&chord("Cmaj7"), None, 4, Style::Swing, 0);
        assert_eq!(*bass_notes(&hits).last().unwrap() % 12, 7);
    }

    #[test]
    fn every_hit_is_inside_its_bar() {
        for beats in 1..=7 {
            for style in Style::ALL {
                for version in 0..VERSIONS {
                    let hits = bar(&chord("Am7"), Some(&chord("D7")), beats, style, version);
                    assert!(!of(&hits, Part::Bass).is_empty());
                    assert!(
                        !of(&hits, Part::Chord).is_empty(),
                        "{beats} beats, {style:?}"
                    );
                    for hit in &hits {
                        assert!(hit.beat >= 0.0 && hit.beat < f64::from(beats), "{hit:?}");
                        assert!(
                            hit.beats > 0.0 && hit.beat + hit.beats <= f64::from(beats) + 1e-9,
                            "{hit:?}"
                        );
                        assert!((0.0..=1.0).contains(&hit.velocity));
                        assert_eq!(hit.midi.is_some(), hit.part == Part::Bass);
                    }
                    assert!(hits.windows(2).all(|pair| pair[0].beat <= pair[1].beat));
                }
            }
        }
    }

    #[test]
    fn swing_rides_the_spang_a_lang_with_the_hi_hat_on_two_and_four() {
        let hits = bar(&chord("C7"), None, 4, Style::Swing, 0);
        let ride: Vec<f64> = of(&hits, Part::Ride).iter().map(|hit| hit.beat).collect();
        let expected = [0.0, 1.0, 1.0 + SWING, 2.0, 3.0, 3.0 + SWING];
        assert_eq!(ride.len(), expected.len());
        assert!(ride.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-9));
        let hat: Vec<f64> = of(&hits, Part::HiHat).iter().map(|hit| hit.beat).collect();
        assert_eq!(hat, [1.0, 3.0]);
    }

    #[test]
    fn straight_puts_the_snare_on_the_backbeat() {
        let hits = bar(&chord("C"), None, 4, Style::Straight, 0);
        let snare: Vec<f64> = of(&hits, Part::Snare).iter().map(|hit| hit.beat).collect();
        assert_eq!(snare, [1.0, 3.0]);
        assert_eq!(of(&hits, Part::HiHat).len(), 8);
    }

    #[test]
    fn the_ballad_holds_the_chord_for_the_bar() {
        let hits = bar(&chord("Ebmaj7"), Some(&chord("Cm7")), 4, Style::Ballad, 0);
        let chords = of(&hits, Part::Chord);
        assert_eq!(chords.len(), 1);
        assert!(chords[0].beats > 3.5);
        assert_eq!(of(&hits, Part::Bass).len(), 2);
    }

    #[test]
    fn the_versions_differ() {
        let versions: Vec<Vec<Hit>> = (0..VERSIONS)
            .map(|version| bar(&chord("Dm7"), Some(&chord("G7")), 4, Style::Swing, version))
            .collect();
        let comping: Vec<Vec<Hit>> = versions.iter().map(|hits| of(hits, Part::Chord)).collect();
        assert_ne!(comping[0], comping[1]);
        assert_ne!(bass_notes(&versions[0]), bass_notes(&versions[1]));
    }

    #[test]
    fn backing_follows_the_order_it_is_given() {
        let chords = [chord("Dm7"), chord("G7"), chord("Cmaj7")];
        // A loop of the last two: after C comes G again; nothing follows the first.
        let next = [Some(1), Some(2), Some(1)];
        let band = backing(&chords, &next, 4, Style::Swing);
        assert_eq!(band.len(), 3);
        assert!(band.iter().all(|versions| versions.len() == VERSIONS));
        let last = i32::from(*bass_notes(&band[2][0]).last().unwrap());
        assert_eq!((last - bass_root(&chords[1])).abs(), 1);
        let ended = backing(&chords, &[Some(1), Some(2), None], 4, Style::Swing);
        assert_eq!(*bass_notes(&ended[2][0]).last().unwrap() % 12, 7);
    }

    #[test]
    fn styles_are_found_by_name() {
        for style in Style::ALL {
            assert_eq!(Style::named(style.name()), Some(style));
        }
        assert_eq!(Style::named("polka"), None);
    }
}
