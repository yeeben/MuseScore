//! `muse detect`: find the notes in an MP3 of an alto saxophone.

use std::path::Path;

use muse_theory::{Instrument, Pitch};
use muse_transcribe::midi::ALTO_SAX_PROGRAM;
use muse_transcribe::{
    find_notes, find_rhythm, midi_file, score_midi_file, track_pitch, value_name, written_values,
    DetectedNote, Feel, NoteSettings, PitchSettings, PitchTrack, Placed, Rhythm, RhythmSettings,
    Transcription, TICKS_PER_BEAT,
};

use crate::args;
use crate::commands::pad;

pub const DETECT_HELP: &str = "\
muse detect <recording.mp3> [--midi FILE] [--score-midi FILE] [--json FILE]
            [--curve FILE] [--tuning HZ] [--from SECONDS] [--to SECONDS]
            [--tempo BPM] [--downbeat SECONDS] [--beats-per-bar N]
            [--feel swing|straight]

Finds the notes in an MP3 of an alto saxophone playing alone and lists them
at sounding pitch and as written for the alto, with the bar and beat each
one falls on and its note value (quarter, eighth, 16th and so on).

  --midi FILE        Also save the notes as a MIDI file exactly as played,
                     to listen to the result.
  --score-midi FILE  Also save the notes as a MIDI file as written: on the
                     beat, at the tempo found. Open it in a notation program
                     to see the rhythm as sheet music.
  --json FILE        Also save the notes as JSON.
  --curve FILE       Also save the pitch curve as CSV, 100 readings a second.
  --tuning HZ        The frequency of A above middle C. Measured if not given.
  --from SECONDS     Start this far into the recording.
  --to SECONDS       Stop this far into the recording.

The beat is worked out from where the notes start. It can be wrong in ways
only a listener can settle, so each part can be given instead:

  --tempo BPM         Beats a minute. The usual mistake is a tempo read at
                      half or double speed; the other reading is shown.
  --downbeat SECONDS  The time of the first beat of any bar. Without it,
                      which beat starts the bar is a guess.
  --beats-per-bar N   Beats in a bar. 4 unless given; it is never guessed.
  --feel FEEL         swing or straight. Swung eighth notes are written as
                      even ones.

Notes marked ? were unclear or unsteady and deserve a second look. The Beat
column counts within the bar: 2.5 is half-way through beat 2. A value such
as \"half + eighth\" is two notes tied together.

  muse detect solo.mp3 --midi solo.mid
  muse detect solo.mp3 --tempo 132 --downbeat 2.4 --score-midi solo-score.mid
";

/// Notes less sure than this are marked for a second look.
const UNSURE_BELOW: f32 = 0.5;

/// Fewer notes than this are not enough to find a beat from.
const NOTES_FOR_A_BEAT: usize = 8;

/// The rhythm that was worked out and which parts of it were given instead.
struct Timing {
    rhythm: Option<Rhythm>,
    tempo_given: bool,
    downbeat_given: bool,
    feel_given: bool,
}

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
        "score-midi",
        "json",
        "curve",
        "tuning",
        "from",
        "to",
        "instrument",
        "tempo",
        "downbeat",
        "beats-per-bar",
        "feel",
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
    let rhythm_settings = RhythmSettings {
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
        feel: arguments
            .option("feel")
            .map(|text| match text {
                "swing" | "swung" => Ok(Feel::Swing),
                "straight" | "even" => Ok(Feel::Straight),
                _ => Err(format!("'{text}' is not a feel (give swing or straight)")),
            })
            .transpose()?,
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
    let timing = Timing {
        rhythm: find_rhythm(&found.notes, &rhythm_settings),
        tempo_given: rhythm_settings.tempo_bpm.is_some(),
        downbeat_given: rhythm_settings.downbeat.is_some(),
        feel_given: rhythm_settings.feel.is_some(),
    };
    let mut output = report(&source, &found, tuning.is_none(), &timing);

    let mut saved = Vec::new();
    if let Some(file) = arguments.option("midi") {
        save(file, &midi_file(&found.notes, ALTO_SAX_PROGRAM))?;
        saved.push(format!("Saved the notes as played, as MIDI, in {file}"));
    }
    if let Some(file) = arguments.option("score-midi") {
        match &timing.rhythm {
            Some(rhythm) => {
                save(
                    file,
                    &score_midi_file(&found.notes, rhythm, ALTO_SAX_PROGRAM),
                )?;
                saved.push(format!("Saved the notes as written, as MIDI, in {file}"));
            }
            None => saved.push(format!(
                "Did not save {file}: there is no beat to write the notes against"
            )),
        }
    }
    if let Some(file) = arguments.option("json") {
        save(
            file,
            notes_json(name, &found, timing.rhythm.as_ref()).as_bytes(),
        )?;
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

/// A tempo as a whole number of beats a minute.
fn bpm(tempo: f64) -> String {
    format!("{:.0}", tempo)
}

/// Where in the bar a note starts, counting beats from 1: `2.5` is half-way through beat 2.
fn beat_label(ticks_into_bar: u32) -> String {
    let beat = 1.0 + f64::from(ticks_into_bar) / f64::from(TICKS_PER_BEAT);
    let text = format!("{beat:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A note's length in words: one note value, or several tied together.
fn value_label(placed: Placed, beats_per_bar: u32) -> String {
    written_values(placed.tick, placed.ticks, beats_per_bar)
        .into_iter()
        .map(|ticks| value_name(ticks).unwrap_or("shorter"))
        .collect::<Vec<_>>()
        .join(" + ")
}

/// The lines of the summary that describe the beat.
fn rhythm_summary(timing: &Timing, note_count: usize) -> String {
    let Some(rhythm) = &timing.rhythm else {
        return format!(
            "Tempo:       not worked out ({})\n",
            if note_count < NOTES_FOR_A_BEAT {
                "too few notes to find a beat"
            } else {
                "no steady beat was found"
            }
        );
    };
    let mut output = format!("Tempo:       {} beats a minute", bpm(rhythm.tempo_bpm));
    output.push_str(&match (timing.tempo_given, rhythm.other_tempo_bpm) {
        (true, _) => " (as given)\n".to_string(),
        (false, Some(other)) => format!(
            " (worked out; could also be {}: settle it with --tempo)\n",
            bpm(other)
        ),
        (false, None) => " (worked out)\n".to_string(),
    });
    let given = if timing.feel_given { " (as given)" } else { "" };
    output.push_str(&match rhythm.feel {
        Feel::Swing => format!(
            "Feel:        swung eighth notes, long to short about {:.1} to 1{given}\n",
            rhythm.swing_ratio()
        ),
        Feel::Straight => format!("Feel:        straight eighth notes{given}\n"),
    });
    let last_tick = rhythm
        .placed
        .iter()
        .map(|placed| placed.tick + placed.ticks)
        .max()
        .unwrap_or(0);
    let bars = last_tick.div_ceil(rhythm.bar_ticks()).max(1);
    output.push_str(&format!(
        "Bars:        {bars} of {} beats; bar 1 starts at {} ({})\n",
        rhythm.beats_per_bar,
        clock(rhythm.time_of(0)),
        if timing.downbeat_given {
            "from the downbeat given"
        } else {
            "a guess: settle it with --downbeat"
        }
    ));
    output
}

/// The printed result: a summary, then one line for each note.
fn report(
    source: &Source,
    found: &Transcription,
    tuning_was_measured: bool,
    timing: &Timing,
) -> String {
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
    output.push_str(&rhythm_summary(timing, notes.len()));

    let number_width = notes.len().to_string().len().max(1);
    // With a beat, each line starts with where the note is written and what value it has.
    let places: Option<Vec<(String, String, String)>> = timing.rhythm.as_ref().map(|rhythm| {
        rhythm
            .placed
            .iter()
            .map(|&placed| {
                let (bar, into_bar) = rhythm.bar_and_offset(placed.tick);
                (
                    bar.to_string(),
                    beat_label(into_bar),
                    value_label(placed, rhythm.beats_per_bar),
                )
            })
            .collect()
    });
    let widths = places.as_ref().map(|places| {
        let widest = |pick: fn(&(String, String, String)) -> &String, heading: &str| {
            places
                .iter()
                .map(|place| pick(place).chars().count())
                .fold(heading.len(), usize::max)
        };
        (
            widest(|place| &place.0, "Bar"),
            widest(|place| &place.1, "Beat"),
            widest(|place| &place.2, "Value"),
        )
    });
    output.push('\n');
    output.push_str(&pad("#", number_width));
    if let Some((bar, beat, value)) = widths {
        output.push_str(&format!(
            "  {:>bar$}  {}  {}",
            "Bar",
            pad("Beat", beat),
            pad("Value", value)
        ));
    }
    output.push_str(&format!(
        "  {}  {}  {}  {}  {}\n",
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
        output.push_str(&format!("{:>number_width$}", index + 1));
        if let (Some(places), Some((bar, beat, value))) = (&places, widths) {
            let place = &places[index];
            output.push_str(&format!(
                "  {:>bar$}  {}  {}",
                place.0,
                pad(&place.1, beat),
                pad(&place.2, value)
            ));
        }
        output.push_str(&format!(
            "  {:>8}  {:>5.2}s  {}  {}  {:>+5.0}{}\n",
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

/// The notes as JSON: times in seconds, pitches as MIDI numbers and as names, and where each
/// note is written if a beat was found.
fn notes_json(source_name: &str, found: &Transcription, rhythm: Option<&Rhythm>) -> String {
    let mut output = String::from("{\n");
    output.push_str(&format!("  \"source\": {},\n", json_string(source_name)));
    output.push_str("  \"instrument\": \"alto saxophone\",\n");
    output.push_str(&format!("  \"tuning_hz\": {:.2},\n", found.tuning_hz));
    match rhythm {
        Some(rhythm) => output.push_str(&format!(
            "  \"rhythm\": {{\"tempo_bpm\": {:.1}, \"other_tempo_bpm\": {}, \"feel\": \"{}\", \
             \"swing_ratio\": {:.2}, \"beats_per_bar\": {}, \"ticks_per_beat\": {}, \
             \"bar_1_starts\": {:.3}}},\n",
            rhythm.tempo_bpm,
            rhythm
                .other_tempo_bpm
                .map_or_else(|| "null".to_string(), |other| format!("{other:.1}")),
            match rhythm.feel {
                Feel::Swing => "swing",
                Feel::Straight => "straight",
            },
            rhythm.swing_ratio(),
            rhythm.beats_per_bar,
            TICKS_PER_BEAT,
            rhythm.time_of(0)
        )),
        None => output.push_str("  \"rhythm\": null,\n"),
    }
    output.push_str("  \"notes\": [");
    for (index, note) in found.notes.iter().enumerate() {
        output.push_str(if index == 0 { "\n" } else { ",\n" });
        output.push_str(&note_json(
            note,
            rhythm.map(|rhythm| (rhythm, rhythm.placed[index])),
        ));
    }
    output.push_str(if found.notes.is_empty() {
        "]\n"
    } else {
        "\n  ]\n"
    });
    output.push_str("}\n");
    output
}

fn note_json(note: &DetectedNote, place: Option<(&Rhythm, Placed)>) -> String {
    let mut output = format!(
        "    {{\"start\": {:.3}, \"end\": {:.3}, \"midi\": {}, \"sounds\": {}, \"written\": {}, \
         \"cents\": {:.0}, \"level_db\": {:.1}, \"confidence\": {:.2}",
        note.start,
        note.end,
        note.pitch.midi(),
        json_string(&note.pitch.to_string()),
        json_string(&written(note.pitch)),
        whole(note.cents),
        note.level_db,
        note.confidence
    );
    if let Some((rhythm, placed)) = place {
        let (bar, into_bar) = rhythm.bar_and_offset(placed.tick);
        output.push_str(&format!(
            ", \"bar\": {bar}, \"beat\": {}, \"tick\": {}, \"ticks\": {}, \"value\": {}",
            beat_label(into_bar),
            placed.tick,
            placed.ticks,
            json_string(&value_label(placed, rhythm.beats_per_bar))
        ));
    }
    output.push('}');
    output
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

    fn no_beat() -> Timing {
        Timing {
            rhythm: None,
            tempo_given: false,
            downbeat_given: false,
            feel_given: false,
        }
    }

    /// Two bars of 4 at 120 beats a minute starting at 1 s: a dotted quarter, an eighth and a
    /// note of two and a half beats, then a quarter on beat 2 of bar 2.
    fn four_notes() -> (Transcription, Rhythm) {
        let found = Transcription {
            notes: vec![
                note(1.0, 1.7, 63, 0.9),
                note(1.75, 2.0, 65, 0.9),
                note(2.0, 3.2, 67, 0.3),
                note(3.5, 4.0, 70, 0.9),
            ],
            tuning_hz: 440.0,
        };
        let rhythm = Rhythm {
            beats: (0..12).map(|beat| 1.0 + 0.5 * f64::from(beat)).collect(),
            tempo_bpm: 120.0,
            other_tempo_bpm: Some(60.0),
            feel: Feel::Swing,
            offbeat: 0.64,
            beats_per_bar: 4,
            placed: vec![
                Placed { tick: 0, ticks: 18 },
                Placed { tick: 18, ticks: 6 },
                Placed {
                    tick: 24,
                    ticks: 30,
                },
                Placed {
                    tick: 60,
                    ticks: 12,
                },
            ],
        };
        (found, rhythm)
    }

    #[test]
    fn beats_and_values_are_labelled() {
        assert_eq!(beat_label(0), "1");
        assert_eq!(beat_label(18), "2.5");
        assert_eq!(beat_label(28), "3.33");
        assert_eq!(beat_label(45), "4.75");
        let label = |tick, ticks| value_label(Placed { tick, ticks }, 4);
        assert_eq!(label(0, 12), "quarter");
        assert_eq!(label(24, 30), "half + eighth");
        assert_eq!(label(36, 24), "quarter + quarter");
        assert_eq!(label(0, 2), "shorter");
    }

    #[test]
    fn the_report_shows_bars_beats_and_note_values() {
        let source = Source {
            name: "solo.mp3",
            seconds: 5.0,
            sample_rate: 44_100,
            channels: 1,
            part: None,
        };
        let (found, rhythm) = four_notes();
        let timing = Timing {
            rhythm: Some(rhythm),
            ..no_beat()
        };
        let expected = "\
Recording:   solo.mp3 (0:05.00 long, 44100 Hz, one channel)
Instrument:  alto saxophone (E♭)
Tuning:      A = 440.0 Hz (as given)
Notes:       4 found, 1 of them unsure (marked ?)
Range:       E♭4 to B♭4 sounding, C5 to G5 written
Tempo:       120 beats a minute (worked out; could also be 60: settle it with --tempo)
Feel:        swung eighth notes, long to short about 1.8 to 1
Bars:        2 of 4 beats; bar 1 starts at 0:01.00 (a guess: settle it with --downbeat)

#  Bar  Beat  Value           Start     Length  Sounds  Written  Cents
1    1  1     dotted quarter   0:01.00   0.70s  E♭4     C5          -7
2    1  2.5   eighth           0:01.75   0.25s  F4      D5          -7
3    1  3     half + eighth    0:02.00   1.20s  G4      E5          -7  ?
4    2  2     quarter          0:03.50   0.50s  B♭4     G5          -7
";
        assert_eq!(report(&source, &found, false, &timing), expected);

        let (found, mut rhythm) = four_notes();
        rhythm.feel = Feel::Straight;
        rhythm.other_tempo_bpm = None;
        let timing = Timing {
            rhythm: Some(rhythm),
            tempo_given: true,
            downbeat_given: true,
            feel_given: true,
        };
        let given = report(&source, &found, false, &timing);
        assert!(given.contains("Tempo:       120 beats a minute (as given)\n"));
        assert!(given.contains("Feel:        straight eighth notes (as given)\n"));
        assert!(given.contains("bar 1 starts at 0:01.00 (from the downbeat given)\n"));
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
Tempo:       not worked out (too few notes to find a beat)

#  Start     Length  Sounds  Written  Cents
1   0:00.52   0.31s  E♭4     C5          -7
2   1:01.00   0.40s  B♭4     G5          -7  ?
";
        assert_eq!(report(&source, &two_notes(), true, &no_beat()), expected);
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
        assert_eq!(report(&source, &nothing, false, &no_beat()), expected);
    }

    #[test]
    fn json_holds_every_note() {
        let expected = "\
{
  \"source\": \"my \\\"best\\\" take.mp3\",
  \"instrument\": \"alto saxophone\",
  \"tuning_hz\": 441.26,
  \"rhythm\": null,
  \"notes\": [
    {\"start\": 0.520, \"end\": 0.830, \"midi\": 63, \"sounds\": \"E♭4\", \"written\": \"C5\", \
\"cents\": -7, \"level_db\": -18.2, \"confidence\": 0.90},
    {\"start\": 61.000, \"end\": 61.400, \"midi\": 70, \"sounds\": \"B♭4\", \"written\": \"G5\", \
\"cents\": -7, \"level_db\": -18.2, \"confidence\": 0.30}
  ]
}
";
        assert_eq!(
            notes_json("my \"best\" take.mp3", &two_notes(), None),
            expected
        );

        let nothing = Transcription {
            notes: Vec::new(),
            tuning_hz: 440.0,
        };
        assert!(notes_json("x.mp3", &nothing, None).contains("\"notes\": []\n"));
    }

    #[test]
    fn json_holds_the_rhythm_when_there_is_one() {
        let (found, rhythm) = four_notes();
        let json = notes_json("solo.mp3", &found, Some(&rhythm));
        assert!(json.contains(
            "  \"rhythm\": {\"tempo_bpm\": 120.0, \"other_tempo_bpm\": 60.0, \"feel\": \"swing\", \
             \"swing_ratio\": 1.78, \"beats_per_bar\": 4, \"ticks_per_beat\": 12, \
             \"bar_1_starts\": 1.000},\n"
        ));
        assert!(json.contains(
            "\"confidence\": 0.30, \"bar\": 1, \"beat\": 3, \"tick\": 24, \"ticks\": 30, \
             \"value\": \"half + eighth\"}"
        ));
        assert!(json.contains("\"bar\": 2, \"beat\": 2, \"tick\": 60, \"ticks\": 12"));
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
        assert!(run("a.mp3 --tempo fast")
            .unwrap_err()
            .contains("not a tempo"));
        assert!(run("a.mp3 --tempo 12").unwrap_err().contains("not a tempo"));
        assert!(run("a.mp3 --beats-per-bar 0")
            .unwrap_err()
            .contains("beats in a bar"));
        assert!(run("a.mp3 --feel bouncy")
            .unwrap_err()
            .contains("not a feel"));
        assert!(run("a.mp3 --downbeat soon")
            .unwrap_err()
            .contains("not a time"));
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
