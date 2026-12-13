//! Runs the built `muse` binary and checks what it prints.

use std::process::{Command, Output};

fn muse(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_muse"))
        .args(arguments)
        .output()
        .expect("the muse binary should run")
}

/// Runs a command that should succeed and returns what it printed.
fn output_of(arguments: &[&str]) -> String {
    let output = muse(arguments);
    assert!(
        output.status.success(),
        "muse {arguments:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty(), "nothing should go to stderr");
    String::from_utf8(output.stdout).expect("output should be UTF-8")
}

/// Runs a command that should fail and returns its error message.
fn error_of(arguments: &[&str]) -> String {
    let output = muse(arguments);
    assert_eq!(output.status.code(), Some(2), "muse {arguments:?}");
    assert!(output.stdout.is_empty(), "nothing should go to stdout");
    String::from_utf8(output.stderr).expect("errors should be UTF-8")
}

#[test]
fn identify_names_a_sixth_chord_and_its_other_reading() {
    let expected = "\
Notes: C3 E3 G3 A3

1. C6     C (R)  E (3)  G (5)  A (6)    root position
2. Am7/C  A (R)  C (♭3)  E (5)  G (♭7)  first inversion, ♭3 in the bass
";
    assert_eq!(output_of(&["identify", "C3", "E3", "G3", "A3"]), expected);
    // Bare names and MIDI numbers give the same answer.
    assert_eq!(output_of(&["identify", "C", "E", "G", "A"]), expected);
    assert_eq!(output_of(&["identify", "48", "52", "55", "57"]), expected);
}

#[test]
fn identify_spells_from_the_root_and_from_the_key() {
    let slash = output_of(&["identify", "F#3", "A3", "D4"]);
    assert!(slash.contains("Notes: F♯3 A3 D4"), "{slash}");
    assert!(slash.contains("1. D/F♯"), "{slash}");

    let flats = output_of(&["identify", "Db3", "F3", "Ab3", "Bb3"]);
    assert!(flats.contains("1. D♭6"), "{flats}");
    assert!(flats.contains("2. B♭m7/D♭"), "{flats}");

    let in_e = output_of(&["identify", "G#3", "B3", "D#4", "--key", "E"]);
    assert!(in_e.contains("Key:   E major"), "{in_e}");
    assert!(in_e.contains("1. G♯m"), "{in_e}");

    let half_diminished = output_of(&["identify", "B2", "D3", "F3", "A3"]);
    assert!(half_diminished.contains("1. Bm7♭5"), "{half_diminished}");
    assert!(half_diminished.contains("2. Dm6/B"), "{half_diminished}");

    let dominant = output_of(&["identify", "E3", "G#3", "B3", "D4"]);
    assert!(dominant.contains("1. E7"), "{dominant}");
}

#[test]
fn identify_says_when_there_is_no_chord() {
    let single = output_of(&["identify", "C4"]);
    assert!(
        single.contains("No chord has exactly these notes"),
        "{single}"
    );
}

#[test]
fn chord_shows_tones_and_a_rootless_voicing() {
    let expected = "\
E♭maj7
  Tones:       E♭ (R)  G (3)  B♭ (5)  D (7)
  Voicing:     rootless voicing, type A
  Left hand:   G3 (3)  B♭3 (5)  D4 (7)  F4 (9)
  MIDI:        55 58 62 65
";
    assert_eq!(
        output_of(&["chord", "Ebmaj7", "--voicing", "rootless-a"]),
        expected
    );
}

#[test]
fn chord_offers_every_voicing() {
    let block = output_of(&["chord", "Ebmaj7"]);
    assert!(block.contains("Voicing:     block chord"), "{block}");
    assert!(
        block.contains("Right hand:  E♭3 (R)  G3 (3)  B♭3 (5)  D4 (7)"),
        "{block}"
    );

    let shell = output_of(&["chord", "G7", "--voicing", "shell"]);
    assert!(
        shell.contains("Left hand:   G3 (R)  B3 (3)  F4 (♭7)"),
        "{shell}"
    );

    let rootless_b = output_of(&["chord", "Dm7", "--voicing=rootless-b"]);
    assert!(
        rootless_b.contains("MIDI:        60 64 65 69"),
        "{rootless_b}"
    );

    let split = output_of(&["chord", "Dm9", "--voicing", "split"]);
    assert!(split.contains("Left hand:   D3 (R)  C4 (♭7)"), "{split}");
    assert!(
        split.contains("Right hand:  F4 (♭3)  A4 (5)  E5 (9)"),
        "{split}"
    );

    let inversion = output_of(&["chord", "C", "--inversion", "1"]);
    assert!(
        inversion.contains("Voicing:     first inversion"),
        "{inversion}"
    );
    assert!(inversion.contains("MIDI:        52 55 60"), "{inversion}");
}

#[test]
fn transpose_rewrites_key_and_chords_for_alto() {
    let expected = "\
From concert pitch to alto saxophone (E♭)

Key:     E♭ major  ->  C major
Chords:  E♭maj7  Cm7  Fm7  B♭7
     ->  Cmaj7   Am7  Dm7  G7
";
    assert_eq!(
        output_of(&[
            "transpose",
            "--to",
            "alto",
            "--key",
            "Eb",
            "Ebmaj7",
            "Cm7",
            "Fm7",
            "Bb7"
        ]),
        expected
    );
}

#[test]
fn transpose_works_between_instruments_and_without_a_key() {
    let between = output_of(&["transpose", "--to", "bflat", "--from", "alto", "G7"]);
    assert!(
        between.contains("From alto saxophone (E♭) to B♭ instruments"),
        "{between}"
    );
    assert!(between.contains("->  C7"), "{between}");

    let key_only = output_of(&["transpose", "--to", "tenor", "--key", "Eb"]);
    assert!(key_only.contains("E♭ major  ->  F major"), "{key_only}");
    assert!(!key_only.contains("Chords:"), "{key_only}");
}

#[test]
fn suggest_ranks_the_dominant_first_after_two() {
    let output = output_of(&["suggest", "--key", "Eb", "Ebmaj7", "Cm7", "Fm7"]);
    assert!(output.starts_with("Key:     E♭ major\n"), "{output}");
    assert!(
        output.contains("So far:  E♭maj7 (Imaj7)  Cm7 (vi7)  Fm7 (ii7)"),
        "{output}"
    );
    assert!(
        output.contains("  1. B♭7     V7     Completes the ii–V: the dominant of E♭ major"),
        "{output}"
    );
    assert!(
        output.contains("  2. E7      ♭II7   Tritone substitution"),
        "{output}"
    );
}

#[test]
fn suggest_starts_a_progression_from_nothing() {
    let output = output_of(&["suggest", "--key", "C"]);
    assert!(output.contains("So far:  nothing yet"), "{output}");
    assert!(
        output.contains("  1. Cmaj7  Imaj7   Tonic: start at home"),
        "{output}"
    );
}

#[test]
fn key_shows_signature_scale_and_chords() {
    let expected = "\
E♭ major
  Signature:     3 flats (B♭ E♭ A♭)
  Scale:         E♭ F G A♭ B♭ C D
  Relative key:  C minor
  Seventh chords:
    Imaj7   E♭maj7  E♭ G B♭ D
    ii7     Fm7     F A♭ C E♭
    iii7    Gm7     G B♭ D F
    IVmaj7  A♭maj7  A♭ C E♭ G
    V7      B♭7     B♭ D F A♭
    vi7     Cm7     C E♭ G B♭
    viiø7   Dm7♭5   D F A♭ C
";
    assert_eq!(output_of(&["key", "Eb"]), expected);

    let minor = output_of(&["key", "C", "minor"]);
    assert!(minor.starts_with("C minor\n"), "{minor}");
    assert!(minor.contains("V7        G7"), "{minor}");
}

#[test]
fn help_goes_to_stdout_and_succeeds() {
    assert!(output_of(&[]).contains("Usage:"));
    assert!(output_of(&["--help"]).contains("muse identify <notes>"));
    assert!(output_of(&["chord", "--help"]).contains("--voicing KIND"));
    assert!(output_of(&["transpose", "-h"]).contains("--to INSTRUMENT"));
}

#[test]
fn bad_input_fails_with_a_clear_message() {
    let cases: [(&[&str], &str); 11] = [
        (&["bogus"], "unknown command 'bogus'"),
        (&["identify"], "identify needs some notes"),
        (&["identify", "C3", "H3"], "'H3' is not a note"),
        (&["identify", "C3", "--key", "X"], "'X' is not a key"),
        (&["chord", "Cfoo"], "'Cfoo' is not a chord symbol"),
        (&["chord"], "chord needs exactly one chord symbol"),
        (
            &["chord", "C", "--voicing", "shell"],
            "C has no seventh or sixth",
        ),
        (
            &["chord", "C", "--inversion", "5"],
            "there is no inversion 5",
        ),
        (&["transpose", "Ebmaj7"], "transpose needs --to"),
        (
            &["transpose", "--to", "kazoo", "C"],
            "'kazoo' is not an instrument",
        ),
        (&["suggest", "Dm7"], "suggest needs --key"),
    ];
    for (arguments, expected) in cases {
        let message = error_of(arguments);
        assert!(
            message.contains(expected),
            "muse {arguments:?} said: {message}"
        );
        assert!(message.starts_with("muse: "), "{message}");
    }
}

#[test]
fn unknown_options_are_rejected() {
    let message = error_of(&["identify", "C3", "E3", "G3", "--kee", "C"]);
    assert!(message.contains("unknown option '--kee'"), "{message}");
    let message = error_of(&["suggest", "--key"]);
    assert!(
        message.contains("option '--key' needs a value"),
        "{message}"
    );
}

/// Saves the synthetic saxophone phrase as an MP3 in the temporary folder, using the `lame`
/// encoder. Returns `None` if `lame` is not installed, since Muse itself only reads MP3s.
fn phrase_as_mp3(name: &str) -> Option<std::path::PathBuf> {
    notes_as_mp3(name, &muse_transcribe::testing::jazz_phrase())
}

/// Saves notes played by the synthetic saxophone as an MP3, as [`phrase_as_mp3`] does.
fn notes_as_mp3(
    name: &str,
    phrase: &[muse_transcribe::testing::SynthNote],
) -> Option<std::path::PathBuf> {
    use muse_transcribe::testing::{render, write_wav, SaxLike};

    let folder = std::env::temp_dir();
    let wav = folder.join(format!("muse-{name}-{}.wav", std::process::id()));
    let mp3 = wav.with_extension("mp3");

    let seconds = phrase.last().map_or(1.0, |note| note.start + note.seconds) + 1.0;
    let sound = render(phrase, seconds, &SaxLike::lifelike(44_100));
    write_wav(&wav, &sound, 44_100).expect("the WAV should be written");

    let encoded = Command::new("lame")
        .args(["--quiet", "-b", "128"])
        .arg(&wav)
        .arg(&mp3)
        .status();
    let _ = std::fs::remove_file(&wav);
    match encoded {
        Ok(status) if status.success() => Some(mp3),
        _ => None,
    }
}

#[test]
fn detect_finds_the_notes_of_an_mp3_and_saves_them() {
    let Some(mp3) = phrase_as_mp3("detect") else {
        eprintln!("skipped: the lame MP3 encoder is not installed");
        return;
    };
    let json = mp3.with_extension("json");
    let midi = mp3.with_extension("mid");
    let score = mp3.with_extension("score.mid");
    let curve = mp3.with_extension("csv");
    let path = |file: &std::path::Path| file.to_str().expect("a UTF-8 path").to_string();

    let printed = output_of(&[
        "detect",
        &path(&mp3),
        "--json",
        &path(&json),
        "--midi",
        &path(&midi),
        "--score-midi",
        &path(&score),
        "--curve",
        &path(&curve),
    ]);
    let saved_json = std::fs::read_to_string(&json).expect("the JSON should be saved");
    let saved_midi = std::fs::read(&midi).expect("the MIDI file should be saved");
    let saved_score = std::fs::read(&score).expect("the score MIDI file should be saved");
    let saved_curve = std::fs::read_to_string(&curve).expect("the curve should be saved");
    for file in [&mp3, &json, &midi, &score, &curve] {
        let _ = std::fs::remove_file(file);
    }

    assert!(printed.contains("44100 Hz, one channel"), "{printed}");
    assert!(
        printed.contains("Instrument:  alto saxophone (E♭)"),
        "{printed}"
    );
    assert!(printed.contains("Notes:       39 found"), "{printed}");
    assert!(
        printed.contains("Range:       E♭3 to E♭5 sounding, C4 to C6 written"),
        "{printed}"
    );
    assert!(
        printed.contains("Saved the notes as played, as MIDI, in "),
        "{printed}"
    );
    assert!(
        printed.contains("Saved the notes as written, as MIDI, in "),
        "{printed}"
    );

    // The beat: 140 a minute, swung, eight bars, with the first note on beat 2 of bar 1.
    assert!(
        printed.contains("Tempo:       140 beats a minute (worked out"),
        "{printed}"
    );
    assert!(
        printed.contains("Feel:        swung eighth notes"),
        "{printed}"
    );
    assert!(printed.contains("Bars:        8 of 4 beats"), "{printed}");
    // Every note is where it was written and as long: the phrase has eighth notes, quarter
    // notes, half notes, a dotted half, a triplet and a run of sixteenth notes.
    let number_after = |key: &str| -> Vec<u32> {
        saved_json
            .split(key)
            .skip(1)
            .map(|rest| {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().expect("a number")
            })
            .collect()
    };
    let composed = muse_transcribe::testing::jazz_phrase_at(140.0, 2.0 / 3.0).written;
    let places: Vec<(u32, u32)> = number_after("\"tick\": ")
        .into_iter()
        .zip(number_after("\"ticks\": "))
        .collect();
    let wanted: Vec<(u32, u32)> = composed
        .iter()
        .map(|note| (note.tick, note.ticks))
        .collect();
    assert_eq!(places, wanted);
    assert!(saved_json.contains("\"value\": \"triplet eighth\""));
    assert!(saved_json.contains("\"value\": \"16th\""));
    assert!(saved_json.contains("\"value\": \"dotted half\""));
    // The score file is at 140 beats a minute: 428,571 microseconds a beat.
    assert_eq!(&saved_score[..4], b"MThd");
    assert_eq!(
        &saved_score[22..29],
        &[0x00, 0xFF, 0x51, 0x03, 0x06, 0x8A, 0x1B]
    );

    // The same notes, in the same order, as were played.
    let played: Vec<u8> = muse_transcribe::testing::jazz_phrase()
        .iter()
        .map(|note| note.midi as u8)
        .collect();
    let found: Vec<u8> = saved_json
        .split("\"midi\": ")
        .skip(1)
        .map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().expect("a MIDI number")
        })
        .collect();
    assert_eq!(found, played);

    assert_eq!(&saved_midi[..4], b"MThd");
    // One note-on and one note-off, three bytes each plus a time, for every note.
    assert!(saved_midi.len() > 39 * 8);
    assert!(saved_curve.starts_with("seconds,hz,midi,clarity,level_db\n"));
    assert!(saved_curve.lines().count() > 1400);
}

#[test]
fn detect_takes_the_beat_it_is_given() {
    // A plain tune at 66 beats a minute is easily read at double speed. Told the tempo, where
    // a bar starts and that the eighth notes are even, it is written as it was composed.
    let tune = muse_transcribe::testing::plain_tune_at(66.0);
    let Some(mp3) = notes_as_mp3("given", &tune.notes) else {
        eprintln!("skipped: the lame MP3 encoder is not installed");
        return;
    };
    let path = mp3.to_str().expect("a UTF-8 path").to_string();
    let json = mp3.with_extension("json");
    let printed = output_of(&[
        "detect",
        &path,
        "--tempo",
        "66",
        "--downbeat",
        "0.3",
        "--feel",
        "straight",
        "--json",
        json.to_str().expect("a UTF-8 path"),
    ]);
    let saved_json = std::fs::read_to_string(&json).expect("the JSON should be saved");
    let _ = std::fs::remove_file(&mp3);
    let _ = std::fs::remove_file(&json);

    assert!(
        printed.contains("Tempo:       66 beats a minute (as given)"),
        "{printed}"
    );
    assert!(
        printed.contains("Feel:        straight eighth notes (as given)"),
        "{printed}"
    );
    assert!(
        printed.contains("Bars:        16 of 4 beats; bar 1 starts at 0:00.30 (from the downbeat"),
        "{printed}"
    );
    let ticks: Vec<u32> = saved_json
        .split("\"tick\": ")
        .skip(1)
        .map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().expect("a number")
        })
        .collect();
    let wanted: Vec<u32> = tune.written.iter().map(|note| note.tick).collect();
    assert_eq!(ticks, wanted, "{printed}");
}

#[test]
fn detect_can_read_part_of_a_recording() {
    let Some(mp3) = phrase_as_mp3("part") else {
        eprintln!("skipped: the lame MP3 encoder is not installed");
        return;
    };
    let path = mp3.to_str().expect("a UTF-8 path").to_string();
    // From 4.0 s to 5.2 s holds the end of a long G4 and then B♭4 tongued three times.
    let printed = output_of(&[
        "detect", &path, "--from", "4", "--to", "5.2", "--tuning", "440",
    ]);
    let _ = std::fs::remove_file(&mp3);

    assert!(
        printed.contains("Part:        0:04.00 to 0:05.20"),
        "{printed}"
    );
    assert!(
        printed.contains("Tuning:      A = 440.0 Hz (as given)"),
        "{printed}"
    );
    assert!(printed.contains("Notes:       4 found"), "{printed}");
    assert!(
        printed.contains("Tempo:       not worked out (too few notes to find a beat)"),
        "{printed}"
    );
    assert!(
        printed.contains("0:04.58"),
        "times count from the start of the file: {printed}"
    );
}

#[test]
fn detect_explains_a_file_that_is_not_an_mp3() {
    let file = std::env::temp_dir().join(format!("muse-not-audio-{}.mp3", std::process::id()));
    std::fs::write(&file, "These are words, not sound.").expect("the file should be written");
    let message = error_of(&["detect", file.to_str().expect("a UTF-8 path")]);
    let _ = std::fs::remove_file(&file);
    assert!(
        message.contains("could not be read as an MP3") || message.contains("no sound in it"),
        "{message}"
    );
}

/// Saves a synthetic band playing a chord progression as an MP3, as [`phrase_as_mp3`] does.
fn changes_as_mp3(name: &str, chords: &[&str]) -> Option<std::path::PathBuf> {
    use muse_transcribe::testing::{chord_recording, write_wav, Playing};

    let folder = std::env::temp_dir();
    let wav = folder.join(format!("muse-{name}-{}.wav", std::process::id()));
    let mp3 = wav.with_extension("mp3");
    let recording = chord_recording(chords, 120.0, Playing::Band);
    write_wav(&wav, &recording.sound, recording.sample_rate).expect("the WAV should be written");

    let encoded = Command::new("lame")
        .args(["--quiet", "-b", "128"])
        .arg(&wav)
        .arg(&mp3)
        .status();
    let _ = std::fs::remove_file(&wav);
    match encoded {
        Ok(status) if status.success() => Some(mp3),
        _ => None,
    }
}

#[test]
fn chords_reads_the_changes_of_an_mp3_and_saves_them() {
    let changes = ["Dm7", "G7", "Cmaj7", "Am7", "Dm7", "G7", "Cmaj7", "Cmaj7"];
    let Some(mp3) = changes_as_mp3("chords", &changes) else {
        eprintln!("skipped: the lame MP3 encoder is not installed");
        return;
    };
    let json = mp3.with_extension("json");
    let path = mp3.to_str().expect("a UTF-8 path").to_string();
    let json_path = json.to_str().expect("a UTF-8 path").to_string();

    // Nothing is given: the tempo, the bar line and the key are all worked out.
    let output = output_of(&["chords", &path, "--json", &json_path]);
    let saved = std::fs::read_to_string(&json);
    let _ = std::fs::remove_file(&json);
    assert!(output.contains("Tempo  120 bpm (worked out"), "{output}");
    assert!(
        output.contains("Bars   8 of 4 beats; bar 1 starts at 0:00.3"),
        "{output}"
    );
    assert!(output.contains("Key    C major (worked out)"), "{output}");
    assert!(
        output.contains("1  | Dm7   | G7    | Cmaj7 | Am7   |\n"),
        "{output}"
    );
    assert!(
        output.contains("5  | Dm7   | G7    | Cmaj7 | %     |\n"),
        "{output}"
    );
    assert!(output.contains("  2  0:02.3"), "{output}");
    assert!(output.contains("G7     V7  "), "{output}");
    assert!(output.contains("Saved the chart as JSON in "), "{output}");
    let saved = saved.expect("the JSON should be saved");
    assert!(saved.contains("\"key\": \"C major\""), "{saved}");
    assert!(saved.contains("\"bar\": 8, "), "{saved}");
    assert!(
        saved.contains("\"chord\": \"Am7\", \"numeral\": \"vi7\""),
        "{saved}"
    );

    // What is given is used and said to be given; chords are spelled for the key.
    let given = output_of(&[
        "chords",
        &path,
        "--tempo",
        "120",
        "--downbeat",
        "2.3",
        "--key",
        "C",
    ]);
    assert!(given.contains("Tempo  120 bpm (as given)"), "{given}");
    assert!(given.contains("(bar line as given)"), "{given}");
    assert!(given.contains("Key    C major (as given)"), "{given}");
    assert!(
        given.contains("1  | Dm7   | G7    | Cmaj7 | Am7   |\n"),
        "{given}"
    );

    // Part of the recording: the third and fourth bars, at their times in the whole. Too
    // little happens in two bars to find a tempo from, so it has to be given.
    let part = ["chords", &path, "--from", "4.2", "--to", "8.25"];
    let unaided = output_of(&part);
    assert!(
        unaided.contains("Reading from 0:04.20 to 0:08.25"),
        "{unaided}"
    );
    assert!(unaided.contains("No beat could be found"), "{unaided}");
    let aided = output_of(&[&part[..], &["--tempo", "120", "--downbeat", "4.3"]].concat());
    let _ = std::fs::remove_file(&mp3);
    assert!(
        aided.contains("Bars   2 of 4 beats; bar 1 starts at 0:04.30"),
        "{aided}"
    );
    assert!(aided.contains("1  | Cmaj7 | Am7   |\n"), "{aided}");
}

#[test]
fn chords_explains_what_is_wrong_with_its_arguments() {
    assert!(error_of(&["chords"]).contains("chords needs one MP3 file"));
    assert!(error_of(&["chords", "a.mp3", "--tempo", "9"]).contains("'9' is not a tempo"));
    assert!(error_of(&["chords", "a.mp3", "--key", "H"]).contains("H"));
    assert!(error_of(&["chords", "a.mp3", "--feel", "swing"]).contains("unknown option '--feel'"));
    assert!(error_of(&["chords", "no-such-file.mp3"]).contains("could not be opened"));
    assert!(output_of(&["chords", "--help"]).starts_with("muse chords <recording.mp3>"));
    assert!(output_of(&[]).contains("muse chords <recording.mp3>"));
}
