//! The Muse desktop application: a Tauri shell around the Muse crates.
//!
//! The window is a web view showing the files in `app/ui`. Those files draw the screens and
//! forward input; they hold no music logic. Everything they show comes from the commands in
//! [`commands`], which in turn call the plain functions in [`chords`].
//!
//! So far the application has one working screen, Chords: the piano keyboard visualiser,
//! chord identification, the chord builder, a progression and next-chord suggestions.
//! Transcribe and Score are placeholders in the navigation.

pub mod chords;
pub mod commands;

/// The handler that answers every command the front end can call.
///
/// It is a function of its own so that the tests can install exactly the handler the real
/// application uses.
pub fn invoke_handler<R: tauri::Runtime>(
) -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        commands::keyboard,
        commands::chord_options,
        commands::identify_chord,
        commands::build_chord,
        commands::roman_numerals,
        commands::suggest_chords,
    ]
}

/// Opens the application window and runs until it is closed.
///
/// # Panics
///
/// Panics if the window cannot be created, for example when the system has no web view.
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(invoke_handler())
        .run(tauri::generate_context!())
        .expect("Muse could not start");
}
