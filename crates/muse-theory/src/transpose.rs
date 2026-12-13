//! Writing music for a transposing instrument: the instrument-key selector.
//!
//! A transposing instrument reads a different note from the one that sounds. An alto saxophone
//! playing a written C sounds the E♭ below it, so music that sounds in E♭ major is written for
//! the alto in C major. "Sounding" pitch here is the same thing as concert pitch.

use std::fmt;
use std::str::FromStr;

use crate::chord::{spell_root, Chord};
use crate::error::ParseError;
use crate::interval::Interval;
use crate::key::Key;
use crate::pitch::{NoteName, Pitch};

/// The instruments a score can be written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Instrument {
    /// Piano and anything else that reads what it sounds.
    Concert,
    /// Alto saxophone in E♭: written a major sixth above what sounds.
    AltoSax,
    /// Tenor saxophone in B♭: written a major ninth above what sounds.
    TenorSax,
    /// Soprano saxophone, trumpet and clarinet in B♭: written a major second above what sounds.
    BFlat,
    /// Baritone saxophone in E♭: written an octave and a major sixth above what sounds.
    BaritoneSax,
}

impl Instrument {
    /// Every instrument, in the order the selector shows them.
    pub const ALL: [Instrument; 5] = [
        Instrument::Concert,
        Instrument::AltoSax,
        Instrument::TenorSax,
        Instrument::BFlat,
        Instrument::BaritoneSax,
    ];

    /// How far above the sounding note the written note is.
    pub fn written_above_sounding(self) -> Interval {
        match self {
            Instrument::Concert => Interval::UNISON,
            Instrument::AltoSax => Interval::MAJOR_SIXTH,
            Instrument::TenorSax => Interval::MAJOR_NINTH,
            Instrument::BFlat => Interval::MAJOR_SECOND,
            Instrument::BaritoneSax => Interval::MAJOR_THIRTEENTH,
        }
    }

    /// The note to write so that the given note sounds.
    ///
    /// This spells by interval alone. For notes in a piece of music, transpose the key with
    /// [`Instrument::written_key`] and spell in that key, so that the accidentals agree with
    /// the key signature.
    pub fn written_note(self, sounding: NoteName) -> NoteName {
        sounding.up(self.written_above_sounding()).without_doubles()
    }

    /// The note that sounds when the given note is read.
    pub fn sounding_note(self, written: NoteName) -> NoteName {
        written
            .down(self.written_above_sounding())
            .without_doubles()
    }

    /// The key on the staff for a pitch to sound, if it is on the keyboard.
    pub fn written_pitch(self, sounding: Pitch) -> Option<Pitch> {
        sounding.transposed(self.written_above_sounding().semitones())
    }

    /// The pitch that sounds when the given pitch is read, if it is on the keyboard.
    pub fn sounding_pitch(self, written: Pitch) -> Option<Pitch> {
        written.transposed(-self.written_above_sounding().semitones())
    }

    /// The key to write in for music that sounds in the given key. Where two names are
    /// possible the one with fewer sharps or flats is used.
    pub fn written_key(self, sounding: &Key) -> Key {
        convert_key(sounding, Instrument::Concert, self)
    }

    /// The key that sounds when music written in the given key is played.
    pub fn sounding_key(self, written: &Key) -> Key {
        convert_key(written, self, Instrument::Concert)
    }

    /// The chord symbol to write for a chord that sounds. Pass the written key, when there is
    /// one, so the root is spelled to match it.
    pub fn written_chord(self, sounding: &Chord, written_key: Option<&Key>) -> Chord {
        convert_chord(sounding, Instrument::Concert, self, written_key)
    }

    /// The chord that sounds for a written chord symbol. Pass the sounding key, when there is
    /// one, so the root is spelled to match it.
    pub fn sounding_chord(self, written: &Chord, sounding_key: Option<&Key>) -> Chord {
        convert_chord(written, self, Instrument::Concert, sounding_key)
    }
}

impl fmt::Display for Instrument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Instrument::Concert => "concert pitch",
            Instrument::AltoSax => "alto saxophone (E♭)",
            Instrument::TenorSax => "tenor saxophone (B♭)",
            Instrument::BFlat => "B♭ instruments",
            Instrument::BaritoneSax => "baritone saxophone (E♭)",
        };
        f.write_str(name)
    }
}

impl FromStr for Instrument {
    type Err = ParseError;

    /// Reads names such as `concert`, `piano`, `alto`, `Eb`, `tenor`, `bflat`, `Bb`,
    /// `trumpet`, `baritone` and `bari`.
    fn from_str(text: &str) -> Result<Instrument, ParseError> {
        let simplified: String = text
            .to_lowercase()
            .replace('♭', "b")
            .chars()
            .filter(|character| character.is_alphanumeric())
            .collect();
        let instrument = match simplified.as_str() {
            "concert" | "concertpitch" | "c" | "piano" => Instrument::Concert,
            "alto" | "altosax" | "altosaxophone" | "eb" | "eflat" => Instrument::AltoSax,
            "tenor" | "tenorsax" | "tenorsaxophone" => Instrument::TenorSax,
            "bb" | "bflat" | "trumpet" | "clarinet" | "soprano" | "sopranosax"
            | "sopranosaxophone" => Instrument::BFlat,
            "baritone" | "bari" | "baritonesax" | "barisax" | "baritonesaxophone" => {
                Instrument::BaritoneSax
            }
            _ => return Err(ParseError::Instrument(text.to_string())),
        };
        Ok(instrument)
    }
}

/// How far to move written music when changing the instrument it is written for.
#[derive(Debug, Clone, Copy)]
struct Shift {
    steps: i32,
    semitones: i32,
}

impl Shift {
    fn between(from: Instrument, to: Instrument) -> Shift {
        let from = from.written_above_sounding();
        let to = to.written_above_sounding();
        Shift {
            steps: to.steps() - from.steps(),
            semitones: to.semitones() - from.semitones(),
        }
    }
}

/// Rewrites a key from one instrument's part to another's, preferring the name with fewer
/// sharps or flats.
///
/// ```
/// use muse_theory::{convert_key, Instrument, Key};
///
/// let sounding: Key = "Eb".parse().unwrap();
/// let for_alto = convert_key(&sounding, Instrument::Concert, Instrument::AltoSax);
/// assert_eq!(for_alto.to_string(), "C major");
/// ```
pub fn convert_key(key: &Key, from: Instrument, to: Instrument) -> Key {
    let shift = Shift::between(from, to);
    let tonic = key.tonic().shifted(shift.steps, shift.semitones);
    Key::new(tonic, key.mode()).simplest()
}

/// Rewrites a chord symbol from one instrument's part to another's.
///
/// `key` is the key of the destination part, if known; the root is then spelled to match it.
/// Without a key, the root takes whichever everyday name gives the chord fewer accidentals.
pub fn convert_chord(chord: &Chord, from: Instrument, to: Instrument, key: Option<&Key>) -> Chord {
    let shift = Shift::between(from, to);
    let quality = chord.quality();

    let root_class = chord.root().pitch_class().transposed(shift.semitones);
    let moved = Chord::new(spell_root(root_class, quality, key), quality);

    let Some(bass) = chord.bass() else {
        return moved;
    };
    let bass_class = bass.pitch_class().transposed(shift.semitones);
    let chord_tone = moved
        .tones()
        .into_iter()
        .find(|tone| tone.note.pitch_class() == bass_class)
        .map(|tone| tone.note);
    let bass_name = match (chord_tone, key) {
        // A bass note that belongs to the chord is spelled the way the chord spells it.
        (Some(name), _) => name,
        (None, Some(key)) if key.contains(bass_class) => key.spell(bass_class),
        (None, _) => bass.shifted(shift.steps, shift.semitones).simplified(),
    };
    moved.with_bass(bass_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        text.parse().unwrap()
    }

    fn chord(text: &str) -> Chord {
        text.parse().unwrap()
    }

    fn note(text: &str) -> NoteName {
        text.parse().unwrap()
    }

    fn written_chords(instrument: Instrument, symbols: &[&str], written_key: &Key) -> Vec<String> {
        symbols
            .iter()
            .map(|symbol| {
                instrument
                    .written_chord(&chord(symbol), Some(written_key))
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn a_tune_sounding_in_e_flat_for_every_instrument() {
        let sounding = key("Eb");
        let expected = [
            (Instrument::Concert, "E♭ major"),
            (Instrument::AltoSax, "C major"),
            (Instrument::TenorSax, "F major"),
            (Instrument::BFlat, "F major"),
            (Instrument::BaritoneSax, "C major"),
        ];
        for (instrument, written) in expected {
            assert_eq!(
                instrument.written_key(&sounding).to_string(),
                written,
                "{instrument}"
            );
        }
    }

    #[test]
    fn chords_move_with_the_key() {
        let progression = ["Ebmaj7", "Cm7", "Fm7", "Bb7"];
        let sounding = key("Eb");

        let alto_key = Instrument::AltoSax.written_key(&sounding);
        assert_eq!(
            written_chords(Instrument::AltoSax, &progression, &alto_key),
            ["Cmaj7", "Am7", "Dm7", "G7"]
        );

        let b_flat_key = Instrument::BFlat.written_key(&sounding);
        assert_eq!(
            written_chords(Instrument::BFlat, &progression, &b_flat_key),
            ["Fmaj7", "Dm7", "Gm7", "C7"]
        );

        let tenor_key = Instrument::TenorSax.written_key(&sounding);
        assert_eq!(
            written_chords(Instrument::TenorSax, &progression, &tenor_key),
            ["Fmaj7", "Dm7", "Gm7", "C7"]
        );

        let baritone_key = Instrument::BaritoneSax.written_key(&sounding);
        assert_eq!(
            written_chords(Instrument::BaritoneSax, &progression, &baritone_key),
            ["Cmaj7", "Am7", "Dm7", "G7"]
        );

        assert_eq!(
            written_chords(Instrument::Concert, &progression, &sounding),
            ["E♭maj7", "Cm7", "Fm7", "B♭7"]
        );
    }

    #[test]
    fn written_and_sounding_undo_each_other() {
        // The names may come back respelled (F♯ major returns as G♭ major), so compare what
        // sounds rather than how it is written.
        for instrument in Instrument::ALL {
            for name in ["C", "Eb", "F#", "Bb", "A", "Db", "G"] {
                let sounding_key = key(name);
                let written_key = instrument.written_key(&sounding_key);
                let back = instrument.sounding_key(&written_key);
                assert_eq!(
                    back.tonic().pitch_class(),
                    sounding_key.tonic().pitch_class(),
                    "{instrument} in {name}"
                );
                assert_eq!(back.mode(), sounding_key.mode());

                let sounding_chord = chord(&format!("{name}m7"));
                let written_chord = instrument.written_chord(&sounding_chord, None);
                let back = instrument.sounding_chord(&written_chord, None);
                assert_eq!(
                    back.pitch_classes(),
                    sounding_chord.pitch_classes(),
                    "{instrument} {name}m7"
                );
            }
        }
    }

    #[test]
    fn plain_keys_come_back_under_the_same_name() {
        for instrument in Instrument::ALL {
            for name in ["C", "Eb", "Bb", "A", "G", "F", "D", "Am", "Cm"] {
                let sounding_key = key(name);
                let written_key = instrument.written_key(&sounding_key);
                assert_eq!(instrument.sounding_key(&written_key), sounding_key);
            }
        }
    }

    #[test]
    fn spelling_follows_the_new_key() {
        // C major up a major second is D major, with F♯ and C♯ rather than G♭ and D♭.
        let written = Instrument::BFlat.written_key(&key("C"));
        assert_eq!(written, key("D"));
        let scale: Vec<String> = written.scale().iter().map(NoteName::to_string).collect();
        assert_eq!(scale, ["D", "E", "F♯", "G", "A", "B", "C♯"]);
        assert_eq!(
            Instrument::BFlat
                .written_chord(&chord("Em7"), Some(&written))
                .to_string(),
            "F♯m7"
        );
    }

    #[test]
    fn awkward_keys_take_their_simpler_name() {
        // B major up a major sixth would be G♯ major, with eight sharps.
        assert_eq!(Instrument::AltoSax.written_key(&key("B")), key("Ab"));
        assert_eq!(Instrument::AltoSax.written_key(&key("F#")), key("Eb"));
        assert_eq!(Instrument::BFlat.written_key(&key("B")), key("Db"));
        assert_eq!(Instrument::AltoSax.written_key(&key("Cm")), key("Am"));
    }

    #[test]
    fn notes_and_pitches_move_by_the_instrument_s_interval() {
        assert_eq!(Instrument::AltoSax.written_note(note("Eb")), note("C"));
        assert_eq!(Instrument::AltoSax.sounding_note(note("C")), note("Eb"));
        assert_eq!(Instrument::BFlat.written_note(note("Bb")), note("C"));
        assert_eq!(Instrument::TenorSax.written_note(note("Bb")), note("C"));
        assert_eq!(Instrument::Concert.written_note(note("F#")), note("F#"));

        let middle_c = Pitch::new(60).unwrap();
        let written = |instrument: Instrument| instrument.written_pitch(middle_c).unwrap().midi();
        assert_eq!(written(Instrument::Concert), 60);
        assert_eq!(written(Instrument::AltoSax), 69);
        assert_eq!(written(Instrument::TenorSax), 74);
        assert_eq!(written(Instrument::BFlat), 62);
        assert_eq!(written(Instrument::BaritoneSax), 81);
        for instrument in Instrument::ALL {
            let there = instrument.written_pitch(middle_c).unwrap();
            assert_eq!(instrument.sounding_pitch(there), Some(middle_c));
        }
    }

    #[test]
    fn slash_chords_keep_their_bass() {
        assert_eq!(
            Instrument::AltoSax
                .written_chord(&chord("Eb/G"), None)
                .to_string(),
            "C/E"
        );
        assert_eq!(
            Instrument::AltoSax
                .written_chord(&chord("Bbm7/Db"), None)
                .to_string(),
            "Gm7/B♭"
        );
        // A bass note from outside the chord is transposed too.
        assert_eq!(
            Instrument::BFlat
                .written_chord(&chord("C/D"), None)
                .to_string(),
            "D/E"
        );
    }

    #[test]
    fn converts_directly_between_two_transposing_instruments() {
        // An alto part in C major is a B♭ part in F major.
        assert_eq!(
            convert_key(&key("C"), Instrument::AltoSax, Instrument::BFlat),
            key("F")
        );
        assert_eq!(
            convert_chord(&chord("G7"), Instrument::AltoSax, Instrument::BFlat, None).to_string(),
            "C7"
        );
    }

    #[test]
    fn roots_without_a_key_take_the_plainer_name() {
        assert_eq!(
            Instrument::AltoSax
                .written_chord(&chord("F#7"), None)
                .to_string(),
            "E♭7"
        );
        assert_eq!(
            Instrument::AltoSax
                .written_chord(&chord("Em7"), None)
                .to_string(),
            "C♯m7"
        );
    }

    #[test]
    fn instrument_names_parse() {
        let expected = [
            ("concert", Instrument::Concert),
            ("Piano", Instrument::Concert),
            ("alto", Instrument::AltoSax),
            ("Eb", Instrument::AltoSax),
            ("alto-sax", Instrument::AltoSax),
            ("tenor", Instrument::TenorSax),
            ("bflat", Instrument::BFlat),
            ("B♭", Instrument::BFlat),
            ("trumpet", Instrument::BFlat),
            ("bari", Instrument::BaritoneSax),
            ("baritone sax", Instrument::BaritoneSax),
        ];
        for (text, instrument) in expected {
            assert_eq!(text.parse::<Instrument>(), Ok(instrument), "{text}");
        }
        assert!("kazoo".parse::<Instrument>().is_err());
    }
}
