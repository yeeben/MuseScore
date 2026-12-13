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
   * Lights keys. `labels` is a list of { midi, name, degree, hand } as Rust returns them;
   * every key in it is lit, in the colour of its hand, and every other key is put out.
   */
  setLit(labels) {
    const lit = new Map(labels.map((label) => [label.midi, label]));
    for (const key of this.keys) {
      const button = this.buttons.get(key.midi);
      const label = lit.get(key.midi);
      button.classList.toggle('lit', Boolean(label));
      button.classList.toggle('left', Boolean(label) && label.hand === 'left');
      button.classList.toggle('right', Boolean(label) && label.hand === 'right');
      button.setAttribute('aria-pressed', String(Boolean(label)));
      let spoken = key.name;
      if (label) {
        const hand = label.hand ? `, ${label.hand} hand` : '';
        spoken = `${key.name}, ${label.name}${label.degree ? ` (${label.degree})` : ''}${hand}`;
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
