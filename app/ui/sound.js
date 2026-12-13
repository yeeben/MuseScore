/*
 * A piano sound for the Chords screen, made in the web view with the Web Audio API.
 *
 * This is the piano from mockups/sound.js, kept for now so that chords can be heard. Nothing
 * here is a recording: a note is built from individually decaying, slightly out-of-tune
 * partials plus a hammer thump. It is a stand-in. The design gives playback to the Rust side
 * (muse-audio, with a sampled piano), and this file goes when that arrives.
 *
 *   wake()                          start the audio engine; call from a click or key press
 *   now()                           current audio time in seconds
 *   note(midi, when, seconds, velocity)
 *   chord([midi…], when, seconds, velocity)
 *                                   answers { stop() }, which silences that chord alone
 *   stopAll()                       silence everything already scheduled
 *   click(when, accented)           a metronome click
 *   makeRecording(samples, rate)    a recording ready to play, from 16-bit samples
 *   playRecording(recording, offset, onEnd)
 *                                   play it from a place; answers { startedAt, stop() }
 *
 * `when` is an audio time from now().
 */

const hz = (midi) => 440 * Math.pow(2, (midi - 69) / 12);
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));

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

  return {
    note(midi, when, seconds, velocity, into) {
      const start = Math.max(when, ac.currentTime);
      const length = Math.max(0.06, seconds);
      const force = clamp(velocity == null ? 0.8 : velocity, 0.1, 1);
      piano(midi, start, length, force, into);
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

function live() {
  if (!context) {
    const AudioContextClass = window.AudioContext || window.webkitAudioContext;
    if (!AudioContextClass) return null;
    context = new AudioContextClass();
    engine = Engine(context);
  }
  if (context.state === 'suspended') context.resume();
  return engine;
}

/**
 * Starts the audio engine. A web view only lets sound start from a click or a key press, and
 * the notes of a chord are scheduled a moment later, once Rust has answered. Calling this
 * from the click itself makes sure the engine is already running by then.
 */
export function wake() {
  live();
}

export function now() {
  return live() ? context.currentTime : performance.now() / 1000;
}

export function note(midi, when, seconds, velocity) {
  const e = live();
  if (e) e.note(midi, when, seconds, velocity);
}

/**
 * Plays notes together, rolled very slightly from the bottom, as a hand would. Answers with
 * { stop() }, which silences this chord and nothing else.
 */
export function chord(midis, when, seconds, velocity) {
  const e = live();
  if (!e) return { stop() {} };
  const group = e.group();
  midis.slice().sort((a, b) => a - b).forEach((midi, i) => {
    e.note(midi, when + i * 0.012, seconds, (velocity == null ? 0.7 : velocity) * (i ? 0.92 : 1), group.level);
  });
  return { stop: group.stop };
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
