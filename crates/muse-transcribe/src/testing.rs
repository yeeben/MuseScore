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

/// A note as it should be written, for checking the rhythm that is worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrittenNote {
    /// Where it starts, in twelfths of a beat from the start of bar 1.
    pub tick: u32,
    /// How long it is written, in twelfths of a beat: 12 is a quarter note, 6 an eighth.
    pub ticks: u32,
    /// Its pitch as a MIDI number.
    pub midi: u8,
}

/// A phrase with both its sound and the way it should be written down.
#[derive(Debug, Clone, PartialEq)]
pub struct Phrase {
    /// The notes as played, with their real times.
    pub notes: Vec<SynthNote>,
    /// The same notes as written. Bars have four beats.
    pub written: Vec<WrittenNote>,
    /// The tempo it is played at.
    pub beats_per_minute: f64,
    /// When the first beat of bar 1 falls, in seconds.
    pub first_beat: f64,
}

/// Eight bars of a swung jazz line in E♭ major at 140 beats a minute, in the alto's range.
///
/// It has what a real solo has: swung eighth notes, slurred and tongued notes, the same note
/// tongued several times, long notes (which get vibrato), a triplet, a run of sixteenth notes
/// and rests. 39 notes in about 14 seconds.
pub fn jazz_phrase() -> Vec<SynthNote> {
    jazz_phrase_at(140.0, 2.0 / 3.0).notes
}

/// The jazz phrase at any tempo and any amount of swing.
///
/// `offbeat` is where the second eighth note of each beat falls: 0.5 is straight, 2/3 is a full
/// triplet swing.
pub fn jazz_phrase_at(beats_per_minute: f64, offbeat: f64) -> Phrase {
    use Length::{Beats, Long, Short, Sixteenth, Triplet};
    let mut line = Line::new(beats_per_minute, offbeat);

    // Fm7
    line.rest(1);
    line.slurred(Long, 72).slurred(Short, 68).slurred(Long, 65);
    line.tongued(Short, 68).slurred(Long, 72).tongued(Short, 75);
    // B♭7
    line.slurred(Long, 74).slurred(Short, 72).slurred(Long, 70);
    line.slurred(Short, 68).tongued(Beats(1), 65).rest(1);
    // E♭maj7
    line.tongued(Beats(2), 67);
    line.tongued(Long, 70).tongued(Short, 70);
    line.tongued(Long, 70).tongued(Short, 67);
    // C7
    line.slurred(Long, 64).slurred(Short, 67).slurred(Long, 70);
    line.slurred(Short, 73).tongued(Beats(2), 72);
    // Fm7
    line.slurred(Triplet, 65)
        .slurred(Triplet, 68)
        .slurred(Triplet, 72);
    line.tongued(Beats(1), 75).rest(1);
    line.slurred(Long, 72).tongued(Short, 68);
    // B♭7
    for midi in [58, 62, 65, 68, 72, 70, 68, 65] {
        line.slurred(Sixteenth, midi);
    }
    line.tongued(Beats(2), 62);
    // E♭maj7
    line.tongued(Beats(3), 63).rest(1);
    line.tongued(Beats(1), 58).tongued(Beats(2), 51);
    line.finish()
}

/// Sixteen bars of a plainer tune: quarter, half and straight eighth notes with a few rests,
/// the kind of melody a ballad or a study has. 4 beats to the bar.
pub fn plain_tune_at(beats_per_minute: f64) -> Phrase {
    use Length::{Beats, Long, Short};
    let mut line = Line::new(beats_per_minute, 0.5);
    let scale = [63u8, 65, 67, 68, 70, 72, 74, 75];
    for bar in 0..16usize {
        let note = |step: usize| scale[(bar * 3 + step) % scale.len()];
        match bar % 4 {
            0 => {
                line.tongued(Beats(1), note(0)).tongued(Beats(1), note(1));
                line.slurred(Long, note(2)).tongued(Short, note(3));
                line.tongued(Beats(1), note(4));
            }
            1 => {
                line.tongued(Beats(2), note(0));
                line.slurred(Long, note(1)).slurred(Short, note(2));
                line.slurred(Long, note(3)).tongued(Short, note(4));
            }
            2 => {
                line.tongued(Beats(1), note(0));
                line.slurred(Long, note(1)).tongued(Short, note(2));
                line.tongued(Beats(2), note(3));
            }
            _ => {
                line.tongued(Beats(3), note(0)).rest(1);
            }
        }
    }
    line.finish()
}

/// Eight bars of a syncopated line: most of its long notes start on the second eighth note of
/// a beat and are held over the next beat or the bar line, as jazz phrases are. This is the
/// hard case for finding the beat, since the longest notes are the ones off it.
pub fn syncopated_phrase_at(beats_per_minute: f64, offbeat: f64) -> Phrase {
    use Length::{Beats, FromOffbeat, Long, Short, ToOffbeat, Triplet};
    let mut line = Line::new(beats_per_minute, offbeat);
    // Bar 1, ending with a note pushed ahead of bar 2.
    line.rest(1);
    line.slurred(Long, 70).tongued(Short, 72);
    line.tongued(ToOffbeat(1), 75).tongued(FromOffbeat(1), 74);
    // Bar 2, from beat 2.
    line.slurred(Long, 72).slurred(Short, 70);
    line.slurred(Long, 67).tongued(FromOffbeat(1), 70);
    // Bar 3.
    line.tongued(Beats(1), 68)
        .slurred(Long, 67)
        .tongued(Short, 65);
    line.tongued(ToOffbeat(1), 63).tongued(Short, 65);
    // Bar 4.
    line.slurred(Long, 67).tongued(FromOffbeat(1), 70);
    line.tongued(Beats(1), 67).rest(1);
    // Bar 5, running into bar 6.
    line.rest(1);
    line.slurred(Long, 62)
        .slurred(Short, 65)
        .slurred(Long, 68)
        .slurred(Short, 72);
    line.slurred(Long, 74).tongued(FromOffbeat(1), 75);
    // Bar 6, from beat 2, running into bar 7.
    line.slurred(Triplet, 74)
        .slurred(Triplet, 72)
        .slurred(Triplet, 70);
    line.slurred(Long, 68).slurred(Short, 67);
    line.slurred(Long, 65).tongued(FromOffbeat(2), 63);
    // Bar 7, from beat 3, running into bar 8.
    line.slurred(Long, 65).tongued(Short, 67);
    line.slurred(Long, 70).tongued(FromOffbeat(1), 67);
    // Bar 8, from beat 2.
    line.tongued(Beats(2), 63);
    line.finish()
}

/// Sixteen bars of a waltz: three beats to the bar, straight eighth notes.
pub fn waltz_at(beats_per_minute: f64) -> Phrase {
    use Length::{Beats, Long, Short};
    let mut line = Line::new(beats_per_minute, 0.5);
    let scale = [63u8, 65, 67, 68, 70, 72, 74, 75];
    for bar in 0..16usize {
        let note = |step: usize| scale[(bar * 2 + step) % scale.len()];
        match bar % 4 {
            0 => {
                line.tongued(Beats(2), note(0)).tongued(Beats(1), note(1));
            }
            1 => {
                line.tongued(Beats(1), note(2));
                line.slurred(Long, note(3)).tongued(Short, note(2));
                line.tongued(Beats(1), note(1));
            }
            2 => {
                line.tongued(Beats(2), note(0));
                line.slurred(Long, note(1)).tongued(Short, note(2));
            }
            _ => {
                line.tongued(Beats(3), note(1));
            }
        }
    }
    line.finish()
}

/// How long a note in a [`Line`] is.
#[derive(Debug, Clone, Copy)]
enum Length {
    /// The first eighth note of a beat: long when swung.
    Long,
    /// The second eighth note of a beat: short when swung.
    Short,
    /// One of three equal notes in a beat.
    Triplet,
    /// One of four equal notes in a beat.
    Sixteenth,
    /// A whole number of beats.
    Beats(u32),
    /// From a beat to the second eighth note of a later beat: `ToOffbeat(1)` is a dotted
    /// quarter note.
    ToOffbeat(u32),
    /// From the second eighth note of a beat, through the given number of whole beats.
    FromOffbeat(u32),
}

/// Builds a phrase from note lengths, keeping track of both the real time and the written one.
struct Line {
    seconds_per_beat: f64,
    offbeat: f64,
    /// The real time, in beats from the start of bar 1.
    beat: f64,
    /// The written time, in twelfths of a beat from the start of bar 1.
    tick: u32,
    notes: Vec<SynthNote>,
    written: Vec<WrittenNote>,
}

impl Line {
    /// How long before the next note a tongued note stops, in seconds.
    const TONGUE_GAP: f64 = 0.035;
    /// When bar 1 starts, in seconds.
    const LEAD_IN: f64 = 0.3;

    fn new(beats_per_minute: f64, offbeat: f64) -> Line {
        Line {
            seconds_per_beat: 60.0 / beats_per_minute,
            offbeat,
            beat: 0.0,
            tick: 0,
            notes: Vec::new(),
            written: Vec::new(),
        }
    }

    fn rest(&mut self, beats: u32) -> &mut Line {
        self.beat += f64::from(beats);
        self.tick += 12 * beats;
        self
    }

    /// A note that runs straight into the next one.
    fn slurred(&mut self, length: Length, midi: u8) -> &mut Line {
        self.add(length, midi, 0.0)
    }

    /// A note that stops just before the next one starts.
    fn tongued(&mut self, length: Length, midi: u8) -> &mut Line {
        self.add(length, midi, Line::TONGUE_GAP)
    }

    fn add(&mut self, length: Length, midi: u8, gap: f64) -> &mut Line {
        let (played, ticks) = match length {
            Length::Long => (self.offbeat, 6),
            Length::Short => (1.0 - self.offbeat, 6),
            Length::Triplet => (1.0 / 3.0, 4),
            Length::Sixteenth => (0.25, 3),
            Length::Beats(beats) => (f64::from(beats), 12 * beats),
            Length::ToOffbeat(beats) => (f64::from(beats) + self.offbeat, 12 * beats + 6),
            Length::FromOffbeat(beats) => (f64::from(beats) + 1.0 - self.offbeat, 12 * beats + 6),
        };
        self.notes.push(SynthNote::new(
            Line::LEAD_IN + self.beat * self.seconds_per_beat,
            played * self.seconds_per_beat - gap,
            f32::from(midi),
        ));
        self.written.push(WrittenNote {
            tick: self.tick,
            ticks,
            midi,
        });
        self.beat += played;
        self.tick += ticks;
        self
    }

    fn finish(self) -> Phrase {
        Phrase {
            notes: self.notes,
            written: self.written,
            beats_per_minute: 60.0 / self.seconds_per_beat,
            first_beat: Line::LEAD_IN,
        }
    }
}

/// How a chord progression is played for [`chord_recording`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playing {
    /// A walking bass, a note to a beat from the root, and each chord struck twice a bar in
    /// block position.
    Band,
    /// One instrument alone, running up and down each chord in eighth notes.
    Line,
}

/// A recording of a chord progression whose chords are known.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordRecording {
    /// The sound.
    pub sound: Vec<f32>,
    /// Samples a second.
    pub sample_rate: u32,
    /// When the first beat of the first bar falls, in seconds.
    pub first_beat: f64,
}

/// Plays one chord to each bar of four beats, at a steady tempo, on the synthetic
/// instrument. The chords are symbols such as `Dm7` and must be ones `muse-theory` reads.
///
/// # Panics
///
/// Panics if a symbol cannot be read.
pub fn chord_recording(chords: &[&str], beats_per_minute: f64, playing: Playing) -> ChordRecording {
    use muse_theory::{voice, Chord, VoicingKind};

    let sample_rate = 22_050;
    let first_beat = 0.3;
    let beat = 60.0 / beats_per_minute;
    let voice_of = SaxLike::plain(sample_rate);
    // Each line is one voice: notes in time order that never overlap.
    let mut lines: Vec<Vec<SynthNote>> = Vec::new();
    let mut add = |line: usize, start: f64, beats: f64, midi: i32, level: f32| {
        if lines.len() <= line {
            lines.resize(line + 1, Vec::new());
        }
        lines[line].push(SynthNote {
            start,
            seconds: beats * beat,
            midi: midi as f32,
            level,
        });
    };

    for (bar, symbol) in chords.iter().enumerate() {
        let chord: Chord = symbol
            .parse()
            .unwrap_or_else(|_| panic!("'{symbol}' is not a chord"));
        let start = first_beat + bar as f64 * 4.0 * beat;
        let tones: Vec<i32> = voice(&chord, VoicingKind::Block)
            .expect("every chord has a block voicing")
            .notes()
            .iter()
            .map(|note| i32::from(note.pitch.midi()))
            .collect();
        let root = i32::from(chord.root().pitch_class().value());
        match playing {
            Playing::Band => {
                // A walking bass, a note to a beat: root, third, fifth, third.
                let third = tones.get(1).map_or(root + 4, |tone| tone.rem_euclid(12));
                let fifth = tones.get(2).map_or(root + 7, |tone| tone.rem_euclid(12));
                for (step, name) in [root, third, fifth, third].into_iter().enumerate() {
                    let level = if step == 0 { 0.5 } else { 0.4 };
                    add(0, start + step as f64 * beat, 0.9, 36 + name % 12, level);
                }
                for (index, &tone) in tones.iter().enumerate() {
                    add(1 + index, start, 1.4, tone, 0.3);
                    add(1 + index, start + 1.5 * beat, 2.3, tone, 0.3);
                }
            }
            Playing::Line => {
                // Up the chord and back down, starting near middle C.
                let mut up: Vec<i32> = tones
                    .iter()
                    .map(|tone| 60 + (tone - 60).rem_euclid(12))
                    .collect();
                up.sort_unstable();
                let lowest = up.iter().position(|tone| tone % 12 == root).unwrap_or(0);
                let mut climb: Vec<i32> = (0..up.len())
                    .map(|step| {
                        let index = lowest + step;
                        up[index % up.len()] + 12 * (index / up.len()) as i32
                    })
                    .collect();
                if climb.len() == 3 {
                    climb.push(climb[0] + 12);
                }
                let order = [0, 1, 2, 3, 2, 1, 0, 1];
                for (eighth, &step) in order.iter().enumerate() {
                    add(0, start + eighth as f64 * 0.5 * beat, 0.5, climb[step], 0.5);
                }
            }
        }
    }

    let seconds = first_beat + chords.len() as f64 * 4.0 * beat + 0.7;
    let mut sound = vec![0.0f32; (seconds * f64::from(sample_rate)) as usize];
    for line in &lines {
        for (sample, voice) in sound.iter_mut().zip(render(line, seconds, &voice_of)) {
            *sample += voice;
        }
    }
    // Leave headroom: several voices sound at once.
    let loudest = sound
        .iter()
        .fold(0.0f32, |most, sample| most.max(sample.abs()));
    if loudest > 0.9 {
        sound.iter_mut().for_each(|sample| *sample *= 0.9 / loudest);
    }
    ChordRecording {
        sound,
        sample_rate,
        first_beat,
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
    fn a_phrase_keeps_its_written_rhythm_at_any_tempo_and_swing() {
        let swung = jazz_phrase_at(140.0, 2.0 / 3.0);
        let straight = jazz_phrase_at(96.0, 0.5);
        assert_eq!(swung.notes, jazz_phrase());
        assert_eq!(swung.written, straight.written);
        assert_eq!(swung.written.len(), swung.notes.len());
        // The first note is on beat 2 of bar 1 and the last ends a beat before bar 8 does.
        assert_eq!(swung.written[0].tick, 12);
        let last = swung.written[swung.written.len() - 1];
        assert_eq!(last.tick + last.ticks, 8 * 48 - 12);
        // Swung, the second note comes two thirds of a beat after the first; straight, half.
        let gap = |phrase: &Phrase| phrase.notes[1].start - phrase.notes[0].start;
        assert!((gap(&swung) - 2.0 / 3.0 * 60.0 / 140.0).abs() < 1e-9);
        assert!((gap(&straight) - 0.5 * 60.0 / 96.0).abs() < 1e-9);

        let tune = plain_tune_at(100.0);
        let last = tune.written[tune.written.len() - 1];
        assert_eq!(last.tick + last.ticks, 16 * 48 - 12);

        // The syncopated phrase ends a beat before bar 8 does, and the waltz fills 16 bars of
        // three. Both stay in time however the eighth notes are swung.
        for offbeat in [0.5, 0.64] {
            let phrase = syncopated_phrase_at(120.0, offbeat);
            let last = phrase.written[phrase.written.len() - 1];
            assert_eq!(last.tick + last.ticks, 8 * 48 - 12);
            let ends = phrase.notes[phrase.notes.len() - 1].start - phrase.first_beat;
            assert!((ends - 29.0 * 0.5).abs() < 1e-9, "{ends}");
        }
        let waltz = waltz_at(120.0);
        let last = waltz.written[waltz.written.len() - 1];
        assert_eq!(last.tick + last.ticks, 16 * 36);
    }

    #[test]
    fn notes_are_tuned_from_a() {
        assert!((hz_of_midi(69.0, 440.0) - 440.0).abs() < 1e-3);
        assert!((hz_of_midi(57.0, 442.0) - 221.0).abs() < 1e-3);
        assert!((cents_between(880.0, 440.0) - 1200.0).abs() < 1e-3);
    }
}
