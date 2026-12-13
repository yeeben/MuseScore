/*
 * The application shell: the navigation on the left and whichever view it selects.
 *
 * Chords is the only screen that is built. Transcribe and Score are placeholders that say so.
 */
import { startChords } from './chords.js';
import * as sound from './sound.js';

const START_VIEW = 'chords';

function show(view) {
  for (const item of document.querySelectorAll('.nav-item')) {
    if (item.dataset.view === view) item.setAttribute('aria-current', 'page');
    else item.removeAttribute('aria-current');
  }
  for (const panel of document.querySelectorAll('.view')) {
    panel.hidden = panel.id !== `view-${view}`;
  }
}

for (const item of document.querySelectorAll('.nav-item')) {
  item.addEventListener('click', () => show(item.dataset.view));
}

// Sound may only start from a click or a key press, so wake the audio engine on the first one.
document.addEventListener('pointerdown', sound.wake, { capture: true });
document.addEventListener('keydown', sound.wake, { capture: true });

show(START_VIEW);
startChords();
