//! Writes the synthetic saxophone test phrase as a WAV file and prints the notes in it.
//!
//! Turn the WAV into an MP3 with any encoder to try `muse detect` from start to finish on a
//! recording whose notes are known:
//!
//! ```text
//! cargo run -p muse-transcribe --example sax_phrase -- phrase.wav
//! lame phrase.wav phrase.mp3
//! cargo run -p muse-cli -- detect phrase.mp3
//! ```
//!
//! Options after the file name: `--reverb AMOUNT` (0 to 0.5), `--vibrato CENTS`,
//! `--breath AMOUNT` (0 to 1), `--tuning HZ`, `--rate HZ`.

use std::path::Path;
use std::process::ExitCode;

use muse_transcribe::testing::{jazz_phrase, render, write_wav, SaxLike};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let Some((path, options)) = arguments.split_first() else {
        eprintln!("usage: sax_phrase <output.wav> [--reverb AMOUNT] [--vibrato CENTS] [--breath AMOUNT] [--tuning HZ] [--rate HZ]");
        return ExitCode::from(2);
    };

    let mut rate = 44_100u32;
    let mut settings: Vec<(&str, f32)> = Vec::new();
    for pair in options.chunks(2) {
        let [name, value] = pair else {
            eprintln!("option '{}' needs a value", pair[0]);
            return ExitCode::from(2);
        };
        let Ok(number) = value.parse::<f32>() else {
            eprintln!("'{value}' is not a number");
            return ExitCode::from(2);
        };
        if name == "--rate" {
            rate = number as u32;
        } else {
            settings.push((name.as_str(), number));
        }
    }

    let mut voice = SaxLike::lifelike(rate);
    for (name, number) in settings {
        match name {
            "--reverb" => voice.reverb = number,
            "--vibrato" => voice.vibrato_cents = number,
            "--breath" => voice.breath = number,
            "--tuning" => voice.tuning_hz = number,
            other => {
                eprintln!("unknown option '{other}'");
                return ExitCode::from(2);
            }
        }
    }

    let phrase = jazz_phrase();
    let seconds = phrase.last().map_or(1.0, |note| note.start + note.seconds) + 1.0;
    let sound = render(&phrase, seconds, &voice);
    if let Err(error) = write_wav(Path::new(path), &sound, rate) {
        eprintln!("could not write '{path}': {error}");
        return ExitCode::from(1);
    }

    println!("start,seconds,midi");
    for note in &phrase {
        println!("{:.3},{:.3},{}", note.start, note.seconds, note.midi);
    }
    ExitCode::SUCCESS
}
