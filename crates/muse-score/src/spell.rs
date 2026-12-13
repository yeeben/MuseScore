//! Choosing how a note is written: is that black key F♯ or G♭?
//!
//! A pitch is only a key on the piano; a score needs a letter, an accidental and an octave.
//!
//! - A note of the key's scale takes its scale spelling: A♭ in E♭ major, G♯ in E major.
//! - In a minor key, the raised sixth and seventh notes are also written on their own scale
//!   letters (B♮ in C minor, E♯ in F♯ minor), since minor-key melodies use them all the time.
//! - Any other black key is written with a sharp when the melody goes on upwards and with a
//!   flat when it goes on downwards, which is the direction such notes usually resolve in.
//!   With nothing to go on, it is written the way it most often appears in the key.

use std::cmp::Ordering;

use muse_theory::{Accidental, Key, Mode, NoteName, Pitch};

/// The name to write a pitch with in a key. `next` says whether the melody's next different
/// note is higher (`Greater`), lower (`Less`) or absent (`Equal`).
pub(crate) fn spell(key: &Key, pitch: Pitch, next: Ordering) -> NoteName {
    let pitch_class = pitch.pitch_class();
    if let Some(note) = key
        .scale()
        .into_iter()
        .find(|note| note.pitch_class() == pitch_class)
    {
        return note;
    }
    if key.mode() == Mode::Minor {
        // The raised sixth and seventh: nine and eleven semitones above the tonic.
        for (steps, semitones) in [(5, 9), (6, 11)] {
            let raised = key.tonic().shifted(steps, semitones);
            let on_its_letter = raised.letter == key.tonic().letter.stepped(steps);
            let plain = !matches!(
                raised.accidental,
                Accidental::DoubleFlat | Accidental::DoubleSharp
            );
            if raised.pitch_class() == pitch_class && on_its_letter && plain {
                return raised;
            }
        }
    }

    let sharp = pitch_class.sharp_name();
    let flat = pitch_class.flat_name();
    match next {
        Ordering::Greater => sharp,
        Ordering::Less => flat,
        Ordering::Equal => {
            let usual = key.spell(pitch_class);
            if usual == sharp || usual == flat {
                usual
            } else if key.signature() > 0 {
                sharp
            } else {
                flat
            }
        }
    }
}

/// The octave number a pitch is written in under a name, where middle C starts octave 4.
///
/// The octave belongs to the letter: C♭4 is written in octave 4 although it sounds as B3.
pub(crate) fn octave_of(pitch: Pitch, name: NoteName) -> i32 {
    let natural = i32::from(pitch.midi()) - i32::from(name.accidental.semitones());
    natural.div_euclid(12) - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        text.parse().unwrap()
    }

    fn spelled(key_name: &str, midi: i32, next: Ordering) -> String {
        let pitch = Pitch::new(midi).unwrap();
        let name = spell(&key(key_name), pitch, next);
        format!("{name}{}", octave_of(pitch, name))
    }

    #[test]
    fn scale_notes_follow_the_key() {
        assert_eq!(spelled("Eb", 68, Ordering::Greater), "A♭4");
        assert_eq!(spelled("E", 68, Ordering::Less), "G♯4");
        assert_eq!(spelled("C", 60, Ordering::Equal), "C4");
        // C♭ in G♭ major is written in the octave of its letter.
        assert_eq!(spelled("Gb", 59, Ordering::Equal), "C♭4");
    }

    #[test]
    fn other_black_keys_follow_the_melody() {
        // In C major the key between F and G.
        assert_eq!(spelled("C", 66, Ordering::Greater), "F♯4");
        assert_eq!(spelled("C", 66, Ordering::Less), "G♭4");
        assert_eq!(spelled("C", 66, Ordering::Equal), "F♯4");
        // And the one between A and B, which is usually a B♭ there.
        assert_eq!(spelled("C", 70, Ordering::Greater), "A♯4");
        assert_eq!(spelled("C", 70, Ordering::Equal), "B♭4");
    }

    #[test]
    fn white_keys_outside_the_key_are_naturals() {
        assert_eq!(spelled("Eb", 64, Ordering::Greater), "E4");
        assert_eq!(spelled("Eb", 69, Ordering::Less), "A4");
    }

    #[test]
    fn minor_keys_keep_their_raised_notes_on_the_scale_letters() {
        assert_eq!(spelled("C minor", 71, Ordering::Less), "B4");
        assert_eq!(spelled("C minor", 69, Ordering::Less), "A4");
        // E♯, not F, whichever way the melody goes.
        assert_eq!(spelled("F# minor", 65, Ordering::Less), "E♯4");
        assert_eq!(spelled("F# minor", 63, Ordering::Less), "D♯4");
    }
}
