//! What the Score screen does: show the chords of the open recording as a chart, a bar at a
//! time.
//!
//! The chords are worked out by `muse-transcribe` from the sound itself, not from the notes
//! the Transcribe screen finds, so a chart needs only an open recording. Listening to the
//! recording is the slow part and is done once ([`ChartWork`] keeps what was heard); dividing
//! it into bars and choosing the chords is quick and is done again whenever something is said
//! about the tempo, the bar line or the key.
//!
//! The chart is held as it sounds and written for whichever instrument reads it: the chord
//! symbols and the key move together, and the roman numerals, the keyboard and the playing
//! never move at all.
//!
//! The recording is read at concert tuning (A = 440), as `muse chords` reads it, so the screen
//! and the command line agree.

use crate::chords::{build_chord, ChordRef, KeyLabel};
use crate::score::{
    file_title, instrument_id, instrument_named, key_named, sounding_keys, InstrumentChoice,
    KeyChoice, INSTRUMENTS,
};
use crate::transcribe::{Session, TranscribeError};
use muse_analysis::{
    note_names, onset_strength, pitch_spectrogram, NoteNames, SpectrogramSettings,
};
use muse_score::{chart_musicxml, ChartSettings};
use muse_theory::{roman_numeral, Chord, Instrument, Key, Mode};
use muse_transcribe::chords::chords_from;
use muse_transcribe::{find_onsets, ChordChart, ChordSettings, Onset};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

/// How many bars the chart shows on a line.
pub const BARS_PER_LINE: usize = 4;
/// A chord less sure than this is drawn as a guess. The same line `muse chords` draws.
const UNSURE_BELOW: f32 = 0.2;
/// The voicing the keyboard shows and plays a chord of the chart in: root position.
const VOICING: &str = "block";

/// Why a chart could not be made or saved.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartError {
    /// No recording is open.
    Recording(TranscribeError),
    /// No beat could be found, so there are no bars to put chords in.
    NoBeat,
    /// A value the screen sent makes no sense.
    BadValue(String),
    /// The file could not be written.
    NotSaved(String),
}

impl fmt::Display for ChartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChartError::Recording(error) => error.fmt(f),
            ChartError::NoBeat => f.write_str(
                "No beat could be found in this recording, so it cannot be divided into bars. \
                 It may be silent or very short.",
            ),
            ChartError::BadValue(what) => f.write_str(what),
            ChartError::NotSaved(why) => write!(f, "The file could not be saved: {why}"),
        }
    }
}

impl std::error::Error for ChartError {}

impl From<TranscribeError> for ChartError {
    fn from(error: TranscribeError) -> ChartError {
        ChartError::Recording(error)
    }
}

impl From<crate::score::ScoreError> for ChartError {
    fn from(error: crate::score::ScoreError) -> ChartError {
        ChartError::BadValue(error.to_string())
    }
}

/// What listening to a recording gives: how its sound is shared between the note names, and
/// where things start.
struct Heard {
    names: NoteNames,
    onsets: Vec<Onset>,
}

/// The chord chart of one recording, as far as it has been worked out. A [`Session`] keeps
/// one.
#[derive(Default)]
pub struct ChartWork {
    heard: Option<Heard>,
    /// What has been said about the tempo, the bar line and the key. The rest is worked out.
    said: ChordSettings,
    /// The chart for `said`, once worked out. `Some(None)` means no beat was found.
    found: Option<Option<ChordChart>>,
}

/// Something said about the chart, after which it is worked out again.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChartChange {
    /// Set the sounding key, for example `E♭ major`, or work it out again with no key.
    Key { key: Option<String> },
    /// Set the tempo in beats a minute. The bar line is then worked out again.
    Tempo { bpm: f64 },
    /// Move the bar line later (positive) or earlier by whole beats. The tempo stays as it is.
    MoveBarLine { beats: i32 },
    /// Set the beats in a bar. The bar line is then worked out again.
    BeatsPerBar { beats: u32 },
    /// Forget everything said and work it all out again.
    WorkOut,
}

/// A chord that appears in the chart, as chosen or as an alternative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChartChord {
    /// The chord that sounds, in the form the Chords screen takes.
    pub chord: ChordRef,
    /// The symbol as the chosen instrument reads it, for example `Dm7`.
    pub symbol: String,
    /// The symbol of the chord that sounds, for example `Fm7`.
    pub sounds: String,
    /// The roman numeral in the chart's key, for example `ii7`.
    pub numeral: String,
    /// The keys that play it, lowest first, at sounding pitch.
    pub keys: Vec<KeyLabel>,
}

/// One bar of the chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChartBar {
    /// The bar's number, from 1.
    pub number: usize,
    /// When the bar starts in the recording, in seconds.
    pub start: f64,
    /// When it ends.
    pub end: f64,
    /// Which of [`ChartView::chords`] the bar holds, or nothing for a bar with no chord.
    pub chord: Option<usize>,
    /// Whether the bar repeats the chord of the bar before it on the same line, and so is
    /// drawn with a repeat sign.
    pub repeats: bool,
    /// How sure the chord is, from 0 to 100.
    pub sure: u8,
    /// Whether the chord is a guess, to be drawn lighter.
    pub unsure: bool,
    /// What else the bar could be, best first, as places in [`ChartView::chords`].
    pub alternatives: Vec<usize>,
}

/// A chord chart, described for the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ChartView {
    /// The title printed at the top.
    pub title: String,
    /// The recording's file name.
    pub recording: String,
    /// The recording's length in seconds.
    pub seconds: f64,
    /// The chosen instrument's `id`.
    pub instrument: String,
    /// Who the page is written for, for example `alto saxophone (E♭)`.
    pub written_for: String,
    /// The instruments to choose from.
    pub instruments: Vec<InstrumentChoice>,
    /// The key as written for the instrument, for example `C major`.
    pub key: String,
    /// The key that sounds, for example `E♭ major`.
    pub sounding_key: String,
    /// Whether the key was worked out rather than chosen.
    pub key_worked_out: bool,
    /// The keys to choose from, labelled as the instrument reads them.
    pub keys: Vec<KeyChoice>,
    /// The key to show a chord of the chart in on the Chords screen, which knows major keys
    /// only: the sounding key, or its relative major.
    pub chords_key: String,
    /// Beats a minute.
    pub tempo_bpm: f64,
    /// Whether the tempo was worked out rather than given.
    pub tempo_worked_out: bool,
    /// Another tempo that fits nearly as well, usually half or double.
    pub other_tempo_bpm: Option<f64>,
    /// Beats in a bar.
    pub beats_per_bar: u32,
    /// Whether the place of the bar line was worked out rather than given.
    pub bar_line_worked_out: bool,
    /// How many bars go on a line.
    pub bars_per_line: usize,
    /// Every chord the bars refer to.
    pub chords: Vec<ChartChord>,
    /// The bars, in order.
    pub bars: Vec<ChartBar>,
}

/// The chart of the open recording as it stands, listening and working out whatever has not
/// been done yet.
fn work_out(session: &mut Session) -> Result<ChordChart, ChartError> {
    if session.chart.found.is_none() {
        if session.chart.heard.is_none() {
            let recording = session.recording();
            let picture = pitch_spectrogram(
                &recording.samples,
                recording.sample_rate,
                &SpectrogramSettings::default(),
            );
            session.chart.heard = Some(Heard {
                names: note_names(&picture),
                onsets: find_onsets(&onset_strength(&picture), picture.hop_seconds),
            });
        }
        let work = &mut session.chart;
        work.found = work
            .heard
            .as_ref()
            .map(|heard| chords_from(&heard.names, &heard.onsets, &work.said));
    }
    session
        .chart
        .found
        .clone()
        .flatten()
        .ok_or(ChartError::NoBeat)
}

/// The chord chart of the open recording, written for an instrument.
///
/// `instrument` is one of `concert`, `alto`, `tenor`, `bflat` and `baritone`. The first call
/// for a recording listens to all of it, which takes a few seconds for a long one.
pub fn chord_chart(session: &mut Session, instrument: &str) -> Result<ChartView, ChartError> {
    let instrument = instrument_named(instrument)?;
    let chart = work_out(session)?;
    Ok(view(session, &chart, instrument))
}

/// Says something about the chart and answers with it worked out again.
pub fn adjust_chart(
    session: &mut Session,
    change: &ChartChange,
    instrument: &str,
) -> Result<ChartView, ChartError> {
    instrument_named(instrument)?;
    match change {
        ChartChange::Key { key } => {
            session.chart.said.key = key_named(key.as_deref())?;
        }
        ChartChange::Tempo { bpm } => {
            if !(40.0..=260.0).contains(bpm) {
                return Err(ChartError::BadValue(
                    "The tempo has to be between 40 and 260 beats a minute.".to_string(),
                ));
            }
            session.chart.said.rhythm.tempo_bpm = Some(*bpm);
            session.chart.said.rhythm.downbeat = None;
        }
        ChartChange::MoveBarLine { beats } => {
            let chart = work_out(session)?;
            // Counted from a bar in the middle, where the beat is surest.
            let Some(bar) = chart.bars.get(chart.bars.len() / 2) else {
                return Err(ChartError::NoBeat);
            };
            let beat = (bar.end - bar.start) / f64::from(chart.beats_per_bar.max(1));
            // Left free, the tempo could change to suit the new bar line.
            session.chart.said.rhythm.tempo_bpm = Some(chart.tempo_bpm);
            session.chart.said.rhythm.downbeat = Some(bar.start + f64::from(*beats) * beat);
        }
        ChartChange::BeatsPerBar { beats } => {
            if !(1..=12).contains(beats) {
                return Err(ChartError::BadValue(
                    "A bar has to have between 1 and 12 beats.".to_string(),
                ));
            }
            session.chart.said.rhythm.beats_per_bar = *beats;
            session.chart.said.rhythm.downbeat = None;
        }
        ChartChange::WorkOut => session.chart.said = ChordSettings::default(),
    }
    session.chart.found = None;
    chord_chart(session, instrument)
}

/// The major key the Chords screen shows a chord of this key in.
fn chords_screen_key(key: &Key) -> Key {
    let major = match key.mode() {
        Mode::Major => *key,
        Mode::Minor => key.relative(),
    };
    Key::major(major.tonic().pitch_class().flat_name())
}

fn view(session: &Session, chart: &ChordChart, instrument: Instrument) -> ChartView {
    let written_key = instrument.written_key(&chart.key);
    let sounding_key = chart.key.to_string();

    // Each different chord is described once, and the bars point at it.
    let mut known: Vec<Chord> = Vec::new();
    let mut chords: Vec<ChartChord> = Vec::new();
    let mut place_of = |chord: &Chord| -> usize {
        if let Some(place) = known.iter().position(|other| other == chord) {
            return place;
        }
        let stored = ChordRef::of(chord);
        let keys = build_chord(&stored, VOICING, Some(&sounding_key))
            .map(|built| built.keys)
            .unwrap_or_default();
        known.push(*chord);
        chords.push(ChartChord {
            chord: stored,
            symbol: instrument
                .written_chord(chord, Some(&written_key))
                .to_string(),
            sounds: chord.to_string(),
            numeral: roman_numeral(chord, &chart.key),
            keys,
        });
        chords.len() - 1
    };

    let mut bars = Vec::with_capacity(chart.bars.len());
    for (index, bar) in chart.bars.iter().enumerate() {
        let repeats = index % BARS_PER_LINE != 0
            && bar.chord.is_some()
            && chart.bars[index - 1].chord == bar.chord;
        bars.push(ChartBar {
            number: bar.bar,
            start: bar.start,
            end: bar.end,
            chord: bar.chord.as_ref().map(&mut place_of),
            repeats,
            sure: (bar.confidence.clamp(0.0, 1.0) * 100.0).round() as u8,
            unsure: bar.chord.is_some() && bar.confidence < UNSURE_BELOW,
            alternatives: bar
                .alternatives
                .iter()
                .map(|alternative| place_of(&alternative.chord))
                .collect(),
        });
    }

    ChartView {
        title: session.title(),
        recording: session.name().to_string(),
        seconds: session.recording().seconds(),
        instrument: instrument_id(instrument).to_string(),
        written_for: instrument.to_string(),
        instruments: INSTRUMENTS
            .iter()
            .map(|(_, id, label)| InstrumentChoice {
                id: id.to_string(),
                label: label.to_string(),
            })
            .collect(),
        key: written_key.to_string(),
        sounding_key,
        key_worked_out: chart.key_worked_out,
        keys: sounding_keys()
            .iter()
            .map(|key| KeyChoice {
                id: key.to_string(),
                label: instrument.written_key(key).to_string(),
            })
            .collect(),
        chords_key: chords_screen_key(&chart.key).to_string(),
        tempo_bpm: chart.tempo_bpm,
        tempo_worked_out: session.chart.said.rhythm.tempo_bpm.is_none(),
        other_tempo_bpm: chart.other_tempo_bpm,
        beats_per_bar: chart.beats_per_bar,
        bar_line_worked_out: chart.bar_line_worked_out,
        bars_per_line: BARS_PER_LINE,
        chords,
        bars,
    }
}

/// The chart as plain text, four bars to a line, for pasting anywhere.
fn chart_text(view: &ChartView) -> String {
    let cell = |bar: &ChartBar| -> String {
        let Some(place) = bar.chord else {
            return "N.C.".to_string();
        };
        let symbol = if bar.repeats {
            "%"
        } else {
            &view.chords[place].symbol
        };
        format!("{symbol}{}", if bar.unsure { "?" } else { "" })
    };
    let cells: Vec<String> = view.bars.iter().map(cell).collect();
    let width = cells
        .iter()
        .map(|cell| cell.chars().count())
        .max()
        .unwrap_or(1);
    let number_width = view.bars.len().to_string().len();

    let mut text = format!("{}\n", view.title);
    text.push_str(&format!(
        "Chords worked out by Muse from {}. Written for {}.\n",
        view.recording, view.written_for
    ));
    let key = if view.key == view.sounding_key {
        view.key.clone()
    } else {
        format!("{} (sounds {})", view.key, view.sounding_key)
    };
    text.push_str(&format!(
        "{key}, {} beats a minute, {} bars of {} beats.\n",
        view.tempo_bpm.round(),
        view.bars.len(),
        view.beats_per_bar
    ));
    if view.bars.iter().any(|bar| bar.unsure) {
        text.push_str("A chord followed by ? is a guess.\n");
    }
    text.push('\n');
    for (line, line_cells) in view
        .bars
        .chunks(view.bars_per_line.max(1))
        .zip(cells.chunks(view.bars_per_line.max(1)))
    {
        text.push_str(&format!("{:>number_width$} |", line[0].number));
        for cell in line_cells {
            let padding = width - cell.chars().count();
            text.push_str(&format!(" {cell}{} |", " ".repeat(padding)));
        }
        text.push('\n');
    }
    text
}

fn ending_of(kind: &str) -> Result<&'static str, ChartError> {
    match kind {
        "musicxml" => Ok("musicxml"),
        "text" => Ok("txt"),
        other => Err(ChartError::BadValue(format!(
            "'{other}' is not a kind of file Muse saves a chord chart as"
        ))),
    }
}

/// The file name to suggest when saving: the title with the ending for `kind`, which is
/// `musicxml` or `text`.
pub fn export_name(session: &Session, kind: &str) -> Result<String, ChartError> {
    let ending = ending_of(kind)?;
    Ok(format!(
        "{} chords.{ending}",
        file_title(session, "Recording")
    ))
}

/// The bytes of the chart as a file of the given kind, written for the instrument. MusicXML
/// is bars of slashes with the chord symbols above; text is the chart four bars to a line.
pub fn export_bytes(
    session: &mut Session,
    kind: &str,
    instrument: &str,
) -> Result<Vec<u8>, ChartError> {
    ending_of(kind)?;
    let reader = instrument_named(instrument)?;
    let chart = work_out(session)?;
    Ok(match kind {
        "text" => chart_text(&view(session, &chart, reader)).into_bytes(),
        _ => chart_musicxml(
            &chart.chords(),
            &ChartSettings {
                title: session.title(),
                tempo_bpm: chart.tempo_bpm.round(),
                beats_per_bar: chart.beats_per_bar,
                key: chart.key,
            },
            reader,
        )
        .into_bytes(),
    })
}

/// Saves the chart to `path` and answers with a sentence saying so.
pub fn export(
    session: &mut Session,
    kind: &str,
    instrument: &str,
    path: &Path,
) -> Result<String, ChartError> {
    let bytes = export_bytes(session, kind, instrument)?;
    std::fs::write(path, bytes).map_err(|error| ChartError::NotSaved(error.to_string()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("the file");
    Ok(format!("Saved {name}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use muse_audio::Recording;
    use muse_transcribe::testing::{chord_recording, Playing};

    /// A band playing one chord to a bar at 120 beats a minute, opened as a recording.
    pub(crate) fn band_session(chords: &[&str]) -> Session {
        let played = chord_recording(chords, 120.0, Playing::Band);
        Session::from_recording(
            "Changes.mp3".to_string(),
            Recording {
                sample_rate: played.sample_rate,
                samples: played.sound,
                channels: 1,
            },
        )
    }

    /// Two times round a turnaround in C, ending on the home chord.
    pub(crate) const TURNAROUND: [&str; 8] =
        ["Dm7", "G7", "Cmaj7", "Am7", "Dm7", "G7", "Cmaj7", "Cmaj7"];

    fn symbols(view: &ChartView) -> Vec<&str> {
        view.bars
            .iter()
            .map(|bar| bar.chord.map_or("N.C.", |place| &view.chords[place].symbol))
            .collect()
    }

    #[test]
    fn a_recording_becomes_a_chart_of_its_bars() {
        let mut session = band_session(&TURNAROUND);
        let view = chord_chart(&mut session, "concert").unwrap();
        assert_eq!(view.title, "Changes");
        assert_eq!(view.recording, "Changes.mp3");
        assert_eq!(view.key, "C major");
        assert_eq!(view.sounding_key, "C major");
        assert_eq!(view.chords_key, "C major");
        assert!(view.key_worked_out && view.tempo_worked_out && view.bar_line_worked_out);
        assert!((view.tempo_bpm - 120.0).abs() < 1.5, "{}", view.tempo_bpm);
        assert_eq!(view.beats_per_bar, 4);
        assert_eq!(view.bars_per_line, 4);
        assert_eq!(view.instruments.len(), 5);
        assert_eq!(view.keys.len(), 24);
        assert_eq!(symbols(&view), TURNAROUND);

        // The bars follow one another through the recording, two seconds each.
        assert!(
            (view.bars[0].start - 0.3).abs() < 0.1,
            "{}",
            view.bars[0].start
        );
        for pair in view.bars.windows(2) {
            assert_eq!(pair[0].end, pair[1].start);
            assert!((pair[0].end - pair[0].start - 2.0).abs() < 0.1);
        }
        assert_eq!(view.bars[3].number, 4);

        // Each different chord is described once, with its numeral and its keys.
        let first = &view.chords[view.bars[0].chord.unwrap()];
        assert_eq!(first.symbol, "Dm7");
        assert_eq!(first.sounds, "Dm7");
        assert_eq!(first.numeral, "ii7");
        assert_eq!(
            first.chord,
            ChordRef {
                root: 2,
                quality: "m7".to_string()
            }
        );
        assert!(first.keys.len() >= 4);
        assert!(first.keys.iter().any(|key| key.name == "F"));
        assert_eq!(view.bars[0].chord, view.bars[4].chord);

        // Only the last bar repeats the one before it on its line.
        let repeats: Vec<bool> = view.bars.iter().map(|bar| bar.repeats).collect();
        assert_eq!(
            repeats,
            [false, false, false, false, false, false, false, true]
        );
        assert!(view.bars.iter().all(|bar| bar.sure > 50 && !bar.unsure));
        assert!(!view.bars[0].alternatives.is_empty());
    }

    #[test]
    fn a_bar_does_not_repeat_across_a_line() {
        let mut session = band_session(&["C", "F", "G7", "C", "C", "C", "G7", "C"]);
        let view = chord_chart(&mut session, "concert").unwrap();
        let roots: Vec<u8> = view
            .bars
            .iter()
            .map(|bar| view.chords[bar.chord.unwrap()].chord.root)
            .collect();
        assert_eq!(roots, [0, 5, 7, 0, 0, 0, 7, 0]);
        // Bar 5 starts a line, so it is written out; bar 6 repeats it.
        assert!(!view.bars[4].repeats);
        assert!(view.bars[5].repeats);
    }

    #[test]
    fn the_symbols_and_key_move_with_the_instrument_and_nothing_else_does() {
        let mut session = band_session(&TURNAROUND);
        let concert = chord_chart(&mut session, "concert").unwrap();
        let alto = chord_chart(&mut session, "alto").unwrap();
        assert_eq!(alto.written_for, "alto saxophone (E♭)");
        assert_eq!(alto.key, "A major");
        assert_eq!(alto.sounding_key, "C major");
        assert_eq!(symbols(&alto)[..4], ["Bm7", "E7", "Amaj7", "F♯m7"]);
        for (written, sounding) in alto.chords.iter().zip(&concert.chords) {
            assert_eq!(written.sounds, sounding.symbol);
            assert_eq!(written.numeral, sounding.numeral);
            assert_eq!(written.keys, sounding.keys);
            assert_eq!(written.chord, sounding.chord);
        }
        assert_eq!(alto.bars, concert.bars);
        // The key choices are labelled as the alto reads them.
        assert_eq!(alto.keys[0].id, "C major");
        assert_eq!(alto.keys[0].label, "A major");

        assert!(chord_chart(&mut session, "kazoo").is_err());
    }

    #[test]
    fn what_is_said_about_the_chart_is_kept_until_it_is_worked_out_again() {
        let mut session = band_session(&TURNAROUND);
        let worked_out = chord_chart(&mut session, "concert").unwrap();

        // A key changes the spelling and the numerals, not the bars.
        let change = ChartChange::Key {
            key: Some("A minor".to_string()),
        };
        let in_a_minor = adjust_chart(&mut session, &change, "concert").unwrap();
        assert_eq!(in_a_minor.sounding_key, "A minor");
        assert_eq!(in_a_minor.chords_key, "C major");
        assert!(!in_a_minor.key_worked_out);
        assert_eq!(in_a_minor.bars.len(), worked_out.bars.len());
        assert_eq!(
            in_a_minor.chords[in_a_minor.bars[3].chord.unwrap()].numeral,
            "i7"
        );
        let change = ChartChange::Key { key: None };
        assert!(
            adjust_chart(&mut session, &change, "concert")
                .unwrap()
                .key_worked_out
        );
        let change = ChartChange::Key {
            key: Some("H major".to_string()),
        };
        assert!(adjust_chart(&mut session, &change, "concert").is_err());

        // One beat later, every bar starts half a second later and the tempo is held.
        let change = ChartChange::MoveBarLine { beats: 1 };
        let moved = adjust_chart(&mut session, &change, "concert").unwrap();
        assert!(!moved.bar_line_worked_out);
        assert!(!moved.tempo_worked_out);
        assert!((moved.tempo_bpm - worked_out.tempo_bpm).abs() < 1.0);
        let shift = (moved.bars[1].start - worked_out.bars[1].start).rem_euclid(2.0);
        assert!((shift - 0.5).abs() < 0.08, "{shift}");
        // It is still there the next time the chart is asked for.
        assert_eq!(chord_chart(&mut session, "concert").unwrap(), moved);

        let again = adjust_chart(&mut session, &ChartChange::WorkOut, "concert").unwrap();
        assert_eq!(again, worked_out);

        // Half the tempo makes bars twice as long.
        let change = ChartChange::Tempo { bpm: 60.0 };
        let slow = adjust_chart(&mut session, &change, "concert").unwrap();
        assert!(!slow.tempo_worked_out);
        assert!((slow.tempo_bpm - 60.0).abs() < 1.5, "{}", slow.tempo_bpm);
        assert!((slow.bars[1].end - slow.bars[1].start - 4.0).abs() < 0.2);
        let change = ChartChange::Tempo { bpm: 5.0 };
        assert!(adjust_chart(&mut session, &change, "concert").is_err());

        adjust_chart(&mut session, &ChartChange::WorkOut, "concert").unwrap();
        let change = ChartChange::BeatsPerBar { beats: 2 };
        let in_two = adjust_chart(&mut session, &change, "concert").unwrap();
        assert_eq!(in_two.beats_per_bar, 2);
        // Each bar is then two beats long, at whatever tempo suits the chords.
        let two_beats = 2.0 * 60.0 / in_two.tempo_bpm;
        let bar = &in_two.bars[1];
        assert!((bar.end - bar.start - two_beats).abs() < 0.1);
        let change = ChartChange::BeatsPerBar { beats: 0 };
        assert!(adjust_chart(&mut session, &change, "concert").is_err());
    }

    #[test]
    fn the_chart_is_saved_as_text_and_as_musicxml() {
        let mut session = band_session(&TURNAROUND);
        assert_eq!(
            export_name(&session, "musicxml").unwrap(),
            "Changes chords.musicxml"
        );
        assert_eq!(export_name(&session, "text").unwrap(), "Changes chords.txt");
        assert!(export_name(&session, "midi").is_err());

        let text = String::from_utf8(export_bytes(&mut session, "text", "tenor").unwrap()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Changes");
        assert_eq!(
            lines[1],
            "Chords worked out by Muse from Changes.mp3. Written for tenor saxophone (B♭)."
        );
        assert_eq!(
            lines[2],
            "D major (sounds C major), 120 beats a minute, 8 bars of 4 beats."
        );
        assert_eq!(lines[4], "1 | Em7   | A7    | Dmaj7 | Bm7   |");
        assert_eq!(lines[5], "5 | Em7   | A7    | Dmaj7 | %     |");

        let xml =
            String::from_utf8(export_bytes(&mut session, "musicxml", "concert").unwrap()).unwrap();
        assert!(xml.contains("<work-title>Changes</work-title>"));
        assert_eq!(xml.matches("<measure number=").count(), 8);
        assert_eq!(xml.matches("<harmony>").count(), 7);
        assert!(xml.contains("<kind text=\"maj7\">major-seventh</kind>"));

        let path = std::env::temp_dir().join(format!("muse-chart-{}.txt", std::process::id()));
        let said = export(&mut session, "text", "concert", &path).unwrap();
        assert!(said.starts_with("Saved muse-chart-"), "{said}");
        assert!(std::fs::read_to_string(&path).unwrap().contains("| Dm7"));
        let _ = std::fs::remove_file(&path);
        let nowhere = Path::new("/no/such/folder/chart.txt");
        assert!(matches!(
            export(&mut session, "text", "concert", nowhere),
            Err(ChartError::NotSaved(_))
        ));
    }

    #[test]
    fn silence_has_no_chart() {
        let mut session = Session::from_recording(
            "Silence.mp3".to_string(),
            Recording {
                sample_rate: 22_050,
                samples: vec![0.0; 22_050 * 3],
                channels: 1,
            },
        );
        assert_eq!(
            chord_chart(&mut session, "concert"),
            Err(ChartError::NoBeat)
        );
        let said = ChartError::NoBeat.to_string();
        assert!(said.starts_with("No beat could be found"), "{said}");
    }
}
