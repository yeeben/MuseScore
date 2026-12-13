//! Turning a pitch curve into notes.
//!
//! A saxophone's pitch curve is not a row of flat steps. Notes waver (vibrato), slide up into
//! place (scoops), drop away at the end (falls), and the same note is often tongued several
//! times in a row with no change of pitch at all. This module decides where one note ends and
//! the next begins:
//!
//! 1. Label every frame with a semitone or "rest" so that the labels fit the curve but change
//!    as rarely as possible. A waver around one note stays one note; a single stray reading is
//!    ignored.
//! 2. Fold pieces that are very short, or where the pitch never settles (the start of a scoop,
//!    the end of a fall), into the note beside them, and throw away such pieces when they
//!    stand alone (breath and key noise).
//! 3. Fold a brief piece that sits exactly an octave from the note it runs into, or out of,
//!    into that note: the pitch tracker slipped an octave while the note was starting or while
//!    an echo of the last note was still sounding.
//! 4. Split a note where the loudness dips sharply and comes straight back: it was tongued
//!    again.
//! 5. Drop a much quieter note at the same pitch just after a note: it is that note still
//!    ringing in the room.

use muse_theory::Pitch;

use crate::pitch::{PitchFrame, PitchTrack};

/// The choices made when turning a pitch curve into notes.
#[derive(Debug, Clone, PartialEq)]
pub struct NoteSettings {
    /// The lowest note the instrument can sound, as a MIDI number.
    pub lowest_midi: u8,
    /// The highest note the instrument can sound, as a MIDI number.
    pub highest_midi: u8,
    /// The frequency of the A above middle C. `None` measures it from the recording.
    pub tuning_hz: Option<f32>,
    /// Notes shorter than this are folded into a neighbour or dropped, in seconds.
    pub shortest_note_seconds: f64,
    /// A dip in loudness at least this deep, inside one pitch, starts a new note. In decibels.
    pub tongue_dip_db: f32,
}

impl NoteSettings {
    /// Settings for an alto saxophone, which sounds from D♭3 upwards.
    pub fn alto_sax() -> NoteSettings {
        NoteSettings {
            lowest_midi: 47,
            highest_midi: 93,
            tuning_hz: None,
            shortest_note_seconds: 0.05,
            tongue_dip_db: 6.0,
        }
    }
}

/// One note found in a recording.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DetectedNote {
    /// When the note starts, in seconds.
    pub start: f64,
    /// When the note ends, in seconds.
    pub end: f64,
    /// The pitch that sounds.
    pub pitch: Pitch,
    /// How far the playing sits from the exact pitch, in cents (hundredths of a semitone).
    pub cents: f32,
    /// Loudness in decibels relative to full scale.
    pub level_db: f32,
    /// From 0 to 1: how clear and steady the note was. Low values deserve a second look.
    pub confidence: f32,
}

impl DetectedNote {
    /// Length in seconds.
    pub fn seconds(&self) -> f64 {
        self.end - self.start
    }
}

/// The notes of a recording, with the tuning they were read against.
#[derive(Debug, Clone, PartialEq)]
pub struct Transcription {
    /// The notes, in time order. They never overlap.
    pub notes: Vec<DetectedNote>,
    /// The frequency of the A above middle C that the notes were measured against.
    pub tuning_hz: f32,
}

/// Cost of a frame whose pitch is this far (squared, in semitones) from its note.
const SPREAD: f32 = 0.405;
/// The most that one badly fitting frame can cost, so that stray readings are ignored.
const WORST_FIT: f32 = 6.0;
/// Cost of a frame with no pitch inside a note.
const HOLE_IN_NOTE: f32 = 3.0;
/// Cost of a frame with a pitch inside a rest.
const PITCH_IN_REST: f32 = 5.0;
/// Cost of moving from one note straight to another.
const CHANGE_NOTE: f32 = 8.0;
/// Cost of starting or ending a note.
const START_OR_STOP: f32 = 4.0;
/// A tongued dip must recover within this long on each side, in seconds.
const DIP_REACH_SECONDS: f64 = 0.08;
/// A note has ended once its loudness stays this far below its usual level. In decibels.
const FADED_DB: f32 = 20.0;
/// A note has also ended where the loudness falls by this much within [`RELEASE_SECONDS`] and
/// never comes back: the player stopped, and what follows is the room ringing. In decibels.
const RELEASE_DB: f32 = 6.0;
const RELEASE_SECONDS: f64 = 0.04;
/// A note at the same pitch as the one before it, starting within this long of its end...
const ECHO_WITHIN_SECONDS: f64 = 0.4;
/// ...and at least this much quieter, is the earlier note ringing on. In decibels.
const ECHO_QUIETER_DB: f32 = 15.0;
/// A piece no longer than this, an octave from the note beside it, is a slip of the pitch
/// tracker and not a note. In seconds.
const OCTAVE_SLIP_SECONDS: f64 = 0.12;
/// A pitch moving faster than this is sliding, not settled. In semitones per second.
const SLIDING: f32 = 15.0;
/// A piece needs its pitch settled for this long to count as a note of its own, in seconds.
const SETTLED_SECONDS: f64 = 0.03;

/// Finds the notes in a pitch curve.
pub fn find_notes(track: &PitchTrack, settings: &NoteSettings) -> Transcription {
    let tuning_hz = settings
        .tuning_hz
        .filter(|hz| *hz > 0.0)
        .unwrap_or_else(|| estimate_tuning(track));
    let frames = &track.frames;
    let hop = track.hop_seconds.max(1e-6);

    let pitches: Vec<Option<f32>> = frames
        .iter()
        .map(|frame| frame.hz.map(|hz| 69.0 + 12.0 * (hz / tuning_hz).log2()))
        .collect();
    let levels: Vec<f32> = frames.iter().map(|frame| frame.level_db).collect();

    let labels = label_frames(&pitches, settings, (hop / 0.01) as f32);
    let shortest = ((settings.shortest_note_seconds / hop).round() as usize).max(1);
    let reach = ((DIP_REACH_SECONDS / hop).round() as usize).max(2);

    let settled = settled_frames(&pitches, SLIDING * hop as f32);
    let needs_settled = ((SETTLED_SECONDS / hop).round() as usize).max(1);

    let mut pieces = runs(&labels);
    fold_short_pieces(&mut pieces, shortest, &settled, needs_settled);
    fold_octave_slips(&mut pieces, (OCTAVE_SLIP_SECONDS / hop).round() as usize);
    let mut pieces = split_at_dips(&pieces, &levels, shortest, reach, settings.tongue_dip_db);
    drop_echoes(
        &mut pieces,
        &levels,
        (ECHO_WITHIN_SECONDS / hop).round() as usize,
    );
    let release = ((RELEASE_SECONDS / hop).round() as usize).max(1);
    trim_faded_ends(&mut pieces, &levels, shortest, release);

    let notes = pieces
        .iter()
        .filter_map(|piece| describe(piece, frames, &pitches, hop))
        .collect();
    Transcription { notes, tuning_hz }
}

/// Measures how sharp or flat the whole recording is, as the frequency of its A above middle C.
///
/// Each pitch reading says how far it is from the nearest exact semitone. If the readings
/// agree, their shared offset is the tuning; if they do not, 440 Hz is assumed.
pub fn estimate_tuning(track: &PitchTrack) -> f32 {
    let mut sine = 0.0f64;
    let mut cosine = 0.0f64;
    let mut count = 0usize;
    for hz in track.frames.iter().filter_map(|frame| frame.hz) {
        let semitones = 12.0 * f64::from(hz / 440.0).log2();
        let angle = std::f64::consts::TAU * (semitones - semitones.round());
        sine += angle.sin();
        cosine += angle.cos();
        count += 1;
    }
    if count < 20 {
        return 440.0;
    }
    let agreement = (sine * sine + cosine * cosine).sqrt() / count as f64;
    if agreement < 0.3 {
        return 440.0;
    }
    let offset = sine.atan2(cosine) / std::f64::consts::TAU;
    (440.0 * 2f64.powf(offset / 12.0)) as f32
}

/// A stretch of frames given to one note: frames `start..end`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    start: usize,
    end: usize,
    midi: u8,
}

impl Piece {
    fn len(&self) -> usize {
        self.end - self.start
    }
}

/// Gives every frame a semitone or `None` for a rest, fitting the pitch curve while changing
/// label as rarely as possible. `scale` is the frame spacing relative to 10 ms.
fn label_frames(pitches: &[Option<f32>], settings: &NoteSettings, scale: f32) -> Vec<Option<u8>> {
    let lowest = settings.lowest_midi.min(settings.highest_midi);
    let count = usize::from(settings.highest_midi.max(lowest) - lowest) + 1;
    let rest = count;

    let mut score = vec![0.0f32; count + 1];
    let mut next = vec![0.0f32; count + 1];
    let mut came_from: Vec<u8> = Vec::with_capacity(pitches.len() * (count + 1));

    for pitch in pitches {
        let (cheapest_note, cheapest) = score[..count]
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap_or((0, 0.0));

        for note in 0..count {
            let fit = match pitch {
                Some(pitch) => {
                    let distance = pitch - (f32::from(lowest) + note as f32);
                    (distance * distance / SPREAD).min(WORST_FIT)
                }
                None => HOLE_IN_NOTE,
            };
            let mut best = score[note];
            let mut from = note;
            if cheapest + CHANGE_NOTE < best {
                best = cheapest + CHANGE_NOTE;
                from = cheapest_note;
            }
            if score[rest] + START_OR_STOP < best {
                best = score[rest] + START_OR_STOP;
                from = rest;
            }
            next[note] = best + fit * scale;
            came_from.push(from as u8);
        }

        let rest_fit = if pitch.is_some() { PITCH_IN_REST } else { 0.0 };
        if cheapest + START_OR_STOP < score[rest] {
            next[rest] = cheapest + START_OR_STOP + rest_fit * scale;
            came_from.push(cheapest_note as u8);
        } else {
            next[rest] = score[rest] + rest_fit * scale;
            came_from.push(rest as u8);
        }
        std::mem::swap(&mut score, &mut next);
    }

    let mut state = score
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map_or(rest, |(index, _)| index);
    let mut labels = vec![None; pitches.len()];
    for index in (0..pitches.len()).rev() {
        labels[index] = (state != rest).then(|| lowest + state as u8);
        state = usize::from(came_from[index * (count + 1) + state]);
    }
    labels
}

/// Groups equal neighbouring labels into pieces, leaving rests out.
fn runs(labels: &[Option<u8>]) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    for (index, label) in labels.iter().enumerate() {
        let Some(midi) = *label else { continue };
        match pieces.last_mut() {
            Some(piece) if piece.end == index && piece.midi == midi => piece.end = index + 1,
            _ => pieces.push(Piece {
                start: index,
                end: index + 1,
                midi,
            }),
        }
    }
    pieces
}

/// Marks the frames where the pitch is holding still: it moves less than `most` semitones a
/// frame, measured across the frames either side.
fn settled_frames(pitches: &[Option<f32>], most: f32) -> Vec<bool> {
    (0..pitches.len())
        .map(|index| {
            let Some(here) = pitches[index] else {
                return false;
            };
            let before = index.checked_sub(1).and_then(|at| pitches[at]);
            let after = pitches.get(index + 1).copied().flatten();
            match (before, after) {
                (Some(before), Some(after)) => (after - before).abs() / 2.0 <= most,
                (Some(other), None) | (None, Some(other)) => (here - other).abs() <= most,
                (None, None) => false,
            }
        })
        .collect()
}

/// Removes pieces that are not notes of their own: those shorter than `shortest` frames, and
/// those whose pitch is settled for fewer than `needs_settled` frames.
///
/// Such a piece that runs straight into the next note is the start of a scoop, so the next
/// note takes its time. One that follows straight on from a note is a fall, and that note takes
/// it. One that stands alone is noise.
fn fold_short_pieces(
    pieces: &mut Vec<Piece>,
    shortest: usize,
    settled: &[bool],
    needs_settled: usize,
) {
    let mut index = 0;
    while index < pieces.len() {
        let piece = pieces[index];
        let settled_for = settled[piece.start..piece.end]
            .iter()
            .filter(|&&is_settled| is_settled)
            .count();
        if piece.len() >= shortest && settled_for >= needs_settled {
            index += 1;
            continue;
        }
        let touches_next = pieces
            .get(index + 1)
            .is_some_and(|next| next.start == piece.end);
        let touches_previous = index > 0 && pieces[index - 1].end == piece.start;
        if touches_next {
            pieces[index + 1].start = piece.start;
        } else if touches_previous {
            pieces[index - 1].end = piece.end;
        }
        pieces.remove(index);
    }
    join_same_notes(pieces);
}

/// Folds a brief piece into one it touches when the two are an octave, two octaves or an
/// octave and a fifth apart: the intervals by which a pitch tracker slips.
///
/// Slips happen mostly as a note starts, so a brief piece is folded into the note after it if
/// that note is at least as long, and into the note before it only if that note is at least
/// twice as long.
fn fold_octave_slips(pieces: &mut Vec<Piece>, longest_slip: usize) {
    let related =
        |brief: &Piece, other: &Piece| matches!(brief.midi.abs_diff(other.midi), 12 | 19 | 24);
    let mut index = 0;
    while index < pieces.len() {
        let piece = pieces[index];
        if piece.len() <= longest_slip {
            let next = pieces.get(index + 1).copied();
            let previous = index.checked_sub(1).map(|at| pieces[at]);
            if next.is_some_and(|next| {
                next.start == piece.end && related(&piece, &next) && next.len() >= piece.len()
            }) {
                pieces[index + 1].start = piece.start;
                pieces.remove(index);
                continue;
            }
            if previous.is_some_and(|previous| {
                previous.end == piece.start
                    && related(&piece, &previous)
                    && previous.len() >= 2 * piece.len()
            }) {
                pieces[index - 1].end = piece.end;
                pieces.remove(index);
                continue;
            }
        }
        index += 1;
    }
    join_same_notes(pieces);
}

/// Joins pieces of the same note that have been left side by side.
fn join_same_notes(pieces: &mut Vec<Piece>) {
    let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces.drain(..) {
        match joined.last_mut() {
            Some(last) if last.end == piece.start && last.midi == piece.midi => {
                last.end = piece.end;
            }
            _ => joined.push(piece),
        }
    }
    *pieces = joined;
}

/// Splits pieces where the loudness dips and recovers, which is the same note tongued again.
fn split_at_dips(
    pieces: &[Piece],
    levels: &[f32],
    shortest: usize,
    reach: usize,
    dip_db: f32,
) -> Vec<Piece> {
    let mut result = Vec::with_capacity(pieces.len());
    let mut waiting: Vec<Piece> = pieces.iter().rev().copied().collect();
    while let Some(piece) = waiting.pop() {
        match deepest_dip(&piece, levels, shortest, reach, dip_db) {
            Some(at) => {
                // Later half first, so that the earlier half is looked at next.
                waiting.push(Piece { start: at, ..piece });
                waiting.push(Piece { end: at, ..piece });
            }
            None => result.push(piece),
        }
    }
    result
}

/// The frame of the deepest sharp dip in loudness inside a piece, if there is one.
fn deepest_dip(
    piece: &Piece,
    levels: &[f32],
    shortest: usize,
    reach: usize,
    dip_db: f32,
) -> Option<usize> {
    let loudest = |range: std::ops::Range<usize>| {
        levels[range]
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let mut best: Option<(usize, f32)> = None;
    let first = piece.start + shortest;
    let last = piece.end.saturating_sub(shortest);
    for at in first..last {
        let level = levels[at];
        if level > levels[at - 1] || level > levels[at + 1] {
            continue;
        }
        let before = loudest(at.saturating_sub(reach).max(piece.start)..at);
        let after = loudest(at + 1..(at + 1 + reach).min(piece.end));
        let depth = before.min(after) - level;
        if depth >= dip_db && best.is_none_or(|(_, deepest)| depth > deepest) {
            best = Some((at, depth));
        }
    }
    best.map(|(at, _)| at)
}

/// Removes a piece that is the piece before it ringing on: the same pitch, after a short gap of
/// at most `within` frames, and much quieter.
fn drop_echoes(pieces: &mut Vec<Piece>, levels: &[f32], within: usize) {
    let loudest = |piece: &Piece| {
        levels[piece.start..piece.end]
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let mut kept: Vec<Piece> = Vec::with_capacity(pieces.len());
    for piece in pieces.drain(..) {
        let is_echo = kept.last().is_some_and(|previous| {
            previous.midi == piece.midi
                && piece.start > previous.end
                && piece.start - previous.end <= within
                && loudest(&piece) <= loudest(previous) - ECHO_QUIETER_DB
        });
        if !is_echo {
            kept.push(piece);
        }
    }
    *pieces = kept;
}

/// Ends each note where the player stopped, not where the room stopped ringing.
///
/// The end is moved back to the first sudden, lasting drop in loudness: a fall of
/// [`RELEASE_DB`] within `release` frames after which the loudness never returns. A note that
/// fades slowly has no such drop and ends where it has faded by [`FADED_DB`].
fn trim_faded_ends(pieces: &mut [Piece], levels: &[f32], shortest: usize, release: usize) {
    for piece in pieces.iter_mut() {
        // The loudest level from each frame to the end of the piece.
        let mut loudest_after = vec![f32::NEG_INFINITY; piece.len() + 1];
        for offset in (0..piece.len()).rev() {
            loudest_after[offset] = loudest_after[offset + 1].max(levels[piece.start + offset]);
        }
        let dropped_at = (shortest.max(release)..piece.len()).find(|&offset| {
            let at = piece.start + offset;
            let before = levels[at - release..at]
                .iter()
                .copied()
                .fold(f32::NEG_INFINITY, f32::max);
            loudest_after[offset] <= before - RELEASE_DB
        });
        if let Some(offset) = dropped_at {
            piece.end = piece.start + offset;
        }

        let mut sorted: Vec<f32> = levels[piece.start..piece.end].to_vec();
        sorted.sort_by(f32::total_cmp);
        let usual = sorted[sorted.len() / 2];
        while piece.len() > shortest && levels[piece.end - 1] < usual - FADED_DB {
            piece.end -= 1;
        }
    }
}

/// Measures a piece: its times, how well in tune it was, its loudness and its confidence.
fn describe(
    piece: &Piece,
    frames: &[PitchFrame],
    pitches: &[Option<f32>],
    hop: f64,
) -> Option<DetectedNote> {
    if piece.end <= piece.start {
        return None;
    }
    let pitch = Pitch::new(i32::from(piece.midi))?;
    let length = piece.len();

    // Tuning is read from the later part of the note, after any scoop has settled.
    let settled = piece.start + length / 3;
    let mut offsets: Vec<f32> = pitches[settled..piece.end]
        .iter()
        .flatten()
        .map(|played| (played - f32::from(piece.midi)) * 100.0)
        .collect();
    offsets.sort_by(f32::total_cmp);
    let cents = offsets.get(offsets.len() / 2).copied().unwrap_or(0.0);

    let mut levels: Vec<f32> = frames[piece.start..piece.end]
        .iter()
        .map(|frame| frame.level_db)
        .collect();
    levels.sort_by(f32::total_cmp);
    let level_db = levels[(levels.len() * 3 / 4).min(levels.len() - 1)];

    let clarity = frames[piece.start..piece.end]
        .iter()
        .map(|frame| frame.voiced)
        .sum::<f32>()
        / length as f32;
    let steady = pitches[piece.start..piece.end]
        .iter()
        .filter(|played| played.is_some_and(|played| (played - f32::from(piece.midi)).abs() < 0.4))
        .count() as f32
        / length as f32;

    Some(DetectedNote {
        start: (frames[piece.start].time - hop / 2.0).max(0.0),
        end: frames[piece.end - 1].time + hop / 2.0,
        pitch,
        cents,
        level_db,
        confidence: (clarity * steady).clamp(0.0, 1.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pitch::{track_pitch, PitchSettings};
    use crate::testing::{compare, render, SaxLike, SynthNote};

    const RATE: u32 = 44_100;

    fn detect(sound: &[f32]) -> Transcription {
        let track = track_pitch(sound, RATE, &PitchSettings::alto_sax());
        find_notes(&track, &NoteSettings::alto_sax())
    }

    fn pitches(transcription: &Transcription) -> Vec<u8> {
        transcription
            .notes
            .iter()
            .map(|note| note.pitch.midi())
            .collect()
    }

    /// Notes one after another with no gap, each `seconds` long, starting at 0.1 s.
    fn line(midis: &[f32], seconds: f64) -> Vec<SynthNote> {
        midis
            .iter()
            .enumerate()
            .map(|(index, &midi)| SynthNote::new(0.1 + index as f64 * seconds, seconds, midi))
            .collect()
    }

    fn length_of(notes: &[SynthNote]) -> f64 {
        notes.last().map_or(0.0, |note| note.start + note.seconds) + 0.3
    }

    #[test]
    fn a_slurred_scale_is_read_note_for_note() {
        // E♭ major from E♭4, slurred: no gap and no dip between the notes.
        let scale = [63.0, 65.0, 67.0, 68.0, 70.0, 72.0, 74.0, 75.0];
        let notes = line(&scale, 0.25);
        let sound = render(&notes, length_of(&notes), &SaxLike::plain(RATE));
        let found = detect(&sound);
        assert_eq!(pitches(&found), [63, 65, 67, 68, 70, 72, 74, 75]);
        for (expected, note) in notes.iter().zip(&found.notes) {
            assert!(
                (note.start - expected.start).abs() < 0.03,
                "note starting at {} was placed at {}",
                expected.start,
                note.start
            );
        }
    }

    #[test]
    fn vibrato_stays_one_note() {
        let voice = SaxLike {
            vibrato_cents: 45.0,
            ..SaxLike::plain(RATE)
        };
        let sound = render(&[SynthNote::new(0.1, 1.5, 70.0)], 1.9, &voice);
        let found = detect(&sound);
        assert_eq!(pitches(&found), [70]);
        assert!(found.notes[0].seconds() > 1.4);
        assert!(found.notes[0].cents.abs() < 20.0);
    }

    #[test]
    fn a_scoop_is_not_an_extra_note() {
        let voice = SaxLike {
            scoop_cents: 180.0,
            scoop_seconds: 0.09,
            ..SaxLike::plain(RATE)
        };
        let notes = [
            SynthNote::new(0.1, 0.5, 67.0),
            SynthNote::new(0.8, 0.5, 72.0),
        ];
        let sound = render(&notes, 1.6, &voice);
        assert_eq!(pitches(&detect(&sound)), [67, 72]);
    }

    #[test]
    fn the_same_note_tongued_three_times_is_three_notes() {
        // 30 ms of near-silence between the notes, as the tongue stops the reed.
        let notes = [
            SynthNote::new(0.10, 0.27, 65.0),
            SynthNote::new(0.40, 0.27, 65.0),
            SynthNote::new(0.70, 0.27, 65.0),
        ];
        let sound = render(&notes, 1.3, &SaxLike::plain(RATE));
        assert_eq!(pitches(&detect(&sound)), [65, 65, 65]);
    }

    #[test]
    fn tonguing_is_still_heard_through_reverberation() {
        let voice = SaxLike {
            reverb: 0.25,
            ..SaxLike::plain(RATE)
        };
        let notes = [
            SynthNote::new(0.10, 0.26, 65.0),
            SynthNote::new(0.40, 0.26, 65.0),
            SynthNote::new(0.70, 0.26, 65.0),
        ];
        let sound = render(&notes, 1.5, &voice);
        assert_eq!(pitches(&detect(&sound)), [65, 65, 65]);
    }

    #[test]
    fn slurred_leaps_keep_their_octave() {
        let notes = line(&[58.0, 70.0, 58.0, 77.0, 53.0, 65.0], 0.3);
        let sound = render(&notes, length_of(&notes), &SaxLike::plain(RATE));
        assert_eq!(pitches(&detect(&sound)), [58, 70, 58, 77, 53, 65]);
    }

    #[test]
    fn a_fast_run_is_mostly_right() {
        // Sixteenth notes at 150 beats a minute: 100 ms each.
        let run = [
            62.0, 64.0, 65.0, 67.0, 69.0, 70.0, 72.0, 74.0, 72.0, 70.0, 69.0, 67.0, 65.0, 64.0,
            62.0, 60.0,
        ];
        let notes = line(&run, 0.1);
        let sound = render(&notes, length_of(&notes), &SaxLike::lifelike(RATE));
        let result = compare(&notes, &detect(&sound).notes, 0.05);
        assert!(result.right >= 15, "{result:?}");
        assert!(result.extra <= 1, "{result:?}");
    }

    #[test]
    fn a_lifelike_phrase_is_read_correctly() {
        // Vibrato, scoops, breath noise and room reverberation together.
        let notes = [
            SynthNote::new(0.20, 0.30, 65.0),
            SynthNote::new(0.50, 0.15, 68.0),
            SynthNote::new(0.65, 0.15, 70.0),
            SynthNote::new(0.80, 0.60, 72.0),
            SynthNote::new(1.60, 0.20, 70.0),
            SynthNote::new(1.80, 0.20, 68.0),
            SynthNote::new(2.00, 0.20, 65.0),
            SynthNote::new(2.20, 0.90, 63.0),
        ];
        let sound = render(&notes, 3.5, &SaxLike::lifelike(RATE));
        let found = detect(&sound);
        let result = compare(&notes, &found.notes, 0.05);
        assert_eq!(result.right, 8, "{result:?} {:?}", pitches(&found));
        assert_eq!(result.extra, 0, "{result:?} {:?}", pitches(&found));
    }

    #[test]
    fn a_whole_jazz_phrase_is_read_correctly() {
        let phrase = crate::testing::jazz_phrase();
        let seconds = length_of(&phrase) + 0.5;
        for (name, voice) in [
            ("plain", SaxLike::plain(RATE)),
            ("lifelike", SaxLike::lifelike(RATE)),
        ] {
            let sound = render(&phrase, seconds, &voice);
            let found = detect(&sound);
            let result = compare(&phrase, &found.notes, 0.05);
            assert!(result.missed <= 1, "{name}: {result:?}");
            assert!(result.extra <= 1, "{name}: {result:?}");
        }
    }

    #[test]
    fn a_sharp_instrument_is_still_read_in_the_right_notes() {
        // Tuned 35 cents sharp: A is about 449 Hz.
        let voice = SaxLike {
            tuning_hz: 449.0,
            ..SaxLike::plain(RATE)
        };
        let notes = line(&[60.0, 62.0, 64.0, 65.0, 67.0, 69.0, 71.0, 72.0], 0.25);
        let sound = render(&notes, length_of(&notes), &voice);
        let found = detect(&sound);
        assert_eq!(pitches(&found), [60, 62, 64, 65, 67, 69, 71, 72]);
        assert!(
            (found.tuning_hz - 449.0).abs() < 1.5,
            "tuning measured as {}",
            found.tuning_hz
        );
        assert!(found.notes.iter().all(|note| note.cents.abs() < 12.0));
    }

    #[test]
    fn a_given_tuning_is_used_as_it_is() {
        let notes = line(&[60.0, 64.0, 67.0], 0.3);
        let sound = render(&notes, length_of(&notes), &SaxLike::plain(RATE));
        let track = track_pitch(&sound, RATE, &PitchSettings::alto_sax());
        let settings = NoteSettings {
            tuning_hz: Some(440.0),
            ..NoteSettings::alto_sax()
        };
        let found = find_notes(&track, &settings);
        assert_eq!(found.tuning_hz, 440.0);
        assert_eq!(pitches(&found), [60, 64, 67]);
    }

    #[test]
    fn a_click_of_noise_is_not_a_note() {
        let notes = [SynthNote::new(0.6, 0.4, 67.0)];
        let mut sound = render(&notes, 1.3, &SaxLike::plain(RATE));
        // A 25 ms pitched blip, like a key slap, well before the note.
        let blip = render(
            &[SynthNote::new(0.0, 0.025, 80.0)],
            0.1,
            &SaxLike::plain(RATE),
        );
        let at = (0.2 * RATE as f32) as usize;
        for (index, sample) in blip.iter().enumerate() {
            sound[at + index] += sample * 0.5;
        }
        assert_eq!(pitches(&detect(&sound)), [67]);
    }

    #[test]
    fn silence_has_no_notes() {
        let found = detect(&vec![0.0; RATE as usize]);
        assert!(found.notes.is_empty());
        assert_eq!(found.tuning_hz, 440.0);
    }

    #[test]
    fn notes_are_in_order_and_never_overlap() {
        let notes = line(&[58.0, 62.0, 65.0, 69.0, 72.0, 69.0, 65.0, 62.0], 0.18);
        let sound = render(&notes, length_of(&notes), &SaxLike::lifelike(RATE));
        let found = detect(&sound);
        assert!(!found.notes.is_empty());
        for pair in found.notes.windows(2) {
            assert!(pair[0].end <= pair[1].start + 1e-9);
        }
        for note in &found.notes {
            assert!(note.end > note.start);
            assert!((0.0..=1.0).contains(&note.confidence));
        }
    }

    #[test]
    fn short_pieces_are_folded_into_their_neighbours() {
        let piece = |start, end, midi| Piece { start, end, midi };
        // A 2-frame scoop into a note, a note with a 2-frame fall, and a stray blip.
        let mut pieces = vec![
            piece(0, 2, 60),
            piece(2, 30, 62),
            piece(40, 70, 65),
            piece(70, 72, 63),
            piece(90, 93, 80),
        ];
        let settled = vec![true; 100];
        fold_short_pieces(&mut pieces, 5, &settled, 3);
        assert_eq!(pieces, [piece(0, 30, 62), piece(40, 72, 65)]);

        // A short wrong reading in the middle of a note leaves one note.
        let mut pieces = vec![piece(0, 20, 60), piece(20, 23, 72), piece(23, 50, 60)];
        fold_short_pieces(&mut pieces, 5, &settled, 3);
        assert_eq!(pieces, [piece(0, 50, 60)]);

        // A piece of ordinary length whose pitch slides the whole time is a scoop, not a note.
        let mut pieces = vec![piece(0, 7, 66), piece(7, 40, 67)];
        let mut settled = vec![true; 100];
        settled[..7].fill(false);
        fold_short_pieces(&mut pieces, 5, &settled, 3);
        assert_eq!(pieces, [piece(0, 40, 67)]);
    }

    #[test]
    fn a_sliding_pitch_is_not_settled() {
        let steady = [Some(60.0), Some(60.05), Some(59.98), Some(60.02)];
        assert_eq!(settled_frames(&steady, 0.15), [true, true, true, true]);
        let sliding = [Some(58.2), Some(58.6), Some(59.0), Some(59.4), None];
        assert_eq!(
            settled_frames(&sliding, 0.15),
            [false, false, false, false, false]
        );
    }

    #[test]
    fn a_brief_octave_slip_is_folded_into_its_note() {
        let piece = |start, end, midi| Piece { start, end, midi };
        let mut pieces = vec![
            piece(0, 7, 56), // an octave below the note it runs into: a slip
            piece(7, 40, 68),
            piece(40, 46, 80), // an octave above the note it follows: a slip
            piece(60, 68, 58), // a fifth below the next note: a real short note
            piece(68, 100, 65),
            piece(100, 130, 77), // an octave above, but long: a real leap
        ];
        fold_octave_slips(&mut pieces, 12);
        assert_eq!(
            pieces,
            [
                piece(0, 46, 68),
                piece(60, 68, 58),
                piece(68, 100, 65),
                piece(100, 130, 77)
            ]
        );
    }

    #[test]
    fn a_note_ends_where_the_player_stops_not_where_the_room_does() {
        let whole = Piece {
            start: 0,
            end: 70,
            midi: 65,
        };
        // 0.4 s of note, then the room rings on, only 8 dB down and fading slowly.
        let mut levels = vec![-20.0f32; 40];
        levels.extend((0..30).map(|frame| -28.0 - frame as f32 * 0.3));
        let mut pieces = [whole];
        trim_faded_ends(&mut pieces, &levels, 5, 4);
        assert_eq!(pieces[0].end, 40);

        // A note that fades smoothly by 14 dB has no sudden drop and is left whole.
        let fading: Vec<f32> = (0..70).map(|frame| -20.0 - frame as f32 * 0.2).collect();
        let mut pieces = [whole];
        trim_faded_ends(&mut pieces, &fading, 5, 4);
        assert_eq!(pieces[0].end, 70);

        // One that fades to almost nothing ends once it is 20 dB below its usual level.
        let dying: Vec<f32> = (0..70).map(|frame| -20.0 - frame as f32).collect();
        let mut pieces = [whole];
        trim_faded_ends(&mut pieces, &dying, 5, 4);
        assert!(pieces[0].end < 60, "ended at {}", pieces[0].end);

        // A dip that recovers is not an ending.
        let mut dipped = vec![-20.0f32; 70];
        dipped[30..33].fill(-30.0);
        let mut pieces = [whole];
        trim_faded_ends(&mut pieces, &dipped, 5, 4);
        assert_eq!(pieces[0].end, 70);
    }

    #[test]
    fn a_reverberant_note_is_not_stretched_into_the_rest_after_it() {
        let notes = [
            SynthNote::new(0.2, 0.4, 65.0),
            SynthNote::new(1.2, 0.4, 67.0),
        ];
        let sound = render(&notes, 2.0, &SaxLike::lifelike(RATE));
        let found = detect(&sound);
        assert_eq!(pitches(&found), [65, 67]);
        for (played, note) in notes.iter().zip(&found.notes) {
            let end = played.start + played.seconds;
            assert!(
                (note.end - end).abs() < 0.06,
                "ended at {}, not {end}",
                note.end
            );
        }
    }

    #[test]
    fn a_note_ringing_on_is_not_a_second_note() {
        let piece = |start, end, midi| Piece { start, end, midi };
        let mut levels = vec![-60.0f32; 200];
        levels[0..40].fill(-15.0);
        levels[50..70].fill(-38.0); // the same pitch, 23 dB down, 100 ms later: an echo
        levels[100..140].fill(-15.0);
        levels[150..170].fill(-22.0); // only 7 dB down: played again, quietly
        levels[180..195].fill(-38.0); // much quieter but a different pitch: a real note
        let mut pieces = vec![
            piece(0, 40, 70),
            piece(50, 70, 70),
            piece(100, 140, 65),
            piece(150, 170, 65),
            piece(180, 195, 67),
        ];
        drop_echoes(&mut pieces, &levels, 40);
        assert_eq!(
            pieces,
            [
                piece(0, 40, 70),
                piece(100, 140, 65),
                piece(150, 170, 65),
                piece(180, 195, 67)
            ]
        );
    }

    #[test]
    fn a_dip_in_loudness_splits_a_note_but_a_fade_does_not() {
        let piece = Piece {
            start: 0,
            end: 60,
            midi: 60,
        };
        let mut levels = vec![-20.0f32; 60];
        levels[29] = -24.0;
        levels[30] = -32.0;
        levels[31] = -25.0;
        let split = split_at_dips(&[piece], &levels, 5, 8, 6.0);
        assert_eq!(split.len(), 2);
        assert_eq!((split[0].end, split[1].start), (30, 30));

        // A long fade and swell is one note: the loudness does not recover quickly.
        let slow: Vec<f32> = (0..60)
            .map(|index| -20.0 - 12.0 * (1.0 - ((index as f32 - 30.0) / 30.0).abs()))
            .collect();
        assert_eq!(split_at_dips(&[piece], &slow, 5, 8, 6.0).len(), 1);
    }
}
