/*
 * The Melody screen: which notes go well with each chord of the progression.
 *
 * It works on the Chords screen's progression, which main.js hands to showMelody() each time
 * the screen is shown. Rust answers everything (the melody_choices command): for each chord,
 * the scale that fits and why, and all twelve notes sorted into chord tones, tensions, scale
 * notes, notes to use with care and notes outside the scale, written for the chosen
 * instrument. This file draws the chords as cards, and for the selected one lights the
 * keyboard by what each note is and lists the notes with their reasons.
 *
 * The keyboard is at sounding pitch, as everywhere in Muse; the names on it are written for
 * the instrument, and keys outside the instrument's range are dimmed.
 *
 * Below, for the selected chord: where each guide tone goes in the next chord, the notes that
 * lead into it, and the approach notes into each chord tone.
 *
 * Play plays the progression through the Chords screen's player, with its tempo, beats and
 * loop, and the screen follows it: each chord is selected as it sounds, so its notes are lit
 * for playing along.
 */

/** How many leads into the next chord are listed; the best come first. */
const MAX_LEADS = 8;
import { melody } from './api.js';
import { playAlong, stopChords } from './chords.js';
import { h, syncList } from './dom.js';
import { Keyboard } from './keyboard.js';
import * as sound from './sound.js';

const $ = (id) => document.getElementById(id);

/* How each kind of note is named on the screen, in the order the lists are shown. */
const GROUPS = [
  { role: 'chord', title: 'Chord tones', hint: 'Safe anywhere, strongest to land on.' },
  { role: 'tension', title: 'Tensions', hint: 'Colour that fits the chord.' },
  { role: 'scale', title: 'Scale notes', hint: 'For moving between chord tones.' },
  { role: 'avoid', title: 'Use with care', hint: 'Clash if held: play them in passing.' },
];

const state = {
  instrument: 'alto',
  selected: 0,
};

/** The progression from the Chords screen: { key, chords: [{ id, chord, label }], loops }. */
let source = null;
/** Rust's last answer. */
let view = null;
let keyboard = null;
let shownPiano = '';
let latestRequest = 0;
let hooks = {};
/** Whether this screen started the playing and is following it. */
let following = false;

/** Sets up the screen. `toChords` is called to go to the Chords screen. */
export function startMelody(screenHooks) {
  hooks = screenHooks || {};
  keyboard = new Keyboard($('ml-keyboard'), (midi) => sound.note(midi, sound.now() + 0.01, 0.9, 0.7));
  $('ml-to-chords').addEventListener('click', () => hooks.toChords && hooks.toChords());
  $('ml-play').addEventListener('click', togglePlay);
  $('ml-bars').addEventListener('keydown', (event) => {
    if (!view || !view.chords.length) return;
    const by = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[event.key];
    if (!by) return;
    event.preventDefault();
    select(Math.max(0, Math.min(view.chords.length - 1, state.selected + by)));
    const card = $('ml-bars').children[state.selected];
    if (card) card.focus();
  });
}

/** Shows the notes for a progression, as the Chords screen holds it. */
export function showMelody(progression) {
  const before = source;
  source = progression;
  // A different progression starts at its first chord.
  const ids = (p) => (p ? p.chords.map((chord) => chord.id).join(' ') : '');
  if (ids(before) !== ids(progression)) state.selected = 0;
  refresh();
}

/** Stops the playing if this screen started it. */
export function stopMelody() {
  if (following) stopChords();
}

function togglePlay() {
  if (following) {
    stopChords();
    return;
  }
  if (!view || !view.chords.length) return;
  following = true;
  drawPlay();
  playAlong((id) => {
    if (id == null) {
      following = false;
      drawPlay();
      return;
    }
    const index = source.chords.findIndex((chord) => chord.id === id);
    if (index >= 0 && view && index < view.chords.length) select(index);
  });
}

function drawPlay() {
  $('ml-play').textContent = following ? 'Stop' : 'Play';
  if (!source) return;
  const loop = source.loop ? `, looping chords ${source.loopFrom} to ${source.loopTo}` : '';
  $('ml-play-note').textContent = `${source.tempo} bpm, ${source.beatsPerBar} beats a chord${loop}. Set these on the Chords screen.`;
}

async function refresh() {
  showError('');
  const chords = source ? source.chords : [];
  $('ml-empty').hidden = chords.length > 0;
  $('ml-review').hidden = chords.length === 0;
  if (!chords.length) {
    view = null;
    $('ml-key').textContent = '';
    return;
  }
  const request = ++latestRequest;
  try {
    const answer = await melody.choices(
      source.key,
      chords.map((entry) => entry.chord),
      source.loops,
      state.instrument,
    );
    if (request !== latestRequest) return;
    view = answer;
    state.selected = Math.min(state.selected, view.chords.length - 1);
    draw();
  } catch (error) {
    if (request === latestRequest) showError(String(error));
  }
}

function select(index) {
  state.selected = index;
  draw();
}

function showError(message) {
  $('ml-error').hidden = !message;
  $('ml-error').textContent = message;
}

function draw() {
  const writtenFor = view.instruments.find((choice) => choice.id === view.instrument);
  $('ml-key').textContent =
    view.instrument === 'concert' ? `In ${view.key}` : `In ${view.key}, written (sounds ${view.sounding_key})`;

  syncList(
    $('ml-instruments'),
    view.instruments,
    () =>
      h('button', {
        type: 'button',
        class: 'pill',
        onclick: (event) => {
          state.instrument = event.currentTarget.item.id;
          refresh();
        },
      }),
    (button, choice) => {
      button.textContent = choice.label;
      button.setAttribute('aria-pressed', String(choice.id === view.instrument));
    },
  );

  drawBars();
  drawPlay();

  // The keys change only with the instrument's range.
  const piano = `${view.piano[0].midi}-${view.piano[view.piano.length - 1].midi}`;
  if (piano !== shownPiano) {
    keyboard.setKeys(view.piano);
    shownPiano = piano;
    // Fetch the piano's keys in the range now, so that clicking one plays at once.
    const inRange = view.piano.map((key) => key.midi).filter((midi) => midi >= view.low && midi <= view.high);
    sound.prepare(inRange, 0.7);
  }
  keyboard.setRange(view.low, view.high);

  const chord = view.chords[state.selected];
  const entry = source.chords[state.selected];
  $('ml-chord').textContent = chord.symbol;
  $('ml-numeral').textContent = chord.numeral;
  const where = entry && entry.label ? `${entry.label}. ` : '';
  $('ml-sounding').textContent =
    view.instrument === 'concert'
      ? `${where}Chord ${state.selected + 1} of ${view.chords.length}`
      : `${where}Chord ${state.selected + 1} of ${view.chords.length}, sounds ${chord.sounding}`;
  $('ml-scale').textContent = chord.scale;
  $('ml-scale-notes').textContent = chord.scale_notes.join(' ');
  $('ml-scale-reason').textContent = chord.scale_reason;
  keyboard.setLit(chord.keys);
  $('ml-range').textContent =
    view.instrument === 'concert'
      ? `The keys show ${view.range}, a comfortable range for a melody.`
      : `The keys sound at concert pitch; the names are written for ${writtenFor ? writtenFor.label : view.instrument}. Its range, written ${view.range}, is lit; keys outside it are dimmed.`;

  drawGroups(chord);
  drawMoves(chord);
}

/* "down a half step", "stays", "up a whole step". */
function moveWords(semitones) {
  if (semitones === 0) return 'stays';
  const size = Math.abs(semitones) === 1 ? 'a half step' : Math.abs(semitones) === 2 ? 'a whole step' : `${Math.abs(semitones)} half steps`;
  return `${semitones < 0 ? 'down' : 'up'} ${size}`;
}

function drawMoves(chord) {
  const count = view.chords.length;
  const nextIndex = state.selected + 1 < count ? state.selected + 1 : source.loops ? 0 : null;
  const next = nextIndex == null ? null : view.chords[nextIndex];
  $('ml-next-title').textContent = next ? `Into ${next.symbol}` : 'Into the next chord';
  $('ml-next').hidden = !next;
  $('ml-no-next').hidden = Boolean(next);
  $('ml-no-next').textContent = count === 1
    ? 'There is only one chord, so nothing to move to.'
    : 'This is the last chord. Loop the whole progression on the Chords screen to see how it leads back to the first.';

  const line = () => h('li', {}, h('strong', {}), h('span', { class: 'arrow' }), h('strong', {}), h('span', { class: 'muted' }));
  if (next) {
    syncList($('ml-guides'), chord.guide_moves, line, (item, move) => {
      item.children[0].textContent = `${move.from} (${move.from_degree})`;
      item.children[1].textContent = '→';
      item.children[2].textContent = `${move.to} (${move.to_degree} of ${next.symbol})`;
      item.children[3].textContent = moveWords(move.semitones);
    });
    syncList($('ml-leads'), chord.leads.slice(0, MAX_LEADS), line, (item, lead) => {
      item.classList.toggle('to-guide', lead.to_guide);
      item.children[0].textContent = `${lead.from} (${lead.from_degree})`;
      item.children[1].textContent = '→';
      item.children[2].textContent = `${lead.to} (${lead.to_degree}${lead.to_guide ? ', guide tone' : ''})`;
      item.children[3].textContent = moveWords(lead.semitones);
    });
  }
  syncList($('ml-approaches'), chord.approaches, line, (item, approach) => {
    item.children[0].textContent = `${approach.target} (${approach.degree})`;
    item.children[1].textContent = '←';
    item.children[2].textContent = `${approach.below} below, ${approach.above} above`;
    item.children[3].textContent = '';
  });
}

function drawBars() {
  syncList(
    $('ml-bars'),
    view.chords,
    () =>
      h(
        'button',
        {
          type: 'button',
          class: 'melody-bar',
          onclick: (event) => select(Array.prototype.indexOf.call($('ml-bars').children, event.currentTarget)),
        },
        h('span', { class: 'number' }),
        h('strong', {}),
        h('span', { class: 'numeral' }),
        h('span', { class: 'scale' }),
      ),
    (card, chord, index) => {
      const entry = source.chords[index];
      card.children[0].textContent = entry && entry.label ? entry.label : String(index + 1);
      card.children[1].textContent = chord.symbol;
      card.children[2].textContent = chord.numeral;
      card.children[3].textContent = chord.scale.replace(/^\S+\s/, '');
      const selected = index === state.selected;
      card.classList.toggle('selected', selected);
      card.setAttribute('aria-pressed', String(selected));
      card.setAttribute('aria-label', `Chord ${index + 1}, ${chord.symbol}, ${chord.numeral}, ${chord.scale}`);
      // Only the selected card is a tab stop; the arrow keys move between them.
      card.tabIndex = selected ? 0 : -1;
    },
  );
}

function drawGroups(chord) {
  const groups = GROUPS.map((group) => ({
    ...group,
    notes: chord.notes.filter((note) => note.role === group.role),
  })).filter((group) => group.notes.length);
  syncList(
    $('ml-groups'),
    groups,
    () => h('section', { class: 'note-group' }, h('h3', {}), h('p', { class: 'muted small-print' }), h('ul', {})),
    (section, group) => {
      section.className = `note-group role-${group.role}`;
      section.children[0].textContent = group.title;
      section.children[1].textContent = group.hint;
      syncList(
        section.children[2],
        group.notes,
        () => h('li', {}, h('span', { class: 'swatch' }), h('strong', {}), h('span', { class: 'degree' }), h('span', { class: 'reason' })),
        (item, note) => {
          item.classList.toggle('guide', note.guide);
          item.children[1].textContent = note.name;
          item.children[2].textContent = note.degree ? (note.guide ? `${note.degree} · guide` : note.degree) : '';
          item.children[3].textContent = note.reason;
        },
      );
    },
  );
  const outside = chord.notes.filter((note) => note.role === 'outside').map((note) => note.name);
  $('ml-outside').textContent = outside.length
    ? `Outside ${chord.scale}: ${outside.join(' ')}. Use them in passing, or a half step below a chord tone to lead into it.`
    : '';
}
