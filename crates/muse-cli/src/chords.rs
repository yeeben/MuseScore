//! `muse chords`: the likely chord of each bar of an MP3.

use std::path::Path;

use muse_analysis::{pitch_spectrogram, SpectrogramSettings};
use muse_theory::{roman_numeral, Chord, Key};
use muse_transcribe::{find_chords, BarChord, ChordChart, ChordSettings, RhythmSettings};

use crate::args;
use crate::commands::pad;
use crate::detect::{bpm, clock, json_string, save, seconds_option};

pub const CHORDS_HELP: &str = "\
muse chords <recording.mp3> [--tempo BPM] [--downbeat SECONDS]
            [--beats-per-bar N] [--key KEY] [--tuning HZ]
            [--from SECONDS] [--to SECONDS] [--json FILE]

Finds the bars of an MP3 and the likely chord of each, and prints them as a
chord chart, four bars to a line, followed by a line for every bar.

The chord of a bar is read from how its sound is shared between the twelve
note names, not from individual notes, so this works on any recording whose
harmony can be heard: a band, a piano, or one instrument outlining the
chords. For a single melody line the chords are what the line implies.

In the chart, % is a bar on the same chord as the one before, N.C. is a bar
with no chord, and ? marks a chord that was a close call. The list gives each
bar's start time, its chord, the chord's roman numeral in the key, how far it
stood clear of the best different chord (Sure, 0 to 100), and what else the
bar could be. A chord made of the same notes, as F6 is of Dm7, is listed
there but does not count against Sure.

The tempo, the bar line and the key are worked out. Each can be wrong in
ways only a listener can settle, so each can be given instead:

  --tempo BPM         Beats a minute. The usual mistake is half or double
                      speed; the other reading is shown.
  --downbeat SECONDS  The time of the first beat of any bar. Without it the
                      bar line is put where the chords change most cleanly.
  --beats-per-bar N   Beats in a bar. 4 unless given; it is never guessed.
  --key KEY           The key, such as Eb or Cm. It spells the chords and
                      favours those that belong to it.
  --tuning HZ         The frequency of A above middle C. 440 unless given.
  --from SECONDS      Start this far into the recording.
  --to SECONDS        Stop this far into the recording.
  --json FILE         Also save the chart as JSON.

  muse chords tune.mp3
  muse chords tune.mp3 --tempo 132 --downbeat 2.4 --key Eb
";

/// A chord that stands this little clear of the next best is marked as a close call.
const CLOSE_CALL: f32 = 0.2;
/// Bars on a line of the chart.
const BARS_ON_A_LINE: usize = 4;

pub fn chords_command(raw: &[String]) -> Result<String, String> {
    let options = [
        "tempo",
        "downbeat",
        "beats-per-bar",
        "key",
        "tuning",
        "from",
        "to",
        "json",
    ];
    let arguments = args::parse(raw, &options)?;
    if arguments.help {
        return Ok(CHORDS_HELP.to_string());
    }
    let [path] = arguments.positional.as_slice() else {
        return Err("chords needs one MP3 file, for example: muse chords tune.mp3".to_string());
    };
    let tuning = arguments
        .option("tuning")
        .map(|text| match text.parse::<f32>() {
            Ok(hz) if (400.0..=480.0).contains(&hz) => Ok(hz),
            _ => Err(format!(
                "'{text}' is not a tuning (give the frequency of A, between 400 and 480)"
            )),
        })
        .transpose()?;
    let from = seconds_option(&arguments, "from")?;
    let to = seconds_option(&arguments, "to")?;
    let key = arguments
        .option("key")
        .map(|text| text.parse::<Key>().map_err(|error| error.to_string()))
        .transpose()?;
    let rhythm = RhythmSettings {
        tempo_bpm: arguments
            .option("tempo")
            .map(|text| match text.parse::<f64>() {
                Ok(bpm) if (40.0..=260.0).contains(&bpm) => Ok(bpm),
                _ => Err(format!(
                    "'{text}' is not a tempo (give beats a minute, between 40 and 260)"
                )),
            })
            .transpose()?,
        beats_per_bar: arguments
            .option("beats-per-bar")
            .map(|text| match text.parse::<u32>() {
                Ok(beats) if (1..=12).contains(&beats) => Ok(beats),
                _ => Err(format!(
                    "'{text}' is not a number of beats in a bar (give 1 to 12)"
                )),
            })
            .transpose()?
            .unwrap_or(4),
        downbeat: seconds_option(&arguments, "downbeat")?,
        feel: None,
    };

    let recording =
        muse_audio::read_mp3(Path::new(path)).map_err(|error| format!("'{path}': {error}"))?;
    let length = recording.seconds();
    let start = from.unwrap_or(0.0);
    let end = to.unwrap_or(length).min(length);
    if start >= end {
        return Err(format!(
            "there is nothing between {} and {} (the recording is {} long)",
            clock(start),
            clock(to.unwrap_or(length)),
            clock(length)
        ));
    }
    let rate = f64::from(recording.sample_rate);
    let first_sample = (start * rate) as usize;
    let last_sample = ((end * rate) as usize).min(recording.samples.len());
    let samples = &recording.samples[first_sample..last_sample];

    let spectrogram = pitch_spectrogram(
        samples,
        recording.sample_rate,
        &SpectrogramSettings {
            tuning_hz: tuning.unwrap_or(440.0),
            ..SpectrogramSettings::default()
        },
    );
    // The part is analysed from its own start, so a downbeat is given to it from there too.
    let settings = ChordSettings {
        rhythm: RhythmSettings {
            downbeat: rhythm.downbeat.map(|time| time - start),
            ..rhythm.clone()
        },
        key,
    };
    let mut chart = find_chords(&spectrogram, &settings);
    if let Some(chart) = chart.as_mut() {
        for bar in chart.bars.iter_mut() {
            bar.start += start;
            bar.end += start;
        }
    }

    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let mut output = format!(
        "{name}: {}, {} Hz, {}\n",
        clock(length),
        recording.sample_rate,
        match recording.channels {
            1 => "mono".to_string(),
            2 => "stereo, mixed to one channel".to_string(),
            more => format!("{more} channels, mixed to one"),
        }
    );
    if from.is_some() || to.is_some() {
        output.push_str(&format!(
            "Reading from {} to {}\n",
            clock(start),
            clock(end)
        ));
    }
    output.push('\n');
    let Some(chart) = chart else {
        output.push_str(
            "No beat could be found: the recording is silent, or too little happens in it to \
             find a tempo from. Giving --tempo may be enough.\n",
        );
        return Ok(output);
    };
    output.push_str(&report(&chart, rhythm.tempo_bpm.is_some()));

    if let Some(file) = arguments.option("json") {
        save(file, chart_json(name, &chart).as_bytes())?;
        output.push_str(&format!("\nSaved the chart as JSON in {file}\n"));
    }
    Ok(output)
}

/// A bar's chord as it is written in the chart and the list.
fn symbol(bar: &BarChord) -> String {
    bar.chord
        .as_ref()
        .map_or("N.C.".to_string(), Chord::to_string)
}

/// The summary, the chart and the list of bars.
fn report(chart: &ChordChart, tempo_given: bool) -> String {
    let mut output = String::new();
    let tempo = match (tempo_given, chart.other_tempo_bpm) {
        (true, _) => "as given".to_string(),
        (false, Some(other)) => format!(
            "worked out; it could also be {}: give --tempo to settle it",
            bpm(other)
        ),
        (false, None) => "worked out".to_string(),
    };
    output.push_str(&format!("Tempo  {} bpm ({tempo})\n", bpm(chart.tempo_bpm)));
    let first_whole = chart
        .bars
        .iter()
        .find(|bar| bar.chord.is_some())
        .or(chart.bars.first());
    output.push_str(&format!(
        "Bars   {} of {} beats; bar {} starts at {} ({})\n",
        chart.bars.len(),
        chart.beats_per_bar,
        first_whole.map_or(1, |bar| bar.bar),
        clock(first_whole.map_or(0.0, |bar| bar.start)),
        if chart.bar_line_worked_out {
            "bar line worked out from where the chords change; give --downbeat to settle it"
        } else {
            "bar line as given"
        }
    ));
    output.push_str(&format!(
        "Key    {} ({})\n\n",
        chart.key,
        if chart.key_worked_out {
            "worked out"
        } else {
            "as given"
        }
    ));

    // The chart: four bars to a line, with % for a bar that repeats the one before.
    let cells: Vec<String> = chart
        .bars
        .iter()
        .enumerate()
        .map(|(index, bar)| {
            let repeats = index % BARS_ON_A_LINE != 0
                && bar.chord.is_some()
                && chart.bars[index - 1].chord == bar.chord;
            let mut cell = if repeats {
                "%".to_string()
            } else {
                symbol(bar)
            };
            if bar.chord.is_some() && bar.confidence < CLOSE_CALL {
                cell.push('?');
            }
            cell
        })
        .collect();
    let width = cells
        .iter()
        .map(|cell| cell.chars().count())
        .max()
        .unwrap_or(0)
        .max(5);
    let number_width = chart.bars.len().to_string().len();
    for (line, row) in cells.chunks(BARS_ON_A_LINE).enumerate() {
        output.push_str(&format!("{:>number_width$}  |", line * BARS_ON_A_LINE + 1));
        for cell in row {
            output.push_str(&format!(" {} |", pad(cell, width)));
        }
        output.push('\n');
    }

    // The list: one line for each bar.
    let symbols: Vec<String> = chart.bars.iter().map(symbol).collect();
    let numerals: Vec<String> = chart
        .bars
        .iter()
        .map(|bar| {
            bar.chord
                .as_ref()
                .map_or(String::new(), |chord| roman_numeral(chord, &chart.key))
        })
        .collect();
    let chord_width = symbols
        .iter()
        .map(|text| text.chars().count())
        .max()
        .unwrap_or(0)
        .max(5);
    let numeral_width = numerals
        .iter()
        .map(|text| text.chars().count())
        .max()
        .unwrap_or(0)
        .max(2);
    output.push_str(&format!(
        "\n{:>bar_width$}  {}  {}  {}  Sure  Could also be\n",
        "Bar",
        pad("Starts", 8),
        pad("Chord", chord_width),
        pad("In", numeral_width),
        bar_width = number_width.max(3)
    ));
    for (index, bar) in chart.bars.iter().enumerate() {
        let others: Vec<String> = bar
            .alternatives
            .iter()
            .map(|other| other.chord.to_string())
            .collect();
        let sure = if bar.chord.is_some() {
            format!("{:>4.0}", (bar.confidence * 100.0).round())
        } else {
            "    ".to_string()
        };
        let line = format!(
            "{:>bar_width$}  {}  {}  {}  {sure}  {}",
            bar.bar,
            pad(&clock(bar.start), 8),
            pad(&symbols[index], chord_width),
            pad(&numerals[index], numeral_width),
            others.join(", "),
            bar_width = number_width.max(3)
        );
        output.push_str(line.trim_end());
        output.push('\n');
    }
    output
}

/// The chart as JSON.
fn chart_json(source_name: &str, chart: &ChordChart) -> String {
    let mut output = String::from("{\n");
    output.push_str(&format!("  \"source\": {},\n", json_string(source_name)));
    output.push_str(&format!("  \"tempo_bpm\": {:.1},\n", chart.tempo_bpm));
    output.push_str(&format!(
        "  \"other_tempo_bpm\": {},\n",
        chart
            .other_tempo_bpm
            .map_or("null".to_string(), |other| format!("{other:.1}"))
    ));
    output.push_str(&format!("  \"beats_per_bar\": {},\n", chart.beats_per_bar));
    output.push_str(&format!(
        "  \"key\": {},\n",
        json_string(&chart.key.to_string())
    ));
    output.push_str("  \"bars\": [");
    for (index, bar) in chart.bars.iter().enumerate() {
        output.push_str(if index == 0 { "\n" } else { ",\n" });
        let others: Vec<String> = bar
            .alternatives
            .iter()
            .map(|other| {
                format!(
                    "{{\"chord\": {}, \"fit\": {:.2}}}",
                    json_string(&other.chord.to_string()),
                    other.fit
                )
            })
            .collect();
        output.push_str(&format!(
            "    {{\"bar\": {}, \"start\": {:.3}, \"end\": {:.3}, \"chord\": {}, \"numeral\": {}, \
\"fit\": {:.2}, \"confidence\": {:.2}, \"alternatives\": [{}]}}",
            bar.bar,
            bar.start,
            bar.end,
            bar.chord
                .as_ref()
                .map_or("null".to_string(), |chord| json_string(&chord.to_string())),
            bar.chord
                .as_ref()
                .map_or("null".to_string(), |chord| json_string(&roman_numeral(
                    chord, &chart.key
                ))),
            bar.fit,
            bar.confidence,
            others.join(", ")
        ));
    }
    output.push_str(if chart.bars.is_empty() {
        "]\n"
    } else {
        "\n  ]\n"
    });
    output.push_str("}\n");
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use muse_transcribe::Alternative;

    fn bar(number: usize, chord: Option<&str>, confidence: f32) -> BarChord {
        BarChord {
            bar: number,
            start: 1.5 + 2.0 * (number - 1) as f64,
            end: 3.5 + 2.0 * (number - 1) as f64,
            chord: chord.map(|symbol| symbol.parse().unwrap()),
            fit: if chord.is_some() { 0.9 } else { 0.0 },
            confidence,
            alternatives: chord.map_or(Vec::new(), |_| {
                vec![
                    Alternative {
                        chord: "F6".parse().unwrap(),
                        fit: 0.85,
                    },
                    Alternative {
                        chord: "Bbmaj7".parse().unwrap(),
                        fit: 0.7,
                    },
                ]
            }),
        }
    }

    fn chart() -> ChordChart {
        ChordChart {
            tempo_bpm: 120.0,
            other_tempo_bpm: Some(240.0),
            beats_per_bar: 4,
            key: "C".parse().unwrap(),
            key_worked_out: true,
            bar_line_worked_out: true,
            bars: vec![
                bar(1, Some("Dm7"), 1.0),
                bar(2, Some("G7"), 0.1),
                bar(3, Some("Cmaj7"), 0.62),
                bar(4, Some("Cmaj7"), 0.9),
                bar(5, Some("Cmaj7"), 0.9),
                bar(6, None, 0.0),
            ],
        }
    }

    #[test]
    fn the_report_has_a_summary_a_chart_and_a_list() {
        let expected = "\
Tempo  120 bpm (worked out; it could also be 240: give --tempo to settle it)
Bars   6 of 4 beats; bar 1 starts at 0:01.50 (bar line worked out from where the chords \
change; give --downbeat to settle it)
Key    C major (worked out)

1  | Dm7   | G7?   | Cmaj7 | %     |
5  | Cmaj7 | N.C.  |

Bar  Starts    Chord  In     Sure  Could also be
  1  0:01.50   Dm7    ii7     100  F6, B♭maj7
  2  0:03.50   G7     V7       10  F6, B♭maj7
  3  0:05.50   Cmaj7  Imaj7    62  F6, B♭maj7
  4  0:07.50   Cmaj7  Imaj7    90  F6, B♭maj7
  5  0:09.50   Cmaj7  Imaj7    90  F6, B♭maj7
  6  0:11.50   N.C.
";
        assert_eq!(report(&chart(), false), expected);
    }

    #[test]
    fn what_was_given_is_said_to_be_given() {
        let mut given = chart();
        given.key_worked_out = false;
        given.bar_line_worked_out = false;
        let text = report(&given, true);
        assert!(text.contains("Tempo  120 bpm (as given)\n"), "{text}");
        assert!(text.contains("(bar line as given)\n"), "{text}");
        assert!(text.contains("Key    C major (as given)\n"), "{text}");
    }

    #[test]
    fn json_holds_every_bar() {
        let mut short = chart();
        short.bars.truncate(1);
        short.bars.push(bar(2, None, 0.0));
        let expected = "\
{
  \"source\": \"a \\\"tune\\\".mp3\",
  \"tempo_bpm\": 120.0,
  \"other_tempo_bpm\": 240.0,
  \"beats_per_bar\": 4,
  \"key\": \"C major\",
  \"bars\": [
    {\"bar\": 1, \"start\": 1.500, \"end\": 3.500, \"chord\": \"Dm7\", \"numeral\": \"ii7\", \
\"fit\": 0.90, \"confidence\": 1.00, \"alternatives\": [{\"chord\": \"F6\", \"fit\": 0.85}, \
{\"chord\": \"B♭maj7\", \"fit\": 0.70}]},
    {\"bar\": 2, \"start\": 3.500, \"end\": 5.500, \"chord\": null, \"numeral\": null, \
\"fit\": 0.00, \"confidence\": 0.00, \"alternatives\": []}
  ]
}
";
        assert_eq!(chart_json("a \"tune\".mp3", &short), expected);
        short.bars.clear();
        assert!(chart_json("x.mp3", &short).contains("\"bars\": []\n"));
    }
}
