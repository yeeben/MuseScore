//! A synthetic saxophone, for testing the detector against notes that are known exactly.
//!
//! Real recordings have no answer sheet. This module makes sound with the features that make
//! saxophone transcription hard (overtones stronger than the fundamental, vibrato, scoops,
//! breath noise, slurs, tonguing, room reverberation) from a list of notes, so that what the
//! detector finds can be compared with what was played.
//!
//! It is a test signal, not a convincing instrument, and passing these tests does not show how
//! well the detector does on a real recording.

use std::io::Write;
use std::path::Path;

use crate::notes::DetectedNote;

/// One note for the synthetic saxophone to play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynthNote {
    /// When the note starts, in seconds.
    pub start: f64,
    /// How long it lasts, in seconds.
    pub seconds: f64,
    /// Its pitch as a MIDI number; fractions are allowed.
    pub midi: f32,
    /// Its loudness, from 0 to 1.
    pub level: f32,
}

impl SynthNote {
    /// A note at a moderate loudness.
    pub fn new(start: f64, seconds: f64, midi: f32) -> SynthNote {
        SynthNote {
            start,
            seconds,
            midi,
            level: 0.5,
        }
    }
}

/// How the synthetic saxophone plays.
///
/// A note that starts exactly where the one before it ends is slurred: the sound does not
/// stop and the pitch moves straight to the new note. Any other note is tongued.
#[derive(Debug, Clone, PartialEq)]
pub struct SaxLike {
    /// Samples per second of the sound produced.
    pub sample_rate: u32,
    /// The frequency of the A above middle C.
    pub tuning_hz: f32,
    /// How far the pitch wavers on long notes, in cents either side.
    pub vibrato_cents: f32,
    /// How many times a second it wavers.
    pub vibrato_hz: f32,
    /// How far below the note a tongued note starts, in cents.
    pub scoop_cents: f32,
    /// How long it takes to slide up to the note, in seconds.
    pub scoop_seconds: f64,
    /// The amount of breath noise mixed into the tone, from 0 to 1.
    pub breath: f32,
    /// The amount of room reverberation, from 0 (none) to about 0.5 (a lot).
    pub reverb: f32,
}

impl SaxLike {
    /// A steady, dry tone with a saxophone's overtones and nothing else.
    pub fn plain(sample_rate: u32) -> SaxLike {
        SaxLike {
            sample_rate,
            tuning_hz: 440.0,
            vibrato_cents: 0.0,
            vibrato_hz: 5.2,
            scoop_cents: 0.0,
            scoop_seconds: 0.06,
            breath: 0.01,
            reverb: 0.0,
        }
    }

    /// Vibrato, scoops, breath noise and some room reverberation together.
    pub fn lifelike(sample_rate: u32) -> SaxLike {
        SaxLike {
            vibrato_cents: 25.0,
            scoop_cents: 80.0,
            scoop_seconds: 0.05,
            breath: 0.04,
            reverb: 0.15,
            ..SaxLike::plain(sample_rate)
        }
    }
}

/// The frequency of a MIDI note number, given the frequency of the A above middle C.
pub fn hz_of_midi(midi: f32, tuning_hz: f32) -> f32 {
    tuning_hz * 2f32.powf((midi - 69.0) / 12.0)
}

/// How far frequency `a` is above frequency `b`, in cents.
pub fn cents_between(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

/// Eight bars of a swung jazz line in E♭ major at 140 beats a minute, in the alto's range.
///
/// It has what a real solo has: swung eighth notes, slurred and tongued notes, the same note
/// tongued several times, long notes (which get vibrato), a triplet, a run of sixteenth notes
/// and rests. 39 notes in about 14 seconds.
pub fn jazz_phrase() -> Vec<SynthNote> {
    const LONG: f64 = 2.0 / 3.0;
    const SHORT: f64 = 1.0 / 3.0;
    let mut line = Line::new(140.0);

    // Fm7
    line.rest(1.0);
    line.slurred(LONG, 72).slurred(SHORT, 68).slurred(LONG, 65);
    line.tongued(SHORT, 68).slurred(LONG, 72).tongued(SHORT, 75);
    // B♭7
    line.slurred(LONG, 74).slurred(SHORT, 72).slurred(LONG, 70);
    line.slurred(SHORT, 68).tongued(1.0, 65).rest(1.0);
    // E♭maj7
    line.tongued(2.0, 67);
    line.tongued(LONG, 70)
        .tongued(SHORT, 70)
        .tongued(LONG, 70)
        .tongued(SHORT, 67);
    // C7
    line.slurred(LONG, 64).slurred(SHORT, 67).slurred(LONG, 70);
    line.slurred(SHORT, 73).tongued(2.0, 72);
    // Fm7
    line.slurred(SHORT, 65)
        .slurred(SHORT, 68)
        .slurred(SHORT, 72);
    line.tongued(1.0, 75)
        .rest(1.0)
        .slurred(LONG, 72)
        .tongued(SHORT, 68);
    // B♭7
    line.slurred(0.25, 58)
        .slurred(0.25, 62)
        .slurred(0.25, 65)
        .slurred(0.25, 68);
    line.slurred(0.25, 72)
        .slurred(0.25, 70)
        .slurred(0.25, 68)
        .slurred(0.25, 65);
    line.tongued(2.0, 62);
    // E♭maj7
    line.tongued(3.0, 63).rest(1.0);
    line.tongued(1.0, 58).tongued(2.0, 51);
    line.notes
}

/// Builds a line of notes from lengths in beats.
struct Line {
    seconds_per_beat: f64,
    at: f64,
    notes: Vec<SynthNote>,
}

impl Line {
    /// How long before the next note a tongued note stops, in seconds.
    const TONGUE_GAP: f64 = 0.035;

    fn new(beats_per_minute: f64) -> Line {
        Line {
            seconds_per_beat: 60.0 / beats_per_minute,
            at: 0.3,
            notes: Vec::new(),
        }
    }

    fn rest(&mut self, beats: f64) -> &mut Line {
        self.at += beats * self.seconds_per_beat;
        self
    }

    /// A note that runs straight into the next one.
    fn slurred(&mut self, beats: f64, midi: u8) -> &mut Line {
        let seconds = beats * self.seconds_per_beat;
        self.notes
            .push(SynthNote::new(self.at, seconds, f32::from(midi)));
        self.at += seconds;
        self
    }

    /// A note that stops just before the next one starts.
    fn tongued(&mut self, beats: f64, midi: u8) -> &mut Line {
        let seconds = beats * self.seconds_per_beat;
        self.notes.push(SynthNote::new(
            self.at,
            seconds - Line::TONGUE_GAP,
            f32::from(midi),
        ));
        self.at += seconds;
        self
    }
}

const MOST_OVERTONES: usize = 30;
const ATTACK_SECONDS: f64 = 0.015;
const RELEASE_SECONDS: f64 = 0.025;

/// Plays `notes` and returns `seconds` of sound. Notes must be in time order.
pub fn render(notes: &[SynthNote], seconds: f64, voice: &SaxLike) -> Vec<f32> {
    let rate = f64::from(voice.sample_rate);
    let mut sound = vec![0.0f32; (seconds * rate) as usize];
    let mut noise = Noise(0x9E37_79B9);

    let mut first = 0;
    while first < notes.len() {
        let mut last = first + 1;
        while last < notes.len() {
            let previous_end = notes[last - 1].start + notes[last - 1].seconds;
            if (notes[last].start - previous_end).abs() >= 0.002 {
                break;
            }
            last += 1;
        }
        render_phrase(&notes[first..last], voice, &mut noise, &mut sound);
        first = last;
    }

    // A quiet room, never perfectly silent.
    for sample in sound.iter_mut() {
        *sample += noise.next() * 0.0002;
    }
    if voice.reverb > 0.0 {
        add_reverb(&mut sound, voice.sample_rate, voice.reverb);
    }
    sound
}

/// Plays one breath: a run of slurred notes with a single start and a single end.
fn render_phrase(notes: &[SynthNote], voice: &SaxLike, noise: &mut Noise, sound: &mut [f32]) {
    let rate = f64::from(voice.sample_rate);
    let (Some(opening), Some(closing)) = (notes.first(), notes.last()) else {
        return;
    };
    let begin = (opening.start * rate).round() as usize;
    let end = (((closing.start + closing.seconds) * rate).round() as usize).min(sound.len());
    if begin >= end {
        return;
    }
    let attack = ATTACK_SECONDS * rate;
    let release = RELEASE_SECONDS * rate;
    let pitch_ease = 1.0 - (-1.0 / (0.004 * rate)).exp();
    let tone_ease = (1.0 - (-1.0 / (0.010 * rate)).exp()) as f32;

    let mut current = 0;
    let mut pitch = f64::from(opening.midi);
    let mut level = opening.level;
    let mut phase = 0.0f64;
    let mut targets = overtones(hz_of_midi(opening.midi, voice.tuning_hz), voice.sample_rate);
    let mut strengths = targets;

    for (index, sample) in sound.iter_mut().enumerate().take(end).skip(begin) {
        let time = index as f64 / rate;
        while current + 1 < notes.len() && time >= notes[current + 1].start {
            current += 1;
            targets = overtones(
                hz_of_midi(notes[current].midi, voice.tuning_hz),
                voice.sample_rate,
            );
        }
        let note = &notes[current];
        let into_note = time - note.start;
        let into_phrase = time - opening.start;

        let mut cents = 0.0f64;
        if voice.scoop_cents > 0.0 && into_phrase < voice.scoop_seconds {
            let remaining = 1.0 - into_phrase / voice.scoop_seconds;
            cents -= f64::from(voice.scoop_cents) * remaining * remaining;
        }
        if voice.vibrato_cents > 0.0 && note.seconds > 0.4 {
            let depth = ((into_note - 0.15) / 0.2).clamp(0.0, 1.0);
            let angle = std::f64::consts::TAU * f64::from(voice.vibrato_hz) * into_note;
            cents += f64::from(voice.vibrato_cents) * depth * angle.sin();
        }

        pitch += (f64::from(note.midi) - pitch) * pitch_ease;
        level += (note.level - level) * tone_ease;
        let hz = f64::from(voice.tuning_hz) * 2f64.powf((pitch + cents / 100.0 - 69.0) / 12.0);
        phase = (phase + std::f64::consts::TAU * hz / rate) % std::f64::consts::TAU;

        // Each overtone from the two before it: sin((n+1)x) = 2 cos(x) sin(nx) - sin((n-1)x).
        let twice_cosine = 2.0 * phase.cos() as f32;
        let mut before = 0.0f32;
        let mut here = phase.sin() as f32;
        let mut tone = 0.0f32;
        for (strength, target) in strengths.iter_mut().zip(&targets) {
            *strength += (target - *strength) * tone_ease;
            tone += *strength * here;
            let after = twice_cosine * here - before;
            before = here;
            here = after;
        }

        let fade_in = ((index - begin) as f64 / attack).min(1.0);
        let fade_out = ((end - index) as f64 / release).min(1.0);
        let envelope = (0.5 - 0.5 * (std::f64::consts::PI * fade_in.min(fade_out)).cos()) as f32;
        *sample += level * envelope * (tone + voice.breath * noise.next());
    }
}

/// The strength of each overtone of a note, starting with the fundamental, adding up to 1.
///
/// The shape gives a broad peak around 900 Hz, so low notes have overtones stronger than their
/// fundamental, as a saxophone does.
fn overtones(hz: f32, sample_rate: u32) -> [f32; MOST_OVERTONES] {
    let mut strengths = [0.0f32; MOST_OVERTONES];
    let limit = 0.45 * sample_rate as f32;
    for (index, strength) in strengths.iter_mut().enumerate() {
        let number = (index + 1) as f32;
        let frequency = number * hz;
        if frequency >= limit {
            break;
        }
        let peak = 1.0 + 1.5 * (-((frequency - 900.0) / 450.0).powi(2)).exp();
        let roll_off = 1.0 + (frequency / 2200.0).powi(2);
        *strength = peak / roll_off / number.powf(0.35);
    }
    let total: f32 = strengths.iter().sum();
    if total > 0.0 {
        for strength in strengths.iter_mut() {
            *strength /= total;
        }
    }
    strengths
}

/// Adds simple room reverberation: four echoes that feed back into themselves.
fn add_reverb(sound: &mut [f32], sample_rate: u32, amount: f32) {
    let dry = sound.to_vec();
    for delay_seconds in [0.0297f32, 0.0371, 0.0411, 0.0437] {
        let delay = ((delay_seconds * sample_rate as f32) as usize).max(1);
        let mut line = vec![0.0f32; delay];
        let mut at = 0;
        for (sample, input) in sound.iter_mut().zip(&dry) {
            let echo = line[at];
            line[at] = input + echo * 0.8;
            at = (at + 1) % delay;
            *sample += amount * 0.25 * echo;
        }
    }
}

/// Repeatable white noise between -1 and 1.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// How a detection compares with the notes that were played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comparison {
    /// Played notes that were found at the right pitch and time.
    pub right: usize,
    /// Played notes that were not found.
    pub missed: usize,
    /// Detected notes that match nothing that was played.
    pub extra: usize,
}

/// Compares detected notes with played ones. A note is right if its pitch matches and it
/// starts within `tolerance` seconds of the played note.
pub fn compare(played: &[SynthNote], detected: &[DetectedNote], tolerance: f64) -> Comparison {
    let mut used = vec![false; detected.len()];
    let mut right = 0;
    for note in played {
        let wanted = note.midi.round() as i32;
        let found = detected.iter().enumerate().position(|(index, candidate)| {
            !used[index]
                && i32::from(candidate.pitch.midi()) == wanted
                && (candidate.start - note.start).abs() <= tolerance
        });
        if let Some(index) = found {
            used[index] = true;
            right += 1;
        }
    }
    Comparison {
        right,
        missed: played.len() - right,
        extra: detected.len() - right,
    }
}

/// Saves sound as a 16-bit, one-channel WAV file.
pub fn write_wav(path: &Path, sound: &[f32], sample_rate: u32) -> std::io::Result<()> {
    let data_bytes = (sound.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + sound.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // plain samples
    bytes.extend_from_slice(&1u16.to_le_bytes()); // one channel
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in sound {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    std::fs::File::create(path)?.write_all(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_notes_have_overtones_stronger_than_the_fundamental() {
        let strengths = overtones(hz_of_midi(49.0, 440.0), 44_100);
        let strongest = strengths.iter().copied().fold(0.0, f32::max);
        assert!(strongest > strengths[0]);
        assert!((strengths.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn sound_stays_within_range_and_is_repeatable() {
        let notes = [
            SynthNote::new(0.05, 0.3, 60.0),
            SynthNote::new(0.35, 0.3, 72.0),
        ];
        let first = render(&notes, 0.8, &SaxLike::lifelike(44_100));
        let second = render(&notes, 0.8, &SaxLike::lifelike(44_100));
        assert_eq!(first, second);
        assert_eq!(first.len(), 35_280);
        assert!(first.iter().all(|sample| sample.abs() < 1.0));
        assert!(first.iter().any(|sample| sample.abs() > 0.05));
    }

    #[test]
    fn the_jazz_phrase_is_in_order_and_in_range() {
        let phrase = jazz_phrase();
        assert_eq!(phrase.len(), 39);
        for pair in phrase.windows(2) {
            assert!(pair[0].start + pair[0].seconds <= pair[1].start + 1e-9);
        }
        // The alto sounds from D♭3 (49) to about A♭5 (80).
        assert!(phrase.iter().all(|note| (49.0..=80.0).contains(&note.midi)));
    }

    #[test]
    fn notes_are_tuned_from_a() {
        assert!((hz_of_midi(69.0, 440.0) - 440.0).abs() < 1e-3);
        assert!((hz_of_midi(57.0, 442.0) - 221.0).abs() < 1e-3);
        assert!((cents_between(880.0, 440.0) - 1200.0).abs() < 1e-3);
    }
}
