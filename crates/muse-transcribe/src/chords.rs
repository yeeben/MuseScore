//! The likely chord of each bar of a recording.
//!
//! Nothing here follows individual notes. The chord of a bar is chosen from how the bar's
//! sound is shared between the twelve note names, which is far sturdier than note detection:
//! echo, fast runs and several instruments at once all leave that balance much as it was.
//!
//! 1. **Bars.** [`find_onsets`] marks where the sound grows and the beat tracker of
//!    [`crate::beat`] lays beats through those marks at each tempo they could mean. Which
//!    tempo, and which beat starts the bar, is then settled by the harmony: bars should each
//!    hold one chord, and chords change on bar lines.
//! 2. **Evidence.** Each bar gets a note-name profile from `muse-analysis`, and every chord
//!    in a small vocabulary is scored against it ([`score_chords`]).
//! 3. **Sequence.** The chords are chosen together, not bar by bar: the sequence that fits
//!    the bars best while also moving as the progression rules of `muse-theory` expect.
//!
//! Every bar reports how sure the choice is and what else it could be, because a chord read
//! from a recording is an estimate and, for a single melody line, only a suggestion.

use crate::beat::{likely_beat_lengths, track, Beats, Start, FASTEST_BPM, SLOWEST_BPM};
use crate::rhythm::RhythmSettings;
use muse_analysis::{note_names, onset_strength, NoteNames, Profile, Spectrogram};
use muse_theory::{suggest, Chord, Family, Key, Mode, PitchClass, Quality};

/// The chord qualities a bar can be given. Extensions and alterations are left out: the
/// plainest chord that explains the bar is the useful answer.
pub const QUALITIES: [Quality; 9] = [
    Quality::Major,
    Quality::Minor,
    Quality::Dominant7,
    Quality::Major7,
    Quality::Minor7,
    Quality::HalfDiminished7,
    Quality::Diminished7,
    Quality::Sixth,
    Quality::MinorSixth,
];

/// What is already known. Anything left as `None` is worked out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChordSettings {
    /// The tempo, the beats in a bar and the time of a first beat, as for note detection.
    /// The feel is not used.
    pub rhythm: RhythmSettings,
    /// The key, if known. It spells the chords and favours those that belong to it.
    pub key: Option<Key>,
}

/// Another chord a bar could be.
#[derive(Debug, Clone, PartialEq)]
pub struct Alternative {
    /// The chord.
    pub chord: Chord,
    /// How well it fits the bar; compare with [`BarChord::fit`].
    pub fit: f32,
}

/// One bar and its chord.
#[derive(Debug, Clone, PartialEq)]
pub struct BarChord {
    /// The bar's number, from 1.
    pub bar: usize,
    /// When the bar starts and ends in the recording, in seconds.
    pub start: f64,
    /// See `start`.
    pub end: f64,
    /// The chord chosen, or `None` for a bar with too little sound to tell.
    pub chord: Option<Chord>,
    /// How well the chosen chord fits the bar on its own, from about 0 to a little over 1.
    pub fit: f32,
    /// How far the choice stands clear of the best chord that is a different harmony, from 0
    /// (a toss-up, or chosen only because of the bars around it) to 1 (nothing else comes
    /// close). Chords on the same root, and chords made of the same notes as Dm7 and F6 are,
    /// are not counted as rivals: they are listed in `alternatives` all the same.
    pub confidence: f32,
    /// The next best chords for this bar, best first.
    pub alternatives: Vec<Alternative>,
}

/// The chords of a recording, bar by bar.
#[derive(Debug, Clone, PartialEq)]
pub struct ChordChart {
    /// The tempo, in beats a minute.
    pub tempo_bpm: f64,
    /// Another tempo that fits nearly as well, usually half or double.
    pub other_tempo_bpm: Option<f64>,
    /// Beats in a bar.
    pub beats_per_bar: u32,
    /// The key the chords are spelled in.
    pub key: Key,
    /// Whether the key was worked out rather than given.
    pub key_worked_out: bool,
    /// Whether the place of the bar line was worked out rather than given.
    pub bar_line_worked_out: bool,
    /// The bars in order.
    pub bars: Vec<BarChord>,
}

impl ChordChart {
    /// The chords in order, with `None` where a bar has none.
    pub fn chords(&self) -> Vec<Option<Chord>> {
        self.bars.iter().map(|bar| bar.chord).collect()
    }
}

/// Finds the bars of a recording and the likely chord of each.
///
/// Returns `None` if no beat can be found: the recording is silent, or the tempo is not
/// given and there are fewer than eight moments where anything starts.
pub fn find_chords(spectrogram: &Spectrogram, settings: &ChordSettings) -> Option<ChordChart> {
    let names = note_names(spectrogram);
    let onsets = find_onsets(&onset_strength(spectrogram), spectrogram.hop_seconds);
    chords_from(&names, &onsets, settings)
}

/// Fewer onsets than this say too little to find a tempo from.
const FEWEST_ONSETS: usize = 8;
/// Tempos within [`COMFORTABLE_WITHIN`] octaves of this one are all equally welcome.
const COMFORTABLE_BPM: f64 = 110.0;
const COMFORTABLE_WITHIN: f64 = 0.6;
/// How much a tempo outside that range costs, for each octave beyond it, squared.
const TEMPO_LEANING: f32 = 0.4;

/// One way of dividing the recording into bars, and how well it suits the harmony.
struct Layout {
    score: f32,
    tempo_bpm: f64,
    bars: Vec<(f64, f64)>,
}

/// The same from note names and onsets that are already worked out.
///
/// The onsets say where beats could be, but not which of several tempos is the music's, nor
/// which beat starts the bar. Both are settled by the harmony: every likely tempo and every
/// place for the bar line is tried, and the one kept is the one whose bars each hold one
/// chord and whose bar lines fall where the chord changes. So the bar
/// found is the stretch a chord lasts: a tune whose every chord lasts two bars is read at
/// half its tempo, and its chart is no worse for it.
pub fn chords_from(
    names: &NoteNames,
    onsets: &[Onset],
    settings: &ChordSettings,
) -> Option<ChordChart> {
    let starts: Vec<Start> = onsets
        .iter()
        .map(|onset| Start {
            time: onset.time,
            weight: onset.strength.clamp(0.05, 1.0).sqrt(),
        })
        .collect();
    let first = onsets.first()?.time;
    let last = onsets.last()?.time;
    let beats_per_bar = settings.rhythm.beats_per_bar.clamp(1, 12);
    let per_bar = f64::from(beats_per_bar);

    let known_tempo = settings
        .rhythm
        .tempo_bpm
        .filter(|bpm| (SLOWEST_BPM..=FASTEST_BPM).contains(bpm));
    // A tempo cannot be found from a handful of onsets, but a given one can be laid
    // through them.
    if onsets.is_empty() || (known_tempo.is_none() && onsets.len() < FEWEST_ONSETS) {
        return None;
    }
    let lengths = match known_tempo {
        Some(bpm) => vec![60.0 / bpm],
        None => likely_beat_lengths(&starts),
    };

    let mut layouts: Vec<Layout> = Vec::new();
    for length in lengths {
        let margin = (per_bar + 1.0) * length;
        let beats = track(&starts, length, first - margin, last + margin);
        let tempo_bpm = beats.tempo_bpm();
        let sound = (beats.position(first), beats.position(last));
        let octaves = (tempo_bpm / COMFORTABLE_BPM).log2().abs();
        let beyond = (octaves - COMFORTABLE_WITHIN).max(0.0) as f32;
        let leaning = TEMPO_LEANING * beyond * beyond;

        // Where in the beats a bar starts. If it is given, that settles it. If not, every
        // half beat is tried, because the beat itself can be found half a beat out.
        let offsets: Vec<f64> = match settings.rhythm.downbeat {
            Some(time) => vec![beats.position(time).rem_euclid(per_bar)],
            None => (0..beats_per_bar * 2)
                .map(|half| f64::from(half) * 0.5)
                .collect(),
        };
        let best = offsets
            .into_iter()
            .map(|offset| {
                let bars = bars_of(&beats, per_bar, offset, sound);
                Layout {
                    score: suits_harmony(names, &bars, per_bar) - leaning,
                    tempo_bpm,
                    bars,
                }
            })
            .max_by(|a, b| a.score.total_cmp(&b.score));
        layouts.extend(best);
    }
    layouts.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut layouts = layouts.into_iter();
    let chosen = layouts.next()?;
    // The best of the rest that is about half or double the chosen tempo.
    let other_tempo_bpm = layouts.map(|layout| layout.tempo_bpm).find(|other| {
        let octaves = (other / chosen.tempo_bpm).log2().abs();
        (octaves - 1.0).abs() < 0.08
    });

    let profiles: Vec<Profile> = chosen
        .bars
        .iter()
        .map(|&bar| bar_profile(names, bar, per_bar))
        .collect();
    let (key, chords) = choose_chords(&profiles, settings.key);

    Some(ChordChart {
        tempo_bpm: chosen.tempo_bpm,
        other_tempo_bpm,
        beats_per_bar,
        key,
        key_worked_out: settings.key.is_none(),
        bar_line_worked_out: settings.rhythm.downbeat.is_none(),
        bars: chosen
            .bars
            .iter()
            .zip(chords)
            .enumerate()
            .map(|(index, (&(start, end), choice))| BarChord {
                bar: index + 1,
                start,
                end,
                chord: choice.chord,
                fit: choice.fit,
                confidence: choice.confidence,
                alternatives: choice.alternatives,
            })
            .collect(),
    })
}

/// How much more the bass counts on the first beat of a bar than on the others. A bass
/// line walks through the chord and beyond it, but it mostly starts each bar on the root.
const OPENING_BASS: f32 = 3.0;

/// The note names of one bar, with the bass of its first beat counted extra.
fn bar_profile(names: &NoteNames, (start, end): (f64, f64), per_bar: f64) -> Profile {
    let mut profile = names.profile(start, end);
    let opening = names.profile(start, start + (end - start) / per_bar);
    for name in 0..12 {
        profile.bass[name] += OPENING_BASS * opening.bass[name];
    }
    profile
}

/// How alike two sets of note-name strengths are, from 0 to 1, or `None` if either is silent.
fn likeness(one: &[f32; 12], other: &[f32; 12]) -> Option<f32> {
    let length = |profile: &[f32; 12]| profile.iter().map(|x| x * x).sum::<f32>().sqrt();
    let lengths = length(one) * length(other);
    (lengths > 0.0).then(|| one.iter().zip(other).map(|(a, b)| a * b).sum::<f32>() / lengths)
}

/// How well a set of bars suits the harmony. Three things are added, each from 0 to about 1:
///
/// - how well the best chord fits each bar, since a bar cut across a chord change fits none;
/// - how alike the two halves of each bar are, since a bar should hold one chord;
/// - how unlike the beat after each bar line is to the beat before it, since chords change
///   on bar lines.
///
/// Bars that are twice too short do well on the first two and badly on the third, because
/// every other bar line has no change. Bars twice too long do badly on the first two.
fn suits_harmony(names: &NoteNames, bars: &[(f64, f64)], per_bar: f64) -> f32 {
    let (mut fit, mut alike, mut weight) = (0.0f32, 0.0f32, 0.0f32);
    let (mut change, mut lines) = (0.0f32, 0usize);
    for (index, &(start, end)) in bars.iter().enumerate() {
        let profile = bar_profile(names, (start, end), per_bar);
        let sum: f32 = profile.upper.iter().sum();
        let middle = (start + end) / 2.0;
        let halves = likeness(
            &names.profile(start, middle).upper,
            &names.profile(middle, end).upper,
        );
        fit += sum * score_chords(&profile).into_iter().fold(0.0, f32::max);
        alike += sum * halves.unwrap_or(0.0);
        weight += sum;

        let beat = (end - start) / per_bar;
        if index > 0 {
            let across = likeness(
                &names.profile(start - beat, start).upper,
                &names.profile(start, start + beat).upper,
            );
            if let Some(across) = across {
                change += 1.0 - across;
                lines += 1;
            }
        }
    }
    if weight <= 0.0 {
        return 0.0;
    }
    (fit + alike) / weight + change / lines.max(1) as f32
}

/// A sound this far before a bar line, in beats, is taken as early for that bar rather than
/// as the end of the bar before.
const EARLY_BEATS: f64 = 0.25;

/// The bars as start and end times, given that a bar starts `offset` beats into `beats`.
/// The first bar is the one the first sound falls in and the last the one the last sound
/// falls in; `sound` is where those two are, in beats.
fn bars_of(beats: &Beats, per_bar: f64, offset: f64, sound: (f64, f64)) -> Vec<(f64, f64)> {
    let bar_of = |position: f64| ((position + EARLY_BEATS - offset) / per_bar).floor() as i64;
    (bar_of(sound.0)..=bar_of(sound.1).min(bar_of(sound.0) + 4_000))
        .map(|bar| {
            let start = offset + bar as f64 * per_bar;
            (
                beats.time_at(start).max(0.0),
                beats.time_at(start + per_bar).max(0.0),
            )
        })
        .collect()
}

/// A peak in the onset strength counts as an onset if it reaches this share of a strong one.
const ONSET_FROM: f32 = 0.2;
/// Two onsets are never closer than this, in seconds.
const ONSETS_APART: f64 = 0.06;

/// A moment where the sound grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Onset {
    /// When, in seconds.
    pub time: f64,
    /// How strongly, beside a strong onset in the same recording: 1 or more for a strong one.
    pub strength: f32,
}

/// The moments where the sound grows: the peaks of an onset-strength curve.
///
/// `strength` has one value for each `hop_seconds`, as `muse_analysis::onset_strength` gives.
pub fn find_onsets(strength: &[f32], hop_seconds: f64) -> Vec<Onset> {
    if strength.len() < 3 {
        return Vec::new();
    }
    // A little smoothing, so that one attack is one peak.
    let smooth: Vec<f32> = (0..strength.len())
        .map(|index| {
            let before = strength[index.saturating_sub(1)];
            let after = strength[(index + 1).min(strength.len() - 1)];
            0.25 * before + 0.5 * strength[index] + 0.25 * after
        })
        .collect();
    let reach = ((ONSETS_APART / hop_seconds).round() as usize).max(1);
    let peaks: Vec<usize> = (0..smooth.len())
        .filter(|&index| {
            let from = index.saturating_sub(reach);
            let to = (index + reach + 1).min(smooth.len());
            smooth[index] > 0.0
                && smooth[from..index]
                    .iter()
                    .all(|&other| other < smooth[index])
                && smooth[index + 1..to]
                    .iter()
                    .all(|&other| other <= smooth[index])
        })
        .collect();
    if peaks.is_empty() {
        return Vec::new();
    }
    // "A strong one" is the peak a tenth of the way down from the strongest, so that one
    // freak attack does not set the bar for all the others.
    let mut heights: Vec<f32> = peaks.iter().map(|&index| smooth[index]).collect();
    heights.sort_by(|a, b| b.total_cmp(a));
    let strong = heights[heights.len() / 10];
    peaks
        .into_iter()
        .filter(|&index| smooth[index] >= ONSET_FROM * strong)
        .map(|index| Onset {
            time: index as f64 * hop_seconds,
            strength: smooth[index] / strong,
        })
        .collect()
}

/// How much the root, the fifth and the other tones of a chord count when it is compared
/// with a bar. The fifth says least about which chord it is.
const ROOT_WEIGHT: f32 = 1.0;
const FIFTH_WEIGHT: f32 = 0.8;
const TONE_WEIGHT: f32 = 1.0;
/// How much a bass note on the chord's root adds to its fit.
const BASS_ON_ROOT: f32 = 0.3;
/// The style is jazz, where the everyday chords are the sevenths: between two chords that fit
/// about equally, a dominant, major or minor seventh is named before a triad or a sixth.
const SEVENTH_LEANING: f32 = 0.02;
/// The power the time a note name sounded is raised to before chords are compared with it.
const DURATION_POWER: f32 = 0.5;
/// A bar quieter than this share of the typical bar has no chord.
const SILENT_BELOW: f32 = 0.08;

/// The chords a bar is compared with: every root with every quality in [`QUALITIES`].
/// Chord `index` has root `index / QUALITIES.len()` (as semitones above C) and quality
/// `QUALITIES[index % QUALITIES.len()]`.
pub const CHORD_COUNT: usize = 12 * QUALITIES.len();

fn root_of(index: usize) -> usize {
    index / QUALITIES.len()
}

fn quality_of(index: usize) -> Quality {
    QUALITIES[index % QUALITIES.len()]
}

/// The semitones above the root of each tone of a quality.
fn tones_of(quality: Quality) -> Vec<usize> {
    Chord::new(PitchClass::new(0).flat_name(), quality)
        .pitch_classes()
        .into_iter()
        .map(|pitch_class| pitch_class.value() as usize)
        .collect()
}

/// How well each chord fits a bar: one score for each of the [`CHORD_COUNT`] chords.
///
/// A chord fits when the bar's sound lies on its tones and nowhere else (the cosine of the
/// angle between the bar's note-name profile and the chord's), and better still when the
/// bass plays its root. A silent bar scores 0 for everything.
pub fn score_chords(profile: &Profile) -> Vec<f32> {
    // How long a note name sounded counts for less than that it sounded: a seventh touched
    // once in a bar is still the chord's seventh.
    let upper = profile
        .upper
        .map(|value| value.max(0.0).powf(DURATION_POWER));
    let length = upper.iter().map(|value| value * value).sum::<f32>().sqrt();
    if length <= 0.0 {
        return vec![0.0; CHORD_COUNT];
    }
    let bass_total: f32 = profile.bass.iter().sum();
    // A bass that is barely there is not evidence.
    let bass_counts = bass_total > 0.15 * profile.upper.iter().sum::<f32>();

    let mut scores = Vec::with_capacity(CHORD_COUNT);
    for (root, quality) in (0..12).flat_map(|root| QUALITIES.map(|quality| (root, quality))) {
        let mut along = 0.0f32;
        let mut template = 0.0f32;
        for tone in tones_of(quality) {
            let weight = match tone {
                0 => ROOT_WEIGHT,
                7 => FIFTH_WEIGHT,
                _ => TONE_WEIGHT,
            };
            along += weight * upper[(root + tone) % 12];
            template += weight * weight;
        }
        let mut score = along / (length * template.sqrt());
        if bass_counts {
            score += BASS_ON_ROOT * profile.bass[root] / bass_total;
        }
        if matches!(
            quality,
            Quality::Dominant7 | Quality::Major7 | Quality::Minor7
        ) {
            score += SEVENTH_LEANING;
        }
        scores.push(score);
    }
    scores
}

/// How well each note fits a major and a minor key, starting from the tonic (Krumhansl and
/// Kessler's measurements).
const MAJOR_KEY: [f32; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR_KEY: [f32; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// The twelve major keys and then the twelve minor ones, each tonic from C upwards.
fn all_keys() -> Vec<Key> {
    let tonic = |semitones: i32| PitchClass::new(semitones).flat_name();
    (0..12)
        .map(|semitones| Key::major(tonic(semitones)).simplest())
        .chain((0..12).map(|semitones| Key::minor(tonic(semitones)).simplest()))
        .collect()
}

/// How close the recording's balance of notes is to each key's usual one, from -1 to 1, in
/// the order of [`all_keys`]. Every bar counts the same, however loud.
fn key_balance(profiles: &[Profile]) -> Vec<f32> {
    let mut total = [0.0f32; 12];
    for profile in profiles {
        let sum: f32 = profile.upper.iter().sum();
        if sum > 0.0 {
            for (total, value) in total.iter_mut().zip(profile.upper) {
                *total += value / sum;
            }
        }
    }
    let correlation = |shape: &[f32; 12], tonic: usize| -> f32 {
        let mean_a = total.iter().sum::<f32>() / 12.0;
        let mean_b = shape.iter().sum::<f32>() / 12.0;
        let (mut both, mut a, mut b) = (0.0f32, 0.0f32, 0.0f32);
        for step in 0..12 {
            let x = total[(tonic + step) % 12] - mean_a;
            let y = shape[step] - mean_b;
            both += x * y;
            a += x * x;
            b += y * y;
        }
        if a <= 0.0 {
            0.0
        } else {
            both / (a * b).sqrt()
        }
    };
    (0..12)
        .map(|tonic| correlation(&MAJOR_KEY, tonic))
        .chain((0..12).map(|tonic| correlation(&MINOR_KEY, tonic)))
        .collect()
}

/// The key whose usual balance of notes is closest to the recording's. A recording with no
/// sound is given C major.
///
/// This is the plain estimate from the notes alone. [`find_chords`] goes further and asks in
/// which key the chords it finds make the most sense.
pub fn estimate_key(profiles: &[Profile]) -> Key {
    let balance = key_balance(profiles);
    let best = (0..balance.len())
        .max_by(|&a, &b| balance[a].total_cmp(&balance[b]).then(b.cmp(&a)))
        .unwrap_or(0);
    all_keys()[best]
}

/// How much weight a bar's fit has beside the pull of the bars around it.
const FIT_WEIGHT: f32 = 20.0;
/// What staying on the same chord for another bar is worth.
const STAY: f32 = 0.5;
/// What moving to another chord of the same kind on the same root is worth: C to C6.
const STAY_IN_KIND: f32 = 0.35;
/// What the best move the progression rules know from a chord is worth. Lesser moves are
/// worth less, down to nothing.
const EXPECTED_MOVE: f32 = 0.6;
/// What a chord made only of notes of the key is worth.
const IN_KEY: f32 = 0.25;
/// What being the home chord of the key is worth: B♭, B♭6 or B♭maj7 in B♭ major. It is the
/// commonest chord of most tunes, and a melody over it has the notes of Gm7 and Dm7 too.
const HOME: f32 = 0.5;
/// How many alternatives a bar reports.
const ALTERNATIVES: usize = 3;

/// What was chosen for one bar.
struct Choice {
    chord: Option<Chord>,
    fit: f32,
    confidence: f32,
    alternatives: Vec<Alternative>,
}

/// Whether two chords are near enough the same harmony: on the same root, or with every note
/// of one in the other, as Dm7 and F6 have, and C and Am7.
fn alike(one: usize, other: usize) -> bool {
    let notes = |index: usize| -> u16 {
        tones_of(quality_of(index))
            .into_iter()
            .fold(0, |notes, tone| notes | 1 << ((root_of(index) + tone) % 12))
    };
    let (a, b) = (notes(one), notes(other));
    root_of(one) == root_of(other) || a & b == a || a & b == b
}

/// The chord at `index`, spelled for the key.
fn chord_at(index: usize, key: &Key) -> Chord {
    let root = key.spell(PitchClass::new(root_of(index) as i32));
    Chord::new(root, quality_of(index))
}

/// What moving from each chord to each other chord is worth, from the progression rules.
/// The rules name one chord of a kind, such as Gm7; the others of that kind on the same
/// root, here Gm and Gm6, are worth the same.
fn moves(key: &Key) -> Vec<Vec<f32>> {
    let kind = |index: usize| -> (usize, Family) { (root_of(index), quality_of(index).family()) };
    (0..CHORD_COUNT)
        .map(|from| {
            let mut worth = vec![0.0f32; CHORD_COUNT];
            let suggestions = suggest(key, &[chord_at(from, key)]);
            let count = suggestions.len().max(1) as f32;
            for (rank, suggestion) in suggestions.iter().enumerate() {
                let value = EXPECTED_MOVE * (1.0 - rank as f32 / count);
                let suggested = (
                    usize::from(suggestion.chord.root().pitch_class().value()),
                    suggestion.chord.quality().family(),
                );
                for (to, worth) in worth.iter_mut().enumerate() {
                    if kind(to) == suggested {
                        *worth = worth.max(value);
                    }
                }
            }
            for (to, worth) in worth.iter_mut().enumerate() {
                if to == from {
                    *worth = STAY;
                } else if kind(to) == kind(from) {
                    *worth = worth.max(STAY_IN_KIND);
                }
            }
            worth
        })
        .collect()
}

/// How much the key's usual balance of notes counts beside the chords when the key is
/// chosen, for each bar.
const KEY_BALANCE: f32 = 0.3;

/// Chooses a chord for every bar, and the key if it is not given.
///
/// The chords are the sequence that fits the bars best and moves most as the progression
/// rules expect: a shortest-path search over the bars (Viterbi). The key is the one in which
/// that best sequence scores highest, which is to say the key in which the chords make the
/// most sense, with the balance of notes ([`estimate_key`]) to settle close calls.
fn choose_chords(profiles: &[Profile], key: Option<Key>) -> (Key, Vec<Choice>) {
    let mut levels: Vec<f32> = profiles.iter().map(Profile::level).collect();
    levels.sort_by(f32::total_cmp);
    let typical = levels.get(levels.len() / 2).copied().unwrap_or(0.0);
    let sounding: Vec<bool> = profiles
        .iter()
        .map(|profile| typical > 0.0 && profile.level() >= SILENT_BELOW * typical)
        .collect();
    let fits: Vec<Vec<f32>> = profiles.iter().map(score_chords).collect();

    // The key is chosen without the home chord's own preference: with it, whichever chord
    // came up most would make itself the key.
    let key = key.unwrap_or_else(|| {
        let balance = key_balance(profiles);
        let bars = sounding.iter().filter(|&&sounding| sounding).count() as f32;
        let mut best: Option<(f32, Key)> = None;
        for (index, key) in all_keys().into_iter().enumerate() {
            let (total, _) = best_sequence(&fits, &sounding, &key, false);
            let total = total + KEY_BALANCE * bars * balance[index];
            if best.as_ref().is_none_or(|(most, _)| total > *most) {
                best = Some((total, key));
            }
        }
        best.expect("there are 24 keys").1
    });
    let (_, chosen) = best_sequence(&fits, &sounding, &key, true);

    let choices = (0..profiles.len())
        .map(|bar| {
            if !sounding[bar] {
                return Choice {
                    chord: None,
                    fit: 0.0,
                    confidence: 0.0,
                    alternatives: Vec::new(),
                };
            }
            let fit = fits[bar][chosen[bar]];
            let mut others: Vec<usize> = (0..CHORD_COUNT)
                .filter(|&chord| chord != chosen[bar])
                .collect();
            others.sort_by(|&a, &b| fits[bar][b].total_cmp(&fits[bar][a]));
            // The rival is the best chord that is a different harmony. F6 will always run
            // Dm7 close, having the same notes, and says nothing about how sure the bar is.
            let runner_up = others
                .iter()
                .find(|&&chord| !alike(chord, chosen[bar]))
                .map_or(0.0, |&chord| fits[bar][chord]);
            Choice {
                chord: Some(chord_at(chosen[bar], &key)),
                fit,
                // A lead of a tenth over the next chord is as clear as it gets.
                confidence: ((fit - runner_up) / 0.1).clamp(0.0, 1.0),
                alternatives: others
                    .into_iter()
                    .take(ALTERNATIVES)
                    .map(|chord| Alternative {
                        chord: chord_at(chord, &key),
                        fit: fits[bar][chord],
                    })
                    .collect(),
            }
        })
        .collect();
    (key, choices)
}

/// The best sequence of chords in one key, as an index for each bar, and its total score.
fn best_sequence(
    fits: &[Vec<f32>],
    sounding: &[bool],
    key: &Key,
    home_counts: bool,
) -> (f32, Vec<usize>) {
    let in_key: Vec<f32> = (0..CHORD_COUNT)
        .map(|index| {
            let belongs = chord_at(index, key)
                .pitch_classes()
                .into_iter()
                .all(|pitch_class| key.contains(pitch_class));
            let home = root_of(index) == usize::from(key.tonic().pitch_class().value())
                && quality_of(index).family()
                    == match key.mode() {
                        Mode::Major => Family::Major,
                        Mode::Minor => Family::Minor,
                    };
            let mut worth = if belongs { IN_KEY } else { 0.0 };
            if home && home_counts {
                worth += HOME;
            }
            worth
        })
        .collect();
    let moves = moves(key);

    // best[bar][chord]: the best total for a sequence ending on this chord at this bar.
    let mut best: Vec<Vec<f32>> = Vec::with_capacity(fits.len());
    let mut came_from: Vec<Vec<usize>> = Vec::with_capacity(fits.len());
    for bar in 0..fits.len() {
        let here: Vec<f32> = (0..CHORD_COUNT)
            .map(|chord| {
                if sounding[bar] {
                    FIT_WEIGHT * fits[bar][chord] + in_key[chord]
                } else {
                    0.0
                }
            })
            .collect();
        // A silent bar breaks the chain: what follows it starts afresh.
        if bar == 0 || !sounding[bar] || !sounding[bar - 1] {
            best.push(here);
            came_from.push(vec![usize::MAX; CHORD_COUNT]);
            continue;
        }
        let before = &best[bar - 1];
        let mut totals = vec![0.0f32; CHORD_COUNT];
        let mut from = vec![0usize; CHORD_COUNT];
        for chord in 0..CHORD_COUNT {
            let (source, total) = (0..CHORD_COUNT)
                .map(|previous| (previous, before[previous] + moves[previous][chord]))
                .fold(
                    (0, f32::MIN),
                    |kept, next| if next.1 > kept.1 { next } else { kept },
                );
            totals[chord] = total + here[chord];
            from[chord] = source;
        }
        best.push(totals);
        came_from.push(from);
    }

    // Walk back from the end, starting afresh wherever the chain was broken.
    let mut chosen = vec![0usize; fits.len()];
    let mut total = 0.0f32;
    let mut next: Option<usize> = None;
    for bar in (0..fits.len()).rev() {
        let chord = match next {
            Some(chord) => chord,
            None => {
                let chord = (0..CHORD_COUNT)
                    .max_by(|&a, &b| best[bar][a].total_cmp(&best[bar][b]))
                    .unwrap_or(0);
                total += best[bar][chord];
                chord
            }
        };
        chosen[bar] = chord;
        next = match came_from[bar][chord] {
            usize::MAX => None,
            previous => Some(previous),
        };
    }
    (total, chosen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{chord_recording, Playing};
    use muse_analysis::{pitch_spectrogram, SpectrogramSettings};

    /// A profile with the given note names sounding equally, and an optional bass note.
    fn profile_of(names: &[usize], bass: Option<usize>) -> Profile {
        let mut profile = Profile {
            upper: [0.0; 12],
            bass: [0.0; 12],
            columns: 100,
        };
        for &name in names {
            profile.upper[name] = 100.0;
        }
        if let Some(name) = bass {
            profile.bass[name] = 200.0;
        }
        profile
    }

    /// The place in the vocabulary of a chord given by its symbol.
    fn index_of(symbol: &str) -> usize {
        let chord: Chord = symbol.parse().unwrap();
        let quality = QUALITIES
            .iter()
            .position(|&quality| quality == chord.quality())
            .unwrap();
        usize::from(chord.root().pitch_class().value()) * QUALITIES.len() + quality
    }

    fn best_chord(profile: &Profile) -> String {
        let scores = score_chords(profile);
        let best = (0..CHORD_COUNT)
            .max_by(|&a, &b| scores[a].total_cmp(&scores[b]))
            .unwrap();
        chord_at(best, &"C".parse().unwrap()).to_string()
    }

    fn symbols(chart: &ChordChart) -> Vec<String> {
        chart
            .bars
            .iter()
            .map(|bar| {
                bar.chord
                    .as_ref()
                    .map_or("N.C.".to_string(), Chord::to_string)
            })
            .collect()
    }

    fn chart_of(chords: &[&str], playing: Playing, settings: &ChordSettings) -> ChordChart {
        let recording = chord_recording(chords, 120.0, playing);
        let spectrogram = pitch_spectrogram(
            &recording.sound,
            recording.sample_rate,
            &SpectrogramSettings::default(),
        );
        find_chords(&spectrogram, settings).expect("a chart")
    }

    /// How many bars have the right root, and how many the right chord.
    fn agreement(chart: &ChordChart, chords: &[&str]) -> (usize, usize) {
        let mut roots = 0;
        let mut whole = 0;
        for (bar, expected) in chart.bars.iter().zip(chords) {
            let expected: Chord = expected.parse().unwrap();
            if let Some(found) = &bar.chord {
                if found.root().pitch_class() == expected.root().pitch_class() {
                    roots += 1;
                    if found.quality() == expected.quality() {
                        whole += 1;
                    }
                }
            }
        }
        (roots, whole)
    }

    #[test]
    fn a_bar_of_chord_tones_is_that_chord() {
        assert_eq!(best_chord(&profile_of(&[0, 4, 7], None)), "C");
        assert_eq!(best_chord(&profile_of(&[9, 0, 4], None)), "Am");
        assert_eq!(best_chord(&profile_of(&[7, 11, 2, 5], None)), "G7");
        assert_eq!(best_chord(&profile_of(&[0, 4, 7, 11], Some(0))), "Cmaj7");
        assert_eq!(best_chord(&profile_of(&[11, 2, 5, 9], Some(11))), "Bm7♭5");
        // Silence fits nothing.
        assert!(score_chords(&profile_of(&[], None))
            .iter()
            .all(|&score| score == 0.0));
    }

    #[test]
    fn the_bass_settles_chords_that_share_their_notes() {
        // A, C, E and G are both Am7 and C6.
        assert_eq!(best_chord(&profile_of(&[9, 0, 4, 7], Some(9))), "Am7");
        assert_eq!(best_chord(&profile_of(&[9, 0, 4, 7], Some(0))), "C6");
        // D, F, A♭ and C are both Dm7♭5 and Fm6.
        assert_eq!(best_chord(&profile_of(&[2, 5, 8, 0], Some(2))), "Dm7♭5");
        assert_eq!(best_chord(&profile_of(&[2, 5, 8, 0], Some(5))), "Fm6");
    }

    #[test]
    fn the_key_is_read_from_the_bars() {
        // I, IV, V and vi of E♭ major.
        let bars = [
            profile_of(&[3, 7, 10], None),
            profile_of(&[8, 0, 3], None),
            profile_of(&[10, 2, 5], None),
            profile_of(&[0, 3, 7], None),
            profile_of(&[3, 7, 10], None),
        ];
        assert_eq!(estimate_key(&bars).to_string(), "E♭ major");
        assert_eq!(estimate_key(&[]).to_string(), "C major");
    }

    #[test]
    fn the_rules_settle_a_bar_that_could_be_two_chords() {
        // A, C, E and G with no bass are Am7 and C6 alike. Between Cmaj7 and Dm7 the
        // progression rules decide, and the other reading is offered first.
        let key: Key = "C".parse().unwrap();
        let bars = [
            profile_of(&[0, 4, 7, 11], Some(0)),
            profile_of(&[9, 0, 4, 7], None),
            profile_of(&[2, 5, 9, 0], Some(2)),
            profile_of(&[7, 11, 2, 5], Some(7)),
        ];
        let (_, chosen) = choose_chords(&bars, Some(key));
        let names: Vec<String> = chosen
            .iter()
            .map(|choice| choice.chord.as_ref().unwrap().to_string())
            .collect();
        assert_eq!(names, ["Cmaj7", "Am7", "Dm7", "G7"]);
        assert_eq!(chosen[1].alternatives[0].chord.to_string(), "C6");
        assert_eq!(chosen[1].alternatives.len(), 3);
    }

    #[test]
    fn confidence_is_the_lead_over_a_different_harmony() {
        let key: Key = "C".parse().unwrap();
        let bars = [
            // The notes of one chord. Its twin with the same notes, C6, is no rival.
            profile_of(&[9, 0, 4, 7], None),
            // The notes of C and of Dm together: neither stands clear of the other.
            profile_of(&[0, 4, 7, 2, 5, 9], None),
        ];
        let (_, chosen) = choose_chords(&bars, Some(key));
        assert!(chosen[0].confidence > 0.8, "{}", chosen[0].confidence);
        assert!(chosen[1].confidence < 0.3, "{}", chosen[1].confidence);
        assert!(alike(index_of("Dm7"), index_of("F6")));
        assert!(alike(index_of("C"), index_of("Am7")));
        assert!(alike(index_of("G7"), index_of("Gm7")));
        assert!(!alike(index_of("Dm7"), index_of("G7")));
    }

    #[test]
    fn the_home_chord_is_preferred_and_the_key_is_found_from_the_chords() {
        // B♭, D, F and G with no bass are B♭6 and Gm7 alike; in B♭ major it is home.
        let home = profile_of(&[10, 2, 5, 7], None);
        let bars = [
            profile_of(&[3, 7, 10, 2], Some(3)),
            home,
            profile_of(&[0, 3, 7, 10], Some(0)),
            profile_of(&[5, 9, 0, 3], Some(5)),
            home,
        ];
        let (key, chosen) = choose_chords(&bars, None);
        assert_eq!(key.to_string(), "B♭ major");
        let names: Vec<String> = chosen
            .iter()
            .map(|choice| choice.chord.as_ref().unwrap().to_string())
            .collect();
        assert_eq!(names, ["E♭maj7", "B♭6", "Cm7", "F7", "B♭6"]);
    }

    #[test]
    fn a_silent_bar_has_no_chord() {
        let key: Key = "C".parse().unwrap();
        let mut quiet = profile_of(&[0, 4, 7], None);
        quiet.upper.iter_mut().for_each(|value| *value *= 0.01);
        let bars = [
            profile_of(&[0, 4, 7], None),
            quiet,
            profile_of(&[5, 9, 0], None),
        ];
        let (_, chosen) = choose_chords(&bars, Some(key));
        assert!(chosen[0].chord.is_some());
        assert!(chosen[1].chord.is_none());
        assert!(chosen[2].chord.is_some());
    }

    #[test]
    fn onsets_are_the_peaks_that_stand_out() {
        let mut strength = vec![0.0f32; 300];
        for (index, height) in [(50, 10.0), (100, 8.0), (150, 9.0), (153, 4.0), (200, 0.5)] {
            strength[index] = height;
        }
        let onsets = find_onsets(&strength, 0.01);
        // The bump right after a peak is the same attack; the tiny one is nothing.
        let times: Vec<f64> = onsets.iter().map(|onset| onset.time).collect();
        assert_eq!(times, vec![0.5, 1.0, 1.5]);
        assert!(onsets[0].strength > onsets[1].strength);
        assert!(find_onsets(&[], 0.01).is_empty());
        assert!(find_onsets(&[0.0; 50], 0.01).is_empty());
    }

    #[test]
    fn bars_run_from_the_first_sound_to_the_last() {
        let beats = Beats {
            times: (0..12).map(|beat| 1.0 + 0.5 * f64::from(beat)).collect(),
        };
        // Sound from the first beat to the eleventh: three bars of four.
        let whole = bars_of(&beats, 4.0, 0.0, (0.0, 10.0));
        assert_eq!(whole, vec![(1.0, 3.0), (3.0, 5.0), (5.0, 7.0)]);
        // With the bar line two and a half beats in, the sound before it is a pickup bar.
        let shifted = bars_of(&beats, 4.0, 2.5, (0.0, 10.0));
        assert_eq!(shifted, vec![(0.25, 2.25), (2.25, 4.25), (4.25, 6.25)]);
        // A note just ahead of the bar line belongs to the bar it leads into.
        let early = bars_of(&beats, 4.0, 0.0, (3.9, 4.5));
        assert_eq!(early, vec![(3.0, 5.0)]);
    }

    /// The chart on one line a bar, for a failing test.
    fn listing(chart: &ChordChart) -> String {
        let mut text = format!("{:.1} bpm, {}, bars:\n", chart.tempo_bpm, chart.key);
        for bar in &chart.bars {
            let others: Vec<String> = bar
                .alternatives
                .iter()
                .map(|other| format!("{} {:.2}", other.chord, other.fit))
                .collect();
            text += &format!(
                "  {:>2} {:6.2}-{:6.2}  {:<7} fit {:.2} sure {:.2}  or {}\n",
                bar.bar,
                bar.start,
                bar.end,
                bar.chord
                    .as_ref()
                    .map_or("N.C.".to_string(), Chord::to_string),
                bar.fit,
                bar.confidence,
                others.join(", ")
            );
        }
        text
    }

    const TUNE: [&str; 8] = ["Dm7", "G7", "Cmaj7", "Am7", "Dm7", "G7", "Cmaj7", "Cmaj7"];

    #[test]
    fn a_band_playing_the_changes_is_read_bar_for_bar() {
        let recording = chord_recording(&TUNE, 120.0, Playing::Band);
        let settings = ChordSettings {
            rhythm: RhythmSettings {
                downbeat: Some(recording.first_beat),
                ..RhythmSettings::default()
            },
            ..ChordSettings::default()
        };
        let chart = chart_of(&TUNE, Playing::Band, &settings);
        assert!((chart.tempo_bpm - 120.0).abs() < 2.0, "{}", chart.tempo_bpm);
        assert_eq!(chart.beats_per_bar, 4);
        assert_eq!(chart.key.to_string(), "C major");
        assert_eq!(symbols(&chart), TUNE, "{}", listing(&chart));
        assert!((chart.bars[0].start - recording.first_beat).abs() < 0.05);
        assert!((chart.bars[1].start - chart.bars[0].end).abs() < 1e-9);
    }

    #[test]
    fn the_bar_line_is_found_from_the_harmony() {
        // Nothing is given: the tempo, the bar line and the key are all worked out.
        let chart = chart_of(&TUNE, Playing::Band, &ChordSettings::default());
        assert!(chart.bar_line_worked_out && chart.key_worked_out);
        let recording = chord_recording(&TUNE, 120.0, Playing::Band);
        let bar = chart
            .bars
            .iter()
            .find(|bar| (bar.start - recording.first_beat).abs() < 0.08);
        assert!(
            bar.is_some(),
            "no bar starts at {}: {}",
            recording.first_beat,
            listing(&chart)
        );
        let (roots, whole) = agreement(
            &ChordChart {
                bars: chart.bars[bar.unwrap().bar - 1..].to_vec(),
                ..chart.clone()
            },
            &TUNE,
        );
        assert!(
            roots >= 7 && whole >= 6,
            "{roots} roots, {whole} chords: {}",
            listing(&chart)
        );
    }

    #[test]
    fn a_single_line_running_the_chords_gives_their_roots() {
        let recording = chord_recording(&TUNE, 120.0, Playing::Line);
        let settings = ChordSettings {
            rhythm: RhythmSettings {
                tempo_bpm: Some(120.0),
                downbeat: Some(recording.first_beat),
                ..RhythmSettings::default()
            },
            ..ChordSettings::default()
        };
        let chart = chart_of(&TUNE, Playing::Line, &settings);
        let (roots, whole) = agreement(&chart, &TUNE);
        assert!(
            roots >= 7 && whole >= 6,
            "{roots} roots, {whole} chords: {}",
            listing(&chart)
        );
    }

    /// Progressions for measuring, each with its key and a tempo.
    const TUNES: [(&str, f64, &[&str]); 6] = [
        ("C major", 120.0, &TUNE),
        (
            "G minor",
            140.0,
            &["Cm7", "F7", "Bbmaj7", "Ebmaj7", "Am7b5", "D7", "Gm6", "Gm6"],
        ),
        (
            "F major",
            100.0,
            &[
                "F7", "Bb7", "F7", "F7", "Bb7", "Bb7", "F7", "D7", "Gm7", "C7", "F7", "C7",
            ],
        ),
        (
            "B♭ major",
            160.0,
            &["Bbmaj7", "Gm7", "Cm7", "F7", "Dm7", "G7", "Cm7", "F7"],
        ),
        (
            "C minor",
            90.0,
            &[
                "Dm7b5", "G7", "Cm6", "Cm6", "Fm7", "Bb7", "Ebmaj7", "Abmaj7",
            ],
        ),
        (
            "E♭ major",
            180.0,
            &["Ebmaj7", "Cm7", "Fm7", "Bb7", "Gm7", "C7", "Fm7", "Bb7"],
        ),
    ];

    /// Prints how each progression is read with nothing given. Not a pass-or-fail test:
    /// `cargo test -p muse-transcribe measure_chords -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn measure_chords() {
        for playing in [Playing::Band, Playing::Line] {
            for (key, tempo, chords) in TUNES {
                let recording = chord_recording(chords, tempo, playing);
                let spectrogram = pitch_spectrogram(
                    &recording.sound,
                    recording.sample_rate,
                    &SpectrogramSettings::default(),
                );
                let Some(chart) = find_chords(&spectrogram, &ChordSettings::default()) else {
                    println!("{playing:?} {key} at {tempo}: no chart");
                    continue;
                };
                // Line the chart up with the tune by its nearest bar line.
                let first = chart
                    .bars
                    .iter()
                    .min_by(|a, b| {
                        (a.start - recording.first_beat)
                            .abs()
                            .total_cmp(&(b.start - recording.first_beat).abs())
                    })
                    .unwrap();
                let lined_up = ChordChart {
                    bars: chart.bars[first.bar - 1..].to_vec(),
                    ..chart.clone()
                };
                let (roots, whole) = agreement(&lined_up, chords);
                println!(
                    "{playing:?} {key} at {tempo}: read as {} at {:.0}, bar line {:+.2} s, \
                     {roots}/{} roots, {whole}/{} chords\n    {}",
                    chart.key,
                    chart.tempo_bpm,
                    first.start - recording.first_beat,
                    chords.len(),
                    chords.len(),
                    symbols(&chart).join(" | ")
                );
            }
        }
    }

    #[test]
    fn silence_has_no_chart() {
        let spectrogram = pitch_spectrogram(
            &vec![0.0f32; 44_100],
            22_050,
            &SpectrogramSettings::default(),
        );
        assert!(find_chords(&spectrogram, &ChordSettings::default()).is_none());
    }
}
