//! What the Transcribe screen shows and does, without any of the window.
//!
//! A [`Session`] is one recording being worked on: its sound, the notes found in it, the
//! corrections made to them, and what is known about the beat. Every function here is plain
//! Rust over the Muse crates, so it can be tested without a window. The commands in
//! [`crate::commands`] call these and nothing else.
//!
//! The order of work for a recording is [`Session::open`], [`Session::find_notes`] and
//! [`Session::make_spectrogram`]. After that the notes can be corrected with
//! [`Session::edit_notes`] and the beat with [`Session::adjust_grid`]; both answer with the
//! whole transcription as it now stands, which the screen redraws.
//!
//! Only the alto saxophone can be transcribed so far. Corrections live in memory: saving a
//! transcription as a project folder is not built yet.

use std::fmt;
use std::path::Path;
use std::sync::Mutex;

use muse_analysis::{pitch_spectrogram, Spectrogram, SpectrogramSettings};
use muse_audio::stretch::slow_down;
use muse_audio::{read_mp3, Recording};
use muse_theory::{Accidental, Instrument, Pitch};
use muse_transcribe::{
    beat_label, find_notes, find_rhythm, track_pitch, value_label, DetectedNote, Feel,
    NoteSettings, PitchSettings, Rhythm, RhythmSettings,
};
use serde::{Deserialize, Serialize};

/// Notes less sure than this are marked for a second look, and can be hidden together.
const UNSURE_BELOW: f32 = 0.5;
/// The shortest a note may be made by hand, in seconds.
const SHORTEST_NOTE: f64 = 0.03;

/// The recording the application has open, if any. Tauri keeps one of these for the window.
#[derive(Default)]
pub struct Workspace(pub Mutex<Option<Session>>);

impl Workspace {
    /// Runs `work` on the open recording, or explains that there is none.
    pub fn with<T>(
        &self,
        work: impl FnOnce(&mut Session) -> Result<T, TranscribeError>,
    ) -> Result<T, TranscribeError> {
        let mut open = self.0.lock().unwrap_or_else(|broken| broken.into_inner());
        work(open.as_mut().ok_or(TranscribeError::NoRecording)?)
    }

    /// Makes `session` the open recording, closing any other.
    pub fn replace(&self, session: Session) {
        *self.0.lock().unwrap_or_else(|broken| broken.into_inner()) = Some(session);
    }
}

/// Why something on the Transcribe screen could not be done.
#[derive(Debug, Clone, PartialEq)]
pub enum TranscribeError {
    /// No recording has been opened.
    NoRecording,
    /// The file could not be read as a recording.
    Unreadable(String),
    /// The notes have not been found yet.
    NotAnalysed,
    /// There is no note with this number any more.
    NoSuchNote(u32),
    /// A value sent by the screen makes no sense.
    BadValue(String),
}

impl fmt::Display for TranscribeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TranscribeError::NoRecording => write!(f, "Choose a recording first."),
            TranscribeError::Unreadable(why) => write!(f, "{why}"),
            TranscribeError::NotAnalysed => {
                write!(f, "The notes of this recording have not been found yet.")
            }
            TranscribeError::NoSuchNote(_) => write!(f, "That note is no longer there."),
            TranscribeError::BadValue(what) => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for TranscribeError {}

/// A note as kept in a session: what was detected or added, and its number.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    id: u32,
    note: DetectedNote,
    /// Whether the user added it by hand.
    added: bool,
}

/// One recording being transcribed.
pub struct Session {
    name: String,
    recording: Recording,
    /// The frequency of A that the playing is tuned to, once measured.
    tuning_hz: f32,
    /// The notes as first detected, to go back to.
    detected: Option<Vec<Kept>>,
    notes: Vec<Kept>,
    next_id: u32,
    hide_unsure: bool,
    /// What the user has said about the beat. Anything not said is worked out.
    grid: RhythmSettings,
    spectrogram: Option<Spectrogram>,
    /// The chord chart of the recording, as far as it has been worked out. See
    /// [`crate::chart`].
    pub(crate) chart: crate::chart::ChartWork,
}

/// What is known about a recording as soon as it is open.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RecordingInfo {
    /// The file's name, without its folder.
    pub name: String,
    /// Its length in seconds.
    pub seconds: f64,
    /// Its length for showing, as minutes and seconds.
    pub length: String,
    /// Samples a second.
    pub sample_rate: u32,
    /// How many channels the file has. They are mixed to one.
    pub channels: usize,
}

/// The shape of the spectrogram, sent before its cells.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SpectrogramInfo {
    /// Moments in time, 100 a second.
    pub columns: usize,
    /// Steps in pitch, lowest first.
    pub rows: usize,
    /// Seconds from one column to the next.
    pub hop_seconds: f64,
    /// Rows for each semitone. The middle one is on the note.
    pub rows_per_semitone: u32,
    /// The level drawn as black, in decibels below full scale. A cell's byte runs from this
    /// (0) up to full scale (255).
    pub floor_db: f32,
    /// The frequency of A the rows are tuned to.
    pub tuning_hz: f32,
    /// The notes the rows stand for, lowest first: one for every `rows_per_semitone` rows.
    pub keys: Vec<RowKey>,
}

/// One note of the spectrogram's pitch axis.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowKey {
    /// The MIDI note number.
    pub midi: u8,
    /// Its name with octave, for example `E♭4`.
    pub name: String,
    /// Whether it is a black key of the piano.
    pub black: bool,
    /// Its frequency in hertz at the recording's tuning.
    pub hz: f32,
}

/// One note of the transcription, ready to draw and describe.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteView {
    /// The note's number, which stays the same while it is edited.
    pub id: u32,
    /// When it starts, in seconds.
    pub start: f64,
    /// When it ends, in seconds.
    pub end: f64,
    /// Its sounding pitch as a MIDI number.
    pub midi: u8,
    /// Its sounding name, for example `B♭4`.
    pub sounds: String,
    /// Its name as written for the alto saxophone.
    pub written: String,
    /// Whether it was unclear or unsteady.
    pub unsure: bool,
    /// Whether it is left out of the beat and the score, because unsure notes are hidden.
    pub hidden: bool,
    /// Whether it was added by hand.
    pub added: bool,
    /// Where it is written, for example `Bar 3, beat 2.5`. Empty without a beat.
    pub place: String,
    /// Its written length, for example `eighth`, followed by its length in seconds.
    pub length: String,
    /// How sure the detection was, in words.
    pub confidence: String,
}

/// The beat of the transcription.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RhythmView {
    /// Beats a minute.
    pub tempo_bpm: f64,
    /// Another tempo that fits nearly as well, usually half or double.
    pub other_tempo_bpm: Option<f64>,
    /// `swing` or `straight`.
    pub feel: String,
    /// Beats in a bar.
    pub beats_per_bar: u32,
    /// How many bars the notes fill.
    pub bars: u32,
    /// The time of every beat, in seconds, from the first beat of bar 1.
    pub beats: Vec<f64>,
    /// Whether the tempo was given by the user and not worked out.
    pub tempo_given: bool,
    /// Whether the first beat of the bar was given by the user.
    pub downbeat_given: bool,
    /// Whether the feel was given by the user.
    pub feel_given: bool,
    /// One line describing all of this.
    pub summary: String,
}

/// The whole transcription as it stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TranscriptionView {
    /// The frequency of A the playing is tuned to.
    pub tuning_hz: f32,
    /// Every note, in order of time.
    pub notes: Vec<NoteView>,
    /// The beat, if there are enough notes to find one.
    pub rhythm: Option<RhythmView>,
    /// Whether unsure notes are hidden.
    pub hide_unsure: bool,
    /// Whether the notes differ from what was detected.
    pub edited: bool,
    /// One line describing the notes.
    pub summary: String,
}

/// A correction to the notes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NoteChange {
    /// Remove a note.
    Delete { id: u32 },
    /// Move a note up or down by semitones.
    Pitch { id: u32, semitones: i32 },
    /// Move a note's start and end, in seconds.
    Resize { id: u32, start_by: f64, end_by: f64 },
    /// Add a note.
    Add { start: f64, end: f64, midi: u8 },
    /// Hide or show every unsure note.
    HideUnsure { hide: bool },
    /// Go back to the notes as they were detected.
    Restore,
}

/// A correction to the beat.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GridChange {
    /// Set the tempo, in beats a minute.
    Tempo { bpm: f64 },
    /// Say when a bar starts, in seconds.
    Downbeat { seconds: f64 },
    /// Move the start of the bar later (positive) or earlier by whole beats.
    ShiftDownbeat { beats: i32 },
    /// Set the beats in a bar.
    BeatsPerBar { beats: u32 },
    /// Set the feel: `swing`, `straight`, or `auto` to measure it again.
    Feel { feel: String },
    /// Forget everything given and work the beat out again.
    Reset,
}

impl Session {
    /// Opens an MP3.
    pub fn open(path: &Path) -> Result<Session, TranscribeError> {
        let recording = read_mp3(path).map_err(|error| {
            TranscribeError::Unreadable(format!("That file could not be used: {error}."))
        })?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("recording.mp3")
            .to_string();
        Ok(Session::from_recording(name, recording))
    }

    /// Starts a session from sound already in memory.
    pub fn from_recording(name: String, recording: Recording) -> Session {
        Session {
            name,
            recording,
            tuning_hz: 440.0,
            detected: None,
            notes: Vec::new(),
            next_id: 1,
            hide_unsure: false,
            grid: RhythmSettings::default(),
            spectrogram: None,
            chart: crate::chart::ChartWork::default(),
        }
    }

    /// The sound of the recording.
    pub(crate) fn recording(&self) -> &Recording {
        &self.recording
    }

    /// The recording's file name, for example `solo.mp3`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The recording's name and size.
    pub fn info(&self) -> RecordingInfo {
        RecordingInfo {
            name: self.name.clone(),
            seconds: self.recording.seconds(),
            length: clock(self.recording.seconds()),
            sample_rate: self.recording.sample_rate,
            channels: self.recording.channels,
        }
    }

    /// Finds the notes of an alto saxophone in the recording and measures its tuning.
    /// Any corrections made before are discarded.
    pub fn find_notes(&mut self) -> TranscriptionView {
        let curve = track_pitch(
            &self.recording.samples,
            self.recording.sample_rate,
            &PitchSettings::alto_sax(),
        );
        let found = find_notes(&curve, &NoteSettings::alto_sax());
        self.tuning_hz = found.tuning_hz;
        self.notes = found
            .notes
            .into_iter()
            .zip(1u32..)
            .map(|(note, id)| Kept {
                id,
                note,
                added: false,
            })
            .collect();
        self.next_id = self.notes.len() as u32 + 1;
        self.detected = Some(self.notes.clone());
        self.hide_unsure = false;
        self.grid = RhythmSettings::default();
        self.view()
    }

    /// Computes the spectrogram, with its rows tuned as the playing is.
    pub fn make_spectrogram(&mut self) -> SpectrogramInfo {
        let settings = SpectrogramSettings {
            tuning_hz: self.tuning_hz,
            ..SpectrogramSettings::default()
        };
        let picture = pitch_spectrogram(
            &self.recording.samples,
            self.recording.sample_rate,
            &settings,
        );
        let keys = (settings.lowest_midi..=settings.highest_midi)
            .filter_map(|midi| Pitch::new(i32::from(midi)))
            .map(|pitch| RowKey {
                midi: pitch.midi(),
                name: pitch.to_string(),
                black: pitch.pitch_class().flat_name().accidental != Accidental::Natural,
                hz: self.tuning_hz * 2f32.powf((f32::from(pitch.midi()) - 69.0) / 12.0),
            })
            .collect();
        let info = SpectrogramInfo {
            columns: picture.columns,
            rows: picture.rows,
            hop_seconds: picture.hop_seconds,
            rows_per_semitone: settings.rows_per_semitone,
            floor_db: settings.floor_db,
            tuning_hz: settings.tuning_hz,
            keys,
        };
        self.spectrogram = Some(picture);
        info
    }

    /// The spectrogram's cells: column after column, each from the lowest row up, one byte
    /// a cell.
    pub fn spectrogram_cells(&self) -> Result<Vec<u8>, TranscribeError> {
        self.spectrogram
            .as_ref()
            .map(|picture| picture.cells.clone())
            .ok_or(TranscribeError::NotAnalysed)
    }

    /// The sound for playing back: one channel, 16 bits a sample, low byte first, at the
    /// recording's own sample rate.
    pub fn audio(&self) -> Vec<u8> {
        sixteen_bit(&self.recording.samples)
    }

    /// The sound for playing back at `speed` (from a quarter to 1, where 0.5 is half speed),
    /// at the same pitch, as [`Session::audio`] gives it. See
    /// [`muse_audio::stretch::slow_down`].
    pub fn audio_at(&self, speed: f64) -> Vec<u8> {
        sixteen_bit(&slow_down(
            &self.recording.samples,
            self.recording.sample_rate,
            speed,
        ))
    }

    /// Applies a correction to the notes.
    pub fn edit_notes(
        &mut self,
        change: &NoteChange,
    ) -> Result<TranscriptionView, TranscribeError> {
        if self.detected.is_none() {
            return Err(TranscribeError::NotAnalysed);
        }
        let length = self.recording.seconds();
        match *change {
            NoteChange::Delete { id } => {
                let index = self.index_of(id)?;
                self.notes.remove(index);
            }
            NoteChange::Pitch { id, semitones } => {
                let index = self.index_of(id)?;
                let kept = &mut self.notes[index];
                let moved = i32::from(kept.note.pitch.midi()) + semitones;
                kept.note.pitch = Pitch::new(moved).ok_or_else(|| {
                    TranscribeError::BadValue("That is beyond the range of notes.".to_string())
                })?;
                // A note placed by hand is taken as in tune and certain.
                kept.note.cents = 0.0;
                kept.note.confidence = 1.0;
            }
            NoteChange::Resize {
                id,
                start_by,
                end_by,
            } => {
                if !start_by.is_finite() || !end_by.is_finite() {
                    return Err(TranscribeError::BadValue("That is not a time.".to_string()));
                }
                let index = self.index_of(id)?;
                let note = &mut self.notes[index].note;
                let start = (note.start + start_by).clamp(0.0, length);
                let end = (note.end + end_by).clamp(0.0, length);
                if end - start >= SHORTEST_NOTE {
                    note.start = start;
                    note.end = end;
                }
            }
            NoteChange::Add { start, end, midi } => {
                let pitch = Pitch::new(i32::from(midi));
                let fits = start.is_finite() && end.is_finite() && start >= 0.0 && end <= length;
                let (Some(pitch), true) = (pitch, fits && end - start >= SHORTEST_NOTE) else {
                    return Err(TranscribeError::BadValue(
                        "A note cannot be added there.".to_string(),
                    ));
                };
                // As loud as the notes around it, so that it plays back like them.
                let level_db = if self.notes.is_empty() {
                    -20.0
                } else {
                    self.notes
                        .iter()
                        .map(|kept| kept.note.level_db)
                        .sum::<f32>()
                        / self.notes.len() as f32
                };
                self.notes.push(Kept {
                    id: self.next_id,
                    note: DetectedNote {
                        start,
                        end,
                        pitch,
                        cents: 0.0,
                        level_db,
                        confidence: 1.0,
                    },
                    added: true,
                });
                self.next_id += 1;
            }
            NoteChange::HideUnsure { hide } => self.hide_unsure = hide,
            NoteChange::Restore => {
                self.notes = self.detected.clone().unwrap_or_default();
                self.hide_unsure = false;
            }
        }
        self.notes
            .sort_by(|a, b| a.note.start.total_cmp(&b.note.start));
        Ok(self.view())
    }

    /// Applies a correction to the beat.
    pub fn adjust_grid(
        &mut self,
        change: &GridChange,
    ) -> Result<TranscriptionView, TranscribeError> {
        if self.detected.is_none() {
            return Err(TranscribeError::NotAnalysed);
        }
        match change {
            GridChange::Tempo { bpm } => {
                if !(40.0..=260.0).contains(bpm) {
                    return Err(TranscribeError::BadValue(
                        "The tempo has to be between 40 and 260 beats a minute.".to_string(),
                    ));
                }
                self.grid.tempo_bpm = Some(*bpm);
            }
            GridChange::Downbeat { seconds } => {
                if !seconds.is_finite() {
                    return Err(TranscribeError::BadValue("That is not a time.".to_string()));
                }
                self.grid.downbeat = Some(*seconds);
            }
            GridChange::ShiftDownbeat { beats } => {
                // Count from the bar line as it stands, along the beats as they were played.
                if let Some(rhythm) = self.rhythm() {
                    let step = rhythm.beats[1] - rhythm.beats[0];
                    let moved = match usize::try_from(*beats) {
                        Ok(later) if later < rhythm.beats.len() => rhythm.beats[later],
                        _ => rhythm.beats[0] + f64::from(*beats) * step,
                    };
                    self.grid.downbeat = Some(moved);
                }
            }
            GridChange::BeatsPerBar { beats } => {
                if !(1..=12).contains(beats) {
                    return Err(TranscribeError::BadValue(
                        "A bar has between 1 and 12 beats.".to_string(),
                    ));
                }
                self.grid.beats_per_bar = *beats;
            }
            GridChange::Feel { feel } => {
                self.grid.feel = match feel.as_str() {
                    "swing" => Some(Feel::Swing),
                    "straight" => Some(Feel::Straight),
                    "auto" => None,
                    other => {
                        return Err(TranscribeError::BadValue(format!(
                            "'{other}' is not a feel."
                        )))
                    }
                };
            }
            GridChange::Reset => self.grid = RhythmSettings::default(),
        }
        Ok(self.view())
    }

    /// Whether the notes have been looked for yet.
    pub fn is_analysed(&self) -> bool {
        self.detected.is_some()
    }

    /// The notes that count towards the beat and the score, in order.
    pub fn counted_notes(&self) -> Vec<DetectedNote> {
        self.notes
            .iter()
            .filter(|kept| !self.is_hidden(kept))
            .map(|kept| kept.note)
            .collect()
    }

    /// The beat of the notes that count, if there are enough of them.
    pub fn rhythm(&self) -> Option<Rhythm> {
        find_rhythm(&self.counted_notes(), &self.grid)
    }

    /// The recording's name without `.mp3`, as a title for the score.
    pub fn title(&self) -> String {
        Path::new(&self.name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(&self.name)
            .to_string()
    }

    /// The transcription as it stands.
    pub fn view(&self) -> TranscriptionView {
        let rhythm = self.rhythm();
        let mut counted = 0;
        let notes: Vec<NoteView> = self
            .notes
            .iter()
            .map(|kept| {
                let hidden = self.is_hidden(kept);
                let placed = match (&rhythm, hidden) {
                    (Some(rhythm), false) => {
                        counted += 1;
                        Some((rhythm, rhythm.placed[counted - 1]))
                    }
                    _ => None,
                };
                let seconds = format!("{:.2} s", kept.note.seconds());
                let unsure = kept.note.confidence < UNSURE_BELOW;
                NoteView {
                    id: kept.id,
                    start: kept.note.start,
                    end: kept.note.end,
                    midi: kept.note.pitch.midi(),
                    sounds: kept.note.pitch.to_string(),
                    written: Instrument::AltoSax
                        .written_pitch(kept.note.pitch)
                        .map_or_else(|| "–".to_string(), |written| written.to_string()),
                    unsure,
                    hidden,
                    added: kept.added,
                    place: placed.map_or_else(String::new, |(rhythm, placed)| {
                        let (bar, into_bar) = rhythm.bar_and_offset(placed.tick);
                        format!("Bar {bar}, beat {}", beat_label(into_bar))
                    }),
                    length: match placed {
                        Some((rhythm, placed)) => {
                            format!("{}, {seconds}", value_label(placed, rhythm.beats_per_bar))
                        }
                        None => seconds,
                    },
                    confidence: if kept.added {
                        "Added by hand".to_string()
                    } else if unsure {
                        format!(
                            "Unsure ({:.0}%): unclear or unsteady",
                            kept.note.confidence * 100.0
                        )
                    } else {
                        format!("Clear ({:.0}%)", kept.note.confidence * 100.0)
                    },
                }
            })
            .collect();

        let unsure = notes.iter().filter(|note| note.unsure).count();
        let summary = match (notes.len(), unsure) {
            (0, _) => "No notes found".to_string(),
            (1, 0) => "1 note".to_string(),
            (count, 0) => format!("{count} notes"),
            (count, unsure) if self.hide_unsure => {
                format!("{count} notes, {unsure} unsure and hidden")
            }
            (count, unsure) => format!("{count} notes, {unsure} unsure"),
        };
        TranscriptionView {
            tuning_hz: self.tuning_hz,
            notes,
            rhythm: rhythm.map(|rhythm| self.rhythm_view(&rhythm)),
            hide_unsure: self.hide_unsure,
            edited: self.detected.as_ref() != Some(&self.notes),
            summary,
        }
    }

    fn rhythm_view(&self, rhythm: &Rhythm) -> RhythmView {
        let last_tick = rhythm
            .placed
            .iter()
            .map(|placed| placed.tick + placed.ticks)
            .max()
            .unwrap_or(0);
        let bars = last_tick.div_ceil(rhythm.bar_ticks()).max(1);
        let feel = match rhythm.feel {
            Feel::Swing => "swing",
            Feel::Straight => "straight",
        };
        let mut summary = format!("{:.0} beats a minute", rhythm.tempo_bpm);
        if self.grid.tempo_bpm.is_none() {
            if let Some(other) = rhythm.other_tempo_bpm {
                summary.push_str(&format!(" (could also be {other:.0})"));
            }
        }
        summary.push_str(match rhythm.feel {
            Feel::Swing => ", swung eighth notes",
            Feel::Straight => ", straight eighth notes",
        });
        summary.push_str(&format!(", {bars} bars of {}", rhythm.beats_per_bar));
        if self.grid.downbeat.is_none() {
            summary.push_str(". Where the bar starts is a guess");
        }
        // Beats run on past the last note; keep those up to the end of the recording.
        let end = self.recording.seconds();
        RhythmView {
            tempo_bpm: rhythm.tempo_bpm,
            other_tempo_bpm: rhythm.other_tempo_bpm,
            feel: feel.to_string(),
            beats_per_bar: rhythm.beats_per_bar,
            bars,
            beats: rhythm
                .beats
                .iter()
                .copied()
                .take_while(|&beat| beat <= end)
                .collect(),
            tempo_given: self.grid.tempo_bpm.is_some(),
            downbeat_given: self.grid.downbeat.is_some(),
            feel_given: self.grid.feel.is_some(),
            summary,
        }
    }

    fn is_hidden(&self, kept: &Kept) -> bool {
        self.hide_unsure && !kept.added && kept.note.confidence < UNSURE_BELOW
    }

    fn index_of(&self, id: u32) -> Result<usize, TranscribeError> {
        self.notes
            .iter()
            .position(|kept| kept.id == id)
            .ok_or(TranscribeError::NoSuchNote(id))
    }
}

/// A time as minutes and seconds, for example `2:17`.
fn clock(seconds: f64) -> String {
    let whole = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// Samples as 16 bits each, low byte first.
fn sixteen_bit(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use muse_transcribe::testing::{jazz_phrase, render, SaxLike};

    /// The 39-note test phrase as a recording, as if read from an MP3.
    fn phrase_session() -> Session {
        let phrase = jazz_phrase();
        let seconds = phrase.last().map_or(1.0, |note| note.start + note.seconds) + 1.0;
        let samples = render(&phrase, seconds, &SaxLike::lifelike(44_100));
        Session::from_recording(
            "Test phrase.mp3".to_string(),
            Recording {
                sample_rate: 44_100,
                samples,
                channels: 1,
            },
        )
    }

    #[test]
    fn a_recording_is_described_and_its_notes_found() {
        let mut session = phrase_session();
        let info = session.info();
        assert_eq!(info.name, "Test phrase.mp3");
        assert_eq!(info.length, "0:15");
        assert_eq!(session.title(), "Test phrase");

        let view = session.find_notes();
        assert_eq!(view.notes.len(), 39);
        assert_eq!(view.summary, "39 notes");
        assert!(!view.edited);
        let first = &view.notes[0];
        assert_eq!((first.id, first.midi), (1, 72));
        assert_eq!(
            (first.sounds.as_str(), first.written.as_str()),
            ("C5", "A5")
        );
        assert_eq!(first.place, "Bar 1, beat 2");
        assert!(first.length.starts_with("eighth, 0."), "{}", first.length);
        assert!(first.confidence.starts_with("Clear ("));

        let rhythm = view.rhythm.expect("a beat");
        assert!((rhythm.tempo_bpm - 140.0).abs() < 1.5);
        assert_eq!(
            (rhythm.feel.as_str(), rhythm.beats_per_bar, rhythm.bars),
            ("swing", 4, 8)
        );
        assert!((rhythm.beats[0] - 0.3).abs() < 0.03);
        assert!(rhythm.beats.iter().all(|&beat| beat <= info.seconds));
        assert_eq!(
            rhythm.summary,
            "140 beats a minute (could also be 70), swung eighth notes, 8 bars of 4. \
             Where the bar starts is a guess"
        );
    }

    #[test]
    fn the_spectrogram_shows_the_first_note_at_its_row() {
        let mut session = phrase_session();
        assert_eq!(
            session.spectrogram_cells(),
            Err(TranscribeError::NotAnalysed)
        );
        session.find_notes();
        let info = session.make_spectrogram();
        assert_eq!((info.rows, info.rows_per_semitone), (255, 3));
        assert_eq!(info.keys.len(), 85);
        assert_eq!(info.keys[0].name, "C1");
        assert!(info.keys[1].black);
        let cells = session.spectrogram_cells().unwrap();
        assert_eq!(cells.len(), info.columns * info.rows);
        // The first note is C5 from 0.73 s: at 0.85 s its row is the brightest of its octave.
        let column = &cells[85 * info.rows..86 * info.rows];
        let row_of = |midi: usize| (midi - 24) * 3 + 1;
        let brightest = (row_of(66)..row_of(78))
            .max_by_key(|&row| column[row])
            .unwrap();
        assert_eq!(brightest, row_of(72));
    }

    #[test]
    fn audio_is_sixteen_bit_samples() {
        let session = Session::from_recording(
            "x.mp3".to_string(),
            Recording {
                sample_rate: 8_000,
                samples: vec![0.0, 1.0, -1.0, 0.5, 2.0],
                channels: 1,
            },
        );
        let bytes = session.audio();
        let samples: Vec<i16> = bytes
            .chunks(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        assert_eq!(samples, [0, 32767, -32767, 16384, 32767]);
        assert_eq!(session.audio_at(1.0), bytes);
    }

    #[test]
    fn slowed_audio_is_longer_by_the_speed() {
        let session = Session::from_recording(
            "x.mp3".to_string(),
            Recording {
                sample_rate: 8_000,
                samples: vec![0.25; 8_000],
                channels: 1,
            },
        );
        assert_eq!(session.audio_at(0.5).len(), 2 * 16_000);
    }

    #[test]
    fn notes_can_be_corrected_and_restored() {
        let mut session = phrase_session();
        assert_eq!(
            session.edit_notes(&NoteChange::Restore),
            Err(TranscribeError::NotAnalysed)
        );
        session.find_notes();

        let view = session.edit_notes(&NoteChange::Delete { id: 1 }).unwrap();
        assert_eq!(view.notes.len(), 38);
        assert!(view.edited);
        assert_eq!(view.notes[0].id, 2);
        assert_eq!(
            session.edit_notes(&NoteChange::Delete { id: 1 }),
            Err(TranscribeError::NoSuchNote(1))
        );

        let view = session
            .edit_notes(&NoteChange::Pitch {
                id: 2,
                semitones: -1,
            })
            .unwrap();
        assert_eq!(
            (view.notes[0].midi, view.notes[0].sounds.as_str()),
            (67, "G4")
        );

        let before = view.notes[0].clone();
        let view = session
            .edit_notes(&NoteChange::Resize {
                id: 2,
                start_by: -0.05,
                end_by: 0.02,
            })
            .unwrap();
        assert!((view.notes[0].start - (before.start - 0.05)).abs() < 1e-9);
        assert!((view.notes[0].end - (before.end + 0.02)).abs() < 1e-9);
        // A note cannot be squeezed to nothing.
        let view = session
            .edit_notes(&NoteChange::Resize {
                id: 2,
                start_by: 0.0,
                end_by: -5.0,
            })
            .unwrap();
        assert!(view.notes[0].end > view.notes[0].start);

        let view = session
            .edit_notes(&NoteChange::Add {
                start: 0.4,
                end: 0.6,
                midi: 60,
            })
            .unwrap();
        assert_eq!(view.notes.len(), 39);
        let added = &view.notes[0];
        assert_eq!((added.id, added.midi, added.added), (40, 60, true));
        assert_eq!(added.confidence, "Added by hand");
        assert!(session
            .edit_notes(&NoteChange::Add {
                start: 0.4,
                end: 999.0,
                midi: 60
            })
            .is_err());

        let view = session.edit_notes(&NoteChange::Restore).unwrap();
        assert_eq!(view.notes.len(), 39);
        assert!(!view.edited);
        assert_eq!(view.notes[0].id, 1);
    }

    #[test]
    fn unsure_notes_can_be_hidden_from_the_beat() {
        let mut session = phrase_session();
        session.find_notes();
        // Make the third note unsure, as a faint note would be.
        session.notes[2].note.confidence = 0.2;
        let view = session.view();
        assert_eq!(view.summary, "39 notes, 1 unsure");
        assert!(view.notes[2].unsure && !view.notes[2].hidden);
        assert!(view.notes[2].confidence.starts_with("Unsure (20%)"));

        let view = session
            .edit_notes(&NoteChange::HideUnsure { hide: true })
            .unwrap();
        assert_eq!(view.summary, "39 notes, 1 unsure and hidden");
        assert!(view.notes[2].hidden);
        assert_eq!(view.notes[2].place, "");
        assert_eq!(view.notes[3].place, "Bar 1, beat 3.5");
        assert_eq!(session.counted_notes().len(), 38);
    }

    #[test]
    fn the_beat_can_be_given() {
        let mut session = phrase_session();
        session.find_notes();

        let view = session
            .adjust_grid(&GridChange::Tempo { bpm: 70.0 })
            .unwrap();
        let rhythm = view.rhythm.unwrap();
        assert!((rhythm.tempo_bpm - 70.0).abs() < 1.0);
        assert!(rhythm.tempo_given);
        assert!(!rhythm.summary.contains("could also be"));
        assert!(session
            .adjust_grid(&GridChange::Tempo { bpm: 5.0 })
            .is_err());

        let view = session.adjust_grid(&GridChange::Reset).unwrap();
        assert_eq!(view.notes[0].place, "Bar 1, beat 2");

        // One beat later, the first note is on beat 1; one beat earlier again, back on 2.
        let view = session
            .adjust_grid(&GridChange::ShiftDownbeat { beats: 1 })
            .unwrap();
        assert_eq!(view.notes[0].place, "Bar 1, beat 1");
        assert!(view.rhythm.as_ref().unwrap().downbeat_given);
        assert!(!view.rhythm.unwrap().summary.contains("guess"));
        let view = session
            .adjust_grid(&GridChange::ShiftDownbeat { beats: -1 })
            .unwrap();
        assert_eq!(view.notes[0].place, "Bar 1, beat 2");

        let view = session
            .adjust_grid(&GridChange::BeatsPerBar { beats: 3 })
            .unwrap();
        assert_eq!(view.rhythm.unwrap().beats_per_bar, 3);
        let view = session
            .adjust_grid(&GridChange::Feel {
                feel: "straight".to_string(),
            })
            .unwrap();
        let rhythm = view.rhythm.unwrap();
        assert_eq!(
            (rhythm.feel.as_str(), rhythm.feel_given),
            ("straight", true)
        );
        assert!(session
            .adjust_grid(&GridChange::Feel {
                feel: "bouncy".to_string()
            })
            .is_err());
    }

    #[test]
    fn the_workspace_needs_a_recording() {
        let workspace = Workspace::default();
        assert_eq!(
            workspace.with(|session| Ok(session.info())),
            Err(TranscribeError::NoRecording)
        );
        workspace.replace(phrase_session());
        assert_eq!(
            workspace.with(|session| Ok(session.info().sample_rate)),
            Ok(44_100)
        );
        assert_eq!(
            Session::open(Path::new("/no/such/file.mp3")).err().map(|error| error.to_string()),
            Some("That file could not be used: the file could not be opened: No such file or directory (os error 2).".to_string())
        );
    }
}
