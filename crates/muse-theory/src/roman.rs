//! Roman-numeral analysis: naming a chord by its place in a key.

use crate::chord::{Chord, Family, Quality};
use crate::key::{Key, Mode};

/// The roman numeral of a chord in a key, in the style used on jazz lead sheets.
///
/// Numerals are measured from the major scale in both major and minor keys, so the chord on the
/// lowered third is always `♭III`. Minor, half-diminished and diminished chords are lower
/// case. A dominant chord from outside the key that leads to a scale chord is named as a
/// secondary dominant, for example `V7/ii`. A slash bass is ignored.
///
/// ```
/// use muse_theory::{roman_numeral, Chord, Key};
///
/// let key: Key = "C".parse().unwrap();
/// let numeral = |symbol: &str| roman_numeral(&symbol.parse::<Chord>().unwrap(), &key);
/// assert_eq!(numeral("Dm7"), "ii7");
/// assert_eq!(numeral("G7"), "V7");
/// assert_eq!(numeral("A7"), "V7/ii");
/// assert_eq!(numeral("Db7"), "♭II7");
/// ```
pub fn roman_numeral(chord: &Chord, key: &Key) -> String {
    let tonic = key.tonic().pitch_class();
    let offset = tonic.semitones_up_to(chord.root().pitch_class());
    let quality = chord.quality();

    let is_dominant = quality.family() == Family::Dominant;
    let primary_dominant = offset == 7;
    if is_dominant && !primary_dominant && !is_diatonic(chord, key) {
        if let Some(target) = secondary_target(offset, key) {
            return format!("V{}/{}", quality.suffix(), target);
        }
    }
    plain_numeral(offset, quality)
}

/// Whether every tone of the chord is in the key's scale.
fn is_diatonic(chord: &Chord, key: &Key) -> bool {
    chord
        .pitch_classes()
        .into_iter()
        .all(|pitch_class| key.contains(pitch_class))
}

/// For a dominant chord a given number of semitones above the tonic, the numeral of the scale
/// chord a fifth below it, if there is one it can lead to.
fn secondary_target(offset: u8, key: &Key) -> Option<&'static str> {
    let target_offset = (offset + 5) % 12;
    let target = key
        .tonic()
        .pitch_class()
        .transposed(i32::from(target_offset));
    let degree = key.degree_of(target)?;
    // Diminished chords are not tonicised, so they have no secondary dominant.
    let numerals: [Option<&'static str>; 7] = match key.mode() {
        Mode::Major => [
            None,
            Some("ii"),
            Some("iii"),
            Some("IV"),
            Some("V"),
            Some("vi"),
            None,
        ],
        Mode::Minor => [
            None,
            None,
            Some("♭III"),
            Some("iv"),
            Some("V"),
            Some("♭VI"),
            Some("♭VII"),
        ],
    };
    numerals[usize::from(degree - 1)]
}

/// The numeral for a root a number of semitones above the tonic, with the quality attached.
fn plain_numeral(offset: u8, quality: Quality) -> String {
    let family = quality.family();
    let diminished = matches!(family, Family::Diminished | Family::HalfDiminished);
    let base = match offset {
        0 => "I",
        // Diminished chords on the black keys are passing chords that push upwards, so they
        // are named as raised degrees.
        1 if diminished => "♯I",
        1 => "♭II",
        2 => "II",
        3 => "♭III",
        4 => "III",
        5 => "IV",
        6 if matches!(family, Family::Dominant | Family::Major) => "♭V",
        6 => "♯IV",
        7 => "V",
        8 if diminished => "♯V",
        8 => "♭VI",
        9 => "VI",
        10 => "♭VII",
        _ => "VII",
    };
    let lower_case = matches!(
        family,
        Family::Minor | Family::Diminished | Family::HalfDiminished
    );
    let numeral = if lower_case {
        base.to_lowercase()
    } else {
        base.to_string()
    };
    format!("{numeral}{}", numeral_suffix(quality))
}

/// What follows the numeral. Lower case already says "minor", so the `m` is dropped.
fn numeral_suffix(quality: Quality) -> String {
    match quality {
        Quality::Diminished => "°".to_string(),
        Quality::Diminished7 => "°7".to_string(),
        Quality::HalfDiminished7 => "ø7".to_string(),
        Quality::Augmented => "+".to_string(),
        Quality::MinorMajor7 => "(maj7)".to_string(),
        Quality::MinorAdd9 => "(add9)".to_string(),
        other if other.family() == Family::Minor => other.suffix().replacen('m', "", 1),
        other => other.suffix().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numeral(symbol: &str, key: &str) -> String {
        let chord: Chord = symbol.parse().unwrap();
        let key: Key = key.parse().unwrap();
        roman_numeral(&chord, &key)
    }

    #[test]
    fn diatonic_sevenths_in_a_major_key() {
        let key: Key = "Eb".parse().unwrap();
        let numerals: Vec<String> = key
            .diatonic_sevenths()
            .iter()
            .map(|chord| roman_numeral(chord, &key))
            .collect();
        assert_eq!(
            numerals,
            ["Imaj7", "ii7", "iii7", "IVmaj7", "V7", "vi7", "viiø7"]
        );
    }

    #[test]
    fn diatonic_sevenths_in_a_minor_key() {
        let key: Key = "Cm".parse().unwrap();
        let numerals: Vec<String> = key
            .diatonic_sevenths()
            .iter()
            .map(|chord| roman_numeral(chord, &key))
            .collect();
        assert_eq!(
            numerals,
            ["i7", "iiø7", "♭IIImaj7", "iv7", "V7", "♭VImaj7", "♭VII7"]
        );
    }

    #[test]
    fn triads_and_other_qualities() {
        assert_eq!(numeral("C", "C"), "I");
        assert_eq!(numeral("Dm", "C"), "ii");
        assert_eq!(numeral("Bdim", "C"), "vii°");
        assert_eq!(numeral("C6", "C"), "I6");
        assert_eq!(numeral("Dm9", "C"), "ii9");
        assert_eq!(numeral("G13", "C"), "V13");
        assert_eq!(numeral("G7sus4", "C"), "V7sus4");
        assert_eq!(numeral("G7b9", "C"), "V7♭9");
        assert_eq!(numeral("CmMaj7", "Cm"), "i(maj7)");
        assert_eq!(numeral("Dm6", "C"), "ii6");
        assert_eq!(numeral("Eaug", "C"), "III+");
    }

    #[test]
    fn secondary_dominants_are_named_by_their_target() {
        assert_eq!(numeral("A7", "C"), "V7/ii");
        assert_eq!(numeral("B7", "C"), "V7/iii");
        assert_eq!(numeral("C7", "C"), "V7/IV");
        assert_eq!(numeral("D7", "C"), "V7/V");
        assert_eq!(numeral("E7", "C"), "V7/vi");
        assert_eq!(numeral("A7b9", "C"), "V7♭9/ii");
        assert_eq!(numeral("C7", "Eb"), "V7/ii");
        assert_eq!(numeral("C7", "Cm"), "V7/iv");
        assert_eq!(numeral("D7", "Cm"), "V7/V");
    }

    #[test]
    fn other_chromatic_chords_keep_plain_numerals() {
        assert_eq!(numeral("Db7", "C"), "♭II7");
        assert_eq!(numeral("Bb7", "C"), "♭VII7");
        assert_eq!(numeral("F7", "C"), "IV7");
        assert_eq!(numeral("Abmaj7", "C"), "♭VImaj7");
        assert_eq!(numeral("Fm7", "C"), "iv7");
        assert_eq!(numeral("Ebmaj7", "C"), "♭IIImaj7");
        assert_eq!(numeral("E7", "Eb"), "♭II7");
        assert_eq!(numeral("Gb7", "C"), "♭V7");
        assert_eq!(numeral("F#m7b5", "C"), "♯ivø7");
    }

    #[test]
    fn passing_diminished_chords_are_raised_degrees() {
        assert_eq!(numeral("C#dim7", "C"), "♯i°7");
        assert_eq!(numeral("F#dim7", "C"), "♯iv°7");
        assert_eq!(numeral("G#dim7", "C"), "♯v°7");
        assert_eq!(numeral("Ebdim7", "C"), "♭iii°7");
    }

    #[test]
    fn the_dominant_of_a_minor_key_is_plain_v() {
        assert_eq!(numeral("G7", "Cm"), "V7");
        assert_eq!(numeral("Bb7", "Cm"), "♭VII7");
        assert_eq!(numeral("G7b9", "Cm"), "V7♭9");
    }

    #[test]
    fn the_slash_bass_does_not_change_the_numeral() {
        assert_eq!(numeral("C/E", "C"), "I");
        assert_eq!(numeral("Dm7/G", "C"), "ii7");
    }
}
