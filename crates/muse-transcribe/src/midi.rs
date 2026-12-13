//! Writing detected notes as a standard MIDI file.
//!
//! The file has one track at a fixed 120 beats a minute, with each note placed at its real
//! time. It is for listening to what was detected, in any player or notation program, not for
//! reading: no beat has been worked out, so the bar lines a program shows mean nothing.

use crate::notes::DetectedNote;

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

    // (tick, is a note-on, key, velocity). Note-offs sort before note-ons at the same tick.
    let mut events: Vec<(u64, bool, u8, u8)> = Vec::with_capacity(notes.len() * 2);
    for note in notes {
        let on = (note.start.max(0.0) * TICKS_PER_SECOND).round() as u64;
        let off = ((note.end.max(0.0) * TICKS_PER_SECOND).round() as u64).max(on + 1);
        // Two velocity steps for each decibel below the loudest note.
        let velocity = (100.0 + 2.0 * (note.level_db - loudest)).clamp(30.0, 100.0) as u8;
        events.push((on, true, note.pitch.midi(), velocity));
        events.push((off, false, note.pitch.midi(), 0));
    }
    events.sort_by_key(|&(tick, is_on, _, _)| (tick, is_on));

    let mut track: Vec<u8> = Vec::new();
    // Tempo: 500,000 microseconds per quarter note.
    track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]);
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
    fn no_notes_still_makes_a_valid_file() {
        let file = midi_file(&[], ALTO_SAX_PROGRAM);
        assert_eq!(&file[..4], b"MThd");
        assert_eq!(&file[file.len() - 4..], &[0x00, 0xFF, 0x2F, 0x00]);
    }
}
