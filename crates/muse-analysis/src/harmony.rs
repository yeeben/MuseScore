//! What a spectrogram says about harmony and about the beat.
//!
//! Two readings of the same picture, both made column by column:
//!
//! - [`note_names`] folds the rows onto the twelve note names: how much of the sound at each
//!   moment is a C of any octave, a C♯, and so on. Added up over a bar, this is the evidence
//!   a chord is chosen from. It does not need to know which notes were played, only how the
//!   sound is shared between the note names, so it survives echo, fast runs and several
//!   instruments at once.
//! - [`onset_strength`] says how much the sound grew at each moment. It rises at every
//!   attack, whatever plays it, and is what the beat is found from.
//!
//! Both work on the levels in the picture and never go back to the samples.

use crate::Spectrogram;

/// The share of the sound that belongs to each note name, at every column of a spectrogram.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteNames {
    /// The time from one column to the next, in seconds.
    pub hop_seconds: f64,
    /// For each column, the strength of each note name from C (0) to B (11), taken from the
    /// notes of the middle and upper range, where chords and melodies sit.
    pub upper: Vec<[f32; 12]>,
    /// The same for the low range only, where the bass plays. In accompanied music the
    /// strongest of these is usually the root of the chord.
    pub bass: Vec<[f32; 12]>,
}

/// The note names of a stretch of a recording, added up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// The strength of each note name from C to B over the stretch.
    pub upper: [f32; 12],
    /// The same for the low range.
    pub bass: [f32; 12],
    /// How many columns were added up.
    pub columns: usize,
}

impl Profile {
    /// The total strength of the upper range for each column: how much sound there was.
    pub fn level(&self) -> f32 {
        if self.columns == 0 {
            return 0.0;
        }
        self.upper.iter().sum::<f32>() / self.columns as f32
    }
}

impl NoteNames {
    /// Adds up the columns from `from` seconds up to, but not including, `to` seconds.
    pub fn profile(&self, from: f64, to: f64) -> Profile {
        let column = |time: f64| (time / self.hop_seconds).round().max(0.0) as usize;
        let first = column(from).min(self.upper.len());
        let end = column(to).clamp(first, self.upper.len());
        let mut profile = Profile {
            upper: [0.0; 12],
            bass: [0.0; 12],
            columns: end - first,
        };
        for index in first..end {
            for name in 0..12 {
                profile.upper[name] += self.upper[index][name];
                profile.bass[name] += self.bass[index][name];
            }
        }
        profile
    }

    /// The length of the recording, in seconds.
    pub fn seconds(&self) -> f64 {
        self.upper.len() as f64 * self.hop_seconds
    }
}

/// Levels this far below the loudest in the recording are treated as silence, in decibels.
const HEARD_WITHIN_DB: f32 = 55.0;
/// How strongly levels are compressed before adding: the larger, the more a quiet note
/// counts beside a loud one.
const COMPRESSION: f32 = 60.0;
/// The upper range, as MIDI numbers: C3 to C7.
const UPPER_RANGE: (i32, i32) = (48, 96);
/// The note the upper range is centred on, and how fast its weight falls away either side.
const UPPER_CENTRE: f32 = 64.0;
const UPPER_SPREAD: f32 = 15.0;
/// The low range, as MIDI numbers: E1 to E3. The lowest bass notes are too close together
/// for the picture to separate, but their first overtone, an octave up and so the same note
/// name, falls in this range too.
const BASS_RANGE: (i32, i32) = (28, 52);

/// Where a note's overtones fall above it, in semitones, and how strong each is taken to be
/// beside the note itself. The octaves are left out: they are the same note name.
///
/// A single note sounds a twelfth, two octaves and a third, and so on above itself, so a lone
/// C puts energy on G and on E and would pass for a C major chord. Each note found is
/// therefore allowed to explain this much of what lies at those places above it, and only
/// what is left over counts as a note of its own.
const OVERTONES: [(i32, f32); 4] = [(19, 0.55), (28, 0.45), (31, 0.3), (34, 0.4)];
/// How much a peak counts when it lies between two notes and not on one. A played note is
/// in tune, near enough; the seventh overtone of a note is a third of a semitone flat of the
/// nearest note, and a note sliding from one pitch to another passes through such places.
const OFF_THE_NOTE: f32 = 0.5;

/// Folds a spectrogram onto the twelve note names, column by column.
pub fn note_names(spectrogram: &Spectrogram) -> NoteNames {
    let per = spectrogram.settings.rows_per_semitone as usize;
    let lowest = i32::from(spectrogram.settings.lowest_midi);
    let semitones = spectrogram.rows / per.max(1);
    let loudest = spectrogram.cells.iter().copied().max().unwrap_or(0);
    let loudest_db = spectrogram.db_of(loudest);
    // A byte's level beside the loudest in the recording, from 0 to 1, or 0 if too quiet.
    let amplitude: Vec<f32> = (0..=255u8)
        .map(|level| {
            let below = loudest_db - spectrogram.db_of(level);
            if level == 0 || below > HEARD_WITHIN_DB {
                0.0
            } else {
                10f32.powf(-below / 20.0)
            }
        })
        .collect();

    let mut names = NoteNames {
        hop_seconds: spectrogram.hop_seconds,
        upper: Vec::with_capacity(spectrogram.columns),
        bass: Vec::with_capacity(spectrogram.columns),
    };
    let mut peaks = vec![0.0f32; semitones];
    let mut own = vec![0.0f32; semitones];
    for column in 0..spectrogram.columns {
        let cells = &spectrogram.cells[column * spectrogram.rows..(column + 1) * spectrogram.rows];

        // A note is a peak in the column: a row louder than the rows beside it. Counting only
        // peaks keeps the skirts of a loud note from passing as its neighbours.
        peaks.iter_mut().for_each(|peak| *peak = 0.0);
        for row in 0..cells.len() {
            let level = cells[row];
            let below = if row > 0 { cells[row - 1] } else { 0 };
            let above = cells.get(row + 1).copied().unwrap_or(0);
            if level == 0 || level < below || level <= above {
                continue;
            }
            // Rows are laid out so that the middle row of each semitone is exactly on it.
            let semitone = row / per;
            let on_the_note = per < 3 || row % per == (per - 1) / 2;
            let weight = if on_the_note { 1.0 } else { OFF_THE_NOTE };
            if let Some(peak) = peaks.get_mut(semitone) {
                *peak = peak.max(weight * amplitude[usize::from(level)]);
            }
        }

        // From the bottom up, take from each note what the notes below it explain.
        for semitone in 0..semitones {
            let mut explained = 0.0;
            for (above, strength) in OVERTONES {
                if let Some(parent) = semitone.checked_sub(above as usize) {
                    explained += strength * own[parent];
                }
            }
            own[semitone] = (peaks[semitone] - explained).max(0.0);
        }

        let mut upper = [0.0f32; 12];
        let mut bass = [0.0f32; 12];
        for semitone in 0..semitones {
            let midi = lowest + semitone as i32;
            let name = midi.rem_euclid(12) as usize;
            if (UPPER_RANGE.0..=UPPER_RANGE.1).contains(&midi) && own[semitone] > 0.0 {
                let away = (midi as f32 - UPPER_CENTRE) / UPPER_SPREAD;
                let weight = (-0.5 * away * away).exp();
                upper[name] += weight * (1.0 + COMPRESSION * own[semitone]).ln();
            }
            // The bass keeps its overtones: the octave above a low note names the same note.
            if (BASS_RANGE.0..=BASS_RANGE.1).contains(&midi) && peaks[semitone] > 0.0 {
                bass[name] += (1.0 + COMPRESSION * peaks[semitone]).ln();
            }
        }
        names.upper.push(upper);
        names.bass.push(bass);
    }
    names
}

/// Rows below this note are left out of the onset strength: they are analysed with long
/// windows, which smear the moment a note starts. MIDI 54 is the F♯ below middle C.
const ONSETS_FROM_MIDI: f32 = 54.0;
/// A rise is measured against the level this many columns earlier.
const RISE_OVER_COLUMNS: usize = 3;

/// How much the sound grew at each column: the rises in level since a moment before, added
/// over the rows. It peaks where notes start and is near zero while they are held.
///
/// Levels are compressed before they are compared, as they are for the note names, but not
/// all the way to decibels, where a faint sound appearing would count as much as a loud one.
///
/// The values have no unit; only their shape matters. There is one for each column.
pub fn onset_strength(spectrogram: &Spectrogram) -> Vec<f32> {
    let rows = spectrogram.rows;
    let first_row = spectrogram.row_of_midi(ONSETS_FROM_MIDI).unwrap_or(0);
    let loudest = spectrogram.cells.iter().copied().max().unwrap_or(0);
    let loudest_db = spectrogram.db_of(loudest);
    let compressed: Vec<f32> = (0..=255u8)
        .map(|level| {
            let below = loudest_db - spectrogram.db_of(level);
            if level == 0 || below > HEARD_WITHIN_DB {
                0.0
            } else {
                (1.0 + COMPRESSION * 10f32.powf(-below / 20.0)).ln()
            }
        })
        .collect();

    // A semitone either side.
    let spread = spectrogram.settings.rows_per_semitone as usize;
    let mut strength = vec![0.0f32; spectrogram.columns];
    for (column, strength) in strength.iter_mut().enumerate().skip(RISE_OVER_COLUMNS) {
        let now = &spectrogram.cells[column * rows..(column + 1) * rows];
        let before = &spectrogram.cells
            [(column - RISE_OVER_COLUMNS) * rows..(column - RISE_OVER_COLUMNS + 1) * rows];
        let mut total = 0.0f32;
        for row in first_row..rows {
            // Measured against the loudest of the rows around it a moment before, so that a
            // note that merely widens or wobbles, as when it stops or has vibrato, is not
            // taken for a new one.
            let around = &before[row.saturating_sub(spread)..(row + spread + 1).min(rows)];
            let was = around.iter().copied().max().unwrap_or(0);
            let rise = compressed[usize::from(now[row])] - compressed[usize::from(was)];
            total += rise.max(0.0);
        }
        *strength = total;
    }
    strength
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pitch_spectrogram, SpectrogramSettings};

    const RATE: u32 = 22_050;

    /// A steady tone with overtones falling away as on a reed or a string, from `start` to
    /// `end` seconds, added into `sound`.
    fn add_tone(sound: &mut [f32], midi: f32, start: f64, end: f64, level: f32) {
        let hz = 440.0 * 2f64.powf((f64::from(midi) - 69.0) / 12.0);
        let from = (start * f64::from(RATE)) as usize;
        let to = ((end * f64::from(RATE)) as usize).min(sound.len());
        for (index, sample) in sound.iter_mut().enumerate().take(to).skip(from) {
            let time = (index - from) as f64 / f64::from(RATE);
            let fade = (time / 0.01)
                .min(1.0)
                .min((to - index) as f64 / (0.01 * f64::from(RATE)));
            let mut value = 0.0;
            for overtone in 1..=8 {
                let overtone_hz = hz * f64::from(overtone);
                if overtone_hz < f64::from(RATE) * 0.45 {
                    value += (std::f64::consts::TAU * overtone_hz * time).sin()
                        / f64::from(overtone).powf(1.2);
                }
            }
            *sample += level * (fade * value) as f32;
        }
    }

    fn picture(sound: &[f32]) -> Spectrogram {
        pitch_spectrogram(sound, RATE, &SpectrogramSettings::default())
    }

    /// The note names of a profile, strongest first, as indexes from C.
    fn ranked(profile: &[f32; 12]) -> Vec<usize> {
        let mut names: Vec<usize> = (0..12).collect();
        names.sort_by(|&a, &b| profile[b].total_cmp(&profile[a]));
        names
    }

    #[test]
    fn a_chord_shows_as_its_note_names() {
        // C minor seventh: C4, E♭4, G4, B♭4.
        let mut sound = vec![0.0f32; RATE as usize * 2];
        for midi in [60.0, 63.0, 67.0, 70.0] {
            add_tone(&mut sound, midi, 0.2, 1.8, 0.15);
        }
        let profile = note_names(&picture(&sound)).profile(0.4, 1.6);
        let mut strongest = ranked(&profile.upper)[..4].to_vec();
        strongest.sort_unstable();
        assert_eq!(strongest, vec![0, 3, 7, 10], "{:?}", profile.upper);
        assert!(profile.level() > 0.0);
        assert_eq!(profile.columns, 120);
    }

    #[test]
    fn one_note_does_not_look_like_a_major_chord() {
        // A lone C3. Its third overtone is a G and its fifth an E, both in the upper range.
        let mut sound = vec![0.0f32; RATE as usize * 2];
        add_tone(&mut sound, 48.0, 0.2, 1.8, 0.3);
        let profile = note_names(&picture(&sound)).profile(0.4, 1.6);
        let c = profile.upper[0];
        assert_eq!(ranked(&profile.upper)[0], 0, "{:?}", profile.upper);
        assert!(
            profile.upper[7] < 0.35 * c,
            "G is {} of C",
            profile.upper[7] / c
        );
        assert!(
            profile.upper[4] < 0.35 * c,
            "E is {} of C",
            profile.upper[4] / c
        );
    }

    #[test]
    fn the_bass_note_is_read_from_the_low_range() {
        // A low F under an A minor triad: the upper notes say Am, the bass says F.
        let mut sound = vec![0.0f32; RATE as usize * 2];
        add_tone(&mut sound, 41.0, 0.2, 1.8, 0.3);
        for midi in [57.0, 60.0, 64.0] {
            add_tone(&mut sound, midi, 0.2, 1.8, 0.12);
        }
        let profile = note_names(&picture(&sound)).profile(0.4, 1.6);
        assert_eq!(ranked(&profile.bass)[0], 5, "{:?}", profile.bass);
    }

    #[test]
    fn silence_has_no_note_names_and_no_onsets() {
        let spectrogram = picture(&vec![0.0f32; RATE as usize]);
        let names = note_names(&spectrogram);
        assert_eq!(names.upper.len(), spectrogram.columns);
        assert_eq!(names.profile(0.0, 1.0).level(), 0.0);
        assert!(onset_strength(&spectrogram)
            .iter()
            .all(|&value| value == 0.0));
        // A stretch past the end, or backwards, is empty and does not panic.
        assert_eq!(names.profile(5.0, 9.0).columns, 0);
        assert_eq!(names.profile(0.8, 0.2).columns, 0);
    }

    #[test]
    fn onset_strength_peaks_where_notes_start() {
        let mut sound = vec![0.0f32; RATE as usize * 3];
        let starts = [0.5, 1.0, 1.75, 2.25];
        for (index, &start) in starts.iter().enumerate() {
            add_tone(
                &mut sound,
                62.0 + 3.0 * index as f32,
                start,
                start + 0.4,
                0.3,
            );
        }
        let spectrogram = picture(&sound);
        let strength = onset_strength(&spectrogram);
        assert_eq!(strength.len(), spectrogram.columns);
        let highest = strength.iter().copied().fold(0.0, f32::max);
        for &start in &starts {
            // The strongest moment within 60 ms of each start is a clear peak.
            let centre = (start / spectrogram.hop_seconds) as usize;
            let near = strength[centre - 6..=centre + 6]
                .iter()
                .copied()
                .fold(0.0, f32::max);
            assert!(
                near > 0.4 * highest,
                "start at {start}: {near} of {highest}"
            );
        }
        // While a note is simply held, nothing grows.
        let held = (0.75 / spectrogram.hop_seconds) as usize;
        assert!(
            strength[held] < 0.05 * highest,
            "{} of {highest}",
            strength[held]
        );
    }
}
