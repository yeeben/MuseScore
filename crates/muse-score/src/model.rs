//! The score: bars of notes and rests with chord symbols above them.
//!
//! The model is deliberately small. A [`Score`] is one melody line, one voice, in one key and
//! one time signature throughout. Everything in it is at sounding pitch; writing it for a
//! transposing instrument happens only on the way out (see [`Score::to_musicxml`]), so a saved
//! score is never transposed twice.

use muse_theory::{Chord, Key, Pitch};

use crate::key::estimate_key;
use crate::values::{note_values, rest_values, TICKS_PER_BEAT};

/// The most bars a score may have. A note placed beyond this is left out, so that a wild
/// position cannot ask for a score millions of bars long.
pub const MOST_BARS: u32 = 5_000;

/// One note of a melody after its rhythm has been worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MelodyNote {
    /// Where the note starts, in ticks from the start of bar 1.
    pub tick: u32,
    /// How long it lasts, in ticks.
    pub ticks: u32,
    /// The pitch that sounds.
    pub pitch: Pitch,
}

/// What a score needs besides its notes.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreSettings {
    /// The title printed at the top.
    pub title: String,
    /// The tempo in beats a minute.
    pub tempo_bpm: f64,
    /// Beats in a bar. The beat is a quarter note, so 4 is 4/4 and 3 is 3/4.
    pub beats_per_bar: u32,
    /// Whether to mark the score "Swing". Swung eighth notes are written as even ones.
    pub swing: bool,
    /// The sounding key. `None` has it worked out from the notes.
    pub key: Option<Key>,
}

impl Default for ScoreSettings {
    fn default() -> ScoreSettings {
        ScoreSettings {
            title: String::new(),
            tempo_bpm: 120.0,
            beats_per_bar: 4,
            swing: false,
            key: None,
        }
    }
}

/// What one item in a bar is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// A silence. `whole_bar` marks the rest that fills an empty bar, which is drawn the same
    /// whatever the time signature.
    Rest {
        /// Whether this one rest is the whole bar.
        whole_bar: bool,
    },
    /// A note, or one piece of a note that is written as several values tied together.
    Note {
        /// The pitch that sounds.
        pitch: Pitch,
        /// Whether this piece carries on a note from the piece before it.
        tied_from_previous: bool,
        /// Whether this piece carries on into the next piece.
        tied_to_next: bool,
    },
}

/// One note value or rest in a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// Where it starts, in ticks from the start of its bar.
    pub tick: u32,
    /// How long it is, in ticks. Always a single note value.
    pub ticks: u32,
    /// Whether it is a note or a rest.
    pub kind: ItemKind,
}

/// A chord symbol above the staff.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordSymbol {
    /// Where in the bar it stands, in ticks from the start of the bar.
    pub tick: u32,
    /// The chord, as it sounds.
    pub chord: Chord,
}

/// One bar: its notes and rests in order, filling it exactly, and its chord symbols.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bar {
    /// The notes and rests, in order. Their lengths add up to the length of the bar.
    pub items: Vec<Item>,
    /// The chord symbols, in order.
    pub chords: Vec<ChordSymbol>,
}

/// A lead sheet: one melody staff with chord symbols above, at sounding pitch.
///
/// ```
/// use muse_score::{MelodyNote, Score, ScoreSettings};
/// use muse_theory::{Instrument, Pitch};
///
/// // A quarter note on each of the first three beats, then a note held over the bar line.
/// let melody: Vec<MelodyNote> = [(0, 12, 63), (12, 12, 67), (24, 12, 70), (36, 24, 75)]
///     .iter()
///     .map(|&(tick, ticks, midi)| MelodyNote { tick, ticks, pitch: Pitch::new(midi).unwrap() })
///     .collect();
/// let settings = ScoreSettings { title: "Arpeggio".to_string(), ..ScoreSettings::default() };
/// let score = Score::from_melody(&melody, &settings);
///
/// assert_eq!(score.bar_count(), 2);
/// assert_eq!(score.key().to_string(), "E♭ major");
/// // For the alto saxophone it is written in C major.
/// let xml = score.to_musicxml(Instrument::AltoSax);
/// assert!(xml.contains("<fifths>0</fifths>"));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    pub(crate) title: String,
    pub(crate) tempo_bpm: f64,
    pub(crate) beats_per_bar: u32,
    pub(crate) swing: bool,
    pub(crate) key: Key,
    pub(crate) bars: Vec<Bar>,
}

impl Score {
    /// Builds a score from a melody whose rhythm has been worked out.
    ///
    /// The melody is one voice: a note that runs into the next is cut where the next starts,
    /// and of two notes starting together the later in the list is kept. Every gap, from the
    /// start of bar 1 to the end of the last bar, is filled with rests. Notes are split into
    /// tied values at bar lines and, where a length has no name of its own, at beats.
    ///
    /// If `settings.key` is `None` the key is estimated with [`estimate_key`].
    pub fn from_melody(notes: &[MelodyNote], settings: &ScoreSettings) -> Score {
        let beats_per_bar = settings.beats_per_bar.clamp(1, 16);
        let bar_ticks = beats_per_bar * TICKS_PER_BEAT;
        let last_tick = MOST_BARS * bar_ticks;

        let mut ordered: Vec<MelodyNote> = notes
            .iter()
            .filter(|note| note.ticks > 0 && note.tick < last_tick)
            .map(|note| MelodyNote {
                ticks: note.ticks.min(last_tick - note.tick),
                ..*note
            })
            .collect();
        ordered.sort_by_key(|note| note.tick);
        let mut melody: Vec<MelodyNote> = Vec::with_capacity(ordered.len());
        for note in ordered {
            if let Some(last) = melody.last_mut() {
                if last.tick == note.tick {
                    melody.pop();
                } else if last.tick + last.ticks > note.tick {
                    last.ticks = note.tick - last.tick;
                }
            }
            melody.push(note);
        }

        let end = melody.last().map_or(0, |note| note.tick + note.ticks);
        let bar_count = end.div_ceil(bar_ticks).max(1);
        let mut bars = vec![Bar::default(); bar_count as usize];
        let mut filled_to = 0;
        for note in &melody {
            add_rests(&mut bars, filled_to, note.tick, beats_per_bar);
            let values = note_values(note.tick, note.ticks, beats_per_bar);
            let last = values.len().saturating_sub(1);
            let mut tick = note.tick;
            for (index, &ticks) in values.iter().enumerate() {
                if let Some(bar) = bars.get_mut((tick / bar_ticks) as usize) {
                    bar.items.push(Item {
                        tick: tick % bar_ticks,
                        ticks,
                        kind: ItemKind::Note {
                            pitch: note.pitch,
                            tied_from_previous: index > 0,
                            tied_to_next: index < last,
                        },
                    });
                }
                tick += ticks;
            }
            filled_to = note.tick + note.ticks;
        }
        add_rests(&mut bars, filled_to, bar_count * bar_ticks, beats_per_bar);

        Score {
            title: settings.title.clone(),
            tempo_bpm: if settings.tempo_bpm.is_finite() && settings.tempo_bpm > 0.0 {
                settings.tempo_bpm
            } else {
                120.0
            },
            beats_per_bar,
            swing: settings.swing,
            key: settings.key.unwrap_or_else(|| estimate_key(&melody)),
            bars,
        }
    }

    /// The title printed at the top.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The tempo in beats a minute.
    pub fn tempo_bpm(&self) -> f64 {
        self.tempo_bpm
    }

    /// Beats in a bar.
    pub fn beats_per_bar(&self) -> u32 {
        self.beats_per_bar
    }

    /// Whether the score is marked "Swing".
    pub fn swing(&self) -> bool {
        self.swing
    }

    /// The key the music sounds in. An instrument's written key comes from
    /// `Instrument::written_key`.
    pub fn key(&self) -> &Key {
        &self.key
    }

    /// The bars, in order.
    pub fn bars(&self) -> &[Bar] {
        &self.bars
    }

    /// How many bars there are. Always at least one.
    pub fn bar_count(&self) -> usize {
        self.bars.len()
    }

    /// Puts a chord symbol above a beat, replacing any chord already there.
    ///
    /// `bar` and `beat` count from 1, as musicians count them, and the chord is given as it
    /// sounds. Returns `false`, changing nothing, if the score has no such bar or beat.
    pub fn set_chord(&mut self, bar: usize, beat: u32, chord: Chord) -> bool {
        if beat == 0 || beat > self.beats_per_bar {
            return false;
        }
        let Some(bar) = bar
            .checked_sub(1)
            .and_then(|index| self.bars.get_mut(index))
        else {
            return false;
        };
        let tick = (beat - 1) * TICKS_PER_BEAT;
        bar.chords.retain(|symbol| symbol.tick != tick);
        let place = bar.chords.partition_point(|symbol| symbol.tick < tick);
        bar.chords.insert(place, ChordSymbol { tick, chord });
        true
    }
}

/// Fills the time between two places in the score with rests. Both are counted in ticks from
/// the start of bar 1.
fn add_rests(bars: &mut [Bar], from: u32, to: u32, beats_per_bar: u32) {
    let bar_ticks = beats_per_bar * TICKS_PER_BEAT;
    let mut at = from;
    while at < to {
        let bar_start = at / bar_ticks * bar_ticks;
        let piece_end = to.min(bar_start + bar_ticks);
        let Some(bar) = bars.get_mut((at / bar_ticks) as usize) else {
            return;
        };
        if at == bar_start && piece_end == bar_start + bar_ticks {
            bar.items.push(Item {
                tick: 0,
                ticks: bar_ticks,
                kind: ItemKind::Rest { whole_bar: true },
            });
        } else {
            let mut tick = at - bar_start;
            for ticks in rest_values(tick, piece_end - at, beats_per_bar) {
                bar.items.push(Item {
                    tick,
                    ticks,
                    kind: ItemKind::Rest { whole_bar: false },
                });
                tick += ticks;
            }
        }
        at = piece_end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(tick: u32, ticks: u32, midi: i32) -> MelodyNote {
        MelodyNote {
            tick,
            ticks,
            pitch: Pitch::new(midi).unwrap(),
        }
    }

    fn score(notes: &[MelodyNote], beats_per_bar: u32) -> Score {
        let settings = ScoreSettings {
            beats_per_bar,
            ..ScoreSettings::default()
        };
        Score::from_melody(notes, &settings)
    }

    /// A bar as text: `r12` for a rest, `R` for a whole-bar rest, `63:12` for a note, with
    /// `~` where a tie leaves a note.
    fn shown(bar: &Bar) -> String {
        bar.items
            .iter()
            .map(|item| match item.kind {
                ItemKind::Rest { whole_bar: true } => "R".to_string(),
                ItemKind::Rest { whole_bar: false } => format!("r{}", item.ticks),
                ItemKind::Note {
                    pitch,
                    tied_to_next,
                    ..
                } => format!(
                    "{}:{}{}",
                    pitch.midi(),
                    item.ticks,
                    if tied_to_next { "~" } else { "" }
                ),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn assert_bars_are_full(score: &Score) {
        let bar_ticks = score.beats_per_bar() * TICKS_PER_BEAT;
        for (index, bar) in score.bars().iter().enumerate() {
            let mut tick = 0;
            for item in &bar.items {
                assert_eq!(item.tick, tick, "bar {} has a gap or an overlap", index + 1);
                tick += item.ticks;
            }
            assert_eq!(tick, bar_ticks, "bar {} is not full", index + 1);
        }
    }

    #[test]
    fn rests_fill_every_gap() {
        // A rest on beat 1, two eighth notes, a quarter, a rest; then a note on beat 3.
        let score = score(
            &[
                note(12, 6, 72),
                note(18, 6, 68),
                note(24, 12, 65),
                note(72, 12, 67),
            ],
            4,
        );
        assert_eq!(score.bar_count(), 2);
        assert_eq!(shown(&score.bars()[0]), "r12 72:6 68:6 65:12 r12");
        assert_eq!(shown(&score.bars()[1]), "r24 67:12 r12");
        assert_bars_are_full(&score);
    }

    #[test]
    fn a_note_pushed_ahead_of_the_bar_line_is_tied_over_it() {
        let score = score(&[note(0, 42, 60), note(42, 18, 62)], 4);
        assert_eq!(shown(&score.bars()[0]), "60:36~ 60:6 62:6~");
        assert_eq!(shown(&score.bars()[1]), "62:12 r12 r24");
        let ItemKind::Note {
            tied_from_previous, ..
        } = score.bars()[1].items[0].kind
        else {
            panic!("bar 2 should start with the tied note");
        };
        assert!(tied_from_previous);
        assert_bars_are_full(&score);
    }

    #[test]
    fn an_empty_bar_gets_one_rest() {
        let score = score(&[note(0, 12, 60), note(108, 12, 62)], 4);
        assert_eq!(score.bar_count(), 3);
        assert_eq!(shown(&score.bars()[1]), "R");
        assert_eq!(shown(&score.bars()[2]), "r12 62:12 r24");
        assert_bars_are_full(&score);

        let nothing = Score::from_melody(&[], &ScoreSettings::default());
        assert_eq!(nothing.bar_count(), 1);
        assert_eq!(shown(&nothing.bars()[0]), "R");
        assert_eq!(nothing.key().to_string(), "C major");
    }

    #[test]
    fn overlapping_notes_are_made_one_voice() {
        // The first note runs into the second; two start together; one has no length.
        let score = score(
            &[
                note(0, 30, 60),
                note(12, 12, 62),
                note(24, 12, 64),
                note(24, 24, 65),
                note(36, 0, 70),
            ],
            4,
        );
        assert_eq!(shown(&score.bars()[0]), "60:12 62:12 65:24");
        assert_bars_are_full(&score);
    }

    #[test]
    fn notes_out_of_order_are_put_in_order() {
        let score = score(&[note(24, 12, 64), note(0, 12, 60)], 4);
        assert_eq!(shown(&score.bars()[0]), "60:12 r12 64:12 r12");
    }

    #[test]
    fn bars_are_full_whatever_the_rhythm() {
        // Notes at every start and length on the grid, in three and in four.
        for beats_per_bar in [3, 4] {
            for start in 0..24 {
                for ticks in 1..60 {
                    let score = score(
                        &[note(start, ticks, 60), note(start + ticks + 5, 7, 62)],
                        beats_per_bar,
                    );
                    assert_bars_are_full(&score);
                }
            }
        }
    }

    #[test]
    fn a_waltz_has_three_beats_to_the_bar() {
        let score = score(&[note(0, 24, 63), note(24, 12, 65), note(36, 36, 67)], 3);
        assert_eq!(score.bar_count(), 2);
        assert_eq!(shown(&score.bars()[0]), "63:24 65:12");
        assert_eq!(shown(&score.bars()[1]), "67:36");
    }

    #[test]
    fn chords_go_on_beats_that_exist() {
        let mut score = score(&[note(0, 96, 63)], 4);
        let chord = |text: &str| text.parse::<Chord>().unwrap();
        assert!(score.set_chord(1, 3, chord("Bb7")));
        assert!(score.set_chord(1, 1, chord("Fm7")));
        assert!(score.set_chord(2, 1, chord("Ebmaj7")));
        // Replacing the chord on a beat keeps one chord there.
        assert!(score.set_chord(1, 3, chord("E7")));
        let first: Vec<(u32, String)> = score.bars()[0]
            .chords
            .iter()
            .map(|symbol| (symbol.tick, symbol.chord.to_string()))
            .collect();
        assert_eq!(first, [(0, "Fm7".to_string()), (24, "E7".to_string())]);

        assert!(!score.set_chord(0, 1, chord("C")));
        assert!(!score.set_chord(3, 1, chord("C")));
        assert!(!score.set_chord(1, 0, chord("C")));
        assert!(!score.set_chord(1, 5, chord("C")));
    }

    #[test]
    fn wild_positions_and_settings_do_no_harm() {
        let settings = ScoreSettings {
            beats_per_bar: 0,
            tempo_bpm: f64::NAN,
            ..ScoreSettings::default()
        };
        let score = Score::from_melody(
            &[note(0, 12, 60), note(u32::MAX - 3, u32::MAX, 62)],
            &settings,
        );
        assert_eq!(score.beats_per_bar(), 1);
        assert_eq!(score.tempo_bpm(), 120.0);
        assert_eq!(score.bar_count(), 1);

        // A very long note stops at the last bar allowed.
        let long = Score::from_melody(&[note(0, u32::MAX, 60)], &ScoreSettings::default());
        assert_eq!(long.bar_count(), MOST_BARS as usize);
    }
}
