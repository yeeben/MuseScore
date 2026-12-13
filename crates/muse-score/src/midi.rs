//! Writing a score as a standard MIDI file, and reading its melody back out of the bars.
//!
//! The file is the score as written: every note on its beat, at the score's tempo, with its
//! time signature, at sounding pitch. Swung eighth notes are written evenly, as they are on
//! the page, so a notation program opening the file shows the same rhythm.

use crate::model::{ItemKind, MelodyNote, Score};
use crate::values::TICKS_PER_BEAT;

/// MIDI ticks in a quarter note.
const MIDI_TICKS_PER_BEAT: u16 = 480;

impl Score {
    /// The melody as it sounds: one entry for each note, with tied values joined again.
    /// Ticks count from the start of bar 1.
    pub fn melody(&self) -> Vec<MelodyNote> {
        let bar_ticks = self.beats_per_bar() * TICKS_PER_BEAT;
        let mut notes: Vec<MelodyNote> = Vec::new();
        for (bar, index) in self.bars().iter().zip(0u32..) {
            for item in &bar.items {
                let ItemKind::Note {
                    pitch,
                    tied_from_previous,
                    ..
                } = item.kind
                else {
                    continue;
                };
                match notes.last_mut() {
                    Some(last) if tied_from_previous && last.pitch == pitch => {
                        last.ticks += item.ticks;
                    }
                    _ => notes.push(MelodyNote {
                        tick: index * bar_ticks + item.tick,
                        ticks: item.ticks,
                        pitch,
                    }),
                }
            }
        }
        notes
    }

    /// The score as the bytes of a MIDI file with one track, played by the given General
    /// MIDI program (0 is a piano, 65 an alto saxophone).
    pub fn to_midi(&self, program: u8) -> Vec<u8> {
        let scale = u64::from(MIDI_TICKS_PER_BEAT) / u64::from(TICKS_PER_BEAT);
        // (tick, is a note-on, key). Note-offs sort before note-ons at the same tick.
        let mut events: Vec<(u64, bool, u8)> = Vec::new();
        for note in self.melody() {
            events.push((u64::from(note.tick) * scale, true, note.pitch.midi()));
            events.push((
                u64::from(note.tick + note.ticks) * scale,
                false,
                note.pitch.midi(),
            ));
        }
        events.sort_by_key(|&(tick, is_on, _)| (tick, is_on));

        let mut track: Vec<u8> = Vec::new();
        let tempo = self.tempo_bpm().clamp(4.0, 960.0);
        let microseconds = (60_000_000.0 / tempo).round() as u32;
        track.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03]);
        track.extend_from_slice(&microseconds.to_be_bytes()[1..]);
        // Time signature: so many quarter notes (2 to the power 2) in a bar.
        let beats = self.beats_per_bar().min(255) as u8;
        track.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, beats, 2, 24, 8]);
        track.extend_from_slice(&[0x00, 0xC0, program & 0x7F]);
        let mut now = 0u64;
        for (tick, is_on, key) in events {
            write_length(&mut track, tick - now);
            now = tick;
            let (status, velocity) = if is_on { (0x90, 90) } else { (0x80, 0) };
            track.extend_from_slice(&[status, key & 0x7F, velocity]);
        }
        track.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

        let mut file = Vec::with_capacity(track.len() + 22);
        file.extend_from_slice(b"MThd");
        file.extend_from_slice(&6u32.to_be_bytes());
        file.extend_from_slice(&0u16.to_be_bytes());
        file.extend_from_slice(&1u16.to_be_bytes());
        file.extend_from_slice(&MIDI_TICKS_PER_BEAT.to_be_bytes());
        file.extend_from_slice(b"MTrk");
        file.extend_from_slice(&(track.len() as u32).to_be_bytes());
        file.extend_from_slice(&track);
        file
    }
}

/// Writes a number in MIDI's variable-length form: seven bits a byte, the high bit set on
/// all but the last.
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
    use crate::model::ScoreSettings;
    use muse_theory::Pitch;

    fn note(tick: u32, ticks: u32, midi: i32) -> MelodyNote {
        MelodyNote {
            tick,
            ticks,
            pitch: Pitch::new(midi).unwrap(),
        }
    }

    #[test]
    fn the_melody_comes_back_out_with_ties_joined() {
        // A note held over the bar line, a note split at a beat, and a repeated pitch.
        let melody = [
            note(12, 12, 63),
            note(42, 18, 67),
            note(60, 15, 70),
            note(84, 6, 70),
            note(90, 6, 70),
        ];
        let score = Score::from_melody(&melody, &ScoreSettings::default());
        assert_eq!(score.melody(), melody);
    }

    #[test]
    fn the_midi_file_has_the_tempo_the_bar_length_and_every_note() {
        let settings = ScoreSettings {
            tempo_bpm: 150.0,
            beats_per_bar: 3,
            ..ScoreSettings::default()
        };
        // A quarter note on beat 2, then an eighth note.
        let score = Score::from_melody(&[note(12, 12, 60), note(24, 6, 62)], &settings);
        let file = score.to_midi(65);
        assert_eq!(&file[..4], b"MThd");
        assert_eq!(&file[8..14], &[0, 0, 0, 1, 0x01, 0xE0]);
        let track = &file[22..];
        // 400,000 microseconds a beat, three quarter notes to the bar, alto saxophone.
        assert_eq!(&track[..7], &[0x00, 0xFF, 0x51, 0x03, 0x06, 0x1A, 0x80]);
        assert_eq!(&track[7..15], &[0x00, 0xFF, 0x58, 0x04, 3, 2, 24, 8]);
        assert_eq!(&track[15..18], &[0x00, 0xC0, 65]);
        let events = &track[18..];
        assert_eq!(&events[..5], &[0x83, 0x60, 0x90, 60, 90]);
        assert_eq!(&events[5..10], &[0x83, 0x60, 0x80, 60, 0]);
        assert_eq!(&events[10..14], &[0x00, 0x90, 62, 90]);
        assert_eq!(&events[14..19], &[0x81, 0x70, 0x80, 62, 0]);
        assert_eq!(&events[19..], &[0x00, 0xFF, 0x2F, 0x00]);
    }

    #[test]
    fn an_empty_score_is_still_a_valid_file() {
        let file = Score::from_melody(&[], &ScoreSettings::default()).to_midi(0);
        assert_eq!(&file[..4], b"MThd");
        assert_eq!(&file[file.len() - 4..], &[0x00, 0xFF, 0x2F, 0x00]);
    }
}
