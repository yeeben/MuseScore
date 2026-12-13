//! `muse detect`: find the notes in an MP3 of an alto saxophone.

use std::path::Path;

use muse_theory::{Instrument, Pitch};
use muse_transcribe::midi::ALTO_SAX_PROGRAM;
use muse_transcribe::{
    find_notes, midi_file, track_pitch, DetectedNote, NoteSettings, PitchSettings, PitchTrack,
    Transcription,
};

use crate::args;
use crate::commands::pad;

pub const DETECT_HELP: &str = "\
muse detect <recording.mp3> [--midi FILE] [--json FILE] [--curve FILE]
            [--tuning HZ] [--from SECONDS] [--to SECONDS]

Finds the notes in an MP3 of an alto saxophone playing alone and lists them
with their times, at sounding pitch and as written for the alto.

  --midi FILE     Also save the notes as a MIDI file, to listen to the result.
  --json FILE     Also save the notes as JSON.
  --curve FILE    Also save the pitch curve as CSV, 100 readings a second.
  --tuning HZ     The frequency of A above middle C. Measured if not given.
  --from SECONDS  Start this far into the recording.
  --to SECONDS    Stop this far into the recording.

Notes marked ? were unclear or unsteady and deserve a second look. Times are
in minutes and seconds; no beat is worked out yet, so there are no bars.

  muse detect solo.mp3 --midi solo.mid
";

/// Notes less sure than this are marked for a second look.
const UNSURE_BELOW: f32 = 0.5;

/// What is known about the recording, for the report.
struct Source<'a> {
    name: &'a str,
    seconds: f64,
    sample_rate: u32,
    channels: usize,
    /// The part analysed, if not the whole recording.
    part: Option<(f64, f64)>,
}

pub fn detect_command(raw: &[String]) -> Result<String, String> {
    let options = [
        "midi",
        "json",
        "curve",
        "tuning",
        "from",
        "to",
        "instrument",
    ];
    let arguments = args::parse(raw, &options)?;
    if arguments.help {
        return Ok(DETECT_HELP.to_string());
    }
    let [path] = arguments.positional.as_slice() else {
        return Err("detect needs one MP3 file, for example: muse detect solo.mp3".to_string());
    };
    if let Some(name) = arguments.option("instrument") {
        let instrument: Instrument = name.parse().map_err(|_| {
            format!("'{name}' is not an instrument that can be detected (try alto)")
        })?;
        if instrument != Instrument::AltoSax {
            return Err(format!(
                "note detection is only built for the alto saxophone so far, not {instrument}"
            ));
        }
    }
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

    let mut curve = track_pitch(samples, recording.sample_rate, &PitchSettings::alto_sax());
    for frame in curve.frames.iter_mut() {
        frame.time += start;
    }
    let settings = NoteSettings {
        tuning_hz: tuning,
        ..NoteSettings::alto_sax()
    };
    let found = find_notes(&curve, &settings);

    let name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let source = Source {
        name,
        seconds: length,
        sample_rate: recording.sample_rate,
        channels: recording.channels,
        part: (from.is_some() || to.is_some()).then_some((start, end)),
    };
    let mut output = report(&source, &found, tuning.is_none());

    let mut saved = Vec::new();
    if let Some(file) = arguments.option("midi") {
        save(file, &midi_file(&found.notes, ALTO_SAX_PROGRAM))?;
        saved.push(format!("Saved the notes as MIDI in {file}"));
    }
    if let Some(file) = arguments.option("json") {
        save(file, notes_json(name, &found).as_bytes())?;
        saved.push(format!("Saved the notes as JSON in {file}"));
    }
    if let Some(file) = arguments.option("curve") {
        save(file, curve_csv(&curve, found.tuning_hz).as_bytes())?;
        saved.push(format!("Saved the pitch curve in {file}"));
    }
    if !saved.is_empty() {
        output.push('\n');
        for line in saved {
            output.push_str(&line);
            output.push('\n');
        }
    }
    Ok(output)
}

fn seconds_option(arguments: &args::Arguments, name: &str) -> Result<Option<f64>, String> {
    arguments
        .option(name)
        .map(|text| match text.parse::<f64>() {
            Ok(seconds) if seconds >= 0.0 && seconds.is_finite() => Ok(seconds),
            _ => Err(format!("'{text}' is not a time in seconds for --{name}")),
        })
        .transpose()
}

fn save(file: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(file, bytes).map_err(|error| format!("could not save '{file}': {error}"))
}

/// A time as minutes and seconds, for example `1:02.35`.
fn clock(seconds: f64) -> String {
    let hundredths = (seconds.max(0.0) * 100.0).round() as u64;
    format!(
        "{}:{:02}.{:02}",
        hundredths / 6000,
        hundredths / 100 % 60,
        hundredths % 100
    )
}

/// A number rounded to a whole one, so that a hair below zero is not printed as "-0".
fn whole(value: f32) -> f32 {
    let rounded = value.round();
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// The note as written for the alto saxophone, which reads a major sixth above what sounds.
fn written(pitch: Pitch) -> String {
    Instrument::AltoSax
        .written_pitch(pitch)
        .map_or_else(|| "-".to_string(), |written| written.to_string())
}

/// The printed result: a summary, then one line for each note.
fn report(source: &Source, found: &Transcription, tuning_was_measured: bool) -> String {
    let notes = &found.notes;
    let channels = match source.channels {
        1 => "one channel".to_string(),
        2 => "stereo, mixed to one channel".to_string(),
        count => format!("{count} channels, mixed to one"),
    };
    let mut output = format!(
        "Recording:   {} ({} long, {} Hz, {})\n",
        source.name,
        clock(source.seconds),
        source.sample_rate,
        channels
    );
    if let Some((start, end)) = source.part {
        output.push_str(&format!(
            "Part:        {} to {}\n",
            clock(start),
            clock(end)
        ));
    }
    output.push_str(&format!("Instrument:  {}\n", Instrument::AltoSax));
    output.push_str(&format!(
        "Tuning:      A = {:.1} Hz ({})\n",
        found.tuning_hz,
        if tuning_was_measured {
            "measured"
        } else {
            "as given"
        }
    ));

    if notes.is_empty() {
        output.push_str("Notes:       none found\n");
        return output;
    }
    let unsure = notes
        .iter()
        .filter(|note| note.confidence < UNSURE_BELOW)
        .count();
    output.push_str(&format!(
        "Notes:       {} found, {} of them unsure (marked ?)\n",
        notes.len(),
        unsure
    ));
    let lowest = notes.iter().map(|note| note.pitch).min();
    let highest = notes.iter().map(|note| note.pitch).max();
    if let (Some(lowest), Some(highest)) = (lowest, highest) {
        output.push_str(&format!(
            "Range:       {lowest} to {highest} sounding, {} to {} written\n",
            written(lowest),
            written(highest)
        ));
    }

    let number_width = notes.len().to_string().len().max(1);
    output.push_str(&format!(
        "\n{}  {}  {}  {}  {}  {}\n",
        pad("#", number_width),
        pad("Start", 8),
        pad("Length", 6),
        pad("Sounds", 6),
        pad("Written", 7),
        "Cents"
    ));
    for (index, note) in notes.iter().enumerate() {
        let mark = if note.confidence < UNSURE_BELOW {
            "  ?"
        } else {
            ""
        };
        output.push_str(&format!(
            "{:>number_width$}  {:>8}  {:>5.2}s  {}  {}  {:>+5.0}{}\n",
            index + 1,
            clock(note.start),
            note.seconds(),
            pad(&note.pitch.to_string(), 6),
            pad(&written(note.pitch), 7),
            whole(note.cents),
            mark
        ));
    }
    output
}

/// The notes as JSON: times in seconds, pitches as MIDI numbers and as names.
fn notes_json(source_name: &str, found: &Transcription) -> String {
    let mut output = String::from("{\n");
    output.push_str(&format!("  \"source\": {},\n", json_string(source_name)));
    output.push_str("  \"instrument\": \"alto saxophone\",\n");
    output.push_str(&format!("  \"tuning_hz\": {:.2},\n", found.tuning_hz));
    output.push_str("  \"notes\": [");
    for (index, note) in found.notes.iter().enumerate() {
        output.push_str(if index == 0 { "\n" } else { ",\n" });
        output.push_str(&note_json(note));
    }
    output.push_str(if found.notes.is_empty() {
        "]\n"
    } else {
        "\n  ]\n"
    });
    output.push_str("}\n");
    output
}

fn note_json(note: &DetectedNote) -> String {
    format!(
        "    {{\"start\": {:.3}, \"end\": {:.3}, \"midi\": {}, \"sounds\": {}, \"written\": {}, \
         \"cents\": {:.0}, \"level_db\": {:.1}, \"confidence\": {:.2}}}",
        note.start,
        note.end,
        note.pitch.midi(),
        json_string(&note.pitch.to_string()),
        json_string(&written(note.pitch)),
        whole(note.cents),
        note.level_db,
        note.confidence
    )
}

/// Text as a JSON string, with the characters JSON does not allow escaped.
fn json_string(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other if (other as u32) < 0x20 => output.push_str(&format!("\\u{:04x}", other as u32)),
            other => output.push(other),
        }
    }
    output.push('"');
    output
}

/// The pitch curve as CSV, one line for each reading.
fn curve_csv(curve: &PitchTrack, tuning_hz: f32) -> String {
    let mut output = String::from("seconds,hz,midi,clarity,level_db\n");
    for frame in &curve.frames {
        match frame.hz {
            Some(hz) => output.push_str(&format!(
                "{:.3},{:.2},{:.2},{:.2},{:.1}\n",
                frame.time,
                hz,
                69.0 + 12.0 * (hz / tuning_hz).log2(),
                frame.voiced,
                frame.level_db
            )),
            None => output.push_str(&format!(
                "{:.3},,,{:.2},{:.1}\n",
                frame.time, frame.voiced, frame.level_db
            )),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: f64, end: f64, midi: i32, confidence: f32) -> DetectedNote {
        DetectedNote {
            start,
            end,
            pitch: Pitch::new(midi).unwrap(),
            cents: -7.4,
            level_db: -18.25,
            confidence,
        }
    }

    fn two_notes() -> Transcription {
        Transcription {
            notes: vec![note(0.52, 0.83, 63, 0.9), note(61.0, 61.4, 70, 0.3)],
            tuning_hz: 441.26,
        }
    }

    #[test]
    fn times_are_minutes_and_seconds() {
        assert_eq!(clock(0.0), "0:00.00");
        assert_eq!(clock(0.519), "0:00.52");
        assert_eq!(clock(59.999), "1:00.00");
        assert_eq!(clock(92.4), "1:32.40");
    }

    #[test]
    fn nought_is_never_negative() {
        assert_eq!(format!("{:+.0}", whole(-0.3)), "+0");
        assert_eq!(format!("{:+.0}", whole(-7.4)), "-7");
        assert_eq!(format!("{:+.0}", whole(12.6)), "+13");
    }

    #[test]
    fn the_report_lists_each_note_at_both_pitches() {
        let source = Source {
            name: "solo.mp3",
            seconds: 92.4,
            sample_rate: 44_100,
            channels: 2,
            part: None,
        };
        let expected = "\
Recording:   solo.mp3 (1:32.40 long, 44100 Hz, stereo, mixed to one channel)
Instrument:  alto saxophone (E♭)
Tuning:      A = 441.3 Hz (measured)
Notes:       2 found, 1 of them unsure (marked ?)
Range:       E♭4 to B♭4 sounding, C5 to G5 written

#  Start     Length  Sounds  Written  Cents
1   0:00.52   0.31s  E♭4     C5          -7
2   1:01.00   0.40s  B♭4     G5          -7  ?
";
        assert_eq!(report(&source, &two_notes(), true), expected);
    }

    #[test]
    fn the_report_says_when_only_part_was_read_and_nothing_was_found() {
        let source = Source {
            name: "quiet.mp3",
            seconds: 10.0,
            sample_rate: 48_000,
            channels: 1,
            part: Some((2.0, 4.5)),
        };
        let nothing = Transcription {
            notes: Vec::new(),
            tuning_hz: 442.0,
        };
        let expected = "\
Recording:   quiet.mp3 (0:10.00 long, 48000 Hz, one channel)
Part:        0:02.00 to 0:04.50
Instrument:  alto saxophone (E♭)
Tuning:      A = 442.0 Hz (as given)
Notes:       none found
";
        assert_eq!(report(&source, &nothing, false), expected);
    }

    #[test]
    fn json_holds_every_note() {
        let expected = "\
{
  \"source\": \"my \\\"best\\\" take.mp3\",
  \"instrument\": \"alto saxophone\",
  \"tuning_hz\": 441.26,
  \"notes\": [
    {\"start\": 0.520, \"end\": 0.830, \"midi\": 63, \"sounds\": \"E♭4\", \"written\": \"C5\", \
\"cents\": -7, \"level_db\": -18.2, \"confidence\": 0.90},
    {\"start\": 61.000, \"end\": 61.400, \"midi\": 70, \"sounds\": \"B♭4\", \"written\": \"G5\", \
\"cents\": -7, \"level_db\": -18.2, \"confidence\": 0.30}
  ]
}
";
        assert_eq!(notes_json("my \"best\" take.mp3", &two_notes()), expected);

        let nothing = Transcription {
            notes: Vec::new(),
            tuning_hz: 440.0,
        };
        assert!(notes_json("x.mp3", &nothing).contains("\"notes\": []\n"));
    }

    #[test]
    fn bad_arguments_are_explained() {
        let run = |line: &str| {
            let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            detect_command(&words)
        };
        assert!(run("").unwrap_err().contains("needs one MP3 file"));
        assert!(run("a.mp3 b.mp3")
            .unwrap_err()
            .contains("needs one MP3 file"));
        assert!(run("a.mp3 --tuning loud")
            .unwrap_err()
            .contains("not a tuning"));
        assert!(run("a.mp3 --tuning 44")
            .unwrap_err()
            .contains("not a tuning"));
        assert!(run("a.mp3 --from -3").unwrap_err().contains("not a time"));
        assert!(run("a.mp3 --instrument tenor")
            .unwrap_err()
            .contains("only built for the alto saxophone"));
        assert!(run("a.mp3 --instrument kazoo")
            .unwrap_err()
            .contains("not an instrument"));
        assert!(run("/no/such/file.mp3")
            .unwrap_err()
            .contains("could not be opened"));
        assert!(run("--help").unwrap().contains("--midi FILE"));
    }
}
