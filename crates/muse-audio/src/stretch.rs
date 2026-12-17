//! Playing a recording slower without lowering its pitch, to learn a fast passage by ear.
//!
//! Slowing a recording by playing it at a lower sample rate also lowers its pitch, as a record
//! played at the wrong speed does. [`slow_down`] keeps the pitch by the overlap-add method
//! WSOLA (waveform-similarity overlap-add): the recording is cut into short overlapping
//! pieces, which are laid down further apart than they were taken; each piece is taken from
//! within a few milliseconds of where it belongs, at the point where it lines up best with
//! the sound laid down before it, so that the waves join without a beat. Each note lasts
//! longer and keeps its pitch.
//!
//! It works best on one instrument playing alone, which is what Muse transcribes; a full band
//! comes out a little smeared at the slowest speeds.

/// Length of a piece, in seconds: long enough to hold a few periods of the lowest note.
const PIECE_SECONDS: f64 = 0.046;
/// How far from its own place a piece may be taken, in seconds.
const TOLERANCE_SECONDS: f64 = 0.012;
/// The slowest speed allowed: a quarter of the recording's own.
pub const SLOWEST: f64 = 0.25;

/// The recording `samples`, at `sample_rate`, played at `speed` (from [`SLOWEST`] to 1: 0.5 is
/// half speed) at the same pitch. The result is 1 / `speed` times as long. A speed of 1 or
/// more gives the recording back unchanged.
pub fn slow_down(samples: &[f32], sample_rate: u32, speed: f64) -> Vec<f32> {
    if speed.is_nan() || speed >= 0.999 || samples.is_empty() {
        return samples.to_vec();
    }
    let speed = speed.max(SLOWEST);
    let rate = f64::from(sample_rate.max(1));
    // An even piece length, so that half a piece is a whole number of samples.
    let length = ((rate * PIECE_SECONDS) as usize / 2 * 2).max(16);
    let hop = length / 2;
    let tolerance = ((rate * TOLERANCE_SECONDS) as i64).max(1);
    // Hann window: at a hop of half its length, the windows add up to exactly one.
    let window: Vec<f32> = (0..length)
        .map(|n| (0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / length as f64).cos()) as f32)
        .collect();
    // The search compares every few samples, finds the best place a few samples apart, then
    // looks at every place near it.
    let stride = ((rate / 5_500.0) as usize).max(1);

    let at = |index: i64| -> f32 {
        if index < 0 {
            0.0
        } else {
            samples.get(index as usize).copied().unwrap_or(0.0)
        }
    };
    let out_length = (samples.len() as f64 / speed).ceil() as usize;
    let mut out = vec![0.0f32; out_length + length];
    let mut previous: i64 = 0;
    let mut piece = 0usize;
    while piece * hop < out_length {
        let wanted = (piece as f64 * hop as f64 * speed).round() as i64;
        let start = if piece == 0 {
            0
        } else {
            // What would naturally follow the piece laid down last.
            let follows = previous + hop as i64;
            let fit = |offset: i64, step: usize| -> f64 {
                let candidate = wanted + offset;
                let (mut sum, mut energy) = (0.0f64, 1e-9f64);
                let mut j = 0;
                while j < hop {
                    let a = f64::from(at(candidate + j as i64));
                    sum += a * f64::from(at(follows + j as i64));
                    energy += a * a;
                    j += step;
                }
                sum / energy.sqrt()
            };
            let coarse = (-tolerance..=tolerance)
                .step_by(stride)
                .map(|offset| (offset, fit(offset, stride)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(offset, _)| offset);
            let span = stride as i64;
            let fine = (coarse - span..=coarse + span)
                .filter(|offset| offset.abs() <= tolerance)
                .map(|offset| (offset, fit(offset, 1)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(coarse, |(offset, _)| offset);
            (wanted + fine).max(0)
        };
        let base = piece * hop;
        for (n, weight) in window.iter().enumerate() {
            out[base + n] += weight * at(start + n as i64);
        }
        previous = start;
        piece += 1;
    }
    // The first half piece had no window before it to add up with: it fades in otherwise.
    for (n, sample) in out.iter_mut().take(hop).enumerate() {
        *sample = at(n as i64);
    }
    out.truncate(out_length);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 22_050;

    fn tone(hz: f64, seconds: f64) -> Vec<f32> {
        let count = (f64::from(RATE) * seconds) as usize;
        (0..count)
            .map(|n| (0.5 * (std::f64::consts::TAU * hz * n as f64 / f64::from(RATE)).sin()) as f32)
            .collect()
    }

    /// The frequency of a stretch of sound, from how often it crosses zero going up.
    fn frequency(samples: &[f32]) -> f64 {
        let crossings = samples
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count();
        crossings as f64 * f64::from(RATE) / samples.len() as f64
    }

    fn loudness(samples: &[f32]) -> f64 {
        (samples
            .iter()
            .map(|&s| f64::from(s) * f64::from(s))
            .sum::<f64>()
            / samples.len() as f64)
            .sqrt()
    }

    #[test]
    fn full_speed_gives_the_recording_back() {
        let sound = tone(440.0, 0.3);
        assert_eq!(slow_down(&sound, RATE, 1.0), sound);
        assert!(slow_down(&[], RATE, 0.5).is_empty());
    }

    #[test]
    fn slower_is_longer_by_the_speed() {
        let sound = tone(440.0, 1.0);
        for speed in [0.9, 0.75, 0.5] {
            let slowed = slow_down(&sound, RATE, speed);
            assert_eq!(slowed.len(), (sound.len() as f64 / speed).ceil() as usize);
        }
    }

    #[test]
    fn the_pitch_and_the_loudness_stay_the_same() {
        for hz in [233.1, 440.0, 880.0] {
            let sound = tone(hz, 1.0);
            for speed in [0.75, 0.5] {
                let slowed = slow_down(&sound, RATE, speed);
                let middle = &slowed[slowed.len() / 4..slowed.len() * 3 / 4];
                let found = frequency(middle);
                assert!(
                    (found - hz).abs() < hz * 0.01,
                    "{hz} Hz at {speed}: {found}"
                );
                let level = loudness(middle) / loudness(&sound);
                assert!(
                    (0.9..1.1).contains(&level),
                    "{hz} Hz at {speed}: level {level}"
                );
            }
        }
    }

    #[test]
    fn a_change_of_note_comes_later_by_the_speed() {
        let mut sound = tone(440.0, 0.5);
        sound.extend(tone(660.0, 0.5));
        let slowed = slow_down(&sound, RATE, 0.5);
        let second = |from: f64, to: f64| {
            let span = |t: f64| (t * f64::from(RATE)) as usize;
            frequency(&slowed[span(from)..span(to)])
        };
        // The first note now lasts a second, and the second note the next second.
        assert!((second(0.2, 0.8) - 440.0).abs() < 5.0);
        assert!((second(1.2, 1.8) - 660.0).abs() < 7.0);
    }

    #[test]
    fn the_start_is_not_faded_in() {
        let sound = tone(440.0, 0.5);
        let slowed = slow_down(&sound, RATE, 0.5);
        assert_eq!(slowed[..200], sound[..200]);
    }
}
