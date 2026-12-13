//! Following the pitch of an instrument that plays one note at a time.
//!
//! This is the pYIN method (Mauch and Dixon, 2014), which needs no trained model:
//!
//! 0. Throw away everything above about 2.5 kHz. The pitch is carried below that. What is
//!    above is breath, and bright overtones that make a note look as if it repeats at half
//!    its real speed, which would put it an octave too low.
//! 1. Every 10 ms, compare a short stretch of sound with itself shifted by every plausible
//!    period. A shift that matches well is a candidate pitch. This is the YIN "difference
//!    function".
//! 2. Instead of trusting one candidate, keep several, each with a probability.
//! 3. Choose one path through all the frames that follows likely candidates and does not jump
//!    about, deciding at the same time where no note is sounding at all.
//!
//! The result is a pitch curve, not notes: [`crate::notes`] turns the curve into notes.

/// The search range and time step of the pitch tracker.
#[derive(Debug, Clone, PartialEq)]
pub struct PitchSettings {
    /// The lowest pitch looked for, in hertz.
    pub lowest_hz: f32,
    /// The highest pitch looked for, in hertz.
    pub highest_hz: f32,
    /// The time between pitch readings, in seconds.
    pub hop_seconds: f32,
}

impl PitchSettings {
    /// Settings for an alto saxophone.
    ///
    /// The instrument sounds from D♭3 (139 Hz) to about A5 (880 Hz), with altissimo above
    /// that. The range searched is a little wider at both ends. Keeping it this narrow is what
    /// removes most octave errors.
    pub fn alto_sax() -> PitchSettings {
        PitchSettings {
            lowest_hz: 123.0,
            highest_hz: 1600.0,
            hop_seconds: 0.01,
        }
    }
}

/// One reading of the pitch curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PitchFrame {
    /// The time of the reading, in seconds from the start of the recording.
    pub time: f64,
    /// The pitch in hertz, or `None` where no note is sounding.
    pub hz: Option<f32>,
    /// How strongly the sound repeats here, from 0 (noise or silence) to 1 (a clear note).
    pub voiced: f32,
    /// Loudness in decibels relative to full scale (0 is the loudest a file can hold).
    pub level_db: f32,
}

/// The pitch curve of a whole recording.
#[derive(Debug, Clone, PartialEq)]
pub struct PitchTrack {
    /// The time between readings, in seconds.
    pub hop_seconds: f64,
    /// The readings, in time order.
    pub frames: Vec<PitchFrame>,
}

/// One possible pitch for a frame.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    hz: f32,
    probability: f32,
}

/// How finely the path-finding step divides each semitone.
const BINS_PER_SEMITONE: f32 = 5.0;
/// Cost of starting or stopping a note (the negative log of a 1% chance).
const SWITCH_COST: f32 = 4.6;
/// Cost of jumping straight to a distant pitch, as in a slurred leap.
const LEAP_COST: f32 = 4.6;
/// Cost of holding a pitch through a frame that offers no candidate near it.
const MISSING_COST: f32 = 6.9;
/// The share of belief given to the best match when no match is good.
const NO_MATCH_WEIGHT: f32 = 0.01;
/// The fastest glide followed without calling it a leap, in semitones per second.
const FASTEST_GLIDE: f32 = 250.0;
/// Frames this far below the loudest frame are treated as silence, in decibels.
const SILENCE_BELOW_PEAK_DB: f32 = 60.0;
/// The quietest level reported, in decibels.
const FLOOR_DB: f32 = -120.0;
/// How much the path-finding step doubts "no note" when weighing it against a candidate pitch.
/// Without it, a breathy tone, whose candidates are only moderately sure, is taken for silence.
const SILENCE_DOUBT: f32 = 0.2;
/// The sound is thinned to the lowest sample rate that is at least this, in hertz.
const WORKING_RATE: u32 = 14_000;
/// Sound above this is filtered out before the pitch is followed, in hertz.
const KEEP_BELOW_HZ: f32 = 2500.0;

/// Follows the pitch of a recording of one instrument playing one note at a time.
///
/// `samples` is one channel of sound and `sample_rate` its samples per second.
pub fn track_pitch(samples: &[f32], sample_rate: u32, settings: &PitchSettings) -> PitchTrack {
    let (thinned, sample_rate) = thin(samples, sample_rate.max(1));
    let samples = thinned.as_slice();
    let rate = sample_rate as f32;
    let hop = ((rate * settings.hop_seconds).round() as usize).max(1);
    let hop_seconds = hop as f64 / f64::from(sample_rate);

    let lowest = settings.lowest_hz.max(20.0);
    let highest = settings.highest_hz.max(lowest * 2.0).min(rate / 4.0);
    let longest_period = (rate / lowest).ceil() as usize;
    let shortest_period = ((rate / highest).floor() as usize).max(2);
    // Long enough to hold two cycles of the lowest note, and at least 25 ms.
    let window = (2 * longest_period).max((0.025 * rate) as usize);

    if samples.is_empty() || longest_period <= shortest_period + 2 {
        return PitchTrack {
            hop_seconds,
            frames: Vec::new(),
        };
    }

    // Pad so that frame `i` is centred on sample `i * hop`.
    let mut padded = vec![0.0f32; window / 2];
    padded.extend_from_slice(samples);
    let frame_count = samples.len().div_ceil(hop);
    let needed = (frame_count - 1) * hop + window + longest_period + 1;
    if padded.len() < needed {
        padded.resize(needed, 0.0);
    }

    let mut analyser = FrameAnalyser::new(window, shortest_period, longest_period, rate);
    let mut candidates = Vec::with_capacity(frame_count);
    let mut levels = Vec::with_capacity(frame_count);

    for index in 0..frame_count {
        let start = index * hop;
        let frame = &padded[start..start + window + longest_period + 1];
        levels.push(level_db(frame, window / 2, hop));
        candidates.push(analyser.candidates(frame));
    }

    let peak = levels.iter().copied().fold(FLOOR_DB, f32::max);
    for (frame_candidates, &level) in candidates.iter_mut().zip(&levels) {
        if level < peak - SILENCE_BELOW_PEAK_DB {
            frame_candidates.clear();
        }
    }

    let bins = PitchBins::new(lowest, highest);
    let glide_bins = (FASTEST_GLIDE * hop_seconds as f32 * BINS_PER_SEMITONE)
        .round()
        .max(1.0) as usize;
    let path = best_path(&candidates, &bins, glide_bins);

    let frames = path
        .iter()
        .zip(&candidates)
        .zip(&levels)
        .enumerate()
        .map(|(index, ((&bin, frame_candidates), &level))| {
            let voiced: f32 = frame_candidates.iter().map(|c| c.probability).sum();
            PitchFrame {
                time: index as f64 * hop_seconds,
                hz: bin.map(|bin| bins.pitch_near(bin, frame_candidates)),
                voiced: voiced.min(1.0),
                level_db: level,
            }
        })
        .collect();

    PitchTrack {
        hop_seconds,
        frames,
    }
}

/// Filters out everything above [`KEEP_BELOW_HZ`] and lowers the sample rate by a whole factor
/// to save work.
///
/// Returns the sound and its new sample rate.
fn thin(samples: &[f32], sample_rate: u32) -> (Vec<f32>, u32) {
    let factor = (sample_rate / WORKING_RATE).max(1) as usize;

    // A low-pass filter: a windowed sinc about 1.6 ms long.
    let half = ((sample_rate as f32 * 0.0008).ceil() as usize).max(4);
    let cutoff = (KEEP_BELOW_HZ / sample_rate as f32).min(0.45);
    let mut taps: Vec<f32> = (0..=2 * half)
        .map(|index| {
            let offset = index as f32 - half as f32;
            let sinc = if offset == 0.0 {
                2.0 * cutoff
            } else {
                (std::f32::consts::TAU * cutoff * offset).sin() / (std::f32::consts::PI * offset)
            };
            let window = 0.5 + 0.5 * (std::f32::consts::PI * offset / (half as f32 + 1.0)).cos();
            sinc * window
        })
        .collect();
    let total: f32 = taps.iter().sum();
    for tap in taps.iter_mut() {
        *tap /= total;
    }

    let mut padded = vec![0.0f32; half];
    padded.extend_from_slice(samples);
    padded.resize(samples.len() + 2 * half + factor, 0.0);
    let thinned = (0..samples.len().div_ceil(factor))
        .map(|index| dot(&padded[index * factor..index * factor + taps.len()], &taps))
        .collect();
    (thinned, sample_rate / factor as u32)
}

/// Loudness of the `2 * half_width` samples around `centre`, in decibels.
fn level_db(frame: &[f32], centre: usize, half_width: usize) -> f32 {
    let start = centre.saturating_sub(half_width);
    let end = (centre + half_width).min(frame.len());
    let slice = &frame[start..end];
    if slice.is_empty() {
        return FLOOR_DB;
    }
    let mean_square = slice
        .iter()
        .map(|&x| f64::from(x) * f64::from(x))
        .sum::<f64>()
        / slice.len() as f64;
    if mean_square <= 0.0 {
        return FLOOR_DB;
    }
    ((10.0 * mean_square.log10()) as f32).max(FLOOR_DB)
}

/// The sum of the products of two equally long slices, written so that it can be vectorised.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0.0f32; 8];
    let chunks_a = a.chunks_exact(8);
    let chunks_b = b.chunks_exact(8);
    let rest: f32 = chunks_a
        .remainder()
        .iter()
        .zip(chunks_b.remainder())
        .map(|(x, y)| x * y)
        .sum();
    for (chunk_a, chunk_b) in chunks_a.zip(chunks_b) {
        for ((lane, x), y) in lanes.iter_mut().zip(chunk_a).zip(chunk_b) {
            *lane += x * y;
        }
    }
    lanes.iter().sum::<f32>() + rest
}

/// The chance that a threshold drawn from the pYIN prior lies below `x`.
///
/// The prior is a beta distribution with parameters 2 and 18, whose mean is 0.1: most of the
/// belief is in strict thresholds, some in lenient ones.
fn threshold_share_below(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(18) * (1.0 + 18.0 * x)
}

/// Finds the candidate pitches of one frame. Holds its working memory between frames.
struct FrameAnalyser {
    window: usize,
    shortest_period: usize,
    longest_period: usize,
    rate: f32,
    /// Running totals of the squared samples.
    energy: Vec<f64>,
    /// The normalised difference for each shift.
    difference: Vec<f32>,
}

impl FrameAnalyser {
    fn new(window: usize, shortest_period: usize, longest_period: usize, rate: f32) -> Self {
        FrameAnalyser {
            window,
            shortest_period,
            longest_period,
            rate,
            energy: vec![0.0; window + longest_period + 2],
            difference: vec![1.0; longest_period + 2],
        }
    }

    /// The candidate pitches of a frame of `window + longest_period + 1` samples.
    fn candidates(&mut self, frame: &[f32]) -> Vec<Candidate> {
        let window = self.window;
        let last = self.longest_period + 1;

        self.energy[0] = 0.0;
        for (index, &sample) in frame.iter().enumerate() {
            self.energy[index + 1] = self.energy[index] + f64::from(sample) * f64::from(sample);
        }
        let fixed_energy = self.energy[window];
        if fixed_energy < 1e-9 * window as f64 {
            return Vec::new();
        }

        // The YIN difference function, normalised by its running mean so that it starts at 1
        // and dips towards 0 at shifts where the sound repeats.
        let mut running = 0.0f64;
        self.difference[0] = 1.0;
        for shift in 1..=last {
            let shifted_energy = self.energy[shift + window] - self.energy[shift];
            let product = f64::from(dot(&frame[..window], &frame[shift..shift + window]));
            let raw = (fixed_energy + shifted_energy - 2.0 * product).max(0.0);
            running += raw;
            self.difference[shift] = if running > 0.0 {
                (raw * shift as f64 / running) as f32
            } else {
                1.0
            };
        }

        // Each dip claims the thresholds that it is the first dip to fall under.
        let mut found: Vec<Candidate> = Vec::new();
        let mut lowest_so_far = 1.0f32;
        let mut deepest: Option<usize> = None;
        for shift in self.shortest_period..last {
            let here = self.difference[shift];
            if here >= self.difference[shift - 1] || here > self.difference[shift + 1] {
                continue;
            }
            let (period, value) = self.bottom_of_dip(shift);
            if value >= lowest_so_far {
                continue;
            }
            let probability = threshold_share_below(lowest_so_far) - threshold_share_below(value);
            lowest_so_far = value;
            deepest = Some(found.len());
            found.push(Candidate {
                hz: self.rate / period,
                probability,
            });
        }
        // Thresholds stricter than every dip give a little belief to the deepest one.
        if let Some(index) = deepest {
            found[index].probability += NO_MATCH_WEIGHT * threshold_share_below(lowest_so_far);
        }
        found.retain(|candidate| candidate.probability > 1e-5);
        found
    }

    /// The true bottom of a dip, which usually lies between two whole shifts: its period in
    /// samples and its depth, found by fitting a parabola through the three nearest values.
    ///
    /// The depth matters as much as the place. A note whose period is 26.5 samples looks
    /// shallow at shifts 26 and 27 but deep at 53, twice the period, and would be read an
    /// octave low if the whole-shift values were compared.
    fn bottom_of_dip(&self, shift: usize) -> (f32, f32) {
        let before = self.difference[shift - 1];
        let here = self.difference[shift];
        let after = self.difference[shift + 1];
        let curve = before - 2.0 * here + after;
        if curve <= 0.0 {
            return (shift as f32, here);
        }
        let offset = (0.5 * (before - after) / curve).clamp(-1.0, 1.0);
        let depth = here - 0.25 * (before - after) * offset;
        (shift as f32 + offset, depth.max(0.0))
    }
}

/// The pitch steps that the path is chosen over.
struct PitchBins {
    lowest_hz: f32,
    count: usize,
}

impl PitchBins {
    fn new(lowest_hz: f32, highest_hz: f32) -> PitchBins {
        let semitones = 12.0 * (highest_hz / lowest_hz).log2();
        PitchBins {
            lowest_hz,
            count: (semitones * BINS_PER_SEMITONE).ceil() as usize + 1,
        }
    }

    /// Where a pitch falls, in bins and fractions of a bin.
    fn position(&self, hz: f32) -> f32 {
        12.0 * (hz / self.lowest_hz).log2() * BINS_PER_SEMITONE
    }

    fn bin_of(&self, hz: f32) -> Option<usize> {
        let position = self.position(hz).round();
        (position >= 0.0 && (position as usize) < self.count).then_some(position as usize)
    }

    fn centre_hz(&self, bin: usize) -> f32 {
        self.lowest_hz * 2f32.powf(bin as f32 / (12.0 * BINS_PER_SEMITONE))
    }

    /// The measured pitch nearest a bin, or the middle of the bin if nothing was measured
    /// close to it.
    fn pitch_near(&self, bin: usize, candidates: &[Candidate]) -> f32 {
        candidates
            .iter()
            .map(|candidate| {
                (
                    candidate.hz,
                    (self.position(candidate.hz) - bin as f32).abs(),
                )
            })
            .filter(|&(_, distance)| distance <= 1.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(|| self.centre_hz(bin), |(hz, _)| hz)
    }
}

/// Chooses, for every frame, a pitch bin or `None` for "no note", so that the whole sequence is
/// as likely as possible. This is the Viterbi algorithm, working in costs (negative logs).
fn best_path(
    candidates: &[Vec<Candidate>],
    bins: &PitchBins,
    glide_bins: usize,
) -> Vec<Option<usize>> {
    let count = bins.count;
    let silent = count;
    // Moving a few bins is cheap, and dearer the further it goes.
    let glide_cost: Vec<f32> = (0..=glide_bins)
        .map(|distance| -((glide_bins + 1 - distance) as f32 / (glide_bins + 1) as f32).ln())
        .collect();

    let mut score = vec![0.0f32; count + 1];
    let mut next = vec![0.0f32; count + 1];
    let mut came_from: Vec<u16> = Vec::with_capacity(candidates.len() * (count + 1));
    let mut frame_cost = vec![MISSING_COST; count];

    for frame in candidates {
        frame_cost.fill(0.0);
        let mut voiced = 0.0f32;
        for candidate in frame {
            voiced += candidate.probability;
            if let Some(bin) = bins.bin_of(candidate.hz) {
                frame_cost[bin] += candidate.probability;
            }
        }
        for cost in frame_cost.iter_mut() {
            *cost = if *cost > 0.0 {
                (-cost.ln()).min(MISSING_COST)
            } else {
                MISSING_COST
            };
        }
        let silent_cost = -((1.0 - voiced) * SILENCE_DOUBT).max(1e-3).ln();

        let (cheapest_bin, cheapest) = score[..count]
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));

        for bin in 0..count {
            // Arrive by a leap from the best pitch anywhere, or from silence...
            let mut best = cheapest + LEAP_COST;
            let mut from = cheapest_bin;
            if score[silent] + SWITCH_COST < best {
                best = score[silent] + SWITCH_COST;
                from = silent;
            }
            // ...or by staying near where the pitch already was.
            let low = bin.saturating_sub(glide_bins);
            let high = (bin + glide_bins).min(count - 1);
            for (previous, &previous_score) in score.iter().enumerate().take(high + 1).skip(low) {
                let cost = previous_score + glide_cost[previous.abs_diff(bin)];
                if cost < best {
                    best = cost;
                    from = previous;
                }
            }
            next[bin] = best + frame_cost[bin];
            came_from.push(from as u16);
        }

        if cheapest + SWITCH_COST < score[silent] {
            next[silent] = cheapest + SWITCH_COST + silent_cost;
            came_from.push(cheapest_bin as u16);
        } else {
            next[silent] = score[silent] + silent_cost;
            came_from.push(silent as u16);
        }
        std::mem::swap(&mut score, &mut next);
    }

    // Walk back from the cheapest ending.
    let mut state = score
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map_or(silent, |(index, _)| index);
    let mut path = vec![None; candidates.len()];
    for index in (0..candidates.len()).rev() {
        path[index] = (state != silent).then_some(state);
        state = usize::from(came_from[index * (count + 1) + state]);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{cents_between, hz_of_midi, render, SaxLike, SynthNote};

    const RATE: u32 = 44_100;

    fn sine(hz: f32, seconds: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize)
            .map(|n| 0.5 * (std::f32::consts::TAU * hz * n as f32 / RATE as f32).sin())
            .collect()
    }

    /// The typical pitch over the middle of the track, and the share of frames with a pitch.
    fn summary(track: &PitchTrack) -> (f32, f32) {
        let middle = &track.frames[track.frames.len() / 4..track.frames.len() * 3 / 4];
        let mut pitches: Vec<f32> = middle.iter().filter_map(|frame| frame.hz).collect();
        pitches.sort_by(f32::total_cmp);
        let voiced = pitches.len() as f32 / middle.len() as f32;
        (
            pitches.get(pitches.len() / 2).copied().unwrap_or(0.0),
            voiced,
        )
    }

    #[test]
    fn a_sine_is_followed_across_the_range() {
        for hz in [139.0, 220.0, 311.1, 440.0, 659.3, 880.0, 1396.9] {
            let track = track_pitch(&sine(hz, 0.6), RATE, &PitchSettings::alto_sax());
            let (found, voiced) = summary(&track);
            assert!(voiced > 0.95, "{hz} Hz: only {voiced} voiced");
            assert!(
                cents_between(found, hz).abs() < 5.0,
                "{hz} Hz was heard as {found} Hz"
            );
        }
    }

    #[test]
    fn a_saxophone_like_tone_keeps_its_octave() {
        // Low notes have overtones far stronger than their fundamental.
        let voice = SaxLike::plain(RATE);
        for midi in [49.0, 53.0, 58.0, 65.0, 70.0, 77.0, 81.0, 87.0] {
            let sound = render(&[SynthNote::new(0.05, 0.7, midi)], 0.8, &voice);
            let track = track_pitch(&sound, RATE, &PitchSettings::alto_sax());
            let (found, voiced) = summary(&track);
            assert!(voiced > 0.95, "note {midi}: only {voiced} voiced");
            assert!(
                cents_between(found, hz_of_midi(midi, 440.0)).abs() < 10.0,
                "note {midi} was heard as {found} Hz"
            );
        }
    }

    #[test]
    fn silence_has_no_pitch() {
        let track = track_pitch(
            &vec![0.0; RATE as usize / 2],
            RATE,
            &PitchSettings::alto_sax(),
        );
        assert_eq!(track.frames.len(), 50);
        assert!(track.frames.iter().all(|frame| frame.hz.is_none()));
    }

    #[test]
    fn noise_is_mostly_not_a_note() {
        let mut state = 12345u32;
        let noise: Vec<f32> = (0..RATE)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state as f32 / u32::MAX as f32 - 0.5) * 0.6
            })
            .collect();
        let track = track_pitch(&noise, RATE, &PitchSettings::alto_sax());
        let voiced = track
            .frames
            .iter()
            .filter(|frame| frame.hz.is_some())
            .count();
        assert!(
            voiced * 10 < track.frames.len(),
            "{voiced} of {} noise frames were given a pitch",
            track.frames.len()
        );
    }

    #[test]
    fn a_note_between_silences_starts_and_stops_on_time() {
        let voice = SaxLike::plain(RATE);
        let sound = render(&[SynthNote::new(0.30, 0.40, 67.0)], 1.0, &voice);
        let track = track_pitch(&sound, RATE, &PitchSettings::alto_sax());
        let first = track
            .frames
            .iter()
            .find(|frame| frame.hz.is_some())
            .unwrap();
        let last = track
            .frames
            .iter()
            .rfind(|frame| frame.hz.is_some())
            .unwrap();
        assert!(
            (first.time - 0.30).abs() < 0.03,
            "started at {}",
            first.time
        );
        assert!((last.time - 0.70).abs() < 0.04, "stopped at {}", last.time);
    }

    #[test]
    fn a_breathy_tone_is_still_a_note() {
        let voice = SaxLike {
            breath: 0.2,
            ..SaxLike::plain(RATE)
        };
        for midi in [53.0, 65.0, 77.0] {
            let sound = render(&[SynthNote::new(0.05, 0.7, midi)], 0.8, &voice);
            let track = track_pitch(&sound, RATE, &PitchSettings::alto_sax());
            let (found, voiced) = summary(&track);
            assert!(voiced > 0.95, "note {midi}: only {voiced} voiced");
            assert!(cents_between(found, hz_of_midi(midi, 440.0)).abs() < 10.0);
        }
    }

    #[test]
    fn thinning_keeps_low_sounds_and_removes_high_ones() {
        let loudness = |sound: &[f32]| {
            let middle = &sound[sound.len() / 4..sound.len() * 3 / 4];
            (middle.iter().map(|x| x * x).sum::<f32>() / middle.len() as f32).sqrt()
        };
        let (low, rate) = thin(&sine(1000.0, 0.2), RATE);
        assert_eq!(rate, 14_700);
        assert_eq!(low.len(), 2940);
        assert!((loudness(&low) - 0.3536).abs() < 0.01, "{}", loudness(&low));
        let (high, _) = thin(&sine(9000.0, 0.2), RATE);
        assert!(loudness(&high) < 0.004, "{}", loudness(&high));
        // A recording already at a low rate keeps its rate but is still filtered.
        let high_at_low_rate: Vec<f32> = (0..4410)
            .map(|n| 0.5 * (std::f32::consts::TAU * 9000.0 * n as f32 / 22_050.0).sin())
            .collect();
        let (same_rate, rate) = thin(&high_at_low_rate, 22_050);
        assert_eq!((same_rate.len(), rate), (4410, 22_050));
        assert!(loudness(&same_rate) < 0.004, "{}", loudness(&same_rate));
    }

    #[test]
    fn a_bright_note_between_two_shifts_keeps_its_octave() {
        // D♭5 has a period of 26.5 samples at the working rate: the hardest case, because
        // twice the period is a whole number of samples and so matches more exactly.
        let bright = |hz: f32| -> Vec<f32> {
            (0..(0.5 * RATE as f32) as usize)
                .map(|n| {
                    let angle = std::f32::consts::TAU * hz * n as f32 / RATE as f32;
                    (1..=8).map(|k| (angle * k as f32).sin()).sum::<f32>() * 0.08
                })
                .collect()
        };
        for hz in [554.37, 587.33, 277.18, 880.0, 1108.7] {
            let track = track_pitch(&bright(hz), RATE, &PitchSettings::alto_sax());
            let (found, voiced) = summary(&track);
            assert!(voiced > 0.95, "{hz} Hz: only {voiced} voiced");
            assert!(
                cents_between(found, hz).abs() < 10.0,
                "{hz} Hz was heard as {found} Hz"
            );
        }
    }

    #[test]
    fn frames_are_ten_milliseconds_apart() {
        let track = track_pitch(&sine(440.0, 0.25), RATE, &PitchSettings::alto_sax());
        assert_eq!(track.frames.len(), 25);
        assert!((track.hop_seconds - 0.01).abs() < 1e-9);
        assert!((track.frames[10].time - 0.10).abs() < 1e-9);
    }

    #[test]
    fn an_empty_recording_gives_an_empty_track() {
        let track = track_pitch(&[], RATE, &PitchSettings::alto_sax());
        assert!(track.frames.is_empty());
    }

    #[test]
    fn threshold_shares_run_from_nought_to_one() {
        assert!(threshold_share_below(0.0).abs() < 1e-6);
        assert!((threshold_share_below(1.0) - 1.0).abs() < 1e-6);
        // The mean of the prior is 0.1, so a little over half lies below it.
        let below_mean = threshold_share_below(0.1);
        assert!(below_mean > 0.5 && below_mean < 0.65, "{below_mean}");
    }
}
