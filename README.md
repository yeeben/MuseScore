# MuseScore

Muse is a desktop application for studying and practising music. When finished it will show and
play scores with a metronome, name and suggest chords on a piano keyboard, display recordings as
spectrograms, and transcribe an MP3 of a single piano or alto saxophone into a lead sheet with
chord symbols above the bars. It is a Tauri application with its core written in Rust.

Three pieces are built: the music theory library, note detection for an MP3 of an alto
saxophone (both usable from the command line), and the application window with its first
screen, Chords. The Transcribe and Score screens are placeholders. This repository holds:

- [DESIGN.md](DESIGN.md): the design document, covering feasibility, architecture, each feature
  and the order of work.
- [mockups/](mockups/): interactive mockups of the Transcribe, Score and Chords screens. See
  [mockups/README.md](mockups/README.md) for how to open them.
- [crates/muse-theory](crates/muse-theory/): chord identification, voicings, transposition for
  transposing instruments and jazz chord suggestions, with no dependencies.
- [crates/muse-audio](crates/muse-audio/): reads an MP3 into samples.
- [crates/muse-transcribe](crates/muse-transcribe/): follows the pitch of a recording of one
  instrument, turns it into notes, and works out the beat and each note's value.
- [crates/muse-cli](crates/muse-cli/): the `muse` command-line tool built on these.
- [app/src-tauri](app/src-tauri/): the application. A Tauri 2 shell whose commands hand the
  window everything it shows, straight from `muse-theory`.
- [app/ui](app/ui/): what the window draws. Plain HTML, CSS and JavaScript with no build step
  and no music logic of its own.

## Running the app

```bash
cargo run -p muse-app
```

This builds the app and opens the Muse window on the Chords screen. It needs Rust 1.87 or newer
and, on macOS, the Xcode command-line tools; nothing else has to be installed. The first build
compiles Tauri and takes a few minutes.

On the Chords screen you can:

- click piano keys to name the chord they make, in the key you choose;
- build a chord from a root, a quality and a voicing (inversions, shell, rootless A and B, two
  hands), shown with the left hand in blue and the right in amber;
- collect a progression with roman numerals, play it, or start from a ii–V–I, a turnaround or
  a jazz blues;
- see what could come next, with the reason for each suggestion.

The files in `app/ui` are built into the app, so after changing one, run the command again.

The Tauri command-line tool is optional and only needed for two things: `cargo tauri dev`,
which reloads the window when a file in `app/ui` changes, and `cargo tauri build`, which makes
`Muse.app`. Both are run from `app/src-tauri`. To get the tool:

```bash
cargo install tauri-cli --version "^2" --locked
```

Neither of those two commands has been tried on this project yet.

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

It lists each note at sounding pitch and as written for the alto, with the bar and beat it
falls on and its note value (quarter, eighth, triplet eighth, 16th and so on), and saves a
MIDI file of what was played to listen to. The tempo, whether the eighth notes are swung and
where the bars fall are worked out from the notes.

Some of that only a listener can settle. If the tempo comes out at half or double speed, or
the bar lines are a beat or two out, give them:

```bash
cargo run --release -p muse-cli -- detect solo.mp3 --tempo 132 --downbeat 2.4 --score-midi solo-score.mid
```

`--downbeat` is the time in seconds of the first beat of any bar, `--beats-per-bar` sets a
time signature other than four beats, and `--feel swing` or `--feel straight` overrides the
swing that was measured. `--score-midi` saves the notes on the beat at the tempo found; open
that file in a notation program to see the rhythm as sheet music.

So far this has only been checked against test recordings whose notes and rhythm are known,
not against a real performance; see sections 7.2, 7.4 and 7.5 of the design document for the
results.

`cargo run -p muse-cli -- --help` lists every command, and `cargo test --workspace` runs the tests.
