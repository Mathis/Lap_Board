//! A small web server for phones and tablets in the same network: they open
//! http://<this computer>:<port> and see the live standings, every driver's
//! records and the last races. The app fills in the data (JSON) a few times
//! a second; the server only hands it out.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the website shows, kept up to date by the app.
#[derive(Default)]
pub struct WebData {
    pub live: String,
    pub stats: String,
    /// Everything the admin page can change (only handed out with the PIN).
    pub admin: String,
    /// The admin PIN (0 = admin access switched off).
    pub pin: u32,
    /// Changes sent from the admin page, waiting for the app to carry them out.
    pub queue: Vec<serde_json::Value>,
    /// Wrong PINs in a row (each one makes the next answer slower).
    pub bad_tries: u32,
    /// Test aid only: the admin page signs in by itself with this PIN.
    pub test_pin: Option<u32>,
    /// Folder with the car photos (served at /photo/<file>).
    pub photo_dir: Option<std::path::PathBuf>,
}

pub type Shared = Arc<Mutex<WebData>>;

/// Settings: on/off, the port and the admin PIN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WebSettings {
    pub enabled: bool,
    pub port: u16,
    /// Allow changing settings from the website (with the PIN).
    pub admin: bool,
    pub pin: u32,
}

impl Default for WebSettings {
    fn default() -> Self {
        WebSettings { enabled: false, port: 8080, admin: true, pin: 0 }
    }
}

/// A new random 4-digit PIN.
pub fn new_pin() -> u32 {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 ^ d.as_secs()).unwrap_or(4711);
    let mut x = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    x ^= x >> 29;
    1000 + (x % 9000) as u32
}

impl WebSettings {
    fn file() -> Option<std::path::PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(std::path::PathBuf::from(base).join("LapBoard").join("web.txt"))
    }

    pub fn load() -> WebSettings {
        let mut w = WebSettings::default();
        let Some(text) = Self::file().and_then(|p| std::fs::read_to_string(p).ok()) else { return w };
        for line in text.lines() {
            match line.split_once('\t') {
                Some(("enabled", v)) => w.enabled = v == "1",
                Some(("port", v)) => w.port = v.parse().unwrap_or(8080),
                Some(("admin", v)) => w.admin = v == "1",
                Some(("pin", v)) => w.pin = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        w
    }

    pub fn save(&self) {
        let Some(path) = Self::file() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let f = |b: bool| if b { 1 } else { 0 };
        let _ = std::fs::write(path, format!("enabled\t{}\nport\t{}\nadmin\t{}\npin\t{}\n", f(self.enabled), self.port, f(self.admin), self.pin));
    }
}

/// A running server; dropping it (or `stop`) ends it.
pub struct Server {
    stop: Arc<AtomicBool>,
    pub port: u16,
}

impl Server {
    /// Start listening on every network card of this computer.
    pub fn start(port: u16, data: Shared, local_only: bool) -> Result<Server, String> {
        let host = if local_only { "127.0.0.1" } else { "0.0.0.0" };
        let listener = TcpListener::bind((host, port)).map_err(|e| format!("Port {port} is not free: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        std::thread::Builder::new()
            .name("web".into())
            .spawn(move || {
                while !stop2.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let d = data.clone();
                            let _ = std::thread::Builder::new().name("web-client".into()).spawn(move || handle(stream, &d));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(40)),
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Server { stop, port })
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The addresses other devices can use (this computer in the local network).
pub fn addresses(port: u16) -> Vec<String> {
    let mut out = Vec::new();
    // The address used to reach other networks is the one the Wi-Fi/LAN knows (nothing is sent).
    if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
        if s.connect("192.168.0.1:80").is_ok() || s.connect("10.0.0.1:80").is_ok() {
            if let Ok(a) = s.local_addr() {
                if !a.ip().is_loopback() && !a.ip().is_unspecified() {
                    out.push(format!("http://{}:{}", a.ip(), port));
                }
            }
        }
    }
    out.push(format!("http://localhost:{port}"));
    out
}

/// A car photo from the photos folder. Only plain file names are allowed (no folders).
fn photo(name: &str, data: &Shared) -> Option<Vec<u8>> {
    let ok = !name.is_empty() && name.len() < 100 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !name.contains("..");
    if !ok {
        return None;
    }
    let dir = data.lock().ok()?.photo_dir.clone()?;
    std::fs::read(dir.join(name)).ok()
}

/// Read one request: the head and (for POST) the body, at most 64 KB.
fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let head_end = loop {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(k) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break k + 4;
        }
        if raw.len() > 65_536 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let len = head
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse::<usize>().ok()))
        .unwrap_or(0)
        .min(65_536);
    while raw.len() < head_end + len {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
    }
    let body = String::from_utf8_lossy(&raw[head_end..(head_end + len).min(raw.len())]).to_string();
    Some((head, body))
}

/// The admin part: check the PIN, then hand out the settings or queue a change.
fn admin_api(path: &str, body: &str, data: &Shared) -> (&'static str, Vec<u8>) {
    let req: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let pin = req.get("pin").and_then(|p| p.as_str().map(|s| s.trim().parse::<u32>().unwrap_or(0)).or(p.as_u64().map(|n| n as u32))).unwrap_or(0);
    let (ok, slow) = {
        let Ok(mut d) = data.lock() else { return ("500 Internal Server Error", Vec::new()) };
        let ok = d.pin != 0 && pin == d.pin;
        if ok {
            d.bad_tries = 0;
        } else {
            d.bad_tries = d.bad_tries.saturating_add(1);
        }
        (ok, d.bad_tries)
    };
    if !ok {
        // guessing gets slower and slower
        std::thread::sleep(Duration::from_millis((slow.min(10) as u64) * 400));
        return ("403 Forbidden", br#"{"ok":false,"error":"pin"}"#.to_vec());
    }
    let Ok(mut d) = data.lock() else { return ("500 Internal Server Error", Vec::new()) };
    match path {
        "/api/admin/state" => ("200 OK", d.admin.clone().into_bytes()),
        "/api/admin/do" => {
            if req.get("action").and_then(|a| a.as_str()).is_none() || d.queue.len() > 100 {
                return ("400 Bad Request", br#"{"ok":false}"#.to_vec());
            }
            d.queue.push(req);
            ("200 OK", br#"{"ok":true}"#.to_vec())
        }
        _ => ("404 Not Found", Vec::new()),
    }
}

fn handle(mut stream: TcpStream, data: &Shared) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_nonblocking(false);
    let Some((head, body)) = read_request(&mut stream) else { return };
    let mut first = head.split_whitespace();
    let method = first.next().unwrap_or("GET").to_string();
    let path = first.next().unwrap_or("/");
    let path = path.split('?').next().unwrap_or("/");
    let json = "application/json; charset=utf-8";
    let (status, ctype, body): (&str, &str, Vec<u8>) = match (method.as_str(), path) {
        (_, "/" | "/index.html") => ("200 OK", "text/html; charset=utf-8", page_html().into_bytes()),
        (_, "/admin") => {
            let mut html = fill_texts(include_str!("web_admin.html"));
            if let Some(p) = data.lock().ok().and_then(|d| d.test_pin) {
                html = html.replace("</head>", &format!("<script>sessionStorage.setItem('lapboard-pin','{p}')</script></head>"));
            }
            ("200 OK", "text/html; charset=utf-8", html.into_bytes())
        }
        (_, "/api/live") => ("200 OK", json, data.lock().map(|d| d.live.clone()).unwrap_or_default().into_bytes()),
        (_, "/api/stats") => ("200 OK", json, data.lock().map(|d| d.stats.clone()).unwrap_or_default().into_bytes()),
        ("POST", p) if p.starts_with("/api/admin/") => {
            let (s, b) = admin_api(p, &body, data);
            (s, json, b)
        }
        (_, p) if p.starts_with("/photo/") => match photo(&p[7..], data) {
            Some(bytes) => ("200 OK", "image/png", bytes),
            None => ("404 Not Found", "text/plain; charset=utf-8", b"Not found".to_vec()),
        },
        (_, "/favicon.ico") => ("204 No Content", "text/plain", Vec::new()),
        _ => ("404 Not Found", "text/plain; charset=utf-8", b"Not found".to_vec()),
    };
    // photos may be kept by the phone; everything else is always fresh
    let cache = if ctype.starts_with("image/") { "max-age=3600" } else { "no-store" };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: {cache}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

/// Text safe inside HTML.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The web page, with `{{Text}}` replaced by the text in the app's language.
pub fn page_html() -> String {
    fill_texts(include_str!("web_page.html"))
}

/// Replace every `{{Text}}` with the text in the app's language.
fn fill_texts(src: &str) -> String {
    let mut out = String::with_capacity(src.len() + 2000);
    let mut rest = src;
    while let Some(k) = rest.find("{{") {
        out.push_str(&rest[..k]);
        let after = &rest[k + 2..];
        match after.find("}}") {
            Some(e) => {
                out.push_str(&esc(&crate::i18n::tr(&after[..e])));
                rest = &after[e + 2..];
            }
            None => {
                out.push_str("{{");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    fn post(port: u16, path: &str, body: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(format!("POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn admin_needs_the_pin() {
        let data: Shared = Arc::new(Mutex::new(WebData { admin: "{\"drivers\":[]}".into(), pin: 4711, ..Default::default() }));
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let srv = Server::start(port, data.clone(), true).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(post(port, "/api/admin/state", r#"{"pin":"1234"}"#).starts_with("HTTP/1.1 403"));
        assert!(post(port, "/api/admin/state", r#"{"pin":"4711"}"#).ends_with("{\"drivers\":[]}"));
        assert!(post(port, "/api/admin/do", r#"{"pin":"4711","action":"new_session"}"#).contains("\"ok\":true"));
        assert!(post(port, "/api/admin/do", r#"{"pin":"0000","action":"new_session"}"#).starts_with("HTTP/1.1 403"));
        assert_eq!(data.lock().unwrap().queue.len(), 1);
        assert!(get(port, "/admin").contains("<html"));
        // no PIN set = admin switched off
        data.lock().unwrap().pin = 0;
        assert!(post(port, "/api/admin/state", r#"{"pin":"0"}"#).starts_with("HTTP/1.1 403"));
        srv.stop();
    }

    #[test]
    fn serves_page_and_data() {
        let data: Shared = Arc::new(Mutex::new(WebData { live: "{\"title\":\"RACE\"}".into(), stats: "{}".into(), ..Default::default() }));
        // find a free port
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let srv = Server::start(port, data.clone(), true).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let page = get(port, "/");
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.contains("<html") && !page.contains("{{"));
        let live = get(port, "/api/live");
        assert!(live.ends_with("{\"title\":\"RACE\"}"), "{live}");
        data.lock().unwrap().live = "{\"title\":\"NEW\"}".into();
        assert!(get(port, "/api/live?x=1").ends_with("{\"title\":\"NEW\"}"));
        assert!(get(port, "/nope").starts_with("HTTP/1.1 404"));
        srv.stop();
        assert!(!addresses(port).is_empty());
    }
}
