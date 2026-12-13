//! Note values: how a length counted in ticks is written with notes and rests.
//!
//! Lengths are counted in *ticks* of a twelfth of a beat ([`TICKS_PER_BEAT`]), which holds
//! halves, thirds and quarters of a beat exactly. A length is written as one note value where
//! it has a name of its own, and otherwise as several values tied together.

/// Ticks in a beat. Twelve divides by two, three and four. This is the same grid the rhythm
/// is worked out on in `muse-transcribe`.
pub const TICKS_PER_BEAT: u32 = 12;

/// How one note value is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notated {
    /// The MusicXML name of the note shape: `quarter`, `eighth`, `16th` and so on.
    pub shape: &'static str,
    /// Whether the note has a dot, making it half as long again.
    pub dotted: bool,
    /// Whether the note is one of three played in the time of two.
    pub triplet: bool,
    /// How many beams or flags the shape has: 1 for an eighth note, 2 for a sixteenth.
    pub beams: u8,
}

/// How a length in ticks is drawn, if it is a single note value.
pub fn notated(ticks: u32) -> Option<Notated> {
    let value = |shape, dotted, triplet, beams| Notated {
        shape,
        dotted,
        triplet,
        beams,
    };
    Some(match ticks {
        1 => value("32nd", false, true, 3),
        2 => value("16th", false, true, 2),
        3 => value("16th", false, false, 2),
        4 => value("eighth", false, true, 1),
        6 => value("eighth", false, false, 1),
        8 => value("quarter", false, true, 0),
        9 => value("eighth", true, false, 1),
        12 => value("quarter", false, false, 0),
        18 => value("quarter", true, false, 0),
        24 => value("half", false, false, 0),
        36 => value("half", true, false, 0),
        48 => value("whole", false, false, 0),
        _ => return None,
    })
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

/// Splits a note's length into the values it is written as, tied together.
///
/// `tick` is where the note starts, counted from the start of bar 1. A length that crosses a
/// bar line is split there. Within a bar, a length with a name of its own stays whole if it
/// stays inside one beat, or if it starts on a beat or half-way through one and is not a
/// triplet value; anything else is split at the beats. This is the same rule as
/// `written_values` in `muse-transcribe`.
pub fn note_values(tick: u32, ticks: u32, beats_per_bar: u32) -> Vec<u32> {
    let bar_ticks = beats_per_bar.max(1) * TICKS_PER_BEAT;
    let mut values = Vec::new();
    let mut at = tick;
    let end = tick.saturating_add(ticks);
    while at < end {
        let bar_end = (at / bar_ticks + 1).saturating_mul(bar_ticks);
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

/// Splits a silence inside one bar into the rests it is written as.
///
/// `tick` counts from the start of the bar, and the silence must end by the end of the bar.
/// Rests are laid out so the beats stay visible: short rests up to the next beat, then one
/// rest for each beat (a half rest for beats 1–2 or 3–4 of a bar with an even number of
/// beats), then short rests for what is left.
pub fn rest_values(tick: u32, ticks: u32, beats_per_bar: u32) -> Vec<u32> {
    let mut values = Vec::new();
    let mut at = tick;
    let end = tick.saturating_add(ticks);
    if at % TICKS_PER_BEAT != 0 {
        let beat_start = at / TICKS_PER_BEAT * TICKS_PER_BEAT;
        let piece_end = end.min(beat_start + TICKS_PER_BEAT);
        rests_within_beat(at - beat_start, piece_end - beat_start, &mut values);
        at = piece_end;
    }
    while end - at >= TICKS_PER_BEAT {
        let beat = at / TICKS_PER_BEAT;
        let pair = beats_per_bar % 2 == 0 && beat % 2 == 0 && end - at >= 2 * TICKS_PER_BEAT;
        let piece = if pair { 2 } else { 1 } * TICKS_PER_BEAT;
        values.push(piece);
        at += piece;
    }
    if at < end {
        rests_within_beat(0, end - at, &mut values);
    }
    values
}

/// Rests from one place in a beat to another, both counted in ticks from the start of the
/// beat. Each rest starts on a multiple of its own length, so eighth rests fall on the
/// eighth-note grid and triplet rests on the triplet grid.
fn rests_within_beat(from: u32, to: u32, values: &mut Vec<u32>) {
    let both = |step: u32| from % step == 0 && to % step == 0;
    let sizes: &[u32] = if both(3) {
        &[6, 3]
    } else if both(4) {
        &[4]
    } else if both(2) {
        &[4, 2]
    } else {
        &[6, 4, 3, 2, 1]
    };
    let mut at = from;
    while at < to {
        let piece = sizes
            .iter()
            .copied()
            .find(|&size| at % size == 0 && at + size <= to)
            .unwrap_or(1);
        values.push(piece);
        at += piece;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_lengths_are_split_at_bar_lines_and_beats() {
        // The same cases as `written_values` in muse-transcribe.
        // A quarter note, on the beat or on the offbeat, is one note.
        assert_eq!(note_values(0, 12, 4), [12]);
        assert_eq!(note_values(6, 12, 4), [12]);
        // Two and a half beats: a half tied to an eighth.
        assert_eq!(note_values(0, 30, 4), [24, 6]);
        // Five beats from beat 1: a whole note tied over the bar line to a quarter.
        assert_eq!(note_values(0, 60, 4), [48, 12]);
        // A half note starting on beat 4 is two quarters tied across the bar line.
        assert_eq!(note_values(36, 24, 4), [12, 12]);
        // From the last sixteenth of a beat for a beat and a quarter.
        assert_eq!(note_values(9, 15, 4), [3, 12]);
        // A triplet eighth stays inside its beat; one crossing the beat is split.
        assert_eq!(note_values(4, 4, 4), [4]);
        assert_eq!(note_values(8, 8, 4), [4, 4]);
        // In three-four a bar is three beats.
        assert_eq!(note_values(0, 48, 3), [36, 12]);
        // A length with no name is made of ones that have.
        assert_eq!(note_values(0, 7, 4), [6, 1]);
        // A note pushed ahead of the bar line: an eighth tied to a quarter.
        assert_eq!(note_values(42, 18, 4), [6, 12]);
        // Nothing at all.
        assert!(note_values(5, 0, 4).is_empty());
    }

    #[test]
    fn every_piece_of_a_note_can_be_drawn() {
        for beats_per_bar in [2, 3, 4, 5] {
            for tick in 0..60 {
                for ticks in 1..110 {
                    let values = note_values(tick, ticks, beats_per_bar);
                    assert_eq!(values.iter().sum::<u32>(), ticks, "{tick} {ticks}");
                    for value in values {
                        assert!(notated(value).is_some(), "{value} from {tick} {ticks}");
                    }
                }
            }
        }
    }

    #[test]
    fn rests_keep_the_beats_visible() {
        // A whole beat, two beats on a strong beat, two beats across the middle of the bar.
        assert_eq!(rest_values(12, 12, 4), [12]);
        assert_eq!(rest_values(0, 24, 4), [24]);
        assert_eq!(rest_values(12, 24, 4), [12, 12]);
        assert_eq!(rest_values(0, 36, 4), [24, 12]);
        // In three-four there are no half rests.
        assert_eq!(rest_values(0, 24, 3), [12, 12]);
        // After an eighth note: an eighth rest, then the beats.
        assert_eq!(rest_values(6, 30, 4), [6, 12, 12]);
        // After a sixteenth: a sixteenth rest then an eighth rest, smallest first.
        assert_eq!(rest_values(3, 9, 4), [3, 6]);
        // Before an offbeat note: the eighth rest comes first.
        assert_eq!(rest_values(0, 9, 4), [6, 3]);
        assert_eq!(rest_values(24, 18, 4), [12, 6]);
        // After one triplet eighth: two triplet eighth rests.
        assert_eq!(rest_values(4, 8, 4), [4, 4]);
        assert_eq!(rest_values(0, 8, 4), [4, 4]);
    }

    #[test]
    fn every_rest_can_be_drawn_and_fills_its_silence() {
        for beats_per_bar in [3, 4] {
            let bar = beats_per_bar * TICKS_PER_BEAT;
            for tick in 0..bar {
                for ticks in 1..=bar - tick {
                    let values = rest_values(tick, ticks, beats_per_bar);
                    assert_eq!(values.iter().sum::<u32>(), ticks, "{tick} {ticks}");
                    for value in values {
                        assert!(notated(value).is_some(), "{value} from {tick} {ticks}");
                    }
                }
            }
        }
    }

    #[test]
    fn values_are_named_and_drawn() {
        assert_eq!(value_name(12), Some("quarter"));
        assert_eq!(value_name(4), Some("triplet eighth"));
        assert_eq!(value_name(7), None);
        let dotted = notated(18).unwrap();
        assert_eq!(
            (dotted.shape, dotted.dotted, dotted.triplet),
            ("quarter", true, false)
        );
        let triplet = notated(4).unwrap();
        assert_eq!(
            (triplet.shape, triplet.triplet, triplet.beams),
            ("eighth", true, 1)
        );
        assert!(notated(5).is_none());
    }
}
