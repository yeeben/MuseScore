//! Finding the beat from where the notes start.
//!
//! A solo line has no drummer, so the beat has to be inferred from the notes themselves:
//!
//! 1. Mark where each note starts, giving more weight to notes that are followed by a long
//!    gap, since longer notes tend to start on the beat.
//! 2. Find the spacings at which those marks most often repeat. Each is a possible beat
//!    length. Halves, doubles and thirds of each are kept as possibilities too, because a line
//!    of eighth notes repeats just as well at twice the tempo.
//! 3. For one beat length, lay beats through the piece so that they fall on note starts where
//!    they can and stay evenly spaced where they cannot. The spacing is allowed to drift, so a
//!    player who speeds up or slows down is followed.
//!
//! Choosing between the possible beat lengths needs the rhythm each one produces, so that
//! happens in [`crate::rhythm`].

use crate::notes::DetectedNote;

/// The time step the beat is searched on, in seconds.
const STEP: f64 = 0.005;
/// How wide a note start is drawn, in seconds: timing looser than this counts for less.
const START_WIDTH: f64 = 0.02;
pub(crate) const SLOWEST_BPM: f64 = 40.0;
pub(crate) const FASTEST_BPM: f64 = 260.0;
/// How strongly beats are held to an even spacing. With this value, a beat 5% early or late
/// costs a quarter of what landing on a strong note start gains.
const EVENNESS: f32 = 100.0;
/// How many repeating spacings are taken as starting points.
const SPACINGS_TRIED: usize = 6;
/// Beat times are smoothed over this many beats either side, to take out the jitter of
/// individual notes.
const SMOOTH_OVER: usize = 3;

/// The times of the beats through a recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Beats {
    /// When each beat falls, in seconds. Always at least two.
    pub times: Vec<f64>,
}

impl Beats {
    /// The typical tempo, in beats a minute.
    pub fn tempo_bpm(&self) -> f64 {
        let mut gaps: Vec<f64> = self
            .times
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .collect();
        gaps.sort_by(f64::total_cmp);
        60.0 / gaps[gaps.len() / 2]
    }

    /// Where a time falls, in beats counted from the first beat. Half-way between the third
    /// and fourth beats is 2.5. Times outside the beats continue at the nearest spacing.
    pub fn position(&self, time: f64) -> f64 {
        let last = self.times.len() - 2;
        let index = self
            .times
            .partition_point(|&beat| beat <= time)
            .saturating_sub(1)
            .min(last);
        let gap = self.times[index + 1] - self.times[index];
        index as f64 + (time - self.times[index]) / gap
    }

    /// The time of a position in beats: the reverse of [`Beats::position`].
    pub fn time_at(&self, position: f64) -> f64 {
        let last = self.times.len() - 2;
        let index = (position.floor().max(0.0) as usize).min(last);
        let gap = self.times[index + 1] - self.times[index];
        self.times[index] + (position - index as f64) * gap
    }
}

/// Where a note starts and how much it should count towards finding the beat.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Start {
    pub time: f64,
    pub weight: f32,
}

/// The start of every note, weighted by the time until the next note starts.
pub(crate) fn starts(notes: &[DetectedNote]) -> Vec<Start> {
    notes
        .iter()
        .enumerate()
        .map(|(index, note)| {
            let until_next = notes
                .get(index + 1)
                .map_or(note.seconds(), |next| next.start - note.start);
            Start {
                time: note.start,
                weight: (until_next.clamp(0.1, 1.0) as f32).sqrt(),
            }
        })
        .collect()
}

/// The note starts drawn as a curve over time: a bump at each start, as tall as its weight.
fn curve(starts: &[Start]) -> Vec<f32> {
    let length = starts.last().map_or(0.0, |start| start.time) + 2.0;
    let mut curve = vec![0.0f32; (length / STEP) as usize + 1];
    let reach = (3.0 * START_WIDTH / STEP) as isize;
    for start in starts {
        let centre = start.time / STEP;
        for offset in -reach..=reach {
            let index = centre.round() as isize + offset;
            if index < 0 || index as usize >= curve.len() {
                continue;
            }
            let distance = (index as f64 - centre) * STEP / START_WIDTH;
            let height = start.weight * (-0.5 * distance * distance).exp() as f32;
            let slot = &mut curve[index as usize];
            *slot = slot.max(height);
        }
    }
    curve
}

/// Beat lengths worth trying, in seconds: the spacings at which note starts most often
/// repeat, and simple multiples of them.
pub(crate) fn likely_beat_lengths(starts: &[Start]) -> Vec<f64> {
    let curve = curve(starts);
    let shortest = (60.0 / FASTEST_BPM / STEP).floor() as usize;
    let longest = ((60.0 / SLOWEST_BPM / STEP).ceil() as usize).min(curve.len() / 2);
    if longest <= shortest + 2 {
        return Vec::new();
    }

    // How well the curve matches itself shifted by each spacing.
    let agreement: Vec<f32> = (0..=longest + 1)
        .map(|shift| {
            if shift + 1 < shortest {
                return 0.0;
            }
            let pairs = curve.len() - shift;
            curve[..pairs]
                .iter()
                .zip(&curve[shift..])
                .map(|(a, b)| a * b)
                .sum::<f32>()
                / pairs as f32
        })
        .collect();

    let mut peaks: Vec<(f64, f32)> = (shortest.max(1)..=longest)
        .filter(|&shift| {
            agreement[shift] > 0.0
                && agreement[shift] >= agreement[shift - 1]
                && agreement[shift] > agreement[shift + 1]
        })
        .map(|shift| {
            // Place the peak between steps by fitting a parabola.
            let (before, here, after) =
                (agreement[shift - 1], agreement[shift], agreement[shift + 1]);
            let bend = before - 2.0 * here + after;
            let offset = if bend < 0.0 {
                (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            ((shift as f64 + f64::from(offset)) * STEP, here)
        })
        .collect();
    peaks.sort_by(|a, b| b.1.total_cmp(&a.1));
    peaks.truncate(SPACINGS_TRIED);

    let mut lengths: Vec<f64> = Vec::new();
    for multiple in [1.0, 0.5, 2.0, 2.0 / 3.0, 1.5] {
        for &(spacing, _) in &peaks {
            let length = spacing * multiple;
            let in_range = (60.0 / FASTEST_BPM..=60.0 / SLOWEST_BPM).contains(&length);
            let is_new = lengths
                .iter()
                .all(|&known| (length / known).ln().abs() > 0.04);
            if in_range && is_new {
                lengths.push(length);
            }
        }
    }
    lengths
}

/// Lays beats of about `beat_length` seconds through the note starts, covering at least the
/// time from `from` to `to`.
///
/// This is the dynamic-programming beat tracker of Ellis (2007): every moment is scored as a
/// possible beat by what is found there plus the best earlier beat it could follow, where
/// following at an uneven spacing costs something.
pub(crate) fn track(starts: &[Start], beat_length: f64, from: f64, to: f64) -> Beats {
    let curve = curve(starts);
    let ideal = beat_length / STEP;
    let nearest = ((ideal * 0.5).round() as usize).max(1);
    let furthest = ((ideal * 2.0).round() as usize).max(nearest + 1);
    let unevenness: Vec<f32> = (0..=furthest)
        .map(|gap| {
            let ratio = (gap.max(1) as f64 / ideal).ln() as f32;
            EVENNESS * ratio * ratio
        })
        .collect();

    let mut score = vec![0.0f32; curve.len()];
    let mut came_from = vec![usize::MAX; curve.len()];
    for at in 0..curve.len() {
        // Follow the best earlier beat, unless starting afresh here is better: that is only
        // ever so before the first notes, and keeps beats from being invented ahead of them.
        let mut best = 0.0f32;
        let mut from_index = usize::MAX;
        if at >= nearest {
            for gap in nearest..=furthest.min(at) {
                let candidate = score[at - gap] - unevenness[gap];
                if candidate > best {
                    best = candidate;
                    from_index = at - gap;
                }
            }
        }
        score[at] = curve[at] + best;
        came_from[at] = from_index;
    }

    // Walk back from the best beat in the final stretch.
    let tail = curve.len().saturating_sub(ideal.round() as usize + 1);
    let mut at = (tail..curve.len())
        .max_by(|&a, &b| score[a].total_cmp(&score[b]))
        .unwrap_or(0);
    let mut times = vec![at as f64 * STEP];
    while came_from[at] != usize::MAX {
        at = came_from[at];
        times.push(at as f64 * STEP);
    }
    times.reverse();
    // Beats after the last note have nothing to hold them in place: lay them again below, at
    // the spacing the playing ended with.
    let last_start = starts.last().map_or(0.0, |start| start.time);
    times.retain(|&time| time <= last_start + 0.25 * beat_length);
    if times.len() < 2 {
        times = vec![0.0, beat_length];
    }

    let mut times = smoothed(&times);
    let opening = (times[times.len().min(5) - 1] - times[0]) / (times.len().min(5) - 1) as f64;
    while times[0] > from {
        times.insert(0, times[0] - opening);
    }
    let count = times.len();
    let closing = (times[count - 1] - times[count - count.min(5)]) / (count.min(5) - 1) as f64;
    while times[times.len() - 1] < to {
        times.push(times[times.len() - 1] + closing);
    }
    Beats { times }
}

/// Replaces each beat time with where a straight line through its neighbours puts it, so that
/// the beat moves smoothly instead of chasing every note.
fn smoothed(times: &[f64]) -> Vec<f64> {
    (0..times.len())
        .map(|index| {
            let low = index.saturating_sub(SMOOTH_OVER);
            let high = (index + SMOOTH_OVER).min(times.len() - 1);
            let count = (high - low + 1) as f64;
            if count < 3.0 {
                return times[index];
            }
            let mean_index = (low + high) as f64 / 2.0;
            let mean_time = times[low..=high].iter().sum::<f64>() / count;
            let mut slope_top = 0.0;
            let mut slope_bottom = 0.0;
            for (offset, &time) in times[low..=high].iter().enumerate() {
                let distance = (low + offset) as f64 - mean_index;
                slope_top += distance * (time - mean_time);
                slope_bottom += distance * distance;
            }
            mean_time + slope_top / slope_bottom * (index as f64 - mean_index)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clicks(beat_length: f64, count: usize) -> Vec<Start> {
        (0..count)
            .map(|index| Start {
                time: 0.5 + index as f64 * beat_length,
                weight: 1.0,
            })
            .collect()
    }

    #[test]
    fn positions_count_beats_and_fractions() {
        let beats = Beats {
            times: vec![1.0, 1.5, 2.0, 2.6],
        };
        assert!((beats.position(1.0) - 0.0).abs() < 1e-9);
        assert!((beats.position(1.75) - 1.5).abs() < 1e-9);
        assert!((beats.position(2.3) - 2.5).abs() < 1e-9);
        // Before the first beat and after the last, the nearest spacing carries on.
        assert!((beats.position(0.5) + 1.0).abs() < 1e-9);
        assert!((beats.position(3.2) - 4.0).abs() < 1e-9);
        for position in [-1.0, 0.0, 0.25, 1.5, 2.5, 4.0] {
            assert!((beats.position(beats.time_at(position)) - position).abs() < 1e-9);
        }
        assert!((beats.tempo_bpm() - 120.0).abs() < 1e-6);
    }

    #[test]
    fn even_clicks_give_their_own_spacing_first() {
        for beat_length in [0.3, 0.4286, 0.5, 0.75] {
            let lengths = likely_beat_lengths(&clicks(beat_length, 24));
            let nearest = lengths
                .iter()
                .map(|length| (length / beat_length - 1.0).abs())
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 0.01, "{beat_length}: {lengths:?}");
        }
    }

    #[test]
    fn beats_land_on_even_clicks() {
        let starts = clicks(0.5, 20);
        let beats = track(&starts, 0.5, 0.0, 11.0);
        assert!((beats.tempo_bpm() - 120.0).abs() < 0.5);
        for start in &starts {
            let position = beats.position(start.time);
            assert!(
                (position - position.round()).abs() < 0.03,
                "the click at {} fell at beat {position}",
                start.time
            );
        }
        assert!(beats.times[0] <= 0.0 && beats.times[beats.times.len() - 1] >= 11.0);
    }

    #[test]
    fn beats_follow_a_player_who_speeds_up() {
        // From 100 to about 120 beats a minute over 40 beats.
        let mut time = 0.5;
        let mut starts = Vec::new();
        for index in 0..40 {
            starts.push(Start { time, weight: 1.0 });
            time += 0.6 * (1.0 - 0.0045 * index as f64);
        }
        let beats = track(&starts, 0.55, 0.0, time);
        for start in &starts {
            let position = beats.position(start.time);
            assert!(
                (position - position.round()).abs() < 0.06,
                "the click at {} fell at beat {position}",
                start.time
            );
        }
    }

    #[test]
    fn beats_carry_on_through_a_silence() {
        // Eight clicks, four beats of nothing, eight more clicks still in time.
        let mut starts = clicks(0.5, 8);
        starts.extend((12..20).map(|index| Start {
            time: 0.5 + index as f64 * 0.5,
            weight: 1.0,
        }));
        let beats = track(&starts, 0.5, 0.0, 10.5);
        let first = beats.position(starts[0].time).round();
        let last = beats.position(starts[15].time).round();
        assert_eq!(last - first, 19.0);
    }
}
