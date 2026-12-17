/*
 * The Transcribe screen: choose an MP3, see it as a spectrogram with the detected notes and
 * the beat drawn on top, and correct both.
 *
 * Rust does the work (app/src-tauri/src/transcribe.rs): it decodes the file, finds the notes
 * and the beat, computes the spectrogram and applies every correction. This file draws what
 * Rust answers and forwards clicks. The only things decided here are presentation: colours,
 * zoom, scrolling, and where on the canvas a time or a pitch falls.
 */
import { transcribe } from './api.js';
import { h, syncList } from './dom.js';
import * as sound from './sound.js';

const $ = (id) => document.getElementById(id);

/* The magma colour map: equal steps in loudness look like equal steps in colour. */
const MAGMA = ['#000004', '#1d1147', '#51127c', '#832681', '#b73779', '#e75263', '#fc8961', '#fec488', '#fcfdbf'];
/* How far below the loudest cell is drawn as black, in decibels. */
const SHOWN_RANGE_DB = 62;
/* Columns in each pre-drawn strip of the picture. */
const TILE = 1024;
const STEPS = ['Reading the file', 'Finding the notes and the beat', 'Drawing the spectrogram', 'Loading the sound'];

const state = {
  recording: null, // { name, seconds, length, sample_rate, channels }
  info: null, // the spectrogram's shape and the notes of its rows
  tiles: [], // canvases, each TILE columns wide and one pixel a cell
  loudest: 255,
  transcription: null, // { notes, rhythm, summary, … } as Rust last answered
  selected: null, // the id of the selected note
  mode: 'select',
  allPitches: false,
  view: { start: 0, pixelsPerSecond: 60, lowRow: 0, highRow: 1 },
  cursor: 0, // seconds
  buffer: null, // the sound, ready to play
  speed: 1, // how fast it plays: 0.5 is half speed, at the same pitch
  slowed: new Map(), // speed → the sound slowed to it, or the promise of it while Rust works
  loop: null, // { start, end } in seconds of the recording: the passage played round and round
  playing: null, // { startedAt, offset, speed, loop, timer, stop() }
  playNotes: false,
  busy: false,
};

let onEngrave = null;

/** Sets up the screen. `engrave` is called when the chord chart is asked for. */
export function startTranscribe(engrave) {
  onEngrave = engrave;
  $('tr-choose').addEventListener('click', chooseRecording);
  // Changing the recording goes back to the choices: a file, or a YouTube link.
  $('tr-change').addEventListener('click', () => {
    stop();
    showError('');
    showStage('empty');
  });
  $('tr-keep').addEventListener('click', () => {
    showError('');
    showStage('review');
  });
  $('tr-link-form').addEventListener('submit', (event) => {
    event.preventDefault();
    fetchFromYoutube();
  });
  $('tr-engrave').addEventListener('click', () => {
    stop();
    if (onEngrave) onEngrave();
  });
  $('tr-play').addEventListener('click', togglePlay);
  $('tr-speeds').addEventListener('click', (event) => {
    const pill = event.target.closest('[data-speed]');
    if (pill) setSpeed(Number(pill.dataset.speed));
  });
  $('tr-loop-bar').addEventListener('click', loopThisBar);
  $('tr-loop-clear').addEventListener('click', () => setLoop(null));
  $('tr-mode-select').addEventListener('click', () => setMode('select'));
  $('tr-mode-add').addEventListener('click', () => setMode('add'));
  $('tr-hide-unsure').addEventListener('change', (event) => editNotes({ kind: 'hide_unsure', hide: event.target.checked }));
  $('tr-play-notes').addEventListener('change', (event) => {
    state.playNotes = event.target.checked;
    if (state.playing) play(place());
  });
  $('tr-zoom-in').addEventListener('click', () => zoomBy(1.6));
  $('tr-zoom-out').addEventListener('click', () => zoomBy(1 / 1.6));
  $('tr-zoom-fit').addEventListener('click', fitWholeRecording);
  $('tr-range').addEventListener('click', () => {
    state.allPitches = !state.allPitches;
    choosePitchRange();
    draw();
  });

  $('tr-tempo-down').addEventListener('click', () => nudgeTempo(-1));
  $('tr-tempo-up').addEventListener('click', () => nudgeTempo(1));
  $('tr-tempo-other').addEventListener('click', () => {
    const other = state.transcription.rhythm && state.transcription.rhythm.other_tempo_bpm;
    if (other) adjustGrid({ kind: 'tempo', bpm: other });
  });
  $('tr-downbeat-earlier').addEventListener('click', () => adjustGrid({ kind: 'shift_downbeat', beats: -1 }));
  $('tr-downbeat-later').addEventListener('click', () => adjustGrid({ kind: 'shift_downbeat', beats: 1 }));
  $('tr-bar-down').addEventListener('click', () => changeBeatsPerBar(-1));
  $('tr-bar-up').addEventListener('click', () => changeBeatsPerBar(1));
  $('tr-feel-auto').addEventListener('click', () => adjustGrid({ kind: 'feel', feel: 'auto' }));
  $('tr-feel-swing').addEventListener('click', () => adjustGrid({ kind: 'feel', feel: 'swing' }));
  $('tr-feel-straight').addEventListener('click', () => adjustGrid({ kind: 'feel', feel: 'straight' }));
  $('tr-grid-reset').addEventListener('click', () => adjustGrid({ kind: 'reset' }));

  const onSelected = (change) => () => {
    if (state.selected != null) editNotes({ ...change, id: state.selected });
  };
  $('tr-sel-down').addEventListener('click', onSelected({ kind: 'pitch', semitones: -1 }));
  $('tr-sel-up').addEventListener('click', onSelected({ kind: 'pitch', semitones: 1 }));
  $('tr-sel-start-earlier').addEventListener('click', onSelected({ kind: 'resize', start_by: -0.02, end_by: 0 }));
  $('tr-sel-start-later').addEventListener('click', onSelected({ kind: 'resize', start_by: 0.02, end_by: 0 }));
  $('tr-sel-end-earlier').addEventListener('click', onSelected({ kind: 'resize', start_by: 0, end_by: -0.02 }));
  $('tr-sel-end-later').addEventListener('click', onSelected({ kind: 'resize', start_by: 0, end_by: 0.02 }));
  $('tr-sel-delete').addEventListener('click', onSelected({ kind: 'delete' }));
  $('tr-sel-hear').addEventListener('click', () => {
    const note = selectedNote();
    if (note) sound.note(note.midi, sound.now() + 0.02, Math.max(0.25, note.end - note.start), 0.7);
  });
  $('tr-restore').addEventListener('click', () => editNotes({ kind: 'restore' }));

  const plot = $('tr-plot');
  plot.addEventListener('wheel', onWheel, { passive: false });
  plot.addEventListener('pointerdown', onPointerDown);
  plot.addEventListener('pointermove', onPointerMove);
  plot.addEventListener('pointerup', onPointerUp);
  plot.addEventListener('pointerleave', () => {
    if (!drag) $('tr-readout').textContent = '';
  });
  plot.addEventListener('keydown', onKeyDown);
  // The canvases are sized from the element, which has no size while the screen is hidden.
  new ResizeObserver(() => draw()).observe(plot);
}

/**
 * The sound of the open recording, as sound.playRecording() takes it, or null if none is
 * open. The Score screen plays the same recording.
 */
export function recordingSound() {
  return state.recording ? state.buffer : null;
}

/** Stops playback. Called when another screen is shown. */
export function stop() {
  if (state.playing) {
    clearInterval(state.playing.timer);
    state.playing.stop();
    state.cursor = Math.min(place(), state.recording ? state.recording.seconds : 0);
    state.playing = null;
  }
  sound.stopAll();
  $('tr-play').textContent = 'Play';
  drawOverlay();
}

/* ---------- Opening a recording ---------- */

function showError(message) {
  const box = $('tr-error');
  box.textContent = message ? String(message) : '';
  box.hidden = !message;
}

function showStage(stage) {
  $('tr-empty').hidden = stage !== 'empty';
  $('tr-working').hidden = stage !== 'working';
  $('tr-review').hidden = stage !== 'review';
  $('tr-change').hidden = stage !== 'review';
  $('tr-keep').hidden = stage !== 'empty' || !state.recording;
  $('tr-engrave').hidden = stage !== 'review' || !onEngrave;
}

function showSteps(done, steps) {
  syncList(
    $('tr-steps'),
    steps || STEPS,
    () => h('div', { class: 'step' }, h('span', { class: 'mark' }), h('span', {})),
    (row, label, index) => {
      row.classList.toggle('done', index < done);
      row.children[0].textContent = index < done ? '✓' : index === done ? '…' : '';
      row.children[1].textContent = label;
    },
  );
}

async function chooseRecording() {
  if (state.busy) return;
  showError('');
  let path;
  try {
    path = await transcribe.chooseRecording();
  } catch (error) {
    showError(error);
    return;
  }
  if (path) await openRecording(path);
}

/* Fetches the sound of the YouTube video whose link is in the box, then opens it. */
async function fetchFromYoutube() {
  if (state.busy) return;
  const link = $('tr-link').value.trim();
  if (!link) {
    $('tr-link').focus();
    return;
  }
  showError('');
  stop();
  state.busy = true;
  $('tr-working-title').textContent = 'Fetching the sound from YouTube';
  showStage('working');
  showSteps(0, ['Fetching the sound from YouTube (this can take a minute)', ...STEPS]);
  let path;
  try {
    path = await transcribe.fetchYoutube(link);
  } catch (error) {
    showStage('empty');
    showError(error);
    return;
  } finally {
    state.busy = false;
  }
  $('tr-link').value = '';
  await openRecording(path);
}

async function openRecording(path) {
  stop();
  state.busy = true;
  const before = state.recording ? 'review' : 'empty';
  $('tr-working-title').textContent = 'Opening the recording';
  showStage('working');
  showSteps(0);
  try {
    const recording = await transcribe.openRecording(path);
    $('tr-working-title').textContent = `Transcribing ${recording.name}`;
    showSteps(1);
    const transcription = await transcribe.findNotes();
    showSteps(2);
    const info = await transcribe.makeSpectrogram();
    const cells = new Uint8Array(await transcribe.spectrogramCells());
    showSteps(3);
    const samples = new Int16Array(await transcribe.recordingAudio());
    showSteps(4);

    state.recording = recording;
    state.info = info;
    state.transcription = transcription;
    state.selected = null;
    state.cursor = 0;
    state.buffer = sound.makeRecording(samples, recording.sample_rate);
    state.slowed = new Map();
    state.loop = null;
    showPractice();
    buildTiles(cells);
    $('tr-file').textContent = `${recording.name} · ${recording.length}`;
    $('tr-hide-unsure').checked = false;
    showStage('review');
    state.allPitches = false;
    choosePitchRange();
    state.view.start = 0;
    state.view.pixelsPerSecond = Math.max(plotWidth() / Math.min(recording.seconds, 20), 4);
    showTranscription();
  } catch (error) {
    showStage(before);
    showError(error);
  } finally {
    state.busy = false;
  }
}

/* ---------- The picture ---------- */

function colourTable() {
  const stops = MAGMA.map((hex) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16)));
  const table = new Uint8Array(256 * 3);
  for (let level = 0; level < 256; level++) {
    const along = (level / 255) * (stops.length - 1);
    const lower = Math.min(Math.floor(along), stops.length - 2);
    const share = along - lower;
    for (let channel = 0; channel < 3; channel++) {
      table[level * 3 + channel] = Math.round(stops[lower][channel] * (1 - share) + stops[lower + 1][channel] * share);
    }
  }
  return table;
}

/* Colours every cell once, into strips that are then scaled onto the screen. */
function buildTiles(cells) {
  const { columns, rows, floor_db: floorDb } = state.info;
  state.cells = cells;
  let loudest = 0;
  for (let i = 0; i < cells.length; i++) if (cells[i] > loudest) loudest = cells[i];
  state.loudest = loudest;
  // A byte covers floor_db to 0 dB; show the top SHOWN_RANGE_DB of what is in the recording.
  const span = (SHOWN_RANGE_DB / -floorDb) * 255;
  const black = Math.max(0, loudest - span);
  const colours = colourTable();
  const lookup = new Uint8Array(256);
  for (let level = 0; level < 256; level++) {
    lookup[level] = Math.round(Math.max(0, Math.min(1, (level - black) / Math.max(1, loudest - black))) * 255);
  }

  state.tiles = [];
  for (let first = 0; first < columns; first += TILE) {
    const width = Math.min(TILE, columns - first);
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = rows;
    const context = canvas.getContext('2d');
    const image = context.createImageData(width, rows);
    for (let column = 0; column < width; column++) {
      const from = (first + column) * rows;
      for (let row = 0; row < rows; row++) {
        const colour = lookup[cells[from + row]] * 3;
        // The top of the image is the highest row.
        const pixel = ((rows - 1 - row) * width + column) * 4;
        image.data[pixel] = colours[colour];
        image.data[pixel + 1] = colours[colour + 1];
        image.data[pixel + 2] = colours[colour + 2];
        image.data[pixel + 3] = 255;
      }
    }
    context.putImageData(image, 0, 0);
    state.tiles.push(canvas);
  }
}

function plotWidth() {
  return $('tr-plot').clientWidth || 800;
}

function plotHeight() {
  return $('tr-plot').clientHeight || 440;
}

/* The rows to show: around the notes that were found, or everything. */
function choosePitchRange() {
  const { rows, rows_per_semitone: per, keys } = state.info;
  $('tr-range').setAttribute('aria-pressed', String(state.allPitches));
  const notes = state.transcription ? state.transcription.notes : [];
  if (state.allPitches || !notes.length) {
    const low = state.allPitches ? 0 : 20 * per;
    const high = state.allPitches ? rows - 1 : 74 * per;
    state.view.lowRow = Math.max(0, low);
    state.view.highRow = Math.min(rows - 1, high);
    return;
  }
  const lowest = Math.min(...notes.map((note) => note.midi));
  const highest = Math.max(...notes.map((note) => note.midi));
  // Room below, and an octave above for the first overtone.
  state.view.lowRow = Math.max(0, (lowest - keys[0].midi - 4) * per);
  state.view.highRow = Math.min(rows - 1, (highest - keys[0].midi + 14) * per);
}

const xOf = (seconds) => (seconds - state.view.start) * state.view.pixelsPerSecond;
const secondsAt = (x) => state.view.start + x / state.view.pixelsPerSecond;
const rowHeight = () => plotHeight() / (state.view.highRow - state.view.lowRow + 1);
/* The top edge of a row on the screen. Rows count upwards; the screen counts downwards. */
const yOfRow = (row) => (state.view.highRow + 1 - row) * rowHeight() - rowHeight();
const rowAt = (y) => state.view.highRow - Math.floor(y / rowHeight());
const middleRowOf = (midi) => (midi - state.info.keys[0].midi) * state.info.rows_per_semitone + (state.info.rows_per_semitone - 1) / 2;

function keepInView() {
  const visible = plotWidth() / state.view.pixelsPerSecond;
  const latest = Math.max(0, state.recording.seconds - visible * 0.5);
  state.view.start = Math.max(-visible * 0.02, Math.min(state.view.start, latest));
}

function sizeCanvas(canvas, width, height) {
  const scale = window.devicePixelRatio || 1;
  const w = Math.max(1, Math.round(width * scale));
  const hgt = Math.max(1, Math.round(height * scale));
  if (canvas.width !== w || canvas.height !== hgt) {
    canvas.width = w;
    canvas.height = hgt;
  }
  const context = canvas.getContext('2d');
  context.setTransform(scale, 0, 0, scale, 0, 0);
  return context;
}

function draw() {
  if (!state.info || $('view-transcribe').hidden || $('tr-review').hidden) return;
  keepInView();
  drawPicture();
  drawKeys();
  drawOverlay();
}

function drawPicture() {
  const width = plotWidth();
  const height = plotHeight();
  const context = sizeCanvas($('tr-picture'), width, height);
  context.fillStyle = MAGMA[0];
  context.fillRect(0, 0, width, height);
  const { rows, hop_seconds: hop } = state.info;
  const { lowRow, highRow, pixelsPerSecond } = state.view;
  const pixelsPerColumn = pixelsPerSecond * hop;
  // Smooth when columns are squeezed together; keep cells crisp when they are spread out.
  context.imageSmoothingEnabled = pixelsPerColumn < 3;
  const firstColumn = Math.max(0, Math.floor(secondsAt(0) / hop));
  const lastColumn = Math.min(state.info.columns - 1, Math.ceil(secondsAt(width) / hop));
  for (let tile = Math.floor(firstColumn / TILE); tile <= Math.floor(lastColumn / TILE); tile++) {
    const canvas = state.tiles[tile];
    if (!canvas) continue;
    const from = Math.max(firstColumn, tile * TILE);
    const to = Math.min(lastColumn, tile * TILE + canvas.width - 1);
    if (to < from) continue;
    // A column is centred on its own moment.
    const x = xOf((from - 0.5) * hop);
    context.drawImage(
      canvas,
      from - tile * TILE,
      rows - 1 - highRow,
      to - from + 1,
      highRow - lowRow + 1,
      x,
      0,
      (to - from + 1) * pixelsPerColumn,
      height,
    );
  }
}

/* The piano keys up the side: each note of the pitch axis, the Cs named. */
function drawKeys() {
  const canvas = $('tr-keys');
  const width = canvas.clientWidth || 52;
  const height = plotHeight();
  const context = sizeCanvas(canvas, width, height);
  const { keys, rows_per_semitone: per } = state.info;
  const semitone = rowHeight() * per;
  context.fillStyle = '#14161a';
  context.fillRect(0, 0, width, height);
  context.font = '11px system-ui, sans-serif';
  context.textBaseline = 'middle';
  keys.forEach((key, index) => {
    const top = yOfRow(index * per + per - 1);
    if (top > height || top + semitone < 0) return;
    context.fillStyle = key.black ? '#262a32' : '#e8eaed';
    context.fillRect(0, top + 0.5, key.black ? width * 0.62 : width, Math.max(1, semitone - 1));
    const isC = /^C-?\d/.test(key.name);
    if (!key.black && (isC || semitone >= 13)) {
      context.fillStyle = '#14161a';
      context.fillText(key.name, width - context.measureText(key.name).width - 4, top + semitone / 2 + 0.5);
    }
  });
}

/* Everything drawn over the picture: the beat, the notes and the playback cursor. */
function drawOverlay() {
  if (!state.info || $('tr-review').hidden) return;
  const width = plotWidth();
  const height = plotHeight();
  const context = sizeCanvas($('tr-overlay'), width, height);
  context.clearRect(0, 0, width, height);
  const { rows_per_semitone: per } = state.info;
  const transcription = state.transcription;
  if (!transcription) return;

  const rhythm = transcription.rhythm;
  if (rhythm) {
    const beatWidth = (60 / rhythm.tempo_bpm) * state.view.pixelsPerSecond;
    context.font = '600 11px system-ui, sans-serif';
    context.textBaseline = 'top';
    rhythm.beats.forEach((time, index) => {
      const x = Math.round(xOf(time)) + 0.5;
      if (x < -1 || x > width + 1) return;
      const barLine = index % rhythm.beats_per_bar === 0;
      // Bar lines always; beats only when there is room between them.
      if (!barLine && beatWidth < 14) return;
      if (barLine && beatWidth * rhythm.beats_per_bar < 10) return;
      context.strokeStyle = barLine ? 'rgba(92, 200, 224, 0.75)' : 'rgba(92, 200, 224, 0.28)';
      context.lineWidth = 1;
      context.beginPath();
      context.moveTo(x, 0);
      context.lineTo(x, height);
      context.stroke();
      if (barLine && beatWidth * rhythm.beats_per_bar >= 26) {
        const label = String(index / rhythm.beats_per_bar + 1);
        context.fillStyle = 'rgba(20, 22, 26, 0.8)';
        context.fillRect(x + 1, 0, context.measureText(label).width + 8, 16);
        context.fillStyle = '#5cc8e0';
        context.fillText(label, x + 5, 3);
      }
    });
  }

  // The passage looped: everything outside it is dimmed, and its ends are drawn.
  if (state.loop) {
    const left = xOf(state.loop.start);
    const right = xOf(state.loop.end);
    context.fillStyle = 'rgba(20, 22, 26, 0.6)';
    if (left > 0) context.fillRect(0, 0, Math.min(left, width), height);
    if (right < width) context.fillRect(Math.max(0, right), 0, width - Math.max(0, right), height);
    if (right >= 0 && left <= width) {
      context.strokeStyle = 'rgba(242, 163, 58, 0.9)';
      context.lineWidth = 2;
      for (const x of [left, right]) {
        context.beginPath();
        context.moveTo(Math.round(x) + 0.5, 0);
        context.lineTo(Math.round(x) + 0.5, height);
        context.stroke();
      }
    }
  }

  const tall = Math.max(5, rowHeight() * per);
  for (const note of transcription.notes) {
    const x = xOf(note.start);
    const w = Math.max(2, (note.end - note.start) * state.view.pixelsPerSecond);
    if (x > width || x + w < 0) continue;
    const middle = yOfRow(middleRowOf(note.midi)) + rowHeight() / 2;
    const y = middle - tall / 2;
    const selected = note.id === state.selected;
    context.globalAlpha = note.hidden ? 0.25 : 1;
    context.lineWidth = selected ? 2.5 : 1.5;
    context.strokeStyle = selected ? '#ffffff' : note.unsure ? '#ffc46b' : '#14161a';
    if (note.unsure && !selected) {
      // An unsure note is an outline, so the sound underneath shows through.
      context.fillStyle = 'rgba(242, 163, 58, 0.18)';
      context.setLineDash([4, 3]);
    } else {
      context.fillStyle = note.added ? 'rgba(92, 200, 224, 0.9)' : 'rgba(242, 163, 58, 0.9)';
      context.setLineDash([]);
    }
    context.beginPath();
    context.rect(x + 0.5, y + 0.5, w, tall);
    context.fill();
    context.stroke();
    context.setLineDash([]);
    context.globalAlpha = 1;
  }

  const cursor = Math.round(xOf(state.playing ? place() : state.cursor)) + 0.5;
  if (cursor >= 0 && cursor <= width) {
    context.strokeStyle = '#ffffff';
    context.lineWidth = 1.5;
    context.beginPath();
    context.moveTo(cursor, 0);
    context.lineTo(cursor, height);
    context.stroke();
  }
}

/* ---------- What Rust found, in words and controls ---------- */

function selectedNote() {
  const notes = state.transcription ? state.transcription.notes : [];
  return notes.find((note) => note.id === state.selected) || null;
}

function showTranscription() {
  const transcription = state.transcription;
  // The piano's keys for every note, fetched now so that playing the notes starts on time.
  sound.prepare(transcription.notes.map((note) => note.midi), 0.6);
  if (state.selected != null && !selectedNote()) state.selected = null;
  $('tr-summary').textContent = transcription.summary;
  $('tr-tuning').textContent = `Tuned to A = ${transcription.tuning_hz.toFixed(1)} Hz`;
  showPractice();
  $('tr-restore').hidden = !transcription.edited;
  $('tr-hide-unsure').checked = transcription.hide_unsure;

  const rhythm = transcription.rhythm;
  for (const id of ['tr-tempo-down', 'tr-tempo-up', 'tr-downbeat-earlier', 'tr-downbeat-later', 'tr-grid-reset']) {
    $(id).disabled = !rhythm;
  }
  $('tr-tempo').textContent = rhythm ? `${Math.round(rhythm.tempo_bpm)} bpm` : '–';
  const other = $('tr-tempo-other');
  other.hidden = !(rhythm && rhythm.other_tempo_bpm && !rhythm.tempo_given);
  if (!other.hidden) other.textContent = `Use ${Math.round(rhythm.other_tempo_bpm)}`;
  $('tr-bar').textContent = rhythm ? String(rhythm.beats_per_bar) : '4';
  $('tr-feel-auto').setAttribute('aria-pressed', String(Boolean(rhythm) && !rhythm.feel_given));
  $('tr-feel-swing').setAttribute('aria-pressed', String(Boolean(rhythm) && rhythm.feel_given && rhythm.feel === 'swing'));
  $('tr-feel-straight').setAttribute('aria-pressed', String(Boolean(rhythm) && rhythm.feel_given && rhythm.feel === 'straight'));
  $('tr-grid-summary').textContent = rhythm
    ? `${rhythm.summary}.`
    : 'No beat was found: there are too few notes to tell. Bars and note values need one.';

  showSelection();
  showPosition();
  draw();
}

function showSelection() {
  const note = selectedNote();
  $('tr-no-selection').hidden = Boolean(note);
  $('tr-selection').hidden = !note;
  if (!note) return;
  $('tr-sel-name').textContent = note.sounds;
  $('tr-sel-written').textContent = `Written ${note.written} for alto`;
  $('tr-sel-place').textContent = [note.place, note.length].filter(Boolean).join(' · ');
  $('tr-sel-confidence').textContent = note.hidden ? `${note.confidence}. Hidden: not in the beat or the score.` : note.confidence;
}

function clock(seconds) {
  const tenths = Math.max(0, Math.round(seconds * 10));
  return `${Math.floor(tenths / 600)}:${String(Math.floor(tenths / 10) % 60).padStart(2, '0')}.${tenths % 10}`;
}

function showPosition() {
  const at = state.playing ? place() : state.cursor;
  $('tr-position').textContent = clock(at);
  const notes = state.transcription ? state.transcription.notes : [];
  const sounding = notes.find((note) => !note.hidden && note.start <= at && at < note.end);
  $('tr-sounding').textContent = sounding ? sounding.sounds : '–';
}

async function editNotes(change) {
  await apply(() => transcribe.editNotes(change));
}

async function adjustGrid(change) {
  await apply(() => transcribe.adjustGrid(change));
}

async function apply(ask) {
  showError('');
  try {
    state.transcription = await ask();
    showTranscription();
    // What is scheduled to play was built from the old notes.
    if (state.playing && state.playNotes) play(place());
  } catch (error) {
    showError(error);
  }
}

function nudgeTempo(by) {
  const rhythm = state.transcription.rhythm;
  if (rhythm) adjustGrid({ kind: 'tempo', bpm: Math.round(rhythm.tempo_bpm) + by });
}

function changeBeatsPerBar(by) {
  const rhythm = state.transcription.rhythm;
  const beats = (rhythm ? rhythm.beats_per_bar : 4) + by;
  if (beats >= 1 && beats <= 12) adjustGrid({ kind: 'beats_per_bar', beats });
}

function setMode(mode) {
  state.mode = mode;
  $('tr-mode-select').setAttribute('aria-pressed', String(mode === 'select'));
  $('tr-mode-add').setAttribute('aria-pressed', String(mode === 'add'));
}

/* ---------- Playback ---------- */

/*
 * The place in the recording that is sounding now, in seconds. The recording plays at
 * `speed`, so a second of listening is `speed` seconds of the recording; inside a loop the
 * place comes round to the loop's start.
 */
function place() {
  const p = state.playing;
  if (!p) return state.cursor;
  const at = p.offset + Math.max(0, sound.now() - p.startedAt) * p.speed;
  if (!p.loop || at < p.loop.end) return at;
  const length = p.loop.end - p.loop.start;
  return p.loop.start + ((at - p.loop.start) % length);
}

/* The sound at the speed chosen, or null while Rust is still slowing it down. */
function soundAtSpeed() {
  if (state.speed >= 1) return state.buffer;
  const slowed = state.slowed.get(state.speed);
  return slowed instanceof Promise ? null : slowed || null;
}

function play(from) {
  if (state.playing) {
    clearInterval(state.playing.timer);
    state.playing.stop();
  }
  sound.stopAll();
  const buffer = soundAtSpeed();
  if (!buffer) return;
  const loop = state.loop;
  let offset = from >= state.recording.seconds - 0.05 ? 0 : Math.max(0, from);
  // Playing starts inside the loop, from where the cursor is if it is in it.
  if (loop && (offset < loop.start || offset >= loop.end - 0.05)) offset = loop.start;
  const speed = state.speed;
  const options = loop ? { loop: { start: loop.start / speed, end: loop.end / speed } } : undefined;
  const handle = sound.playRecording(
    buffer,
    offset / speed,
    () => {
      clearInterval(state.playing && state.playing.timer);
      state.playing = null;
      state.cursor = 0;
      $('tr-play').textContent = 'Play';
      showPosition();
      drawOverlay();
    },
    options,
  );
  if (!handle) {
    showError('This web view cannot play sound.');
    return;
  }
  state.playing = { ...handle, offset, speed, loop, passes: 0, timer: null };
  if (state.playNotes) {
    playNotes();
    if (loop) state.playing.timer = setInterval(playNotes, 200);
  }
  $('tr-play').textContent = 'Pause';
  requestAnimationFrame(follow);
}

/*
 * Plays the detected notes with the recording, at its speed. Without a loop that is one pass
 * from where the playing started to the end. With one, the first pass runs from there to the
 * end of the loop, and each later pass is the loop again: passes are scheduled a second
 * before they start, as long as the playing goes on.
 */
function playNotes() {
  const p = state.playing;
  if (!p) return;
  for (;;) {
    const first = p.passes === 0;
    const from = first ? p.offset : p.loop.start;
    const to = p.loop ? p.loop.end : state.recording.seconds;
    const passStart = first
      ? p.startedAt
      : p.startedAt + (p.loop.end - p.offset) / p.speed + (p.passes - 1) * ((p.loop.end - p.loop.start) / p.speed);
    if (!first && passStart > sound.now() + 1) return;
    for (const note of state.transcription.notes) {
      if (note.hidden || note.end <= from || note.start >= to) continue;
      const start = Math.max(note.start, from);
      const end = Math.min(note.end, to);
      sound.note(note.midi, passStart + (start - from) / p.speed, Math.max(0.08, (end - start) / p.speed), 0.6);
    }
    p.passes += 1;
    if (!p.loop) return;
  }
}

/* ---------- Speed and loop ---------- */

/*
 * Plays the recording at a new speed. Rust slows the recording down the first time a speed
 * is chosen, which takes a moment for a long recording; the pill says so meanwhile, and the
 * playing carries on from the same place once the sound is ready.
 */
async function setSpeed(speed) {
  if (!state.recording || speed === state.speed) return;
  state.speed = speed;
  showPractice();
  if (speed < 1 && !state.slowed.has(speed)) {
    const { sample_rate: rate } = state.recording;
    const coming = transcribe.recordingAudio(speed).then((bytes) => sound.makeRecording(new Int16Array(bytes), rate));
    state.slowed.set(speed, coming);
    showPractice();
    try {
      state.slowed.set(speed, await coming);
    } catch (error) {
      state.slowed.delete(speed);
      showError(String(error));
      state.speed = 1;
    }
    showPractice();
    // Another speed may have been chosen while this one was being made.
    if (state.speed !== speed) return;
  }
  // Playing goes on from the same place at the new speed; paused, it stays paused.
  if (state.playing) play(place());
}

/*
 * The nearest beat to a time, when the beat grid reaches it, so that a loop starts and ends
 * on the beat; the time itself otherwise.
 */
function snapToBeat(seconds) {
  const rhythm = state.transcription && state.transcription.rhythm;
  if (!rhythm || !rhythm.beats.length) return seconds;
  const beat = 60 / rhythm.tempo_bpm;
  const nearest = rhythm.beats.reduce((best, time) => (Math.abs(time - seconds) < Math.abs(best - seconds) ? time : best));
  return Math.abs(nearest - seconds) <= beat / 2 ? nearest : seconds;
}

/* Loops from `start` to `end` seconds, or stops looping when given null. */
function setLoop(loop) {
  const length = state.recording ? state.recording.seconds : 0;
  state.loop = loop && loop.end - loop.start >= 0.1 ? { start: Math.max(0, loop.start), end: Math.min(length, loop.end) } : null;
  showPractice();
  drawOverlay();
  if (state.playing) play(place());
}

/* Loops the bar the cursor is in. */
function loopThisBar() {
  const rhythm = state.transcription && state.transcription.rhythm;
  if (!rhythm || !rhythm.beats.length) return;
  const at = state.playing ? place() : state.cursor;
  const { beats, beats_per_bar: per } = rhythm;
  const beat = 60 / rhythm.tempo_bpm;
  let index = 0;
  while (index + 1 < beats.length && beats[index + 1] <= at) index += 1;
  const first = Math.floor(index / per) * per;
  const start = beats[first];
  const end = beats[first + per] != null ? beats[first + per] : start + per * beat;
  setLoop({ start, end });
}

/* Shows the speed chosen and the loop. */
function showPractice() {
  for (const pill of $('tr-speeds').querySelectorAll('[data-speed]')) {
    const speed = Number(pill.dataset.speed);
    const making = state.slowed.get(speed) instanceof Promise;
    pill.setAttribute('aria-pressed', String(speed === state.speed));
    pill.textContent = making ? 'Slowing…' : `${Math.round(speed * 100)}%`;
  }
  const rhythm = state.transcription && state.transcription.rhythm;
  $('tr-loop-bar').disabled = !rhythm || !rhythm.beats.length;
  $('tr-loop-clear').hidden = !state.loop;
  $('tr-loop-label').textContent = state.loop
    ? `${clock(state.loop.start)} to ${clock(state.loop.end)}, round and round`
    : 'Shift-drag across the picture to mark a passage.';
}

function togglePlay() {
  if (!state.recording) return;
  if (state.playing) stop();
  else play(state.cursor);
  showPosition();
}

/* Moves the cursor while the recording plays, turning the page when it nears the edge. */
function follow() {
  if (!state.playing) return;
  const x = xOf(place());
  const width = plotWidth();
  if (x > width * 0.9 || x < 0) {
    state.view.start = place() - (width * 0.1) / state.view.pixelsPerSecond;
    draw();
  } else {
    drawOverlay();
  }
  showPosition();
  requestAnimationFrame(follow);
}

/* ---------- Pointing, clicking, scrolling ---------- */

function zoomBy(factor, aroundX) {
  const x = aroundX == null ? plotWidth() / 2 : aroundX;
  const anchor = secondsAt(x);
  const whole = plotWidth() / Math.max(1, state.recording.seconds);
  state.view.pixelsPerSecond = Math.max(whole * 0.9, Math.min(state.view.pixelsPerSecond * factor, 1200));
  state.view.start = anchor - x / state.view.pixelsPerSecond;
  draw();
}

function fitWholeRecording() {
  state.view.pixelsPerSecond = plotWidth() / Math.max(1, state.recording.seconds);
  state.view.start = 0;
  draw();
}

function onWheel(event) {
  if (!state.info) return;
  event.preventDefault();
  const x = event.clientX - $('tr-plot').getBoundingClientRect().left;
  if (event.ctrlKey || event.metaKey) {
    zoomBy(Math.exp(-event.deltaY * 0.01), x);
    return;
  }
  const moved = Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
  state.view.start += moved / state.view.pixelsPerSecond;
  draw();
}

function pointerPlace(event) {
  const box = $('tr-plot').getBoundingClientRect();
  return { x: event.clientX - box.left, y: event.clientY - box.top };
}

function noteAt(x, y) {
  const { rows_per_semitone: per } = state.info;
  const tall = Math.max(5, rowHeight() * per);
  const notes = state.transcription.notes;
  for (let i = notes.length - 1; i >= 0; i--) {
    const note = notes[i];
    const left = xOf(note.start);
    const right = Math.max(left + 2, xOf(note.end));
    const middle = yOfRow(middleRowOf(note.midi)) + rowHeight() / 2;
    if (x >= left - 2 && x <= right + 2 && Math.abs(y - middle) <= tall / 2 + 2) return note;
  }
  return null;
}

let drag = null;

function onPointerDown(event) {
  if (!state.info || event.button !== 0) return;
  const at = pointerPlace(event);
  drag = { x: at.x, start: state.view.start, moved: false, loopFrom: event.shiftKey ? secondsAt(at.x) : null };
  $('tr-plot').setPointerCapture(event.pointerId);
}

function onPointerMove(event) {
  if (!state.info) return;
  const at = pointerPlace(event);
  if (drag && drag.loopFrom != null) {
    // Shift-drag marks the passage to loop, from beat to beat.
    if (Math.abs(at.x - drag.x) > 4) drag.moved = true;
    if (drag.moved) {
      const a = snapToBeat(drag.loopFrom);
      const b = snapToBeat(secondsAt(at.x));
      state.loop = { start: Math.max(0, Math.min(a, b)), end: Math.min(state.recording.seconds, Math.max(a, b)) };
      drawOverlay();
    }
    return;
  }
  if (drag) {
    if (Math.abs(at.x - drag.x) > 4) drag.moved = true;
    if (drag.moved) {
      state.view.start = drag.start - (at.x - drag.x) / state.view.pixelsPerSecond;
      draw();
    }
    return;
  }
  showReadout(at);
}

function onPointerUp(event) {
  if (!drag) return;
  const wasDrag = drag.moved;
  const markedLoop = drag.loopFrom != null && wasDrag;
  drag = null;
  if (markedLoop) {
    setLoop(state.loop);
    return;
  }
  if (wasDrag) return;
  const at = pointerPlace(event);
  const seconds = secondsAt(at.x);
  if (state.mode === 'add') {
    const key = keyAt(at.y);
    const rhythm = state.transcription.rhythm;
    // A beat long, or a third of a second where there is no beat.
    const length = rhythm ? 60 / rhythm.tempo_bpm : 0.33;
    if (key && seconds >= 0) {
      editNotes({ kind: 'add', start: seconds, end: Math.min(seconds + length, state.recording.seconds), midi: key.midi });
    }
    return;
  }
  const note = noteAt(at.x, at.y);
  if (note) {
    state.selected = note.id;
    showSelection();
    drawOverlay();
    return;
  }
  // A click on the picture itself moves the cursor there.
  state.selected = null;
  showSelection();
  state.cursor = Math.max(0, Math.min(seconds, state.recording.seconds));
  if (state.playing) play(state.cursor);
  showPosition();
  drawOverlay();
}

function keyAt(y) {
  const { keys, rows_per_semitone: per } = state.info;
  return keys[Math.floor(rowAt(y) / per)] || null;
}

function showReadout(at) {
  const seconds = secondsAt(at.x);
  const key = keyAt(at.y);
  if (!key || seconds < 0 || seconds > state.recording.seconds) {
    $('tr-readout').textContent = '';
    return;
  }
  const { rows, hop_seconds: hop, floor_db: floorDb } = state.info;
  const column = Math.min(state.info.columns - 1, Math.max(0, Math.round(seconds / hop)));
  const row = Math.min(rows - 1, Math.max(0, rowAt(at.y)));
  const level = floorDb * (1 - state.cells[column * rows + row] / 255);
  const parts = [clock(seconds), `${key.name} (${key.hz.toFixed(key.hz < 100 ? 1 : 0)} Hz)`, level <= floorDb + 0.5 ? 'silent' : `${level.toFixed(0)} dB`];
  const note = noteAt(at.x, at.y);
  if (note) parts.push(`note: ${note.sounds}${note.place ? `, ${note.place.toLowerCase()}` : ''}`);
  $('tr-readout').textContent = parts.join(' · ');
}

function onKeyDown(event) {
  if (!state.info) return;
  const withSelected = (change) => {
    if (state.selected == null) return;
    event.preventDefault();
    editNotes({ ...change, id: state.selected });
  };
  if (event.key === ' ') {
    event.preventDefault();
    togglePlay();
  } else if (event.key === 'Delete' || event.key === 'Backspace') {
    withSelected({ kind: 'delete' });
  } else if (event.key === 'ArrowUp') {
    withSelected({ kind: 'pitch', semitones: 1 });
  } else if (event.key === 'ArrowDown') {
    withSelected({ kind: 'pitch', semitones: -1 });
  } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    state.view.start += ((event.key === 'ArrowLeft' ? -1 : 1) * plotWidth() * 0.2) / state.view.pixelsPerSecond;
    draw();
  }
}
