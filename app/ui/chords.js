/*
 * The Chords screen: name the chord on the keyboard, show a chord in a voicing, collect a
 * progression and see what could come next.
 *
 * This file holds the screen's state and draws it. It holds no music logic: every name,
 * numeral, voicing and suggestion is asked of Rust through api.js. What the screen remembers
 * is small:
 *
 *   key          the key in force, as the id Rust gave the key selector
 *   range        which keyboard is shown, 'middle' or 'full'
 *   pressed      the MIDI numbers of the keys that are lit
 *   built        the chord the builder is showing, { chord, voicing }, or null when the lit
 *                keys were chosen by clicking and are to be named
 *   progression  the chords collected so far, each { root, quality }
 *   step         which chord of the progression is on the keyboard, or -1
 *
 * After any change, refresh() asks Rust for everything the screen shows and redraws it.
 */
import { theory } from './api.js';
import { h, syncList } from './dom.js';
import { Keyboard } from './keyboard.js';
import * as sound from './sound.js';

/** How long each chord lasts when the progression is played, in milliseconds. */
const STEP_MS = 1250;
/** How many suggestions are listed; Rust ranks them, so these are the best ones. */
const MAX_SUGGESTIONS = 6;
/** The voicing used when a chord arrives from the progression or a suggestion. */
const TWO_HANDS = 'split';

const state = {
  key: 'C major',
  range: 'middle',
  // C3, E3, G3 and A3: a chord with two names, to show what the screen does.
  pressed: [48, 52, 55, 57],
  built: null,
  progression: [],
  step: -1,
};

/** The last answers from Rust: { options, built, identified, named, suggestions }. */
let view = null;
/** The timer that steps through the progression while it plays, or null. */
let sequence = null;
/** Counts refreshes, so that an answer overtaken by a newer question is dropped. */
let latestRequest = 0;
let keyboard = null;
let shownRange = null;

const element = (id) => document.getElementById(id);

function showError(message) {
  const box = element('error');
  box.textContent = message || '';
  box.hidden = !message;
}

/** Asks Rust for everything the screen shows, then redraws. Resolves to false on failure. */
async function refresh() {
  const request = ++latestRequest;
  const { key, built, pressed, progression, range } = state;
  try {
    const [options, shown, named, suggestions, pianoKeys] = await Promise.all([
      theory.chordOptions(key, built ? built.chord : null),
      built ? theory.buildChord(built.chord, built.voicing, key) : theory.identifyChord(pressed, key),
      theory.romanNumerals(key, progression),
      theory.suggestChords(key, progression),
      range === shownRange ? null : theory.keyboard(range),
    ]);
    if (request !== latestRequest) return false;
    if (built) {
      // Rust falls back to root position when the chord has no such voicing, and the keys
      // it chose are now the ones that are lit.
      built.voicing = shown.voicing;
      state.pressed = shown.keys.map((label) => label.midi);
    }
    if (pianoKeys) {
      keyboard.setKeys(pianoKeys);
      shownRange = range;
    }
    view = { options, built: built ? shown : null, identified: built ? null : shown, named, suggestions };
    showError('');
    draw();
    return true;
  } catch (error) {
    if (request === latestRequest) showError(String(error));
    return false;
  }
}

/** Plays the keys that are lit. */
function strike(seconds) {
  if (state.pressed.length) sound.chord(state.pressed, sound.now() + 0.02, seconds || 1.4, 0.7);
}

/** Puts a chord on the keyboard in a voicing and plays it. */
async function showChord(chord, voicing, changes) {
  Object.assign(state, changes, { built: { chord, voicing } });
  if (await refresh()) strike();
}

function stopSequence() {
  clearInterval(sequence);
  sequence = null;
}

/**
 * Shows a chord sent from another screen: `chord` is { root, quality } and `key`, if given,
 * is one of the key selector's ids.
 */
export function openChord(chord, key) {
  stopSequence();
  showChord(chord, TWO_HANDS, key ? { key, step: -1 } : { step: -1 });
}

function toggleKey(midi) {
  stopSequence();
  const wasLit = state.pressed.includes(midi);
  state.pressed = wasLit ? state.pressed.filter((other) => other !== midi) : [...state.pressed, midi];
  if (!wasLit) sound.note(midi, sound.now(), 0.9, 0.75);
  // From here on the keys are the user's own choice, to be named, not a built chord.
  state.built = null;
  state.step = -1;
  refresh();
}

function playProgression() {
  if (sequence) {
    stopSequence();
    state.step = -1;
    refresh();
    return;
  }
  let index = 0;
  const next = () => {
    const chord = state.progression[index];
    if (!chord) {
      stopSequence();
      state.step = -1;
      refresh();
      return;
    }
    showChord(chord, TWO_HANDS, { step: index });
    index += 1;
  };
  sequence = setInterval(next, STEP_MS);
  next();
}

/** The chord named at the top of the screen: the built one, or the best reading of the keys. */
function topChord() {
  if (view.built) return view.built;
  return view.identified.readings[0] || null;
}

/** The sentence beside the chord name. */
function readingNote() {
  if (view.built) {
    const other = view.built.readsAs;
    return other ? `On their own these notes read as ${other}.` : '';
  }
  const { readings, enoughNotes, keys } = view.identified;
  if (readings.length) {
    const [best, ...others] = readings;
    const why = best.reason.charAt(0).toUpperCase() + best.reason.slice(1);
    const also = others.length
      ? `Also ${others.slice(0, 2).map((reading) => reading.symbol).join(' · ')}`
      : 'Only one reading of these notes';
    return `${why}. ${also}`;
  }
  if (keys.length === 0) return 'Click keys to choose notes';
  if (!enoughNotes) return 'A chord needs at least three different notes';
  return 'No common chord matches these notes';
}

/** Fills a row of toggle buttons. Each item is { label, on, off, pick }. */
function drawPills(container, className, items) {
  syncList(
    container,
    items,
    () => {
      const button = h('button', { type: 'button', class: className });
      button.addEventListener('click', () => button.item.pick());
      return button;
    },
    (button, item) => {
      button.textContent = item.label;
      button.setAttribute('aria-pressed', String(Boolean(item.on)));
      button.disabled = Boolean(item.off);
    },
  );
}

function draw() {
  const { options, named, suggestions } = view;
  const { built } = state;
  const top = topChord();
  const shown = view.built || top || view.identified;

  // The chord on the keys.
  element('chord-name').textContent = top ? top.symbol : '—';
  element('chord-numeral').textContent = top && top.numeral ? top.numeral : '';
  element('chord-note').textContent = readingNote();
  syncList(
    element('tones'),
    shown.tones,
    () => h('span', { class: 'tone' }, h('span', { class: 'name' }), ' ', h('span', { class: 'degree' })),
    (chip, tone) => {
      chip.querySelector('.name').textContent = tone.name;
      chip.querySelector('.degree').textContent = tone.degree || '';
    },
  );
  keyboard.setLit(shown.keys);
  const hasHands = shown.keys.some((label) => label.hand);
  element('key-hint').textContent = hasHands
    ? 'Blue keys are the left hand, amber the right.'
    : 'Click keys to toggle notes. The name updates as you go.';
  element('play-keys').disabled = state.pressed.length === 0;
  element('add-current').disabled = !top;
  element('clear-keys').disabled = state.pressed.length === 0;
  element('range-middle').setAttribute('aria-pressed', String(state.range === 'middle'));
  element('range-full').setAttribute('aria-pressed', String(state.range === 'full'));

  // Key selector.
  drawPills(
    element('key-pills'),
    'key-pill',
    options.keys.map((key) => ({
      label: key.label,
      on: key.id === state.key,
      pick: () => {
        stopSequence();
        state.key = key.id;
        state.step = -1;
        refresh();
      },
    })),
  );

  // Chord builder. Until a chord is built, the buttons start from the one Rust suggests.
  const current = built ? built.chord : options.current;
  const voicing = built ? built.voicing : 'block';
  const build = (chord, kind) => () => {
    stopSequence();
    showChord(chord, kind, { step: -1 });
  };
  drawPills(
    element('root-pills'),
    'pill root',
    options.roots.map((root) => ({
      label: root.label,
      on: Boolean(built) && built.chord.root === root.root,
      pick: build({ root: root.root, quality: current.quality }, voicing),
    })),
  );
  drawPills(
    element('quality-pills'),
    'pill',
    options.qualities.map((quality) => ({
      label: quality.label,
      on: Boolean(built) && built.chord.quality === quality.id,
      pick: build({ root: current.root, quality: quality.id }, voicing),
    })),
  );
  drawPills(
    element('voicing-pills'),
    'pill',
    options.voicings.map((choice) => ({
      label: choice.label,
      on: Boolean(built) && built.voicing === choice.id,
      off: !choice.available,
      pick: build(current, choice.id),
    })),
  );
  element('voicing-note').textContent = view.built
    ? view.built.description
    : 'Pick a root and a quality. Shell and rootless voicings need a seventh chord.';

  // Progression.
  element('progression-empty').hidden = named.length > 0;
  element('progression-actions').hidden = named.length === 0;
  element('play-progression').textContent = sequence ? 'Stop' : 'Play';
  syncList(
    element('progression'),
    named,
    () => {
      const button = h('button', { type: 'button', class: 'progression-chord' }, h('strong'), h('span', { class: 'numeral' }));
      button.addEventListener('click', () => {
        stopSequence();
        showChord(button.item.chord, state.built ? state.built.voicing : TWO_HANDS, { step: button.index });
      });
      return button;
    },
    (button, chord, index) => {
      button.index = index;
      button.querySelector('strong').textContent = chord.symbol;
      button.querySelector('.numeral').textContent = chord.numeral;
      button.classList.toggle('current', index === state.step);
      button.setAttribute('aria-label', `${chord.symbol}, ${chord.numeral}, chord ${index + 1}`);
    },
  );
  drawPills(
    element('presets'),
    'pill',
    options.presets.map((preset) => ({
      label: preset.label,
      pick: () => {
        stopSequence();
        state.progression = preset.chords;
        state.step = -1;
        refresh();
      },
    })),
  );

  // Suggestions.
  const last = named[named.length - 1];
  element('suggestions-title').textContent = last ? `After ${last.symbol}, try` : 'Suggested starting chords';
  syncList(
    element('suggestions'),
    suggestions.slice(0, MAX_SUGGESTIONS),
    () => {
      const button = h(
        'button',
        { type: 'button', class: 'suggestion' },
        h('span', { class: 'heading' }, h('span', { class: 'symbol' }), h('span', { class: 'numeral' })),
        h('span', { class: 'muted reason' }),
      );
      button.addEventListener('click', () => {
        stopSequence();
        const chord = button.item.chord;
        showChord(chord, TWO_HANDS, { progression: [...state.progression, chord], step: state.progression.length });
      });
      return button;
    },
    (button, suggestion) => {
      button.querySelector('.symbol').textContent = suggestion.symbol;
      button.querySelector('.numeral').textContent = suggestion.numeral;
      button.querySelector('.reason').textContent = suggestion.reason;
    },
  );
}

/** Wires up the buttons that are always on the screen and draws it for the first time. */
export function startChords() {
  keyboard = new Keyboard(element('keyboard'), toggleKey);

  element('play-keys').addEventListener('click', () => strike(1.8));
  element('add-current').addEventListener('click', () => {
    const top = view && topChord();
    if (!top) return;
    state.progression = [...state.progression, top.chord];
    state.step = -1;
    refresh();
  });
  element('clear-keys').addEventListener('click', () => {
    stopSequence();
    Object.assign(state, { pressed: [], built: null, step: -1 });
    refresh();
  });
  for (const range of ['middle', 'full']) {
    element(`range-${range}`).addEventListener('click', () => {
      state.range = range;
      refresh();
    });
  }
  element('play-progression').addEventListener('click', playProgression);
  element('remove-last').addEventListener('click', () => {
    stopSequence();
    state.progression = state.progression.slice(0, -1);
    state.step = -1;
    refresh();
  });
  element('clear-progression').addEventListener('click', () => {
    stopSequence();
    state.progression = [];
    state.step = -1;
    refresh();
  });

  refresh();
}
