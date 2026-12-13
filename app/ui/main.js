/*
 * The application shell: the navigation on the left and whichever view it selects.
 *
 * Transcribe opens a recording and finds its notes, Score shows its chords as a chart, a bar
 * at a time, and Chords is the keyboard and chord tools.
 */
import { openChord, openProgression, startChords, stopChords } from './chords.js';
import { showScore, startScore, stopScore } from './score.js';
import * as sound from './sound.js';
import { recordingSound, startTranscribe, stop as stopTranscribe } from './transcribe.js';

const START_VIEW = 'chords';

function show(view) {
  // Nothing keeps playing on a screen that is no longer shown.
  if (view !== 'transcribe') stopTranscribe();
  if (view !== 'score') stopScore();
  if (view !== 'chords') stopChords();
  for (const item of document.querySelectorAll('.nav-item')) {
    if (item.dataset.view === view) item.setAttribute('aria-current', 'page');
    else item.removeAttribute('aria-current');
  }
  for (const panel of document.querySelectorAll('.view')) {
    panel.hidden = panel.id !== `view-${view}`;
  }
  // The chart is of whichever recording is open now.
  if (view === 'score') showScore();
}

for (const item of document.querySelectorAll('.nav-item')) {
  item.addEventListener('click', () => show(item.dataset.view));
}

// Sound may only start from a click or a key press, so wake the audio engine on the first one.
document.addEventListener('pointerdown', sound.wake, { capture: true });
document.addEventListener('keydown', sound.wake, { capture: true });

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
show(START_VIEW);
