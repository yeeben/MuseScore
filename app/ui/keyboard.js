/*
 * The piano keyboard visualiser: one row of keys that can be lit, labelled and clicked.
 *
 * It knows nothing about music. Rust says which keys exist, what each is called and which
 * are black (the `keyboard` command); the screen using the keyboard says which keys are lit
 * and what to write on them. Clicking a key only reports the click.
 */
import { h } from './dom.js';

/** How wide a black key is, as a share of a white key. */
const BLACK_WIDTH = 0.6;

/** What a note can be over a chord, as the Melody screen colours it. */
const ROLES = ['chord', 'tension', 'scale', 'avoid'];
const ROLE_WORDS = { chord: 'chord tone', tension: 'tension', scale: 'scale note', avoid: 'use with care' };

export class Keyboard {
  /**
   * @param {HTMLElement} container  the element to fill with keys
   * @param {(midi: number) => void} onPress  called when a key is clicked
   */
  constructor(container, onPress) {
    this.container = container;
    this.onPress = onPress;
    this.buttons = new Map();
    this.keys = [];
  }

  /** Draws the keys. `keys` is the answer of the `keyboard` command: { midi, name, black }. */
  setKeys(keys) {
    this.keys = keys;
    this.buttons.clear();
    const whiteCount = keys.filter((key) => !key.black).length;
    const whites = [];
    const blacks = [];
    let whitesSoFar = 0;
    for (const key of keys) {
      const button = h('button', {
        type: 'button',
        class: `piano-key ${key.black ? 'black' : 'white'}`,
        'aria-pressed': 'false',
        onclick: () => this.onPress(key.midi),
      });
      if (key.black) {
        // A black key is centred on the join between the white keys either side of it.
        button.style.left = `${((whitesSoFar - BLACK_WIDTH / 2) / whiteCount) * 100}%`;
        button.style.width = `${(BLACK_WIDTH / whiteCount) * 100}%`;
        blacks.push(button);
      } else {
        whitesSoFar += 1;
        whites.push(button);
      }
      this.buttons.set(key.midi, button);
    }
    this.container.style.setProperty('--white-keys', String(whiteCount));
    this.container.replaceChildren(...whites, ...blacks);
    this.setLit([]);
  }

  /**
   * Scrolls the keyboard, when it is wider than its box (on a phone), so that the keys given
   * as MIDI notes are in view. Keys already in view leave it where it is.
   */
  reveal(midis) {
    const box = this.container.parentElement;
    if (!box || box.scrollWidth <= box.clientWidth) return;
    const buttons = midis.map((midi) => this.buttons.get(midi)).filter(Boolean);
    if (!buttons.length) return;
    const left = Math.min(...buttons.map((button) => button.offsetLeft));
    const right = Math.max(...buttons.map((button) => button.offsetLeft + button.offsetWidth));
    if (left >= box.scrollLeft && right <= box.scrollLeft + box.clientWidth) return;
    box.scrollLeft = Math.max(0, (left + right) / 2 - box.clientWidth / 2);
  }

  /**
   * Dims the keys outside `low` to `high` (MIDI notes), for an instrument's range. With no
   * arguments every key is in range.
   */
  setRange(low, high) {
    for (const key of this.keys) {
      const outside = low != null && (key.midi < low || key.midi > high);
      this.buttons.get(key.midi).classList.toggle('out-of-range', outside);
    }
  }

  /**
   * Lights keys. `labels` is a list of { midi, name, degree, hand } as Rust returns them;
   * every key in it is lit, in the colour of its hand, and every other key is put out.
   * A label may instead carry a `role` (chord, tension, scale, avoid) and `guide`, as the
   * Melody screen's do, to be coloured by what the note is over a chord.
   */
  setLit(labels) {
    const lit = new Map(labels.map((label) => [label.midi, label]));
    // Once the keys are lit, bring them into view if the keyboard is scrolled away from them.
    requestAnimationFrame(() => this.reveal([...lit.keys()]));
    for (const key of this.keys) {
      const button = this.buttons.get(key.midi);
      const label = lit.get(key.midi);
      button.classList.toggle('lit', Boolean(label));
      button.classList.toggle('left', Boolean(label) && label.hand === 'left');
      button.classList.toggle('right', Boolean(label) && label.hand === 'right');
      for (const role of ROLES) button.classList.toggle(`role-${role}`, Boolean(label) && label.role === role);
      button.classList.toggle('guide', Boolean(label) && Boolean(label.guide));
      button.setAttribute('aria-pressed', String(Boolean(label)));
      let spoken = key.name;
      if (label) {
        const hand = label.hand ? `, ${label.hand} hand` : '';
        const role = label.role ? `, ${ROLE_WORDS[label.role]}${label.guide ? ', guide tone' : ''}` : '';
        spoken = `${key.name}, ${label.name}${label.degree ? ` (${label.degree})` : ''}${hand}${role}`;
      }
      button.setAttribute('aria-label', spoken);
      button.title = spoken;
      if (!key.black) {
        // A lit key shows its note name; otherwise only the Cs are marked, to find the octaves.
        button.textContent = label ? label.name : /^C-?\d/.test(key.name) ? key.name : '';
      }
    }
  }
}
