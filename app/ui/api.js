/*
 * The bridge to the Rust side of Muse.
 *
 * Every piece of music logic the screens show comes through here: the front end asks, and the
 * commands in app/src-tauri/src/commands.rs answer using the muse-theory crate. Each function
 * returns a promise; when a command fails the promise is rejected with a sentence to show.
 *
 * A chord is passed as { root, quality }: the pitch class of the root (0 for C up to 11 for
 * B) and the quality as printed ('maj7', 'm7♭5', '' for a major triad). A key is passed as
 * the id the key selector was given, for example 'E♭ major'.
 */

const tauri = window.__TAURI__;

/** Whether this page is running inside the Muse window, where the commands exist. */
export const inApp = Boolean(tauri && tauri.core);

function invoke(command, args) {
  if (!inApp) {
    return Promise.reject('This page is the front end of the Muse app and only works inside it. Start it with: cargo run -p muse-app');
  }
  return tauri.core.invoke(command, args);
}

export const theory = {
  /** The keys of the on-screen keyboard for a range, 'middle' or 'full'. */
  keyboard: (range) => invoke('keyboard', { range }),
  /** Keys, roots, qualities, voicings and starting progressions to choose from. */
  chordOptions: (key, chord) => invoke('chord_options', { key, chord }),
  /** The names a set of MIDI notes can take as a chord, best first. */
  identifyChord: (notes, key) => invoke('identify_chord', { notes, key }),
  /** A chord laid out on the keyboard in a voicing, with a hand for each key. */
  buildChord: (chord, voicing, key) => invoke('build_chord', { chord, voicing, key }),
  /** The symbol and roman numeral of each chord in a key. */
  romanNumerals: (key, chords) => invoke('roman_numerals', { key, chords }),
  /** Chords that could come next, with the reason for each. */
  suggestChords: (key, progression) => invoke('suggest_chords', { key, progression }),
};
