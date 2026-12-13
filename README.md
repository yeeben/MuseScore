# MuseScore

Muse is a desktop application for studying and practising music. It takes an MP3, finds its
bars and the likely chord of each, and shows them as a chord chart you can transpose and play
along with. It also names, builds and suggests chords on a piano keyboard. It is a Tauri
application with its core written in Rust.

> **Change of direction (design draft 8).** The goal of transcription is now the likely chord
> of each bar, shown as a chord chart, instead of the notes that were played. The Score screen
> is now that chart, and [`muse chords`](#finding-the-chords-of-a-recording) prints the same
> reading from the command line. The Transcribe screen was built for the earlier goal and
> still shows detected notes; a chord cannot be corrected by hand yet. See "Changes in draft
> 8" and section 7.7 of the [design document](DESIGN.md).

## What works today

| Part | State |
|------|-------|
| **Chords screen**: name the chord on the keyboard, build chords in a voicing, collect a progression, see what could come next | Built |
| **Transcribe screen**: an MP3 as a spectrogram with the detected notes and the beat drawn on it, and both can be corrected | Built for alto saxophone |
| **Score screen**: the chords of the open recording as a chart, one chord to a bar, for any of five instruments, following the recording as it plays, with loop and export | Built |
| **`muse` command-line tool**: the chord tools and note detection without the app | Built |
| **The chord of each bar of an MP3** (`muse chords`): tempo, bar lines, key and a chord chart, from the command line | Built |
| Piano transcription | Not built |
| Correcting a chord by hand, and chords on the Transcribe screen, which still shows notes | Not built |
| Saving a project: corrections last until another recording is opened or the app is closed | Not built |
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
5. Press **Show chord chart** to see the recording's chords on the Score screen.

Scroll to move along the recording, pinch or Ctrl-scroll to zoom, and drag to pan. With the
picture focused, Space plays and pauses, the up and down arrows change the selected note's
pitch, and Delete removes it.

### Score

The Score screen shows the chords of the recording that is open in Transcribe: a page with the
bars four to a line and the likely chord of each. The chords are worked out from the sound
itself, not from the notes Transcribe finds, the first time the screen is shown; a long
recording takes a few seconds. It is the same reading `muse chords` prints.

- **Reading it:** `%` repeats the bar before, `N.C.` is a bar with too little sound to tell,
  and a chord drawn lighter is a guess. Point at a bar for its time in the recording, how
  sure it is and what else it could be. Tick **Roman numerals** to see each chord's place in
  the key.
- **Written for:** concert pitch, alto, tenor or baritone saxophone, or B♭ instruments
  (trumpet, clarinet). The chord symbols and the key move together. The sound and the
  keyboard below the page stay at sounding pitch.
- **A bar's chord:** choose a bar and its chord is on the keyboard, with the alternatives
  beside it. Press one to hear it and see its keys; **Open in Chords** takes it to the Chords
  screen.
- **Playing:** **Play** plays the recording while the chart follows it. Tick **Chords** to
  hear each bar's chord with it (or untick **Recording** to hear the chords alone),
  **Click** for a click on every beat, and **Count in** for a bar of clicks first. Click a
  bar, or use the arrow keys, to start from there; Space plays and pauses.
- **Practising a passage:** tick **Loop bars** and give the first and last bar, or hold Shift
  and choose a bar to loop from the marked bar to it. That passage of the recording plays
  round and round.
- **When the bars are wrong:** the tempo can come out half or double what you would count,
  and the bar line a beat out. **Count it at …** takes the other tempo, **Beats in a bar**
  sets three or any other number, and **Bar line** moves every bar a beat earlier or later.
  You can also choose the **Key**. **Work it out again** forgets these. A chord itself cannot
  be changed yet.
- **Saving:** **Save MusicXML** (bars of slashes with the chord symbols, written for the
  chosen instrument, for notation programs), **Save as text**, and **Print or save PDF**.

### Chords

- Click piano keys to name the chord they make, in the key you choose.
- Build a chord from a root, a quality and a voicing (inversions, shell, rootless A and B, two
  hands), shown with the left hand in blue and the right in amber.
- Collect a progression with roman numerals, play it, or start from a ii–V–I, a turnaround or
  a jazz blues.
- See what could come next, with the reason for each suggestion.

## The command-line tool

The `muse` tool does the chord work, reads the chords of a recording and detects notes,
without the app.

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

### Finding the chords of a recording

Put an MP3 anywhere in this folder (MP3s are ignored by git) and run:

```bash
cargo run -p muse-cli -- chords mp3/tune.mp3
```

It finds the tempo, the bar lines and the key, and prints the likely chord of each bar as a
chart, four bars to a line:

```text
Tempo  120 bpm (worked out; it could also be 60: give --tempo to settle it)
Bars   8 of 4 beats; bar 1 starts at 0:00.30 (bar line worked out from where the chords change; give --downbeat to settle it)
Key    C major (worked out)

1  | Dm7   | G7    | Cmaj7 | Am7   |
5  | Dm7   | G7    | Cmaj7 | %     |

Bar  Starts    Chord  In     Sure  Could also be
  1  0:00.30   Dm7    ii7     100  Dm, D7, Dm6
  2  0:02.30   G7     V7      100  Gmaj7, G, Dm6
  3  0:04.30   Cmaj7  Imaj7   100  C, Em7, C7
  4  0:06.30   Am7    vi7     100  C6, Am, Cmaj7
```

(That is one of the test recordings, which is why every bar is sure.)

Below the chart is a line for every bar: when it starts, its chord, the chord's roman numeral
in the key, how far it stood clear of any different chord (Sure, 0 to 100) and what else the
bar could be. In the chart `%` repeats the bar before, `N.C.` is a bar with no chord, and `?`
marks a close call.

The chord is read from how a bar's sound is shared between the twelve note names, not from
individual notes, so it works on a band, a piano or one instrument outlining the chords. How
good it is depends on which:

- **With accompaniment** the chords are played, and on test recordings of a walking bass and
  chords every bar came out on the right root.
- **One instrument alone** only implies its chords. On a saxophone solo over a standard,
  about three bars in five came out on the right root, and four in five had the right root
  among the chord and its alternatives. Treat those charts as a good first draft.

[DESIGN.md](DESIGN.md) section 7.7 has the measurements.

Some of it only a listener can settle, so each part can be given instead:

```bash
cargo run -p muse-cli -- chords mp3/tune.mp3 --tempo 132 --downbeat 2.4 --key Eb
```

- `--tempo`: beats a minute. Muse settles on the tempo at which the chords change about once
  a bar, so a tune whose chords each last two bars is read at half the tempo you would count.
- `--downbeat`: the time in seconds of the first beat of any bar.
- `--beats-per-bar`: 4 unless given.
- `--key`: spells the chords and favours those that belong to the key. A blues is usually
  read a fourth too high without it.
- `--tuning`: the frequency of A, for a recording that is not at 440.
- `--from` and `--to`: read part of the recording.
- `--json FILE`: also save the chart as JSON.

### Finding the notes in a saxophone recording

Put an MP3 of an alto saxophone playing alone in this folder and run:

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
- [crates/muse-transcribe](crates/muse-transcribe/): finds the bars of a recording and the
  likely chord of each. For one instrument it also follows the pitch, turns it into notes,
  and works out the beat and each note's value.
- [crates/muse-analysis](crates/muse-analysis/): the spectrogram, with one row for each third
  of a semitone from C1 to C8, and what is read from it for chords: how the sound is shared
  between the twelve note names, and where notes start.
- [crates/muse-score](crates/muse-score/): writes a chord chart as MusicXML for any instrument.
  It also lays a melody out in bars and writes it as MusicXML and as MIDI.
- [crates/muse-cli](crates/muse-cli/): the `muse` command-line tool built on these.
- [app/src-tauri](app/src-tauri/): the application. A Tauri 2 shell whose commands hand the
  window everything it shows, straight from the crates above.
- [app/ui](app/ui/): what the window draws. Plain HTML, CSS and JavaScript with no framework,
  no build step and no music logic of its own.
- [app/ui/vendor](app/ui/vendor/README.md): Verovio, the engraver that drew the lead sheet the
  Score screen used to show. Nothing loads it now that the screen is a chord chart; it is a
  copy of the published file (7.4 MB, LGPL-3.0).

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

To see how well the chords of known progressions are read, with nothing given:

```bash
cargo test -p muse-transcribe measure_chords -- --ignored --nocapture
```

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
