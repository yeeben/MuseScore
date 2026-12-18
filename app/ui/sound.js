/*
 * The sound of every screen, played in the web view with the Web Audio API.
 *
 * The piano is a real one: Rust renders each key from a SoundFont of a Kawai upright (see
 * app/src-tauri/src/piano.rs), and this file decodes each key the first time it is wanted,
 * keeps it, and plays it as often as it is asked to, cutting it short with a damper when the
 * note is shorter than the rendered key. The web view does the playing because it owns the
 * clock every screen keeps time by.
 *
 * A key heard for the first time has to come from Rust first. prepare() fetches keys ahead,
 * so that playing never waits; a key asked for before it has arrived is played as soon as it
 * does, a moment late. If the piano cannot be had at all (outside the app, or the SoundFont is
 * missing), a piano made from decaying partials stands in for it.
 *
 * The guitar view plays a real nylon-string guitar the same way: pass { sound: 'guitar' } to
 * note(), chord() and prepare(). Notes outside the guitar's range (E2 to E6) fall back to the
 * piano.
 *
 * The practice band's upright bass and drums are made here from oscillators and noise, as the
 * stand-in piano is.
 *
 *   wake()                          start the audio engine; call from a click or key press
 *   now()                           current audio time in seconds
 *   prepare([midi…], velocity, { sound })
 *                                   fetch these keys now, so that they are ready to play
 *   note(midi, when, seconds, velocity, { sound })
 *   chord([midi…], when, seconds, velocity, { spread, sound })
 *                                   answers { stop() }, which silences that chord alone
 *   band()                          a bar of the practice band: { chord(), bass(), drum(),
 *                                   stop() }, where stop() silences that bar alone
 *   stopAll()                       silence everything already scheduled
 *   click(when, accented)           a metronome click
 *   makeRecording(samples, rate)    a recording ready to play, from 16-bit samples
 *   playRecording(recording, offset, onEnd)
 *                                   play it from a place; answers { startedAt, stop() }
 *
 * `when` is an audio time from now(). A velocity is from 0 to 1.
 */

import { piano as pianoKeys } from './api.js';

const hz = (midi) => 440 * Math.pow(2, (midi - 69) / 12);
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));

/*
 * The notes of the real instruments, decoded, by `${sound}:${midi}:${level}`; while a note
 * is on its way the entry is the promise of it. The piano has a soft and a hard recording of
 * each key, split at MIDI velocity 80, so each note is rendered at most twice, at a soft and
 * a hard level; a velocity between is the nearer one made louder or quieter. They outlive
 * the engine, so an engine that has to be started again does not fetch them twice.
 */
const keys = new Map();

// Everything that depends on one audio context.
function Engine(ac) {
  const master = ac.createGain();
  master.gain.value = 0.9;
  const limiter = ac.createDynamicsCompressor();
  limiter.threshold.value = -12;
  limiter.knee.value = 10;
  limiter.ratio.value = 6;
  limiter.attack.value = 0.003;
  limiter.release.value = 0.2;
  master.connect(limiter);
  limiter.connect(ac.destination);

  // A short, dark room: exponentially decaying noise, darker towards the tail.
  const room = ac.createConvolver();
  const roomSeconds = 1.3;
  const impulse = ac.createBuffer(2, Math.floor(ac.sampleRate * roomSeconds), ac.sampleRate);
  for (let channel = 0; channel < 2; channel++) {
    const data = impulse.getChannelData(channel);
    let smooth = 0;
    for (let i = 0; i < data.length; i++) {
      const progress = i / data.length;
      const mix = 0.25 + 0.6 * progress;
      smooth = smooth * mix + (Math.random() * 2 - 1) * (1 - mix);
      data[i] = smooth * Math.pow(1 - progress, 2.4);
    }
  }
  room.buffer = impulse;
  const roomLevel = ac.createGain();
  roomLevel.gain.value = 0.5;
  room.connect(roomLevel);
  roomLevel.connect(master);

  const noise = ac.createBuffer(1, ac.sampleRate, ac.sampleRate);
  const noiseData = noise.getChannelData(0);
  for (let i = 0; i < noiseData.length; i++) noiseData[i] = Math.random() * 2 - 1;

  // Voices connect to a bus so that stopAll() can cut what is already scheduled.
  let bus = null;
  function voiceBus() {
    if (!bus) {
      bus = ac.createGain();
      bus.connect(master);
      bus.connect(room);
    }
    return bus;
  }

  function noiseSource(when, seconds) {
    const source = ac.createBufferSource();
    source.buffer = noise;
    source.loop = true;
    source.start(when, Math.random() * 0.5);
    source.stop(when + seconds);
    return source;
  }

  const failed = new Set();
  const levelOf = (velocity) => (velocity * 127 <= 80 ? 72 : 104);
  const loudnessOf = (velocity) => clamp((velocity * 127) / levelOf(velocity), 0.5, 1.5);
  /*
   * For each sound: the notes it has, how much its rendered notes are brought up to the
   * stand-in's loudness, and how quickly a note dies once let go (a damper on the piano, the
   * hand on the strings on the guitar).
   */
  const SOUNDS = {
    piano: { low: 21, high: 108, gain: 2.2, release: 0.08 },
    guitar: { low: 40, high: 88, gain: 2.6, release: 0.12 },
  };
  const soundOf = (midi, sound) => {
    const wanted = SOUNDS[sound] ? sound : 'piano';
    const { low, high } = SOUNDS[wanted];
    // A note the guitar does not have is played on the piano.
    return midi >= low && midi <= high && !failed.has(wanted) ? wanted : 'piano';
  };

  function fetchKey(midi, level, sound) {
    const name = `${sound}:${midi}:${level}`;
    const known = keys.get(name);
    if (known) return known instanceof Promise ? known : Promise.resolve(known);
    const coming = pianoKeys
      .note(midi, level, sound === 'piano' ? undefined : sound)
      .then((bytes) => ac.decodeAudioData(bytes))
      .then((buffer) => {
        keys.set(name, buffer);
        return buffer;
      })
      .catch((error) => {
        keys.delete(name);
        failed.add(sound);
        console.warn(`The ${sound} could not be loaded, so a stand-in plays instead:`, error);
        throw error;
      });
    keys.set(name, coming);
    return coming;
  }

  function playKey(buffer, when, seconds, gain, into, sound) {
    const { gain: level, release: fall } = SOUNDS[sound];
    const start = Math.max(when, ac.currentTime);
    const release = when + seconds;
    if (release - start < 0.03) return;
    const source = ac.createBufferSource();
    source.buffer = buffer;
    const out = ac.createGain();
    // The damper falls when the key is released.
    out.gain.setValueAtTime(gain * level, start);
    out.gain.setValueAtTime(gain * level, release);
    out.gain.setTargetAtTime(0, release, fall);
    source.connect(out);
    out.connect(into || voiceBus());
    source.start(start);
    source.stop(release + 0.6);
    source.onended = () => out.disconnect();
  }

  /* A note of a real instrument, or the stand-in if there is none. */
  function key(midi, when, seconds, velocity, gain, into, wanted) {
    const sound = soundOf(midi, wanted);
    if (failed.has(sound) || midi < 21 || midi > 108) {
      piano(midi, when, seconds, velocity * gain, into);
      return;
    }
    const level = levelOf(velocity);
    const loudness = gain * loudnessOf(velocity);
    const known = keys.get(`${sound}:${midi}:${level}`);
    if (known && !(known instanceof Promise)) {
      playKey(known, when, seconds, loudness, into, sound);
      return;
    }
    fetchKey(midi, level, sound).then(
      (buffer) => playKey(buffer, when, seconds, loudness, into, sound),
      () => piano(midi, Math.max(when, ac.currentTime), seconds - Math.max(0, ac.currentTime - when), velocity * gain, into),
    );
  }

  function piano(midi, when, seconds, velocity, into) {
    const f = hz(midi);
    const out = ac.createGain();
    // The damper falls when the key is released.
    out.gain.setValueAtTime(1, when);
    out.gain.setValueAtTime(1, when + seconds);
    out.gain.setTargetAtTime(0, when + seconds, 0.07);
    out.connect(into || voiceBus());
    const end = when + seconds + 0.5;

    // Stiff strings push the upper partials sharp; low strings ring longer.
    const stiffness = 0.00032 * Math.pow(2, (midi - 60) / 14);
    const ring = clamp(3.4 * Math.pow(2, -(midi - 48) / 20), 0.5, 5);
    const level = 0.2 * velocity * clamp(1.15 - (midi - 60) / 90, 0.7, 1.3);
    const brightness = 0.55 + 0.45 * velocity;
    const count = clamp(Math.floor(7000 / f), 2, 10);

    for (let n = 1; n <= count; n++) {
      const partial = n * f * Math.sqrt(1 + stiffness * n * n);
      const amplitude = level * Math.pow(brightness, n - 1) / Math.pow(n, 1.15);
      // Three strings per note, never quite in tune, give the slow shimmer.
      const strings = n <= 3 ? [[0, 0.5], [1.1, 0.3], [-0.8, 0.2]] : [[0, 1]];
      strings.forEach(([cents, share]) => {
        const osc = ac.createOscillator();
        osc.frequency.value = partial;
        osc.detune.value = cents;
        const gain = ac.createGain();
        const peak = amplitude * share;
        gain.gain.setValueAtTime(0, when);
        gain.gain.linearRampToValueAtTime(peak, when + 0.004);
        // A quick first drop, then the long ring.
        gain.gain.setTargetAtTime(peak * 0.45, when + 0.004, 0.09 / n + 0.03);
        gain.gain.setTargetAtTime(0, when + 0.18, ring / (1 + 0.4 * (n - 1)));
        osc.connect(gain);
        gain.connect(out);
        osc.start(when);
        osc.stop(end);
      });
    }

    // Hammer thump: a few milliseconds of filtered noise.
    const thump = noiseSource(when, 0.08);
    const band = ac.createBiquadFilter();
    band.type = 'bandpass';
    band.frequency.value = clamp(f * 2.5, 500, 3500);
    band.Q.value = 0.9;
    const thumpGain = ac.createGain();
    thumpGain.gain.setValueAtTime(0.16 * velocity, when);
    thumpGain.gain.exponentialRampToValueAtTime(0.0005, when + 0.05);
    thump.connect(band);
    band.connect(thumpGain);
    thumpGain.connect(out);
  }

  /* A plucked upright bass: a round fundamental, and a darkening buzz for the string. */
  function bass(midi, when, seconds, velocity, into) {
    const f = hz(midi);
    const start = Math.max(when, ac.currentTime);
    const release = when + seconds;
    if (release - start < 0.03) return;
    const end = release + 0.3;
    const level = 0.17 * velocity;
    const out = ac.createGain();
    out.gain.setValueAtTime(0, start);
    out.gain.linearRampToValueAtTime(level, start + 0.008);
    // The pluck dies away while the note is held, and quickly once it is let go.
    out.gain.setTargetAtTime(level * 0.3, start + 0.008, 0.3);
    out.gain.setTargetAtTime(0, release, 0.04);
    out.connect(into || voiceBus());

    const round = ac.createOscillator();
    round.frequency.value = f;
    const roundLevel = ac.createGain();
    roundLevel.gain.value = 0.85;
    round.connect(roundLevel);
    roundLevel.connect(out);

    const string = ac.createOscillator();
    string.type = 'sawtooth';
    string.frequency.value = f;
    const dark = ac.createBiquadFilter();
    dark.type = 'lowpass';
    dark.Q.value = 0.8;
    dark.frequency.setValueAtTime(clamp(f * 14, 600, 1600), start);
    dark.frequency.setTargetAtTime(clamp(f * 4, 220, 520), start, 0.12);
    const stringLevel = ac.createGain();
    stringLevel.gain.value = 0.45;
    string.connect(dark);
    dark.connect(stringLevel);
    stringLevel.connect(out);
    for (const osc of [round, string]) {
      osc.start(start);
      osc.stop(end);
    }

    // The finger leaving the string.
    const pluck = noiseSource(start, 0.04);
    const band = ac.createBiquadFilter();
    band.type = 'bandpass';
    band.frequency.value = 900;
    const pluckLevel = ac.createGain();
    pluckLevel.gain.setValueAtTime(0.12 * velocity, start);
    pluckLevel.gain.exponentialRampToValueAtTime(0.0005, start + 0.035);
    pluck.connect(band);
    band.connect(pluckLevel);
    pluckLevel.connect(out);
  }

  /* A drum of the kit: kick, snare, hihat or ride. */
  function drum(part, when, velocity, into) {
    const start = Math.max(when, ac.currentTime);
    const out = ac.createGain();
    out.connect(into || voiceBus());
    const decaying = (node, peak, seconds) => {
      const level = ac.createGain();
      level.gain.setValueAtTime(peak * velocity, start);
      level.gain.exponentialRampToValueAtTime(0.0005, start + seconds);
      node.connect(level);
      level.connect(out);
    };
    const filtered = (type, frequency, q, seconds) => {
      const filter = ac.createBiquadFilter();
      filter.type = type;
      filter.frequency.value = frequency;
      filter.Q.value = q;
      noiseSource(start, seconds).connect(filter);
      return filter;
    };
    if (part === 'kick') {
      const thud = ac.createOscillator();
      thud.frequency.setValueAtTime(110, start);
      thud.frequency.exponentialRampToValueAtTime(42, start + 0.12);
      thud.start(start);
      thud.stop(start + 0.35);
      decaying(thud, 0.9, 0.32);
    } else if (part === 'snare') {
      decaying(filtered('highpass', 1500, 0.7, 0.2), 0.9, 0.18);
      const body = ac.createOscillator();
      body.type = 'triangle';
      body.frequency.value = 190;
      body.start(start);
      body.stop(start + 0.1);
      decaying(body, 0.6, 0.08);
    } else if (part === 'hihat') {
      decaying(filtered('highpass', 7500, 0.7, 0.06), 1.2, 0.05);
    } else if (part === 'ride') {
      decaying(filtered('bandpass', 6000, 0.6, 0.9), 0.32, 0.8);
      // The bell of the cymbal: two tones that do not make a chord.
      for (const frequency of [3120, 4570]) {
        const ping = ac.createOscillator();
        ping.type = 'square';
        ping.frequency.value = frequency;
        ping.start(start);
        ping.stop(start + 0.3);
        const thin = ac.createBiquadFilter();
        thin.type = 'highpass';
        thin.frequency.value = 2500;
        ping.connect(thin);
        decaying(thin, 0.025, 0.25);
      }
    }
    setTimeout(() => out.disconnect(), (start - ac.currentTime + 1.5) * 1000);
  }

  return {
    bass(midi, when, seconds, velocity, into) {
      bass(midi, when, Math.max(0.06, seconds), clamp(velocity == null ? 0.8 : velocity, 0.1, 1), into);
    },
    drum(part, when, velocity, into) {
      drum(part, when, clamp(velocity == null ? 0.6 : velocity, 0.05, 1), into);
    },
    note(midi, when, seconds, velocity, into, gain, sound) {
      const start = Math.max(when, ac.currentTime);
      const length = Math.max(0.06, seconds);
      const force = clamp(velocity == null ? 0.8 : velocity, 0.1, 1);
      key(midi, start, length, force, gain == null ? 1 : gain, into, sound);
    },
    prepare(midis, velocity, wanted) {
      const level = levelOf(clamp(velocity == null ? 0.7 : velocity, 0.1, 1));
      for (const midi of new Set(midis)) {
        const sound = soundOf(midi, wanted);
        if (!failed.has(sound) && midi >= 21 && midi <= 108) fetchKey(midi, level, sound).catch(() => {});
      }
    },
    /* A level of its own for some notes, so that they can be silenced together. */
    group() {
      const level = ac.createGain();
      level.connect(voiceBus());
      return {
        level,
        stop() {
          level.gain.setTargetAtTime(0, ac.currentTime, 0.02);
          setTimeout(() => level.disconnect(), 400);
        },
      };
    },
    stopAll() {
      if (!bus) return;
      const old = bus;
      bus = null;
      old.gain.setTargetAtTime(0, ac.currentTime, 0.02);
      setTimeout(() => old.disconnect(), 400);
    },
  };
}

let context = null;
let engine = null;

let unlocked = false;
/** The engine's clock and the wall clock, the last time the two were compared. */
let seen = null;
/** Called when the engine has had to be started again, so that nothing waits on the old one. */
let onRestart = null;
/** A stopped engine is given this long to show its clock moving before it is replaced. */
const STALL_MS = 600;

function build() {
  const AudioContextClass = window.AudioContext || window.webkitAudioContext;
  if (!AudioContextClass) return false;
  // On iOS, WebKit plays web audio as ambient sound, which the ringer switch silences,
  // unless the page asks for playback. Muse is an instrument, so it asks.
  if (navigator.audioSession) navigator.audioSession.type = 'playback';
  context = new AudioContextClass();
  engine = Engine(context);
  unlocked = false;
  seen = null;
  return true;
}

function live() {
  if (!context && !build()) return null;
  // iOS also leaves the engine 'interrupted' after a phone call or a trip to the background.
  if (context.state !== 'running') context.resume().catch(() => {});
  return engine;
}

/**
 * Whether the engine has stopped and will not start again. After the app has been in the
 * background, or another app has taken the sound, iOS can leave the engine silent: stuck
 * 'interrupted', or calling itself 'running' with its clock standing still. Asking it to
 * resume does not always help. The clock is the test: an engine that was started, and whose
 * clock has not moved since it was last looked at, is not going to play.
 */
function stalled() {
  const now = { wall: performance.now(), time: context.currentTime };
  const before = seen;
  seen = now;
  return unlocked && before !== null && now.wall - before.wall > STALL_MS && now.time - before.time < 0.01;
}

/** Replaces a stopped engine with a new one. The decoded notes are kept. */
function restart() {
  const old = context;
  try {
    // Whatever was playing was scheduled on the old engine's clock.
    if (onRestart) onRestart();
    stopAll();
  } catch (error) {
    console.warn('Stopping the old sound engine:', error);
  }
  // Notes still being decoded by the old engine will never arrive.
  for (const [name, key] of keys) if (key instanceof Promise) keys.delete(name);
  context = null;
  engine = null;
  old.close().catch(() => {});
  build();
}

/** The app is on screen again: start the engine's clock, and note where it stood. */
function returned() {
  if (document.visibilityState !== 'visible' || !context) return;
  if (context.state !== 'running') context.resume().catch(() => {});
  seen = { wall: performance.now(), time: context.currentTime };
}

/**
 * iOS lets sound start only from the end of a tap, not the moment a finger lands, and only
 * once something has played: a silent sample, played from the tap, opens the way for the
 * rest. Every tap also checks that the engine is still going, and replaces one that has
 * stopped for good. Elsewhere it costs nothing.
 */
function unlock() {
  if (!live()) return;
  // A new engine made here, from the tap itself, is allowed to start.
  if (stalled()) restart();
  if (!live()) return;
  if (!unlocked) {
    const silence = context.createBufferSource();
    silence.buffer = context.createBuffer(1, 1, context.sampleRate);
    silence.connect(context.destination);
    silence.start(0);
    unlocked = true;
  }
}

/**
 * Starts the audio engine. A web view only lets sound start from a click or a key press, and
 * the notes of a chord are scheduled a moment later, once Rust has answered. Calling this
 * from the click itself makes sure the engine is already running by then.
 */
export function wake() {
  live();
}

/**
 * Listens for the taps that may start sound (on iOS, the end of a tap, or the click after)
 * and for the app coming back on screen. `restarted` is called if the engine has had to be
 * replaced, to stop whatever was playing on the old one.
 */
export function listenForUnlock(restarted) {
  onRestart = restarted || null;
  document.addEventListener('touchend', unlock, true);
  document.addEventListener('click', unlock, true);
  document.addEventListener('visibilitychange', returned);
  window.addEventListener('pageshow', returned);
}

export function now() {
  return live() ? context.currentTime : performance.now() / 1000;
}

/**
 * Fetches the sound of these keys now, at the velocity they will be played at, so that they
 * play on time the first time. Keys already fetched cost nothing.
 */
export function prepare(midis, velocity, options) {
  const e = live();
  if (e) e.prepare(midis, velocity, options && options.sound);
}

export function note(midi, when, seconds, velocity, options) {
  const e = live();
  if (e) e.note(midi, when, seconds, velocity, undefined, undefined, options && options.sound);
}

/**
 * Plays notes together, rolled very slightly from the bottom, as a hand would. Options:
 * `spread`, the seconds between one note and the next, wider for a strum, and `sound`.
 * Answers with { stop() }, which silences this chord and nothing else.
 */
export function chord(midis, when, seconds, velocity, options) {
  const e = live();
  if (!e) return { stop() {} };
  const group = e.group();
  strike(e, group.level, midis, when, seconds, velocity, options);
  return { stop: group.stop };
}

/* Plays a chord into `into`, rolled from the bottom as chord() describes. */
function strike(e, into, midis, when, seconds, velocity, options) {
  const { spread, sound } = options || {};
  // Every note of the chord is struck with the same weight, so that all sound alike; the
  // lowest is a little louder.
  midis.slice().sort((a, b) => a - b).forEach((midi, i) => {
    e.note(midi, when + i * (spread == null ? 0.012 : spread), seconds, velocity == null ? 0.7 : velocity, into, i ? 0.92 : 1, sound);
  });
}

/**
 * A bar of the practice band, whose sounds can be silenced together: `chord(midis, when,
 * seconds, velocity, options)` as chord() takes it, `bass(midi, when, seconds, velocity)`,
 * `drum(part, when, velocity)` for a kick, snare, hihat or ride, and `stop()`.
 */
export function band() {
  const e = live();
  if (!e) return { chord() {}, bass() {}, drum() {}, stop() {} };
  const group = e.group();
  return {
    chord: (midis, when, seconds, velocity, options) => strike(e, group.level, midis, when, seconds, velocity, options),
    bass: (midi, when, seconds, velocity) => e.bass(midi, when, seconds, velocity, group.level),
    drum: (part, when, velocity) => e.drum(part, when, velocity, group.level),
    stop: group.stop,
  };
}

export function stopAll() {
  if (engine) engine.stopAll();
  for (const click of clicks) {
    try {
      click.stop();
    } catch (error) {
      // Already finished.
    }
  }
  clicks.clear();
}

const clicks = new Set();

/** A metronome click at audio time `when`. The first beat of a bar is accented. */
export function click(when, accented) {
  if (!live()) return;
  const start = Math.max(when, context.currentTime);
  const tone = context.createOscillator();
  tone.type = 'triangle';
  tone.frequency.value = accented ? 1760 : 1175;
  const level = context.createGain();
  level.gain.setValueAtTime(0, start);
  level.gain.linearRampToValueAtTime(accented ? 0.5 : 0.32, start + 0.002);
  level.gain.exponentialRampToValueAtTime(0.0005, start + 0.06);
  tone.connect(level);
  level.connect(context.destination);
  tone.start(start);
  tone.stop(start + 0.08);
  clicks.add(tone);
  tone.onended = () => clicks.delete(tone);
}

/**
 * Turns 16-bit samples (one channel) into a sound that playRecording() can play.
 * Returns null if the web view has no audio.
 */
export function makeRecording(samples, sampleRate) {
  if (!live()) return null;
  const buffer = context.createBuffer(1, samples.length, sampleRate);
  const data = buffer.getChannelData(0);
  for (let i = 0; i < samples.length; i++) data[i] = samples[i] / 32768;
  return buffer;
}

/**
 * Plays a recording from `offset` seconds in. Answers with { startedAt, stop() }:
 * `startedAt` is the audio time (as now() gives) at which `offset` is heard, so the place
 * in the recording at any moment is offset + now() - startedAt. `onEnd` is called if the
 * recording runs to its end, not when it is stopped.
 *
 * `options.at` is the audio time to start at, for starting after a count-in.
 * `options.loop`, { start, end } in seconds of the recording, plays that passage round and
 * round without a gap once the playing reaches it.
 */
export function playRecording(buffer, offset, onEnd, options) {
  if (!live() || !buffer) return null;
  const source = context.createBufferSource();
  source.buffer = buffer;
  const level = context.createGain();
  level.gain.value = 0.9;
  source.connect(level);
  level.connect(context.destination);
  const { at, loop } = options || {};
  if (loop && loop.end > loop.start) {
    source.loop = true;
    source.loopStart = loop.start;
    source.loopEnd = loop.end;
  }
  const startedAt = at == null ? context.currentTime + 0.05 : Math.max(at, context.currentTime);
  let stopped = false;
  source.onended = () => {
    if (!stopped && onEnd) onEnd();
  };
  source.start(startedAt, Math.max(0, offset));
  return {
    startedAt,
    stop() {
      stopped = true;
      try {
        source.stop();
      } catch (error) {
        // Already finished.
      }
    },
  };
}
