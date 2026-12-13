/*
 * Instrument sounds for the Muse mockups, made in the browser with the Web Audio API.
 *
 * Nothing here is a recording. A piano note is built from individually decaying, slightly
 * out-of-tune partials plus a hammer thump; a saxophone note is a reed-like source shaped by
 * formant filters, with breath noise, a scooped attack and vibrato that grows on held notes.
 * The real application will use sampled instruments; this is the closest a mockup can get
 * without shipping audio files.
 *
 *   MuseSound.now()                              current audio time in seconds
 *   MuseSound.note(instrument, midi, when, seconds, velocity)
 *   MuseSound.chord(instrument, [midi…], when, seconds, velocity)
 *   MuseSound.click(when, accent)                metronome click
 *   MuseSound.stopAll()                          silence everything already scheduled
 *
 * `instrument` is 'piano' or 'sax'. `when` is an audio time from MuseSound.now().
 */
(function () {
  'use strict';

  const hz = (midi) => 440 * Math.pow(2, (midi - 69) / 12);
  const clamp = (value, low, high) => Math.max(low, Math.min(high, value));

  // Everything that depends on one audio context. Built once for live playback, and
  // again for an offline context when a test renders a note to a buffer.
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

    // Reed-like waveform: every harmonic present, falling off a little slower than 1/n.
    const harmonics = 28;
    const real = new Float32Array(harmonics + 1);
    const imag = new Float32Array(harmonics + 1);
    for (let n = 1; n <= harmonics; n++) imag[n] = (n % 2 ? 1 : 0.8) / Math.pow(n, 0.85);
    const reed = ac.createPeriodicWave(real, imag);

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

    function piano(midi, when, seconds, velocity) {
      const f = hz(midi);
      const out = ac.createGain();
      // The damper falls when the key is released.
      out.gain.setValueAtTime(1, when);
      out.gain.setValueAtTime(1, when + seconds);
      out.gain.setTargetAtTime(0, when + seconds, 0.07);
      out.connect(voiceBus());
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

    function sax(midi, when, seconds, velocity) {
      const f = hz(midi);
      const end = when + seconds + 0.25;
      const osc = ac.createOscillator();
      osc.setPeriodicWave(reed);
      osc.frequency.value = f;
      // The note is scooped into from just below, as a player's embouchure settles.
      osc.detune.setValueAtTime(-38, when);
      osc.detune.linearRampToValueAtTime(0, when + 0.07);

      // Vibrato arrives late and only on notes long enough to carry it.
      const vibrato = ac.createOscillator();
      vibrato.frequency.value = 5.1;
      const depth = ac.createGain();
      depth.gain.setValueAtTime(0, when);
      depth.gain.setValueAtTime(0, when + 0.22);
      depth.gain.linearRampToValueAtTime(seconds > 0.45 ? 16 : 0, when + 0.6);
      vibrato.connect(depth);
      depth.connect(osc.detune);
      vibrato.start(when);
      vibrato.stop(end);

      // Breath: band-limited noise, strongest as the note speaks.
      const breath = noiseSource(when, seconds + 0.2);
      const breathBand = ac.createBiquadFilter();
      breathBand.type = 'bandpass';
      breathBand.frequency.value = 2300;
      breathBand.Q.value = 0.7;
      const breathGain = ac.createGain();
      breathGain.gain.setValueAtTime(0.5 * velocity, when);
      breathGain.gain.setTargetAtTime(0.1 * velocity, when + 0.02, 0.05);
      breath.connect(breathBand);
      breathBand.connect(breathGain);

      // The body of the horn: fixed resonances that do not move with the note.
      const formants = [[620, 2.0, 7], [1350, 2.6, 5], [2500, 3.0, 3]].map((spec) => {
        const peak = ac.createBiquadFilter();
        peak.type = 'peaking';
        peak.frequency.value = spec[0];
        peak.Q.value = spec[1];
        peak.gain.value = spec[2];
        return peak;
      });
      // Blowing harder opens the tone up; it closes again as the note is released.
      const tone = ac.createBiquadFilter();
      tone.type = 'lowpass';
      tone.Q.value = 0.8;
      const open = clamp(f * 5, 1800, 4200) * (0.65 + 0.35 * velocity);
      tone.frequency.setValueAtTime(700, when);
      tone.frequency.exponentialRampToValueAtTime(open, when + 0.06);
      tone.frequency.setValueAtTime(open, when + seconds);
      tone.frequency.setTargetAtTime(600, when + seconds, 0.04);

      const amp = ac.createGain();
      const level = 0.13 * velocity;
      amp.gain.setValueAtTime(0, when);
      amp.gain.linearRampToValueAtTime(level * 1.15, when + 0.035);
      amp.gain.setTargetAtTime(level, when + 0.035, 0.06);
      amp.gain.setValueAtTime(level, when + seconds);
      amp.gain.setTargetAtTime(0, when + seconds, 0.035);

      osc.connect(formants[0]);
      breathGain.connect(formants[0]);
      formants[0].connect(formants[1]);
      formants[1].connect(formants[2]);
      formants[2].connect(tone);
      tone.connect(amp);
      amp.connect(voiceBus());
      osc.start(when);
      osc.stop(end);
    }

    // A woodblock-like tick: two short pitched bursts and a click of noise.
    function click(when, accent) {
      const out = ac.createGain();
      out.gain.setValueAtTime(accent ? 0.5 : 0.32, when);
      out.gain.exponentialRampToValueAtTime(0.0005, when + 0.06);
      out.connect(master);
      [1, 2.4].forEach((ratio, i) => {
        const osc = ac.createOscillator();
        const base = (accent ? 1560 : 1040) * ratio;
        osc.frequency.setValueAtTime(base * 1.08, when);
        osc.frequency.exponentialRampToValueAtTime(base, when + 0.01);
        const gain = ac.createGain();
        gain.gain.value = i ? 0.3 : 1;
        osc.connect(gain);
        gain.connect(out);
        osc.start(when);
        osc.stop(when + 0.07);
      });
      const tick = noiseSource(when, 0.01);
      const tickGain = ac.createGain();
      tickGain.gain.value = 0.25;
      tick.connect(tickGain);
      tickGain.connect(out);
    }

    return {
      note(instrument, midi, when, seconds, velocity) {
        const start = Math.max(when, ac.currentTime);
        const length = Math.max(0.06, seconds);
        const force = clamp(velocity == null ? 0.8 : velocity, 0.1, 1);
        if (instrument === 'sax') sax(midi, start, length, force);
        else piano(midi, start, length, force);
      },
      click(when, accent) {
        click(Math.max(when, ac.currentTime), !!accent);
      },
      stopAll() {
        if (!bus) return;
        const old = bus;
        bus = null;
        old.gain.setTargetAtTime(0, ac.currentTime, 0.02);
        setTimeout(() => old.disconnect(), 400);
      }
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

  window.MuseSound = {
    now() {
      return live() ? context.currentTime : performance.now() / 1000;
    },
    note(instrument, midi, when, seconds, velocity) {
      const e = live();
      if (e) e.note(instrument, midi, when, seconds, velocity);
    },
    // Chords are rolled very slightly from the bottom, as a hand would play them.
    chord(instrument, midis, when, seconds, velocity) {
      const e = live();
      if (!e) return;
      midis.slice().sort((a, b) => a - b).forEach((midi, i) => {
        e.note(instrument, midi, when + i * 0.012, seconds, (velocity == null ? 0.7 : velocity) * (i ? 0.92 : 1));
      });
    },
    click(when, accent) {
      const e = live();
      if (e) e.click(when, accent);
    },
    stopAll() {
      if (engine) engine.stopAll();
    },
    // For tests: render notes without speakers and return the audio buffer.
    render(instrument, midis, seconds) {
      const offline = new OfflineAudioContext(1, Math.ceil(44100 * (seconds + 1)), 44100);
      const e = Engine(offline);
      midis.forEach((midi) => e.note(instrument, midi, 0.05, seconds, 0.8));
      return offline.startRendering();
    }
  };
})();
