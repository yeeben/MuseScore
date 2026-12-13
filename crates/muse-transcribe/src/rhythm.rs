//! Working out the rhythm: which bar and beat each note falls on and how long it is written.
//!
//! Notes arrive with times in seconds. To write them down they need a beat:
//!
//! 1. Try each likely beat length from [`crate::beat`], and for each lay the beats through the
//!    piece.
//! 2. Snap the notes of every beat to the simplest pattern that fits them: one note on the
//!    beat, two eighth notes, a triplet, or four sixteenth notes.
//! 3. Keep the beat length whose patterns are simplest overall, with few beats that no note
//!    starts in, leaning towards a moderate tempo. A line of eighth notes fits just as well as
//!    quarter notes at twice the tempo, so the choice between a tempo and its double is a
//!    judgement, and the runner-up is reported.
//! 4. Decide whether the eighth notes are swung, from where the second of each pair falls.
//! 5. Guess which beat starts the bar, and give each note a length: up to the next note, or
//!    up to a rest if the silence after it lasts a beat or more.
//!
//! Positions and lengths are counted in *ticks* of a twelfth of a beat, which holds halves,
//! thirds and quarters of a beat exactly.

use crate::beat::{likely_beat_lengths, starts, track, Beats, FASTEST_BPM, SLOWEST_BPM};
use crate::notes::DetectedNote;

/// Ticks in a beat. Twelve divides by two, three and four.
pub const TICKS_PER_BEAT: u32 = 12;

/// Whether eighth notes are played evenly or long–short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feel {
    /// Even eighth notes.
    Straight,
    /// The first eighth note of each beat is longer than the second.
    Swing,
}

/// What is already known about the rhythm. Anything left as `None` is worked out.
#[derive(Debug, Clone, PartialEq)]
pub struct RhythmSettings {
    /// The tempo in beats a minute, if known. The beat is still fitted to the playing.
    pub tempo_bpm: Option<f64>,
    /// Beats in a bar. The time signature is not guessed.
    pub beats_per_bar: u32,
    /// The time, in seconds, of any first beat of a bar, if known.
    pub downbeat: Option<f64>,
    /// Whether the eighth notes are swung, if known.
    pub feel: Option<Feel>,
}

impl Default for RhythmSettings {
    fn default() -> RhythmSettings {
        RhythmSettings {
            tempo_bpm: None,
            beats_per_bar: 4,
            downbeat: None,
            feel: None,
        }
    }
}

/// Where a note is written and for how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    /// Where the note starts, in ticks from the start of bar 1.
    pub tick: u32,
    /// How long it is written, in ticks.
    pub ticks: u32,
}

/// The rhythm of a set of notes.
#[derive(Debug, Clone, PartialEq)]
pub struct Rhythm {
    /// The time of every beat, starting with the first beat of bar 1.
    pub beats: Vec<f64>,
    /// The typical tempo, in beats a minute.
    pub tempo_bpm: f64,
    /// Another tempo that fits the notes nearly as well, usually half or double.
    pub other_tempo_bpm: Option<f64>,
    /// Whether the eighth notes are swung.
    pub feel: Feel,
    /// Where the second eighth note of a beat falls, from 0.5 (even) to about 0.7.
    pub offbeat: f64,
    /// Beats in a bar.
    pub beats_per_bar: u32,
    /// One entry for each note, in the same order.
    pub placed: Vec<Placed>,
}

impl Rhythm {
    /// Ticks in a bar.
    pub fn bar_ticks(&self) -> u32 {
        self.beats_per_bar * TICKS_PER_BEAT
    }

    /// The bar a tick is in, counting from 1, and how far into the bar it is, in ticks.
    pub fn bar_and_offset(&self, tick: u32) -> (u32, u32) {
        (tick / self.bar_ticks() + 1, tick % self.bar_ticks())
    }

    /// The time in seconds of a tick, following the beats as they were played.
    pub fn time_of(&self, tick: u32) -> f64 {
        Beats {
            times: self.beats.clone(),
        }
        .time_at(f64::from(tick) / f64::from(TICKS_PER_BEAT))
    }

    /// How much longer the first eighth note of a beat is than the second: 1 when even, 2 for
    /// a full triplet swing.
    pub fn swing_ratio(&self) -> f64 {
        self.offbeat / (1.0 - self.offbeat)
    }
}

/// Fewer notes than this say too little about the beat.
const FEWEST_NOTES: usize = 8;
/// A note this far from its place, in seconds, fits as badly as a pattern one step more
/// complex. It is a time and not a part of a beat because a player's looseness is: measured
/// in beats, the same playing would look worse the faster the tempo it was read at.
const LOOSE: f64 = 0.025;
/// The most one badly placed note can cost.
const WORST_FIT: f64 = 4.0;
/// Cost of two notes landing on the same place in a pattern.
const CLASH: f64 = 3.0;
/// Cost of each beat with no note starting in it, shared out over the notes. A tempo read at
/// double speed leaves every other beat empty.
const EMPTY_BEAT: f64 = 0.4;
/// Tempos within [`COMFORTABLE_WITHIN`] octaves of this one are all equally welcome.
const COMFORTABLE_BPM: f64 = 110.0;
const COMFORTABLE_WITHIN: f64 = 0.5;
/// How much a tempo outside that range costs, for each octave beyond it, squared.
const TEMPO_LEANING: f64 = 0.3;
/// A second eighth note at or beyond this point in the beat means the eighths are swung.
const SWUNG_FROM: f64 = 0.55;
/// The offbeat assumed when swing is asked for but cannot be measured.
const USUAL_SWING: f64 = 0.64;
/// Notes starting this far before a beat (in beats) still belong to it.
const EARLY: f64 = 0.125;

/// One way of dividing a beat: where notes may fall, and what using it costs.
struct Pattern {
    /// Places in the beat, as fractions of the beat and as ticks.
    places: Vec<(f64, u32)>,
    cost: f64,
}

/// The patterns a beat may be read as, simplest first. `offbeat` is where the second eighth
/// note falls.
fn patterns(offbeat: f64) -> [Pattern; 5] {
    let evenly = |parts: u32| -> Vec<(f64, u32)> {
        (0..parts)
            .map(|part| {
                (
                    f64::from(part) / f64::from(parts),
                    part * TICKS_PER_BEAT / parts,
                )
            })
            .collect()
    };
    [
        Pattern {
            places: evenly(1),
            cost: 0.0,
        },
        Pattern {
            places: vec![(0.0, 0), (offbeat, 6)],
            cost: 0.3,
        },
        Pattern {
            places: evenly(3),
            cost: 1.0,
        },
        Pattern {
            places: evenly(4),
            cost: 1.3,
        },
        // A last resort for beats that fit nothing else.
        Pattern {
            places: evenly(12),
            cost: 6.0,
        },
    ]
}

/// One reading of the notes against one set of beats.
struct Reading {
    beats: Beats,
    /// For each note, the beat it belongs to (counted from the first beat) and its tick in it.
    places: Vec<(i64, u32)>,
    /// The average cost of a note: lower is a simpler, better-fitting rhythm.
    cost: f64,
    offbeat: f64,
}

impl Reading {
    /// The beats from the first note to the last that no note starts in, for each note.
    fn empty_beats(&self) -> f64 {
        let (Some(first), Some(last)) = (self.places.first(), self.places.last()) else {
            return 0.0;
        };
        let mut used: Vec<i64> = self.places.iter().map(|place| place.0).collect();
        used.dedup();
        ((last.0 - first.0 + 1) as f64 - used.len() as f64) / self.places.len() as f64
    }
}

impl Reading {
    fn tick_of(&self, index: usize) -> i64 {
        let (beat, tick) = self.places[index];
        beat * i64::from(TICKS_PER_BEAT) + i64::from(tick)
    }
}

/// Works out the rhythm of some notes. Returns `None` if there are too few to find a beat.
pub fn find_rhythm(notes: &[DetectedNote], settings: &RhythmSettings) -> Option<Rhythm> {
    if notes.len() < FEWEST_NOTES {
        return None;
    }
    let beats_per_bar = settings.beats_per_bar.clamp(1, 12);
    let note_starts = starts(notes);
    let first = notes.first()?.start;
    let last = notes.iter().map(|note| note.end).fold(first, f64::max);

    let known_tempo = settings
        .tempo_bpm
        .filter(|bpm| (SLOWEST_BPM..=FASTEST_BPM).contains(bpm));
    let lengths = match known_tempo {
        Some(bpm) => vec![60.0 / bpm],
        None => likely_beat_lengths(&note_starts),
    };

    let mut readings: Vec<(f64, Reading)> = lengths
        .iter()
        .map(|&length| {
            // Leave room for a whole bar before the first note and after the last.
            let margin = f64::from(beats_per_bar + 1) * length;
            let beats = track(&note_starts, length, first - margin, last + margin);
            let reading = read(notes, beats, settings.feel);
            let octaves = (reading.beats.tempo_bpm() / COMFORTABLE_BPM).log2().abs();
            let beyond = (octaves - COMFORTABLE_WITHIN).max(0.0);
            let leaning = TEMPO_LEANING * beyond * beyond;
            let cost = reading.cost + EMPTY_BEAT * reading.empty_beats() + leaning;
            (cost, reading)
        })
        .collect();
    readings.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut readings = readings.into_iter();
    let (_, best) = readings.next()?;
    let tempo_bpm = best.beats.tempo_bpm();
    // The best of the rest that is about half or double the chosen tempo.
    let other_tempo_bpm = readings
        .map(|(_, reading)| reading.beats.tempo_bpm())
        .find(|other| {
            let octaves = (other / tempo_bpm).log2().abs();
            (octaves - 1.0).abs() < 0.08
        });

    // Bar 1 starts on the last first-beat at or before the first note.
    let first_beat = best.places[0].0;
    let into_bar = match settings.downbeat {
        Some(time) => {
            let downbeat = best.beats.position(time).round() as i64;
            (first_beat - downbeat).rem_euclid(i64::from(beats_per_bar))
        }
        None => likely_place_in_bar(&best, notes, beats_per_bar),
    };
    let origin_beat = first_beat - into_bar;
    let origin_tick = origin_beat * i64::from(TICKS_PER_BEAT);

    let mut ticks: Vec<u32> = (0..notes.len())
        .map(|index| (best.tick_of(index) - origin_tick).max(0) as u32)
        .collect();
    // Two notes can never share a place: nudge any that do.
    for index in 1..ticks.len() {
        if ticks[index] <= ticks[index - 1] {
            ticks[index] = ticks[index - 1] + 1;
        }
    }

    let origin_position = origin_beat as f64;
    let placed = (0..notes.len())
        .map(|index| {
            let tick = ticks[index];
            // Where the sound stopped, to the nearest half beat.
            let end_position = best.beats.position(notes[index].end) - origin_position;
            let sounded_until = ((end_position * 2.0).round().max(0.0) as u32 * 6).max(tick + 3);
            let length = match ticks.get(index + 1) {
                // A silence of a beat or more is a rest; anything less belongs to the note.
                Some(&next) if next >= sounded_until + TICKS_PER_BEAT => sounded_until - tick,
                Some(&next) => next - tick,
                None => sounded_until - tick,
            };
            Placed {
                tick,
                ticks: length,
            }
        })
        .collect();

    let beats = (origin_beat.max(0) as usize..best.beats.times.len())
        .map(|index| best.beats.times[index])
        .collect();
    Some(Rhythm {
        beats,
        tempo_bpm,
        other_tempo_bpm,
        feel: if best.offbeat >= SWUNG_FROM {
            Feel::Swing
        } else {
            Feel::Straight
        },
        offbeat: best.offbeat,
        beats_per_bar,
        placed,
    })
}

/// Snaps every note to a place in its beat, choosing the simplest pattern for each beat.
fn read(notes: &[DetectedNote], beats: Beats, feel: Option<Feel>) -> Reading {
    let positions: Vec<f64> = notes
        .iter()
        .map(|note| beats.position(note.start))
        .collect();
    let offbeat = offbeat_of(&positions, feel);
    let patterns = patterns(offbeat);
    let beat_seconds = 60.0 / beats.tempo_bpm();

    let beat_of = |position: f64| (position + EARLY).floor() as i64;
    let mut places = vec![(0i64, 0u32); notes.len()];
    let mut total = 0.0;
    let mut index = 0;
    while index < notes.len() {
        let beat = beat_of(positions[index]);
        let mut end = index + 1;
        while end < notes.len() && beat_of(positions[end]) == beat {
            end += 1;
        }
        let within: Vec<f64> = positions[index..end]
            .iter()
            .map(|position| position - beat as f64)
            .collect();

        let (cost, ticks) = patterns
            .iter()
            .map(|pattern| fit(&within, pattern, beat_seconds))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, vec![0; within.len()]));
        total += cost;
        for (offset, tick) in ticks.into_iter().enumerate() {
            places[index + offset] = (beat, tick);
        }
        index = end;
    }

    Reading {
        beats,
        places,
        cost: total / notes.len().max(1) as f64,
        offbeat,
    }
}

/// How well the notes of one beat fit a pattern, and the tick each one lands on.
fn fit(within: &[f64], pattern: &Pattern, beat_seconds: f64) -> (f64, Vec<u32>) {
    let mut cost = pattern.cost;
    let mut ticks: Vec<u32> = Vec::with_capacity(within.len());
    for &position in within {
        let (place, tick) = pattern
            .places
            .iter()
            .copied()
            .min_by(|a, b| (a.0 - position).abs().total_cmp(&(b.0 - position).abs()))
            .unwrap_or((0.0, 0));
        let off = (position - place) * beat_seconds / LOOSE;
        cost += (off * off).min(WORST_FIT);
        if ticks.contains(&tick) {
            cost += CLASH;
        }
        ticks.push(tick);
    }
    (cost, ticks)
}

/// Where the second eighth note of a beat falls: 0.5 for even eighths, more when swung.
///
/// Measured as the middle value of the notes that start between 0.42 and 0.72 of the way
/// through a beat.
fn offbeat_of(positions: &[f64], feel: Option<Feel>) -> f64 {
    if feel == Some(Feel::Straight) {
        return 0.5;
    }
    let mut offbeats: Vec<f64> = positions
        .iter()
        .map(|position| position - position.floor())
        .filter(|fraction| (0.42..=0.72).contains(fraction))
        .collect();
    offbeats.sort_by(f64::total_cmp);
    let measured = (offbeats.len() >= 4).then(|| offbeats[offbeats.len() / 2]);
    match (feel, measured) {
        (Some(Feel::Swing), Some(middle)) if middle >= SWUNG_FROM => middle.min(0.70),
        (Some(Feel::Swing), _) => USUAL_SWING,
        (_, Some(middle)) if middle >= SWUNG_FROM => middle.min(0.70),
        _ => 0.5,
    }
}

/// Guesses which beat of the bar the first note's beat is, counting from 0.
///
/// Longer notes more often start on the first beat of a bar, and next most often on the middle
/// one. Each possible answer is scored by how much note length it puts on those beats. This is
/// a weak clue, and the answer is often out by half a bar.
fn likely_place_in_bar(reading: &Reading, notes: &[DetectedNote], beats_per_bar: u32) -> i64 {
    let bar = i64::from(beats_per_bar);
    let first_beat = reading.places[0].0;
    let strength = |place: i64| -> f64 {
        if place == 0 {
            1.0
        } else if beats_per_bar % 2 == 0 && place == bar / 2 {
            0.6
        } else {
            0.25
        }
    };
    let beat_length = 60.0 / reading.beats.tempo_bpm();
    let score = |into_bar: i64| -> f64 {
        notes
            .iter()
            .enumerate()
            .filter(|(index, _)| reading.places[*index].1 == 0)
            .map(|(index, note)| {
                let until_next = notes
                    .get(index + 1)
                    .map_or(note.seconds(), |next| next.start - note.start);
                let beats_long = (until_next / beat_length).min(4.0);
                let place = (reading.places[index].0 - first_beat + into_bar).rem_euclid(bar);
                strength(place) * beats_long
            })
            .sum()
    };
    (0..bar)
        .map(|into_bar| (into_bar, score(into_bar)))
        // On a tie the earliest place wins, so a first note is on beat 1 unless shown otherwise.
        .fold((0, f64::NEG_INFINITY), |best, candidate| {
            if candidate.1 > best.1 + 1e-9 {
                candidate
            } else {
                best
            }
        })
        .0
}

/// The name of a note length, if it is one that has a name.
pub fn value_name(ticks: u32) -> Option<&'static str> {
    Some(match ticks {
        3 => "16th",
        4 => "triplet eighth",
        6 => "eighth",
        8 => "triplet quarter",
        9 => "dotted eighth",
        12 => "quarter",
        18 => "dotted quarter",
        24 => "half",
        36 => "dotted half",
        48 => "whole",
        _ => return None,
    })
}

/// Where in the bar a note starts, counting beats from 1: `2.5` is half-way through beat 2.
pub fn beat_label(ticks_into_bar: u32) -> String {
    let beat = 1.0 + f64::from(ticks_into_bar) / f64::from(TICKS_PER_BEAT);
    let text = format!("{beat:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A note's length in words: one note value, or several tied together, such as
/// `half + eighth`.
pub fn value_label(placed: Placed, beats_per_bar: u32) -> String {
    written_values(placed.tick, placed.ticks, beats_per_bar)
        .into_iter()
        .map(|ticks| value_name(ticks).unwrap_or("shorter"))
        .collect::<Vec<_>>()
        .join(" + ")
}

/// Splits a length into the note values it would be written as, tied together.
///
/// A length that crosses a bar line is split there. Within a bar, a length with a name of its
/// own stays whole; anything else is split at the beats.
pub fn written_values(tick: u32, ticks: u32, beats_per_bar: u32) -> Vec<u32> {
    let bar_ticks = beats_per_bar.max(1) * TICKS_PER_BEAT;
    let mut values = Vec::new();
    let mut at = tick;
    let end = tick + ticks;
    while at < end {
        let bar_end = (at / bar_ticks + 1) * bar_ticks;
        let piece_end = end.min(bar_end);
        split_within_bar(at, piece_end - at, &mut values);
        at = piece_end;
    }
    values
}

fn split_within_bar(tick: u32, ticks: u32, values: &mut Vec<u32>) {
    let within_beat = tick % TICKS_PER_BEAT;
    let crosses_beat = within_beat + ticks > TICKS_PER_BEAT;
    // Triplet values and anything starting off the eighth-note grid must not cross a beat.
    let tidy_start = within_beat % 6 == 0;
    let whole = value_name(ticks).is_some()
        && (!crosses_beat || (tidy_start && ticks % 3 == 0 && ticks != 9));
    if whole {
        values.push(ticks);
        return;
    }

    let mut at = tick;
    let end = tick + ticks;
    // Up to the next beat.
    if at % TICKS_PER_BEAT != 0 {
        let beat_end = (at / TICKS_PER_BEAT + 1) * TICKS_PER_BEAT;
        let piece = end.min(beat_end) - at;
        push_small(piece, values);
        at += piece;
    }
    // Whole beats, as the longest values that fit.
    let mut whole_beats = (end - at) / TICKS_PER_BEAT;
    while whole_beats > 0 {
        let beats = [4, 3, 2, 1]
            .into_iter()
            .find(|&beats| beats <= whole_beats)
            .unwrap_or(1);
        values.push(beats * TICKS_PER_BEAT);
        at += beats * TICKS_PER_BEAT;
        whole_beats -= beats;
    }
    if at < end {
        push_small(end - at, values);
    }
}

/// Adds a length shorter than a beat, as one value if it has a name and as the nearest names
/// otherwise.
fn push_small(ticks: u32, values: &mut Vec<u32>) {
    let mut left = ticks;
    while left > 0 {
        let piece = [9, 8, 6, 4, 3, 2, 1]
            .into_iter()
            .find(|&piece| piece <= left)
            .unwrap_or(left);
        values.push(piece);
        left -= piece;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{jazz_phrase_at, plain_tune_at, syncopated_phrase_at, waltz_at, Phrase};
    use muse_theory::Pitch;

    /// The notes of a phrase as if they had been detected perfectly, then pushed about:
    /// `jitter` is the most each start is moved, in seconds, and `drift` speeds the playing up
    /// (0.1 means 10% faster by the end than at the start).
    fn detected(phrase: &Phrase, jitter: f64, drift: f64) -> Vec<DetectedNote> {
        let length = phrase
            .notes
            .last()
            .map_or(1.0, |note| note.start + note.seconds);
        let warp = |time: f64| time - drift / 2.0 * time * time / length;
        let mut state = 0x2545_F491u32;
        phrase
            .notes
            .iter()
            .map(|note| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let nudge = (f64::from(state) / f64::from(u32::MAX) * 2.0 - 1.0) * jitter;
                DetectedNote {
                    start: warp(note.start) + nudge,
                    end: warp(note.start + note.seconds),
                    pitch: Pitch::new(note.midi as i32).unwrap(),
                    cents: 0.0,
                    level_db: -20.0,
                    confidence: 1.0,
                }
            })
            .collect()
    }

    fn with_downbeat(phrase: &Phrase) -> RhythmSettings {
        RhythmSettings {
            downbeat: Some(phrase.first_beat),
            ..RhythmSettings::default()
        }
    }

    /// How many notes were put on the tick they were written on.
    fn right_places(rhythm: &Rhythm, phrase: &Phrase) -> usize {
        rhythm
            .placed
            .iter()
            .zip(&phrase.written)
            .filter(|(placed, written)| placed.tick == written.tick)
            .count()
    }

    #[test]
    fn the_jazz_phrase_is_written_as_it_was_composed() {
        let phrase = jazz_phrase_at(140.0, 2.0 / 3.0);
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.0), &with_downbeat(&phrase)).unwrap();

        assert!(
            (rhythm.tempo_bpm - 140.0).abs() < 1.5,
            "{}",
            rhythm.tempo_bpm
        );
        assert_eq!(rhythm.feel, Feel::Swing);
        assert!(
            (rhythm.swing_ratio() - 2.0).abs() < 0.25,
            "{}",
            rhythm.swing_ratio()
        );
        assert!((rhythm.beats[0] - phrase.first_beat).abs() < 0.03);
        for (index, (placed, written)) in rhythm.placed.iter().zip(&phrase.written).enumerate() {
            assert_eq!(
                (placed.tick, placed.ticks),
                (written.tick, written.ticks),
                "note {index}"
            );
        }
    }

    #[test]
    fn the_tempo_is_found_across_swing_tempos() {
        for bpm in [100.0, 120.0, 140.0, 168.0, 200.0, 232.0] {
            let phrase = jazz_phrase_at(bpm, 0.64);
            let rhythm =
                find_rhythm(&detected(&phrase, 0.0, 0.0), &with_downbeat(&phrase)).unwrap();
            assert!(
                (rhythm.tempo_bpm / bpm - 1.0).abs() < 0.015,
                "{bpm} was read as {}",
                rhythm.tempo_bpm
            );
            assert_eq!(rhythm.feel, Feel::Swing, "{bpm}");
            assert_eq!(
                right_places(&rhythm, &phrase),
                phrase.written.len(),
                "{bpm}"
            );
        }
    }

    #[test]
    fn a_straight_tune_is_read_straight() {
        for bpm in [92.0, 108.0, 126.0, 152.0] {
            let phrase = plain_tune_at(bpm);
            let rhythm =
                find_rhythm(&detected(&phrase, 0.0, 0.0), &with_downbeat(&phrase)).unwrap();
            assert!(
                (rhythm.tempo_bpm / bpm - 1.0).abs() < 0.015,
                "{bpm} was read as {}",
                rhythm.tempo_bpm
            );
            assert_eq!(rhythm.feel, Feel::Straight, "{bpm}");
            assert_eq!(rhythm.offbeat, 0.5);
            assert_eq!(
                right_places(&rhythm, &phrase),
                phrase.written.len(),
                "{bpm}"
            );
        }
    }

    #[test]
    fn a_slow_tune_may_be_read_at_double_speed_but_says_so() {
        // At 66 beats a minute, quarter notes look just like half notes at 132.
        let phrase = plain_tune_at(66.0);
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.0), &RhythmSettings::default()).unwrap();
        let read_as_written = (rhythm.tempo_bpm / 66.0 - 1.0).abs() < 0.02;
        let read_doubled = (rhythm.tempo_bpm / 132.0 - 1.0).abs() < 0.02;
        assert!(read_as_written || read_doubled, "{}", rhythm.tempo_bpm);
        let other = rhythm
            .other_tempo_bpm
            .expect("the other reading should be offered");
        let wanted = if read_doubled { 66.0 } else { 132.0 };
        assert!((other / wanted - 1.0).abs() < 0.03, "{other}");

        // Told the tempo, it is read as written.
        let settings = RhythmSettings {
            tempo_bpm: Some(66.0),
            ..with_downbeat(&phrase)
        };
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.0), &settings).unwrap();
        assert!((rhythm.tempo_bpm / 66.0 - 1.0).abs() < 0.015);
        assert_eq!(right_places(&rhythm, &phrase), phrase.written.len());
    }

    #[test]
    fn human_timing_still_lands_on_the_right_places() {
        // Every start is up to 15 ms early or late.
        let phrase = jazz_phrase_at(132.0, 0.64);
        let rhythm = find_rhythm(&detected(&phrase, 0.015, 0.0), &with_downbeat(&phrase)).unwrap();
        let right = right_places(&rhythm, &phrase);
        assert!(
            right >= phrase.written.len() - 2,
            "{right} of {}",
            phrase.written.len()
        );
    }

    #[test]
    fn a_player_who_speeds_up_is_followed() {
        // 8% faster by the end.
        let phrase = plain_tune_at(108.0);
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.08), &with_downbeat(&phrase)).unwrap();
        assert_eq!(right_places(&rhythm, &phrase), phrase.written.len());
    }

    #[test]
    fn the_first_beat_of_the_bar_is_guessed_when_not_given() {
        // The plain tune starts on beat 1 and puts its long notes on strong beats.
        let phrase = plain_tune_at(108.0);
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.0), &RhythmSettings::default()).unwrap();
        assert_eq!(right_places(&rhythm, &phrase), phrase.written.len());
        assert_eq!(rhythm.bar_and_offset(rhythm.placed[0].tick), (1, 0));
    }

    #[test]
    fn long_notes_off_the_beat_do_not_pull_the_beat_onto_them() {
        // Most long notes of this phrase start on the second eighth note of a beat.
        for (bpm, offbeat) in [
            (112.0, 0.64),
            (152.0, 0.6),
            (132.0, 0.5),
            (208.0, 2.0 / 3.0),
        ] {
            let phrase = syncopated_phrase_at(bpm, offbeat);
            let notes = detected(&phrase, 0.01, 0.0);
            let rhythm = find_rhythm(&notes, &with_downbeat(&phrase)).unwrap();
            assert!(
                (rhythm.tempo_bpm / bpm - 1.0).abs() < 0.02,
                "{bpm} was read as {}",
                rhythm.tempo_bpm
            );
            assert_eq!(rhythm.feel == Feel::Swing, offbeat > 0.55, "{bpm}");
            assert_eq!(
                right_places(&rhythm, &phrase),
                phrase.written.len(),
                "{bpm}"
            );
            // A note pushed ahead of the bar line is tied over it.
            let pushed = rhythm.placed[3];
            assert_eq!((pushed.tick, pushed.ticks), (42, 18));
            assert_eq!(written_values(pushed.tick, pushed.ticks, 4), [6, 12]);
        }
    }

    #[test]
    fn a_waltz_is_read_in_three_when_told_so() {
        let phrase = waltz_at(132.0);
        let settings = RhythmSettings {
            beats_per_bar: 3,
            ..RhythmSettings::default()
        };
        let rhythm = find_rhythm(&detected(&phrase, 0.01, 0.0), &settings).unwrap();
        assert!(
            (rhythm.tempo_bpm / 132.0 - 1.0).abs() < 0.02,
            "{}",
            rhythm.tempo_bpm
        );
        assert_eq!(rhythm.feel, Feel::Straight);
        assert_eq!(right_places(&rhythm, &phrase), phrase.written.len());
        let last = rhythm.placed[rhythm.placed.len() - 1];
        assert_eq!(rhythm.bar_and_offset(last.tick), (16, 0));
        assert_eq!(written_values(last.tick, last.ticks, 3), [36]);
    }

    #[test]
    fn a_given_feel_and_bar_length_are_used() {
        let phrase = jazz_phrase_at(140.0, 2.0 / 3.0);
        let settings = RhythmSettings {
            feel: Some(Feel::Straight),
            beats_per_bar: 3,
            ..with_downbeat(&phrase)
        };
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.0), &settings).unwrap();
        assert_eq!(rhythm.feel, Feel::Straight);
        assert_eq!(rhythm.bar_ticks(), 36);
        // The first note is on beat 2 of bar 1 either way; the 13th beat is bar 5, not bar 4.
        assert_eq!(rhythm.bar_and_offset(12), (1, 12));
        assert_eq!(rhythm.bar_and_offset(144), (5, 0));
    }

    #[test]
    fn too_few_notes_give_no_rhythm() {
        let phrase = jazz_phrase_at(140.0, 0.64);
        let few = &detected(&phrase, 0.0, 0.0)[..5];
        assert!(find_rhythm(few, &RhythmSettings::default()).is_none());
        assert!(find_rhythm(&[], &RhythmSettings::default()).is_none());
    }

    #[test]
    fn ticks_turn_back_into_times() {
        let phrase = plain_tune_at(120.0);
        let rhythm = find_rhythm(&detected(&phrase, 0.0, 0.0), &with_downbeat(&phrase)).unwrap();
        // Beat 3 of bar 2 is six beats in: three seconds after bar 1 starts.
        assert!((rhythm.time_of(72) - (phrase.first_beat + 3.0)).abs() < 0.03);
    }

    #[test]
    fn beats_and_values_are_labelled() {
        assert_eq!(beat_label(0), "1");
        assert_eq!(beat_label(18), "2.5");
        assert_eq!(beat_label(28), "3.33");
        assert_eq!(beat_label(45), "4.75");
        let label = |tick, ticks| value_label(Placed { tick, ticks }, 4);
        assert_eq!(label(0, 12), "quarter");
        assert_eq!(label(24, 30), "half + eighth");
        assert_eq!(label(36, 24), "quarter + quarter");
        assert_eq!(label(0, 2), "shorter");
    }

    #[test]
    fn lengths_are_named() {
        assert_eq!(value_name(12), Some("quarter"));
        assert_eq!(value_name(6), Some("eighth"));
        assert_eq!(value_name(3), Some("16th"));
        assert_eq!(value_name(4), Some("triplet eighth"));
        assert_eq!(value_name(18), Some("dotted quarter"));
        assert_eq!(value_name(7), None);
    }

    #[test]
    fn lengths_are_split_at_bar_lines_and_beats() {
        // A quarter note, on the beat or on the offbeat, is one note.
        assert_eq!(written_values(0, 12, 4), [12]);
        assert_eq!(written_values(6, 12, 4), [12]);
        // Two and a half beats: a half tied to an eighth.
        assert_eq!(written_values(0, 30, 4), [24, 6]);
        // Five beats from beat 1: a whole note tied over the bar line to a quarter.
        assert_eq!(written_values(0, 60, 4), [48, 12]);
        // A half note starting on beat 4 is two quarters tied across the bar line.
        assert_eq!(written_values(36, 24, 4), [12, 12]);
        // From the last sixteenth of a beat for a beat and a quarter.
        assert_eq!(written_values(9, 15, 4), [3, 12]);
        // A triplet eighth stays inside its beat; one crossing the beat is split.
        assert_eq!(written_values(4, 4, 4), [4]);
        assert_eq!(written_values(8, 8, 4), [4, 4]);
        // In three-four a bar is three beats.
        assert_eq!(written_values(0, 48, 3), [36, 12]);
        // A length with no name is made of ones that have.
        assert_eq!(written_values(0, 7, 4), [6, 1]);
    }
}
