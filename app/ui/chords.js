/*
 * The Chords screen: name the chord on the keyboard, show a chord in a voicing, collect a
 * progression, edit it chord by chord, loop it, and see what could come next.
 *
 * This file holds the screen's state and draws it. It holds no music logic: every name,
 * numeral, voicing and suggestion is asked of Rust through api.js. What the screen remembers:
 *
 *   key          the key in force, as the id Rust gave the key selector
 *   range        which keyboard is shown, 'middle' or 'full'
 *   pressed      the MIDI numbers of the keys that are lit
 *   built        the chord the builder is showing, { chord, voicing }, or null when the lit
 *                keys were chosen by clicking and are to be named
 *   progression  the chords collected so far, each { id, chord, voicing, label }: `id` stays
 *                with the chord when it is edited or moved, and `label` says where it came
 *                from, such as "bar 9", for chords sent from the Score screen
 *   selected     the id of the chord of the progression being edited, or null
 *   instrument   'piano' or 'guitar': what the chord on show and the progression are shown
 *                for. On the guitar the keyboard gives way to chord boxes, and the
 *                progression plays the shapes chosen for it
 *   shape        which of the chord on show's guitar shapes is chosen, counting from 0
 *   tempo, beatsPerBar, click, loop, loopFrom, loopTo
 *                how the progression plays: each chord is one bar, and the loop runs from
 *                chord loopFrom to chord loopTo, counting from 1
 *   band         'off', or the style of the practice band that plays along: 'swing',
 *                'straight' or 'ballad'. Rust arranges each chord's bar (theory.backing):
 *                the bass's notes, when the chord is struck, and the drums
 *
 * After any change, refresh() asks Rust for everything the screen shows, including the keys
 * of every chord of the progression, and redraws. While the progression plays, the playing
 * reads those keys, so a chord changed while it loops is heard at once (syncPlayback()).
 */
import { theory } from './api.js';
import { h, syncList } from './dom.js';
import { drawShapes } from './guitar.js';
import { Keyboard } from './keyboard.js';
import * as sound from './sound.js';

/** How many suggestions are listed; Rust ranks them, so these are the best ones. */
const MAX_SUGGESTIONS = 6;
/** The voicing a chord gets unless another is chosen: root position. */
const DEFAULT_VOICING = 'block';
/* How far ahead the progression is scheduled, and how often the schedule is topped up. */
const AHEAD_SECONDS = 0.25;
const EVERY_MS = 60;
/* How far the pointer moves before a press on a chord becomes a drag. */
const DRAG_PIXELS = 6;
/* How a guitar shape is played: strummed on the guitar, a string every 35 ms. */
const GUITAR = { sound: 'guitar', spread: 0.035 };

const state = {
  key: 'C major',
  range: 'middle',
  // C3, E3, G3 and A3: a chord with two names, to show what the screen does.
  pressed: [48, 52, 55, 57],
  built: null,
  progression: [],
  selected: null,
  instrument: 'piano',
  shape: 0,
  tempo: 120,
  beatsPerBar: 4,
  click: false,
  loop: false,
  loopFrom: 1,
  loopTo: 4,
  band: 'off',
};

/** The last answers from Rust: { options, built, identified, steps, suggestions }. */
let view = null;
/** The progression while it plays, or null. See play(). */
let playing = null;
/** Counts refreshes, so that an answer overtaken by a newer question is dropped. */
let latestRequest = 0;
let keyboard = null;
let shownRange = null;
let nextId = 1;
/** A chord being dragged: { id, x, y, moving, target }. */
let drag = null;
/** Set when a drag ends, so the click that follows it does not also select. */
let justDragged = false;
/** Told the id of each chord as it starts to sound, and null when the playing stops. */
let onSounding = null;

const element = (id) => document.getElementById(id);
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));

function entry(chord, voicing, label) {
  return { id: nextId++, chord, voicing: voicing || DEFAULT_VOICING, label: label || null };
}

function indexOf(id) {
  return state.progression.findIndex((chord) => chord.id === id);
}

function selectedIndex() {
  return state.selected == null ? -1 : indexOf(state.selected);
}

function showError(message) {
  const box = element('error');
  box.textContent = message || '';
  box.hidden = !message;
}

function showNote(message) {
  const box = element('progression-note');
  box.textContent = message || '';
  box.hidden = !message;
}

/** Asks Rust for everything the screen shows, then redraws. Resolves to false on failure. */
async function refresh() {
  const request = ++latestRequest;
  const { key, built, pressed, progression, range } = state;
  const selected = selectedIndex();
  const before = selected >= 0 ? progression.slice(0, selected + 1) : progression;
  try {
    const [options, shown, steps, suggestions, pianoKeys] = await Promise.all([
      theory.chordOptions(key, built ? built.chord : null),
      built ? theory.buildChord(built.chord, built.voicing, key) : theory.identifyChord(pressed, key),
      theory.voiceProgression(
        key,
        progression.map((chord) => ({ chord: chord.chord, voicing: chord.voicing })),
      ),
      theory.suggestChords(
        key,
        before.map((chord) => chord.chord),
      ),
      range === shownRange ? null : theory.keyboard(range),
    ]);
    // The band's part, each chord's bar leading into the chord that follows it as it plays.
    const band =
      state.band === 'off' || !progression.length
        ? null
        : await theory.backing(
            key,
            progression.map((chord) => chord.chord),
            progression.map((_, index) => after(index)),
            state.beatsPerBar,
            state.band,
          );
    if (request !== latestRequest) return false;
    if (request !== latestRequest) return false;
    // On the guitar, the shapes for the chord on show and the progression.
    let guitar = null;
    if (state.instrument === 'guitar') {
      const current = built ? shown.chord : shown.readings && shown.readings[0] ? shown.readings[0].chord : null;
      guitar = await theory.guitarChords(
        key,
        current,
        progression.map((chord) => chord.chord),
      );
      if (request !== latestRequest) return false;
      const symbol = guitar.current ? guitar.current.symbol : null;
      if (view && view.guitar && view.guitar.current && view.guitar.current.symbol !== symbol) state.shape = 0;
      state.shape = guitar.current ? Math.min(state.shape, Math.max(0, guitar.current.shapes.length - 1)) : 0;
    }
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
    view = {
      options,
      built: built ? shown : null,
      identified: built ? null : shown,
      // Each chord's keys and names, found by its id.
      steps: new Map(progression.map((chord, index) => [chord.id, steps[index]])),
      suggestions,
      guitar,
      // With a band on, the versions of each chord's bar, found by its id.
      band: band ? new Map(progression.map((chord, index) => [chord.id, band[index]])) : null,
      // On the guitar, each chord's chosen shape, found by its id.
      shapes: new Map(
        guitar
          ? progression.map((chord, index) => {
              const entry = guitar.progression[index];
              return [chord.id, entry && entry.chosen != null ? entry.shapes[entry.chosen] : null];
            })
          : [],
      ),
    };
    // The piano's keys for every chord here, fetched now so that the first time round plays
    // on time.
    const guitarKeys = guitar ? [...view.shapes.values()].flatMap((shape) => (shape ? shape.midi : [])) : [];
    sound.prepare([...state.pressed, ...steps.flatMap(keysOf)], 0.7);
    if (guitar) sound.prepare([...guitarKeys, ...currentShapeKeys()], 0.7, GUITAR);
    showError('');
    draw();
    syncPlayback();
    return true;
  } catch (error) {
    if (request === latestRequest) showError(String(error));
    return false;
  }
}

/** The notes of the chosen guitar shape of the chord on show, or none. */
function currentShapeKeys() {
  const current = view && view.guitar && view.guitar.current;
  const shape = current && current.shapes[state.shape];
  return shape ? shape.midi : [];
}

/** Plays the keys that are lit, or on the guitar strums the chosen shape. */
function strike(seconds) {
  if (state.instrument === 'guitar') {
    const keys = currentShapeKeys();
    if (keys.length) sound.chord(keys, sound.now() + 0.02, seconds || 1.4, 0.7, GUITAR);
    return;
  }
  if (state.pressed.length) sound.chord(state.pressed, sound.now() + 0.02, seconds || 1.4, 0.7);
}

/**
 * Puts a chord on the keyboard in a voicing and plays it, unless the progression is playing:
 * then the progression is what is heard.
 */
async function showChord(chord, voicing, changes) {
  Object.assign(state, changes, { built: { chord, voicing } });
  if ((await refresh()) && !playing) strike();
}

/**
 * Shows a chord sent from another screen: `chord` is { root, quality } and `key`, if given,
 * is one of the key selector's ids.
 */
export function openChord(chord, key) {
  stopProgression();
  showChord(chord, DEFAULT_VOICING, key ? { key, selected: null } : { selected: null });
}

/**
 * Makes chords sent from another screen the progression, in place of the one there was.
 *
 * `chords` is a list of { chord, label }; `key` is one of the key selector's ids; `tempo` and
 * `beatsPerBar` set how it plays; `note` is a sentence saying where the chords came from.
 */
export function openProgression({ chords, key, tempo, beatsPerBar, note }) {
  stopProgression();
  Object.assign(state, {
    key: key || state.key,
    progression: chords.map((chord) => entry(chord.chord, DEFAULT_VOICING, chord.label)),
    selected: null,
    tempo: clamp(Math.round(tempo || state.tempo), 40, 260),
    beatsPerBar: clamp(Math.round(beatsPerBar || state.beatsPerBar), 1, 12),
    loop: false,
    loopFrom: 1,
    loopTo: Math.max(1, chords.length),
  });
  showNote(note);
  refresh();
}

/** Stops the progression. Called when another screen is shown. */
/**
 * The progression as the Melody screen reads it: the key, each chord with its id and label,
 * and whether it loops round from the last chord to the first.
 */
export function currentProgression() {
  const chords = state.progression.map(({ id, chord, label }) => ({ id, chord, label }));
  const loops = state.loop && state.loopFrom <= 1 && state.loopTo >= chords.length;
  const { tempo, beatsPerBar, loop, loopFrom, loopTo } = state;
  return { key: state.key, chords, loops, tempo, beatsPerBar, loop, loopFrom, loopTo };
}

/**
 * Plays the progression as the Play button does, with its tempo and loop, for another screen
 * to follow: `listener` is told the id of each chord as it starts to sound, and null when
 * the playing stops.
 */
export function playAlong(listener) {
  if (playing) stopProgression();
  onSounding = listener;
  play();
}

export function stopChords() {
  stopProgression();
}

function toggleKey(midi) {
  const wasLit = state.pressed.includes(midi);
  state.pressed = wasLit ? state.pressed.filter((other) => other !== midi) : [...state.pressed, midi];
  if (!wasLit) sound.note(midi, sound.now(), 0.9, 0.75);
  // From here on the keys are the user's own choice, to be named, not a built chord.
  state.built = null;
  refresh();
}

/* ---------- Editing the progression ---------- */

/** Replaces the progression; `selected` is the id to select afterwards, or null. */
function setProgression(progression, selected) {
  state.progression = progression;
  state.selected = selected === undefined ? state.selected : selected;
  if (state.selected != null && indexOf(state.selected) < 0) state.selected = null;
}

function selectChord(id) {
  if (state.selected === id) {
    state.selected = null;
    refresh();
    return;
  }
  const chord = state.progression[indexOf(id)];
  if (!chord) return;
  showChord(chord.chord, chord.voicing, { selected: id });
}

/** Changes the selected chord in place: it keeps its place, its id and its label. */
function changeSelected(chord, voicing) {
  const index = selectedIndex();
  if (index < 0) return;
  const old = state.progression[index];
  const changed = { ...old, chord, voicing: voicing || old.voicing };
  setProgression(state.progression.map((other, at) => (at === index ? changed : other)));
  showChord(changed.chord, changed.voicing, {});
}

/** Adds a chord after the selected one and selects it, or at the end when none is selected. */
function insertChord(chord, voicing) {
  const index = selectedIndex();
  const added = entry(chord, voicing);
  if (index < 0) {
    setProgression([...state.progression, added]);
    showChord(chord, added.voicing, {});
    return;
  }
  const progression = state.progression.slice();
  progression.splice(index + 1, 0, added);
  setProgression(progression, added.id);
  showChord(chord, added.voicing, {});
}

/** Removes the selected chord, selecting the one that takes its place; or the last chord. */
function removeChord() {
  const index = selectedIndex();
  if (index < 0) {
    setProgression(state.progression.slice(0, -1));
    refresh();
    return;
  }
  const progression = state.progression.filter((_, at) => at !== index);
  const next = progression[Math.min(index, progression.length - 1)];
  setProgression(progression, next ? next.id : null);
  if (next) showChord(next.chord, next.voicing, {});
  else refresh();
}

/** Moves a chord to before or after another. */
function moveChord(id, targetId, after) {
  if (id === targetId) return;
  const moving = state.progression[indexOf(id)];
  const progression = state.progression.filter((chord) => chord.id !== id);
  const target = progression.findIndex((chord) => chord.id === targetId);
  if (!moving || target < 0) return;
  progression.splice(after ? target + 1 : target, 0, moving);
  setProgression(progression);
  refresh();
}

/** Moves the selected chord one place earlier (-1) or later (1). */
function nudgeSelected(by) {
  const index = selectedIndex();
  const target = state.progression[index + by];
  if (index < 0 || !target) return;
  moveChord(state.selected, target.id, by > 0);
}

/** Loops the chords from the selected one to `id`, both included. */
function loopTo(id) {
  const from = selectedIndex();
  const to = indexOf(id);
  if (from < 0 || to < 0) return;
  Object.assign(state, { loop: true, loopFrom: Math.min(from, to) + 1, loopTo: Math.max(from, to) + 1 });
  if (state.band !== 'off') {
    refresh();
    return;
  }
  drawProgression();
  syncPlayback();
}

/* ---------- Playing and looping ---------- */

const barSeconds = () => (state.beatsPerBar * 60) / state.tempo;
const keysOf = (step) => (step ? step.keys.map((key) => key.midi) : []);

/** The notes a chord of the progression plays: its piano keys, or on the guitar its shape. */
function chordKeys(id) {
  if (state.instrument === 'guitar' && view.shapes.size) {
    const shape = view.shapes.get(id);
    return shape ? shape.midi : [];
  }
  return keysOf(view.steps.get(id));
}

/** The chords looped, as indices from 0, or null when the whole progression plays once. */
function loopBounds() {
  const count = state.progression.length;
  if (!state.loop || !count) return null;
  const from = clamp(state.loopFrom, 1, count) - 1;
  const to = clamp(Math.max(state.loopTo, state.loopFrom), 1, count) - 1;
  return { from, to };
}

/** The chord that plays after the one at `index`, or null at the end of the progression. */
function after(index) {
  const loop = loopBounds();
  if (loop) return index < loop.to ? index + 1 : loop.from;
  return index + 1 < state.progression.length ? index + 1 : null;
}

function togglePlay() {
  if (playing) stopProgression();
  else play();
}

/*
 * Starts the progression from the start of the loop, or from the first chord.
 *
 * Chords and clicks are scheduled on the audio clock a quarter of a second ahead and topped
 * up many times a second, so a loop comes round without a gap. `slots` are the chords
 * scheduled so far, each { id, index, time, end, keys, handle }: the id of the chord, when it
 * starts and ends, the keys it was struck with, and the handle that silences it.
 */
function play() {
  if (!state.progression.length || !view) return;
  const loop = loopBounds();
  playing = {
    nextIndex: loop ? loop.from : 0,
    nextTime: sound.now() + 0.08,
    bars: 0,
    slots: [],
    clicksUntil: -Infinity,
    shownId: null,
    timer: setInterval(schedule, EVERY_MS),
  };
  schedule();
  draw();
  requestAnimationFrame(follow);
}

function stopProgression() {
  if (!playing) return;
  clearInterval(playing.timer);
  for (const slot of playing.slots) if (slot.handle) slot.handle.stop();
  playing = null;
  if (onSounding) {
    const listener = onSounding;
    onSounding = null;
    listener(null);
  }
  if (view) draw();
}

/*
 * Strikes a slot's chord from `from` to the end of its bar, with the keys it has now. With a
 * band on, plays the band's bar instead: the chord in its rhythm, the bass and the drums,
 * everything from `from` on. A slot struck again partway through, because its chord changed,
 * has the new chord heard at once.
 */
function strikeSlot(slot, from) {
  const keys = view ? chordKeys(slot.id) : [];
  slot.keys = keys.join(' ');
  const how = state.instrument === 'guitar' ? GUITAR : undefined;
  const versions = view && view.band ? view.band.get(slot.id) : null;
  if (!versions || !versions.length) {
    slot.handle = keys.length ? sound.chord(keys, from, Math.max(0.15, (slot.end - from) * 0.95), 0.7, how) : null;
    return;
  }
  const band = sound.band();
  slot.handle = band;
  const beat = (slot.end - slot.time) / state.beatsPerBar;
  for (const hit of versions[slot.bar % versions.length]) {
    const at = slot.time + hit.beat * beat;
    if (at < from - 0.005) continue;
    const seconds = hit.beats * beat;
    if (hit.part === 'chord') {
      if (keys.length) band.chord(keys, at, seconds, hit.velocity, how);
    } else if (hit.part === 'bass') {
      band.bass(hit.midi, at, seconds, hit.velocity);
    } else {
      band.drum(hit.part, at, hit.velocity);
    }
  }
  if (from > slot.time + 0.01 && keys.length) band.chord(keys, from, Math.max(0.15, (slot.end - from) * 0.6), 0.55, how);
}

function schedule() {
  const p = playing;
  if (!p) return;
  const now = sound.now();
  const horizon = now + AHEAD_SECONDS;
  p.slots = p.slots.filter((slot) => slot.end > now - 0.5);
  while (p.nextIndex != null && p.nextTime < horizon) {
    const chord = state.progression[p.nextIndex];
    if (!chord) {
      p.nextIndex = null;
      break;
    }
    const length = barSeconds();
    const slot = { id: chord.id, index: p.nextIndex, bar: p.bars++, time: p.nextTime, end: p.nextTime + length, keys: '', handle: null };
    strikeSlot(slot, slot.time);
    const beat = length / state.beatsPerBar;
    for (let count = 0; count < state.beatsPerBar; count++) {
      const at = slot.time + count * beat;
      // A beat whose click is already scheduled is not clicked twice after a change.
      if (at <= p.clicksUntil + 1e-6) continue;
      if (state.click) sound.click(at, count === 0);
      p.clicksUntil = at;
    }
    p.slots.push(slot);
    p.nextTime = slot.end;
    p.nextIndex = after(p.nextIndex);
  }
  if (p.nextIndex == null && now >= p.nextTime) stopProgression();
}

function soundingSlot() {
  if (!playing) return null;
  const now = sound.now();
  return playing.slots.find((slot) => slot.time <= now && now < slot.end) || null;
}

/*
 * Brings the playing up to date after the progression, its keys, the tempo or the loop have
 * changed. The chord sounding now is struck again at once if its keys are different, and
 * everything scheduled after it is scheduled again from the progression as it now is.
 */
function syncPlayback() {
  const p = playing;
  if (!p || !view) return;
  const count = state.progression.length;
  if (!count) {
    stopProgression();
    return;
  }
  const now = sound.now();
  const later = p.slots.filter((slot) => slot.time > now);
  for (const slot of later) if (slot.handle) slot.handle.stop();
  p.slots = p.slots.filter((slot) => slot.time <= now);
  const sounding = soundingSlot();
  if (sounding) {
    let index = indexOf(sounding.id);
    if (index < 0) {
      // The chord sounding was taken out: the one that took its place starts now.
      const loop = loopBounds();
      index = Math.min(sounding.index, count - 1);
      if (loop && (index < loop.from || index > loop.to)) index = loop.from;
      sounding.id = state.progression[index].id;
    }
    sounding.index = index;
    if (chordKeys(sounding.id).join(' ') !== sounding.keys) {
      if (sounding.handle) sounding.handle.stop();
      strikeSlot(sounding, now + 0.01);
    }
    p.nextIndex = after(index);
    p.nextTime = sounding.end;
  } else if (later.length) {
    const first = later[0];
    const index = indexOf(first.id);
    p.nextIndex = index >= 0 ? index : Math.min(first.index, count - 1);
    p.nextTime = first.time;
  } else if (p.nextIndex != null) {
    p.nextIndex = Math.min(p.nextIndex, count - 1);
  }
  schedule();
  // The chord on the keyboard may be the one that changed.
  if (!playing) return;
  playing.shownId = sounding ? sounding.id : null;
  showSounding();
}

/* Keeps the screen on the chord that is sounding. */
function follow() {
  if (!playing) return;
  const sounding = soundingSlot();
  const id = sounding ? sounding.id : null;
  if (id !== playing.shownId) {
    playing.shownId = id;
    showSounding();
    if (onSounding && id != null) onSounding(id);
  }
  requestAnimationFrame(follow);
}

/* While playing, the keyboard and the chord name show the chord that is sounding. */
function showSounding() {
  if (!playing || !view) return;
  const id = playing.shownId;
  Array.from(element('progression').children).forEach((cell) => {
    cell.classList.toggle('current', Boolean(cell.item) && cell.item.id === id);
  });
  const step = id == null ? null : view.steps.get(id);
  if (!step) return;
  element('chord-name').textContent = step.symbol;
  element('chord-numeral').textContent = step.numeral || '';
  element('chord-note').textContent = `Playing chord ${indexOf(id) + 1} of ${state.progression.length}.`;
  drawTones(step.tones);
  keyboard.setLit(step.keys);
  if (state.instrument === 'guitar' && view.guitar) {
    const index = indexOf(id);
    const entry = view.guitar.progression[index];
    drawShapes(element('guitar-shapes'), entry, entry ? entry.chosen : null, () => {});
    element('guitar-note').textContent = entry && entry.chosen != null ? `Playing ${entry.symbol}: ${entry.shapes[entry.chosen].label.toLowerCase()}.` : '';
  }
}

/* ---------- Drawing ---------- */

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
  if (keys.length === 0) return 'Press keys to choose notes';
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

function drawTones(tones) {
  syncList(
    element('tones'),
    tones,
    () => h('span', { class: 'tone' }, h('span', { class: 'name' }), ' ', h('span', { class: 'degree' })),
    (chip, tone) => {
      chip.querySelector('.name').textContent = tone.name;
      chip.querySelector('.degree').textContent = tone.degree || '';
    },
  );
}

function draw() {
  const { options, suggestions } = view;
  const { built } = state;
  const top = topChord();
  const shown = view.built || top || view.identified;
  const selected = selectedIndex();
  const editing = selected >= 0;
  const guitarMode = state.instrument === 'guitar';

  // The chord on the keys.
  element('chord-name').textContent = top ? top.symbol : '—';
  element('chord-numeral').textContent = top && top.numeral ? top.numeral : '';
  element('chord-note').textContent = readingNote();
  drawTones(shown.tones);
  keyboard.setLit(shown.keys);
  drawGuitar();
  const hasHands = shown.keys.some((label) => label.hand);
  element('key-hint').textContent = playing
    ? 'The keys show the chord that is sounding.'
    : hasHands
      ? 'Blue keys are the left hand, amber the right.'
      : 'Press keys to toggle notes. The name updates as you go.';
  element('play-keys').disabled = guitarMode ? currentShapeKeys().length === 0 : state.pressed.length === 0;
  element('add-current').disabled = !top;
  element('add-current').textContent = editing ? `Insert after chord ${selected + 1}` : 'Add to progression';
  element('replace-selected').hidden = !editing;
  element('replace-selected').disabled = !top;
  element('replace-selected').textContent = `Replace chord ${selected + 1}`;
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
        state.key = key.id;
        refresh();
      },
    })),
  );

  // Chord builder. Until a chord is built, the buttons start from the one Rust suggests.
  // With a chord of the progression selected, they change that chord.
  const current = built ? built.chord : options.current;
  const voicing = built ? built.voicing : DEFAULT_VOICING;
  const build = (chord, kind) => () => {
    if (editing) changeSelected(chord, kind);
    else showChord(chord, kind, {});
  };
  element('builder-title').textContent = editing
    ? `Change chord ${selected + 1} of the progression`
    : 'Show a chord on the keys';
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

  drawProgression();
  drawPills(
    element('presets'),
    'pill',
    options.presets.map((preset) => ({
      label: preset.label,
      pick: () => {
        showNote('');
        setProgression(
          preset.chords.map((chord) => entry(chord, DEFAULT_VOICING)),
          null,
        );
        refresh();
      },
    })),
  );

  // Suggestions: for what follows the selected chord, or the last.
  const last = state.progression[state.progression.length - 1];
  const before = view.steps.get(editing ? state.selected : last && last.id);
  element('suggestions-title').textContent = !before
    ? 'Suggested starting chords'
    : editing
      ? `After ${before.symbol} (chord ${selected + 1}), try`
      : `After ${before.symbol}, try`;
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
      button.addEventListener('click', () => insertChord(button.item.chord, DEFAULT_VOICING));
      return button;
    },
    (button, suggestion) => {
      button.querySelector('.symbol').textContent = suggestion.symbol;
      button.querySelector('.numeral').textContent = suggestion.numeral;
      button.querySelector('.reason').textContent = suggestion.reason;
    },
  );

  if (playing) showSounding();
}

/** Shows the keyboard or the guitar, and on the guitar the chord boxes. */
function drawGuitar() {
  const guitarMode = state.instrument === 'guitar';
  element('show-piano').setAttribute('aria-pressed', String(!guitarMode));
  element('show-guitar').setAttribute('aria-pressed', String(guitarMode));
  for (const id of ['keyboard-area', 'clear-keys', 'range-picker', 'key-hint', 'voicing-pills', 'voicing-note']) {
    element(id).hidden = guitarMode;
  }
  element('guitar-area').hidden = !guitarMode;
  element('guitar-builder-note').hidden = !guitarMode;
  const guitar = guitarMode ? view.guitar : null;
  if (!guitar) return;
  // While the progression plays, the boxes show the chord that is sounding (showSounding()).
  if (playing && playing.shownId != null) return;
  const current = guitar.current;
  drawShapes(element('guitar-shapes'), current, state.shape, (index) => {
    state.shape = index;
    drawGuitar();
    element('play-keys').disabled = currentShapeKeys().length === 0;
    strike(1.8);
  });
  element('guitar-note').textContent = !current
    ? 'Build a chord below, or choose one of the progression, to see how to play it.'
    : current.shapes.length
      ? `Ways to play ${current.symbol}, from the bottom of the neck up. The numbers are fingers, 1 for the first finger; a bar is the first finger laid across the strings. Press one to hear it.`
      : `No guitar shape found for ${current.symbol}.`;
}

function drawProgression() {
  if (!view) return;
  const { progression } = state;
  const count = progression.length;
  const selected = selectedIndex();
  const loop = loopBounds();
  element('progression-empty').hidden = count > 0;
  element('progression-controls').hidden = count === 0;
  element('play-progression').textContent = playing ? 'Stop' : 'Play';
  element('remove-chord').textContent = selected >= 0 ? `Remove chord ${selected + 1}` : 'Remove last';
  syncList(
    element('progression'),
    progression,
    () => {
      const cell = h(
        'button',
        { type: 'button', class: 'progression-chord' },
        h('span', { class: 'number' }),
        h('strong'),
        h('span', { class: 'numeral' }),
      );
      cell.addEventListener('click', (event) => onChordClick(event, cell));
      cell.addEventListener('pointerdown', (event) => onChordPointerDown(event, cell));
      return cell;
    },
    (cell, chord, index) => {
      const step = view.steps.get(chord.id);
      const symbol = step ? step.symbol : '…';
      const numeral = step ? step.numeral || '' : '';
      cell.querySelector('.number').textContent = String(index + 1);
      cell.querySelector('strong').textContent = symbol;
      cell.querySelector('.numeral').textContent = numeral;
      cell.classList.toggle('selected', chord.id === state.selected);
      cell.classList.toggle('current', Boolean(playing) && chord.id === playing.shownId);
      cell.classList.toggle('looped', Boolean(loop) && index >= loop.from && index <= loop.to);
      cell.setAttribute('aria-pressed', String(chord.id === state.selected));
      const from = chord.label ? `, from ${chord.label}` : '';
      cell.setAttribute('aria-label', `Chord ${index + 1}: ${symbol}, ${numeral}${from}`);
      cell.title = `${symbol} ${numeral}${from}. Click to change it; drag to move it; Shift-click to loop from the selected chord to this one.`;
    },
  );

  element('progression-tempo').value = String(state.tempo);
  element('progression-beats').value = String(state.beatsPerBar);
  element('progression-click').checked = state.click;
  element('progression-loop').checked = state.loop;
  for (const pill of element('progression-band').querySelectorAll('[data-band]')) {
    pill.setAttribute('aria-pressed', String(pill.dataset.band === state.band));
  }
  for (const id of ['progression-loop-from', 'progression-loop-to']) element(id).max = String(Math.max(1, count));
  element('progression-loop-from').value = String(loop ? loop.from + 1 : clamp(state.loopFrom, 1, Math.max(1, count)));
  element('progression-loop-to').value = String(loop ? loop.to + 1 : clamp(state.loopTo, 1, Math.max(1, count)));
}

/* ---------- Pointing at the progression ---------- */

function onChordClick(event, cell) {
  if (justDragged || !cell.item) return;
  if (event.shiftKey && state.selected != null && state.selected !== cell.item.id) {
    loopTo(cell.item.id);
    return;
  }
  selectChord(cell.item.id);
}

function onChordPointerDown(event, cell) {
  if (event.button !== 0 || !cell.item) return;
  drag = { id: cell.item.id, cell, x: event.clientX, y: event.clientY, moving: false, target: null };
}

function clearDropMarks() {
  for (const cell of element('progression').children) cell.classList.remove('drop-before', 'drop-after');
}

function onPointerMove(event) {
  if (!drag) return;
  if (!drag.moving) {
    if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < DRAG_PIXELS) return;
    drag.moving = true;
    drag.cell.classList.add('dragging');
  }
  event.preventDefault();
  clearDropMarks();
  const under = document.elementFromPoint(event.clientX, event.clientY);
  const target = under && under.closest('.progression-chord');
  if (!target || !target.item || target === drag.cell || !element('progression').contains(target)) {
    drag.target = null;
    return;
  }
  const box = target.getBoundingClientRect();
  const after = event.clientX > box.left + box.width / 2;
  target.classList.add(after ? 'drop-after' : 'drop-before');
  drag.target = { id: target.item.id, after };
}

function onPointerUp() {
  if (!drag) return;
  const { moving, target, id, cell } = drag;
  drag = null;
  cell.classList.remove('dragging');
  clearDropMarks();
  if (!moving) return;
  // The click that ends a drag is not a selection.
  justDragged = true;
  setTimeout(() => {
    justDragged = false;
  }, 0);
  if (target) moveChord(id, target.id, target.after);
}

function onProgressionKey(event) {
  const index = selectedIndex();
  if (event.key === 'Escape' && index >= 0) {
    event.preventDefault();
    state.selected = null;
    refresh();
  } else if ((event.key === 'Delete' || event.key === 'Backspace') && index >= 0) {
    event.preventDefault();
    removeChord();
    focusSelected();
  } else if ((event.key === 'ArrowLeft' || event.key === 'ArrowRight') && index >= 0) {
    event.preventDefault();
    const by = event.key === 'ArrowLeft' ? -1 : 1;
    if (event.altKey) {
      nudgeSelected(by);
    } else {
      const next = state.progression[index + by];
      if (next) selectChord(next.id);
    }
    focusSelected();
  }
}

/* Keeps the keyboard focus on the selected chord after it moves or another is selected. */
function focusSelected() {
  requestAnimationFrame(() => {
    const index = selectedIndex();
    const cell = element('progression').children[index];
    if (cell) cell.focus();
  });
}

/** Wires up the buttons that are always on the screen and draws it for the first time. */
export function startChords() {
  keyboard = new Keyboard(element('keyboard'), toggleKey);

  element('play-keys').addEventListener('click', () => strike(1.8));
  element('add-current').addEventListener('click', () => {
    const top = view && topChord();
    if (top) insertChord(top.chord, state.built ? state.built.voicing : DEFAULT_VOICING);
  });
  element('replace-selected').addEventListener('click', () => {
    const top = view && topChord();
    if (top) changeSelected(top.chord, state.built ? state.built.voicing : null);
  });
  element('clear-keys').addEventListener('click', () => {
    Object.assign(state, { pressed: [], built: null });
    refresh();
  });
  for (const range of ['middle', 'full']) {
    element(`range-${range}`).addEventListener('click', () => {
      state.range = range;
      refresh();
    });
  }
  for (const instrument of ['piano', 'guitar']) {
    element(`show-${instrument}`).addEventListener('click', () => {
      if (state.instrument === instrument) return;
      state.instrument = instrument;
      refresh();
    });
  }
  element('play-progression').addEventListener('click', togglePlay);
  element('remove-chord').addEventListener('click', removeChord);
  element('clear-progression').addEventListener('click', () => {
    stopProgression();
    showNote('');
    setProgression([], null);
    refresh();
  });

  const number = (id, low, high, fallback) => clamp(Math.round(Number(element(id).value) || fallback), low, high);
  const timing = () => {
    state.tempo = number('progression-tempo', 40, 260, state.tempo);
    state.beatsPerBar = number('progression-beats', 1, 12, state.beatsPerBar);
    state.click = element('progression-click').checked;
    state.loop = element('progression-loop').checked;
    const count = Math.max(1, state.progression.length);
    state.loopFrom = number('progression-loop-from', 1, count, 1);
    state.loopTo = Math.max(state.loopFrom, number('progression-loop-to', 1, count, count));
    // The band's bars depend on the beats and on which chord follows which.
    if (state.band !== 'off') {
      refresh();
      return;
    }
    drawProgression();
    syncPlayback();
  };
  element('progression-band').addEventListener('click', (event) => {
    const pill = event.target.closest('[data-band]');
    if (!pill || pill.dataset.band === state.band) return;
    state.band = pill.dataset.band;
    refresh();
  });
  for (const id of [
    'progression-tempo',
    'progression-beats',
    'progression-click',
    'progression-loop',
    'progression-loop-from',
    'progression-loop-to',
  ]) {
    element(id).addEventListener('change', timing);
  }

  element('progression').addEventListener('keydown', onProgressionKey);
  document.addEventListener('pointermove', onPointerMove);
  document.addEventListener('pointerup', onPointerUp);
  document.addEventListener('pointercancel', onPointerUp);

  refresh();
}
