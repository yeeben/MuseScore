//! Shows the Muse window's screens in an ordinary browser, for working on the front end.
//!
//! The real application is a Tauri window: `cargo run -p muse-app`. This is a stand-in for
//! development only. It serves the files in `app/ui` over HTTP and answers the same commands
//! the window would call, by running them through Tauri's test runtime, so a browser's
//! developer tools can be used on the screens.
//!
//! ```text
//! cargo run -p muse-app --example web_bridge -- [recording.mp3]
//! ```
//!
//! Then open <http://127.0.0.1:4174/>. A browser cannot show Muse's file dialog, so
//! "Choose MP3 file" answers with the recording named on the command line, and saving a
//! file writes it to the system's temporary folder.
//!
//! It listens on this machine only and handles one request at a time.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};

use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
use tauri::{WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const ADDRESS: &str = "127.0.0.1:4174";

/// What the page loads in place of Tauri's own bridge.
const SHIM: &str = r#"
window.__TAURI__ = { core: { invoke: async (command, args) => {
  const answer = await fetch('/__invoke/' + command, { method: 'POST', body: JSON.stringify(args || {}) });
  const binary = (answer.headers.get('content-type') || '').includes('octet-stream');
  if (!answer.ok) throw await answer.json();
  return binary ? answer.arrayBuffer() : answer.json();
} } };
"#;

fn main() {
    let recording = std::env::args().nth(1).map(|path| {
        std::fs::canonicalize(&path)
            .unwrap_or_else(|_| PathBuf::from(&path))
            .to_string_lossy()
            .into_owned()
    });
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");

    let app = muse_app::prepare(mock_builder())
        .build(mock_context(noop_assets()))
        .expect("the bridge app should build");
    let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .build()
        .expect("the bridge window should open");

    let listener = TcpListener::bind(ADDRESS).expect("the address should be free");
    println!("Muse front end at http://{ADDRESS}/");
    for stream in listener.incoming().flatten() {
        if let Err(error) = answer(stream, &ui, &window, recording.as_deref()) {
            eprintln!("request failed: {error}");
        }
    }
}

fn answer(
    mut stream: TcpStream,
    ui: &Path,
    window: &WebviewWindow<MockRuntime>,
    recording: Option<&str>,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let path = target.split('?').next().unwrap_or("/");

    if let Some(command) = path.strip_prefix("/__invoke/") {
        if method != "POST" {
            return send(
                &mut stream,
                "405 Method Not Allowed",
                "text/plain",
                b"POST only",
            );
        }
        if command == "choose_recording" {
            let chosen = serde_json::to_vec(&recording).unwrap_or_default();
            return send(&mut stream, "200 OK", "application/json", &chosen);
        }
        // There is no save dialog here either: exports go to the system's temporary folder.
        if command == "choose_export_path" || command == "choose_chart_path" {
            let holds = |word: &[u8]| body.windows(word.len()).any(|part| part == word);
            let ending = if holds(b"midi") {
                "mid"
            } else if holds(b"text") {
                "txt"
            } else {
                "musicxml"
            };
            let path = std::env::temp_dir().join(format!("muse-bridge-export.{ending}"));
            let chosen = serde_json::to_vec(&path.to_string_lossy()).unwrap_or_default();
            return send(&mut stream, "200 OK", "application/json", &chosen);
        }
        let arguments = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
        let request = InvokeRequest {
            cmd: command.to_string(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: "tauri://localhost".parse().expect("a valid address"),
            body: InvokeBody::Json(arguments),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        return match get_ipc_response(window, request) {
            Ok(InvokeResponseBody::Json(json)) => {
                send(&mut stream, "200 OK", "application/json", json.as_bytes())
            }
            Ok(InvokeResponseBody::Raw(bytes)) => {
                send(&mut stream, "200 OK", "application/octet-stream", &bytes)
            }
            Err(error) => send(
                &mut stream,
                "500 Internal Server Error",
                "application/json",
                error.to_string().as_bytes(),
            ),
        };
    }
    if path == "/__bridge.js" {
        return send(&mut stream, "200 OK", "text/javascript", SHIM.as_bytes());
    }

    // A file of the front end. Only plain names inside app/ui are served.
    let name = match path.trim_start_matches('/') {
        "" => "index.html",
        name => name,
    };
    let plain = name
        .split('/')
        .all(|part| !part.is_empty() && !part.starts_with('.'));
    let file = ui.join(name);
    let (true, Ok(mut contents)) = (plain, std::fs::read(&file)) else {
        return send(&mut stream, "404 Not Found", "text/plain", b"not found");
    };
    if name == "index.html" {
        // The page gets the application's own content security policy, so that anything the
        // policy would stop in the application is stopped here too. The one addition lets the
        // shim reach this server.
        let policy = std::fs::read(ui.join("../src-tauri/tauri.conf.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|config| {
                config["app"]["security"]["csp"]
                    .as_str()
                    .map(str::to_string)
            })
            .map(|policy| policy.replace("connect-src", "connect-src 'self'"))
            .map(|policy| {
                format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{policy}\">\n    ")
            })
            .unwrap_or_default();
        let page = String::from_utf8_lossy(&contents).replace(
            "<script type=\"module\"",
            &format!("{policy}<script src=\"/__bridge.js\"></script>\n    <script type=\"module\""),
        );
        contents = page.into_bytes();
    }
    let kind = match file.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    };
    send(&mut stream, "200 OK", kind, &contents)
}

fn send(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}
