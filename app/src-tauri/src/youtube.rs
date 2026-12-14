//! Fetching the sound of a YouTube video as an MP3, so that it can be opened like any other.
//!
//! This uses yt-dlp, the command-line program, installed on this machine by the user (for
//! example `brew install yt-dlp`), and ffmpeg, which yt-dlp uses to make the MP3. Muse bundles
//! neither: yt-dlp has to keep up with changes to YouTube, and `brew upgrade` is how it does.
//! No API key or sign-in is needed for a public video.
//!
//! An application started from the Dock does not get the shell's `PATH`, so the programs are
//! looked for in Homebrew's folders as well as on `PATH`.
//!
//! This is for the user's own practice on their own machine: YouTube's terms do not allow
//! downloading where YouTube offers no download button.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The longest video fetched, in seconds. Longer ones would take minutes to analyse.
pub const LONGEST_SECONDS: u32 = 20 * 60;

/// Folders a program may be in besides those on `PATH`: Homebrew's, on Apple silicon and on
/// Intel.
const EXTRA_FOLDERS: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

/// Why the sound of a video could not be fetched. Each says what to do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YoutubeError {
    /// The text is not a link to a YouTube video.
    NotALink,
    /// yt-dlp is not installed, or not where Muse looks.
    NoYtDlp,
    /// ffmpeg is not installed, or not where Muse looks.
    NoFfmpeg,
    /// The video is longer than [`LONGEST_SECONDS`], or is a live stream.
    TooLong,
    /// yt-dlp ran and failed; its own explanation.
    Failed(String),
}

impl fmt::Display for YoutubeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            YoutubeError::NotALink => write!(
                f,
                "That is not a link to a YouTube video. Copy the address of the video's page, \
                 for example https://www.youtube.com/watch?v=…"
            ),
            YoutubeError::NoYtDlp => write!(
                f,
                "Fetching from YouTube needs the program yt-dlp, which is not installed. \
                 Install it with: brew install yt-dlp"
            ),
            YoutubeError::NoFfmpeg => write!(
                f,
                "Fetching from YouTube needs the program ffmpeg to make the MP3, and it is not \
                 installed. Install it with: brew install ffmpeg"
            ),
            YoutubeError::TooLong => write!(
                f,
                "That video is longer than {} minutes, or is a live stream. Choose a shorter one.",
                LONGEST_SECONDS / 60
            ),
            YoutubeError::Failed(why) => write!(
                f,
                "The video's sound could not be fetched: {why} If this keeps happening, YouTube \
                 may have changed; brew upgrade yt-dlp usually fixes it."
            ),
        }
    }
}

impl std::error::Error for YoutubeError {}

/// The link, tidied, if it is the address of a YouTube video: on youtube.com (including its
/// `www.`, `m.` and `music.` forms) or youtu.be, over https or http.
pub fn video_link(text: &str) -> Option<String> {
    let link = text.trim();
    let rest = link
        .strip_prefix("https://")
        .or_else(|| link.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let path = &rest[host.len()..];
    let video = match host.as_str() {
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            path.starts_with("/watch?")
                || path.starts_with("/shorts/")
                || path.starts_with("/live/")
        }
        "youtu.be" => path.len() > 1,
        _ => false,
    };
    let plain = !link.chars().any(|c| c.is_whitespace() || c.is_control());
    (video && plain).then(|| link.to_string())
}

/// The folders to look for programs in: `PATH`, then Homebrew's.
fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    for extra in EXTRA_FOLDERS {
        let extra = PathBuf::from(extra);
        if !folders.contains(&extra) {
            folders.push(extra);
        }
    }
    folders
}

/// The first of `folders` that holds a program called `name`.
fn find_in(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    folders
        .iter()
        .map(|folder| folder.join(name))
        .find(|path| path.is_file())
}

/// Fetches the sound of the video at `link` into `folder` as an MP3 named after the video's
/// title, and answers with the MP3's path. A video already fetched is not fetched again.
///
/// # Errors
///
/// See [`YoutubeError`].
pub fn fetch_audio(link: &str, folder: &Path) -> Result<PathBuf, YoutubeError> {
    let link = video_link(link).ok_or(YoutubeError::NotALink)?;
    let folders = folders();
    let yt_dlp = find_in("yt-dlp", &folders).ok_or(YoutubeError::NoYtDlp)?;
    let ffmpeg = find_in("ffmpeg", &folders).ok_or(YoutubeError::NoFfmpeg)?;
    run(&yt_dlp, &ffmpeg, &folders, &link, folder)
}

/// Runs yt-dlp. A function of its own so that the tests can run a stand-in for it.
fn run(
    yt_dlp: &Path,
    ffmpeg: &Path,
    folders: &[PathBuf],
    link: &str,
    folder: &Path,
) -> Result<PathBuf, YoutubeError> {
    std::fs::create_dir_all(folder)
        .map_err(|error| YoutubeError::Failed(format!("{}: {error}.", folder.display())))?;
    let path: OsString = std::env::join_paths(folders).unwrap_or_default();
    let output = Command::new(yt_dlp)
        .env("PATH", path)
        .arg("--no-playlist")
        .args([
            "--extract-audio",
            "--audio-format",
            "mp3",
            "--audio-quality",
            "0",
        ])
        .arg("--ffmpeg-location")
        .arg(ffmpeg)
        .args([
            "--match-filter",
            &format!("!is_live & duration <=? {LONGEST_SECONDS}"),
        ])
        .arg("--paths")
        .arg(folder)
        .args(["--output", "%(title).120B.%(ext)s"])
        .args(["--no-simulate", "--print", "after_move:filepath"])
        .args(["--no-progress", "--no-warnings"])
        // The link comes last, after `--`, so that nothing in it is read as an option.
        .arg("--")
        .arg(link)
        .output()
        .map_err(|error| YoutubeError::Failed(format!("yt-dlp could not be started: {error}.")))?;

    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let why = said
            .lines()
            .rev()
            .find(|line| line.contains("ERROR"))
            .or_else(|| said.lines().rev().find(|line| !line.trim().is_empty()))
            .map(|line| line.trim_start_matches("ERROR:").trim().to_string())
            .unwrap_or_else(|| format!("yt-dlp stopped ({})", output.status));
        let why = if why.ends_with('.') {
            why
        } else {
            format!("{why}.")
        };
        return Err(YoutubeError::Failed(why));
    }
    // With the filter, a video that is too long is skipped without an error and prints
    // nothing.
    let printed = String::from_utf8_lossy(&output.stdout);
    let mp3 = printed
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(PathBuf::from)
        .ok_or(YoutubeError::TooLong)?;
    if mp3.is_file() {
        Ok(mp3)
    } else {
        Err(YoutubeError::Failed(format!(
            "yt-dlp said it saved {}, but there is no such file.",
            mp3.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn video_links_are_told_from_other_text() {
        for good in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "  https://youtube.com/watch?v=abc&t=42s ",
            "http://m.youtube.com/watch?v=abc",
            "https://music.youtube.com/watch?v=abc&list=xyz",
            "https://youtu.be/abc?si=123",
            "https://www.youtube.com/shorts/abc",
            "https://WWW.YouTube.com/watch?v=abc",
        ] {
            assert_eq!(video_link(good).as_deref(), Some(good.trim()), "{good}");
        }
        for bad in [
            "",
            "dQw4w9WgXcQ",
            "www.youtube.com/watch?v=abc",
            "https://www.youtube.com/",
            "https://www.youtube.com/@channel",
            "https://youtu.be/",
            "https://youtube.com.evil.example/watch?v=abc",
            "https://evil.example/?https://www.youtube.com/watch?v=abc",
            "ftp://youtube.com/watch?v=abc",
            "https://www.youtube.com/watch?v=abc --exec rm",
            "--exec https://www.youtube.com/watch?v=abc",
        ] {
            assert_eq!(video_link(bad), None, "{bad}");
        }
    }

    #[test]
    fn programs_are_found_on_the_path_or_in_homebrews_folders() {
        let found = folders();
        assert!(found.contains(&PathBuf::from("/opt/homebrew/bin")));
        assert!(found.contains(&PathBuf::from("/usr/local/bin")));
        assert_eq!(
            find_in("sh", &[PathBuf::from("/bin")]),
            Some(PathBuf::from("/bin/sh"))
        );
        assert_eq!(find_in("no-such-program-muse", &found), None);
    }

    #[test]
    fn a_bad_link_is_refused_before_anything_runs() {
        let error = fetch_audio("not a link", Path::new("/nowhere")).unwrap_err();
        assert_eq!(error, YoutubeError::NotALink);
        assert!(error.to_string().contains("youtube.com/watch"));
        assert!(YoutubeError::NoYtDlp
            .to_string()
            .contains("brew install yt-dlp"));
    }

    /// A stand-in for yt-dlp: a shell script that does what the test says.
    fn stand_in(folder: &Path, script: &str) -> PathBuf {
        std::fs::create_dir_all(folder).unwrap();
        let path = folder.join("yt-dlp");
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("muse-youtube-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn the_saved_mp3_is_the_path_yt_dlp_prints_and_the_link_comes_after_the_options() {
        let folder = scratch("saved");
        // Writes its arguments beside the MP3 it pretends to make, and prints the MP3's path.
        let program = stand_in(
            &folder,
            r#"out=""; prev=""
for a in "$@"; do [ "$prev" = "--paths" ] && out="$a"; prev="$a"; done
printf '%s\n' "$@" > "$out/arguments.txt"
: > "$out/A tune.mp3"
echo "$out/A tune.mp3""#,
        );
        let saved = folder.join("saved");
        let link = "https://youtu.be/abc";
        let mp3 = run(&program, Path::new("/bin/ffmpeg"), &folders(), link, &saved).unwrap();
        assert_eq!(mp3, saved.join("A tune.mp3"));

        let arguments = std::fs::read_to_string(saved.join("arguments.txt")).unwrap();
        let arguments: Vec<&str> = arguments.lines().collect();
        assert_eq!(&arguments[arguments.len() - 2..], ["--", link]);
        for wanted in ["--no-playlist", "--extract-audio", "mp3", "/bin/ffmpeg"] {
            assert!(arguments.contains(&wanted), "{wanted} in {arguments:?}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn yt_dlps_error_is_passed_on_and_silence_means_too_long() {
        let folder = scratch("errors");
        let failing = stand_in(
            &folder,
            "echo '[youtube] abc: Downloading webpage' >&2\necho 'ERROR: [youtube] abc: Video unavailable' >&2\nexit 1",
        );
        let error = run(
            &failing,
            Path::new("/bin/ffmpeg"),
            &folders(),
            "https://youtu.be/abc",
            &folder,
        )
        .unwrap_err();
        assert_eq!(
            error,
            YoutubeError::Failed("[youtube] abc: Video unavailable.".to_string())
        );
        assert!(error.to_string().contains("brew upgrade yt-dlp"));

        let silent = stand_in(&folder, "exit 0");
        let error = run(
            &silent,
            Path::new("/bin/ffmpeg"),
            &folders(),
            "https://youtu.be/abc",
            &folder,
        )
        .unwrap_err();
        assert_eq!(error, YoutubeError::TooLong);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
