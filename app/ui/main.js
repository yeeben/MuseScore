/*
 * The application shell: the navigation on the left and whichever view it selects.
 *
 * Transcribe opens a recording and finds its notes, Score shows its chords as a chart, a bar
 * at a time, Chords is the keyboard and chord tools, and Melody shows which notes go well with
 * each chord of the Chords screen's progression.
 */
import { currentProgression, openChord, openProgression, startChords, stopChords } from './chords.js';
import { showMelody, startMelody, stopMelody } from './melody.js';
import { showScore, startScore, stopScore } from './score.js';
import { platform } from './api.js';
import * as sound from './sound.js';
import { recordingSound, startTranscribe, stop as stopTranscribe } from './transcribe.js';

const START_VIEW = 'chords';

/** The screen shown now. */
let current = null;

/** Stops whatever the screen shown now is playing. */
function stopPlaying() {
  if (current === 'transcribe') stopTranscribe();
  if (current === 'score') stopScore();
  if (current === 'chords') stopChords();
  if (current === 'melody') stopMelody();
}

function show(view) {
  // Nothing keeps playing on a screen that is no longer shown.
  if (current !== view) stopPlaying();
  current = view;
  for (const item of document.querySelectorAll('.nav-item')) {
    if (item.dataset.view === view) item.setAttribute('aria-current', 'page');
    else item.removeAttribute('aria-current');
  }
  for (const panel of document.querySelectorAll('.view')) {
    panel.hidden = panel.id !== `view-${view}`;
  }
  // The chart is of whichever recording is open now.
  if (view === 'score') showScore();
  // The notes are for the progression as it is now.
  if (view === 'melody') showMelody(currentProgression());
}

for (const item of document.querySelectorAll('.nav-item')) {
  item.addEventListener('click', () => show(item.dataset.view));
}

// Sound may only start from a click or a key press, so wake the audio engine on the first one.
// On iOS only the end of a tap counts, which listenForUnlock covers; it also replaces a sound
// engine that iOS has stopped for good, and playing stops then, as its timing is lost.
document.addEventListener('pointerdown', sound.wake, { capture: true });
document.addEventListener('keydown', sound.wake, { capture: true });
sound.listenForUnlock(stopPlaying);

startTranscribe(() => show('score'));
startScore({
  toTranscribe: () => show('transcribe'),
  toChords: (chord, key) => {
    show('chords');
    openChord(chord, key);
  },
  toProgression: (sent) => {
    show('chords');
    openProgression(sent);
  },
  recordingSound,
});
startChords();
startMelody({ toChords: () => show('chords') });
document.getElementById('to-melody').addEventListener('click', () => show('melody'));
show(START_VIEW);

// On a phone, what needs a computer (fetching from YouTube, printing) is hidden.
platform().then((name) => {
  document.documentElement.dataset.platform = name;
});
