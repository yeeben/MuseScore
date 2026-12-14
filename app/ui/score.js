/*
 * The Score screen: the chords of the open recording as a chart, a bar at a time, written for
 * the instrument you choose and followed while the recording plays.
 *
 * Rust works the chart out (app/src-tauri/src/chart.rs): the bars with their times in the
 * recording, the chord of each, how sure it is and what else it could be, each chord with its
 * symbol, its roman numeral and the keys that play it. This file draws that as a grid, keeps
 * time against the recording, and lights the bar that is sounding on the page and its chord
 * on the keyboard.
 *
 * Time here is seconds into the recording. The chart changes with the instrument; the sound
 * and the keyboard never do.
 */
import { chart as charts, theory } from './api.js';
import { h, syncList } from './dom.js';
import { Keyboard } from './keyboard.js';
import * as sound from './sound.js';

const $ = (id) => document.getElementById(id);

/* How far ahead clicks and chords are scheduled, and how often the schedule is topped up. */
const AHEAD_SECONDS = 0.25;
const EVERY_MS = 60;

const state = {
  chart: null, // the chart as Rust last answered
  instrument: 'alto',
  numerals: false, // whether roman numerals are shown under the symbols
  zoom: 1,
  cursor: 0, // where playing starts, in seconds into the recording
  shown: null, // the index of the bar marked on the page, whose chord is on the keyboard
  heard: null, // a chord being tried on the keyboard in place of the bar's own, or null
  playing: null, // see play()
};

let keyboard = null;
let asked = 0; // counts requests, so a slow answer cannot overwrite a later one
let hooks = { toTranscribe: null, toChords: null, toProgression: null, recordingSound: () => null };

/**
 * Sets up the screen. `toTranscribe()` shows the Transcribe screen, `toChords(chord, key)`
 * shows a chord on the Chords screen, `toProgression(sent)` makes bars of the chart the
 * progression there (see sendToChords()), and `recordingSound()` answers with the open
 * recording's sound, or null.
 */
export function startScore(given) {
  hooks = { ...hooks, ...given };
  $('sc-to-transcribe').addEventListener('click', () => hooks.toTranscribe && hooks.toTranscribe());
  $('sc-play').addEventListener('click', togglePlay);
  for (const id of ['sc-recording', 'sc-loop', 'sc-loop-from', 'sc-loop-to']) {
    $(id).addEventListener('change', () => {
      tidyLoop();
      showLoop();
      // What is already sounding was scheduled the old way: start again from here.
      if (state.playing) play(Math.max(firstStart(), position()));
    });
  }
  $('sc-key').addEventListener('change', (event) => adjust({ kind: 'key', key: event.target.value || null }));
  $('sc-numerals').addEventListener('change', (event) => {
    state.numerals = event.target.checked;
    drawBars();
  });
  $('sc-other-tempo').addEventListener('click', () => {
    if (state.chart && state.chart.other_tempo_bpm) adjust({ kind: 'tempo', bpm: state.chart.other_tempo_bpm });
  });
  $('sc-beats-down').addEventListener('click', () => adjust({ kind: 'beats_per_bar', beats: state.chart.beats_per_bar - 1 }));
  $('sc-beats-up').addEventListener('click', () => adjust({ kind: 'beats_per_bar', beats: state.chart.beats_per_bar + 1 }));
  $('sc-bar-earlier').addEventListener('click', () => adjust({ kind: 'move_bar_line', beats: -1 }));
  $('sc-bar-later').addEventListener('click', () => adjust({ kind: 'move_bar_line', beats: 1 }));
  $('sc-work-out').addEventListener('click', () => adjust({ kind: 'work_out' }));
  $('sc-zoom-out').addEventListener('click', () => setZoom(state.zoom / 1.15));
  $('sc-zoom-in').addEventListener('click', () => setZoom(state.zoom * 1.15));
  $('sc-save-musicxml').addEventListener('click', () => save('musicxml'));
  $('sc-save-text').addEventListener('click', () => save('text'));
  $('sc-print').addEventListener('click', print);
  $('sc-bars').addEventListener('click', onBarClick);
  $('sc-to-chords').addEventListener('click', () => {
    const chord = chordOnKeyboard();
    if (chord && hooks.toChords) hooks.toChords(chord.chord, state.chart.chords_key);
  });
  $('sc-to-progression').addEventListener('click', sendToChords);
  $('view-score').addEventListener('keydown', onKeyDown);
  keyboard = new Keyboard($('sc-keyboard'), (midi) => sound.note(midi, sound.now() + 0.01, 0.6, 0.7));
  theory.keyboard('middle').then((keys) => {
    keyboard.setKeys(keys);
    showBar();
  }, showError);
}

/** Called each time the screen is shown: another recording may be open since. */
export function showScore() {
  refresh();
}

/** Stops playback. Called when another screen is shown. */
export function stopScore() {
  const playing = state.playing;
  if (!playing) return;
  // Stopped during the count-in, the place is still where playing was to start.
  state.cursor = clampToChart(countingIn() ? playing.stretches[0].at : position());
  clearInterval(playing.timer);
  if (playing.handle) playing.handle.stop();
  state.playing = null;
  sound.stopAll();
  $('sc-play').textContent = 'Play';
  showPlace(state.cursor);
}

/* ---------- Asking for the chart and drawing it ---------- */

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

/* `stage` is 'empty', 'waiting' (the first chart of a recording is on its way) or 'chart'. */
function showStage(stage) {
  $('sc-empty').hidden = stage !== 'empty';
  $('sc-review').hidden = stage !== 'chart';
  $('sc-instruments').hidden = stage !== 'chart';
  $('sc-exports').hidden = stage !== 'chart';
}

/*
 * Asks Rust for the chart and draws it. `ask` is the question: the chart as it stands, or a
 * change to it. A chart already on the screen stays there until the answer comes.
 */
async function refresh(ask) {
  stopScore();
  showError('');
  const mine = ++asked;
  const open = Boolean(hooks.recordingSound());
  if (!state.chart) showStage(open ? 'waiting' : 'empty');
  showStatus(state.chart || open ? 'Working out the chords…' : '');
  let chart;
  try {
    chart = await (ask ? ask() : charts.chordChart(state.instrument));
  } catch (error) {
    if (mine !== asked) return;
    showStatus('');
    if (ask && state.chart) {
      // The change was refused; the chart is as it was.
      showError(error);
      draw();
      return;
    }
    state.chart = null;
    showStage('empty');
    $('sc-empty-why').textContent = `${error} The chord chart is worked out from a recording: open one in Transcribe and come back.`;
    return;
  }
  if (mine !== asked) return;
  showStatus('');
  const before = state.chart;
  const another = !before || before.recording !== chart.recording || before.seconds !== chart.seconds;
  state.chart = chart;
  // The piano's keys for every chord, fetched now: softly for playing along, harder for a
  // chord clicked on its own.
  const chartKeys = chart.chords.flatMap((chord) => chord.keys.map((key) => key.midi));
  sound.prepare(chartKeys, 0.6);
  sound.prepare(chartKeys, 0.7);
  state.shown = null;
  state.heard = null;
  if (another) {
    state.cursor = firstStart();
    $('sc-loop').checked = false;
    $('sc-loop-from').value = '1';
    $('sc-loop-to').value = String(Math.min(chart.bars_per_line, chart.bars.length));
  }
  state.cursor = clampToChart(state.cursor);
  showStage('chart');
  draw();
}

function adjust(change) {
  if (!state.chart) return;
  refresh(() => charts.adjust(change, state.instrument));
}

function draw() {
  const chart = state.chart;
  syncList(
    $('sc-instruments'),
    chart.instruments,
    () => h('button', { type: 'button', class: 'pill small' }),
    (button, choice) => {
      button.textContent = choice.label;
      button.setAttribute('aria-pressed', String(choice.id === chart.instrument));
      button.onclick = () => {
        state.instrument = choice.id;
        refresh();
      };
    },
  );

  const transposing = chart.key !== chart.sounding_key;
  const select = $('sc-key');
  const options = [{ id: '', label: chart.key_worked_out ? `Worked out: ${chart.key}` : 'Work it out' }].concat(
    chart.keys.map((key) => ({ id: key.id, label: key.label === key.id ? key.id : `${key.label} (sounds ${key.id})` })),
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
  select.value = chart.key_worked_out ? '' : chart.sounding_key;

  const tempo = Math.round(chart.tempo_bpm);
  $('sc-tempo').textContent = `${tempo} bpm`;
  const other = chart.other_tempo_bpm ? Math.round(chart.other_tempo_bpm) : null;
  $('sc-other-tempo').hidden = !other;
  $('sc-other-tempo').textContent = other ? `Count it at ${other}` : '';
  $('sc-beats').textContent = String(chart.beats_per_bar);
  $('sc-beats-down').disabled = chart.beats_per_bar <= 1;
  $('sc-beats-up').disabled = chart.beats_per_bar >= 12;
  $('sc-work-out').hidden = chart.tempo_worked_out && chart.bar_line_worked_out && chart.beats_per_bar === 4;

  const key = transposing ? `${chart.key} (sounds ${chart.sounding_key})` : chart.key;
  const guesses = chart.bars.filter((bar) => bar.unsure).length;
  const held = [];
  if (!chart.tempo_worked_out) held.push(`the tempo is held at ${tempo}`);
  if (!chart.bar_line_worked_out) held.push('the bar line is where it was put');
  $('sc-summary').textContent =
    `${chart.bars.length} bars of ${chart.beats_per_bar} beats at ${tempo} beats a minute, worked out from ${chart.recording}. ` +
    (guesses ? `${guesses} ${guesses === 1 ? 'chord is a guess and is' : 'chords are guesses and are'} drawn lighter. ` : '') +
    'Choose a bar to see what else its chord could be; hold Shift and choose another to loop the bars between.' +
    (held.length ? ` For now ${held.join(' and ')}.` : '');

  $('sc-title').textContent = chart.title;
  $('sc-facts').textContent = `Written for ${chart.written_for} · ${key} · ${tempo} beats a minute`;
  syncList(
    $('sc-dots'),
    Array.from({ length: chart.beats_per_bar }, (_, beat) => beat),
    () => h('span', {}),
    () => {},
  );
  for (const id of ['sc-loop-from', 'sc-loop-to']) $(id).max = String(chart.bars.length);
  tidyLoop();
  setZoom(state.zoom);
  drawBars();
}

/* A bar in words, for pointing at and for screen readers. */
function describeBar(bar) {
  const chart = state.chart;
  const when = `Bar ${bar.number}, ${clock(bar.start)} to ${clock(bar.end)}.`;
  if (bar.chord == null) return `${when} No chord: too little sound to tell.`;
  const chord = chart.chords[bar.chord];
  const sounds = chord.sounds === chord.symbol ? '' : `, sounds ${chord.sounds}`;
  const others = bar.alternatives.map((place) => chart.chords[place].symbol);
  return (
    `${when} ${chord.symbol} (${chord.numeral}${sounds}). ` +
    `${bar.unsure ? 'A guess: sure' : 'Sure'} ${bar.sure} of 100.` +
    (others.length ? ` Could also be ${others.join(', ')}.` : '')
  );
}

function drawBars() {
  const chart = state.chart;
  if (!chart) return;
  const bars = $('sc-bars');
  bars.style.setProperty('--per-line', String(chart.bars_per_line));
  syncList(
    bars,
    chart.bars,
    () =>
      h(
        'button',
        { type: 'button', class: 'chart-bar' },
        h('span', { class: 'number' }),
        h('span', { class: 'symbol' }),
        h('span', { class: 'numeral' }),
      ),
    (cell, bar, index) => {
      const chord = bar.chord == null ? null : chart.chords[bar.chord];
      cell.className = 'chart-bar';
      cell.classList.toggle('line-end', (index + 1) % chart.bars_per_line === 0);
      cell.classList.toggle('last', index === chart.bars.length - 1);
      cell.classList.toggle('silent', !chord);
      cell.classList.toggle('repeat', bar.repeats);
      cell.classList.toggle('unsure', bar.unsure);
      cell.querySelector('.number').textContent = String(bar.number);
      cell.querySelector('.symbol').textContent = chord ? (bar.repeats ? '%' : chord.symbol) : 'N.C.';
      cell.querySelector('.numeral').textContent = state.numerals && chord && !bar.repeats ? chord.numeral : '';
      const words = describeBar(bar);
      cell.title = words;
      cell.setAttribute('aria-label', words);
    },
  );
  // The cells were drawn afresh, so the marks on them are put back.
  state.shown = null;
  showLoop();
  showPlace(state.playing ? position() : state.cursor);
}

function setZoom(zoom) {
  state.zoom = Math.max(0.6, Math.min(zoom, 2));
  $('sc-page').style.setProperty('--zoom', String(state.zoom));
}

function clock(seconds) {
  const whole = Math.max(0, Math.floor(seconds));
  return `${Math.floor(whole / 60)}:${String(whole % 60).padStart(2, '0')}`;
}

/* ---------- Places in the chart ---------- */

function firstStart() {
  return state.chart && state.chart.bars.length ? state.chart.bars[0].start : 0;
}

function chartEnd() {
  const bars = state.chart ? state.chart.bars : [];
  return bars.length ? bars[bars.length - 1].end : 0;
}

function clampToChart(seconds) {
  const end = chartEnd();
  return seconds >= end - 0.01 || seconds < firstStart() ? firstStart() : seconds;
}

/* The index of the bar that holds a moment of the recording, or -1 before the first bar. */
function barIndexAt(seconds) {
  const bars = state.chart.bars;
  let low = 0;
  let high = bars.length - 1;
  let found = -1;
  while (low <= high) {
    const middle = (low + high) >> 1;
    if (bars[middle].start <= seconds + 1e-9) {
      found = middle;
      low = middle + 1;
    } else {
      high = middle - 1;
    }
  }
  return found;
}

/* Where in the recording the sound is now. While counting in, this is before the start. */
function position() {
  const playing = state.playing;
  if (!playing) return state.cursor;
  const now = sound.now();
  // The schedule runs ahead of the sound, so use the latest stretch that has begun.
  let stretch = playing.stretches[0];
  for (const candidate of playing.stretches) {
    if (candidate.time <= now) stretch = candidate;
  }
  return stretch.at + (now - stretch.time);
}

function countingIn() {
  const playing = state.playing;
  return Boolean(playing && playing.countIn && sound.now() < playing.stretches[0].time);
}

/* The passage to loop, in seconds and in bar numbers, or null. */
function loopRange() {
  const chart = state.chart;
  if (!chart || !$('sc-loop').checked || !chart.bars.length) return null;
  const from = Number($('sc-loop-from').value) || 1;
  const to = Number($('sc-loop-to').value) || from;
  return { from, to, start: chart.bars[from - 1].start, end: chart.bars[to - 1].end };
}

/* Keeps the loop's bars inside the chart and in order. */
function tidyLoop() {
  if (!state.chart) return;
  const most = Math.max(1, state.chart.bars.length);
  const clamp = (value) => Math.max(1, Math.min(Math.round(Number(value) || 1), most));
  const from = clamp($('sc-loop-from').value);
  const to = Math.max(from, clamp($('sc-loop-to').value));
  $('sc-loop-from').value = String(from);
  $('sc-loop-to').value = String(to);
}

function showLoop() {
  const loop = loopRange();
  Array.from($('sc-bars').children).forEach((cell, index) => {
    cell.classList.toggle('looped', Boolean(loop) && index + 1 >= loop.from && index + 1 <= loop.to);
  });
}

/* ---------- Playing ---------- */

function togglePlay() {
  if (!state.chart || !state.chart.bars.length) return;
  if (state.playing) {
    stopScore();
    return;
  }
  const loop = loopRange();
  let from = clampToChart(state.cursor);
  if (loop && (from < loop.start || from >= loop.end - 0.01)) from = loop.start;
  const countIn = $('sc-count-in').checked;
  // A count-in leads to the start of a bar, not into the middle of one.
  if (countIn) from = state.chart.bars[Math.max(0, barIndexAt(from))].start;
  play(from, countIn);
}

/*
 * Starts playing at a moment of the recording.
 *
 * The recording plays itself, looping its passage if there is one. Clicks and chords are
 * scheduled beside it a quarter of a second ahead and topped up many times a second.
 * `stretches` records where each run through the recording begins in audio time: one when
 * playing starts and one more each time a loop comes round.
 */
function play(from, countIn) {
  const before = state.playing;
  if (before) {
    clearInterval(before.timer);
    if (before.handle) before.handle.stop();
  }
  sound.stopAll();
  const chart = state.chart;
  const per = chart.beats_per_bar;
  const loop = loopRange();
  const bar = chart.bars[Math.max(0, barIndexAt(from))];
  const beat = (bar.end - bar.start) / per;
  const begin = sound.now() + 0.08;
  // A count-in is one bar of clicks, at the speed of the bar that follows.
  if (countIn) {
    for (let count = 0; count < per; count++) sound.click(begin + count * beat, count === 0);
  }
  const startTime = begin + (countIn ? per * beat : 0);
  const looping = loop && from < loop.end - 0.01 ? loop : null;
  const buffer = $('sc-recording').checked ? hooks.recordingSound() : null;
  state.playing = {
    stretches: [{ time: startTime, at: from }],
    scheduledTo: from,
    loop: looping,
    handle: buffer ? sound.playRecording(buffer, from, null, { at: startTime, loop: looping }) : null,
    countIn: countIn ? { begin, beat } : null,
    timer: setInterval(schedule, EVERY_MS),
  };
  $('sc-play').textContent = 'Pause';
  schedule();
  requestAnimationFrame(follow);
}

function schedule() {
  const playing = state.playing;
  if (!playing) return;
  const horizon = sound.now() + AHEAD_SECONDS;
  // A loop can come round more than once inside the window if it is very short.
  for (let guard = 0; guard < 16; guard++) {
    const stretch = playing.stretches[playing.stretches.length - 1];
    const timeOf = (at) => stretch.time + (at - stretch.at);
    const loop = playing.loop;
    const stopAt = loop ? loop.end : chartEnd();
    const until = Math.min(stretch.at + (horizon - stretch.time), stopAt);
    if (until > playing.scheduledTo) {
      scheduleBetween(playing.scheduledTo, until, timeOf, stopAt);
      playing.scheduledTo = until;
    }
    if (until < stopAt) return;
    if (!loop) {
      // The end of the chart: stop once the sound has got there.
      if (sound.now() >= timeOf(stopAt)) finish();
      return;
    }
    playing.stretches.push({ time: timeOf(loop.end), at: loop.start });
    playing.scheduledTo = loop.start;
    if (playing.stretches.length > 8) playing.stretches.splice(0, playing.stretches.length - 8);
  }
}

/* Schedules the clicks and the chords of the beats in [from, to) of the recording. */
function scheduleBetween(from, to, timeOf, stopAt) {
  const chart = state.chart;
  const per = chart.beats_per_bar;
  const click = $('sc-click').checked;
  const chords = $('sc-chords').checked;
  if (!click && !chords) return;
  for (let index = Math.max(0, barIndexAt(from)); index < chart.bars.length; index++) {
    const bar = chart.bars[index];
    if (bar.start >= to - 1e-9) break;
    const beat = (bar.end - bar.start) / per;
    for (let count = 0; count < per; count++) {
      const at = bar.start + count * beat;
      if (at < from - 1e-9 || at >= to - 1e-9) continue;
      if (click) sound.click(timeOf(at), count === 0);
      if (count === 0 && chords && bar.chord != null) {
        // A chord does not ring past the end of the loop or the chart.
        const seconds = Math.min(bar.end, stopAt) - bar.start;
        const keys = chart.chords[bar.chord].keys.map((key) => key.midi);
        sound.chord(keys, timeOf(at), Math.max(0.2, seconds * 0.95), 0.6);
      }
    }
  }
}

function finish() {
  stopScore();
  state.cursor = firstStart();
  showPlace(state.cursor);
}

function follow() {
  if (!state.playing) return;
  showPlace(position());
  requestAnimationFrame(follow);
}

/* Shows a place in the recording: the bar and beat, the beat dots, and the bar's chord. */
function showPlace(seconds) {
  const chart = state.chart;
  if (!chart) return;
  const per = chart.beats_per_bar;
  const playing = state.playing;
  const counting = countingIn();
  const index = barIndexAt(counting ? playing.stretches[0].at : seconds);
  let beat = 0;
  let words;
  if (counting) {
    beat = Math.max(0, Math.min(per - 1, Math.floor((sound.now() - playing.countIn.begin) / playing.countIn.beat)));
    words = `Count in ${beat + 1}`;
  } else if (index < 0) {
    words = `Before bar 1 · ${clock(seconds)}`;
  } else {
    const bar = chart.bars[index];
    beat = Math.max(0, Math.min(per - 1, Math.floor(((seconds - bar.start) / (bar.end - bar.start)) * per + 1e-6)));
    words = `Bar ${bar.number}, beat ${beat + 1} · ${clock(seconds)}`;
  }
  $('sc-position').textContent = words;
  Array.from($('sc-dots').children).forEach((dot, count) => {
    dot.classList.toggle('on', Boolean(playing) && count === beat);
    dot.classList.toggle('first', count === 0);
  });
  markBar(Math.max(0, index));
}

/* Marks a bar on the page as the one playing, or the one playing would start from. */
function markBar(index) {
  const cells = $('sc-bars').children;
  const cell = cells[index];
  const playing = Boolean(state.playing);
  if (state.shown !== index) {
    const before = cells[state.shown];
    if (before) before.classList.remove('playing', 'cursor');
    state.shown = index;
    state.heard = null;
    showBar();
    if (cell && playing) keepInView(cell);
  }
  if (cell) {
    cell.classList.toggle('playing', playing);
    cell.classList.toggle('cursor', !playing);
  }
}

/* Scrolls the page, and only the page, so the bar being played can be seen. */
function keepInView(cell) {
  const frame = $('sc-sheet');
  const box = cell.getBoundingClientRect();
  const within = frame.getBoundingClientRect();
  if (box.top < within.top + 20 || box.bottom > within.bottom - 20) {
    frame.scrollTop += box.top - within.top - within.height * 0.3;
  }
}

/* ---------- The chord of the marked bar ---------- */

/* The chord the keyboard shows: one being tried, or the marked bar's own. */
function chordOnKeyboard() {
  const chart = state.chart;
  if (!chart || state.shown == null) return null;
  const bar = chart.bars[state.shown];
  const place = state.heard != null ? state.heard : bar ? bar.chord : null;
  return place == null ? null : chart.chords[place];
}

/* Shows the marked bar's chord, what else it could be, and the keys of whichever is chosen. */
function showBar() {
  const chart = state.chart;
  const bar = chart && state.shown != null ? chart.bars[state.shown] : null;
  if (!bar) {
    if (keyboard) keyboard.setLit([]);
    return;
  }
  const shown = chordOnKeyboard();
  $('sc-bar-name').textContent = `Bar ${bar.number}`;
  const places = bar.chord == null ? [] : [bar.chord, ...bar.alternatives];
  syncList(
    $('sc-readings'),
    places,
    () => h('button', { type: 'button', class: 'pill' }),
    (button, place, order) => {
      const chord = chart.chords[place];
      button.textContent = chord.symbol;
      button.title = order === 0 ? 'The chord chosen for this bar. Press to hear it.' : 'What else this bar could be. Press to hear it.';
      button.setAttribute('aria-pressed', String(chord === shown));
      button.onclick = () => {
        state.heard = order === 0 ? null : place;
        sound.chord(chord.keys.map((key) => key.midi), sound.now() + 0.02, 1.4, 0.7);
        showBar();
      };
    },
  );
  if (!shown) {
    $('sc-bar-facts').textContent = 'No chord: too little sound in this bar to tell.';
  } else {
    const sounds = shown.sounds === shown.symbol ? '' : `Sounds ${shown.sounds} · `;
    const sure = state.heard != null ? 'not the chord chosen' : `${bar.unsure ? 'a guess, ' : ''}sure ${bar.sure} of 100`;
    $('sc-bar-facts').textContent = `${sounds}${shown.numeral} in ${chart.sounding_key} · ${sure}`;
  }
  $('sc-to-chords').disabled = !shown;
  if (keyboard) keyboard.setLit(shown ? shown.keys : []);
}

/* A click on a bar starts from that bar; with Shift it loops from the marked bar to it. */
function onBarClick(event) {
  const cell = event.target.closest('.chart-bar');
  if (!state.chart || !cell || !cell.item) return;
  const bar = cell.item;
  if (event.shiftKey && state.shown != null) {
    const marked = state.chart.bars[state.shown].number;
    $('sc-loop').checked = true;
    $('sc-loop-from').value = String(Math.min(marked, bar.number));
    $('sc-loop-to').value = String(Math.max(marked, bar.number));
    tidyLoop();
    showLoop();
    if (state.playing) play(loopRange().start);
    return;
  }
  goTo(bar.start);
}

function goTo(seconds) {
  state.cursor = seconds;
  if (state.playing) play(seconds);
  else showPlace(seconds);
}

function onKeyDown(event) {
  if (!state.chart || event.metaKey || event.ctrlKey || event.altKey) return;
  const tag = event.target.tagName;
  if (tag === 'INPUT' || tag === 'SELECT') return;
  // Space on a bar plays from the marked bar, as it does anywhere else on the screen.
  const onButton = tag === 'BUTTON' && !event.target.classList.contains('chart-bar');
  if (event.key === ' ' && !onButton) {
    event.preventDefault();
    togglePlay();
  } else if ((event.key === 'ArrowLeft' || event.key === 'ArrowRight') && state.shown != null) {
    const next = state.chart.bars[state.shown + (event.key === 'ArrowLeft' ? -1 : 1)];
    if (!next) return;
    event.preventDefault();
    goTo(next.start);
    const cell = $('sc-bars').children[state.shown];
    if (cell && document.activeElement && document.activeElement.classList.contains('chart-bar')) cell.focus();
  }
}

/*
 * Sends the looped bars, or the whole chart, to the Chords screen as its progression: one
 * chord for each bar, at sounding pitch, with the chart's key, tempo and beats in a bar. A bar
 * with no chord is left out, since a progression has no place for one.
 */
function sendToChords() {
  const chart = state.chart;
  if (!chart || !hooks.toProgression) return;
  const loop = loopRange();
  const bars = loop ? chart.bars.slice(loop.from - 1, loop.to) : chart.bars;
  const chords = bars
    .filter((bar) => bar.chord != null)
    .map((bar) => ({ chord: chart.chords[bar.chord].chord, label: `bar ${bar.number}` }));
  if (!chords.length) {
    showError('There are no chords in those bars to send.');
    return;
  }
  stopScore();
  const which = loop ? `bars ${loop.from} to ${loop.to}` : `all ${bars.length} bars`;
  const silent = bars.length - chords.length;
  const left = silent ? ` ${silent} ${silent === 1 ? 'bar' : 'bars'} with no chord ${silent === 1 ? 'was' : 'were'} left out.` : '';
  const key = chart.chords_key === chart.sounding_key ? chart.chords_key : `${chart.chords_key} (the chart is in ${chart.sounding_key})`;
  hooks.toProgression({
    chords,
    key: chart.chords_key,
    tempo: chart.tempo_bpm,
    beatsPerBar: chart.beats_per_bar,
    note: `From ${which} of ${chart.title}, at concert pitch in ${key}.${left}`,
  });
}

/* ---------- Saving and printing ---------- */

async function save(kind) {
  showError('');
  showStatus('');
  try {
    const path = await charts.choosePath(kind);
    if (!path) return;
    showStatus(`${await charts.export(kind, state.instrument, path)}.`);
  } catch (error) {
    showError(error);
  }
}

async function print() {
  showError('');
  try {
    await charts.print();
  } catch (error) {
    // Outside the application the web view prints itself.
    window.print();
  }
}
