//! Starts the Muse desktop application.

// Without this, a release build on Windows would open a console window behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    muse_app::run();
}
