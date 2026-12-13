//! The Tauri commands: what the front end can call with `invoke`.
//!
//! Each command hands straight over to a function in [`crate::chords`], which is where the
//! work and its documentation are. The only thing added here is that an error crosses to the
//! front end as its message, a plain sentence the screen can show.
//!
//! The front end calls these by name with the arguments as an object, for example
//! `invoke('identify_chord', { notes: [48, 52, 55, 57], key: 'C major' })`.

use crate::chords::{
    self, BuiltChord, ChordOptions, ChordRef, Identified, NamedChord, PianoKey, Suggested,
};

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

/// Chords that could follow a progression in a key, with reasons. See
/// [`chords::suggest_chords`].
#[tauri::command]
pub fn suggest_chords(key: String, progression: Vec<ChordRef>) -> Result<Vec<Suggested>, String> {
    chords::suggest_chords(&key, &progression).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    //! These tests call the commands the way the web view does: by name, with JSON arguments,
    //! through Tauri's command handler. They catch what calling the functions directly cannot:
    //! a command missing from the handler, or an argument under a name the front end does not
    //! use.

    use serde_json::{json, Value};
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{get_ipc_response, mock_builder, mock_context, noop_assets, INVOKE_KEY};
    use tauri::webview::InvokeRequest;
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    /// Calls a command as the front end would and returns what it would receive.
    fn invoke(command: &str, arguments: Value) -> Result<Value, Value> {
        let app = mock_builder()
            .invoke_handler(crate::invoke_handler())
            .build(mock_context(noop_assets()))
            .expect("the test app should build");
        let webview = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
            .build()
            .expect("the test window should open");
        let request = InvokeRequest {
            cmd: command.to_string(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().expect("a valid address"),
            body: InvokeBody::Json(arguments),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(&webview, request)
            .map(|body| body.deserialize::<Value>().expect("a JSON answer"))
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
}
