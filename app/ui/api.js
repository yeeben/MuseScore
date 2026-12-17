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

/** Where Muse is running: 'ios', 'android' or 'desktop'. Outside the app, 'desktop'. */
export const platform = () => (inApp ? invoke('platform') : Promise.resolve('desktop'));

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
  /**
   * Every chord of a progression laid out on the keyboard, each in its own voicing: a list of
   * { chord, voicing }, answered in the same order as buildChord answers one chord.
   */
  voiceProgression: (key, chords) => invoke('voice_progression', { key, chords }),
  /** Chords that could come next, with the reason for each. */
  suggestChords: (key, progression) => invoke('suggest_chords', { key, progression }),
  /**
   * What the practice band plays: for each chord, versions of its bar, each a list of
   * { part, beat, beats, midi, velocity }. `next[i]` is the index of the chord after chord i.
   */
  backing: (key, chords, next, beatsPerBar, style) => invoke('backing', { key, chords, next, beatsPerBar, style }),
  /**
   * Guitar shapes for the chord on show (or null) and for each chord of the progression, and
   * the progression as tab.
   */
  guitarChords: (key, current, progression) => invoke('guitar_chords', { key, current, progression }),
};

/*
 * The Transcribe screen. One recording is open at a time, and Rust keeps it: these calls
 * act on whichever was opened last. Corrections answer with the whole transcription as it
 * now stands.
 */
export const transcribe = {
  /** Shows the file dialog. Answers with the chosen path, or null if it was cancelled. */
  chooseRecording: () => invoke('choose_recording'),
  /**
   * Fetches the sound of a YouTube video as an MP3 with yt-dlp, and answers with its path for
   * openRecording. Rejected with what to do if yt-dlp is missing or the link is not a video.
   */
  fetchYoutube: (link) => invoke('fetch_youtube', { link }),
  /** Opens an MP3. Answers with its name, length and sample rate. */
  openRecording: (path) => invoke('open_recording', { path }),
  /** Finds the notes and the beat. */
  findNotes: () => invoke('find_notes'),
  /** Computes the spectrogram and answers with its shape and the notes of its rows. */
  makeSpectrogram: () => invoke('make_spectrogram'),
  /** The spectrogram's cells: an ArrayBuffer, column after column, lowest row first. */
  spectrogramCells: () => invoke('spectrogram_cells'),
  /** The sound: an ArrayBuffer of 16-bit samples, one channel. */
  recordingAudio: (speed) => invoke('recording_audio', { speed: speed || 1 }),
  /** Corrects the notes, for example { kind: 'delete', id: 3 }. */
  editNotes: (change) => invoke('edit_notes', { change }),
  /** Corrects the beat, for example { kind: 'tempo', bpm: 132 }. */
  adjustGrid: (change) => invoke('adjust_grid', { change }),
};

/*
 * The Score screen: the chords of the open recording, a bar at a time. Rust keeps the chart
 * with the recording and works it out the first time it is asked for, which takes a few
 * seconds for a long recording.
 */
export const chart = {
  /**
   * The chord chart written for an instrument ('concert', 'alto', 'tenor', 'bflat' or
   * 'baritone').
   */
  chordChart: (instrument) => invoke('chord_chart', { instrument }),
  /**
   * Says something about the chart and answers with it worked out again, for example
   * { kind: 'key', key: 'E♭ major' }, { kind: 'tempo', bpm: 63 },
   * { kind: 'move_bar_line', beats: 1 }, { kind: 'beats_per_bar', beats: 3 } or
   * { kind: 'work_out' }.
   */
  adjust: (change, instrument) => invoke('adjust_chart', { change, instrument }),
  /** Shows the save dialog for 'musicxml' or 'text'. Answers with a path or null. */
  choosePath: (kind) => invoke('choose_chart_path', { kind }),
  /** Saves the chart to a file and answers with a sentence saying so. */
  export: (kind, instrument, path) => invoke('export_chart', { kind, instrument, path }),
  /** Opens the system's print dialog, which also saves a PDF. */
  print: () => invoke('print_score'),
};

/*
 * The Melody screen: the notes that go well with each chord of a progression, written for an
 * instrument.
 */
export const melody = {
  /**
   * For a progression in a key (concert pitch) and an instrument id such as 'alto': each
   * chord's scale and why, and its twelve notes sorted, with the keys to light. When `loops`
   * is true the last chord leads back to the first.
   */
  choices: (key, chords, loops, instrument) => invoke('melody_choices', { key, chords, loops, instrument }),
};

/*
 * The piano every screen plays, and the guitar of the guitar view. Rust renders one note at a
 * time from a SoundFont of the real instrument; sound.js decodes each note once and keeps it.
 */
export const piano = {
  /**
   * The sound of one note struck at a MIDI velocity (1 to 127), as the bytes of a WAV file:
   * the piano's, or the guitar's when `sound` is 'guitar'.
   */
  note: (midi, velocity, sound) => invoke('piano_note', { midi, velocity, sound }),
};
