# Muse interactive mockups

Clickable mockups of the three main screens described in [DESIGN.md](../DESIGN.md). They show
how the application is meant to behave. The Chords screen has since been built for real (see
the main [README](../README.md)); the other two are still mockups only, and none of the real
audio analysis or engraving is behind them.

| File | Screen | What you can try |
|------|--------|------------------|
| `Main.dc.html` | Transcribe | Choose an MP3 and instrument, watch the transcription steps, then correct notes, the beat grid and the chord for each bar on the spectrogram. |
| `Score.dc.html` | Score | Switch the instrument the lead sheet is written for, select bars to practise, and play with a metronome, count-in, loop and tempo control. |
| `Chords.dc.html` | Chords | Click piano keys to name a chord; build a chord in a jazz voicing (shell, rootless, two hands); collect a progression, play it, and get jazz-weighted suggestions for what comes next. |

## Opening them

Serve this folder and open the address it prints:

```bash
python3 -m http.server 4173 --bind 127.0.0.1
```

Then visit <http://localhost:4173/>. Opening `index.html` directly from disk also works in most
browsers.

## What is real and what is not

- All notes, chords and the "spectrogram" are fixed sample data: an eight-bar tune in E♭ major.
  Any MP3 you choose shows the same result.
- The piano and saxophone sounds are synthesised in the browser by `sound.js`; they are not
  recordings. The real application will use sampled instruments.
- Transcribe plays the detected notes, not the MP3 itself. Score plays the lead sheet with a
  metronome click. Chords plays keys, chords and progressions on the piano.
- The instrument and the chord for each bar carry over from Transcribe to Score. Note
  corrections do not: the lead sheet always shows the sample melody.
- The export buttons only confirm; no file is written.

## How the files work

Each screen is one self-contained file: a template inside `<x-dc>` and a small class in the
`<script type="text/x-dc">` block that holds the state and returns the values the template
shows. `support.js` is the small runtime that renders the template and re-renders it when the
state changes, and `sound.js` makes the instrument sounds. There is no build step and nothing to install.
