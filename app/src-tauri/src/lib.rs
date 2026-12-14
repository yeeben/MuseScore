//! The Muse desktop application: a Tauri shell around the Muse crates.
//!
//! The window is a web view showing the files in `app/ui`. Those files draw the screens and
//! forward input; they hold no music logic. Everything they show comes from the commands in
//! [`commands`], which in turn call the plain functions in [`chords`], [`transcribe`],
//! [`chart`] and [`score`].
//!
//! Chords is the piano keyboard visualiser, chord identification, the chord builder, a
//! progression and next-chord suggestions. Transcribe opens an MP3 of an alto saxophone,
//! shows it as a spectrogram, finds its notes and its beat, and lets both be corrected; its
//! work is in [`transcribe`]. Score shows the chords of the open recording as a chart, one
//! chord to a bar, for the chosen instrument; it follows the recording as it plays and saves
//! the chart as MusicXML, text or PDF. Its work is in [`chart`].
//!
//! Melody shows which notes go well with each chord of the Chords screen's progression, for
//! the chosen instrument; its work is in [`melody`].
//!
//! Transcribe can also fetch the recording from a YouTube link, with the user's own yt-dlp;
//! see [`youtube`]. That needs a computer, so the iPhone app leaves it out, and printing too.
//!
//! Every screen plays the same piano: keys rendered by [`piano`] from a SoundFont of a real
//! piano and played by the web view.
//!
//! [`score`] engraves the corrected notes as a lead sheet. No screen shows it any more: the
//! Score screen became the chord chart. Its commands are still answered.

pub mod chart;
pub mod chords;
pub mod commands;
pub mod guitar;
pub mod melody;
pub mod piano;
pub mod score;
pub mod transcribe;
pub mod youtube;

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
        commands::voice_progression,
        commands::suggest_chords,
        commands::backing,
        commands::melody_choices,
        commands::guitar_chords,
        commands::choose_recording,
        commands::fetch_youtube,
        commands::open_recording,
        commands::find_notes,
        commands::make_spectrogram,
        commands::spectrogram_cells,
        commands::recording_audio,
        commands::edit_notes,
        commands::adjust_grid,
        commands::chord_chart,
        commands::adjust_chart,
        commands::choose_chart_path,
        commands::export_chart,
        commands::lead_sheet,
        commands::choose_export_path,
        commands::export_score,
        commands::print_score,
        commands::piano_note,
        commands::platform,
    ]
}

/// Adds to a Tauri builder everything the commands need: the handler itself and the place
/// where the open recording is kept. The real application and the tests both start here.
pub fn prepare<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .manage(transcribe::Workspace::default())
        .manage(piano::PianoState::default())
        .invoke_handler(invoke_handler())
}

/// Opens the application window and runs until it is closed. On the iPhone this is where the
/// app starts.
///
/// # Panics
///
/// Panics if the window cannot be created, for example when the system has no web view.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    prepare(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .run(tauri::generate_context!())
        .expect("Muse could not start");
}
