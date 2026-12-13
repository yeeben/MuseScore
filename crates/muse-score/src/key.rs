//! Working out which key a melody is in.
//!
//! The method is the one known as Krumhansl–Schmuckler. Listeners in experiments rated how
//! well each of the twelve notes fits a major and a minor key; those ratings are the two
//! *profiles* below. A melody is summed up as how long it spends on each of the twelve notes,
//! and the key whose profile has the most similar shape is the answer.
//!
//! The usual mistake is between a major key and its relative minor (E♭ major and C minor),
//! which share their notes; the user can always set the key instead.

use muse_theory::{Key, Mode, PitchClass};

use crate::model::MelodyNote;

/// How well each note fits a major key, starting from the tonic (Krumhansl and Kessler, 1982).
const MAJOR_PROFILE: [f64; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
/// How well each note fits a minor key, starting from the tonic.
const MINOR_PROFILE: [f64; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Estimates the key of a melody from how long it spends on each note.
///
/// Notes are at sounding pitch, so this is the sounding key. A melody with no notes is given
/// as C major.
///
/// ```
/// use muse_score::{estimate_key, MelodyNote};
/// use muse_theory::Pitch;
///
/// // G, A, B, C, D, E, F♯, G with the long notes on G and D.
/// let tune: Vec<MelodyNote> = [(67, 24), (69, 6), (71, 6), (72, 12), (74, 24), (76, 6), (78, 6), (79, 24)]
///     .iter()
///     .scan(0, |tick, &(midi, ticks)| {
///         let note = MelodyNote { tick: *tick, ticks, pitch: Pitch::new(midi).unwrap() };
///         *tick += ticks;
///         Some(note)
///     })
///     .collect();
/// assert_eq!(estimate_key(&tune).to_string(), "G major");
/// ```
pub fn estimate_key(notes: &[MelodyNote]) -> Key {
    let mut time_on = [0.0f64; 12];
    for note in notes {
        time_on[usize::from(note.pitch.pitch_class().value())] += f64::from(note.ticks);
    }
    if time_on.iter().all(|&time| time == 0.0) {
        return Key::major(PitchClass::new(0).default_name());
    }

    let mut best = (f64::NEG_INFINITY, 0usize, Mode::Major);
    for tonic in 0..12 {
        for (mode, profile) in [(Mode::Major, &MAJOR_PROFILE), (Mode::Minor, &MINOR_PROFILE)] {
            // The melody's times as seen from this tonic.
            let mut seen = [0.0f64; 12];
            for (step, slot) in seen.iter_mut().enumerate() {
                *slot = time_on[(tonic + step) % 12];
            }
            let likeness = correlation(&seen, profile);
            if likeness > best.0 {
                best = (likeness, tonic, mode);
            }
        }
    }
    let (_, tonic, mode) = best;
    // The everyday name of the tonic, then the simpler of the two names the key can have:
    // D♭ minor (eight flats) becomes C♯ minor.
    Key::new(PitchClass::new(tonic as i32).default_name(), mode).simplest()
}

/// How alike the shapes of two sets of twelve numbers are, from -1 to 1.
fn correlation(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let mean_a = a.iter().sum::<f64>() / 12.0;
    let mean_b = b.iter().sum::<f64>() / 12.0;
    let mut together = 0.0;
    let mut spread_a = 0.0;
    let mut spread_b = 0.0;
    for (x, y) in a.iter().zip(b) {
        together += (x - mean_a) * (y - mean_b);
        spread_a += (x - mean_a) * (x - mean_a);
        spread_b += (y - mean_b) * (y - mean_b);
    }
    let spread = (spread_a * spread_b).sqrt();
    if spread == 0.0 {
        0.0
    } else {
        together / spread
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muse_theory::Pitch;

    /// Notes one after another from (MIDI number, ticks) pairs.
    fn tune(notes: &[(i32, u32)]) -> Vec<MelodyNote> {
        let mut tick = 0;
        notes
            .iter()
            .map(|&(midi, ticks)| {
                let note = MelodyNote {
                    tick,
                    ticks,
                    pitch: Pitch::new(midi).unwrap(),
                };
                tick += ticks;
                note
            })
            .collect()
    }

    #[test]
    fn a_tune_in_e_flat_major_is_heard_in_e_flat_major() {
        // E♭ G B♭ | A♭ G F E♭ | D F B♭ A♭ | G F E♭
        let notes = tune(&[
            (63, 12),
            (67, 12),
            (70, 24),
            (68, 6),
            (67, 6),
            (65, 12),
            (63, 24),
            (62, 12),
            (65, 12),
            (70, 12),
            (68, 12),
            (67, 12),
            (65, 12),
            (63, 24),
        ]);
        assert_eq!(estimate_key(&notes).to_string(), "E♭ major");
    }

    #[test]
    fn a_tune_in_c_minor_is_heard_in_c_minor() {
        // C E♭ G | A♭ G F E♭ | D B♮ C | G E♭ C
        let notes = tune(&[
            (60, 12),
            (63, 12),
            (67, 24),
            (68, 6),
            (67, 6),
            (65, 12),
            (63, 24),
            (62, 12),
            (59, 12),
            (60, 24),
            (67, 12),
            (63, 12),
            (60, 24),
        ]);
        assert_eq!(estimate_key(&notes).to_string(), "C minor");
    }

    #[test]
    fn the_same_tune_moved_gives_the_key_moved() {
        let in_c = [
            (60, 24),
            (64, 12),
            (67, 12),
            (65, 6),
            (64, 6),
            (62, 12),
            (60, 24),
            (59, 12),
            (60, 36),
        ];
        for (shift, name) in [
            (0, "C major"),
            (1, "D♭ major"),
            (2, "D major"),
            (6, "F♯ major"),
            (7, "G major"),
            (10, "B♭ major"),
        ] {
            let moved: Vec<(i32, u32)> = in_c
                .iter()
                .map(|&(midi, ticks)| (midi + shift, ticks))
                .collect();
            assert_eq!(estimate_key(&tune(&moved)).to_string(), name);
        }
    }

    #[test]
    fn minor_keys_take_the_simpler_name() {
        // C♯ minor, not D♭ minor with eight flats.
        let notes = tune(&[
            (61, 24),
            (64, 12),
            (68, 24),
            (66, 6),
            (64, 6),
            (63, 12),
            (60, 12),
            (61, 36),
        ]);
        assert_eq!(estimate_key(&notes).to_string(), "C♯ minor");
    }

    #[test]
    fn no_notes_is_c_major() {
        assert_eq!(estimate_key(&[]).to_string(), "C major");
    }
}
