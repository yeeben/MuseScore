# Muse — Design Document

**Status:** Draft 7. Implemented so far: phase 1 (`muse-theory` and the `muse` command-line
tool), phase 2 (the application window with the keyboard visualiser and the chord views), the
alto saxophone half of phase 6 (note detection from an MP3), the beat and rhythm part of
phase 7 (tempo, bars and note values for the detected notes), and first versions of the
three screens that phases 4, 5 and 8 describe: Transcribe (spectrogram, detected notes and
beat grid, with corrections) and Score (a read-only lead sheet with transposition, metronome,
loop and export). Not built: piano transcription, chord symbols on the score, opening
MusicXML files, saving a project, and sound from Rust (the app's sound is still the web
view's stand-in). Nothing has yet been tried on a recording of a real saxophone playing
alone.
**Last updated:** 2026-12-13
**Mockups:** interactive mockups of the Transcribe, Score and Chords screens are in
[`mockups/`](mockups/README.md).

Muse is a desktop application for studying and practising music. It displays and plays scores
with a metronome, provides chord tools with a piano keyboard visualiser, shows recordings as
spectrograms, and transcribes an MP3 of a single piano or alto saxophone into sheet music with
chord symbols above the bars. It is a Tauri application with its core written in Rust.

## Decisions so far

| Topic | Decision |
|-------|----------|
| User interface | Tauri with a web view. Scores can also be exported as PDF. |
| Sheet music | Read-only. Muse displays, plays and transposes scores; it never edits notation. |
| Audio source | MP3 files the user chooses. No recording in the app, no YouTube import. |
| Instruments | Piano and alto saxophone are the main cases. One instrument per recording. |
| Transposition | By choosing the reading instrument's key (concert pitch, E♭ alto saxophone, …). |
| Corrections | Allowed in the spectrogram view only: notes, bar lines and chords, before engraving. |
| Score layout | A lead sheet for both instruments: one melody staff with chord symbols above. |
| Piano keyboard | A visualiser. Keys can be clicked to choose notes for chord identification; there is no MIDI input and no recording from it. |
| Style | Jazz. Swing is the expected rhythm, seventh chords are the default chord type, and chord suggestions favour jazz moves. |
| Removed | Instrument isolation; whole-song heatmap and comparison; MIDI keyboard input. |

**Changes in draft 6:** phase 2 is built (section 9). Sections 4, 5.5 and 5.7 record how the
application shell, the chord views and the keyboard turned out.

**Changes in draft 5:** the style is decided as jazz (sections 5.6, 7.5 and 7.7); phase 1 is
built (section 9); alto saxophone note detection is built and section 7.2 records how it
turned out; interactive mockups were added in `mockups/`.

**Changes in draft 4:** recorded the decisions above; removed in-app recording, the live
microphone spectrogram and MIDI keyboard input; moved all correction of a transcription out of
the score and into the spectrogram view; replaced free transposition with an instrument-key
selector; added the keyboard visualiser (section 5.7).

---

## 1. Summary of the feasibility read

| Feature | Feasibility | Why |
|---------|-------------|-----|
| View sheet music | High | Solved by the Verovio engraving engine. |
| Metronome over score sections | High | Standard audio scheduling. The score cursor needs a time map, which the engraving engine provides. |
| Notes on piano → chord name | High | Pure music theory. Small, testable, no dependencies. |
| Chord name → piano keys | High | The inverse of the above. |
| Chord suggestion engine | High (rule-based) to Medium (data-driven) | Useful suggestions come from simple theory rules. Better ones need a progression corpus. |
| Transposition by instrument key | High | Arithmetic on the score model, plus correct key signatures and note spelling. |
| Spectrogram view | High | Well-understood signal processing. The design work is in the frequency axis, not the computation. |
| Alto saxophone MP3 → notes | High | A saxophone plays one note at a time. Tracking a single pitch is classic signal processing and needs no machine learning. |
| Piano MP3 → notes | Medium-high | Many notes at once needs a trained model. Good open ones exist and solo piano is the case they handle best. |
| Notes → readable score | Medium (one melodic line) to Medium-hard (two-staff piano) | Detectors report notes in seconds; a score needs beats, bars and note spelling. Finding the beat in a solo recording is the weak point. |
| Chord symbols above the bars | Medium-high for piano, **Medium for saxophone** | A piano plays the harmony, so it can be read from the notes. A saxophone line contains no chords: they must be inferred, and several answers are usually defensible. |

Three things decide whether transcription feels good, in this order: getting the bar lines in
the right place (section 7.4), keeping the written rhythm simple (7.5), and being honest that
saxophone chords are suggestions (7.7).

---

## 2. Goals, assumptions and non-goals

### Goals

- A single desktop app for macOS (Apple Silicon is the development machine).
- Everything runs locally and offline.
- Scores are stored in an open format (MusicXML) so they are never locked into Muse.
- An MP3 of solo piano or solo alto saxophone becomes a readable score with chord symbols.

### Assumptions for transcription

- The recording contains **one instrument only**: a piano or an alto saxophone. No backing
  track, no band, no singing.
- The user says which instrument it is. Muse does not guess.
- A recording that breaks these assumptions is not rejected, but the result will be poor and
  that is outside the design.

### Non-goals

- Editing sheet music in any form.
- Recording audio in the app, live microphone input, and importing from YouTube.
- MIDI keyboard input.
- Transcribing recordings with more than one instrument, and isolating instruments.
- Whole-song heatmaps and song comparison.
- Windows, Linux, mobile or web builds. The architecture should not prevent them, but they are
  not tested.

---

## 3. The two technical foundations

### 3.1 How sheet music gets drawn — decided

There is no mature music engraving library written in Rust, and engraving (spacing, beaming,
stem direction, ties, collisions) is a multi-year problem. Muse uses **Verovio**, a C++
engraving engine compiled to WebAssembly, inside a **[Tauri](https://tauri.app) web view**.

- MusicXML in, SVG out. Chord symbols in the MusicXML are drawn above the staff.
- Every note in the SVG has an ID, which makes the moving playback cursor straightforward.
- Verovio provides a time map from score position to milliseconds, which drives the metronome
  cursor.
- The application shell, all logic and all audio are Rust. The web view draws the score, the
  keyboard visualiser, the spectrogram and the controls, and forwards input. It holds no logic.
- **PDF export** uses the same SVG pages, so a printed score matches the screen.

Alternatives considered and set aside: Verovio linked into a native Rust interface (more work,
weaker score view), OpenSheetMusicDisplay (weaker engraving), LilyPond (batch only).

### 3.2 How the piano model runs

Only piano transcription needs a trained model; saxophone does not (section 7.2). Piano models
are published as PyTorch or TensorFlow. Options for running one from Rust:

| Option | For | Against |
|--------|-----|---------|
| **ONNX Runtime via the `ort` crate** (recommended) | In-process, no Python at run time, can use Apple's CoreML acceleration | The model must be available in ONNX form. |
| Python side-car process | Any model works immediately using its reference code | Ships a large Python environment. Not "written in Rust". |
| Pure Rust inference (`candle`, `burn`, `tract`) | No native dependency | The model must be re-implemented or may hit unsupported operators. |

**Recommendation:** ONNX Runtime, starting with a model that already ships in ONNX form
(section 7.3). No Python is needed at any stage.

---

## 4. Architecture

A Cargo workspace. Each crate below the app is a plain library with no user interface dependency,
so it can be tested from the command line.

```
muse/
├── crates/
│   ├── muse-theory      pitches, intervals, scales, keys, chords; identify, voice, suggest
│   ├── muse-score       score model; MusicXML import/export; MIDI export; transposition
│   ├── muse-audio       MP3 decoding, resampling, playback engine, metronome, sampler
│   ├── muse-analysis    spectrograms and pitch-axis mapping
│   ├── muse-transcribe  pitch tracking, piano model, beat grid, quantisation, chord labelling
│   └── muse-cli         command-line front end for testing every crate without the app
├── app/
│   ├── src-tauri        Tauri shell: commands, background jobs, project storage
│   └── ui               web front end: score view, keyboard visualiser, chord views,
│                        spectrogram view with note overlay, transport
└── models/              piano model, downloaded on first use, not committed
```

Dependencies: `muse-theory` depends on nothing. `muse-score` uses `muse-theory`.
`muse-analysis` uses `muse-audio`. `muse-transcribe` uses all four. The app uses everything.

**As built (2026-12-13).** `app/src-tauri` is the crate `muse-app`, run with
`cargo run -p muse-app`. Three things were settled in building it:

- **The front end is plain HTML, CSS and JavaScript modules** in `app/ui`, with no framework,
  no package manager and no build step. The web view holds no logic, so there is little for a
  framework to manage, and nothing but Rust is needed to build the app. The files are built
  into the binary. If the score and spectrogram views outgrow this, a framework can be added
  then.
- **Every music fact the window shows comes from a Tauri command.** The commands
  (`keyboard`, `chord_options`, `identify_chord`, `build_chord`, `roman_numerals`,
  `suggest_chords`) are thin wrappers over functions in `app/src-tauri/src/chords.rs`, which
  call `muse-theory`. The front end stores a chord as the pitch class of its root and its
  quality, and asks Rust how to spell it, so a progression is respelled when the key changes.
- **One recording is open at a time, and Rust keeps it** (`app/src-tauri/src/transcribe.rs`).
  The commands `open_recording`, `find_notes`, `make_spectrogram`, `spectrogram_cells`,
  `recording_audio`, `edit_notes` and `adjust_grid` act on it. Every correction goes to Rust
  and comes back as the whole transcription, so the screen never holds a version of its own.
  The spectrogram's cells and the sound cross to the web view as raw bytes, not JSON.
- **The score is never stored.** `lead_sheet` engraves it afresh from the open transcription
  each time the Score screen asks (`app/src-tauri/src/score.rs`, on top of `muse-score`), so
  the two screens cannot disagree. `choose_export_path`, `export_score` and `print_score`
  save it.
- **Verovio is a file in the repository**, `app/ui/vendor/verovio-toolkit-wasm.js` (version
  6.4.1, 7.4 MB, LGPL-3.0), loaded the first time a score is shown. The content security
  policy allows WebAssembly for it and nothing else new: Verovio's own style sheets and font,
  which arrive inside every page it draws, are taken out by `score.js` and supplied from
  `styles.css` instead.
- **The screens can be opened in an ordinary browser** for development:
  `cargo run -p muse-app --example web_bridge -- recording.mp3` serves `app/ui` on
  `127.0.0.1:4174` with the same commands and the same content security policy. The file
  dialogs are replaced there by the path on the command line and a temporary file.
- **Tauri is pinned to the newest version that builds with Rust 1.87**, the version the
  workspace declares (that is Tauri 2.11; the current release, 2.13, needs Rust 1.92). The workspace uses Cargo's
  resolver 3 so that updating dependencies keeps to that rule. Raising `rust-version` and
  running `cargo update` moves to the current Tauri.

```
 MP3 file chosen by the user                                         muse-audio
      │
      ├──────────────► spectrogram view                              muse-analysis
      │                      ▲
      ▼                      │ notes, bar lines and chords drawn on top;
 note detection ─────────────┤ all corrections happen here           muse-transcribe
   alto saxophone: pitch     │
     tracking                │
   piano: model              │
      │                      │
      ▼                      │
 beat grid ──────────────────┤
   estimated, then adjusted  │
      │                      │
      ▼                      │
 quantisation ──► Score      │                                       muse-score
      │                      │
      ▼                      │
 chord labelling ────────────┘                                       muse-theory
      │
      ▼
 MusicXML ──► Verovio ──► score view (read-only) ──► PDF
                               │
                               ├──► instrument key selector (transposition)
                               └──► metronome, cursor, loop ──► keyboard visualiser

 CHORD TOOLS:  chord views ⇄ muse-theory ⇄ suggestions ──► keyboard visualiser
               (the same chord matching and progression rules label the transcription)
```

### Likely building blocks

Versions and licences to be confirmed when each is adopted.

| Need | Candidate |
|------|-----------|
| Application shell | Tauri 2 |
| Engraving | Verovio (WebAssembly build) |
| Audio output | `cpal` |
| MP3 decoding | `symphonia` (also reads AAC, FLAC, WAV and Ogg at no extra cost) |
| Resampling | `rubato` |
| Fourier transforms | `rustfft`, `realfft` |
| Model inference (piano only) | `ort` (ONNX Runtime) with the CoreML provider |
| Note playback | `rustysynth` or `oxisynth` with a piano SoundFont |
| MIDI export | `midly` |
| PDF export | `svg2pdf`, or the web view's print function |

---

## 5. Scores, chords and the keyboard

### 5.1 Score viewing

- Shows scores produced by transcription, and MusicXML files (`.musicxml`, `.mxl`) opened from
  disk.
- Rendered with Verovio, paged or continuous scroll, with zoom.
- **Read-only.** There is no way to change a note, rhythm or symbol on the score. A
  transcription is corrected in the spectrogram view before it is engraved (section 7.8).
- Export as PDF, MusicXML or MIDI. MusicXML export means a score can still be edited in
  MuseScore if that is ever wanted.

**As built (2026-12-13).** The Score screen shows the lead sheet of the open transcription
only; opening a MusicXML file from disk is not built, and `muse-score` has no MusicXML
reader. The pages are drawn by Verovio one below the other with zoom, and end below the last
line. MusicXML and MIDI are saved through a save dialog. PDF goes through the system's print
dialog, with print styles that leave only the pages; this has not been tried in the
application yet. The key signature is worked out from the notes (Krumhansl and Schmuckler's
key profiles) and can be chosen instead, since a short melody often fits two keys.

### 5.2 Transposition by instrument key

A selector above the score sets which instrument the score is written for. Changing it rewrites
the notes, the key signature and the chord symbols together.

| Selection | Written relative to what sounds | Example: a tune sounding in E♭ major |
|-----------|--------------------------------|--------------------------------------|
| Concert pitch (piano) | The same | Written in E♭ major |
| **Alto saxophone (E♭)** | A major sixth higher | Written in C major |
| Tenor saxophone (B♭) | A major ninth higher | Written in F major |
| Soprano saxophone, trumpet, clarinet (B♭) | A major second higher | Written in F major |
| Baritone saxophone (E♭) | An octave and a major sixth higher | Written in C major |

- Piano and alto saxophone are the first two entries built and tested. The others are the same
  code with a different interval and are included because they cost nothing.
- A transcription always detects sounding pitch. An alto saxophone transcription opens written
  for alto by default; a piano transcription opens at concert pitch. Either can be switched,
  so a piano recording can be read on the alto and the reverse.
- Note spelling follows the new key (C major up a major second is D major with F♯ and C♯, not
  G♭ and D♭).
- An opened MusicXML file that already declares a transposing instrument is read accordingly.

### 5.3 Metronome and section practice

- Select a bar range in the score and loop it.
- Tempo follows the score's markings, scaled by a practice percentage (for example 60%).
- Count-in bars, accented downbeats, optional beat subdivisions.
- A cursor moves through the score in time with the click. Verovio's time map gives the
  position of every note in milliseconds.
- Optionally play the score's notes through a piano sampler along with the click.
- For a transcribed score, optionally play the original MP3 in place of the sampler. The beat
  grid from section 7.4 ties each bar to its place in the recording.
- A free-running metronome with no score loaded.

Selecting bars for a loop is a selection for playback only; it does not change the score.

**Design point:** clicks are generated inside the audio callback by counting samples. A timer on
the user interface thread would drift and jitter audibly. The audio thread owns the clock; the
user interface reads the current position from it.

**As built (2026-12-13).** The Score screen has a bar-range loop, tempo from 40% to 200%, a
one-bar count-in, an accented first beat, a metronome that can be turned off, the tune played
along, and a cursor: the note being played is coloured on the page and lit on the keyboard,
and a click on a note or a bar starts from there. Swung eighth notes are written evenly and
played where the player put them. Not built: beat subdivisions, playing the original MP3
under the score, and a metronome with no score.

The design point above is **not yet met**. Sound still comes from the web view: clicks and
notes are scheduled on the WebAudio clock a quarter of a second ahead, which keeps them
steady (the clock is the audio hardware's, not a user-interface timer), and the cursor reads
its position from that clock. It moves to the audio thread in Rust with phase 3.

### 5.4 Chord identification

Input: a set of notes chosen by clicking keys on the keyboard visualiser (section 5.7).

Method: reduce to pitch classes, try each as the root, match the resulting interval set against a
table of chord qualities, and rank the candidates.

- Reports all plausible names, best first. C–E–G–A is both C6 and Am7/C; the lowest note and the
  current key decide the order.
- Handles inversions and slash chords, omitted fifths, extensions (9, 11, 13), alterations
  (♭9, ♯11), suspended and added-note chords.
- Spells notes according to the key in force (G♯ in E major, A♭ in E♭ major).
- Shows the intervals and scale degrees, so the view explains *why* it is that chord.

### 5.5 Chord to keys

Pick root, quality, extensions and inversion; the keyboard visualiser lights the keys.

- Beyond the block chord, offer voicings: inversions, shell voicings (root, third, seventh),
  rootless voicings, and a left-hand/right-hand split.
- Play the chord through the sampler.
- Sequence several chords into a progression and step through them. This is also the input to the
  suggestion engine.

**As built (2026-12-13).** The Chords screen has both chord views on one keyboard. The builder
offers sixteen qualities, jazz chords first; identification knows every quality in
`muse-theory`. The voicings are the library's own, which differ a little from the mockup: a
rootless voicing or shell is given to the left hand, and the two-hand voicing puts the root and
seventh in the left hand and every other chord tone in the right. A voicing the chord does not
have (a shell of a triad) is greyed out. Three progressions can be started from: a ii–V–I, a
turnaround and a twelve-bar jazz blues. The key selector offers the twelve major keys; minor
keys work in the commands but have no button yet.

Chords are played by a synthesised piano in the web view, carried over from the mockups. This
is a stand-in and the one place the web view does more than draw: playback moves to
`muse-audio` and a sampled piano in phase 3.

### 5.6 Chord suggestion engine

Given a key and the progression so far, rank candidates for the next chord. Three layers, each
useful without the next:

1. **Theory rules.** Diatonic chords by function (tonic, predominant, dominant), secondary
   dominants, borrowed chords from the parallel mode, tritone substitutions. Each suggestion
   carries its reason, for example "V of vi" or "borrowed from C minor". No data needed.
2. **Statistics.** An n-gram model over a corpus of real progressions, so that common moves rank
   above merely legal ones, optionally per genre. Candidate corpora exist (for example
   Chordonomicon and the McGill Billboard set); the licence of each must be checked before use.
3. **Voice leading.** Re-rank by how smoothly the suggested chord can be reached from the current
   voicing on the keyboard.

The engine has a second job: it supplies the "which chord tends to follow which" knowledge used
to label transcriptions (section 7.7). Layer 2 improves both.

**Decided (2026-12-13): the style is jazz.** The rules are weighted towards ii–V–I, secondary
dominants with their own ii chords, tritone substitutes, backdoor dominants and turnarounds, and
diatonic chords are sevenths by default. If a corpus is used for layer 2, it is a jazz one.

**Open question:** suggest for what purpose? Writing your own progressions, re-harmonising an
existing melody, and "what would work here in a jazz standard" want different rankings.

### 5.7 Piano keyboard visualiser

One on-screen keyboard, used everywhere, whose job is to show notes.

| Where | What it shows |
|-------|---------------|
| Chord to keys | The keys of the chosen chord and voicing. |
| Chord identification | The selected keys, with the chord tones labelled by scale degree. |
| Score playback | Keys light as the cursor passes each note. |
| Transcription playback | Detected notes light in time with the MP3. |
| Any bar with a chord symbol | The chord of the current bar, in a second colour. |

- It always shows **sounding pitch**. When the score is displayed for alto saxophone, the
  keyboard still lights the keys that actually sound, and says so. This is what makes it useful
  for finding saxophone notes and chords on a piano.
- There is no MIDI keyboard input and no playing-to-record.
- Full 88 keys, with the option to zoom to the range in use.

**Decided (2026-12-12):** keys can be clicked to toggle notes on and off for chord
identification. That is the only input the keyboard takes.

**As built (2026-12-13).** The first two rows of the table are built. The keyboard opens on C2
to C7, which holds every voicing the chord builder produces (a test checks this), and a button
switches to all 88 keys, which scroll sideways when the window is narrow. This fixed pair of
ranges stands in for "zoom to the range in use": a keyboard that resizes as keys are clicked
would move the keys under the pointer. Left-hand keys are blue and right-hand keys amber; keys
chosen by clicking are amber.

---

## 6. Recordings and the spectrogram view

### 6.1 Getting audio in

The user picks an MP3 file. Muse decodes it with `symphonia`, mixes it to mono and resamples it
to the rate each stage expects. MP3 compression at ordinary bitrates does not noticeably hurt
note detection. Other common formats work through the same decoder, but MP3 is the tested path.

### 6.2 Spectrogram view

A spectrogram shows time left to right, frequency bottom to top, and loudness as colour. It is
computed by cutting the recording into short overlapping windows and taking the Fourier transform
of each.

**Frequency axis.** This is the main design choice.

| Axis | Rows | Good for | Weakness |
|------|------|----------|----------|
| Linear | Equal steps in Hz | Audio engineering: hiss, hum, codec cut-offs | Half the picture is above 10 kHz, where there are no notes. Everything musical is squashed into the bottom. |
| Mel | Roughly how the ear spaces pitch | The common "what it sounds like" picture | Rows do not line up with notes. |
| **Pitch (recommended default)** | Equal steps per semitone, three rows per semitone | Music. A piano keyboard runs up the side; a played note is a horizontal line at its key. | Needs care at low frequencies (below). |

Muse offers the pitch axis by default and linear as an alternative.

**The time/frequency trade-off.** A short window places events precisely in time but blurs
pitch; a long window does the reverse. With a 93 ms window, neighbouring semitones blur together
below roughly middle C. With a 370 ms window the bass register resolves, but fast notes smear.
Approach: compute three transforms with long, medium and short windows and use each for the
register it suits (long for low rows, short for high rows). This is three times a very small
cost. A true constant-Q transform is the more principled version and can replace it later if the
seams are visible.

**Rendering.**

- Rust computes the spectrogram once and stores it as decibel values, one byte per cell. For a
  five-minute recording on the pitch axis this is about 26,000 columns by 340 rows, under 10 MB.
- The front end applies the colour map and the loudness range. Changing either is therefore
  instant and needs no recomputation.
- Time-reduced copies (each half the width of the previous) are kept so that zooming out to the
  whole recording stays smooth.
- Colour maps are perceptually uniform (for example magma or viridis), so equal steps in loudness
  look like equal steps in colour. The classic rainbow map invents edges that are not in the
  music.

**Interaction.**

- Play the MP3 with a cursor moving across the spectrogram. Scroll and zoom in time.
- Hover readout: time, frequency, nearest note name and octave, level.
- Click a row to hear that pitch on the sampler, for checking a note by ear.
- Select a time range to loop it.
- Optional overlay of harmonic guides: point at a note and mark where its overtones fall.

**What to expect when reading it.** Every note from a real instrument appears as a stack of
lines: the note itself plus its overtones an octave, a twelfth, two octaves above, and so on.
The picture therefore shows more lines than there are notes.

**Performance.** Analysis of a five-minute recording should take about a second, most of it
decoding the file. This is an estimate to confirm in the first prototype.

The pitch-axis spectrogram is also the surface on which transcriptions are checked and
corrected (section 7.8). That is the main reason to build it before transcription.

**As built (2026-12-13).** `muse-analysis` computes the pitch-axis picture directly: C1 to C8,
three rows to the semitone with the middle row on the note, a hundred columns a second, one
byte a cell from −90 dB to full scale, and the rows tuned to the recording's own A. No single
window suits the whole range, so there are three: 372 ms below 185 Hz, 186 ms up to 540 Hz and
93 ms above, each computed on a copy of the sound reduced to the sample rate that band needs.
A semitone is resolved from about A4 upwards and a whole tone at E3; lower than that,
neighbouring notes blur, which is the limit of a Fourier picture at this time resolution. The
web view colours the cells (magma, the top 62 dB of the recording) and scales them to the
zoom. The linear and logarithmic axes and the constant-Q transform are not built.

---

## 7. Transcription

### 7.1 Overview

Five stages. The first differs by instrument; the rest are shared.

1. **Note detection.** MP3 → notes with a pitch, a start time and an end time in seconds.
2. **Beat grid.** Where each beat and bar line falls in the recording.
3. **Quantisation.** Notes in seconds → rhythms in bars, with key signature and note spelling.
4. **Chord labelling.** A chord symbol for each bar.
5. **Engraving.** The read-only score.

Stages 1 to 4 run automatically when an MP3 is opened, so a first score appears with no input
beyond choosing the instrument. The spectrogram view (7.8) is where their results are checked
and corrected.

### 7.2 Alto saxophone note detection

A saxophone sounds one note at a time, so the task is to follow a single pitch. The pYIN
algorithm does this without any trained model: for each 10 ms of audio it reports the pitch and
whether a note is sounding at all. It is a few hundred lines of Rust.

Knowing the instrument helps. An alto saxophone sounds from about D♭3 to A5, with a little more
above for altissimo. Restricting the tracker to that range removes most octave errors.

Turning the pitch curve into notes takes more care than the tracking itself:

| Behaviour | Handling |
|-----------|----------|
| Vibrato (pitch wavering several times a second) | Treat as one note at the centre pitch. |
| Scoops, bends and falls | Take the pitch the note settles on; do not write the slide as extra notes. |
| The same note tongued twice | Split on the dip in loudness, since the pitch does not change. |
| Breath and key noise | Discard: no stable pitch, very short. |
| Remaining octave jumps | pYIN's smoothing removes most; reject single-frame leaps. |
| Growl, multiphonics, altissimo squeals | Unreliable. Left for manual correction. |

**Expectation:** on a clean, close recording most notes are right. Errors concentrate in fast
runs, grace notes and heavy room reverb, where one note rings into the next.

**As built (2026-12-13).** `muse detect recording.mp3` lists the notes and can save them as
MIDI, JSON and a pitch-curve CSV. Three things were needed beyond the plan above:

- The sound is filtered to below 2.5 kHz before the pitch is followed. Without this, breathy
  playing was taken for silence, and bright notes whose period falls between two samples were
  read an octave low.
- A short piece an octave from the note it runs into is folded into that note. Such slips
  happen as a note starts while the last one is still ringing.
- A note ends at the sudden drop in loudness when the player stops, not when the room stops
  ringing; and a much quieter repeat of a note just after it is treated as its echo.

**Measured so far, on test recordings only.** No real recording has been tried yet. The test
is one 39-note swung phrase (slurs, tonguing, repeated notes, a triplet, sixteenth notes at 140
beats a minute, long notes with vibrato) made two ways: with a synthetic tone built for the
tests, and with the sampled alto saxophone that comes with macOS (plus one take each on its
sampled soprano and tenor saxophones, trumpet and clarinet). Each was encoded to MP3 in varying
conditions: 24 recordings in all.

| Condition | Result |
|-----------|--------|
| Dry, moderate and fairly heavy reverberation; wide vibrato; breathy and very breathy tone; background noise; 32 to 128 kbit/s; 22 to 48 kHz; stereo; very quiet and very loud files; tuned 20 cents flat or 23 sharp | 39 of 39 notes, none extra (22 recordings) |
| Very heavy reverberation | 36 of 39, 3 extra |
| Loud separate echoes | 34 of 39, 4 extra |

On the three recordings where timing was checked, note starts were within 7 ms on average and
39 ms at worst. A three-minute MP3 takes about a quarter of a second.

These recordings are far kinder than a real one: every note is a clean, steady tone. Growl,
ghosted notes, falls, bends, key noise and a real room are not in them.

### 7.3 Piano note detection

A piano sounds many notes at once and each note's overtones overlap the others. Methods without
a trained model exist but are clearly less accurate, so this stage uses one.

| Model | Size | Notes |
|-------|------|-------|
| **Basic Pitch** (Spotify) — start here | Very small | Already published in ONNX form. Fast on CPU. General-purpose, so less accurate on piano than a specialist. |
| High-resolution piano transcription (Kong et al.) | Roughly 170 MB | Trained on piano only. Clearly more accurate, and detects the sustain pedal. Needs converting to ONNX, which should be possible but is unconfirmed. |

Plan: ship Basic Pitch first because it carries no conversion risk, measure it on real
recordings, and move to the specialist model if the errors are too frequent.

**Expectation:** on clean solo piano most notes are right. Typical errors are missed quiet
inner notes, extra notes an octave or a fifth above real ones (overtones mistaken for notes),
and unreliable note endings, especially with the sustain pedal down.

### 7.4 Beat grid

This stage matters most for readability, and it is hardest for exactly the recordings in scope:
a solo instrument has no drummer marking the beat.

| Source | How | Reliability |
|--------|-----|-------------|
| **Estimated** (always run first) | Find note onsets, find the tempo that best explains their spacing, and place beats along it. | Fair for steady playing. Poor for free or expressive timing, and for saxophone lines with long held notes. |
| **Adjusted by hand** | Tap along during playback, or set a tempo and the first downbeat; drag bar lines on the spectrogram where the player pushes or pulls. | Exact once done; a minute or two of work per recording. |

Because audio only ever arrives as a finished MP3, there is no way to know the beat for
certain. For a steady performance the estimate will often be right, or right apart from where
bar one starts. For anything with flexible timing, expect to set the grid by hand. (Recording
in Muse against its own metronome would give an exact grid, and is the natural addition if this
step proves tiresome.)

The time signature is set by the user and defaults to 4/4. Guessing it is possible later.

**As built (2026-12-13).** `muse detect` works out the beat from the detected notes alone, in
`muse-transcribe` (`beat.rs`):

1. Each note start is marked, weighted by how long it is until the next one.
2. The spacings at which the marks most often repeat are found. Each is a possible beat
   length, and so are half, double, two thirds and one and a half times each.
3. For each possible length, beats are laid through the piece so that they fall on note starts
   where they can and stay evenly spaced where they cannot (the dynamic-programming method of
   Ellis, 2007). The spacing may drift, so a player who speeds up or slows down is followed,
   and the beat carries on through rests.
4. The notes are quantised against each set of beats (section 7.5). The set that gives the
   simplest rhythm wins, counting how complex each beat's pattern is, how far the notes are
   from their places in milliseconds, and how many beats have no note starting in them, with
   a mild preference for tempos between about 78 and 156 beats a minute.

Three things cannot be known from the notes and are handled as follows:

| Question | What is done | Override |
|----------|--------------|----------|
| Is the tempo this or twice (or half) this? | The simpler reading is chosen and the other is shown next to it. | `--tempo` |
| Which beat starts the bar? | Guessed from where the long notes start: they are assumed to favour beats 1 and 3. Right for plain tunes, wrong for syncopated ones (see section 7.5). | `--downbeat`, the time of the first beat of any bar |
| How many beats in a bar? | Not guessed: 4. | `--beats-per-bar` |

Tapping along and dragging bar lines belong to the application and are not built.

### 7.5 Quantisation

| Step | Problem | Approach |
|------|---------|----------|
| Rhythm | Snap note starts to the grid without turning human timing into unreadable rhythms. | For each beat, try a small set of subdivisions (halves, thirds, quarters) and keep the simplest that fits. |
| Swing | Jazz eighth notes are played long–short. Written literally they become a mess of triplets and dotted rhythms. | Measure the long–short ratio across the piece. If it swings, write plain eighths and mark the score "Swing". |
| Note lengths | Detected endings are unreliable. | Run each note to the next note or a sensible rest; use the fewest ties and rests. |
| Key signature | Which key is it in? | Compare the notes used against standard major and minor key profiles. Relative major and minor (C major, A minor) are the usual confusion; the user can override. |
| Note spelling | Is that black key F♯ or G♭? | Spell by key and by melodic direction. |
| Hands and voices (two-staff piano only) | Which notes go on which staff; melody and accompaniment in one hand. | Deferred with the two-staff layout below. |

**Decided (2026-12-13): the style is jazz.** Swing is the expected case: a recording is assumed
to swing unless the measured long–short ratio is close to even, and triplets are always among
the subdivisions tried.

**As built (2026-12-13).** The Rhythm, Swing and Note lengths rows are built, in
`muse-transcribe` (`rhythm.rs`); key signature and note spelling are not.

- Positions are counted in twelfths of a beat, which hold halves, thirds and quarters exactly.
- Each beat is read as the simplest of: one note on the beat, two eighth notes, a triplet, or
  four sixteenth notes. A finer grid is the last resort for a beat that fits none of them.
- Swing is measured as where the second eighth note of a beat typically falls. From 55% of
  the way through the beat (about 1.2 to 1) the piece is called swung, and that measured place
  is where the second eighth note is expected. Swung eighth notes are written as even ones.
  `--feel swing` or `--feel straight` settles it by hand.
- A note lasts until the next one starts, unless the silence after it is a beat or more, which
  is a rest. Lengths are named (16th, eighth, triplet eighth, dotted eighth, quarter, dotted
  quarter, half, dotted half, whole) and split into tied values at bar lines and, where a
  length has no name of its own, at beats.
- `muse detect` prints the bar, beat and value of every note, puts them in the JSON, and with
  `--score-midi` saves a MIDI file with the notes on the grid at the tempo found, which a
  notation program opens as readable music.

**Measured so far, on test recordings only.** Four tunes whose written rhythm is known were
played by the synthetic saxophone and run through pitch tracking, note detection, beat finding
and quantisation: the 39-note swung phrase of section 7.2 (with a triplet and sixteenth notes),
a plain 16-bar tune in quarter, half and eighth notes, a syncopated 8-bar line whose long notes
start off the beat and are tied over bar lines, and a 16-bar waltz. Each was played at 5 to 8
tempos from 56 to 240 beats a minute, the jazz lines with straight, lightly swung and fully
swung eighth notes, and each under six conditions: exact timing; every note up to 12 ms or
20 ms early or late; speeding up or slowing down by 8% over the tune; and loose timing, a 5%
speed-up and reverberation together. That is 312 runs.

| Measure | Result |
|---------|--------|
| Tempo right (not half or double) | 312 of 312 |
| Swung or straight called correctly | 312 of 312 |
| Notes on the right place in the bar, given the first downbeat | 12,584 of 12,607 |
| First beat of the bar guessed correctly, plain tune, swung phrase and waltz | 204 of 204 |
| First beat of the bar guessed correctly, syncopated line | 0 of 108 |

The 26 MP3s of section 7.2 (including the sampled saxophone, which the settings were not
tuned on) were also run: 23 gave all 39 notes in place with the right values; very heavy
reverberation and loud echoes gave 35 of 39, where the notes themselves were misdetected. On
the three-minute recording the beat held from start to finish with all 468 notes in place once
the first downbeat was given; the guessed bar line there was one beat out.

These results flatter the method in two ways. The settings that choose between a tempo and its
double were tuned on two of the four tunes, and before a change made after the first
measurement, loose or drifting timing caused fast tunes to be read at half speed in 15 of 174
runs. And the timing errors are small
and random: a real player rushes, lays back, and breathes. Expect a real recording to need
`--tempo` or `--downbeat` at least some of the time, and free or rubato playing to defeat the
beat finder altogether.

### 7.6 Score layouts

| Layout | Used for | Difficulty |
|--------|----------|-----------|
| **Single staff with chord symbols** | Alto saxophone | The base case. One line, one voice. |
| **Lead sheet from piano** | Piano: the top line as melody, chord symbols from everything played | Same as the saxophone case once the melody is picked out as the highest sounding notes. Reads cleanly even when inner notes were missed. |
| Two-staff piano with chord symbols (later) | Piano, every note | Adds the hand split and voice separation. This is where transcribed piano scores usually become cluttered. |

**Decided (2026-12-12):** the lead sheet is the output for both instruments. A two-staff piano
score is not part of the first version and stays a possible later addition.

One limit of the piano lead sheet to be aware of: the melody is taken as the highest sounding
note at each moment. Where the accompaniment rises above the tune, or the tune sits in the left
hand, the wrong line is picked. Those notes can be removed in the spectrogram view.

**As built (2026-12-13).** `muse-score` builds the single staff from the quantised notes:
rests in the gaps, notes split into tied values at bar lines and beats, triplets bracketed,
eighths beamed by the beat, and each note spelled for the key. It writes MusicXML 4.0 for any
of the five instruments, moving notes and key signature together, and MIDI. It holds chord
symbols and writes them, but nothing fills them in yet (section 7.7).

### 7.7 Chord symbols

One chord per bar by default, with a second at the half bar where the harmony clearly changes.

**Method, shared by both instruments.** For each bar, add up how long each of the twelve note
names sounds, weighting the lowest note and the strong beats more heavily. Score every candidate
chord by how well it explains that bar, using the chord table from section 5.4. Then choose the
*sequence* of chords across the whole piece that fits the bars best while also forming a likely
progression, using the rules from section 5.6. Prefer the simplest chord that explains the
notes: C, not C6/9, unless the extra notes are held.

**Decided (2026-12-13): the style is jazz**, so the default chord type is the seventh chord. A
bar that fits C, C6 and Cmaj7 about equally is labelled C6 or Cmaj7, not C. Ninths, thirteenths
and alterations are still reported only when the notes are clearly held.

**Piano.** The harmony is in the recording, usually stated by the left hand.

- Expect triads and seventh chords to be mostly right.
- Expect errors with rootless jazz voicings (the root is not played, so a different chord with
  the same notes is named), with passing chords shorter than half a bar, and with thin textures.
- Extensions and alterations are reported only when clearly sustained.

**Alto saxophone.** A single line has no chords in it. Muse infers the harmony the line
*implies*.

- Lines that outline the chords, as in much jazz improvisation, give good evidence.
- Slow melodies with long notes give little: a held G fits C, Em, G, A7 and many others. The
  progression rules break the tie, so the result is a sensible harmonisation, not necessarily
  the one the composer wrote.
- Inferred symbols are therefore marked as suggestions.

Chord symbols are worked out at sounding pitch and transpose with the score (section 5.2).

### 7.8 Checking and correcting in the spectrogram view

The score is read-only, so everything that can be corrected is corrected here, on the data the
score is built from. Detected notes are drawn as bars on the pitch-axis spectrogram, the beat
grid as vertical lines, and the chord for each bar in a lane along the top.

- A wrong note is visible at once: its bar does not sit on a bright line.
- **Notes:** delete, add, move and resize. Hide low-confidence notes in bulk.
- **Beat grid:** first downbeat, tempo, individual bar lines, time signature.
- **Chords:** click a bar's chord to see ranked alternatives and pick one, or type in a known
  chord chart (for example a twelve-bar blues in F) to replace inference altogether.
- Play the MP3, the detected notes on the sampler, or both together, with the keyboard
  visualiser following.
- "Engrave" rebuilds the score from the corrected data. Corrections are saved, so nothing is
  lost by going back and forth.

None of this is required: a score is produced without it. It is the difference between a rough
first pass and a score worth practising from.

**Decided (2026-12-12):** corrections are allowed here and nowhere else. The score itself stays
read-only.

**As built (2026-12-13).** The Transcribe screen draws the notes as bars (unsure ones as
dashed outlines) and the beats and numbered bar lines over the spectrogram. Notes can be
selected, raised and lowered by a semitone, started and ended earlier or later in steps of
20 ms, deleted and added by clicking on a pitch; unsure notes can be hidden in bulk, and all
corrections undone. The beat grid's tempo, bar start (a beat at a time), beats in a bar and
feel can be set, or the other likely tempo taken in one click. The recording plays with a
cursor, alone or with the detected notes on top. "Engrave lead sheet" opens the Score screen.
Not built: dragging notes, moving a single bar line, the chord lane, the keyboard visualiser
on this screen, and saving: corrections last only while the recording is open.

### 7.9 Running time

Saxophone detection should take a few seconds for a five-minute recording. Piano detection
depends on the model, from seconds to perhaps a minute or two. Both are estimates. Piano
detection runs as a background job with progress and cancel, and its result is cached.

---

## 8. Data and storage

- **Scores** are ordinary `.musicxml` files wherever the user keeps them.
- **A transcription** is a folder, so that corrections survive and stages can be re-run:

  ```
  My Tune.muse/
  ├── project.json      instrument, tuning, time signature, key, beat grid, chord choices
  ├── source.mp3        the recording
  ├── notes.json        detected notes with the user's corrections
  └── score.musicxml    the engraved result, at sounding pitch
  ```

  The instrument-key selection is stored as a setting and applied on display, so the saved
  score is never transposed twice.

- **Caches** (spectrograms, raw model output) live in the application's data folder, keyed by a
  hash of the audio and the settings. Safe to delete at any time.
- **Chord progressions** built in the chord views are saved as small JSON files.

The internal score model in `muse-score` is deliberately smaller than MusicXML: parts, staves,
bars, voices, notes, rests, ties, chord symbols, key, time and tempo. Anything Muse does not
model is dropped on import, which is acceptable for a viewer and worth stating plainly.

---

## 9. Proposed order of work

| Phase | Deliverable | Depends on |
|-------|-------------|------------|
| 1 | `muse-theory` and `muse-cli`: chord identification, chord spelling, voicings, rule-based suggestions, with thorough tests. **Done (2026-12-13).** | Nothing |
| 2 | Tauri app shell with the keyboard visualiser and both chord views. **Done (2026-12-13)**: the Chords screen works against `muse-theory`. | 1 |
| 3 | `muse-audio`: MP3 decoding, playback, sampler, free-running metronome. MP3 decoding is done (2026-12-13), brought forward for phase 6. | 2 |
| 4 | `muse-score` and the read-only score view with chord symbols; instrument-key selector; metronome looping and cursor; PDF export. **First version done (2026-12-13)**, ahead of phase 3, so its sound is the web view's. Missing: opening MusicXML files, and PDF export has not been tried in the application. | 3 |
| 5 | `muse-analysis` and the spectrogram view, with playback cursor. **Done (2026-12-13)** for the pitch axis; the recording plays through the web view. | 3 |
| 6 | **Note detection from the command line:** alto saxophone pitch tracking and the piano model, each writing a MIDI file. Checked on real MP3s before any interface is built for it. **Alto saxophone done (2026-12-13)**, ahead of phases 2 to 5, and not yet tried on a real recording. The piano model is not started. | 3 |
| 7 | Beat estimation, quantisation and chord labelling: MP3 in, lead-sheet score out, fully automatic. **Beat estimation and rhythm quantisation done (2026-12-13)**, from the command line and for the alto saxophone, not yet tried on a real recording. Key signature, note spelling and the lead-sheet score were added with phase 4. Chord labelling is not started. | 4, 6 |
| 8 | Note overlay, beat-grid adjustment and chord lane on the spectrogram view. **Note overlay and beat-grid adjustment done (2026-12-13)**. The chord lane waits for chord labelling, and corrections are not saved. | 5, 7 |
| 9 | Later candidates: two-staff piano scores, the specialist piano model, statistical chord suggestions, constant-Q transform. | — |

Phases 4, 5 and 6 are independent of each other. Phase 6 is deliberately early and cheap: it
shows how good the raw note detection is on your own MP3s before the larger investment in
phases 7 and 8.

---

## 10. Risks

| Risk | Severity | Mitigation |
|------|----------|------------|
| Bar lines land in the wrong place on solo recordings | High | Beat-grid adjustment in the spectrogram view. With MP3-only input there is no exact source for the beat. |
| Written rhythms are too fussy to read, and the score cannot be edited | Medium | Simplest-fit quantisation; swing detection; lead sheet before two-staff piano; MusicXML export as a last resort. |
| Inferred saxophone chords are taken as fact | Medium | Marked as suggestions; ranked alternatives in the chord lane; typed-in chord charts. |
| Piano note detection is not accurate enough | Medium | Phase 6 measures it early; the specialist model is the upgrade path. |
| The specialist piano model will not convert to ONNX | Low | Stay on Basic Pitch, or run that one model through a side-car. |
| Low notes are blurred on the pitch axis | Low | Multi-resolution transform from the start; constant-Q later if needed. |
| Verovio lacks an interaction we need | Low | Its SVG is ordinary DOM, so overlays can be drawn on top. |

---

## 11. Open questions

1. **Chord suggestions.** The style is decided (jazz). Still open: are suggestions mainly for
   writing progressions, for re-harmonising an existing melody, or for practising the changes of
   standards?
