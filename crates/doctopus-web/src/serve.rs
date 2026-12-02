//! The web app served from this computer, for `doctopus view`.
//!
//! [`Server`] serves the page in `www/`, built into the program, together
//! with one document's conversion, on 127.0.0.1 only. The page is marked
//! `data-served`, so it asks this server for the conversion instead of
//! converting in WebAssembly:
//!
//! - `api/hello`: the version and the formats read, as JSON.
//! - `api/state`: `{"generation": N, "error": ...}`. Asking converts the
//!   file again when it has changed. `generation` counts the conversions
//!   that worked; `error` says why the latest attempt failed, if it did,
//!   while the page goes on showing the last conversion that worked.
//! - `api/conversion`: that conversion's generation, its manifest and the
//!   HTML of each Markdown file, as JSON.
//! - `api/files/N/PATH`: a file of conversion N, gone once a newer one
//!   exists.
//! - `api/zip`: every file of the conversion in one zip file.
//!
//! Each address starts with a random token (`/3f9a…/`), and requests must
//! name this server as their host, so that neither other users of the
//! computer nor web pages (through DNS rebinding) can read the document.

use std::collections::BTreeMap;
use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::io::{self, BufRead as _, BufReader, Read as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use std::{fs, thread};

use serde::Serialize;

use crate::{Conversion, Manifest, VERSION, formats, html};

/// The page, marked as served from here.
const INDEX: &str = include_str!("../www/index.html");
/// The root element as `www/index.html` writes it.
const ROOT: &str = "<html lang=\"en\">";
/// The page's other files, by name, with their media types. `worker.js`
/// and the WebAssembly module are not needed here.
const ASSETS: [(&str, &str, &[u8]); 3] = [
    (
        "app.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../www/app.js"),
    ),
    (
        "style.css",
        "text/css; charset=utf-8",
        include_bytes!("../www/style.css"),
    ),
    (
        "icon.svg",
        "image/svg+xml",
        include_bytes!("../www/icon.svg"),
    ),
];

/// How often, at most, the file is checked for changes.
const CHECK_EVERY: Duration = Duration::from_millis(250);
/// The longest request head read.
const MAX_HEAD: usize = 16 * 1024;

/// Converts the document again, after its file has changed. Fails with the
/// message to show on the page.
pub type Convert = Box<dyn FnMut() -> Result<Conversion, String> + Send>;

/// A web server for one document, listening on 127.0.0.1.
#[derive(Debug)]
pub struct Server {
    listener: TcpListener,
    token: String,
}

impl Server {
    /// Listen on `port` of 127.0.0.1; 0 takes any free port.
    pub fn bind(port: u16) -> io::Result<Self> {
        Ok(Self {
            listener: TcpListener::bind((Ipv4Addr::LOCALHOST, port))?,
            token: token(),
        })
    }

    /// The page's address.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/{}/", self.port(), self.token)
    }

    fn port(&self) -> u16 {
        self.listener.local_addr().map_or(0, |addr| addr.port())
    }

    /// Serve `first`, the conversion of the file at `watched`, until the
    /// process ends. `convert` converts the file again when it changes.
    pub fn serve(self, watched: PathBuf, first: Conversion, convert: Convert) -> io::Result<()> {
        let port = self.port();
        let shared = Arc::new(Shared {
            hosts: [format!("127.0.0.1:{port}"), format!("localhost:{port}")],
            token: self.token,
            state: Mutex::new(State {
                generation: 1,
                conversion: Arc::new(first),
                error: None,
                stamp: stamp(&watched),
                checked: Instant::now(),
                watched,
                convert,
            }),
        });
        for stream in self.listener.incoming() {
            match stream {
                Ok(stream) => {
                    let shared = Arc::clone(&shared);
                    thread::spawn(move || {
                        // A browser that goes away mid-request is no error.
                        let _ = handle(&shared, stream);
                    });
                }
                // Out of file descriptors, for one: wait for some to close.
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
        Ok(())
    }
}

/// What every connection shares.
struct Shared {
    /// The `Host` headers accepted.
    hosts: [String; 2],
    token: String,
    state: Mutex<State>,
}

/// The conversion served, and what is needed to keep it current.
struct State {
    /// Conversions that worked so far; the page asks for files by it.
    generation: u64,
    conversion: Arc<Conversion>,
    /// Why the latest conversion failed, when it did.
    error: Option<String>,
    /// The file's modification time and size when last converted.
    stamp: Option<(SystemTime, u64)>,
    checked: Instant,
    watched: PathBuf,
    convert: Convert,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The state, after converting the file again if it has changed.
    fn current(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        if state.checked.elapsed() < CHECK_EVERY {
            return state;
        }
        state.checked = Instant::now();
        let now = stamp(&state.watched);
        if now == state.stamp {
            return state;
        }
        state.stamp = now;
        match panic::catch_unwind(AssertUnwindSafe(|| (state.convert)())) {
            Ok(Ok(conversion)) => {
                state.generation += 1;
                state.conversion = Arc::new(conversion);
                state.error = None;
            }
            Ok(Err(err)) => state.error = Some(err),
            Err(_) => state.error = Some("doctopus crashed converting the file".into()),
        }
        state
    }

    /// The current conversion and its generation, without checking the
    /// file.
    fn conversion(&self) -> (u64, Arc<Conversion>) {
        let state = self.state();
        (state.generation, Arc::clone(&state.conversion))
    }
}

/// A random token for the page's address, 128 bits from the keys the
/// standard library draws from the operating system for hash maps.
fn token() -> String {
    let keys = RandomState::new();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    (0..2u8)
        .map(|half| {
            let mut hasher = keys.build_hasher();
            hasher.write_u8(half);
            hasher.write_u128(nanos);
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// One request.
#[derive(Debug, Default, PartialEq)]
struct Request {
    method: String,
    /// The path and query, as sent.
    target: String,
    host: Option<String>,
}

fn handle(shared: &Shared, mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let request = read_request(&mut BufReader::new(stream.try_clone()?))?;
    let response = respond(shared, &request);
    response.write(&mut stream, request.method == "HEAD")
}

/// Read a request head; bodies are not needed.
fn read_request(reader: &mut impl io::BufRead) -> io::Result<Request> {
    let mut head = reader.take(MAX_HEAD as u64);
    let mut request = Request::default();
    let mut line = String::new();
    let mut first = true;
    loop {
        line.clear();
        if head.read_line(&mut line)? == 0 {
            break;
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if first {
            let mut words = line.split(' ');
            request.method = words.next().unwrap_or_default().to_string();
            request.target = words.next().unwrap_or_default().to_string();
            first = false;
        } else if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("host")
        {
            request.host = Some(value.trim().to_string());
        }
    }
    Ok(request)
}

fn respond(shared: &Shared, request: &Request) -> Response {
    if !matches!(request.method.as_str(), "GET" | "HEAD") {
        return Response::text(405, "only GET and HEAD are served");
    }
    let host_known = request
        .host
        .as_deref()
        .is_some_and(|host| shared.hosts.iter().any(|h| h.eq_ignore_ascii_case(host)));
    if !host_known {
        return Response::text(403, "unknown host");
    }
    let path = request.target.split(['?', '#']).next().unwrap_or_default();
    let Some(rest) = path
        .strip_prefix('/')
        .and_then(|path| path.strip_prefix(shared.token.as_str()))
    else {
        return Response::not_found();
    };
    match rest {
        "" => Response::redirect(format!("/{}/", shared.token)),
        "/" | "/index.html" => Response::page(),
        _ => match rest.strip_prefix('/') {
            Some(path) => route(shared, path),
            None => Response::not_found(),
        },
    }
}

/// Answer for `path`, below the token.
fn route(shared: &Shared, path: &str) -> Response {
    if let Some((_, content_type, bytes)) = ASSETS.iter().find(|(name, ..)| *name == path) {
        return Response::new(200, content_type, bytes.to_vec());
    }
    match path {
        "api/hello" => Response::json(&format!(
            "{{\"version\":{},\"formats\":{}}}",
            serde_json::to_string(VERSION).unwrap_or_default(),
            formats()
        )),
        "api/state" => {
            #[derive(Serialize)]
            struct Reply<'a> {
                generation: u64,
                error: Option<&'a str>,
            }
            let state = shared.current();
            Response::json(&to_json(&Reply {
                generation: state.generation,
                error: state.error.as_deref(),
            }))
        }
        "api/conversion" => {
            #[derive(Serialize)]
            struct Reply<'a> {
                generation: u64,
                manifest: &'a Manifest,
                html: BTreeMap<&'a str, String>,
            }
            let (generation, conversion) = shared.conversion();
            let html = conversion
                .markdown_paths()
                .filter_map(|path| Some((path, conversion.html(path)?)))
                .collect();
            Response::json(&to_json(&Reply {
                generation,
                manifest: &conversion.manifest,
                html,
            }))
        }
        "api/zip" => match shared.conversion().1.zip() {
            Ok(zip) => Response::new(200, "application/zip", zip),
            Err(err) => Response::text(500, &err),
        },
        _ => {
            let Some((generation, file)) = path
                .strip_prefix("api/files/")
                .and_then(|rest| rest.split_once('/'))
            else {
                return Response::not_found();
            };
            let (current, conversion) = shared.conversion();
            if generation.parse() != Ok(current) {
                return Response::text(
                    404,
                    "the file has changed since; ask for the new conversion",
                );
            }
            match conversion.file(&html::percent_decoded(file)) {
                Some(bytes) => Response::new(200, "application/octet-stream", bytes.to_vec()),
                None => Response::not_found(),
            }
        }
    }
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// A response, always the last on its connection.
#[derive(Debug)]
struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    location: Option<String>,
}

impl Response {
    fn new(status: u16, content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type,
            body,
            location: None,
        }
    }

    fn page() -> Self {
        let page = INDEX.replacen(ROOT, "<html lang=\"en\" data-served>", 1);
        Self::new(200, "text/html; charset=utf-8", page.into_bytes())
    }

    fn json(json: &str) -> Self {
        Self::new(200, "application/json", json.as_bytes().to_vec())
    }

    fn text(status: u16, text: &str) -> Self {
        Self::new(
            status,
            "text/plain; charset=utf-8",
            format!("{text}\n").into_bytes(),
        )
    }

    fn not_found() -> Self {
        Self::text(404, "not found")
    }

    fn redirect(location: String) -> Self {
        Self {
            location: Some(location),
            ..Self::text(308, "moved")
        }
    }

    fn reason(&self) -> &'static str {
        match self.status {
            200 => "OK",
            308 => "Permanent Redirect",
            403 => "Forbidden",
            404 => "Not Found",
            405 => "Method Not Allowed",
            _ => "Internal Server Error",
        }
    }

    fn write(&self, out: &mut impl io::Write, head_only: bool) -> io::Result<()> {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\n\
             Content-Type: {}\r\n\
             Content-Length: {}\r\n\
             Cache-Control: no-store\r\n\
             X-Content-Type-Options: nosniff\r\n\
             Referrer-Policy: no-referrer\r\n\
             Cross-Origin-Resource-Policy: same-origin\r\n\
             Connection: close\r\n",
            self.status,
            self.reason(),
            self.content_type,
            self.body.len()
        );
        // The page carries its own policy; nothing else is a page.
        if !self.content_type.starts_with("text/html") {
            head.push_str("Content-Security-Policy: default-src 'none'; sandbox\r\n");
        }
        if self.status == 405 {
            head.push_str("Allow: GET, HEAD\r\n");
        }
        if let Some(location) = &self.location {
            head.push_str(&format!("Location: {location}\r\n"));
        }
        head.push_str("\r\n");
        out.write_all(head.as_bytes())?;
        if !head_only {
            out.write_all(&self.body)?;
        }
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn shared(text: &str) -> Shared {
        Shared {
            hosts: ["127.0.0.1:9".into(), "localhost:9".into()],
            token: "t0k3n".into(),
            state: Mutex::new(State {
                generation: 1,
                conversion: Arc::new(Conversion::new(text.as_bytes(), "notes.txt").unwrap()),
                error: None,
                stamp: None,
                checked: Instant::now(),
                watched: PathBuf::from("does-not-exist"),
                convert: Box::new(|| Err("cannot read".into())),
            }),
        }
    }

    fn get(shared: &Shared, target: &str) -> (u16, String) {
        let request = Request {
            method: "GET".into(),
            target: target.into(),
            host: Some("127.0.0.1:9".into()),
        };
        let response = respond(shared, &request);
        (
            response.status,
            String::from_utf8_lossy(&response.body).into_owned(),
        )
    }

    #[test]
    fn the_page_is_served_below_the_token() {
        assert!(INDEX.contains(ROOT), "index.html no longer has {ROOT}");
        let shared = shared("# Notes\n");
        let (status, page) = get(&shared, "/t0k3n/");
        assert_eq!(status, 200);
        assert!(page.contains("<html lang=\"en\" data-served>"), "{page}");
        assert_eq!(get(&shared, "/t0k3n/app.js?v=dev").0, 200);
        assert_eq!(get(&shared, "/t0k3n").0, 308);
        for target in [
            "/",
            "/app.js",
            "/t0k3",
            "/t0k3nx/",
            "/other/t0k3n/",
            "/t0k3n/worker.js",
        ] {
            assert_eq!(get(&shared, target).0, 404, "{target}");
        }
    }

    #[test]
    fn only_this_server_is_a_host() {
        let shared = shared("x");
        for host in [None, Some("evil.example:9"), Some("127.0.0.1:10")] {
            let request = Request {
                method: "GET".into(),
                target: "/t0k3n/".into(),
                host: host.map(Into::into),
            };
            assert_eq!(respond(&shared, &request).status, 403, "{host:?}");
        }
        let post = Request {
            method: "POST".into(),
            target: "/t0k3n/".into(),
            host: Some("LOCALHOST:9".into()),
        };
        assert_eq!(respond(&shared, &post).status, 405);
    }

    #[test]
    fn the_conversion_and_its_files_are_served() {
        let shared = shared("# Notes <b>\n");
        let (status, json) = get(&shared, "/t0k3n/api/conversion");
        assert_eq!(status, 200);
        let reply: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(reply["generation"], 1);
        assert_eq!(reply["manifest"]["files"][0]["path"], "notes.md");
        assert!(
            reply["html"]["notes.md"]
                .as_str()
                .unwrap()
                .contains("# Notes &lt;b&gt;")
        );
        let (status, markdown) = get(&shared, "/t0k3n/api/files/1/notes%2Emd");
        assert_eq!(status, 200);
        assert!(
            markdown.starts_with("---\nsource: notes.txt\n"),
            "{markdown}"
        );
        assert_eq!(get(&shared, "/t0k3n/api/files/2/notes.md").0, 404);
        assert_eq!(get(&shared, "/t0k3n/api/files/1/other.md").0, 404);
        assert!(get(&shared, "/t0k3n/api/zip").1.starts_with("PK"));
        let (_, hello) = get(&shared, "/t0k3n/api/hello");
        assert!(hello.contains("\"docx\""), "{hello}");
    }

    #[test]
    fn a_failed_conversion_keeps_the_last_one() {
        let shared = shared("x");
        // The file "changed": it is gone, and converting it fails.
        shared.state().stamp = Some((SystemTime::UNIX_EPOCH, 1));
        shared.state().checked = Instant::now() - CHECK_EVERY;
        let (_, json) = get(&shared, "/t0k3n/api/state");
        assert_eq!(json, "{\"generation\":1,\"error\":\"cannot read\"}");
        assert_eq!(get(&shared, "/t0k3n/api/files/1/notes.md").0, 200);
    }

    #[test]
    fn request_heads_are_read() {
        let head = "GET /t0k3n/api/state HTTP/1.1\r\nhost: localhost:9\r\nAccept: */*\r\n\r\nbody";
        let request = read_request(&mut Cursor::new(head)).unwrap();
        assert_eq!(
            request,
            Request {
                method: "GET".into(),
                target: "/t0k3n/api/state".into(),
                host: Some("localhost:9".into()),
            }
        );
        let mut out = Vec::new();
        Response::redirect("/t0k3n/".into())
            .write(&mut out, true)
            .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.starts_with("HTTP/1.1 308 Permanent Redirect\r\n"),
            "{out}"
        );
        assert!(out.contains("Location: /t0k3n/\r\n"), "{out}");
        assert!(out.ends_with("\r\n\r\n"), "{out}");
        assert_ne!(token(), token());
        assert_eq!(token().len(), 32);
    }
}
