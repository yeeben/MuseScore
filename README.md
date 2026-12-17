# MuseScore

Muse is a desktop application for studying and practising music. It takes an MP3, finds its
bars and the likely chord of each, and shows them as a chord chart you can transpose and play
along with. It also names, builds and suggests chords on a piano keyboard. It is a Tauri
application with its core written in Rust.

![The Chords screen: Dm7 lit on the keyboard, the chord builder below, and a ii–V–I progression with the swing band chosen](docs/screenshots/chords-desktop.png)

> **Change of direction (design draft 8).** The goal of transcription is now the likely chord
> of each bar, shown as a chord chart, instead of the notes that were played. The Score screen
> is now that chart, and [`muse chords`](#finding-the-chords-of-a-recording) prints the same
> reading from the command line. The Transcribe screen was built for the earlier goal and
> still shows detected notes; a chord cannot be corrected by hand yet. See "Changes in draft
> 8" and section 7.7 of the [design document](DESIGN.md).

## What works today

| Part | State |
|------|-------|
| **Chords screen**: name the chord on the keyboard, build chords in a voicing, collect a progression, see what could come next, show it for guitar as chord boxes with fingering, played on a sampled guitar, and play it with a practice band (bass, chords and drums, in swing, straight or ballad style) | Built |
| **Melody screen**: which notes go well with each chord of the progression, sorted into chord tones, tensions and notes to use with care, with the scale that fits and why, for your instrument, how to move into the next chord, and playing along with each chord's notes lit as it sounds | Built |
| **Transcribe screen**: an MP3 as a spectrogram with the detected notes and the beat drawn on it, and both can be corrected; play it slower at the same pitch, and loop a bar or any passage | Built for alto saxophone |
| **Score screen**: the chords of the open recording as a chart, one chord to a bar, for any of five instruments, following the recording as it plays, with loop and export | Built |
| **`muse` command-line tool**: the chord tools and note detection without the app | Built |
| **The chord of each bar of an MP3** (`muse chords`): tempo, bar lines, key and a chord chart, from the command line | Built |
| Piano transcription | Not built |
| Correcting a chord by hand, and chords on the Transcribe screen, which still shows notes | Not built |
| Saving a project: corrections last until another recording is opened or the app is closed | Not built |
| **The piano**: every screen plays a real piano, recorded from a Kawai upright and rendered by Rust from a SoundFont | Built |
| Sound from Rust: the web view still schedules and plays every sound, the click and the recording too | Not built |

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

1. Press **Choose MP3 file** and pick a recording of one melody playing alone (Muse listens
   in an alto saxophone's range; there is no instrument to choose), or paste a YouTube link and press **Fetch from YouTube** (see below). Muse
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
   - **Slower:** choose a **Speed** of 90%, 75%, 60% or 50%. The recording plays slower at the
     same pitch. The first time a speed is chosen Muse takes a moment to slow the recording
     down (about a second for a three-minute one), and the button says **Slowing…** meanwhile.
   - **Loop:** press **This bar** to loop the bar the cursor is in, or hold Shift and drag
     across the picture to mark a passage, from beat to beat. Everything outside the loop is
     dimmed, and **Stop looping** ends it. Loop and speed work together, so a fast phrase can
     go round at half speed until it is learnt.
5. Press **Show chord chart** to see the recording's chords on the Score screen.

Scroll to move along the recording, pinch or Ctrl-scroll to zoom, and drag to pan. With the
picture focused, Space plays and pauses, the up and down arrows change the selected note's
pitch, and Delete removes it.

**From YouTube.** Fetching needs yt-dlp and ffmpeg on this computer:

```bash
brew install yt-dlp ffmpeg
```

No API key or sign-in is needed. The sound is saved as an MP3 in Muse's cache folder, so a
video fetched before opens at once. Videos up to 20 minutes. If fetching starts failing,
YouTube has usually changed something and `brew upgrade yt-dlp` fixes it. This is for your
own practice: YouTube's terms don't allow downloading. **Change recording** goes back to these
choices, with **Keep the open recording** to go back without changing it.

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
- **Practising the changes:** **Send to Chords** makes the looped bars, or the whole chart,
  the progression on the Chords screen, where it can be edited and looped.
- **Saving:** **Save MusicXML** (bars of slashes with the chord symbols, written for the
  chosen instrument, for notation programs), **Save as text**, and **Print or save PDF**.

### Chords

![The Chords screen in guitar view: five ways to play C6 as chord boxes with fingering](docs/screenshots/chords-guitar-desktop.png)

- Click piano keys to name the chord they make, in the key you choose.
- Build a chord from a root, a quality and a voicing (inversions, shell, rootless A and B, two
  hands), shown with the left hand in blue and the right in amber.
- Collect a progression with roman numerals: add the chord on the keys, pick a suggestion,
  start from a well-known progression, or press **Send to Chords** on the Score screen to
  bring over the chart's looped bars (or all of it). **Start from a progression**, below the
  chord builder, offers in a major key the ii–V–I, turnaround, tritone turnaround, backdoor
  ii–V, circle of fifths, rhythm changes, jazz and twelve-bar blues, I–V–vi–IV, I–vi–IV–V and
  the Canon; in a minor key the ii–V–i, minor turnaround, line cliché, circle of fifths, minor
  blues, Andalusian cadence, i–♭VI–♭III–♭VII and i–iv–v.
- **Edit any chord:** click it to select it, then change it with the builder, **Replace** it
  with the chord on the keys, **Insert after** it, or **Remove** it. Drag chords to reorder
  them. With a chord selected, the arrow keys move along, Alt and an arrow moves the chord,
  Delete removes it and Esc lets go.
- **Play and loop it:** each chord is a bar at the tempo and beats you set, with an optional
  click. Tick **Loop chords**, or Shift-click from the selected chord to another, to loop a
  stretch. Change a chord while it loops and the new one is heard straight away.
- **Practise with a band:** choose **Band**: **Swing**, **Straight** or **Ballad**, and press
  Play. An upright bass, drums and the chords play the progression in that style, to practise
  over. In swing the bass walks a note a beat into each next chord, the chords are short stabs
  off the beat and the ride cymbal swings; straight is even eighths with a backbeat; the ballad
  holds each chord over a bass in half notes. The chords are played in the voicing shown, or
  strummed on the guitar, and each bar varies a little each time round. The band plays on the
  Melody screen's Play too. **Off** goes back to one chord a bar.
- See what could come next, after the selected chord or the last one, with the reason for
  each suggestion.
- Press **Notes for a melody** to see which notes go well with each chord (see Melody below).
- **Guitar:** press **Guitar** at the top right. The keyboard gives way to chord boxes for the
  chord on show: up to five ways to play it, from the open position up the neck, each with
  its fingers (1 is the first finger), barre, open and unplayed strings, and the note and chord
  tone under every string. Click a box to choose it and hear it strummed on a sampled
  nylon-string guitar. **Play** on the progression strums one shape a chord, picked so the
  hand moves as little as it can, and the boxes follow the chord that is sounding. **Piano**
  switches back.

### Melody

Press **Notes for a melody** on the Chords screen, or choose **Melody** on the left. Each chord
of the progression is a card showing its roman numeral and the scale that fits it. Choose one
(or move along with the arrow keys) to see its notes:

- the scale that fits the chord here, from its job in the key, and why: Dorian on a ii,
  Mixolydian on a V, Phrygian dominant on a V going to a minor chord, and so on;
- the keyboard lit by what each note is: chord tones in amber with the guide tones (the 3rd
  and 7th) brighter and ringed, tensions in blue, other scale notes in grey, and notes to use
  with care in red;
- every note listed with the reason for it.

Choose your instrument at the top: names and reasons are written in its key (an alto sax reads
a concert Dm7 as Bm7), and its range is lit while the keys outside it are dimmed. The keys
themselves sound at concert pitch, as everywhere in Muse; click one to hear it.

Below the notes, for the chosen chord:

- **Into the next chord**: where each guide tone goes (the 7th of Dm7 stays as the 3rd of G7,
  its 3rd steps down to the 7th), and the notes that stay or move a half or whole step to a
  note of the next chord, those reaching its 3rd or 7th first. The last chord leads back to the
  first when the whole progression loops.
- **Approach notes**: into each chord tone from the half step below or the scale note above.

Press **Play** to hear the progression with the tempo, beats and loop set on the Chords screen:
each chord's card is chosen as it sounds, so its notes light up for you to play along. Leaving
the screen stops it.

## On the iPhone: the Chords screen

Muse also builds as an iPhone app, with Tauri's iOS support.
The phone app is the Chords screen alone: the keyboard and chord name, the chord builder,
guitar shapes, suggestions, the starting progressions, and the progression with its practice
band. There is no navigation and no Transcribe, Score or Melody screen. On a phone the
progression, with Play and Band, comes straight after the chord on show rather than at the
foot of the page, the keys are wide enough for a finger and the keyboard scrolls itself to the
lit keys. Sound plays with the ringer switch on silent, as a music app's does.

<p>
  <img src="docs/screenshots/iphone-chords.png" alt="The iPhone app: the key, Dm7 on the keyboard, and Play" width="300">
  &nbsp;
  <img src="docs/screenshots/iphone-progression.png" alt="The iPhone app playing a progression with the swing band, Am7 lit" width="300">
</p>

These were taken in the iPhone 15 simulator.

To build it you need Xcode, the Rust iOS targets, the Tauri command-line tool and XcodeGen:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

```bash
cargo install tauri-cli --version "=2.11.5" --locked
```

```bash
brew install xcodegen
```

Then, from `app/src-tauri`, build for the simulator; the app lands in
`gen/apple/build/arm64-sim/Muse.app`. Delete `gen/apple/build` first if an earlier build is
there: Tauri cannot replace it, and says so only near the end of a build that otherwise
succeeds.

```bash
cargo tauri ios build --debug --target aarch64-sim
```

The Xcode project Tauri generated is kept in `app/src-tauri/gen/apple`. After changing its
`project.yml`, run `xcodegen generate` in that folder.

### Opening it in Xcode

Open it through Tauri, from `app/src-tauri`, and leave that command running while you use
Xcode. Xcode's build compiles the Rust code by asking that command, so a Run started from an
Xcode you opened yourself stops with "failed to read CLI options".

```bash
cargo tauri ios run --open
```

This builds the screens into the app, so it works the same in a simulator and on your iPhone.
(`cargo tauri ios dev --open` serves them from the Mac instead, which a phone can reach only
with `--host` and both on the same Wi-Fi.)

Then in Xcode:

1. In the bar at the top, check the scheme is **muse-app_iOS**, and pick a simulator (an
   iPhone 15, say) or your iPhone as the place to run it.
2. Press **Run** (the triangle, or Cmd-R). The first build takes a few minutes, for the Rust.
3. For your own iPhone: plug it in and trust the Mac, turn on Developer Mode on the phone
   (Settings, Privacy & Security), and in Xcode choose the **muse-app** project, the
   **muse-app_iOS** target, **Signing & Capabilities**, and pick your team (sign in to your
   Apple account first, under Xcode, Settings, Accounts). A free Apple
   account works for your own phone, though the app then stops opening after seven days
   until you run it again. Tauri may set the team back when it next builds, so
   also add it to `tauri.ios.conf.json`, as in step 2 below.

Changes to the screens (`app/ui`) and to the Rust need another Run. Stop the Tauri command
with Ctrl-C when you are done.

### Putting it on the App Store

The project is ready for the App Store except for what needs your Apple account. What is
already set:

- Bundle ID `io.github.yeeben.muse`, version 1.0.0 (set for iOS alone in
  `app/src-tauri/tauri.ios.conf.json`; the desktop app keeps the workspace version).
- iPhone only, portrait only, always dark, Music category. On an iPad it runs as an iPhone app.
- The keyboard icon at every iOS size, and a dark launch screen to match the app.
- A privacy manifest, `gen/apple/muse-app_iOS/PrivacyInfo.xcprivacy`: no tracking and no data
  collected, with Apple's reasons for the system calls in the built app.
- `ITSAppUsesNonExemptEncryption` is false, so App Store Connect does not ask about export
  rules for each build: Muse uses no encryption of its own.
- Both instrument SoundFonts are CC0 public domain, so they can ship in the app.

What you need to do:

1. Join the [Apple Developer Program](https://developer.apple.com/programs/) and find your
   Team ID (ten letters and digits) under Membership details.
2. Add the team to `app/src-tauri/tauri.ios.conf.json`, so Tauri signs with it:

   ```json
   {
     "version": "1.0.0",
     "bundle": { "iOS": { "developmentTeam": "YOUR_TEAM_ID" } }
   }
   ```

3. Try it on your own iPhone first, from Xcode as above. Listen to the piano, guitar and
   band, with the ringer switch both ways.

4. In [App Store Connect](https://appstoreconnect.apple.com), make a new app with the bundle
   ID above. It needs a name that is free on the store (Muse alone is probably taken, and
   MuseScore is another company's product, so keep it out of the name), a description,
   screenshots at 6.9" and 6.5", a privacy policy link, and an age rating. For App
   Privacy, answer that no data is collected.
5. Build the upload, from `app/src-tauri`, raising the build number each time you upload the
   same version. The `.ipa` lands in `gen/apple/build/arm64/`.

   ```bash
   cargo tauri ios build --export-method app-store-connect --build-number 1
   ```

6. Upload the `.ipa` with Apple's Transporter app (or open the project with `--open` and use
   Xcode's Organizer), try it through TestFlight, then submit it for review.

If Apple's upload check emails about a missing privacy reason (ITMS-91053), add that API and
reason to the privacy manifest and upload a new build.

## Working on the code

### What is where

- [DESIGN.md](DESIGN.md): the design document, covering feasibility, architecture, each feature,
  what was measured and the order of work.
- [mockups/](mockups/): interactive mockups of the three screens. See
  [mockups/README.md](mockups/README.md) for how to open them.
- [crates/muse-theory](crates/muse-theory/): chord identification, voicings, transposition for
  transposing instruments, jazz chord suggestions, and the notes that go with each chord for
  a melodic line, with no dependencies.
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
- [app/src-tauri/sounds](app/src-tauri/sounds/): the instruments. A SoundFont of a Kawai
  upright piano, FreePats' "Upright Piano KW" (2022-02-21, 55 MB), and one of a nylon-string
  guitar, FreePats' "Spanish classical guitar" (2019-06-18, 20 MB), both CC0 public domain,
  with their readmes and the licence. The app renders notes from them with the
  `rustysynth` crate and bundles them as resources; if one is missing the screens fall back to
  a synthesised piano.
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
