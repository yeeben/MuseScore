/*
 * Draws guitar chord shapes as chord boxes, and a progression as tab.
 *
 * Everything drawn comes from Rust (the guitar_chords command): which string is pressed at
 * which fret, by which finger, and the note and chord tone it sounds. This file only lays it
 * out: a box of six strings and five frets, with the low E on the left, an x over a string
 * that is not played and an o over an open one, each finger as a numbered dot, and a barre as
 * a bar across the strings it covers.
 */
import { h, syncList } from './dom.js';

const SVG = 'http://www.w3.org/2000/svg';
/* The chord box: string and fret spacing, and the margins round it. */
const GAP = 18;
const FRET = 22;
const FRETS = 5;
const LEFT = 32;
const TOP = 26;
const WIDTH = LEFT + GAP * 5 + 14;
const HEIGHT = TOP + FRET * FRETS + 34;

function svg(tag, attributes, text) {
  const node = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  if (text != null) node.textContent = text;
  return node;
}

/** One shape as an SVG chord box. */
export function chordBox(shape) {
  const box = svg('svg', { viewBox: `0 0 ${WIDTH} ${HEIGHT}`, class: 'chord-box', 'aria-hidden': 'true' });
  const x = (string) => LEFT + string * GAP;
  // The middle of the fret space a finger presses, counting the box's first fret as 0.
  const y = (fret) => TOP + (fret - shape.first_fret + 0.5) * FRET;

  // Frets, with the nut drawn thick when the box starts at the first fret.
  for (let line = 0; line <= FRETS; line++) {
    const nut = line === 0 && shape.first_fret === 1;
    box.append(svg('line', {
      x1: x(0), x2: x(5), y1: TOP + line * FRET, y2: TOP + line * FRET,
      class: nut ? 'nut' : 'fret',
    }));
  }
  for (let string = 0; string < 6; string++) {
    box.append(svg('line', { x1: x(string), x2: x(string), y1: TOP, y2: TOP + FRETS * FRET, class: 'string' }));
  }
  if (shape.first_fret > 1) {
    box.append(svg('text', { x: LEFT - 8, y: y(shape.first_fret) + 4, class: 'fret-number' }, `${shape.first_fret}fr`));
  }

  if (shape.barre) {
    const { fret, from, to } = shape.barre;
    box.append(svg('rect', {
      x: x(from) - 7, y: y(fret) - 7, width: x(to) - x(from) + 14, height: 14, rx: 7, class: 'barre',
    }));
  }
  shape.strings.forEach((string, index) => {
    if (string.fret == null) {
      box.append(svg('text', { x: x(index), y: TOP - 8, class: 'string-mark' }, '×'));
      return;
    }
    if (string.fret === 0) {
      box.append(svg('circle', { cx: x(index), cy: TOP - 12, r: 4.5, class: 'open' }));
    } else {
      const onBarre = shape.barre && string.fret === shape.barre.fret && index >= shape.barre.from && index <= shape.barre.to;
      if (!onBarre) box.append(svg('circle', { cx: x(index), cy: y(string.fret), r: 7, class: `dot${string.degree === 'R' ? ' root' : ''}` }));
      if (string.finger && (!onBarre || index === shape.barre.from)) {
        box.append(svg('text', { x: x(index), y: y(string.fret) + 4, class: 'finger' }, String(string.finger)));
      }
    }
    // The note under each string.
    box.append(svg('text', { x: x(index), y: TOP + FRETS * FRET + 15, class: 'string-note' }, string.note || ''));
    box.append(svg('text', { x: x(index), y: TOP + FRETS * FRET + 28, class: 'string-degree' }, string.degree || ''));
  });
  return box;
}

/** What a screen reader says for a shape: "x32010, open position: C on the A string…". */
function spoken(shape, symbol) {
  const names = ['low E', 'A', 'D', 'G', 'B', 'high E'];
  const parts = shape.strings.map((string, index) => {
    if (string.fret == null) return `${names[index]} not played`;
    if (string.fret === 0) return `${names[index]} open, ${string.note}`;
    return `${names[index]} fret ${string.fret}${string.finger ? ` finger ${string.finger}` : ''}, ${string.note}`;
  });
  return `${symbol}, ${shape.label}: ${parts.join('; ')}`;
}

/**
 * Draws a chord's shapes as buttons, the chosen one marked. `onPick(index)` is called when one
 * is clicked.
 */
export function drawShapes(container, chord, chosen, onPick) {
  const shapes = chord ? chord.shapes : [];
  syncList(
    container,
    shapes,
    () => h('button', {
      type: 'button',
      class: 'shape',
      onclick: (event) => onPick(Array.prototype.indexOf.call(container.children, event.currentTarget)),
    }),
    (button, shape, index) => {
      button.replaceChildren(chordBox(shape), h('span', { class: 'shape-label' }, shape.label), h('span', { class: 'shape-diagram' }, shape.diagram));
      button.classList.toggle('selected', index === chosen);
      button.setAttribute('aria-pressed', String(index === chosen));
      button.setAttribute('aria-label', spoken(shape, chord.symbol));
    },
  );
}

/** Draws tab: a list of lines, each the chord names and then the six strings. */
export function drawTab(container, lines) {
  syncList(
    container,
    lines,
    () => h('pre', { class: 'tab-line' }),
    (pre, line) => {
      pre.textContent = line.join('\n');
    },
  );
}
