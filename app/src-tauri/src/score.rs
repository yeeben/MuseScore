//! The corrected transcription as a lead sheet.
//!
//! No screen shows this any more: the Score screen now shows the chord chart of the
//! recording ([`crate::chart`]), which borrows this module's instruments and keys. The lead
//! sheet's commands are still answered.
//!
//! Nothing is kept here. Each time the screen asks, the lead sheet is engraved again from the
//! notes and the beat as the Transcribe screen last left them ([`crate::transcribe::Session`]),
//! so the two screens can never disagree. The score itself is built and written out by
//! `muse-score`; this module chooses its settings, describes it for the screen, and writes
//! the files it can be saved as.
//!
//! The score is held at sounding pitch and written for whichever instrument reads it.
//! Playback and the keyboard always use the sounding notes.
//!
//! The lead sheet has no chord symbols; the chords of a recording are in the chart.

use crate::transcribe::{Session, TranscribeError};
use muse_score::{MelodyNote, Score, ScoreSettings, TICKS_PER_BEAT};
use muse_theory::{Instrument, Key};
use muse_transcribe::{Feel, Rhythm};
use serde::Serialize;
use std::fmt;
use std::path::Path;

/// The General MIDI program of an alto saxophone, counting from 0.
const ALTO_SAX_PROGRAM: u8 = 65;

/// Why a lead sheet could not be made or saved.
#[derive(Debug, Clone, PartialEq)]
pub enum ScoreError {
    /// The recording is not open or its notes are not found.
    Transcription(TranscribeError),
    /// The notes have no beat, so they cannot be written in bars.
    NoBeat,
    /// A name the screen sent is not one this module knows.
    BadValue(String),
    /// The file could not be written.
    NotSaved(String),
}

impl fmt::Display for ScoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScoreError::Transcription(error) => error.fmt(f),
            ScoreError::NoBeat => f.write_str(
                "No beat was found in the notes, so they cannot be written in bars. \
                 A lead sheet needs at least eight notes.",
            ),
            ScoreError::BadValue(what) => f.write_str(what),
            ScoreError::NotSaved(why) => write!(f, "The file could not be saved: {why}"),
        }
    }
}

impl std::error::Error for ScoreError {}

impl From<TranscribeError> for ScoreError {
    fn from(error: TranscribeError) -> ScoreError {
        ScoreError::Transcription(error)
    }
}

/// An instrument the score can be written for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstrumentChoice {
    /// The name the commands take, for example `alto`.
    pub id: String,
    /// The label for its button, for example `Alto sax (E♭)`.
    pub label: String,
}

/// A key the score can be written in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyChoice {
    /// The sounding key as the commands take it, for example `E♭ major`.
    pub id: String,
    /// The same key as the chosen instrument reads it, for example `C major`.
    pub label: String,
}

/// One note of the tune, for playing and for following on the keyboard.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SheetNote {
    /// Where it is written, in beats from the start of bar 1.
    pub beat: f64,
    /// Where it is played, in beats from the start of bar 1. This differs from `beat` only
    /// for swung offbeats, which are written evenly and played late.
    pub plays_at: f64,
    /// How long it is played for, in beats.
    pub plays_for: f64,
    /// The MIDI number of the note that sounds.
    pub midi: u8,
    /// The name of the note that sounds, for example `B♭4`.
    pub sounds: String,
    /// The name of the note as the chosen instrument reads it.
    pub written: String,
}

/// A lead sheet, described for the screen.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LeadSheet {
    /// The title printed at the top.
    pub title: String,
    /// The chosen instrument's `id`.
    pub instrument: String,
    /// Who the page is written for, for example `alto saxophone (E♭)`.
    pub written_for: String,
    /// The instruments to choose from.
    pub instruments: Vec<InstrumentChoice>,
    /// The key as written for the instrument, for example `C major`.
    pub key: String,
    /// The key that sounds, for example `E♭ major`.
    pub sounding_key: String,
    /// Whether the key was worked out from the notes rather than chosen.
    pub key_worked_out: bool,
    /// The keys to choose from, labelled as the instrument reads them.
    pub keys: Vec<KeyChoice>,
    /// Beats a minute.
    pub tempo_bpm: f64,
    /// Whether the eighth notes are swung.
    pub swing: bool,
    /// Beats in a bar.
    pub beats_per_bar: u32,
    /// How many bars there are.
    pub bars: usize,
    /// The tune, in order.
    pub notes: Vec<SheetNote>,
    /// The score as MusicXML, written for the instrument. This is what the engraver draws.
    pub musicxml: String,
}

/// The instruments of the selector with their button labels.
pub(crate) const INSTRUMENTS: [(Instrument, &str, &str); 5] = [
    (Instrument::Concert, "concert", "Concert pitch"),
    (Instrument::AltoSax, "alto", "Alto sax (E♭)"),
    (Instrument::TenorSax, "tenor", "Tenor sax (B♭)"),
    (Instrument::BFlat, "bflat", "Trumpet, clarinet (B♭)"),
    (Instrument::BaritoneSax, "baritone", "Baritone sax (E♭)"),
];

pub(crate) fn instrument_named(id: &str) -> Result<Instrument, ScoreError> {
    INSTRUMENTS
        .iter()
        .find(|(_, name, _)| *name == id)
        .map(|(instrument, _, _)| *instrument)
        .ok_or_else(|| ScoreError::BadValue(format!("'{id}' is not an instrument Muse writes for")))
}

pub(crate) fn instrument_id(instrument: Instrument) -> &'static str {
    INSTRUMENTS
        .iter()
        .find(|(candidate, _, _)| *candidate == instrument)
        .map_or("concert", |(_, id, _)| id)
}

pub(crate) fn key_named(key: Option<&str>) -> Result<Option<Key>, ScoreError> {
    match key {
        None => Ok(None),
        Some(text) if text.trim().is_empty() => Ok(None),
        Some(text) => text
            .parse::<Key>()
            .map(Some)
            .map_err(|error| ScoreError::BadValue(error.to_string())),
    }
}

/// The sounding keys on offer: the twelve major keys and their relative minors, each under
/// its simplest name.
pub(crate) fn sounding_keys() -> Vec<Key> {
    let majors = (0..12).map(|semitones| {
        Key::major(muse_theory::PitchClass::new(semitones).flat_name()).simplest()
    });
    majors
        .clone()
        .chain(majors.map(|key| key.relative().simplest()))
        .collect()
}

/// The tune and its beat as the score takes them.
fn engrave(session: &Session, key: Option<Key>) -> Result<(Score, Rhythm), ScoreError> {
    if !session.is_analysed() {
        return Err(TranscribeError::NotAnalysed.into());
    }
    let notes = session.counted_notes();
    let rhythm = session.rhythm().ok_or(ScoreError::NoBeat)?;
    let melody: Vec<MelodyNote> = notes
        .iter()
        .zip(&rhythm.placed)
        .map(|(note, placed)| MelodyNote {
            tick: placed.tick,
            ticks: placed.ticks,
            pitch: note.pitch,
        })
        .collect();
    let settings = ScoreSettings {
        title: session.title(),
        tempo_bpm: rhythm.tempo_bpm.round(),
        beats_per_bar: rhythm.beats_per_bar,
        swing: rhythm.feel == Feel::Swing,
        key,
    };
    Ok((Score::from_melody(&melody, &settings), rhythm))
}

/// Where a written tick is played, in beats. Straight time plays what is written. Swing
/// stretches the first half of each beat and squeezes the second, so the offbeat eighth
/// falls where the player put it.
fn played_beat(tick: u32, rhythm: &Rhythm) -> f64 {
    if rhythm.feel != Feel::Swing {
        return f64::from(tick) / f64::from(TICKS_PER_BEAT);
    }
    let beat = f64::from(tick / TICKS_PER_BEAT);
    let within = f64::from(tick % TICKS_PER_BEAT) / f64::from(TICKS_PER_BEAT);
    let offbeat = rhythm.offbeat.clamp(0.5, 0.8);
    let warped = if within <= 0.5 {
        within * 2.0 * offbeat
    } else {
        offbeat + (within - 0.5) * 2.0 * (1.0 - offbeat)
    };
    beat + warped
}

/// The lead sheet of the open transcription, written for an instrument.
///
/// `instrument` is one of `concert`, `alto`, `tenor`, `bflat` and `baritone`. `key` is the
/// sounding key, for example `E♭ major`; without it the key is worked out from the notes.
pub fn lead_sheet(
    session: &Session,
    instrument: &str,
    key: Option<&str>,
) -> Result<LeadSheet, ScoreError> {
    let instrument = instrument_named(instrument)?;
    let chosen_key = key_named(key)?;
    let (score, rhythm) = engrave(session, chosen_key)?;

    let notes = score
        .melody()
        .iter()
        .map(|note| {
            let starts = played_beat(note.tick, &rhythm);
            let ends = played_beat(note.tick + note.ticks, &rhythm);
            SheetNote {
                beat: f64::from(note.tick) / f64::from(TICKS_PER_BEAT),
                plays_at: starts,
                plays_for: ends - starts,
                midi: note.pitch.midi(),
                sounds: note.pitch.to_string(),
                written: instrument
                    .written_pitch(note.pitch)
                    .map_or_else(|| "–".to_string(), |written| written.to_string()),
            }
        })
        .collect();

    Ok(LeadSheet {
        title: score.title().to_string(),
        instrument: instrument_id(instrument).to_string(),
        written_for: instrument.to_string(),
        instruments: INSTRUMENTS
            .iter()
            .map(|(_, id, label)| InstrumentChoice {
                id: id.to_string(),
                label: label.to_string(),
            })
            .collect(),
        key: instrument.written_key(score.key()).to_string(),
        sounding_key: score.key().to_string(),
        key_worked_out: chosen_key.is_none(),
        keys: sounding_keys()
            .iter()
            .map(|key| KeyChoice {
                id: key.to_string(),
                label: instrument.written_key(key).to_string(),
            })
            .collect(),
        tempo_bpm: score.tempo_bpm(),
        swing: score.swing(),
        beats_per_bar: score.beats_per_bar(),
        bars: score.bar_count(),
        notes,
        musicxml: score.to_musicxml(instrument),
    })
}

/// The file name to suggest when saving: the title with the ending for `kind`, which is
/// `musicxml` or `midi`.
pub fn export_name(session: &Session, kind: &str) -> Result<String, ScoreError> {
    let ending = ending_of(kind)?;
    Ok(format!("{}.{ending}", file_title(session, "Lead sheet")))
}

/// The recording's title as the start of a file name: without the characters a file name
/// cannot hold, and `fallback` if nothing is left.
pub(crate) fn file_title(session: &Session, fallback: &str) -> String {
    let title: String = session
        .title()
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' => '-',
            other => other,
        })
        .collect();
    let title = title.trim();
    if title.is_empty() {
        fallback.to_string()
    } else {
        title.to_string()
    }
}

fn ending_of(kind: &str) -> Result<&'static str, ScoreError> {
    match kind {
        "musicxml" => Ok("musicxml"),
        "midi" => Ok("mid"),
        other => Err(ScoreError::BadValue(format!(
            "'{other}' is not a kind of file Muse saves a score as"
        ))),
    }
}

/// The bytes of the score as a file of the given kind. MusicXML is written for the
/// instrument; MIDI always holds the notes that sound.
pub fn export_bytes(
    session: &Session,
    kind: &str,
    instrument: &str,
    key: Option<&str>,
) -> Result<Vec<u8>, ScoreError> {
    ending_of(kind)?;
    let instrument = instrument_named(instrument)?;
    let (score, _) = engrave(session, key_named(key)?)?;
    Ok(match kind {
        "midi" => score.to_midi(ALTO_SAX_PROGRAM),
        _ => score.to_musicxml(instrument).into_bytes(),
    })
}

/// Saves the score to `path` and answers with a sentence saying so.
pub fn export(
    session: &Session,
    kind: &str,
    instrument: &str,
    key: Option<&str>,
    path: &Path,
) -> Result<String, ScoreError> {
    let bytes = export_bytes(session, kind, instrument, key)?;
    std::fs::write(path, bytes).map_err(|error| ScoreError::NotSaved(error.to_string()))?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("the file");
    Ok(format!("Saved {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::{GridChange, NoteChange};
    use muse_audio::Recording;
    use muse_transcribe::testing::{jazz_phrase, render, SaxLike};

    /// The 39-note swung test phrase, opened and analysed.
    fn phrase_session() -> Session {
        let phrase = jazz_phrase();
        let seconds = phrase.last().map_or(1.0, |note| note.start + note.seconds) + 1.0;
        let samples = render(&phrase, seconds, &SaxLike::lifelike(44_100));
        let mut session = Session::from_recording(
            "Test phrase.mp3".to_string(),
            Recording {
                sample_rate: 44_100,
                samples,
                channels: 1,
            },
        );
        session.find_notes();
        session
    }

    #[test]
    fn the_phrase_becomes_a_lead_sheet_for_the_alto() {
        let session = phrase_session();
        let sheet = lead_sheet(&session, "alto", None).unwrap();
        assert_eq!(sheet.title, "Test phrase");
        assert_eq!(sheet.written_for, "alto saxophone (E♭)");
        assert_eq!(sheet.instruments.len(), 5);
        assert_eq!(sheet.notes.len(), 39);
        assert_eq!(sheet.beats_per_bar, 4);
        assert!(sheet.swing);
        assert!(sheet.key_worked_out);
        assert_eq!(sheet.keys.len(), 24);
        assert!(
            (sheet.tempo_bpm - 140.0).abs() <= 1.0,
            "{}",
            sheet.tempo_bpm
        );
        assert!(sheet.musicxml.contains("<score-partwise"));
        assert!(sheet
            .musicxml
            .contains("<work-title>Test phrase</work-title>"));

        // The alto reads a major sixth above what sounds.
        let concert = lead_sheet(&session, "concert", None).unwrap();
        assert_eq!(concert.sounding_key, sheet.sounding_key);
        assert_eq!(concert.key, concert.sounding_key);
        assert_ne!(sheet.key, sheet.sounding_key);
        assert_eq!(sheet.notes[0].midi, concert.notes[0].midi);
        assert_eq!(concert.notes[0].written, concert.notes[0].sounds);
        assert_ne!(sheet.notes[0].written, sheet.notes[0].sounds);
        assert_ne!(sheet.musicxml, concert.musicxml);
    }

    #[test]
    fn swung_offbeats_are_written_evenly_and_played_late() {
        let session = phrase_session();
        let sheet = lead_sheet(&session, "concert", None).unwrap();
        let offbeats: Vec<&SheetNote> = sheet
            .notes
            .iter()
            .filter(|note| (note.beat.fract() - 0.5).abs() < 1e-9)
            .collect();
        assert!(offbeats.len() >= 8, "{} offbeats", offbeats.len());
        for note in &offbeats {
            let late = note.plays_at - note.beat;
            assert!((0.08..=0.3).contains(&late), "played {late} of a beat late");
        }
        // Notes on the beat are played where they are written, and none overlaps the next.
        for pair in sheet.notes.windows(2) {
            if pair[0].beat.fract() == 0.0 {
                assert_eq!(pair[0].plays_at, pair[0].beat);
            }
            assert!(pair[0].plays_at + pair[0].plays_for <= pair[1].plays_at + 1e-9);
        }

        // Played straight, everything is where it is written.
        let mut straight = session;
        straight
            .adjust_grid(&GridChange::Feel {
                feel: "straight".to_string(),
            })
            .unwrap();
        let sheet = lead_sheet(&straight, "concert", None).unwrap();
        assert!(!sheet.swing);
        assert!(sheet.notes.iter().all(|note| note.plays_at == note.beat));
    }

    #[test]
    fn the_key_can_be_chosen() {
        let session = phrase_session();
        let sheet = lead_sheet(&session, "alto", Some("F major")).unwrap();
        assert_eq!(sheet.sounding_key, "F major");
        assert_eq!(sheet.key, "D major");
        assert!(!sheet.key_worked_out);
        assert!(sheet.musicxml.contains("<fifths>2</fifths>"));
        // The choices are labelled as the alto reads them.
        let choice = sheet.keys.iter().find(|key| key.id == "F major").unwrap();
        assert_eq!(choice.label, "D major");

        let error = lead_sheet(&session, "alto", Some("H major")).unwrap_err();
        assert!(matches!(error, ScoreError::BadValue(_)), "{error:?}");
        let error = lead_sheet(&session, "kazoo", None).unwrap_err();
        assert_eq!(
            error.to_string(),
            "'kazoo' is not an instrument Muse writes for"
        );
    }

    #[test]
    fn corrections_reach_the_score() {
        let mut session = phrase_session();
        let before = lead_sheet(&session, "concert", None).unwrap();
        let first = session.view().notes[0].id;
        session
            .edit_notes(&NoteChange::Pitch {
                id: first,
                semitones: 2,
            })
            .unwrap();
        let after = lead_sheet(&session, "concert", None).unwrap();
        assert_eq!(after.notes[0].midi, before.notes[0].midi + 2);
        assert_eq!(after.notes.len(), before.notes.len());
    }

    #[test]
    fn a_score_needs_notes_and_a_beat() {
        let silence = Session::from_recording(
            "Silence.mp3".to_string(),
            Recording {
                sample_rate: 44_100,
                samples: vec![0.0; 44_100],
                channels: 1,
            },
        );
        let error = lead_sheet(&silence, "alto", None).unwrap_err();
        assert_eq!(
            error,
            ScoreError::Transcription(TranscribeError::NotAnalysed)
        );
        let mut silence = silence;
        silence.find_notes();
        assert_eq!(
            lead_sheet(&silence, "alto", None).unwrap_err(),
            ScoreError::NoBeat
        );
    }

    #[test]
    fn the_score_is_saved_as_musicxml_and_midi() {
        let session = phrase_session();
        assert_eq!(
            export_name(&session, "musicxml").unwrap(),
            "Test phrase.musicxml"
        );
        assert_eq!(export_name(&session, "midi").unwrap(), "Test phrase.mid");
        assert!(export_name(&session, "pdf").is_err());

        let folder = std::env::temp_dir().join(format!("muse-score-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let xml = folder.join("phrase.musicxml");
        let said = export(&session, "musicxml", "alto", None, &xml).unwrap();
        assert_eq!(said, "Saved phrase.musicxml");
        let written = std::fs::read_to_string(&xml).unwrap();
        assert_eq!(
            written,
            lead_sheet(&session, "alto", None).unwrap().musicxml
        );

        let midi = folder.join("phrase.mid");
        export(&session, "midi", "alto", None, &midi).unwrap();
        let bytes = std::fs::read(&midi).unwrap();
        assert_eq!(&bytes[..4], b"MThd");
        // One note-on for each of the 39 notes, on channel 1.
        let ons = bytes[22..]
            .windows(3)
            .filter(|event| event[0] == 0x90 && event[2] == 90)
            .count();
        assert_eq!(ons, 39);
        std::fs::remove_dir_all(&folder).unwrap();

        let nowhere = folder.join("missing").join("phrase.mid");
        let error = export(&session, "midi", "alto", None, &nowhere).unwrap_err();
        assert!(matches!(error, ScoreError::NotSaved(_)), "{error:?}");
    }
}
