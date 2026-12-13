/*
 * The application shell: the navigation on the left and whichever view it selects.
 *
 * Transcribe finds the notes in a recording, Score shows them as a lead sheet, and Chords is
 * the keyboard and chord tools.
 */
import { startChords } from './chords.js';
import { showScore, startScore, stopScore } from './score.js';
import * as sound from './sound.js';
import { startTranscribe, stop as stopTranscribe } from './transcribe.js';

const START_VIEW = 'chords';

function show(view) {
  // Nothing keeps playing on a screen that is no longer shown.
  if (view !== 'transcribe') stopTranscribe();
  if (view !== 'score') stopScore();
  for (const item of document.querySelectorAll('.nav-item')) {
    if (item.dataset.view === view) item.setAttribute('aria-current', 'page');
    else item.removeAttribute('aria-current');
  }
  for (const panel of document.querySelectorAll('.view')) {
    panel.hidden = panel.id !== `view-${view}`;
  }
  // The lead sheet is engraved from the transcription as it now stands.
  if (view === 'score') showScore();
}

for (const item of document.querySelectorAll('.nav-item')) {
  item.addEventListener('click', () => show(item.dataset.view));
}

// Sound may only start from a click or a key press, so wake the audio engine on the first one.
document.addEventListener('pointerdown', sound.wake, { capture: true });
document.addEventListener('keydown', sound.wake, { capture: true });

startTranscribe(() => show('score'));
startScore(() => show('transcribe'));
startChords();
show(START_VIEW);
