//! Writing detected notes as a standard MIDI file.
//!
//! There are two kinds:
//!
//! - [`midi_file`] places each note at its real time, at a fixed 120 beats a minute. It is for
//!   listening to what was detected, not for reading: the bar lines a program shows for it
//!   mean nothing.
//! - [`score_midi_file`] places each note where the rhythm that was worked out says it is
//!   written, at the tempo found, so a notation program shows the right bars and note values.
//!   Swung eighth notes are written as even ones, as jazz is.

use crate::notes::DetectedNote;
use crate::rhythm::{Rhythm, TICKS_PER_BEAT as RHYTHM_TICKS_PER_BEAT};

/// Ticks in a quarter note. At 120 beats a minute this is 960 ticks a second.
const TICKS_PER_BEAT: u16 = 480;
const TICKS_PER_SECOND: f64 = 960.0;
/// General MIDI program number for the alto saxophone, counting from 0.
pub const ALTO_SAX_PROGRAM: u8 = 65;

/// Builds the bytes of a MIDI file that plays `notes` with the given General MIDI program.
pub fn midi_file(notes: &[DetectedNote], program: u8) -> Vec<u8> {
    let loudest = notes
        .iter()
        .map(|note| note.level_db)
        .fold(f32::NEG_INFINITY, f32::max);

    let mut events: Vec<(u64, bool, u8, u8)> = Vec::with_capacity(notes.len() * 2);
    for note in notes {
        let on = (note.start.max(0.0) * TICKS_PER_SECOND).round() as u64;
        let off = ((note.end.max(0.0) * TICKS_PER_SECOND).round() as u64).max(on + 1);
        // Two velocity steps for each decibel below the loudest note.
        let velocity = (100.0 + 2.0 * (note.level_db - loudest)).clamp(30.0, 100.0) as u8;
        events.push((on, true, note.pitch.midi(), velocity));
        events.push((off, false, note.pitch.midi(), 0));
    }
    // 500,000 microseconds per quarter note is 120 beats a minute.
    file_of(events, 500_000, None, program)
}

/// Builds the bytes of a MIDI file with the notes as they would be written: each at its place
/// in the bar, as long as its note value, at the tempo that was found.
///
/// `notes` must be the notes `rhythm` was worked out from.
pub fn score_midi_file(notes: &[DetectedNote], rhythm: &Rhythm, program: u8) -> Vec<u8> {
    let scale = u64::from(TICKS_PER_BEAT) / u64::from(RHYTHM_TICKS_PER_BEAT);
    let mut events: Vec<(u64, bool, u8, u8)> = Vec::with_capacity(notes.len() * 2);
    for (note, placed) in notes.iter().zip(&rhythm.placed) {
        let on = u64::from(placed.tick) * scale;
        let off = u64::from(placed.tick + placed.ticks.max(1)) * scale;
        events.push((on, true, note.pitch.midi(), 90));
        events.push((off, false, note.pitch.midi(), 0));
    }
    let microseconds = (60_000_000.0 / rhythm.tempo_bpm)
        .round()
        .clamp(1.0, 16_777_215.0) as u32;
    file_of(
        events,
        microseconds,
        Some(rhythm.beats_per_bar as u8),
        program,
    )
}

/// Puts events — (tick, is a note-on, key, velocity) — into a one-track file.
fn file_of(
    mut events: Vec<(u64, bool, u8, u8)>,
    microseconds_per_beat: u32,
    beats_per_bar: Option<u8>,
    program: u8,
) -> Vec<u8> {
    // Note-offs sort before note-ons at the same tick.
    events.sort_by_key(|&(tick, is_on, _, _)| (tick, is_on));

    let mut track: Vec<u8> = Vec::new();
    track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03]);
    track.extend_from_slice(&microseconds_per_beat.to_be_bytes()[1..]);
    if let Some(beats) = beats_per_bar {
        // Time signature: so many quarter notes (2 to the power 2) in a bar.
        track.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, beats, 2, 24, 8]);
    }
    track.extend_from_slice(&[0x00, 0xC0, program & 0x7F]);
    let mut now = 0u64;
    for (tick, is_on, key, velocity) in events {
        write_length(&mut track, tick - now);
        now = tick;
        track.extend_from_slice(&[if is_on { 0x90 } else { 0x80 }, key & 0x7F, velocity & 0x7F]);
    }
    track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

    let mut file = Vec::with_capacity(track.len() + 22);
    file.extend_from_slice(b"MThd");
    file.extend_from_slice(&6u32.to_be_bytes());
    file.extend_from_slice(&0u16.to_be_bytes()); // format 0: a single track
    file.extend_from_slice(&1u16.to_be_bytes());
    file.extend_from_slice(&TICKS_PER_BEAT.to_be_bytes());
    file.extend_from_slice(b"MTrk");
    file.extend_from_slice(&(track.len() as u32).to_be_bytes());
    file.extend_from_slice(&track);
    file
}

/// Writes a number in MIDI's variable-length form: seven bits a byte, high bit set on all but
/// the last.
fn write_length(bytes: &mut Vec<u8>, value: u64) {
    let mut groups = vec![(value & 0x7F) as u8];
    let mut rest = value >> 7;
    while rest > 0 {
        groups.push((rest & 0x7F) as u8 | 0x80);
        rest >>= 7;
    }
    bytes.extend(groups.iter().rev());
}

#[cfg(test)]
mod tests {
    use super::*;
    use muse_theory::Pitch;

    fn note(start: f64, end: f64, midi: i32, level_db: f32) -> DetectedNote {
        DetectedNote {
            start,
            end,
            pitch: Pitch::new(midi).unwrap(),
            cents: 0.0,
            level_db,
            confidence: 1.0,
        }
    }

    fn lengths(values: &[u64]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for &value in values {
            write_length(&mut bytes, value);
        }
        bytes
    }

    #[test]
    fn lengths_use_seven_bits_a_byte() {
        // The examples given in the MIDI file specification.
        assert_eq!(lengths(&[0]), [0x00]);
        assert_eq!(lengths(&[0x7F]), [0x7F]);
        assert_eq!(lengths(&[0x80]), [0x81, 0x00]);
        assert_eq!(lengths(&[0x3FFF]), [0xFF, 0x7F]);
        assert_eq!(lengths(&[0x4000]), [0x81, 0x80, 0x00]);
    }

    #[test]
    fn one_note_makes_the_expected_file() {
        // Middle C from 0.5 s to 1.0 s: on at tick 480, off 480 ticks later.
        let file = midi_file(&[note(0.5, 1.0, 60, -12.0)], ALTO_SAX_PROGRAM);
        let expected: Vec<u8> = [
            b"MThd".as_slice(),
            &[0, 0, 0, 6, 0, 0, 0, 1, 0x01, 0xE0],
            b"MTrk",
            &[0, 0, 0, 24],
            &[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20],
            &[0x00, 0xC0, 65],
            &[0x83, 0x60, 0x90, 60, 100],
            &[0x83, 0x60, 0x80, 60, 0],
            &[0x00, 0xFF, 0x2F, 0x00],
        ]
        .concat();
        assert_eq!(file, expected);
    }

    #[test]
    fn a_note_ends_before_the_next_begins_at_the_same_instant() {
        let file = midi_file(
            &[note(0.0, 0.5, 60, -10.0), note(0.5, 1.0, 62, -20.0)],
            ALTO_SAX_PROGRAM,
        );
        let events = &file[22 + 10..];
        // On 60, then at tick 480: off 60 followed immediately by on 62.
        assert_eq!(&events[..4], &[0x00, 0x90, 60, 100]);
        assert_eq!(&events[4..9], &[0x83, 0x60, 0x80, 60, 0]);
        // The second note is 10 dB quieter, so 20 velocity steps lower.
        assert_eq!(&events[9..13], &[0x00, 0x90, 62, 80]);
    }

    #[test]
    fn a_score_file_has_the_written_rhythm_and_tempo() {
        use crate::rhythm::{Feel, Placed};
        // A quarter note on beat 2 and an eighth on beat 3, at 150 beats a minute in 3/4.
        let notes = [note(0.9, 1.25, 60, -10.0), note(1.3, 1.5, 62, -10.0)];
        let rhythm = Rhythm {
            beats: vec![0.5, 0.9, 1.3, 1.7],
            tempo_bpm: 150.0,
            other_tempo_bpm: None,
            feel: Feel::Straight,
            offbeat: 0.5,
            beats_per_bar: 3,
            placed: vec![
                Placed {
                    tick: 12,
                    ticks: 12,
                },
                Placed { tick: 24, ticks: 6 },
            ],
        };
        let file = score_midi_file(&notes, &rhythm, ALTO_SAX_PROGRAM);
        let track = &file[22..];
        // 400,000 microseconds a beat, then three quarter notes to the bar.
        assert_eq!(&track[..7], &[0x00, 0xFF, 0x51, 0x03, 0x06, 0x1A, 0x80]);
        assert_eq!(&track[7..15], &[0x00, 0xFF, 0x58, 0x04, 3, 2, 24, 8]);
        let events = &track[18..];
        // On at tick 480, off 480 later with the next note on at once, off 240 after that.
        assert_eq!(&events[..5], &[0x83, 0x60, 0x90, 60, 90]);
        assert_eq!(&events[5..10], &[0x83, 0x60, 0x80, 60, 0]);
        assert_eq!(&events[10..14], &[0x00, 0x90, 62, 90]);
        assert_eq!(&events[14..19], &[0x81, 0x70, 0x80, 62, 0]);
    }

    #[test]
    fn no_notes_still_makes_a_valid_file() {
        let file = midi_file(&[], ALTO_SAX_PROGRAM);
        assert_eq!(&file[..4], b"MThd");
        assert_eq!(&file[file.len() - 4..], &[0x00, 0xFF, 0x2F, 0x00]);
    }
}
