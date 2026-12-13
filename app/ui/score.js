/*
 * The Score screen: the corrected transcription as a read-only lead sheet, written for the
 * instrument you choose, played with a metronome and a cursor that follows the notes.
 *
 * Rust engraves the score (app/src-tauri/src/score.rs): it answers with the MusicXML for the
 * page and with the tune as a list of notes saying when each is played. Verovio, a notation
 * engraver kept in app/ui/vendor, draws the MusicXML. This file puts the two together: it
 * shows the pages, keeps time, schedules the sound a little ahead, and lights the note that
 * is sounding on the page and on the keyboard.
 *
 * The page changes with the instrument; the sound and the keyboard never do.
 */
import { score, theory } from './api.js';
import { h, syncList } from './dom.js';
import { Keyboard } from './keyboard.js';
import * as sound from './sound.js';

const $ = (id) => document.getElementById(id);

const ENGRAVER = 'vendor/verovio-toolkit-wasm.js';
/* How far ahead sound is scheduled, and how often the schedule is topped up. */
const AHEAD_SECONDS = 0.25;
const EVERY_MS = 60;
/* A page of A4, in Verovio's tenths of a millimetre. */
const PAGE = { width: 2100, height: 2970 };

const state = {
  sheet: null, // the lead sheet as Rust last answered
  instrument: 'alto',
  key: null, // the sounding key chosen, or null for the one worked out
  percent: 100, // playing speed, as a share of the written tempo
  zoom: 1,
  cursor: 0, // where playing starts, in beats from the start of bar 1
  playing: null, // see play()
  noteElements: [], // for each note of the tune, the elements that draw it
  bars: [], // the element of each bar, in order
  lit: null, // the index of the note shown as sounding
};

let toolkit = null; // Verovio, once loaded
let toolkitWanted = null; // the promise of it
let keyboard = null;
let asked = 0; // counts lead-sheet requests, so a slow answer cannot overwrite a later one
let goToTranscribe = null;

/** Sets up the screen. `toTranscribe` is called by the "Go to Transcribe" button. */
export function startScore(toTranscribe) {
  goToTranscribe = toTranscribe;
  $('sc-to-transcribe').addEventListener('click', () => goToTranscribe && goToTranscribe());
  $('sc-play').addEventListener('click', togglePlay);
  $('sc-tempo-down').addEventListener('click', () => setPercent(state.percent - 5));
  $('sc-tempo-up').addEventListener('click', () => setPercent(state.percent + 5));
  for (const id of ['sc-metronome', 'sc-tune', 'sc-loop', 'sc-loop-from', 'sc-loop-to']) {
    $(id).addEventListener('change', () => {
      tidyLoop();
      showLoop();
      if (state.playing) play(position());
    });
  }
  $('sc-key').addEventListener('change', (event) => {
    state.key = event.target.value || null;
    refresh();
  });
  $('sc-zoom-out').addEventListener('click', () => setZoom(state.zoom / 1.15));
  $('sc-zoom-in').addEventListener('click', () => setZoom(state.zoom * 1.15));
  $('sc-save-musicxml').addEventListener('click', () => save('musicxml'));
  $('sc-save-midi').addEventListener('click', () => save('midi'));
  $('sc-print').addEventListener('click', print);
  $('sc-pages').addEventListener('click', onPageClick);
  $('view-score').addEventListener('keydown', (event) => {
    const typing = ['INPUT', 'SELECT', 'BUTTON'].includes(event.target.tagName);
    if (event.key === ' ' && !typing && state.sheet) {
      event.preventDefault();
      togglePlay();
    }
  });
  keyboard = new Keyboard($('sc-keyboard'), (midi) => sound.note(midi, sound.now() + 0.01, 0.6, 0.7));
  theory.keyboard('full').then((keys) => keyboard.setKeys(keys), showError);
}

/** Called each time the screen is shown: the transcription may have changed since. */
export function showScore() {
  refresh();
}

/** Stops playback. Called when another screen is shown. */
export function stopScore() {
  if (!state.playing) return;
  state.cursor = Math.max(0, Math.min(position(), lastBeat()));
  clearInterval(state.playing.timer);
  state.playing = null;
  sound.stopAll();
  $('sc-play').textContent = 'Play';
  showPlace(state.cursor);
}

/* ---------- Asking for the lead sheet and drawing it ---------- */

function showError(message) {
  const box = $('sc-error');
  box.textContent = message ? String(message) : '';
  box.hidden = !message;
}

function showStatus(message) {
  const box = $('sc-status');
  box.textContent = message || '';
  box.hidden = !message;
}

function showStage(hasSheet) {
  $('sc-empty').hidden = hasSheet;
  $('sc-review').hidden = !hasSheet;
  $('sc-instruments').hidden = !hasSheet;
  $('sc-exports').hidden = !hasSheet;
}

async function refresh() {
  stopScore();
  showError('');
  showStatus('');
  const mine = ++asked;
  let sheet;
  try {
    sheet = await score.leadSheet(state.instrument, state.key);
  } catch (error) {
    if (mine !== asked) return;
    state.sheet = null;
    showStage(false);
    $('sc-empty-why').textContent = `${error} The lead sheet is engraved from a transcription: open a recording in Transcribe, correct its notes and its beat, and come back.`;
    return;
  }
  if (mine !== asked) return;
  const first = !state.sheet;
  state.sheet = sheet;
  state.cursor = Math.min(state.cursor, lastBeat());
  showStage(true);
  showSheetFacts(first);
  await drawPages(mine);
  if (mine !== asked) return;
  showPlace(state.cursor);
}

function lastBeat() {
  return state.sheet ? state.sheet.bars * state.sheet.beats_per_bar : 0;
}

function showSheetFacts(first) {
  const sheet = state.sheet;
  syncList(
    $('sc-instruments'),
    sheet.instruments,
    () => h('button', { type: 'button', class: 'pill small' }),
    (button, choice) => {
      button.textContent = choice.label;
      button.setAttribute('aria-pressed', String(choice.id === sheet.instrument));
      button.onclick = () => {
        state.instrument = choice.id;
        refresh();
      };
    },
  );

  const transposing = sheet.key !== sheet.sounding_key;
  const select = $('sc-key');
  const worked = `Worked out: ${state.key ? '' : sheet.key}`.replace(/: $/, '');
  const options = [{ id: '', label: state.key ? 'Work it out from the notes' : worked }].concat(
    sheet.keys.map((key) => ({ id: key.id, label: key.label === key.id ? key.id : `${key.label} (sounds ${key.id})` })),
  );
  syncList(
    select,
    options,
    () => h('option', {}),
    (option, choice) => {
      option.value = choice.id;
      option.textContent = choice.label;
    },
  );
  select.value = state.key || '';

  const feel = sheet.swing ? 'swung eighth notes' : 'straight eighth notes';
  const key = transposing ? `${sheet.key} (sounds ${sheet.sounding_key})` : sheet.key;
  $('sc-summary').textContent =
    `${sheet.title}, written for ${sheet.written_for}. ${key}, ${Math.round(sheet.tempo_bpm)} beats a minute, ${feel}, ` +
    `${sheet.bars} bars of ${sheet.beats_per_bar}. No chord symbols yet: nothing works the chords out from a melody.`;

  syncList(
    $('sc-dots'),
    Array.from({ length: sheet.beats_per_bar }, (_, beat) => beat),
    () => h('span', {}),
    () => {},
  );
  for (const id of ['sc-loop-from', 'sc-loop-to']) $(id).max = String(sheet.bars);
  if (first) $('sc-loop-to').value = String(Math.min(4, sheet.bars));
  tidyLoop();
  showTempo();
}

/* Loads Verovio the first time a score is shown: it is several megabytes. */
function wantToolkit() {
  if (toolkitWanted) return toolkitWanted;
  toolkitWanted = new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = ENGRAVER;
    script.onerror = () => reject(new Error('missing'));
    script.onload = () => {
      // The engraver is WebAssembly and finishes starting a moment after its script loads.
      const started = Date.now();
      const tryIt = () => {
        try {
          resolve(new window.verovio.toolkit());
        } catch (error) {
          if (Date.now() - started > 20000) reject(error);
          else setTimeout(tryIt, 50);
        }
      };
      tryIt();
    };
    document.head.appendChild(script);
  });
  return toolkitWanted;
}

async function drawPages(mine) {
  const pages = $('sc-pages');
  const note = $('sc-sheet-note');
  state.noteElements = [];
  state.bars = [];
  state.lit = null;
  if (!toolkit) {
    note.hidden = false;
    note.textContent = 'Starting the engraver…';
    try {
      toolkit = await wantToolkit();
    } catch (error) {
      if (mine !== asked) return;
      pages.replaceChildren();
      note.textContent =
        error && error.message === 'missing'
          ? 'The page cannot be drawn: the engraver, Verovio, is not in app/ui/vendor. Playing, the keyboard and saving still work.'
          : `The page cannot be drawn: the engraver did not start (${error}). Playing, the keyboard and saving still work.`;
      return;
    }
    if (mine !== asked) return;
  }
  note.hidden = true;

  const sheet = state.sheet;
  try {
    toolkit.setOptions({
      pageWidth: PAGE.width,
      pageHeight: PAGE.height,
      pageMarginTop: 120,
      pageMarginBottom: 120,
      pageMarginLeft: 120,
      pageMarginRight: 120,
      scale: 100,
      breaks: 'auto',
      header: 'auto',
      footer: 'none',
      svgViewBox: true,
      // The paper ends below the last line, as a lead sheet of a few lines should.
      adjustPageHeight: true,
      harmDist: 1.2,
      spacingSystem: 14,
    });
    if (!toolkit.loadData(sheet.musicxml)) throw new Error('the score could not be read');
    const drawn = [];
    for (let page = 1; page <= toolkit.getPageCount(); page++) {
      drawn.push(h('div', { class: 'sheet-page' }, await pageDrawing(toolkit.renderToSVG(page))));
    }
    if (mine !== asked) return;
    pages.replaceChildren(...drawn);
    findNotes();
  } catch (error) {
    pages.replaceChildren();
    note.hidden = false;
    note.textContent = `The page could not be drawn: ${error.message || error}. Playing, the keyboard and saving still work.`;
  }
  setZoom(state.zoom);
  showLoop();
}

/*
 * Turns a page of Verovio's SVG into an element.
 *
 * Verovio puts two style sheets inside every page: a few rules for its own classes, and the
 * font its text uses for musical signs such as the note in "♩ = 140". The application's
 * content security policy rightly refuses style sheets that arrive inside content, so both
 * are taken out here. The rules are in styles.css instead (under ".sheet-page"), and the
 * font is handed to the web view directly, once.
 */
let textFont = null;

async function pageDrawing(svgText) {
  // Taken out of the text itself: even parsing a refused style sheet is reported as a breach.
  const bare = svgText.replace(/<style[^>]*>([\s\S]*?)<\/style>/g, (whole, rules) => {
    const font = /font-family:\s*'([^']+)'[^}]*base64,([A-Za-z0-9+/=]+)/.exec(rules);
    if (font && !textFont && window.FontFace) {
      const bytes = Uint8Array.from(atob(font[2]), (character) => character.charCodeAt(0));
      textFont = new FontFace(font[1], bytes.buffer)
        .load()
        .then((face) => document.fonts.add(face))
        .catch(() => {});
    }
    return '';
  });
  if (textFont) await textFont;
  const parsed = new DOMParser().parseFromString(bare, 'image/svg+xml');
  return document.importNode(parsed.documentElement, true);
}

/* Matches each note of the tune to the elements that draw it, by where it is written. */
function findNotes() {
  const pages = $('sc-pages');
  state.bars = Array.from(pages.querySelectorAll('g.measure'));
  const byBeat = new Map();
  for (const entry of toolkit.renderToTimemap()) {
    if (!entry.on || !entry.on.length) continue;
    // Twelfths of a beat: the grid the score is written on.
    byBeat.set(Math.round(entry.qstamp * 12), entry.on);
  }
  state.noteElements = state.sheet.notes.map((note) => {
    const ids = byBeat.get(Math.round(note.beat * 12)) || [];
    return ids.map((id) => document.getElementById(id)).filter(Boolean);
  });
}

function setZoom(zoom) {
  state.zoom = Math.max(0.5, Math.min(zoom, 2.2));
  $('sc-pages').style.setProperty('--zoom', String(state.zoom));
}

/* ---------- Where playing is ---------- */

const secondsPerBeat = () => 60 / ((state.sheet.tempo_bpm * state.percent) / 100);

/* The beat that is sounding now. While counting in, this is before the starting beat. */
function position() {
  const playing = state.playing;
  if (!playing) return state.cursor;
  const now = sound.now();
  // The schedule runs ahead of the sound, so use the latest stretch that has begun.
  let stretch = playing.stretches[0];
  for (const candidate of playing.stretches) {
    if (candidate.time <= now) stretch = candidate;
  }
  return stretch.beat + (now - stretch.time) / secondsPerBeat();
}

function loopRange() {
  if (!state.sheet || !$('sc-loop').checked) return null;
  const per = state.sheet.beats_per_bar;
  const from = Number($('sc-loop-from').value) || 1;
  const to = Number($('sc-loop-to').value) || from;
  return { start: (from - 1) * per, end: to * per };
}

/* Keeps the loop's bars inside the score and in order. */
function tidyLoop() {
  if (!state.sheet) return;
  const clamp = (value) => Math.max(1, Math.min(Math.round(Number(value) || 1), state.sheet.bars));
  const from = clamp($('sc-loop-from').value);
  const to = Math.max(from, clamp($('sc-loop-to').value));
  $('sc-loop-from').value = String(from);
  $('sc-loop-to').value = String(to);
}

function showLoop() {
  const loop = loopRange();
  const per = state.sheet ? state.sheet.beats_per_bar : 4;
  state.bars.forEach((bar, index) => {
    bar.classList.toggle('looped', Boolean(loop) && index * per >= loop.start && index * per < loop.end);
  });
}

function showTempo() {
  const bpm = Math.round((state.sheet.tempo_bpm * state.percent) / 100);
  $('sc-tempo').textContent = `${state.percent}% · ${bpm} bpm`;
}

function setPercent(percent) {
  const at = position();
  state.percent = Math.max(40, Math.min(Math.round(percent / 5) * 5, 200));
  showTempo();
  if (state.playing) play(Math.max(0, at));
}

/* ---------- Playing ---------- */

function togglePlay() {
  if (!state.sheet) return;
  if (state.playing) {
    stopScore();
    return;
  }
  const loop = loopRange();
  let from = state.cursor;
  if (loop && (from < loop.start || from >= loop.end)) from = loop.start;
  if (from >= lastBeat() - 0.01) from = loop ? loop.start : 0;
  play(from, $('sc-count-in').checked);
}

/*
 * Starts playing at a beat. Sound is scheduled a quarter of a second ahead and topped up
 * many times a second, so the tempo can change and a loop can come round without a gap.
 *
 * `stretches` records where each run of beats begins in audio time: one when playing starts
 * and one more each time a loop comes round.
 */
function play(from, countIn) {
  if (state.playing) clearInterval(state.playing.timer);
  sound.stopAll();
  const per = state.sheet.beats_per_bar;
  const startTime = sound.now() + 0.08;
  // A count-in is one bar of clicks before the starting beat.
  const firstBeat = countIn ? from - per : from;
  state.playing = {
    stretches: [{ time: startTime, beat: firstBeat }],
    scheduledTo: firstBeat,
    tuneFrom: from,
    clicksUntil: countIn ? from : -Infinity,
    timer: setInterval(schedule, EVERY_MS),
  };
  $('sc-play').textContent = 'Pause';
  schedule();
  requestAnimationFrame(follow);
}

function schedule() {
  const playing = state.playing;
  if (!playing) return;
  const spb = secondsPerBeat();
  const horizon = sound.now() + AHEAD_SECONDS;
  // A loop can come round more than once inside the window if it is very short.
  for (let guard = 0; guard < 16; guard++) {
    const stretch = playing.stretches[playing.stretches.length - 1];
    const timeOf = (beat) => stretch.time + (beat - stretch.beat) * spb;
    const loop = loopRange();
    const stopAt = loop && playing.scheduledTo < loop.end ? loop.end : lastBeat();
    const until = Math.min(stretch.beat + (horizon - stretch.time) / spb, stopAt);
    if (until > playing.scheduledTo) {
      scheduleBetween(playing.scheduledTo, until, timeOf, stopAt, spb);
      playing.scheduledTo = until;
    }
    if (until < stopAt) return;
    if (!loop || stopAt !== loop.end) {
      // The end of the score: stop once the sound has got there.
      if (sound.now() >= timeOf(stopAt)) finish();
      return;
    }
    playing.stretches.push({ time: timeOf(loop.end), beat: loop.start });
    playing.scheduledTo = loop.start;
    playing.tuneFrom = loop.start;
    if (playing.stretches.length > 8) playing.stretches.splice(0, playing.stretches.length - 8);
  }
}

/* Schedules the clicks and the notes that start in [from, to). */
function scheduleBetween(from, to, timeOf, stopAt, spb) {
  const playing = state.playing;
  const per = state.sheet.beats_per_bar;
  for (let beat = Math.ceil(from - 1e-9); beat < to - 1e-9; beat++) {
    if (!$('sc-metronome').checked && beat >= playing.clicksUntil) continue;
    sound.click(timeOf(beat), ((beat % per) + per) % per === 0);
  }
  if (!$('sc-tune').checked) return;
  for (const note of state.sheet.notes) {
    if (note.plays_at < from - 1e-9 || note.plays_at >= to - 1e-9 || note.plays_at < playing.tuneFrom - 1e-9) continue;
    // A note does not ring past the end of the loop or the score.
    const beats = Math.min(note.plays_for, stopAt - note.plays_at);
    sound.note(note.midi, timeOf(note.plays_at), Math.max(0.06, beats * spb * 0.95), 0.75);
  }
}

function finish() {
  stopScore();
  state.cursor = 0;
  showPlace(0);
}

function follow() {
  if (!state.playing) return;
  showPlace(position());
  requestAnimationFrame(follow);
}

/* Shows a place in the score: the bar and beat, the beat dots, and the note sounding there. */
function showPlace(beat) {
  const sheet = state.sheet;
  if (!sheet) return;
  const per = sheet.beats_per_bar;
  const countingIn = beat < (state.playing ? state.playing.tuneFrom : 0) - 1e-9 && state.playing && state.playing.clicksUntil > -Infinity;
  const inBar = ((Math.floor(beat + 1e-9) % per) + per) % per;
  $('sc-position').textContent = countingIn
    ? `Count in ${inBar + 1}`
    : `Bar ${Math.floor(Math.max(0, beat) / per + 1e-9) + 1}, beat ${inBar + 1}`;
  Array.from($('sc-dots').children).forEach((dot, index) => {
    dot.classList.toggle('on', Boolean(state.playing) && index === inBar);
    dot.classList.toggle('first', index === 0);
  });

  let sounding = null;
  if (!countingIn) {
    sheet.notes.forEach((note, index) => {
      if (note.plays_at <= beat + 1e-9 && beat < note.plays_at + note.plays_for - 1e-9) sounding = index;
    });
  }
  if (sounding === state.lit) return;
  for (const element of state.noteElements[state.lit] || []) element.classList.remove('playing');
  state.lit = sounding;
  const note = sounding == null ? null : sheet.notes[sounding];
  $('sc-sounding').textContent = note ? note.sounds : '–';
  $('sc-written').textContent = note ? note.written : '–';
  if (keyboard) keyboard.setLit(note ? [{ midi: note.midi, name: note.sounds }] : []);
  const elements = state.noteElements[sounding] || [];
  for (const element of elements) element.classList.add('playing');
  if (elements.length && state.playing) keepInView(elements[0]);
}

/* Scrolls the page, and only the page, so the note being played can be seen. */
function keepInView(element) {
  const frame = $('sc-sheet');
  const box = element.getBoundingClientRect();
  const within = frame.getBoundingClientRect();
  if (box.top < within.top + 40 || box.bottom > within.bottom - 60) {
    frame.scrollTop += box.top - within.top - within.height * 0.3;
  }
}

/* A click on a note starts from that note; a click elsewhere in a bar starts from the bar. */
function onPageClick(event) {
  if (!state.sheet) return;
  let beat = null;
  const noteElement = event.target.closest('g.note');
  if (noteElement) {
    const index = state.noteElements.findIndex((elements) => elements.includes(noteElement));
    if (index >= 0) beat = state.sheet.notes[index].plays_at;
  }
  if (beat == null) {
    const bar = state.bars.indexOf(event.target.closest('g.measure'));
    if (bar < 0) return;
    beat = bar * state.sheet.beats_per_bar;
  }
  state.cursor = beat;
  if (state.playing) play(beat);
  else showPlace(beat);
}

/* ---------- Saving and printing ---------- */

async function save(kind) {
  showError('');
  showStatus('');
  try {
    const path = await score.chooseExportPath(kind);
    if (!path) return;
    showStatus(`${await score.exportScore(kind, state.instrument, state.key, path)}.`);
  } catch (error) {
    showError(error);
  }
}

async function print() {
  showError('');
  if (!$('sc-pages').children.length) {
    showError('There is no page to print: the score has not been drawn.');
    return;
  }
  try {
    await score.print();
  } catch (error) {
    // Outside the application the web view prints itself.
    window.print();
  }
}
