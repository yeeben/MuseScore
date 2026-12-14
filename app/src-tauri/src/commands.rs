//! The Tauri commands: what the front end can call with `invoke`.
//!
//! Each command hands straight over to a function in [`crate::chords`], [`crate::transcribe`],
//! [`crate::chart`], [`crate::score`], [`crate::melody`], [`crate::guitar`], [`crate::piano`]
//! or [`crate::youtube`], which is where the work and its documentation are.
//! The only thing added here is that an error crosses to the front end as its message, a
//! plain sentence the screen can show.
//!
//! The front end calls these by name with the arguments as an object, for example
//! `invoke('identify_chord', { notes: [48, 52, 55, 57], key: 'C major' })`.

use crate::chart::{self, ChartChange, ChartView};
use crate::chords::{
    self, BandHit, BuiltChord, ChordOptions, ChordRef, Identified, NamedChord, PianoKey,
    ProgressionChord, Suggested,
};
use crate::guitar::{self, GuitarView};
use crate::melody::{self, MelodyView};
use crate::piano::{self, PianoState, Sound};
use crate::score::{self, LeadSheet};
use crate::transcribe::{
    GridChange, NoteChange, RecordingInfo, Session, SpectrogramInfo, TranscriptionView, Workspace,
};
use tauri::ipc::Response;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

/// The keys of the on-screen keyboard for a range, `middle` or `full`. See
/// [`chords::keyboard`].
#[tauri::command]
pub fn keyboard(range: String) -> Result<Vec<PianoKey>, String> {
    chords::keyboard(&range).map_err(|error| error.to_string())
}

/// What the Chords screen offers to choose from: keys, roots, qualities, voicings and
/// starting progressions. See [`chords::chord_options`].
#[tauri::command]
pub fn chord_options(key: String, chord: Option<ChordRef>) -> Result<ChordOptions, String> {
    chords::chord_options(&key, chord.as_ref()).map_err(|error| error.to_string())
}

/// Names the chord made by a set of MIDI notes, with an optional key. See
/// [`chords::identify_chord`].
#[tauri::command]
pub fn identify_chord(notes: Vec<u8>, key: Option<String>) -> Result<Identified, String> {
    chords::identify_chord(&notes, key.as_deref()).map_err(|error| error.to_string())
}

/// Lays a chord out on the keyboard in a chosen voicing. See [`chords::build_chord`].
#[tauri::command]
pub fn build_chord(
    chord: ChordRef,
    voicing: String,
    key: Option<String>,
) -> Result<BuiltChord, String> {
    chords::build_chord(&chord, &voicing, key.as_deref()).map_err(|error| error.to_string())
}

/// The chord symbol and roman numeral of each chord in a key. See
/// [`chords::roman_numerals`].
#[tauri::command]
pub fn roman_numerals(key: String, chords: Vec<ChordRef>) -> Result<Vec<NamedChord>, String> {
    chords::roman_numerals(&key, &chords).map_err(|error| error.to_string())
}

/// Every chord of a progression laid out on the keyboard in its own voicing. See
/// [`chords::voice_progression`].
#[tauri::command]
pub fn voice_progression(
    key: String,
    chords: Vec<ProgressionChord>,
) -> Result<Vec<BuiltChord>, String> {
    chords::voice_progression(&key, &chords).map_err(|error| error.to_string())
}

/// Chords that could follow a progression in a key, with reasons. See
/// [`chords::suggest_chords`].
#[tauri::command]
pub fn suggest_chords(key: String, progression: Vec<ChordRef>) -> Result<Vec<Suggested>, String> {
    chords::suggest_chords(&key, &progression).map_err(|error| error.to_string())
}

/// What the practice band plays for each chord of a progression. See [`chords::backing`].
#[tauri::command]
pub fn backing(
    key: String,
    chords: Vec<ChordRef>,
    next: Vec<Option<usize>>,
    beats_per_bar: u8,
    style: String,
) -> Result<Vec<Vec<Vec<BandHit>>>, String> {
    chords::backing(&key, &chords, &next, beats_per_bar, &style).map_err(|error| error.to_string())
}

/// Asks the user to pick an MP3 and answers with its path, or nothing if they cancelled.
#[tauri::command(async)]
pub fn choose_recording<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Option<String> {
    app.dialog()
        .file()
        .set_title("Choose a recording")
        .add_filter("MP3 recordings", &["mp3"])
        .blocking_pick_file()
        .and_then(|file| file.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned())
}

/// Fetches the sound of a YouTube video as an MP3 and answers with its path, for
/// `open_recording`. See [`crate::youtube::fetch_audio`]. The MP3s are kept in the
/// application's cache folder, so a video fetched before opens at once.
#[tauri::command(async)]
pub fn fetch_youtube<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    link: String,
) -> Result<String, String> {
    // A phone app cannot run yt-dlp; the screen hides the link there.
    if cfg!(mobile) {
        return Err("Fetching from YouTube needs Muse on a computer.".to_string());
    }
    // The application's own cache folder. Tauri's test runtime, which the development bridge
    // uses, has no identifier, so a name is supplied rather than writing into the cache root.
    let identifier = app.config().identifier.clone();
    let name = if identifier.is_empty() {
        "muse-app".to_string()
    } else {
        identifier
    };
    let folder = app
        .path()
        .cache_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join(name)
        .join("YouTube");
    crate::youtube::fetch_audio(&link, &folder)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|error| error.to_string())
}

/// Opens an MP3 as the recording being transcribed. See [`Session::open`].
#[tauri::command(async)]
pub fn open_recording(
    workspace: State<'_, Workspace>,
    path: String,
) -> Result<RecordingInfo, String> {
    let session = Session::open(std::path::Path::new(&path)).map_err(|error| error.to_string())?;
    let info = session.info();
    workspace.replace(session);
    Ok(info)
}

/// Finds the notes and the beat of the open recording. See [`Session::find_notes`].
#[tauri::command(async)]
pub fn find_notes(workspace: State<'_, Workspace>) -> Result<TranscriptionView, String> {
    workspace
        .with(|session| Ok(session.find_notes()))
        .map_err(|error| error.to_string())
}

/// Computes the spectrogram of the open recording and answers with its shape. See
/// [`Session::make_spectrogram`].
#[tauri::command(async)]
pub fn make_spectrogram(workspace: State<'_, Workspace>) -> Result<SpectrogramInfo, String> {
    workspace
        .with(|session| Ok(session.make_spectrogram()))
        .map_err(|error| error.to_string())
}

/// The spectrogram's cells as raw bytes. See [`Session::spectrogram_cells`].
#[tauri::command(async)]
pub fn spectrogram_cells(workspace: State<'_, Workspace>) -> Result<Response, String> {
    workspace
        .with(|session| session.spectrogram_cells())
        .map(Response::new)
        .map_err(|error| error.to_string())
}

/// The recording's sound as raw 16-bit samples, for playing back: at its own speed, or at
/// `speed` (0.5 is half speed) with the same pitch. See [`Session::audio_at`].
#[tauri::command(async)]
pub fn recording_audio(
    workspace: State<'_, Workspace>,
    speed: Option<f64>,
) -> Result<Response, String> {
    workspace
        .with(|session| Ok(session.audio_at(speed.unwrap_or(1.0))))
        .map(Response::new)
        .map_err(|error| error.to_string())
}

/// Corrects the notes. See [`Session::edit_notes`].
#[tauri::command(async)]
pub fn edit_notes(
    workspace: State<'_, Workspace>,
    change: NoteChange,
) -> Result<TranscriptionView, String> {
    workspace
        .with(|session| session.edit_notes(&change))
        .map_err(|error| error.to_string())
}

/// Corrects the beat. See [`Session::adjust_grid`].
#[tauri::command(async)]
pub fn adjust_grid(
    workspace: State<'_, Workspace>,
    change: GridChange,
) -> Result<TranscriptionView, String> {
    workspace
        .with(|session| session.adjust_grid(&change))
        .map_err(|error| error.to_string())
}

/// The lead sheet of the open transcription, written for an instrument (`concert`, `alto`,
/// `tenor`, `bflat` or `baritone`) in a sounding key, or in the key worked out from the notes
/// when none is given. See [`score::lead_sheet`].
#[tauri::command(async)]
pub fn lead_sheet(
    workspace: State<'_, Workspace>,
    instrument: String,
    key: Option<String>,
) -> Result<LeadSheet, String> {
    workspace
        .with(|session| Ok(score::lead_sheet(session, &instrument, key.as_deref())))
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// Shows the save dialog for a score file of the given kind (`musicxml` or `midi`). Answers
/// with the chosen path, or nothing if the dialog was cancelled.
#[tauri::command(async)]
pub fn choose_export_path<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    workspace: State<'_, Workspace>,
    kind: String,
) -> Result<Option<String>, String> {
    let name = workspace
        .with(|session| Ok(score::export_name(session, &kind)))
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    let (label, ending) = if kind == "midi" {
        ("MIDI file", "mid")
    } else {
        ("MusicXML score", "musicxml")
    };
    Ok(app
        .dialog()
        .file()
        .add_filter(label, &[ending])
        .set_file_name(name)
        .blocking_save_file()
        .and_then(|chosen| chosen.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned()))
}

/// Saves the lead sheet to a file and answers with a sentence saying so. See
/// [`score::export`].
#[tauri::command(async)]
pub fn export_score(
    workspace: State<'_, Workspace>,
    kind: String,
    instrument: String,
    key: Option<String>,
    path: String,
) -> Result<String, String> {
    workspace
        .with(|session| {
            Ok(score::export(
                session,
                &kind,
                &instrument,
                key.as_deref(),
                std::path::Path::new(&path),
            ))
        })
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// The chord chart of the open recording, written for an instrument (`concert`, `alto`,
/// `tenor`, `bflat` or `baritone`). See [`chart::chord_chart`].
#[tauri::command(async)]
pub fn chord_chart(
    workspace: State<'_, Workspace>,
    instrument: String,
) -> Result<ChartView, String> {
    workspace
        .with(|session| Ok(chart::chord_chart(session, &instrument)))
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// Says something about the chart's key, tempo or bar line and answers with the chart worked
/// out again. See [`chart::adjust_chart`].
#[tauri::command(async)]
pub fn adjust_chart(
    workspace: State<'_, Workspace>,
    change: ChartChange,
    instrument: String,
) -> Result<ChartView, String> {
    workspace
        .with(|session| Ok(chart::adjust_chart(session, &change, &instrument)))
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// Shows the save dialog for a chord chart file of the given kind (`musicxml` or `text`).
/// Answers with the chosen path, or nothing if the dialog was cancelled.
#[tauri::command(async)]
pub fn choose_chart_path<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    workspace: State<'_, Workspace>,
    kind: String,
) -> Result<Option<String>, String> {
    let name = workspace
        .with(|session| Ok(chart::export_name(session, &kind)))
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())?;
    let (label, ending) = if kind == "text" {
        ("Text file", "txt")
    } else {
        ("MusicXML score", "musicxml")
    };
    Ok(app
        .dialog()
        .file()
        .add_filter(label, &[ending])
        .set_file_name(name)
        .blocking_save_file()
        .and_then(|chosen| chosen.into_path().ok())
        .map(|path| path.to_string_lossy().into_owned()))
}

/// Saves the chord chart to a file and answers with a sentence saying so. See
/// [`chart::export`].
#[tauri::command(async)]
pub fn export_chart(
    workspace: State<'_, Workspace>,
    kind: String,
    instrument: String,
    path: String,
) -> Result<String, String> {
    workspace
        .with(|session| {
            Ok(chart::export(
                session,
                &kind,
                &instrument,
                std::path::Path::new(&path),
            ))
        })
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

/// The notes that go well with each chord of a progression, written for an instrument. See
/// [`guitar::guitar_chords`].
#[tauri::command]
pub fn guitar_chords(
    key: String,
    current: Option<ChordRef>,
    progression: Vec<ChordRef>,
) -> Result<GuitarView, String> {
    guitar::guitar_chords(&key, current.as_ref(), &progression).map_err(|error| error.to_string())
}

/// [`melody::melody_choices`].
#[tauri::command]
pub fn melody_choices(
    key: String,
    chords: Vec<ChordRef>,
    loops: bool,
    instrument: String,
) -> Result<MelodyView, String> {
    melody::melody_choices(&key, &chords, loops, &instrument).map_err(|error| error.to_string())
}

/// The sound of one note, `midi`, struck at `velocity` (1 to 127), as a WAV file: of the piano,
/// or of the guitar when `sound` is `guitar`. See [`piano::Piano::note`]. Each SoundFont is
/// loaded the first time, from the application's resources or, while working on the code,
/// from beside its sources.
#[tauri::command(async)]
pub fn piano_note<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    piano: State<'_, PianoState>,
    midi: u8,
    velocity: u8,
    sound: Option<String>,
) -> Result<Response, String> {
    let sound = match sound.as_deref() {
        None => Sound::Piano,
        Some(name) => {
            Sound::named(name).ok_or_else(|| format!("there is no sound called {name}"))?
        }
    };
    let mut places = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        places.push(resources.join("sounds"));
    }
    places.push(piano::source_folder());
    piano
        .instrument(sound, &places)
        .and_then(|instrument| instrument.note(midi, velocity))
        .map(Response::new)
        .map_err(|error| error.to_string())
}

/// Where the app is running: `ios`, `android` or `desktop`. The screens hide what a phone
/// cannot do, such as fetching from YouTube or printing.
#[tauri::command]
pub fn platform() -> &'static str {
    if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "desktop"
    }
}

/// Opens the system's print dialog for the window, which is also how the chart is saved as
/// a PDF. The screen's print styles leave only the page of the chart. A phone has no print
/// dialog here, and the screen hides the button there.
#[tauri::command]
pub fn print_score<R: tauri::Runtime>(window: tauri::WebviewWindow<R>) -> Result<(), String> {
    #[cfg(desktop)]
    {
        window
            .print()
            .map_err(|error| format!("The print dialog could not be opened: {error}"))
    }
    #[cfg(mobile)]
    {
        let _ = window;
        Err("Printing needs Muse on a computer.".to_string())
    }
}

#[cfg(test)]
mod tests {
    //! These tests call the commands the way the web view does: by name, with JSON arguments,
    //! through Tauri's command handler. They catch what calling the functions directly cannot:
    //! a command missing from the handler, or an argument under a name the front end does not
    //! use.

    use crate::transcribe::{Session, Workspace};
    use muse_audio::Recording;
    use muse_transcribe::testing::{jazz_phrase, render, SaxLike};
    use serde_json::{json, Value};
    use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
    use tauri::test::{
        get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
    };
    use tauri::webview::InvokeRequest;
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

    /// A running application with one window, as the tests see it.
    struct TestApp {
        app: tauri::App<MockRuntime>,
        window: tauri::WebviewWindow<MockRuntime>,
    }

    impl TestApp {
        fn start() -> TestApp {
            let app = crate::prepare(mock_builder())
                .build(mock_context(noop_assets()))
                .expect("the test app should build");
            let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
                .build()
                .expect("the test window should open");
            TestApp { app, window }
        }

        /// The application with the 39-note test phrase open, as if read from an MP3, but
        /// not yet analysed.
        fn with_phrase() -> TestApp {
            let phrase = jazz_phrase();
            let seconds = phrase.last().map_or(1.0, |note| note.start + note.seconds) + 1.0;
            let samples = render(&phrase, seconds, &SaxLike::lifelike(44_100));
            let test = TestApp::start();
            test.app
                .state::<Workspace>()
                .replace(Session::from_recording(
                    "Test phrase.mp3".to_string(),
                    Recording {
                        sample_rate: 44_100,
                        samples,
                        channels: 1,
                    },
                ));
            test
        }

        /// Calls a command as the front end would and returns exactly what comes back.
        fn call(&self, command: &str, arguments: Value) -> Result<InvokeResponseBody, Value> {
            let request = InvokeRequest {
                cmd: command.to_string(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().expect("a valid address"),
                body: InvokeBody::Json(arguments),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            };
            get_ipc_response(&self.window, request)
        }

        /// Calls a command that answers with JSON.
        fn invoke(&self, command: &str, arguments: Value) -> Result<Value, Value> {
            self.call(command, arguments)
                .map(|body| body.deserialize::<Value>().expect("a JSON answer"))
        }

        /// Calls a command that answers with raw bytes.
        fn bytes(&self, command: &str) -> Vec<u8> {
            self.bytes_with(command, json!({}))
        }

        /// Calls a command with arguments that answers with raw bytes.
        fn bytes_with(&self, command: &str, arguments: Value) -> Vec<u8> {
            match self.call(command, arguments).expect("the command to work") {
                InvokeResponseBody::Raw(bytes) => bytes,
                InvokeResponseBody::Json(text) => panic!("expected bytes, got {text}"),
            }
        }
    }

    /// Calls a command on a fresh application and returns what the front end would receive.
    fn invoke(command: &str, arguments: Value) -> Result<Value, Value> {
        TestApp::start().invoke(command, arguments)
    }

    #[test]
    fn piano_note_answers_with_a_wav_and_refuses_a_note_off_the_keys() {
        let app = TestApp::start();
        let wav = app.bytes_with("piano_note", json!({ "midi": 60, "velocity": 96 }));
        assert_eq!(&wav[..4], b"RIFF");
        assert!(wav.len() > 44_100 * 4, "seconds of sound");
        let refused = app
            .invoke("piano_note", json!({ "midi": 12, "velocity": 96 }))
            .unwrap_err();
        assert!(refused.as_str().unwrap().contains("outside"), "{refused}");
        let guitar = app.bytes_with(
            "piano_note",
            json!({ "midi": 40, "velocity": 96, "sound": "guitar" }),
        );
        assert_eq!(&guitar[..4], b"RIFF");
        assert_ne!(
            guitar,
            app.bytes_with("piano_note", json!({ "midi": 40, "velocity": 96 }))
        );
        let no_sound = app
            .invoke(
                "piano_note",
                json!({ "midi": 40, "velocity": 96, "sound": "banjo" }),
            )
            .unwrap_err();
        assert!(no_sound.as_str().unwrap().contains("banjo"), "{no_sound}");
    }

    #[test]
    fn backing_answers_with_each_chords_bars() {
        let band = invoke(
            "backing",
            json!({
                "key": "C major",
                "chords": [{ "root": 2, "quality": "m7" }, { "root": 7, "quality": "7" }],
                "next": [1, null],
                "beatsPerBar": 4,
                "style": "swing",
            }),
        )
        .unwrap();
        let bars = band.as_array().unwrap();
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].as_array().unwrap().len(), 4);
        let first = &bars[0][0][0];
        assert_eq!(first["beat"], json!(0.0));
        let bass: Vec<&Value> = bars[0][0]
            .as_array()
            .unwrap()
            .iter()
            .filter(|hit| hit["part"] == "bass")
            .collect();
        assert_eq!(bass[0]["midi"], json!(38));
        let refused = invoke(
            "backing",
            json!({ "key": "C major", "chords": [], "next": [], "beatsPerBar": 4, "style": "polka" }),
        );
        assert!(refused.unwrap_err().as_str().unwrap().contains("polka"));
    }

    #[test]
    fn the_platform_is_desktop_here() {
        assert_eq!(invoke("platform", json!({})).unwrap(), json!("desktop"));
    }

    #[test]
    fn melody_choices_answers_with_each_chords_notes() {
        let view = invoke(
            "melody_choices",
            json!({
                "key": "C major",
                "chords": [{ "root": 2, "quality": "m7" }, { "root": 7, "quality": "7" }],
                "loops": true,
                "instrument": "concert",
            }),
        )
        .unwrap();
        assert_eq!(view["chords"][0]["scale"], json!("D Dorian"));
        assert_eq!(view["chords"][1]["notes"].as_array().unwrap().len(), 12);
        assert_eq!(view["chords"][1]["notes"][5]["role"], json!("avoid"));
    }

    #[test]
    fn keyboard_answers_with_named_keys() {
        let keys = invoke("keyboard", json!({ "range": "middle" })).unwrap();
        assert_eq!(keys.as_array().unwrap().len(), 61);
        assert_eq!(keys[0], json!({ "midi": 36, "name": "C2", "black": false }));
        assert_eq!(keys[1]["black"], json!(true));
    }

    #[test]
    fn chord_options_take_an_optional_chord() {
        let options = invoke("chord_options", json!({ "key": "C major" })).unwrap();
        assert_eq!(options["keys"].as_array().unwrap().len(), 12);
        assert_eq!(options["roots"][3], json!({ "root": 3, "label": "E♭" }));
        assert_eq!(
            options["qualities"][0],
            json!({ "id": "maj7", "label": "maj7" })
        );
        assert_eq!(options["presets"][0]["label"], json!("ii–V–I"));
        assert_eq!(
            options["presets"][0]["chords"][0],
            json!({ "root": 2, "quality": "m7" })
        );

        let for_triad = invoke(
            "chord_options",
            json!({ "key": "C major", "chord": { "root": 0, "quality": "" } }),
        )
        .unwrap();
        assert_eq!(
            for_triad["voicings"][4],
            json!({ "id": "shell", "label": "Shell", "available": false })
        );
    }

    #[test]
    fn identify_chord_answers_in_the_shape_the_front_end_reads() {
        let result = invoke(
            "identify_chord",
            json!({ "notes": [48, 52, 55, 57], "key": "C major" }),
        )
        .unwrap();
        assert_eq!(result["enoughNotes"], json!(true));
        let best = &result["readings"][0];
        assert_eq!(best["symbol"], json!("C6"));
        assert_eq!(best["numeral"], json!("I6"));
        assert_eq!(best["chord"], json!({ "root": 0, "quality": "6" }));
        assert_eq!(best["tones"][3], json!({ "name": "A", "degree": "6" }));
        assert_eq!(
            best["keys"][1],
            json!({ "midi": 52, "name": "E", "degree": "3", "hand": null })
        );
        assert_eq!(result["readings"][1]["symbol"], json!("Am7/C"));
    }

    #[test]
    fn identify_chord_works_without_a_key() {
        let result = invoke("identify_chord", json!({ "notes": [60, 64, 67] })).unwrap();
        assert_eq!(result["readings"][0]["symbol"], json!("C"));
        assert_eq!(result["readings"][0]["numeral"], Value::Null);
    }

    #[test]
    fn build_chord_marks_each_key_with_its_hand() {
        let built = invoke(
            "build_chord",
            json!({
                "chord": { "root": 7, "quality": "7" },
                "voicing": "split",
                "key": "C major"
            }),
        )
        .unwrap();
        assert_eq!(built["symbol"], json!("G7"));
        assert_eq!(built["numeral"], json!("V7"));
        assert_eq!(built["voicing"], json!("split"));
        assert_eq!(
            built["keys"][0],
            json!({ "midi": 55, "name": "G", "degree": "R", "hand": "left" })
        );
        assert_eq!(built["keys"][2]["hand"], json!("right"));
        assert_eq!(built["readsAs"], Value::Null);
    }

    #[test]
    fn roman_numerals_answer_for_each_chord() {
        let named = invoke(
            "roman_numerals",
            json!({
                "key": "C major",
                "chords": [{ "root": 2, "quality": "m7" }, { "root": 9, "quality": "7" }]
            }),
        )
        .unwrap();
        assert_eq!(
            named,
            json!([
                { "chord": { "root": 2, "quality": "m7" }, "symbol": "Dm7", "numeral": "ii7" },
                { "chord": { "root": 9, "quality": "7" }, "symbol": "A7", "numeral": "V7/ii" }
            ])
        );
    }

    #[test]
    fn voice_progression_answers_with_the_keys_of_every_chord() {
        let voiced = invoke(
            "voice_progression",
            json!({
                "key": "C major",
                "chords": [
                    { "chord": { "root": 2, "quality": "m7" }, "voicing": "split" },
                    { "chord": { "root": 7, "quality": "7" }, "voicing": "shell" }
                ]
            }),
        )
        .unwrap();
        let voiced = voiced.as_array().unwrap();
        assert_eq!(voiced.len(), 2);
        assert_eq!(voiced[0]["symbol"], json!("Dm7"));
        assert_eq!(voiced[1]["numeral"], json!("V7"));
        assert_eq!(voiced[1]["voicing"], json!("shell"));
        assert_eq!(voiced[1]["chord"], json!({ "root": 7, "quality": "7" }));
        assert!(voiced[0]["keys"][0]["midi"].is_u64());
        assert!(voiced[0]["keys"][0]["hand"].is_string());
    }

    #[test]
    fn suggest_chords_answers_with_reasons() {
        let suggestions = invoke(
            "suggest_chords",
            json!({ "key": "C major", "progression": [{ "root": 2, "quality": "m7" }] }),
        )
        .unwrap();
        assert_eq!(suggestions[0]["symbol"], json!("G7"));
        assert_eq!(suggestions[0]["numeral"], json!("V7"));
        assert_eq!(
            suggestions[0]["chord"],
            json!({ "root": 7, "quality": "7" })
        );
        assert!(suggestions[0]["reason"]
            .as_str()
            .is_some_and(|reason| !reason.is_empty()));
    }

    #[test]
    fn errors_reach_the_front_end_as_sentences() {
        let error = invoke("identify_chord", json!({ "notes": [60], "key": "H" })).unwrap_err();
        assert_eq!(error, json!("'H' is not a key (try Eb, 'Eb major' or Cm)"));
        let error = invoke(
            "build_chord",
            json!({ "chord": { "root": 0, "quality": "maj7" }, "voicing": "drop-2" }),
        )
        .unwrap_err();
        assert!(error
            .as_str()
            .unwrap()
            .contains("'drop-2' is not a voicing"));
    }

    #[test]
    fn a_missing_argument_is_an_error_not_a_crash() {
        assert!(invoke("suggest_chords", json!({ "key": "C major" })).is_err());
        assert!(invoke("no_such_command", json!({})).is_err());
    }

    #[test]
    fn a_recording_is_transcribed_and_corrected_through_the_commands() {
        let app = TestApp::with_phrase();
        let found = app.invoke("find_notes", json!({})).unwrap();
        assert_eq!(found["notes"].as_array().unwrap().len(), 39);
        assert_eq!(found["summary"], json!("39 notes"));
        assert_eq!(found["edited"], json!(false));
        assert_eq!(found["rhythm"]["feel"], json!("swing"));
        assert_eq!(found["rhythm"]["beats_per_bar"], json!(4));
        let first = &found["notes"][0];
        assert!(first["place"].as_str().unwrap().starts_with("Bar 1"));

        let picture = app.invoke("make_spectrogram", json!({})).unwrap();
        let cells = app.bytes("spectrogram_cells");
        let columns = picture["columns"].as_u64().unwrap() as usize;
        let rows = picture["rows"].as_u64().unwrap() as usize;
        assert_eq!(cells.len(), columns * rows);
        assert_eq!(picture["keys"].as_array().unwrap().len() * 3, rows);
        let audio = app.bytes("recording_audio");
        assert_eq!(audio.len() % 2, 0);
        assert!(audio.len() > 44_100);

        // The names the front end sends: `change` with a `kind`.
        let id = first["id"].clone();
        let raised = app
            .invoke(
                "edit_notes",
                json!({ "change": { "kind": "pitch", "id": id, "semitones": 1 } }),
            )
            .unwrap();
        assert_eq!(
            raised["notes"][0]["midi"].as_u64().unwrap(),
            first["midi"].as_u64().unwrap() + 1
        );
        assert_eq!(raised["edited"], json!(true));
        let fewer = app
            .invoke(
                "edit_notes",
                json!({ "change": { "kind": "delete", "id": id } }),
            )
            .unwrap();
        assert_eq!(fewer["notes"].as_array().unwrap().len(), 38);
        let restored = app
            .invoke("edit_notes", json!({ "change": { "kind": "restore" } }))
            .unwrap();
        assert_eq!(restored["notes"], found["notes"]);

        let waltz = app
            .invoke(
                "adjust_grid",
                json!({ "change": { "kind": "beats_per_bar", "beats": 3 } }),
            )
            .unwrap();
        assert_eq!(waltz["rhythm"]["beats_per_bar"], json!(3));
        let straight = app
            .invoke(
                "adjust_grid",
                json!({ "change": { "kind": "feel", "feel": "straight" } }),
            )
            .unwrap();
        assert_eq!(straight["rhythm"]["feel"], json!("straight"));
        assert_eq!(straight["rhythm"]["feel_given"], json!(true));

        let error = app
            .invoke(
                "edit_notes",
                json!({ "change": { "kind": "delete", "id": 9999 } }),
            )
            .unwrap_err();
        assert!(
            error.as_str().is_some_and(|text| text.ends_with('.')),
            "{error}"
        );
    }

    #[test]
    fn the_lead_sheet_follows_the_transcription() {
        let app = TestApp::with_phrase();
        // Before the notes are found there is nothing to engrave.
        let error = app
            .invoke("lead_sheet", json!({ "instrument": "alto" }))
            .unwrap_err();
        assert!(error.as_str().is_some_and(|text| !text.is_empty()));

        app.invoke("find_notes", json!({})).unwrap();
        let sheet = app
            .invoke("lead_sheet", json!({ "instrument": "alto" }))
            .unwrap();
        assert_eq!(sheet["title"], json!("Test phrase"));
        assert_eq!(sheet["instrument"], json!("alto"));
        assert_eq!(sheet["notes"].as_array().unwrap().len(), 39);
        assert_eq!(sheet["key_worked_out"], json!(true));
        assert!(sheet["musicxml"]
            .as_str()
            .unwrap()
            .contains("<score-partwise"));
        let note = &sheet["notes"][0];
        for field in ["beat", "plays_at", "plays_for", "midi", "sounds", "written"] {
            assert!(!note[field].is_null(), "a note has no '{field}'");
        }

        let in_f = app
            .invoke(
                "lead_sheet",
                json!({ "instrument": "concert", "key": "F major" }),
            )
            .unwrap();
        assert_eq!(in_f["key"], json!("F major"));
        assert_eq!(in_f["key_worked_out"], json!(false));

        let folder = std::env::temp_dir().join(format!("muse-command-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sheet.mid");
        let said = app
            .invoke(
                "export_score",
                json!({ "kind": "midi", "instrument": "alto", "path": path }),
            )
            .unwrap();
        assert_eq!(said, json!("Saved sheet.mid"));
        assert_eq!(&std::fs::read(&path).unwrap()[..4], b"MThd");
        std::fs::remove_dir_all(&folder).unwrap();

        let error = app
            .invoke(
                "export_score",
                json!({ "kind": "pdf", "instrument": "alto", "path": "nowhere" }),
            )
            .unwrap_err();
        assert!(error
            .as_str()
            .unwrap()
            .contains("'pdf' is not a kind of file"));
    }

    #[test]
    fn the_chord_chart_is_read_corrected_and_saved_through_the_commands() {
        use crate::chart::tests::{band_session, TURNAROUND};

        let app = TestApp::start();
        app.app
            .state::<Workspace>()
            .replace(band_session(&TURNAROUND));

        // The chart needs the recording only: no notes have been found.
        let view = app
            .invoke("chord_chart", json!({ "instrument": "alto" }))
            .unwrap();
        assert_eq!(view["title"], json!("Changes"));
        assert_eq!(view["instrument"], json!("alto"));
        assert_eq!(view["key"], json!("A major"));
        assert_eq!(view["sounding_key"], json!("C major"));
        assert_eq!(view["bars_per_line"], json!(4));
        let bars = view["bars"].as_array().unwrap();
        assert_eq!(bars.len(), 8);
        for field in [
            "number",
            "start",
            "end",
            "chord",
            "repeats",
            "sure",
            "unsure",
            "alternatives",
        ] {
            assert!(!bars[0][field].is_null(), "a bar has no '{field}'");
        }
        let chord = &view["chords"][bars[0]["chord"].as_u64().unwrap() as usize];
        assert_eq!(chord["symbol"], json!("Bm7"));
        assert_eq!(chord["sounds"], json!("Dm7"));
        assert_eq!(chord["numeral"], json!("ii7"));
        assert_eq!(chord["chord"], json!({ "root": 2, "quality": "m7" }));
        assert!(!chord["keys"][0]["midi"].is_null());
        assert!(!chord["keys"][0]["hand"].is_null());

        let in_g = app
            .invoke(
                "adjust_chart",
                json!({ "change": { "kind": "key", "key": "G major" }, "instrument": "concert" }),
            )
            .unwrap();
        assert_eq!(in_g["key"], json!("G major"));
        assert_eq!(in_g["key_worked_out"], json!(false));
        let moved = app
            .invoke(
                "adjust_chart",
                json!({ "change": { "kind": "move_bar_line", "beats": -1 }, "instrument": "concert" }),
            )
            .unwrap();
        assert_eq!(moved["bar_line_worked_out"], json!(false));
        for change in [
            json!({ "kind": "tempo", "bpm": 120 }),
            json!({ "kind": "beats_per_bar", "beats": 4 }),
            json!({ "kind": "key", "key": null }),
            json!({ "kind": "work_out" }),
        ] {
            app.invoke(
                "adjust_chart",
                json!({ "change": change, "instrument": "concert" }),
            )
            .unwrap();
        }
        let error = app
            .invoke(
                "adjust_chart",
                json!({ "change": { "kind": "tempo", "bpm": 900 }, "instrument": "concert" }),
            )
            .unwrap_err();
        assert!(error.as_str().unwrap().contains("between 40 and 260"));

        let folder =
            std::env::temp_dir().join(format!("muse-chart-command-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("changes.txt");
        let said = app
            .invoke(
                "export_chart",
                json!({ "kind": "text", "instrument": "concert", "path": path }),
            )
            .unwrap();
        assert_eq!(said, json!("Saved changes.txt"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("| Dm7   | G7    | Cmaj7 | Am7   |"));
        std::fs::remove_dir_all(&folder).unwrap();

        let error = app
            .invoke(
                "export_chart",
                json!({ "kind": "midi", "instrument": "concert", "path": "nowhere" }),
            )
            .unwrap_err();
        assert!(error
            .as_str()
            .unwrap()
            .contains("'midi' is not a kind of file"));
    }

    #[test]
    fn nothing_works_without_a_recording() {
        for (command, arguments) in [
            ("find_notes", json!({})),
            ("make_spectrogram", json!({})),
            ("edit_notes", json!({ "change": { "kind": "restore" } })),
            ("adjust_grid", json!({ "change": { "kind": "reset" } })),
            ("lead_sheet", json!({ "instrument": "alto" })),
            ("chord_chart", json!({ "instrument": "alto" })),
            (
                "adjust_chart",
                json!({ "change": { "kind": "work_out" }, "instrument": "alto" }),
            ),
            (
                "export_chart",
                json!({ "kind": "text", "instrument": "alto", "path": "nowhere" }),
            ),
        ] {
            let error = invoke(command, arguments).unwrap_err();
            assert!(
                error
                    .as_str()
                    .is_some_and(|text| text.contains("recording")),
                "{command}: {error}"
            );
        }
        let error = invoke("open_recording", json!({ "path": "/no/such/file.mp3" })).unwrap_err();
        assert!(error.as_str().is_some_and(|text| !text.is_empty()));
    }

    #[test]
    fn fetch_youtube_refuses_what_is_not_a_video_link() {
        let error = invoke(
            "fetch_youtube",
            json!({ "link": "https://example.com/song" }),
        )
        .unwrap_err();
        assert!(
            error
                .as_str()
                .unwrap()
                .contains("not a link to a YouTube video"),
            "{error}"
        );
    }
}
