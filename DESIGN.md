# Muse — Design Document

**Status:** Draft 8. **The goal of transcription changed in this draft.** Muse no longer sets
out to write down the notes of a recording. It works out the likely chord of each bar, and the
Score screen shows those chords as a chart, so the result of opening an MP3 is its chord
progression. "Changes in draft 8" below lists what that alters.

What is built was built for the earlier goal: the theory library and the Chords screen, the
spectrogram, note detection and beat finding for one alto saxophone, and Transcribe and Score
screens that show detected notes and a lead sheet. Of these the new goal uses the theory
library, the spectrogram, the beat tracker and the app shell. **The chord for each bar is
built (step A of section 9) and works from the command line as `muse chords`**; how it was
measured is at the end of section 7.7. **The Score screen is the chord chart (step D)**, as
sections 5.1 to 5.3 describe. Not built yet: the chord lane, so the Transcribe screen still
shows the earlier design, and a chord cannot be corrected by hand.
**Last updated:** 2026-12-13
**Mockups:** interactive mockups of the Transcribe, Score and Chords screens are in
[`mockups/`](mockups/README.md). The Transcribe and Score mockups show the design before
draft 8; the Score screen in the app is ahead of its mockup.

Muse is a desktop application for studying and practising music. It takes an MP3, finds its
bars and the likely chord of each one, and shows the result as a chord chart that can be read
in any instrument's key and played with a metronome. It also provides chord tools with a
piano keyboard visualiser and shows recordings as spectrograms. It is a Tauri application
with its core written in Rust.

## Decisions so far

| Topic | Decision |
|-------|----------|
| User interface | Tauri with a web view. Scores can also be exported as PDF. |
| Transcription output | **One likely chord for each bar** (draft 8). Not the notes that were played. |
| Score | A chord chart: the bars in rows with a chord symbol in each. Read-only; it is transposed and played, never edited. |
| Audio source | MP3 files the user chooses, or the sound of a YouTube video fetched with the user's own yt-dlp (decided 2026-12-13: local use only). No recording in the app. |
| Recordings | Any MP3 in which the harmony can be heard: a band, a piano, or one instrument outlining the chords (draft 8). The alto saxophone is still the reading instrument Muse opens in. |
| Transposition | By choosing the reading instrument's key (concert pitch, E♭ alto saxophone, …). |
| Corrections | Allowed in the spectrogram view only: bar lines and chords. |
| Piano keyboard | A visualiser. Keys can be clicked to choose notes for chord identification; there is no MIDI input and no recording from it. |
| Style | Jazz. Swing is the expected rhythm, seventh chords are the default chord type, and chord suggestions favour jazz moves. |
| Removed | Instrument isolation; whole-song heatmap and comparison; MIDI keyboard input. In draft 8: note-for-note transcription as a goal, the lead sheet with a melody, the piano model. |

**Changes in draft 8:** the requirement changed from "write out the notes" to "give the
likely chord of each bar".

- **Why it is a better fit.** Following every note is the fragile part of the pipeline, and
  the first real recording tried showed it: several notes sounded at once and most notes came
  out missing or unsure. A chord for a bar needs only the balance of the twelve note names
  over that bar, which survives echo, fast runs and more than one instrument.
- **Transcription** (section 7) is now three stages: bars, chord evidence for each bar, and
  the best sequence of chords. The chord evidence is read from the spectrogram, not from
  detected notes. Section 7.7 is the heart of the design.
- **The beat** (7.4) is found from how the sound changes, not from note starts, so it no
  longer depends on note detection either.
- **The Score screen** (5.1) becomes a chord chart. Transposition (5.2) and the metronome
  (5.3) apply to it unchanged in spirit.
- **Corrections** (7.8) are to bar lines and chords only.
- **No longer needed:** the piano model and the ONNX runtime (3.2, 7.3), rhythm quantisation
  and note spelling (7.5), and the melody staff (7.6). The code already written for note
  detection, quantisation and the lead sheet stays in the repository and keeps its tests, but
  is not developed further; section 9 says what happens to it in the app.
- **The assumption of one instrument per recording is dropped** (section 2).
- The mockups in `mockups/` still show the earlier design.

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
| Show a chord chart | High | A grid of bars drawn by the web view. (The lead sheet built earlier is drawn by the Verovio engraving engine.) |
| Metronome and loop over bars of the chart | High | Standard audio scheduling. The beat grid already says where each bar falls in the recording. |
| Notes on piano → chord name | High | Pure music theory. Small, testable, no dependencies. |
| Chord name → piano keys | High | The inverse of the above. |
| Chord suggestion engine | High (rule-based) to Medium (data-driven) | Useful suggestions come from simple theory rules. Better ones need a progression corpus. |
| Transposition by instrument key | High | Arithmetic on the chord symbols and the key, with correct spelling. Built in the theory library. |
| Spectrogram view | High | Well-understood signal processing. The design work is in the frequency axis, not the computation. |
| MP3 → bars | Medium | Finding the beat is routine when something marks it and uncertain when one player plays freely. Which beat starts the bar is the harder half; the harmony helps (section 7.4). |
| MP3 → a chord for each bar | **Medium-high with accompaniment, Medium for a single line** | With a piano, guitar or bass playing, the harmony is in the sound and standard methods read triads and seventh chords well. A single melody line only implies its chords, so several answers are usually defensible. No trained model is needed for a first version. |
| Chord chart of the result | High | A grid of bars with a symbol in each. The theory library already spells, transposes and numbers chords. |
| ~~MP3 → the notes played~~ | No longer a goal (draft 8) | Built for one alto saxophone and kept; see section 7.2. |

Three things decide whether transcription feels good, in this order: getting the bar lines in
the right place (section 7.4), keeping chords plain unless the sound clearly says otherwise
(7.7), and showing how sure each chord is, with the alternatives one click away (7.7, 7.8).

---

## 2. Goals, assumptions and non-goals

### Goals

- A single desktop app for macOS (Apple Silicon is the development machine).
- Everything runs locally and offline.
- An MP3 becomes a chord chart: its bars, with the likely chord of each.
- The chart can be saved in an open format (MusicXML) so it is never locked into Muse.

### Assumptions for transcription

- The recording has a **steady beat** and a **harmony that can be heard**: chords played by
  a piano, guitar or band, or a single instrument whose line outlines them, as a jazz solo
  usually does.
- It may have any number of instruments. Muse does not need to be told which.
- The harmony moves no faster than once a bar. Quicker changes are heard as the chord that
  fills most of the bar.
- A free, unaccompanied melody with long notes is accepted, but its chords are guesses and
  are shown as such (section 7.7).

### Non-goals

- Editing sheet music in any form.
- Recording audio in the app and live microphone input.

**YouTube import (built 2026-12-13, for local use only).** Transcribe takes a YouTube link as
well as an MP3. Muse runs yt-dlp, installed by the user (`brew install yt-dlp ffmpeg`), to
fetch the video's sound as an MP3 into the application's cache folder, then opens it like a
chosen file. No API key is needed: the YouTube Data API never gives the sound, and yt-dlp gets
it the way the web player does. Muse bundles neither program, because yt-dlp must keep up with
YouTube's changes and `brew upgrade` is how it does. The programs are looked for in Homebrew's
folders as well as on `PATH`, since an application started from the Dock has a short `PATH`.
Only links to a video on youtube.com or youtu.be are accepted, one video and never a playlist,
up to 20 minutes and not live, and the link is passed after `--` so it cannot be read as an
option. YouTube's terms do not allow downloading where YouTube offers no download button, so
this stays a personal practice feature: it would need rethinking before Muse were shared.
- MIDI keyboard input.
- Writing out the notes, the melody or the rhythm of a recording (draft 8).
- Isolating instruments.
- Whole-song heatmaps and song comparison.
- Windows, Linux, mobile or web builds. The architecture should not prevent them, but they are
  not tested.

---

## 3. The two technical foundations

### 3.1 How sheet music gets drawn — decided

**Draft 8:** a chord chart is a grid of symbols and needs no engraver; the web view draws it
directly (section 5.1). Verovio is in the repository and draws the lead sheet built earlier.
Whether it stays, to draw the chart as slash notation for printing, is open question 2.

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

**Draft 8: not needed.** Chords are read from the spectrogram with no trained model (section
7.7), for a piano as for anything else. The rest of this section is kept as a record, and as
the starting point if a trained chord model is ever wanted (section 9, later candidates).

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
│   ├── muse-score       chord chart and score model; MusicXML and MIDI export; transposition
│   ├── muse-audio       MP3 decoding, resampling, playback engine, metronome, sampler
│   ├── muse-analysis    spectrograms, pitch-axis mapping, note-name profiles, onset strength
│   ├── muse-transcribe  beat grid, bar lines, the chord for each bar (and pitch tracking, 7.2)
│   └── muse-cli         command-line front end for testing every crate without the app
├── app/
│   ├── src-tauri        Tauri shell: commands, background jobs, project storage
│   └── ui               web front end: chord chart, keyboard visualiser, chord views,
│                        spectrogram view with bar lines and chord lane, transport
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
      ▼
 spectrogram ────────────────► spectrogram view                      muse-analysis
      │                              ▲
      ├─► onset strength             │ bar lines and the chord of each bar
      │        │                     │ drawn on top; all corrections
      │        ▼                     │ happen here
      │   beat grid ─────────────────┤                               muse-transcribe
      │     estimated, then adjusted │
      │        │                     │
      ▼        ▼                     │
 note-name profile of each bar       │                               muse-analysis
      │                              │
      ▼                              │
 chord for each bar ─────────────────┘                               muse-transcribe,
   candidates scored, then the                                       muse-theory
   likeliest sequence chosen
      │
      ▼
 chord chart (read-only) ──► MusicXML, PDF                           muse-score
      │
      ├──► instrument key selector (transposition)
      ├──► metronome, cursor, loop ──► keyboard visualiser
      └──► Chords screen: voicings, numerals, what could come next

 CHORD TOOLS:  chord views ⇄ muse-theory ⇄ suggestions ──► keyboard visualiser
               (the same chord table and progression rules choose the chords of a recording)
```

### 4.1 The iPhone app

**Ready for the App Store (2026-12-16).** The app is set up for a first release as an iPhone
app only, held in portrait: the Chords screen is laid out for a narrow screen, and on a phone
turned sideways or an iPad it would switch to the desktop's two columns, which have not been
tried by touch. It is always dark, so the status bar, form controls and the launch screen
(now the page's own colour, `#14161a`) match the page, and the window's background is that
colour too, so no white shows before the page draws. A privacy manifest says Muse tracks
nothing and collects nothing, and gives Apple's reasons for the four kinds of system call it
asks about that were found in the built app: file dates, user defaults, the time since start-up
and the active keyboards, all used only inside the app. The iOS version, 1.0.0, is set in
`tauri.ios.conf.json`, so the desktop app keeps the workspace version. Signing waits for an
Apple developer team; the steps are in the README.

**Sound on iOS.** In a web view on iOS, WebKit keeps the audio engine stopped until the end
of a tap (a finger landing does not count), and plays web audio as ambient sound, which the
ringer switch silences, whatever the app's own audio session says. So the sound module asks
for `navigator.audioSession.type = 'playback'` before it makes the engine, plays a silent
sample from the first tap's `touchend` or `click` to start it, and restarts the engine when
iOS has left it `interrupted` (after a call or a trip to the background). Playback sound
pauses other apps' music while Muse plays, as most music apps do.

**Sound after leaving the app.** On a phone, sound could stay silent after the app had been
in the background. Nothing in the page reacted to coming back, the tap listeners that start
sound were taken away once it had first started, and iOS can leave the engine stuck:
`interrupted` for good, or calling itself `running` while its clock stands still, and asking
it to resume does not always help. Now the page asks the engine to resume when it comes back
on screen, and every tap compares the engine's clock with the wall clock: an engine that was
started and has not moved for 600 ms is closed and a new one made, from the tap, which iOS
allows to start. The decoded notes are kept, and whatever was playing stops, since its timing
was on the old engine's clock. The simulator keeps sound running in the background, so this
was tried in a browser with the engine frozen by hand, not yet on a phone.


**The Chords screen alone (2026-12-16).** The phone app is the Chords screen and nothing else:
the navigation, the Melody button and the mention of the Score screen carry the
`desktop-only` class, which hides them when the `platform` command answers `ios` or
`android`, and a few sentences have a `phone-only` version that says tap instead of click.
Below 720px wide the Chords screen's two columns become one list, in this order: the chord on
show, the progression (with Play, tempo and the band), the chord builder, the suggestions and
the starting progressions. The other screens are still built into the app, only not shown, so
adding Melody back is a matter of showing its door. Tried in the simulator: the screen, the
builder, suggestions into the progression, and the swing band playing through it. Sound has not
been heard on a phone.

The spike that came before it, on 2026-12-13:

Tauri 2 builds the same project for iOS, and it was tried in the simulator. Every crate
compiled for `aarch64-apple-ios-sim` unchanged, the Rust commands answer, rustysynth loads both
SoundFonts from the bundle, and the dialog plugin opens the iOS Files picker. Two features need
a computer and are hidden on a phone, by a `platform` command the screens ask on start: the
YouTube fetch (iOS apps cannot run yt-dlp; the command refuses there as well) and printing
(the print command is compiled for the desktop only). The library is now also built as a
static library, which is how the iOS app links it, and `run()` is the mobile entry point.

The phone layout is one set of styles for screens narrower than 720px, which the desktop
window never is: the navigation becomes a tab bar along the bottom, every screen is one
column, the page keeps clear of the status bar, notch and home indicator (`viewport-fit=cover`
and the safe-area insets), keys are 30px wide and the keyboard scrolls itself to the lit keys,
and chord boxes stand two to a row. Taps do not wait to see if they are a double-tap zoom. At
launch the app sets the iOS audio session to playback, so Muse sounds with the silent switch on
and mixes with other apps, as an instrument should.

Still to do: recordings must be MP3, while iPhone recordings are usually M4A; the spectrogram
and score screens are laid out for a mouse; and neither sound nor transcription has been tried
on a real phone. Tauri CLI 2.11.5 is used because later versions need Rust 1.92.

## 5. Scores, chords and the keyboard

### 5.1 The chord chart

The Score screen shows the chord progression of the open recording.

- **A grid of bars**, four to a line, numbered, with the chord symbol of each bar in large
  type. A bar whose chord is the same as the one before shows a repeat sign (%), as hand-written
  charts do. A bar with no chord (silence, or nothing to go on) is marked N.C.
- **Each symbol shows how sure it is.** A chord Muse is unsure of is drawn lighter, and
  pointing at it lists the alternatives. The choice itself is changed in Transcribe (7.8).
- **Roman numerals** can be shown under the symbols, in the key Muse works out or one the
  user chooses. This is what makes a progression recognisable as a ii–V–I or a blues.
- **Read-only**, as the score always was.
- **A chord can be sent to the Chords screen**, to see it in a voicing on the keyboard and
  what the progression rules would expect next.
- Export as MusicXML (bars of slashes with the chord symbols above, which notation programs
  and other chart tools open), as PDF, and as plain text.

The lead sheet with a melody, and opening MusicXML files from disk, are no longer planned.

**As built (2026-12-13, step D).** The Score screen draws the chart as described: a white
page with the title, who it is written for, the key and the tempo, then the bars four to a
line, each with its number and its chord. It is a grid of text, not notation: Verovio is not
used (open question 2).

- A chord is a guess, and drawn lighter, when its confidence is under 0.2, the same line
  `muse chords` marks with a question mark. Pointing at a bar gives its time in the recording,
  its confidence out of 100 and its alternatives.
- Choosing a bar puts its chord on the keyboard below the chart, with its roman numeral and
  its alternatives beside it. Pressing an alternative plays it and shows its keys, so the two
  can be compared by ear; "Open in Chords" sends whichever is showing to the Chords screen,
  in the chart's key (the relative major of a minor key, since that screen has major keys
  only).
- Roman numerals are a tick box. The key is the one worked out, or one of 24 chosen from a
  list; choosing one works the chords out again, since the key favours the chords that belong
  to it.
- Three things can be said about the bars from this screen, because a chart at the wrong
  tempo is no use: the other tempo that fits ("Count it at 63"), the beats in a bar, and the
  bar line moved a beat earlier or later. Moving the bar line holds the tempo where it is.
  "Work it out again" forgets all three. They are kept with the open recording, not saved.
- "Send to Chords" makes the looped bars, or the whole chart, the progression on the Chords
  screen (section 5.6).
- Saved as MusicXML (bars of slashes, a chord symbol where the chord changes, `N.C.` where
  there is none, written by `muse-score`), as plain text (four bars to a line, a guess
  followed by `?`), and as PDF through the system's print dialog with print styles that leave
  only the page. Printing has not been tried in the application or on paper.

The recording is opened on the Transcribe screen, which also finds its notes; the chart does
not use them. It is listened to once, at concert tuning as `muse chords` does, the first time
the Score screen is shown, which takes a few seconds for a long recording. The chord itself
cannot be changed here or anywhere yet (step C).

The lead sheet is off the screen. Its code and commands, `muse-score`'s melody writer and
Verovio are still in the repository, unused by any screen.

### 5.2 Transposition by instrument key

A selector above the chart sets which instrument it is written for. Changing it rewrites the
chord symbols and the key together. (Before draft 8 it also moved the notes of the lead sheet;
the notes below about note spelling and opened files belong to that design.)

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

**Draft 8.** The list below was written for a score with notes; for the chord chart it reads
as follows. The cursor moves from bar to bar. What plays along is the **chords**, as a voicing
from section 5.5 on each bar, lit on the keyboard visualiser, or the **original MP3** with the
chart following it, which is the more useful of the two: the beat grid already ties every bar
to its place in the recording, so a loop over bars 9 to 12 loops that passage of the MP3.
Playing the MP3 slower without changing its pitch is built on the Transcribe screen (see
"Practice tools" below).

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

**As built (2026-12-13, step D).** Playing the Score screen plays the recording, and the
chart follows it: the bar that is sounding is coloured, its chord is lit on the keyboard, and
the page scrolls to keep it in view. Beside the recording, or without it, the chords can be
played in root position, one on each bar, and a click on each beat with the first accented.
A bar range loops that passage of the recording without a gap; holding Shift and choosing a
bar sets the range from the marked bar. A count-in is one bar of clicks at the speed of the bar
that follows. A click on a bar, or the arrow keys, moves the place; the space bar plays and
pauses.

The beats inside a bar are spaced evenly between its two bar lines, which is where the click
falls. Not built here: playing slower or faster (the Transcribe screen does, see below), beat
subdivisions, and a metronome with no recording. The earlier lead-sheet playback, with its
tempo percentage and the tune on a sampler, went with the lead sheet.

**Practice tools (2026-12-14).** Two additions for practising rather than transcribing:

- **Slower at the same pitch.** The Transcribe screen plays the recording at 90%, 75%, 60%
  or 50%. Playing a buffer at a lower rate would lower its pitch, so Rust stretches it instead
  (`muse_audio::stretch`, WSOLA): the recording is cut into 46 ms pieces overlapped by half,
  laid down further apart than they were taken, each taken from within 12 ms of its place at
  the point where it lines up best with the sound already laid down, so the waves join without
  a beat. The search compares every few samples first and then every sample near the best
  place, which slows a three-minute recording in about a second. Each speed is made once, when
  first chosen, and kept. The cursor reads the recording's place as the time played times the
  speed.
- **Loops on the recording.** A loop is a passage in seconds: the bar the cursor is in, or a
  Shift-drag across the picture, snapped to the nearest beat. It loops without a gap, at any
  speed, and the detected notes, when they play along, are scheduled again each time round.
- **A practice band on the Chords screen.** `muse_theory::backing` arranges each chord's bar
  in one of three styles: swing (a walking bass, a note a beat, ending a half step from the
  next chord's root, Charleston and two-and-four comping, the ride's swung pattern), straight
  (root and fifth, pushed chords, a backbeat) and ballad (half notes, held chords, soft
  cymbals). Each chord has four versions of its bar, which the playing takes in turn. The
  bass's roots sit between E1 and E♭2, and every note is on a four-string bass. The chords'
  hits carry no notes: they are struck with the voicing or guitar shape the chord is shown
  with. The bass and drums are made in the web view from oscillators and noise, as the
  stand-in piano is, so no further SoundFont is needed; a sampled upright bass is a possible
  improvement.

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
have (a shell of a triad) is greyed out. A chord is in root position unless another voicing
is chosen, on the Chords screen and on the Score screen's keyboard. Eleven progressions can be
started from in a major key and eight in a minor key (listed in the README), in a panel of
their own below the chord builder. The key selector offers the twelve major keys; minor
keys work in the commands but have no button yet.

**The piano (built 2026-12-13).** Every screen plays a sampled piano: FreePats' "Upright
Piano KW", a SoundFont of a Kawai upright (CC0, 55 MB, two velocity layers split at 80), kept in
`app/src-tauri/sounds` and bundled as a resource. Rust renders one key at a time with the
`rustysynth` crate (MIT, no dependencies): the key held for five seconds and let go, as a WAV
file (`piano_note`). The web view decodes each key once, keeps it, and plays
it, cutting it short with a damper when the note is shorter; a velocity picks the soft or the
hard recording and scales its loudness. Each screen fetches the keys it will need as soon as it
knows them (the progression, the chart's chords, the transcribed notes), so playing does not
wait. The web view still owns the clock, so this is half of phase 3: the sound is a sampled
piano, but `muse-audio` does not play it yet. The synthesised piano from the mockups stays as a
fallback for when the SoundFont cannot be had.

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

**The progression on the Chords screen (built 2026-12-13).** The chords collected on the
Chords screen are a progression that can be edited and looped:

- **Editing.** A chord of the progression is selected by clicking it. While it is selected the
  chord builder changes that chord in place, the chord on the keyboard can replace it or be
  inserted after it, the suggestions are for what follows it (the rules see the progression up
  to and including it), and it can be removed. Chords are moved by dragging, or with Alt and an
  arrow key. Each chord keeps its own voicing.
- **Playing.** Each chord is one bar at a tempo and a number of beats that can be set, with a
  click on each beat if wanted. A stretch of chords can be looped (Shift-click from the
  selected chord). Chords and clicks are scheduled on the audio clock a quarter of a second
  ahead, so a loop comes round without a gap, and the keys of every chord are worked out in
  one call (`voice_progression`) whenever the progression changes, so playing never waits on
  Rust.
- **Changing it while it plays.** A change to the chord that is sounding is heard at once: it
  is cut and the new chord struck for the rest of its bar, in time. A change to a chord yet to
  come is heard when the playing reaches it. Inserting, removing or moving chords keeps the
  playing where it is; if the chord sounding is removed, the one that takes its place starts
  at once.
- **From the Score screen.** "Send to Chords" makes the chart's looped bars, or all of it, the
  progression: one chord a bar at concert pitch, with the chart's tempo and beats in a bar,
  each labelled with its bar. Bars with no chord are left out. The Chords screen has major
  keys only, so a chart in a minor key arrives in its relative major.

Not built: saving a progression, undo, writing changes back to the chart (step C), and a
count-in.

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

### 5.8 Notes for a melodic line

**Decided (2026-12-13).** Given the chords, Muse suggests which notes go well with each one,
with the theory behind each suggestion. It suggests notes only, never a rhythm or a written
line: the player chooses when and how to play them. The suggestions draw on four kinds of
theory: the scale for each chord from its job in the key, guide tones (3rds and 7ths) and where
each goes in the next chord, approach notes, and the notes that lead into the next chord. They
appear on a new Melody screen working on the Chords screen's progression, with notes named in
the chosen instrument's written key and its range shaded.

The work is in three steps: the theory in `muse-theory` (step 1); the note map on the Melody
screen, where a chord's notes light the keyboard by kind (step 2); and the remaining choices
on screen, with the chords played and each chord's notes lit as it sounds (step 3).

**As built (2026-12-13, step 1).** `muse_theory::melody` answers, for a chord in a key and the
chord after it:

- **The scale and why.** Qualities with altered tensions name their own scale (altered,
  half-whole diminished, Phrygian dominant, Lydian dominant, whole tone, Lydian for maj7♯11,
  melodic minor for mMaj7, whole-half diminished for dim7). A plain dominant takes its scale
  from where it goes: Mixolydian down a fifth to a major chord, Phrygian dominant to a minor
  one, Lydian dominant sliding down a half step as a tritone substitute; without a resolution
  the key decides (the V is Mixolydian, a secondary dominant of a minor chord is Phrygian
  dominant). A minor 7th before the dominant a fourth above it is Dorian, as the ii of a ii–V.
  Every other chord takes, among the scales that go with its quality, the one that holds all
  its required tones and keeps the most of the key. That one rule gives Ionian on I, Dorian on
  ii, Phrygian on iii, Lydian on IV, Aeolian on vi and Locrian on vii, and Lydian on a borrowed
  ♭VImaj7.
- **All twelve notes, sorted** into chord tones (guide tones marked: the 3rd and 7th, the 6th
  of a sixth chord, the 4th of a suspended one), tensions (the scale's 9, 11 and 13), other
  scale notes, notes to avoid and notes outside the scale. A note to avoid is a scale note a
  half step above a chord tone, except the ♭9 and ♭13 a dominant is made to carry, and the
  major 3rd over a suspended chord. Each note carries a one-sentence reason.
- **Approach notes** into each chord tone: the half step below and the scale note above.
- **Leads** into the next chord: notes of the scale that are the same as, or a half or whole
  step from, a note of the next chord, its guide tones first.
- **Guide-tone moves**: each guide tone and the nearest guide tone of the next chord, a tie
  going down.

`progression_choices` does every chord at once, the last leading round to the first when the
progression loops. The tests check the textbook cases (a ii–V–I, the diatonic chords, secondary
and substitute dominants, the blues I7 and IV7, altered chords, the notes to avoid in each mode)
and that every quality in every key gets a scale holding its tones.

**As built (2026-12-13, step 2).** The Melody screen shows the Chords screen's progression as a
row of cards (numeral and scale on each) and, for the chosen card, the scale and its reason,
the keyboard lit by role and every note listed with its reason. The `melody_choices` command
writes the chords and the key for the chosen instrument before asking `muse_theory::melody`,
so every name and reason is in the player's written pitch; it then places each chord's notes
on the sounding keys within the instrument's range (written B♭3 to F♯6 for the saxophones,
F♯3 to D6 for the B♭ instruments, C3 to C6 at concert pitch). The keyboard stays at sounding
pitch, as section 5.7 requires, with written names on its keys; keys outside the range are
dimmed. Notes outside the scale are not lit but are listed. The progression's last chord leads
back to the first when the whole progression loops. The approaches, leads and guide-tone moves
are already in the command's answer, for step 3.

**As built (2026-12-13, step 3).** Below the notes, the screen lists, for the chosen chord,
the guide-tone moves and the leads into the next chord (headed with its name) and the approach
notes into each chord tone; the last chord shows its moves only when the whole progression
loops. Play uses the Chords screen's player (`playAlong` in `chords.js`) rather than a second
one, so the tempo, beats a chord, click and loop are the ones set there and the root-position
piano chords sound the same; the player tells the Melody screen each chord as it starts and the
screen selects that card. There is still no melody played and no rhythm suggested. The half
step below a chord tone keeps a white key's own name (F under F♯, not E♯).

### 5.9 Guitar shapes

**Decision (2026-12-13).** The Chords screen can show its chords for guitar instead of piano:
a Piano/Guitar switch replaces the keyboard with chord boxes for the chord on show, played on
a sampled guitar. Standard tuning only, for now. A tab of the progression under it was tried
and taken out again: it made the side column too long.

**As built (2026-12-13).** `muse_theory::guitar` searches the neck, four frets at a time, for
every set of frets whose lowest note is the chord's bass, that holds every tone the chord
cannot do without (its formula's non-optional tones; when no shape holds them all, the root,
third, seventh and altered tones) and sounds nothing else, on four strings or more with at
most one string left out in between. Fingers are given from the lowest fret up, the first
finger laid across the strings at the lowest fret as a barre when every string between is
pressed there or higher; a shape needing a fifth finger is dropped. Open strings are used
only when nothing above the fourth fret is pressed. Each shape is scored (more strings, every
tone held, fewer fingers, a small stretch, no gap) and the best at each place on the neck,
two frets apart, are kept, five at most, so C comes out as x32010 first, F as 133211, and
higher shapes after. For a progression a dynamic search picks one shape a chord, weighing each
shape's score against how far the hand moves; `muse_theory::guitar::tab` can still write
those shapes as tab, though no screen shows it. The `guitar_chords` command spells everything
for the key; the web view only draws the boxes (SVG). Playing strums the shape's notes a
string every 35 ms on FreePats' "Spanish classical guitar", a nylon-string guitar published
under CC0 like the piano (its readme sits beside it in `app/src-tauri/sounds`). The
steel-string guitar FreePats also offers was tried first; the nylon string was preferred. The
`piano_note` command renders a guitar note when asked for the `guitar` sound, from E2 to E6;
sound.js keeps those notes apart from the piano's and brings them up a little to the piano's
loudness, with a slightly slower release. The suggestions
moved into the main column, between the chord builder and Start from, so the side column is
only the progression. Not done yet: other tunings, a capo, choosing a progression chord's shape
by hand, and guitar on the Score and Melody screens.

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

**Draft 8.** Three stages, the same for every recording.

1. **Bars.** Where each beat and each bar line falls in the recording (7.4).
2. **Chord evidence.** For each bar, how strongly each of the twelve note names sounds, read
   from the spectrogram (7.7).
3. **Chords.** The sequence of chords, one a bar, that explains the evidence best while
   forming a likely progression (7.7).

All three run when an MP3 is opened, so a first chart appears with no input at all. The
spectrogram view (7.8) is where the bar lines and the chords are checked and corrected.

Sections 7.2, 7.3, 7.5 and 7.6 describe the earlier pipeline, which went through the notes:
note detection, quantisation into written rhythms, and a lead sheet. They are kept as a
record of what was built and measured. Each starts with a line saying where it stands now.

### 7.2 Alto saxophone note detection

**Draft 8: built, kept, no longer a goal.** The chord of a bar is not worked out from these
notes, because the chord has to survive exactly the cases where note detection fails. The
detector stays available from the command line (`muse detect`) and its notes can be drawn on
the spectrogram as a check. Work to make it follow arpeggios and echo better has stopped.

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

**Draft 8: dropped.** No piano model is planned; see section 3.2.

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

This stage matters most: a chord is the chord *of a bar*, so a bar line in the wrong place
gives a wrong chord however good the rest is.

**Draft 8: two changes to how the grid is found.**

- **The beat comes from the sound, not from detected notes.** For each hundredth of a second,
  add up how much louder each row of the spectrogram has become since the moment before.
  This onset strength rises at every attack, whatever plays it, and it replaces the curve of
  note starts that the beat tracker was built on. The tracker itself (likely beat lengths
  from the curve's self-similarity, then the path of beats that best follows the peaks) is
  unchanged, as are the measurements below of how it behaves.
- **The harmony helps choose the bar line.** With four beats in a bar there are four places
  the bar could start. Chords mostly change on bar lines, so the right choice is the one for
  which the note-name profiles (7.7) change most *across* bar lines and least *within* bars.
  This replaces the earlier guess from long notes on beats 1 and 3. The same test, comparing
  bars of three and four beats, gives a first guess at the time signature.

The tempo can still come out at half or double the true one, and a bar line can still be a
beat out. Both remain one-click corrections (7.8).

**As built (step A, 2026-12-13).** Three things turned out differently from the two points
above.

- *Onset strength* compares each row with the loudest of the rows a semitone either side of
  it three hundredths of a second earlier, on compressed levels and not in decibels. Without
  the neighbours, the widening of a note as it stops counted as a new note; in decibels, a
  faint sound appearing counted as much as a loud one. Rows below the F♯ under middle C are
  left out, because their long windows smear the moment a note starts.
- *The tempo is chosen by the harmony too, not only the bar line.* The first attempt reused
  the note-rhythm tempo choice of 7.5 on the onsets, and on a band it settled on half, double
  and five-quarters of the real tempo. Now the tracker lays beats at every tempo the onsets
  could mean, each is divided into bars at every half beat, and the division kept is the one
  that scores best on three things added together: how well the best chord fits each bar,
  how alike the two halves of each bar are, and how unlike the beat after each bar line is
  to the beat before it. Bars twice too short lose on the third; bars twice too long lose on
  the first two. Half beats are tried because the tracker can lock onto the offbeats.
- *So a bar, to Muse, is the stretch a chord lasts.* A tune whose every chord lasts two bars
  is read at half its tempo with one chord to a bar. The chart is the same chart; the tempo
  shown is not the one a player would count. `--tempo` settles it, and the other reading is
  printed.

Three beats against four is not tried yet: the beats in a bar are four unless given.

The text from here to the end of the section predates draft 8. "Note onsets" in it now reads
"onset strength".

The grid is hardest when one instrument plays alone: there is no drummer marking the beat.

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

**Draft 8: no longer needed.** A chord chart has no written rhythm. Of this section only the
key is still used, and it is now worked out from the note-name profile of the whole recording
(7.7). The rest is built and measured, and stays in `muse-transcribe` for `muse detect`.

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

**Draft 8: replaced by the chord chart** (section 5.1). The table and decision below are the
earlier design.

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

### 7.7 The chord for each bar

One chord per bar. This section is the centre of the design since draft 8.

**Step 1: the note-name profile of a bar.** Take the columns of the pitch-axis spectrogram
(6.2) that fall inside the bar and add them up, then fold the rows onto the twelve note
names: every C row into C, every C♯ row into C♯, and so on. The result is twelve numbers
saying how much of the bar's sound belongs to each note name. Three refinements matter:

- **Overtones.** A single note on any instrument also sounds an octave, a twelfth and two
  octaves and a third above itself, so a lone C adds energy to G and to E and looks like a
  C major chord. Before folding, each row is reduced by what the rows an octave, a twelfth
  and so on below it would explain. This is the step most likely to need tuning on real
  recordings.
- **Loudness.** Rows are compressed (a logarithm) before adding, so one loud note does not
  drown the rest of the chord.
- **The bass.** The lowest clear note of the bar is found separately, from the rows below
  about C3. In accompanied music it is usually the root, and it is what tells Am7 from C6,
  which contain the same four notes.

The rows are already tuned to the recording's own A (6.2), so a recording that is sharp or
flat needs no special handling.

**Step 2: scoring candidate chords.** Every root with every quality in the table below is a
candidate. A candidate scores well when the profile is strong on its chord tones and weak
elsewhere, and better still when the bass is its root. The qualities come from the chord
table of section 5.4, so a chord named here is spelled, transposed and voiced by the same
code as everywhere else in Muse.

| Qualities considered | Reported when |
|----------------------|---------------|
| Major, minor | The seventh is weak or absent |
| 7, maj7, m7, m7♭5, dim7, 6, m6 | The fourth note is clearly present. **The style is jazz** (decided 2026-12-13), so between a triad and its seventh chord that fit about equally, the seventh chord is named |
| Ninths, thirteenths, alterations, sus | Not in the first version. The plainest chord that explains the bar is preferred |
| No chord (N.C.) | The bar is silent or nearly so |

**Step 3: the likeliest sequence.** Bars are not decided one at a time. Muse chooses the
whole sequence of chords that scores best when each bar's fit is added to how likely each
chord is to follow the one before. That likelihood comes from the progression rules of
section 5.6 (a ii is probably followed by its V, a V by its I) and from the key, and it
includes a preference for staying on the same chord, since many chords last two bars. This
is what turns twelve noisy guesses into a blues. It is a shortest-path calculation over bars
(the Viterbi algorithm) and takes no noticeable time.

**The key** is worked out from the profile of the whole recording, by comparing it with the
standard major and minor key profiles. It is used to spell the chords (E♭, not D♯), for the
roman numerals, and to favour chords that belong to the key. The user can override it.

**What each bar reports.** The chosen chord, how sure Muse is (how far it scores above the
next candidate), and the next few candidates in order. Nothing is hidden: an unsure bar is
shown as unsure on the chart and in the chord lane, with its alternatives.

**What to expect.**

- **Accompanied music** (a piano, a guitar, a band with a bass): triads and seventh chords
  mostly right. The usual errors are a chord named for its relative (C6 for Am7), a rootless
  piano voicing named as the chord its upper notes spell when no bass plays the root, and a
  chord that lasts under half a bar going unnoticed.
- **One melody instrument alone**: the line only implies its chords. Lines that run up and
  down the chord, as much jazz improvisation does, give good evidence. A slow tune with long
  notes gives little: a held G fits C, Em, G, A7 and more. The progression rules then decide,
  so the answer is a sensible harmonisation, not necessarily the composer's. These charts are
  suggestions and the screen says so.
- **Tunes whose form repeats**: a solo over several choruses plays the same chords each
  time round. Finding the repeat and adding the evidence of all choruses together would help
  most where one chorus alone is unclear. It is not in the first version (section 9).

**How it will be judged.** On recordings whose chords are known: test recordings made from
the chord builder's own voicings to begin with, then real recordings with a published chart.
The measure is the share of bars with the right root, and the share with the right root and
quality. As with note detection, nothing is called done on synthetic recordings alone.

Chords are worked out at sounding pitch and transposed for the reader (section 5.2).

**As built (step A, 2026-12-13).** `muse chords recording.mp3` does all of the above. Where the
code differs from the description:

- *Note names.* Only the peaks of each column count (a row louder than the rows beside it),
  so the skirts of a loud note do not pass for its neighbours. A peak between two notes
  counts half: a played note is near enough in tune, while the seventh overtone of a note
  lies a third of a semitone flat of the nearest one. Each note is allowed to explain a
  share of what lies a twelfth, two octaves and a third, two octaves and a fifth, and two
  octaves and a seventh above it.
- *Scoring.* The time each note name sounded is square-rooted before chords are compared
  with it, so that a seventh touched once in a bar still counts as the chord's seventh. The
  fit is the cosine between that and the chord's tones, with the fifth weighted a little
  less. The bass adds to the chord on its root, and the bass of the bar's first beat counts
  four times as much as the rest, because a walking bass starts each bar on the root and
  then leaves it. Dominant, major and minor sevenths get a small head start over triads and
  sixths.
- *The key* is the one in which the best sequence of chords scores highest, with the
  whole-recording profile only settling close calls. The profile alone called a ii-V-I in C
  "G major".
- *The home chord.* In the chosen key, the chord on the tonic gets a small preference. A
  melody over B♭ has the notes of Gm7 and of Dm7, and without the preference the tonic bars
  of a solo were read as those.
- *Confidence* is the lead over the best chord that is a *different harmony*. Dm7 and F6
  have the same notes and always tie, which says nothing about how sure the bar is; chords
  on the same root, and chords whose notes are all in the other, are listed as alternatives
  but not counted as rivals.
- *Tuning.* The rows are tuned to A = 440 unless `--tuning` is given. Measuring the
  recording's own A from the spectrogram is not done yet.

**Measured on test recordings.** Six progressions of 8 or 12 bars (major and minor ii-V-I
turns, a blues, 90 to 180 beats a minute) played by the synthetic instrument of
`muse_transcribe::testing` two ways, with nothing given: not the tempo, the bar line or the
key. Run it with `cargo test -p muse-transcribe measure_chords -- --ignored --nocapture`.

| Playing | Tempo and bar line right | Key right | Root right | Root and quality right |
|---------|--------------------------|-----------|------------|------------------------|
| A band: walking bass, chords struck twice a bar | 6 of 6 | 5 of 6 | 52 of 52 bars | 51 of 52 |
| One line running up and down each chord | 6 of 6 | 6 of 6 | 49 of 52 | 47 of 52 |

The key missed is the blues, read as the key a fourth up because every chord of a blues is a
dominant seventh. The line's misses are three vi7 chords read as the I6 with the same notes
(the price of the home-chord preference), two F7 bars read as F, and a Dm7♭5 read as Fm6.

**Measured on real recordings** (2026-12-13, three MP3s, nothing given):

- *A saxophone solo on "After You've Gone"* (3:19). Read as B♭ major at 126 beats a minute
  in 105 bars. The chart shows the tune's 20-bar form five times over, each chord of the
  tune lasting one bar, so the bars held their place for the whole recording. Against the
  standard changes of the first twelve bars of each chorus (IV, iv, I, VI7, II7, V7, I, I7,
  IV, iv, I, VI7), over 60 bars: **root right in 37 (62%), root and kind of chord right in
  29 (48%), right root among the chord and its three alternatives in 49 (82%)**. The second
  chorus is right in 11 bars of 12; the fourth, where the soloist moves furthest from the
  tune, in 4. The remaining eight bars of the form were not scored, because the changes
  there differ between editions.
- *A live loop with a saxophone over it* (5:55). Read at 153 beats a minute in 225 bars. From
  bar 29 to bar 221 the chart is one four-bar loop, G♭maj7, B♭m7, E♭7, E♭7: 33 of the 49
  four-bar lines in that stretch read exactly so and 6 more differ in one bar. There is no
  chart to check it against; what it shows is that the tempo and the bar line stay locked to
  a band for six minutes and that the same music gives the same chords.
- *A saxophone solo with no chart to hand* (2:17). Read at 78 beats a minute as 45 bars,
  nearly all A♭6 (which is Fm7 with another root), with short moves to D♭6 and Cm7. Not
  checked against anything.

**What this says.** With accompaniment the method is good enough to build the screens on.
For one instrument alone it finds the bars and a recognisable chart, with about three bars
in five on the right root, and the right root is usually among the alternatives: so the
chord lane's one-click alternatives (7.8) matter as much as the chart itself, and pooling
the choruses of a repeating form is the most promising next gain, since the evidence missing
from one chorus is often in another. A reading taken over the whole of one solo is still
one take: none of these numbers is an average over many recordings.

### 7.8 Checking and correcting in the spectrogram view

**Draft 8.** The chart is read-only, so everything that can be corrected is corrected here.
The spectrogram shows the beats and numbered bar lines as vertical lines, and a **chord
lane** along the top with the chord of each bar, lighter where Muse is unsure.

- **Beat grid:** tempo (or the other likely tempo in one click), which beat starts the bar,
  beats in a bar, and individual bar lines where the player pushes or pulls.
- **A chord:** click a bar in the lane to see its ranked alternatives and pick one, or type
  a symbol. A corrected chord is fixed, and the bars around it are worked out again with that
  knowledge, so one correction often repairs its neighbours.
- **A known chart:** type the changes in (for example a twelve-bar blues in F) to replace
  the estimate altogether. Muse then only lines the chart up with the recording.
- **The key**, which respells every chord.
- **Checking by ear:** play the MP3 with the chord of the current bar sounding under it in a
  plain voicing, and shown on the keyboard visualiser. A wrong chord is heard at once.
- **Checking by eye:** the notes of the chosen chord can be drawn as faint bands across the
  bar, so it is visible whether the bright lines of the picture fall on them.
- Corrections are saved with the project (section 8).

Editing detected notes, which this section described before draft 8 and which the app has
today, is no longer part of the design.

None of this is required: a chart is produced without it. It is the difference between a rough
first pass and a chart worth practising from.

**Decided (2026-12-12):** corrections are allowed here and nowhere else. The score itself stays
read-only.

**As built (2026-12-13), for the earlier design.** The Transcribe screen draws the notes as bars (unsure ones as
dashed outlines) and the beats and numbered bar lines over the spectrogram. Notes can be
selected, raised and lowered by a semitone, started and ended earlier or later in steps of
20 ms, deleted and added by clicking on a pitch; unsure notes can be hidden in bulk, and all
corrections undone. The beat grid's tempo, bar start (a beat at a time), beats in a bar and
feel can be set, or the other likely tempo taken in one click. The recording plays with a
cursor, alone or with the detected notes on top. "Engrave lead sheet" opens the Score screen.
Not built: dragging notes, moving a single bar line, the chord lane, the keyboard visualiser
on this screen, and saving: corrections last only while the recording is open.

### 7.9 Running time

**Draft 8.** Decoding, the spectrogram, the beat and the chords together should take a few
seconds for a five-minute recording, most of it the spectrogram. Nothing needs a background
job or a progress bar beyond the steps the Transcribe screen already shows. This is an
estimate until the chord stages exist.

---

## 8. Data and storage

- **A transcription** is a folder, so that corrections survive (draft 8 layout):

  ```
  My Tune.muse/
  ├── project.json      tuning, key, time signature, beat grid, and for each bar the chord
  │                     chosen, whether the user chose it, and the ranked alternatives
  ├── source.mp3        the recording
  └── chart.musicxml    the chord chart, at sounding pitch
  ```

  The instrument-key selection is stored as a setting and applied on display, so the saved
  chart is never transposed twice.

- **Caches** (spectrograms) live in the application's data folder, keyed by a
  hash of the audio and the settings. Safe to delete at any time.
- **Chord progressions** built in the chord views are saved as small JSON files.

For a chord chart the model in `muse-score` needs only bars, chord symbols, key, time and
tempo. It already holds those, along with the notes, rests and ties of the earlier lead sheet.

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

### Order of work from draft 8

The table above is the record of the earlier plan. The work for the new goal:

| Step | Deliverable | Depends on |
|------|-------------|------------|
| A | **Chords from the command line.** `muse chords recording.mp3` prints the bars with the chord of each, its confidence and its alternatives. Underneath: onset strength and note-name profiles in `muse-analysis`; the beat tracker fed from onset strength; candidate scoring and the sequence search in `muse-transcribe`. Measured on test recordings with known chords, then on real ones, before any screen is changed. **Done (2026-12-13)**; measurements at the end of section 7.7. | Built parts |
| B | **Bar lines from the harmony**: which beat starts the bar, and three or four beats. **Which beat starts the bar was done with step A**, which could not place a chord without it. Three against four beats is not done. | A |
| C | **Transcribe screen**: chord lane, alternatives, typed chords and charts, the chord sounding under the MP3. The note-editing controls come off the screen; the detected notes stay as an optional overlay. | A |
| D | **Score screen as a chord chart**: grid, confidence, roman numerals, transposition, cursor and loop over the MP3, export. The lead sheet comes off the screen. **Done (2026-12-13)**; what was built is at the end of sections 5.1 and 5.3. | A |
| E | **Saving a project**, so corrections survive (section 8). | C |
| Later | Repeating forms (pooling choruses), which step A's measurements put first for a single instrument; measuring the recording's tuning from the spectrogram; two chords in a bar; extensions and alterations; slowing the MP3 without changing pitch; a trained chord model if the plain method is not accurate enough; sound from Rust (the old phase 3). | — |

Step A comes first for the same reason phase 6 did: it shows how good the chords are on your
own MP3s before the screens are rebuilt around them.

What happens to what is built: the note detector, the quantiser and the lead-sheet code in
`muse-score` stay, with their tests, behind `muse detect`. The lead-sheet view and its
Verovio engraver left the Score screen at step D; whether Verovio and the lead-sheet commands
then leave the repository is open question 2.

---

## 10. Risks

| Risk | Severity | Mitigation |
|------|----------|------------|
| Bar lines land in the wrong place, so every chord is taken over the wrong stretch | High | The harmony test for the bar line (7.4); one-click corrections to tempo and bar start (7.8). With MP3-only input there is no exact source for the beat. |
| Chords inferred from a single melody line are taken as fact | High | Confidence shown on every bar; ranked alternatives; typed-in charts. Stated plainly on the screen. |
| Overtones make single notes look like major chords | Medium | Overtone removal before folding (7.7), tuned on real recordings in step A. |
| A chord is named for a different chord with the same notes (Am7 and C6, rootless voicings) | Medium | The bass note; the progression rules; alternatives one click away. |
| The plain method is not accurate enough on real recordings | Medium | Step A measures it before any screen is built on it. A trained chord model is the upgrade path. |
| Harmony that changes twice a bar is flattened to one chord | Low | Accepted for the first version; two chords in a bar is a later candidate. |
| The tempo shown is half or double the one a player counts, because Muse's bar is the stretch a chord lasts (7.4) | Low | The chart is unaffected. The other tempo is shown and either can be chosen. |
| A tonic chord and its relative minor are confused when no bass plays (B♭6 and Gm7) | Medium | The home-chord preference (7.7), which in turn misreads some real vi chords; the other reading is always the first alternative. |
| A recording that is not at A = 440 is read against the wrong rows | Medium | `--tuning` for now; measuring the tuning from the spectrogram is a later candidate. |
| Low notes are blurred on the pitch axis, so the bass is misread | Low | The longest window is already used below 185 Hz (6.2); constant-Q later if needed. |

---

## 11. Open questions

1. **Chord suggestions.** The style is decided (jazz). Still open: are suggestions mainly for
   writing progressions, for re-harmonising an existing melody, or for practising the changes of
   standards?

2. **Verovio.** A chord chart does not need an engraver. Keeping Verovio (7.4 MB in the
   repository) would let the chart also be drawn and printed as slash notation on a staff;
   removing it makes the app smaller and simpler. Proposed: draw the chart as a grid first and
   decide once it can be seen. The grid is drawn (step D) and nothing loads Verovio now, so
   the decision can be made: remove it together with the app's lead-sheet commands, or keep
   both for a staff view.
3. **The note-level screens.** The Transcribe screen's note editing and the Score screen's
   lead sheet work today. Proposed: remove them from the screens when their replacements land
   (steps C and D), and keep the code behind the command line. The alternative is to keep
   the lead sheet as a second view of the Score screen.
4. **How many chords.** One a bar is the requirement. Is a second chord at the half bar
   wanted where the change is clear, as jazz charts often have, or would that clutter the
   chart?
5. **What kind of recordings come first.** The design now accepts anything with audible
   harmony. Which matters most to get right first: a saxophone alone, where the chords are
   implied, or recordings with accompaniment, where they are played?
