//! A chord chart as MusicXML: bars of slashes with a chord symbol where the chord changes.
//!
//! This is the page a rhythm section reads from. There is no melody, so there is nothing to
//! lay out: every bar holds one slash a beat, and a chord symbol stands at the start of each
//! bar whose chord differs from the bar before. A bar with no chord is marked `N.C.`.
//!
//! Like a score, a chart is given as it sounds and moved to the reading instrument's key
//! only here.

use std::fmt::Write;

use muse_theory::{Chord, Instrument, Key};

use crate::model::Score;
use crate::musicxml::{escape, write_harmony};
use crate::values::TICKS_PER_BEAT;

/// What a chord chart needs besides its chords.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSettings {
    /// The title printed at the top.
    pub title: String,
    /// The tempo in beats a minute.
    pub tempo_bpm: f64,
    /// Beats in a bar. The beat is a quarter note.
    pub beats_per_bar: u32,
    /// The key the music sounds in.
    pub key: Key,
}

/// Writes a chord chart, one entry of `bars` for each bar, for an instrument to read.
///
/// The chords are given as they sound; `None` is a bar with no chord. For a transposing
/// instrument the chord symbols and the key signature are moved together.
///
/// ```
/// use muse_score::{chart_musicxml, ChartSettings};
/// use muse_theory::{Chord, Instrument, Key};
///
/// let chords: Vec<Option<Chord>> = ["Fm7", "Bb7", "Ebmaj7", "Ebmaj7"]
///     .iter()
///     .map(|symbol| symbol.parse().ok())
///     .collect();
/// let settings = ChartSettings {
///     title: "Two five one".to_string(),
///     tempo_bpm: 120.0,
///     beats_per_bar: 4,
///     key: "Eb".parse::<Key>().unwrap(),
/// };
///
/// // The alto saxophone reads it in C major: Dm7, G7, Cmaj7.
/// let xml = chart_musicxml(&chords, &settings, Instrument::AltoSax);
/// assert!(xml.contains("<fifths>0</fifths>"));
/// assert!(xml.contains("<root-step>D</root-step>"));
/// // The last bar repeats the chord, so it has slashes and no symbol of its own.
/// assert_eq!(xml.matches("<harmony>").count(), 3);
/// assert_eq!(xml.matches("<notehead>slash</notehead>").count(), 16);
/// ```
pub fn chart_musicxml(
    bars: &[Option<Chord>],
    settings: &ChartSettings,
    instrument: Instrument,
) -> String {
    // The opening of a chart is the opening of a score with no notes in it.
    let frame = Score {
        title: settings.title.clone(),
        tempo_bpm: if settings.tempo_bpm.is_finite() && settings.tempo_bpm > 0.0 {
            settings.tempo_bpm
        } else {
            120.0
        },
        beats_per_bar: settings.beats_per_bar.clamp(1, 16),
        swing: false,
        key: settings.key,
        bars: Vec::new(),
    };
    let written_key = instrument.written_key(&frame.key);

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str(
        "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" \
         \"http://www.musicxml.org/dtds/partwise.dtd\">\n",
    );
    xml.push_str("<score-partwise version=\"4.0\">\n");
    if !frame.title.trim().is_empty() {
        let _ = writeln!(
            xml,
            "  <work><work-title>{}</work-title></work>",
            escape(frame.title.trim())
        );
    }
    xml.push_str("  <part-list>\n    <score-part id=\"P1\">\n");
    xml.push_str("      <part-name print-object=\"no\">Chords</part-name>\n");
    xml.push_str("    </score-part>\n  </part-list>\n  <part id=\"P1\">\n");

    // A chart with no bars at all is still a page: one empty bar.
    let empty = [None];
    let bars = if bars.is_empty() { &empty[..] } else { bars };
    let mut shown: Option<Option<Chord>> = None;
    for (index, chord) in bars.iter().enumerate() {
        let _ = writeln!(xml, "    <measure number=\"{}\">", index + 1);
        if index == 0 {
            frame.write_opening(&mut xml, instrument, &written_key);
            xml.push_str("      <attributes>\n        <measure-style>");
            xml.push_str("<slash type=\"start\" use-stems=\"no\"/></measure-style>\n");
            xml.push_str("      </attributes>\n");
        }
        if shown != Some(*chord) {
            match chord {
                Some(chord) => {
                    let written = instrument.written_chord(chord, Some(&written_key));
                    write_harmony(&mut xml, &written, 0);
                }
                None => write_no_chord(&mut xml),
            }
            shown = Some(*chord);
        }
        for _ in 0..frame.beats_per_bar {
            // A slash sits on the middle line of the staff, whatever the instrument.
            xml.push_str("      <note>\n        <pitch><step>B</step><octave>4</octave></pitch>\n");
            let _ = writeln!(xml, "        <duration>{TICKS_PER_BEAT}</duration>");
            xml.push_str("        <voice>1</voice>\n        <type>quarter</type>\n");
            xml.push_str("        <stem>none</stem>\n        <notehead>slash</notehead>\n");
            xml.push_str("      </note>\n");
        }
        if index + 1 == bars.len() {
            xml.push_str("      <barline location=\"right\">\n");
            xml.push_str("        <bar-style>light-heavy</bar-style>\n      </barline>\n");
        }
        xml.push_str("    </measure>\n");
    }
    xml.push_str("  </part>\n</score-partwise>\n");
    xml
}

/// Writes `N.C.`, the sign for a bar in which no chord is played.
fn write_no_chord(xml: &mut String) {
    // MusicXML wants a root even here; the kind `none` says it is not one.
    xml.push_str("      <harmony>\n        <root><root-step>C</root-step></root>\n");
    xml.push_str("        <kind text=\"N.C.\">none</kind>\n      </harmony>\n");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chords(symbols: &[&str]) -> Vec<Option<Chord>> {
        symbols.iter().map(|symbol| symbol.parse().ok()).collect()
    }

    fn settings(key: &str, beats_per_bar: u32) -> ChartSettings {
        ChartSettings {
            title: "Changes & more".to_string(),
            tempo_bpm: 132.4,
            beats_per_bar,
            key: key.parse().unwrap(),
        }
    }

    #[test]
    fn every_bar_has_a_slash_for_each_beat() {
        let xml = chart_musicxml(
            &chords(&["C", "Am", "F"]),
            &settings("C", 3),
            Instrument::Concert,
        );
        assert_eq!(xml.matches("<measure number=").count(), 3);
        assert_eq!(xml.matches("<notehead>slash</notehead>").count(), 9);
        assert!(xml.contains("<time><beats>3</beats><beat-type>4</beat-type></time>"));
        assert!(xml.contains("<slash type=\"start\" use-stems=\"no\"/>"));
        assert!(xml.contains("<work-title>Changes &amp; more</work-title>"));
        assert!(xml.contains("<per-minute>132</per-minute>"));
        assert!(xml.contains("<bar-style>light-heavy</bar-style>"));
    }

    #[test]
    fn a_chord_is_written_only_where_it_changes() {
        let xml = chart_musicxml(
            &chords(&["Dm7", "Dm7", "G7", "-", "-", "Dm7"]),
            &settings("C", 4),
            Instrument::Concert,
        );
        // Dm7, G7, N.C. and Dm7 again: the repeated bars have slashes only.
        assert_eq!(xml.matches("<harmony>").count(), 4);
        assert_eq!(xml.matches("<kind text=\"N.C.\">none</kind>").count(), 1);
        let third = xml.split("<measure number=\"3\">").nth(1).unwrap();
        assert!(third.trim_start().starts_with("<harmony>"));
        let second = xml.split("<measure number=\"2\">").nth(1).unwrap();
        assert!(second.trim_start().starts_with("<note>"));
    }

    #[test]
    fn the_symbols_and_key_move_for_a_transposing_instrument() {
        let bars = chords(&["Fm7", "Bb7", "Ebmaj7"]);
        let concert = chart_musicxml(&bars, &settings("Eb", 4), Instrument::Concert);
        assert!(concert.contains("<fifths>-3</fifths>"));
        assert!(concert.contains("<root-step>F</root-step>"));
        assert!(!concert.contains("<transpose>"));

        let tenor = chart_musicxml(&bars, &settings("Eb", 4), Instrument::TenorSax);
        assert!(tenor.contains("<fifths>-1</fifths>"));
        assert!(tenor.contains("<root-step>G</root-step>"));
        assert!(tenor.contains("<kind text=\"m7\">minor-seventh</kind>"));
        // The slashes stay on the middle line.
        assert!(tenor.contains("<step>B</step><octave>4</octave>"));
    }

    #[test]
    fn a_chart_with_no_bars_is_one_empty_bar() {
        let xml = chart_musicxml(&[], &settings("C", 4), Instrument::Concert);
        assert_eq!(xml.matches("<measure number=").count(), 1);
        assert_eq!(xml.matches("<notehead>slash</notehead>").count(), 4);
        assert!(xml.contains("N.C."));
    }
}
