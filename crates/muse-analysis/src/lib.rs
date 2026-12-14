//! Spectrograms of a recording, for display and as the evidence for chords and the beat.
//!
//! A spectrogram shows time left to right, pitch bottom to top and loudness as brightness.
//! The one built here has a *pitch axis*: every semitone gets the same number of rows, so a
//! piano keyboard can run up the side and a played note is a horizontal line at its key.
//!
//! How it is made:
//!
//! 1. The rows are split into three bands by pitch. Low notes are close together in
//!    frequency and need a long stretch of sound to tell apart; high notes are far apart and
//!    can use a short stretch, which places them more exactly in time. So each band is
//!    analysed with its own window length: about 370 ms at the bottom, 190 ms in the middle
//!    and 90 ms at the top.
//! 2. For each band the recording is first reduced to a low sample rate that still holds the
//!    band's highest note. A long window is then only a few hundred samples, which keeps the
//!    work small.
//! 3. For every column (100 a second) the window around that moment is transformed, and each
//!    row takes the strongest frequency that falls inside it.
//!
//! [`note_names`] and [`onset_strength`] read harmony and attacks out of the finished
//! picture; see the `harmony` module's source for how.
//!
//! The result is one byte for each cell, so the screen can recolour it without asking again.
//! This is the three-window scheme of the design document; a true constant-Q transform could
//! replace it if the joins between the bands show.

mod harmony;

pub use harmony::{note_names, onset_strength, NoteNames, Profile};

use rustfft::num_complex::Complex32;
use rustfft::FftPlanner;

/// What to compute.
#[derive(Debug, Clone, PartialEq)]
pub struct SpectrogramSettings {
    /// The lowest note shown, as a MIDI number.
    pub lowest_midi: u8,
    /// The highest note shown, as a MIDI number.
    pub highest_midi: u8,
    /// Rows for each semitone. With three, the middle row of each note is exactly on it.
    pub rows_per_semitone: u32,
    /// The time from one column to the next, in seconds.
    pub hop_seconds: f64,
    /// The frequency of A above middle C that the rows are tuned to.
    pub tuning_hz: f32,
    /// The level, in decibels below full scale, that is drawn as black.
    pub floor_db: f32,
}

impl Default for SpectrogramSettings {
    /// C1 to C8, three rows a semitone, 100 columns a second, 90 dB from black to white.
    fn default() -> SpectrogramSettings {
        SpectrogramSettings {
            lowest_midi: 24,
            highest_midi: 108,
            rows_per_semitone: 3,
            hop_seconds: 0.01,
            tuning_hz: 440.0,
            floor_db: -90.0,
        }
    }
}

/// A finished spectrogram.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrogram {
    /// The number of columns: moments in time.
    pub columns: usize,
    /// The number of rows: steps in pitch, lowest first.
    pub rows: usize,
    /// The time from one column to the next, in seconds. Column 0 is at time 0.
    pub hop_seconds: f64,
    /// The settings it was made with.
    pub settings: SpectrogramSettings,
    /// The level of every cell, column after column, each column from the lowest row up.
    /// 0 is the floor level or quieter and 255 is full scale.
    pub cells: Vec<u8>,
}

impl Spectrogram {
    /// The level of one cell as its byte.
    pub fn cell(&self, column: usize, row: usize) -> u8 {
        self.cells[column * self.rows + row]
    }

    /// The level a byte stands for, in decibels below full scale.
    pub fn db_of(&self, level: u8) -> f32 {
        self.settings.floor_db * (1.0 - f32::from(level) / 255.0)
    }

    /// The pitch at the middle of a row, as a MIDI number with a fraction.
    pub fn midi_of_row(&self, row: usize) -> f32 {
        midi_of_row(&self.settings, row)
    }

    /// The row a pitch falls in, if it is on the picture.
    pub fn row_of_midi(&self, midi: f32) -> Option<usize> {
        let per = self.settings.rows_per_semitone as f32;
        let row = ((midi - f32::from(self.settings.lowest_midi)) * per + (per - 1.0) / 2.0).round();
        (row >= 0.0 && (row as usize) < self.rows).then_some(row as usize)
    }
}

fn midi_of_row(settings: &SpectrogramSettings, row: usize) -> f32 {
    let per = settings.rows_per_semitone as f32;
    f32::from(settings.lowest_midi) + (row as f32 - (per - 1.0) / 2.0) / per
}

fn hz_of_midi(midi: f32, tuning_hz: f32) -> f32 {
    tuning_hz * 2f32.powf((midi - 69.0) / 12.0)
}

/// One of the three bands of rows and how it is analysed.
struct Band {
    /// Rows from this one up to the next band belong here.
    first_row: usize,
    /// One past the last row.
    end_row: usize,
    /// The length of sound each column looks at, in seconds.
    window_seconds: f64,
}

/// Rows below this frequency use the long window, in hertz.
const LOW_BELOW_HZ: f32 = 185.0;
/// Rows below this frequency, and not in the low band, use the middle window.
const MIDDLE_BELOW_HZ: f32 = 540.0;
const LONG_WINDOW: f64 = 0.372;
const MIDDLE_WINDOW: f64 = 0.186;
const SHORT_WINDOW: f64 = 0.093;
/// The reduced sample rate of a band is at least this many times its highest frequency.
const RATE_OVER_TOP: f32 = 2.5;

/// Computes the pitch-axis spectrogram of mono samples.
pub fn pitch_spectrogram(
    samples: &[f32],
    sample_rate: u32,
    settings: &SpectrogramSettings,
) -> Spectrogram {
    let per = settings.rows_per_semitone.max(1);
    let settings = SpectrogramSettings {
        rows_per_semitone: per,
        highest_midi: settings.highest_midi.max(settings.lowest_midi),
        hop_seconds: if settings.hop_seconds > 0.0 {
            settings.hop_seconds
        } else {
            0.01
        },
        ..settings.clone()
    };
    let rows = (usize::from(settings.highest_midi - settings.lowest_midi) + 1) * per as usize;
    let seconds = samples.len() as f64 / f64::from(sample_rate.max(1));
    let columns = if samples.is_empty() {
        0
    } else {
        (seconds / settings.hop_seconds).floor() as usize + 1
    };
    let mut cells = vec![0u8; columns * rows];

    let row_hz: Vec<f32> = (0..rows)
        .map(|row| hz_of_midi(midi_of_row(&settings, row), settings.tuning_hz))
        .collect();
    let low_end = row_hz.partition_point(|&hz| hz < LOW_BELOW_HZ);
    let middle_end = row_hz.partition_point(|&hz| hz < MIDDLE_BELOW_HZ);
    let bands = [
        Band {
            first_row: 0,
            end_row: low_end,
            window_seconds: LONG_WINDOW,
        },
        Band {
            first_row: low_end,
            end_row: middle_end,
            window_seconds: MIDDLE_WINDOW,
        },
        Band {
            first_row: middle_end,
            end_row: rows,
            window_seconds: SHORT_WINDOW,
        },
    ];

    let mut planner = FftPlanner::<f32>::new();
    for band in bands.iter().filter(|band| band.end_row > band.first_row) {
        // The row's edges are half a row either side of its middle.
        let half_row = 2f32.powf(0.5 / (12.0 * per as f32));
        let top_hz = row_hz[band.end_row - 1] * half_row;
        let factor = ((sample_rate as f32 / (RATE_OVER_TOP * top_hz)).floor() as usize).max(1);
        let reduced = reduce(samples, factor);
        let rate = f64::from(sample_rate) / factor as f64;
        let window_size = ((band.window_seconds * rate).round() as usize).max(16);
        let window: Vec<f32> = (0..window_size)
            .map(|index| {
                0.5 - 0.5 * (2.0 * std::f32::consts::PI * index as f32 / window_size as f32).cos()
            })
            .collect();
        // The transform is made longer than the window by adding silence. That adds no
        // detail, but it reads the spectrum at closer-spaced frequencies: close enough that
        // the band's narrowest row has one of its own, and that a note between two of them
        // loses little of its height.
        let narrowest = row_hz[band.first_row] * (half_row - 1.0 / half_row);
        let spacing = rate as f32 / window_size as f32;
        let longer = ((spacing / (0.6 * narrowest)).ceil() as usize).clamp(2, 8);
        let size = window_size * longer;
        // A full-scale sine comes out as 1.
        let scale = 2.0 / window.iter().sum::<f32>();
        let fft = planner.plan_fft_forward(size);
        let bin_hz = rate as f32 / size as f32;

        /// Where a row reads its level from.
        enum Source {
            /// The strongest of these bins.
            Strongest(usize, usize),
            /// Between this bin and the next, this far along.
            Between(usize, f32),
        }
        let sources: Vec<Source> = (band.first_row..band.end_row)
            .map(|row| {
                let first = (row_hz[row] / half_row / bin_hz).ceil() as usize;
                let last = (row_hz[row] * half_row / bin_hz).floor() as usize;
                if last >= first {
                    Source::Strongest(first, last.min(size / 2))
                } else {
                    let place = row_hz[row] / bin_hz;
                    Source::Between(place.floor() as usize, place.fract())
                }
            })
            .collect();

        let mut buffer = vec![Complex32::default(); size];
        let mut power = vec![0f32; size / 2 + 2];
        for column in 0..columns {
            let centre = (column as f64 * settings.hop_seconds * rate).round() as isize;
            let start = centre - (window_size / 2) as isize;
            for (index, slot) in buffer.iter_mut().enumerate() {
                let at = start + index as isize;
                let sample = if index < window_size && at >= 0 && (at as usize) < reduced.len() {
                    reduced[at as usize] * window[index]
                } else {
                    0.0
                };
                *slot = Complex32::new(sample, 0.0);
            }
            fft.process(&mut buffer);
            for (bin, slot) in power.iter_mut().enumerate() {
                *slot = buffer
                    .get(bin)
                    .map_or(0.0, |value| value.norm_sqr() * scale * scale);
            }
            let out = &mut cells[column * rows..(column + 1) * rows];
            for (offset, source) in sources.iter().enumerate() {
                let level = match *source {
                    Source::Strongest(first, last) => {
                        power[first..=last].iter().copied().fold(0.0, f32::max)
                    }
                    Source::Between(bin, along) => {
                        power[bin] + (power[bin + 1] - power[bin]) * along
                    }
                };
                let db = 10.0 * level.max(1e-12).log10();
                let share = (1.0 - db / settings.floor_db).clamp(0.0, 1.0);
                out[band.first_row + offset] = (share * 255.0).round() as u8;
            }
        }
    }

    Spectrogram {
        columns,
        rows,
        hop_seconds: settings.hop_seconds,
        settings,
        cells,
    }
}

/// Keeps every `factor`-th sample, after filtering out what the lower rate cannot hold.
fn reduce(samples: &[f32], factor: usize) -> Vec<f32> {
    if factor <= 1 {
        return samples.to_vec();
    }
    // A windowed-sinc low-pass filter that passes up to 0.45 of the new sample rate.
    let half = 8 * factor;
    let cutoff = 0.45 / factor as f32;
    let mut taps: Vec<f32> = (0..=2 * half)
        .map(|index| {
            let offset = index as f32 - half as f32;
            let sinc = if offset == 0.0 {
                2.0 * cutoff
            } else {
                (2.0 * std::f32::consts::PI * cutoff * offset).sin()
                    / (std::f32::consts::PI * offset)
            };
            let hann = 0.5 + 0.5 * (std::f32::consts::PI * offset / half as f32).cos();
            sinc * hann
        })
        .collect();
    let total: f32 = taps.iter().sum();
    for tap in taps.iter_mut() {
        *tap /= total;
    }

    (0..samples.len().div_ceil(factor))
        .map(|index| {
            let centre = index * factor;
            let first = centre.saturating_sub(half);
            let last = (centre + half).min(samples.len() - 1);
            let skip = first + half - centre;
            samples[first..=last]
                .iter()
                .zip(&taps[skip..])
                .map(|(sample, tap)| sample * tap)
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amplitude: f32, seconds: f32, sample_rate: u32) -> Vec<f32> {
        (0..(seconds * sample_rate as f32) as usize)
            .map(|index| {
                amplitude
                    * (2.0 * std::f32::consts::PI * hz * index as f32 / sample_rate as f32).sin()
            })
            .collect()
    }

    /// The row that is brightest in a column.
    fn brightest_row(picture: &Spectrogram, column: usize) -> usize {
        (0..picture.rows)
            .max_by_key(|&row| picture.cell(column, row))
            .unwrap()
    }

    #[test]
    fn the_picture_has_three_rows_a_semitone_and_a_hundred_columns_a_second() {
        let picture =
            pitch_spectrogram(&sine(440.0, 0.5, 2.0, 44_100), 44_100, &Default::default());
        assert_eq!(picture.rows, 85 * 3);
        assert_eq!(picture.columns, 201);
        assert_eq!(picture.cells.len(), picture.rows * picture.columns);
        // The middle row of each three is exactly on the note.
        assert_eq!(picture.midi_of_row(1), 24.0);
        assert_eq!(picture.row_of_midi(69.0), Some((69 - 24) * 3 + 1));
        assert_eq!(picture.row_of_midi(69.2), Some((69 - 24) * 3 + 2));
        assert_eq!(picture.row_of_midi(10.0), None);
        assert_eq!(picture.row_of_midi(120.0), None);
    }

    #[test]
    fn a_note_is_a_line_at_its_own_row_in_every_band() {
        // One note in each band: A1 (55 Hz), A3 (220 Hz), A4, A6 (1760 Hz), and at two rates.
        for sample_rate in [44_100, 22_050, 48_000] {
            for midi in [33.0f32, 57.0, 69.0, 93.0] {
                let hz = hz_of_midi(midi, 440.0);
                let picture = pitch_spectrogram(
                    &sine(hz, 0.5, 2.0, sample_rate),
                    sample_rate,
                    &Default::default(),
                );
                let wanted = picture.row_of_midi(midi).unwrap();
                for column in [60, 100, 140] {
                    assert_eq!(
                        brightest_row(&picture, column),
                        wanted,
                        "note {midi} at {sample_rate} Hz, column {column}"
                    );
                }
            }
        }
    }

    #[test]
    fn brightness_is_the_level_in_decibels() {
        // Half of full scale is 6 dB down; a tenth of that is 20 dB further.
        for (amplitude, wanted_db) in [(1.0, 0.0), (0.5, -6.02), (0.05, -26.02)] {
            for midi in [45.0f32, 64.0, 88.0] {
                let hz = hz_of_midi(midi, 440.0);
                let picture = pitch_spectrogram(
                    &sine(hz, amplitude, 2.0, 44_100),
                    44_100,
                    &Default::default(),
                );
                let row = picture.row_of_midi(midi).unwrap();
                let db = picture.db_of(picture.cell(100, row));
                assert!(
                    (db - wanted_db).abs() < 1.0,
                    "note {midi} at {amplitude}: {db} dB"
                );
            }
        }
    }

    #[test]
    fn silence_is_black_and_a_note_starts_where_it_starts() {
        // One second of nothing, then A5 for a second.
        let mut sound = vec![0.0; 44_100];
        sound.extend(sine(880.0, 0.5, 1.0, 44_100));
        let picture = pitch_spectrogram(&sound, 44_100, &Default::default());
        let row = picture.row_of_midi(81.0).unwrap();
        assert!((0..picture.rows).all(|row| picture.cell(50, row) == 0));
        assert!(picture.cell(80, row) == 0, "before the note");
        assert!(
            picture.db_of(picture.cell(120, row)) > -8.0,
            "during the note"
        );
        // The level passes 12 dB below its final value within 60 ms of the true start.
        let reached = (0..picture.columns)
            .find(|&column| picture.db_of(picture.cell(column, row)) > -18.0)
            .unwrap();
        assert!((94..=106).contains(&reached), "reached at column {reached}");
    }

    #[test]
    fn close_notes_are_separate_lines_where_the_window_allows() {
        // A semitone apart at A4 and at C6, and a whole tone apart at E3. Lower than that the
        // windows are too short to part a semitone: that is the trade against timing.
        for (low, high) in [(69.0f32, 70.0f32), (84.0, 85.0), (52.0, 54.0)] {
            let sound: Vec<f32> = sine(hz_of_midi(low, 440.0), 0.4, 2.0, 44_100)
                .iter()
                .zip(sine(hz_of_midi(high, 440.0), 0.4, 2.0, 44_100))
                .map(|(a, b)| a + b)
                .collect();
            let picture = pitch_spectrogram(&sound, 44_100, &Default::default());
            for column in [80, 90, 100, 110, 120] {
                let level = |midi: f32| {
                    picture.db_of(picture.cell(column, picture.row_of_midi(midi).unwrap()))
                };
                assert!(
                    level(low) > -14.0 && level(high) > -14.0,
                    "{low} and {high}"
                );
                let between = level((low + high) / 2.0);
                assert!(
                    between < level(low).min(level(high)) - 3.0,
                    "the gap between {low} and {high} should be darker at column {column}"
                );
            }
        }
    }

    #[test]
    fn the_rows_follow_the_tuning() {
        let settings = SpectrogramSettings {
            tuning_hz: 446.0,
            ..Default::default()
        };
        let picture = pitch_spectrogram(&sine(446.0, 0.5, 1.0, 44_100), 44_100, &settings);
        assert_eq!(
            brightest_row(&picture, 50),
            picture.row_of_midi(69.0).unwrap()
        );
    }

    #[test]
    fn nothing_in_gives_nothing_out() {
        let picture = pitch_spectrogram(&[], 44_100, &Default::default());
        assert_eq!((picture.columns, picture.cells.len()), (0, 0));
        let short = pitch_spectrogram(&[0.1; 30], 44_100, &Default::default());
        assert_eq!(short.columns, 1);
    }
}
