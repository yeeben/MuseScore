//! Named intervals such as a major sixth, and moving notes by them.

use std::fmt;

use crate::pitch::NoteName;

/// The quality part of an interval's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntervalQuality {
    /// A semitone smaller than minor or perfect.
    Diminished,
    /// The smaller form of a second, third, sixth or seventh.
    Minor,
    /// Unisons, fourths, fifths and octaves in their plain form.
    Perfect,
    /// The larger form of a second, third, sixth or seventh.
    Major,
    /// A semitone larger than major or perfect.
    Augmented,
}

/// An interval named by quality and number, for example a major sixth.
///
/// The number counts letters, starting from 1 for a unison, so it fixes how the upper note is
/// spelled; the quality then fixes the size in semitones.
///
/// ```
/// use muse_theory::{Interval, NoteName};
///
/// let e_flat: NoteName = "Eb".parse().unwrap();
/// assert_eq!(e_flat.up(Interval::MAJOR_SIXTH).to_string(), "C");
/// assert_eq!(Interval::MAJOR_SIXTH.semitones(), 9);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Interval {
    quality: IntervalQuality,
    number: u8,
}

impl Interval {
    /// The same note.
    pub const UNISON: Interval = Interval::named(IntervalQuality::Perfect, 1);
    /// One semitone, spelled on the next letter.
    pub const MINOR_SECOND: Interval = Interval::named(IntervalQuality::Minor, 2);
    /// Two semitones.
    pub const MAJOR_SECOND: Interval = Interval::named(IntervalQuality::Major, 2);
    /// Three semitones.
    pub const MINOR_THIRD: Interval = Interval::named(IntervalQuality::Minor, 3);
    /// Four semitones.
    pub const MAJOR_THIRD: Interval = Interval::named(IntervalQuality::Major, 3);
    /// Five semitones.
    pub const PERFECT_FOURTH: Interval = Interval::named(IntervalQuality::Perfect, 4);
    /// Six semitones, spelled as a fourth.
    pub const AUGMENTED_FOURTH: Interval = Interval::named(IntervalQuality::Augmented, 4);
    /// Six semitones, spelled as a fifth.
    pub const DIMINISHED_FIFTH: Interval = Interval::named(IntervalQuality::Diminished, 5);
    /// Seven semitones.
    pub const PERFECT_FIFTH: Interval = Interval::named(IntervalQuality::Perfect, 5);
    /// Eight semitones.
    pub const MINOR_SIXTH: Interval = Interval::named(IntervalQuality::Minor, 6);
    /// Nine semitones.
    pub const MAJOR_SIXTH: Interval = Interval::named(IntervalQuality::Major, 6);
    /// Ten semitones.
    pub const MINOR_SEVENTH: Interval = Interval::named(IntervalQuality::Minor, 7);
    /// Eleven semitones.
    pub const MAJOR_SEVENTH: Interval = Interval::named(IntervalQuality::Major, 7);
    /// Twelve semitones.
    pub const OCTAVE: Interval = Interval::named(IntervalQuality::Perfect, 8);
    /// An octave and a major second.
    pub const MAJOR_NINTH: Interval = Interval::named(IntervalQuality::Major, 9);
    /// An octave and a major sixth.
    pub const MAJOR_THIRTEENTH: Interval = Interval::named(IntervalQuality::Major, 13);

    const fn named(quality: IntervalQuality, number: u8) -> Interval {
        Interval { quality, number }
    }

    /// An interval from its quality and number, if the combination exists: there is no
    /// "perfect third" and no "major fifth".
    pub fn new(quality: IntervalQuality, number: u8) -> Option<Interval> {
        if number == 0 {
            return None;
        }
        let perfect_kind = Interval::is_perfect_kind(number);
        let exists = match quality {
            IntervalQuality::Perfect => perfect_kind,
            IntervalQuality::Major | IntervalQuality::Minor => !perfect_kind,
            IntervalQuality::Diminished | IntervalQuality::Augmented => true,
        };
        if exists {
            Some(Interval::named(quality, number))
        } else {
            None
        }
    }

    /// Unisons, fourths, fifths and their octave equivalents come in a "perfect" form; the
    /// others come in major and minor forms.
    fn is_perfect_kind(number: u8) -> bool {
        matches!((number - 1) % 7, 0 | 3 | 4)
    }

    /// The quality part of the name.
    pub fn quality(self) -> IntervalQuality {
        self.quality
    }

    /// The number part of the name: 1 for a unison, 6 for a sixth, 9 for a ninth.
    pub fn number(self) -> u8 {
        self.number
    }

    /// How many letters the upper note is above the lower one.
    pub fn steps(self) -> i32 {
        i32::from(self.number) - 1
    }

    /// The size of the interval in semitones.
    pub fn semitones(self) -> i32 {
        const MAJOR_SCALE: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
        let within_octave = usize::from((self.number - 1) % 7);
        let octaves = i32::from((self.number - 1) / 7);
        let adjustment = match self.quality {
            IntervalQuality::Perfect | IntervalQuality::Major => 0,
            IntervalQuality::Minor => -1,
            IntervalQuality::Augmented => 1,
            IntervalQuality::Diminished if Interval::is_perfect_kind(self.number) => -1,
            IntervalQuality::Diminished => -2,
        };
        MAJOR_SCALE[within_octave] + 12 * octaves + adjustment
    }
}

impl fmt::Display for Interval {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let quality = match self.quality {
            IntervalQuality::Diminished => "diminished",
            IntervalQuality::Minor => "minor",
            IntervalQuality::Perfect => "perfect",
            IntervalQuality::Major => "major",
            IntervalQuality::Augmented => "augmented",
        };
        match self.number {
            1 => write!(f, "{quality} unison"),
            2 => write!(f, "{quality} second"),
            3 => write!(f, "{quality} third"),
            4 => write!(f, "{quality} fourth"),
            5 => write!(f, "{quality} fifth"),
            6 => write!(f, "{quality} sixth"),
            7 => write!(f, "{quality} seventh"),
            8 => write!(f, "{quality} octave"),
            9 => write!(f, "{quality} ninth"),
            10 => write!(f, "{quality} tenth"),
            11 => write!(f, "{quality} eleventh"),
            12 => write!(f, "{quality} twelfth"),
            13 => write!(f, "{quality} thirteenth"),
            number => write!(f, "{quality} {number}th"),
        }
    }
}

impl NoteName {
    /// The note this interval above, spelled on the correct letter.
    pub fn up(self, interval: Interval) -> NoteName {
        self.shifted(interval.steps(), interval.semitones())
    }

    /// The note this interval below, spelled on the correct letter.
    pub fn down(self, interval: Interval) -> NoteName {
        self.shifted(-interval.steps(), -interval.semitones())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> NoteName {
        text.parse().unwrap()
    }

    #[test]
    fn sizes_in_semitones() {
        let expected = [
            (Interval::UNISON, 0),
            (Interval::MINOR_SECOND, 1),
            (Interval::MAJOR_SECOND, 2),
            (Interval::MINOR_THIRD, 3),
            (Interval::MAJOR_THIRD, 4),
            (Interval::PERFECT_FOURTH, 5),
            (Interval::AUGMENTED_FOURTH, 6),
            (Interval::DIMINISHED_FIFTH, 6),
            (Interval::PERFECT_FIFTH, 7),
            (Interval::MINOR_SIXTH, 8),
            (Interval::MAJOR_SIXTH, 9),
            (Interval::MINOR_SEVENTH, 10),
            (Interval::MAJOR_SEVENTH, 11),
            (Interval::OCTAVE, 12),
            (Interval::MAJOR_NINTH, 14),
            (Interval::MAJOR_THIRTEENTH, 21),
        ];
        for (interval, semitones) in expected {
            assert_eq!(interval.semitones(), semitones, "{interval}");
        }
    }

    #[test]
    fn diminished_sevenths_and_thirds_are_two_semitones_below_major() {
        let diminished_seventh = Interval::new(IntervalQuality::Diminished, 7).unwrap();
        assert_eq!(diminished_seventh.semitones(), 9);
        let diminished_fourth = Interval::new(IntervalQuality::Diminished, 4).unwrap();
        assert_eq!(diminished_fourth.semitones(), 4);
    }

    #[test]
    fn rejects_names_that_do_not_exist() {
        assert!(Interval::new(IntervalQuality::Perfect, 3).is_none());
        assert!(Interval::new(IntervalQuality::Major, 5).is_none());
        assert!(Interval::new(IntervalQuality::Minor, 8).is_none());
        assert!(Interval::new(IntervalQuality::Major, 0).is_none());
        assert!(Interval::new(IntervalQuality::Perfect, 11).is_some());
        assert!(Interval::new(IntervalQuality::Minor, 9).is_some());
    }

    #[test]
    fn moving_up_spells_on_the_right_letter() {
        assert_eq!(note("Eb").up(Interval::MAJOR_SIXTH), note("C"));
        assert_eq!(note("C").up(Interval::MAJOR_SECOND), note("D"));
        assert_eq!(note("F#").up(Interval::MAJOR_THIRD), note("A#"));
        assert_eq!(note("Bb").up(Interval::MAJOR_SECOND), note("C"));
        assert_eq!(note("C").up(Interval::AUGMENTED_FOURTH), note("F#"));
        assert_eq!(note("C").up(Interval::DIMINISHED_FIFTH), note("Gb"));
        assert_eq!(note("E").up(Interval::MAJOR_NINTH), note("F#"));
    }

    #[test]
    fn moving_down_undoes_moving_up() {
        for text in ["C", "Eb", "F#", "Bb", "A", "Db", "G#"] {
            for interval in [
                Interval::MAJOR_SECOND,
                Interval::MINOR_THIRD,
                Interval::PERFECT_FIFTH,
                Interval::MAJOR_SIXTH,
                Interval::MAJOR_NINTH,
            ] {
                assert_eq!(note(text).up(interval).down(interval), note(text));
            }
        }
        assert_eq!(note("C").down(Interval::MAJOR_SIXTH), note("Eb"));
    }

    #[test]
    fn names_read_naturally() {
        assert_eq!(Interval::MAJOR_SIXTH.to_string(), "major sixth");
        assert_eq!(Interval::PERFECT_FIFTH.to_string(), "perfect fifth");
        assert_eq!(Interval::MAJOR_NINTH.to_string(), "major ninth");
        assert_eq!(Interval::MAJOR_THIRTEENTH.to_string(), "major thirteenth");
    }
}
