//! `muse`: a command-line front end for trying the Muse crates without the application.
//!
//! Each subcommand is a thin layer over the libraries: it reads arguments, calls them, and
//! prints the answer as plain text.

mod args;
mod chords;
mod commands;
mod detect;

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match commands::run(&arguments) {
        Ok(output) => {
            // Ignore a closed pipe, as when the output is piped into `head`.
            let _ = std::io::stdout().write_all(output.as_bytes());
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("muse: {message}");
            eprintln!("Run 'muse --help' to see how each command is used.");
            ExitCode::from(2)
        }
    }
}
