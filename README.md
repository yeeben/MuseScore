# MuseScore

Muse is a desktop application for studying and practising music. It turns an MP3 of an alto
saxophone into a lead sheet you can check, correct, transpose and play along with, and it
names, builds and suggests chords on a piano keyboard. It is a Tauri application with its core
written in Rust.

## What works today

| Part | State |
|------|-------|
| **Chords screen**: name the chord on the keyboard, build chords in a voicing, collect a progression, see what could come next | Built |
| **Transcribe screen**: an MP3 as a spectrogram with the detected notes and the beat drawn on it, and both can be corrected | Built for alto saxophone |
| **Score screen**: the corrected notes as a read-only lead sheet for any of five instruments, with metronome, loop and export | Built, without chord symbols |
| **`muse` command-line tool**: the chord tools and note detection without the app | Built |
| Piano transcription | Not built |
| Chord symbols worked out from the melody | Not built |
| Saving a project: corrections last until another recording is opened or the app is closed | Not built |
| Opening a MusicXML file in the Score screen | Not built |
| Sound from Rust: the app's piano, click and playback come from the web view for now | Not built |

Two things to know before relying on it:

- **Note detection has not yet been tried on a recording of a real saxophone playing alone.**
  It is measured against test recordings whose notes and rhythm are known (sections 7.2, 7.4
  and 7.5 of the [design document](DESIGN.md)). It reads one note at a time: where chords,
  a backing track or other instruments sound together, most notes come out missing or marked
  unsure.
- **The screens were checked in a browser, not in the app window.** The app builds and its
  window opens, but the file and save dialogs and printing to PDF have not been tried there.

## Running the app

```bash
cargo run -p muse-app
```

This builds the app and opens the Muse window on the Chords screen. It needs Rust 1.87 or newer
and, on macOS, the Xcode command-line tools; nothing else has to be installed and nothing is
fetched when it runs. The first build compiles Tauri and takes a few minutes.

### Transcribe

1. Press **Choose MP3 file** and pick a recording of an alto saxophone playing alone. Muse
   reads it, finds the notes and the beat, and draws the spectrogram: time runs left to
   right, pitch bottom to top against a piano keyboard, and loudness is the colour.
2. Check what was found. Each note is an amber bar, and an unsure note is a dashed outline.
   A right note sits on a bright line of the picture. Blue lines are the beats, and the
   numbered ones are bar lines.
3. Correct it:
   - **A note:** click it, then raise or lower it, move its start or end, or delete it.
     In **Add notes** mode a click on the picture adds a note at that pitch.
   - **Many notes:** **Hide unsure notes** takes them out of the beat and the score at once.
   - **The beat:** set the tempo (or take the other likely tempo, usually half or double, in
     one click), move the bar line a beat earlier or later, change the beats in a bar, and
     choose swung or straight eighth notes.
   - **Undo all corrections** goes back to what was detected.
4. Press **Play** to hear the recording with a moving cursor, and tick **Play detected
   notes** to hear the notes on top of it.
5. Press **Engrave lead sheet** to open the result on the Score screen.

Scroll to move along the recording, pinch or Ctrl-scroll to zoom, and drag to pan. With the
picture focused, Space plays and pauses, the up and down arrows change the selected note's
pitch, and Delete removes it.

### Score

The score is engraved afresh from the transcription each time the screen opens, so it always
matches the Transcribe screen. It cannot be edited: a wrong note is corrected in Transcribe.

- **Written for:** concert pitch, alto, tenor or baritone saxophone, or B♭ instruments
  (trumpet, clarinet). The notes and the key signature move together. The sound and the
  keyboard below the page stay at sounding pitch.
- **Key:** worked out from the notes. A short melody often fits two keys, so you can choose
  the key instead.
- **Playing:** a metronome with an accent on the first beat, the tune played along, tempo
  from 40% to 200%, and an optional one-bar count-in. Swung eighth notes are written evenly
  and played swung.
- **Practising a passage:** tick **Loop bars** and give the first and last bar. Click a note
  or a bar to start from there. The note sounding is coloured on the page and lit on the
  keyboard.
- **Saving:** **Save MusicXML** (written for the chosen instrument, and editable in a
  notation program), **Save MIDI** (the notes that sound), and **Print or save PDF**.

### Chords

- Click piano keys to name the chord they make, in the key you choose.
- Build a chord from a root, a quality and a voicing (inversions, shell, rootless A and B, two
  hands), shown with the left hand in blue and the right in amber.
- Collect a progression with roman numerals, play it, or start from a ii–V–I, a turnaround or
  a jazz blues.
- See what could come next, with the reason for each suggestion.

## The command-line tool

The `muse` tool does the chord work and the note detection without the app.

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

### Finding the notes in a saxophone recording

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

`cargo run -p muse-cli -- --help` lists every command.

## Working on the code

### What is where

- [DESIGN.md](DESIGN.md): the design document, covering feasibility, architecture, each feature,
  what was measured and the order of work.
- [mockups/](mockups/): interactive mockups of the three screens. See
  [mockups/README.md](mockups/README.md) for how to open them.
- [crates/muse-theory](crates/muse-theory/): chord identification, voicings, transposition for
  transposing instruments and jazz chord suggestions, with no dependencies.
- [crates/muse-audio](crates/muse-audio/): reads an MP3 into samples.
- [crates/muse-transcribe](crates/muse-transcribe/): follows the pitch of a recording of one
  instrument, turns it into notes, and works out the beat and each note's value.
- [crates/muse-analysis](crates/muse-analysis/): the spectrogram, with one row for each third
  of a semitone from C1 to C8.
- [crates/muse-score](crates/muse-score/): lays a melody out in bars and writes it as MusicXML
  for any instrument, and as MIDI.
- [crates/muse-cli](crates/muse-cli/): the `muse` command-line tool built on these.
- [app/src-tauri](app/src-tauri/): the application. A Tauri 2 shell whose commands hand the
  window everything it shows, straight from the crates above.
- [app/ui](app/ui/): what the window draws. Plain HTML, CSS and JavaScript with no framework,
  no build step and no music logic of its own.
- [app/ui/vendor](app/ui/vendor/README.md): Verovio, the engraver that draws the score. It is
  a copy of the published file (7.4 MB, LGPL-3.0), kept here so the app works offline.

### Tests and checks

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo fmt --all -- --check
```

The app's commands are tested the way the window calls them: by name, with JSON arguments,
through Tauri's own command handler.

### Changing the screens

The files in `app/ui` are built into the app, so after changing one, run the app again. To
work on them in an ordinary browser instead, run the development bridge and open
<http://127.0.0.1:4174>:

```bash
cargo run -p muse-app --example web_bridge -- recording.mp3
```

It serves `app/ui` as it is on disk, answers the same commands as the app and applies the
same content security policy. There are no file dialogs in a browser: **Choose MP3 file**
opens the recording named on the command line, and the save buttons write to the system's
temporary folder.

The Tauri command-line tool is optional and only needed for two things: `cargo tauri dev`,
which reloads the window when a file in `app/ui` changes, and `cargo tauri build`, which makes
`Muse.app`. Both are run from `app/src-tauri`. To get the tool:

```bash
cargo install tauri-cli --version "^2" --locked
```

Neither of those two commands has been tried on this project yet.
