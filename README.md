# MuseScore

Muse is a planned desktop application for studying and practising music: it shows and plays
scores with a metronome, names and suggests chords on a piano keyboard, displays recordings as
spectrograms, and transcribes an MP3 of a single piano or alto saxophone into a lead sheet with
chord symbols above the bars. It will be a Tauri application with its core written in Rust.

Two pieces are built, both used from the command line: the music theory library, and note
detection for an MP3 of an alto saxophone. The application itself is not started. This
repository holds:

- [DESIGN.md](DESIGN.md): the design document, covering feasibility, architecture, each feature
  and the order of work.
- [mockups/](mockups/): interactive mockups of the Transcribe, Score and Chords screens. See
  [mockups/README.md](mockups/README.md) for how to open them.
- [crates/muse-theory](crates/muse-theory/): chord identification, voicings, transposition for
  transposing instruments and jazz chord suggestions, with no dependencies.
- [crates/muse-audio](crates/muse-audio/): reads an MP3 into samples.
- [crates/muse-transcribe](crates/muse-transcribe/): follows the pitch of a recording of one
  instrument and turns it into notes.
- [crates/muse-cli](crates/muse-cli/): the `muse` command-line tool built on these.

## Trying the command-line tool

```bash
cargo run -p muse-cli -- identify C3 E3 G3 A3
```

```bash
cargo run -p muse-cli -- chord Ebmaj7 --voicing rootless-a
```

```bash
cargo run -p muse-cli -- transpose --to alto --key Eb Ebmaj7 Cm7 Fm7 Bb7
```

```bash
cargo run -p muse-cli -- suggest --key Eb Ebmaj7 Cm7 Fm7
```

## Finding the notes in a saxophone recording

Put an MP3 of an alto saxophone playing alone in this folder (MP3s are ignored by git) and run:

```bash
cargo run --release -p muse-cli -- detect solo.mp3 --midi solo.mid
```

It lists each note with its time, at sounding pitch and as written for the alto, and saves a
MIDI file to listen to. Times are in seconds: working out the beat and the bars comes later.
So far this has only been checked against test recordings whose notes are known, not against
a real performance; see section 7.2 of the design document for the results.

`cargo run -p muse-cli -- --help` lists every command, and `cargo test --workspace` runs the tests.
