//! Web serving for SEPL pages: FastCGI (the PHP-style deployment — point
//! nginx/Apache/Caddy at it) plus a built-in HTTP server for trying pages
//! without a web server. Pages are `.se` files; the runtime renders the
//! HTML and ships a default stylesheet.

use crate::interp::{Interp, Request};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

// ---- sessions (on disk, in a .sessions folder next to the pages) -----------

pub mod sessions {
    use super::*;
    use std::path::Path;

    pub fn session_from(req: &Request) -> Option<String> {
        req.cookies
            .iter()
            .find(|(k, _)| k == "seplsid")
            .map(|(_, v)| v.clone())
    }

    pub fn new_sid() -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id() as u128;
        let mut h: u128 = nanos ^ (pid << 64) ^ 0x9E37_79B9_7F4A_7C15;
        for _ in 0..4 {
            h = h
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
        }
        format!("{:032x}", h)
    }

    fn dir_lock() -> &'static Mutex<()> {
        static L: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
        &L
    }

    fn sess_dir(base: &Path) -> PathBuf {
        let d = base.join(".sessions");
        let _ = std::fs::create_dir_all(&d);
        d
    }

    fn percent_encode(s: &str) -> String {
        let mut out = String::new();
        for b in s.as_bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(*b as char)
                }
                _ => out.push_str(&format!("%{:02X}", b)),
            }
        }
        out
    }

    fn sid_is_safe(sid: &str) -> bool {
        !sid.is_empty()
            && sid
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            && sid.len() <= 64
    }

    /// Read one session file: key -> value lines, percent-encoded values.
    /// An expired file is deleted and reads as empty.
    fn load(base: &Path, sid: &str) -> HashMap<String, String> {
        if !sid_is_safe(sid) {
            return HashMap::new();
        }
        let path = sess_dir(base).join(format!("{}.session", sid));
        let _g = dir_lock().lock().unwrap();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(_) => return HashMap::new(),
        };
        let mut map = HashMap::new();
        let mut expires: u64 = 0;
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let val = url_decode(v);
                if k == "__expires" {
                    expires = val.parse().unwrap_or(0);
                }
                map.insert(k.to_string(), val);
            }
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if expires > 0 && now > expires {
            let _ = std::fs::remove_file(&path);
            return HashMap::new();
        }
        map
    }

    /// Write the session file back with a fresh expiry (sliding, PHP-like).
    fn save(base: &Path, sid: &str, map: &HashMap<String, String>, ttl: u64) {
        if !sid_is_safe(sid) {
            return;
        }
        let path = sess_dir(base).join(format!("{}.session", sid));
        let _g = dir_lock().lock().unwrap();
        let ttl = map
            .get("__ttl")
            .and_then(|t| t.parse::<u64>().ok())
            .unwrap_or(ttl)
            .max(1);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut out = String::new();
        for (k, v) in map {
            if k == "__expires" {
                continue;
            }
            out.push_str(&format!("{}={}\n", k, percent_encode(v)));
        }
        out.push_str(&format!("__expires={}\n", now + ttl));
        let _ = std::fs::write(&path, out);
    }

    pub fn session_get(base: &Path, sid: Option<&str>, key: &str) -> crate::value::Value {
        let sid = match sid {
            Some(s) => s,
            None => return crate::value::Value::Text(String::new()),
        };
        let map = load(base, sid);
        crate::value::Value::Text(map.get(key).cloned().unwrap_or_default())
    }

    pub fn session_set(
        base: &Path,
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
        ttl: u64,
        key: &str,
        value: &str,
    ) {
        if sid.is_none() {
            // adopt an existing cookie from the request if there is one
            *sid = req.and_then(session_from);
        }
        if sid.is_none() || !sid_is_safe(sid.as_deref().unwrap()) {
            *sid = Some(new_sid());
        }
        let sid = sid.clone().unwrap();
        let mut map = load(base, &sid);
        map.insert(key.to_string(), value.to_string());
        save(base, &sid, &map, ttl);
        *changed = true;
    }

    pub fn session_set_ttl(base: &Path, sid: Option<&str>, ttl: u64) {
        let sid = match sid {
            Some(s) if sid_is_safe(s) => s,
            _ => return,
        };
        let mut map = load(base, sid);
        map.insert("__ttl".to_string(), ttl.to_string());
        save(base, sid, &map, ttl);
    }

    pub fn cookie_for(sid: Option<&str>) -> Option<String> {
        sid.map(|s| format!("seplsid={}; Path=/; HttpOnly; SameSite=Lax", s))
    }

    /// Wipe a session's data (logout). A fresh empty session (with a fresh
    /// id) takes its place, so a flash message set after logging out is not
    /// lost — and the old id is dead either way.
    pub fn session_destroy(
        base: &Path,
        current: Option<&str>,
        req: Option<&Request>,
        sid_out: &mut Option<String>,
    ) {
        let sid = match current {
            Some(s) => Some(s.to_string()),
            None => req.and_then(session_from),
        };
        if let Some(s) = &sid {
            if sid_is_safe(s) {
                let _g = dir_lock().lock().unwrap();
                let _ = std::fs::remove_file(sess_dir(base).join(format!("{}.session", s)));
            }
        }
        let fresh = new_sid();
        save(base, &fresh, &HashMap::new(), 86400);
        *sid_out = Some(fresh);
    }

    /// session_regenerate_id: keep the data, move it to a fresh id.
    pub fn session_renew(
        base: &Path,
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
    ) {
        if sid.is_none() {
            *sid = req.and_then(session_from);
        }
        let old = match sid.take() {
            Some(o) if sid_is_safe(&o) => o,
            Some(_) => return,
            None => return, // nothing to renew; a fresh id is made on first set
        };
        let fresh = new_sid();
        let map = load(base, &old);
        save(base, &fresh, &map, 86400);
        let _g = dir_lock().lock().unwrap();
        let _ = std::fs::remove_file(sess_dir(base).join(format!("{}.session", old)));
        drop(_g);
        *sid = Some(fresh);
        *changed = true;
    }

    const FLASH_PREFIX: &str = "__flash:";

    /// Set a flash message: remembered until the next page reads it.
    pub fn flash_set(
        base: &Path,
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
        ttl: u64,
        key: &str,
        value: &str,
    ) {
        session_set(base, sid, req, changed, ttl, &format!("{}{}", FLASH_PREFIX, key), value);
    }

    /// Read a flash message: returns it once, then it is gone.
    pub fn flash_get(base: &Path, sid: Option<&str>, key: &str) -> crate::value::Value {
        let sid = match sid {
            Some(s) if sid_is_safe(s) => s,
            _ => return crate::value::Value::Text(String::new()),
        };
        let full = format!("{}{}", FLASH_PREFIX, key);
        let mut map = load(base, sid);
        match map.remove(&full) {
            Some(v) => {
                save(base, sid, &map, 86400);
                crate::value::Value::Text(v)
            }
            None => crate::value::Value::Text(String::new()),
        }
    }

    /// Read the session's form token without changing anything.
    pub fn csrf_read(base: &Path, sid: Option<&str>) -> String {
        let sid = match sid {
            Some(s) if sid_is_safe(s) => s,
            _ => return String::new(),
        };
        load(base, sid).get("__csrf").cloned().unwrap_or_default()
    }

    /// Get (or create) the session's form token, so `start a form` can
    /// embed it and a POST can be checked against it.
    pub fn csrf_token(
        base: &Path,
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
    ) -> String {
        if sid.is_none() {
            *sid = req.and_then(session_from);
        }
        if sid.is_none() || !sid_is_safe(sid.as_deref().unwrap()) {
            *sid = Some(new_sid());
        }
        let sid = sid.clone().unwrap();
        let mut map = load(base, &sid);
        if let Some(t) = map.get("__csrf") {
            return t.clone();
        }
        let token = new_sid();
        map.insert("__csrf".to_string(), token.clone());
        save(base, &sid, &map, 86400);
        *changed = true;
        token
    }
}

// ---- helpers ----------------------------------------------------------------

/// Turn a page name into a safe relative path: no escaping the folder.
pub fn safe_relative(name: &str) -> String {
    name.split('/')
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .collect::<Vec<_>>()
        .join("/")
}

pub fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() + 1 && i + 2 < bytes.len() + 1 => {
                if i + 2 < bytes.len() {
                    let hi = (bytes[i + 1] as char).to_digit(16);
                    let lo = (bytes[i + 2] as char).to_digit(16);
                    if let (Some(h), Some(l)) = (hi, lo) {
                        out.push((h * 16 + l) as u8);
                        i += 3;
                        continue;
                    }
                }
                out.push(bytes[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_pairs(qs: &str) -> Vec<(String, String)> {
    qs.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (url_decode(k), url_decode(v)),
            None => (url_decode(p), String::new()),
        })
        .collect()
}

fn cookie_pairs(header: Option<&str>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(h) = header {
        for part in h.split(';') {
            let part = part.trim();
            if let Some((k, v)) = part.split_once('=') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

/// Map a URL path to a page file under docroot, refusing traversal.
/// Map a URL path to a page file. Returns the file and the leftover path
/// pieces (for pretty URLs: /user/42 is handled by user.se, with the
/// pieces ["42"]). Walks up: user/42.se, then user.se, then index.se.
fn page_file(
    docroot: &Path,
    url_path: &str,
    index_override: Option<&str>,
) -> Option<(PathBuf, Vec<String>)> {
    let segments: Vec<String> = url_path
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(url_decode)
        .collect();
    if segments.is_empty() {
        let f = match index_override {
            Some(name) => docroot.join(name),
            None => docroot.join("index.se"),
        };
        return if f.exists() { Some((f, vec![])) } else { None };
    }
    // try the full path as a file
    let full = docroot.join(segments.join("/"));
    for candidate in [
        if full.is_dir() { full.join("index.se") } else { full.clone() },
        full.with_extension("se"),
    ] {
        if candidate.extension().map(|e| e == "se").unwrap_or(false)
            && candidate.exists()
            && candidate.starts_with(docroot)
        {
            return Some((candidate, vec![]));
        }
    }
    // catch-all: the deepest existing prefix .se file handles the rest
    for i in (1..segments.len()).rev() {
        let candidate = docroot.join(segments[..i].join("/")).with_extension("se");
        if candidate.exists() && candidate.starts_with(docroot) {
            return Some((candidate, segments[i..].to_vec()));
        }
    }
    // a request for a named file (logo.db, notes.txt) never falls back to
    // the home page — it is simply not there
    if segments.last().map(|s| s.contains('.')).unwrap_or(false) {
        return None;
    }
    let fallback = docroot.join("index.se");
    if fallback.exists() {
        return Some((fallback, segments));
    }
    None
}

// ---- static files (images, uploads, css) -------------------------------------

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "txt" | "md" | "log" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        "html" | "htm" => "text/html; charset=utf-8",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Serve a plain file from the docroot (images, uploads/...). Refuses
/// pages (.se), dotfiles and hidden folders like .sessions, and databases.
fn serve_static(docroot: &Path, url_path: &str) -> Option<Response> {
    let segments: Vec<String> = url_path
        .split('/')
        .filter(|s| !s.is_empty() && *s != "." && *s != "..")
        .map(url_decode)
        .collect();
    if segments.is_empty() {
        return None;
    }
    if segments.iter().any(|s| s.starts_with('.')) {
        return None;
    }
    let path = docroot.join(segments.join("/"));
    if !path.is_file() || !path.starts_with(docroot) {
        return None;
    }
    if path.extension().map(|e| e == "se" || e == "db").unwrap_or(false) {
        return None;
    }
    let body = std::fs::read(&path).ok()?;
    Some(Response {
        status: 200,
        content_type: content_type_for(&path).to_string(),
        body,
        location: None,
        cookie: None,
        headers: Vec::new(),
        cache: "public, max-age=3600".to_string(),
    })
}

// ---- the parse cache: read each page file once per version -------------------

fn parse_cache() -> &'static Mutex<HashMap<PathBuf, (SystemTime, std::sync::Arc<Vec<crate::ast::Stmt>>)>> {
    static C: LazyLock<Mutex<HashMap<PathBuf, (SystemTime, std::sync::Arc<Vec<crate::ast::Stmt>>)>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    &C
}

/// Parse a page file, reusing the cached statements when the file has not
/// changed since the last request.
fn parse_cached(file: &Path) -> Result<std::sync::Arc<Vec<crate::ast::Stmt>>, crate::parser::SeplParseError> {
    let mtime = std::fs::metadata(file)
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    if let Some((t, stmts)) = parse_cache().lock().unwrap().get(file) {
        if *t == mtime {
            return Ok(stmts.clone());
        }
    }
    let src = std::fs::read_to_string(file).map_err(|_| crate::parser::SeplParseError {
        msg: format!("The page '{}' could not be read", file.display()),
        line: 0,
        source: String::new(),
        correction: String::new(),
    })?;
    let stmts = std::sync::Arc::new(crate::parser::parse_source(&src)?);
    parse_cache()
        .lock()
        .unwrap()
        .insert(file.to_path_buf(), (mtime, stmts.clone()));
    Ok(stmts)
}

// ---- page execution -----------------------------------------------------------

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub location: Option<String>,
    pub cookie: Option<String>,
    pub headers: Vec<(String, String)>,
    pub cache: String,
}

pub const DEFAULT_CSS: &str = r#"
:root {
  color-scheme: light dark;
  --bg: #fafafa; --card: #ffffff; --text: #1a1a1a; --muted: #707070;
  --line: #e6e6e6; --line-strong: #d4d4d4; --accent: #111111; --accent-hover: #000000;
  --link: #0b62d6; --link-hover: #0951b4; --accent-soft: #f0f0f0;
  --ok-text: #1a7f43; --ok-bg: #f2faf5;
  --warn-text: #8a5b12; --warn-bg: #fdf8ee;
  --err-text: #b42318; --err-bg: #fdf3f2;
  --danger: #b42318;
}
@media (prefers-color-scheme: dark) {
  :root {
    --bg: #111111; --card: #1a1a1a; --text: #ededed; --muted: #999999;
    --line: #2a2a2a; --line-strong: #3a3a3a; --accent: #ededed; --accent-hover: #ffffff;
    --link: #6cb0ff; --link-hover: #8fc3ff; --accent-soft: #242424;
    --ok-text: #7fd6a1; --ok-bg: #152018;
    --warn-text: #e6bd6e; --warn-bg: #201b10;
    --err-text: #f0a2a0; --err-bg: #241414;
    --danger: #f0a2a0;
  }
}
* { box-sizing: border-box; }
body {
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  line-height: 1.6; margin: 0; background: var(--bg); color: var(--text);
  -webkit-font-smoothing: antialiased;
}
main { max-width: 42rem; margin: 2.5rem auto 5rem; padding: 0 1.25rem; }
h1, h2, h3 { line-height: 1.25; font-weight: 600; }
h1 { font-size: 1.8rem; letter-spacing: -0.015em; margin: 1.4rem 0 0.5rem; }
h2 { font-size: 1.2rem; letter-spacing: -0.01em; margin: 2.4rem 0 0.5rem; }
h3 { font-size: 1rem; margin: 1.8rem 0 0.4rem; }
p { margin: 0.5rem 0; }
a { color: var(--link); text-decoration: none; }
a:hover { text-decoration: underline; color: var(--link-hover); }
/* top-of-page links become a pill nav */
main > a:first-child, main > p:first-child > a { border-radius: 999px; }
main > a {
  display: inline-block; padding: 0.3rem 0.95rem; margin: 0 0.3rem 0.55rem 0;
  background: var(--card); border: 1px solid var(--line-strong); border-radius: 999px;
  font-weight: 500; font-size: 0.92rem; color: var(--text);
}
main > a:hover { border-color: var(--text); text-decoration: none; color: var(--text); }
main > a:first-child { background: var(--text); border-color: var(--text); color: var(--bg); }
main > a:first-child:hover { background: var(--accent-hover); }
table {
  border-collapse: separate; border-spacing: 0; width: 100%; margin: 1rem 0;
  background: var(--card); border: 1px solid var(--line); border-radius: 8px;
  font-size: 0.95rem;
}
th, td { padding: 0.55rem 0.9rem; text-align: left; }
th { font-weight: 600; font-size: 0.8rem; text-transform: uppercase;
     letter-spacing: 0.05em; color: var(--muted); border-bottom: 1px solid var(--line-strong); }
tr + tr td { border-top: 1px solid var(--line); }
ul { padding-left: 1.35rem; margin: 0.7rem 0; }
li { margin: 0.25rem 0; }
img { max-width: 100%; border-radius: 8px; }
form {
  background: var(--card); border: 1px solid var(--line); border-radius: 10px;
  padding: 1.15rem 1.3rem; margin: 1.1rem 0;
}
.field { margin: 0.85rem 0; display: flex; flex-direction: column; gap: 0.35rem; }
.field.check { flex-direction: row; align-items: center; gap: 0.55rem; }
.field.check input { width: auto; }
label { font-weight: 500; font-size: 0.92rem; }
input, textarea, select {
  font: inherit; padding: 0.5rem 0.7rem; border: 1px solid var(--line-strong);
  border-radius: 8px; background: var(--card); color: var(--text);
  width: 100%; max-width: 26rem; transition: border-color 0.15s;
}
input:focus, textarea:focus, select:focus {
  outline: none; border-color: var(--text);
}
::placeholder { color: var(--muted); opacity: 0.8; }
button {
  font: inherit; font-weight: 500; padding: 0.5rem 1.3rem; border: 1px solid var(--text);
  border-radius: 8px; background: var(--text); color: var(--bg); cursor: pointer;
  transition: opacity 0.15s; width: auto;
}
button:hover { opacity: 0.85; }
.notice, .warning, .error {
  border-radius: 8px; padding: 0.7rem 1rem; margin: 0.9rem 0; font-weight: 500;
  border: 1px solid var(--line);
}
.notice { background: var(--ok-bg); color: var(--ok-text); }
.warning { background: var(--warn-bg); color: var(--warn-text); }
.error { background: var(--err-bg); color: var(--err-text); }
code, pre { background: var(--accent-soft); border-radius: 5px; font-size: 0.93em; }
code { padding: 0.1rem 0.35rem; }
pre { padding: 0.85rem; overflow-x: auto; line-height: 1.5; }
hr { border: 0; border-top: 1px solid var(--line); margin: 1.8rem 0; }

/* ---- the app shell: top bar, sidebar, dashboard ---- */
.appbar {
  display: flex; align-items: center; justify-content: space-between;
  padding: 0.8rem 1.4rem; color: var(--text);
  background: var(--card); border-bottom: 1px solid var(--line);
}
.appbar .brand { font-weight: 600; font-size: 1.05rem; letter-spacing: -0.01em; }
.chip {
  border: 1px solid var(--line-strong); border-radius: 999px;
  padding: 0.22rem 0.85rem; font-size: 0.88rem; font-weight: 500; color: var(--muted);
}
.shell { display: flex; align-items: stretch; min-height: calc(100vh - 3.4rem); }
.sidebar {
  width: 210px; flex: 0 0 210px; background: var(--card); color: var(--muted);
  padding: 1.2rem 0.8rem; border-right: 1px solid var(--line);
}
.sidebar a {
  display: block; color: var(--muted); padding: 0.45rem 0.85rem; margin: 0.1rem 0;
  border-radius: 7px; font-weight: 500; font-size: 0.95rem;
}
.sidebar a:hover { color: var(--text); background: var(--accent-soft); text-decoration: none; }
.sidebar a.active { background: var(--accent-soft); color: var(--text); font-weight: 600; }
.sidebar input {
  margin-bottom: 0.9rem; background: var(--bg); border-color: var(--line-strong);
}
.shell main { flex: 1 1 auto; max-width: 52rem; margin: 0; padding: 1.8rem 2.2rem 4rem; }
.subtitle { color: var(--muted); margin-top: -0.2rem; font-size: 1rem; }
.crumbs { color: var(--muted); font-size: 0.86rem; margin: 0.2rem 0 1.2rem; }
.crumbs .sep { margin: 0 0.45rem; }
.stat {
  display: inline-block; vertical-align: top; width: calc(25% - 0.85rem);
  margin: 0 0.5rem 0.8rem 0; border-radius: 10px; padding: 0.95rem 1.1rem;
  background: var(--card); border: 1px solid var(--line);
}
.stat-num { font-size: 1.9rem; font-weight: 600; line-height: 1.15; letter-spacing: -0.02em; }
.stat-label { font-size: 0.86rem; color: var(--muted); margin-top: 0.1rem; }
.stat-c0 .stat-num { color: var(--link); }
.stat-c1 .stat-num { color: var(--ok-text); }
.stat-c2 .stat-num { color: var(--warn-text); }
.stat-c3 .stat-num { color: var(--err-text); }
@media (max-width: 900px) {
  .stat { width: calc(50% - 0.55rem); }
}
@media (max-width: 720px) {
  .stat { width: 100%; margin-right: 0; }
  .shell { flex-direction: column; }
  .sidebar { width: 100%; flex: none; min-height: 0; border-right: 0; border-bottom: 1px solid var(--line); padding: 0.7rem 0.8rem; }
  .sidebar a { display: inline-block; }
  .shell main { padding: 1.2rem 1.25rem 3rem; }
  table { display: block; overflow-x: auto; white-space: nowrap; }
}

/* ---- framework components ---- */
.card {
  background: var(--card); border: 1px solid var(--line); border-radius: 10px;
  padding: 1.1rem 1.3rem; margin: 0 0 1.2rem;
}
.card h3 { margin: 0 0 0.8rem; font-size: 0.98rem; }
.badge {
  display: inline-block; padding: 0.12rem 0.6rem; border-radius: 999px;
  font-size: 0.8rem; font-weight: 500; vertical-align: middle;
  background: var(--accent-soft); color: var(--muted); margin: 0 0.15rem;
}
.badge.green { background: var(--ok-bg); color: var(--ok-text); }
.badge.red { background: var(--err-bg); color: var(--err-text); }
.badge.amber { background: var(--warn-bg); color: var(--warn-text); }
.badge.blue { background: var(--accent-soft); color: var(--link); }
.progress { background: var(--accent-soft); border-radius: 999px; height: 6px; overflow: hidden; margin: 0.4rem 0 0.9rem; }
.progress-fill { background: var(--text); height: 100%; border-radius: 999px; }
.progress-label { font-size: 0.86rem; color: var(--muted); }
.bars { display: flex; align-items: flex-end; gap: 1.1rem; height: 170px; padding: 0.6rem 0.2rem 0; }
.bar-col { display: flex; flex-direction: column; align-items: center; justify-content: flex-end; height: 100%; min-width: 2.4rem; flex: 0 1 auto; }
.bar { width: 2rem; background: var(--text); opacity: 0.85; border-radius: 3px 3px 0 0; min-height: 2px; }
.bar-val { font-size: 0.76rem; color: var(--muted); margin-bottom: 0.3rem; }
.bar-name { font-size: 0.78rem; color: var(--muted); margin-top: 0.4rem; max-width: 5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.empty-state {
  border: 1px dashed var(--line-strong); border-radius: 10px; padding: 2.4rem 1rem;
  text-align: center; color: var(--muted); margin: 0.6rem 0 1.2rem; font-size: 0.95rem;
}
.empty-icon { font-size: 1.6rem; margin-bottom: 0.3rem; opacity: 0.5; }
.avatar {
  display: inline-flex; align-items: center; justify-content: center;
  width: 2.1rem; height: 2.1rem; border-radius: 50%; font-size: 0.78rem;
  font-weight: 600; color: var(--bg); background: var(--muted);
  vertical-align: middle; margin: 0 0.2rem;
}
.pager { margin: 1.2rem 0; }
.pager .pg {
  display: inline-block; min-width: 2rem; text-align: center; padding: 0.28rem 0.55rem;
  margin: 0 0.14rem; border-radius: 7px; border: 1px solid var(--line);
  color: var(--text); text-decoration: none; font-size: 0.9rem;
}
.pager .pg:hover { border-color: var(--text); text-decoration: none; }
.pager .pg.on { background: var(--text); border-color: var(--text); color: var(--bg); }
.pager .pg.gap { border: none; }
dl.kv { margin: 0.4rem 0 1rem; }
dl.kv dt { font-size: 0.8rem; color: var(--muted); margin-top: 0.7rem; text-transform: uppercase; letter-spacing: 0.04em; }
dl.kv dd { margin: 0.1rem 0 0; font-size: 0.98rem; }
button.btn-danger {
  background: var(--danger); border-color: var(--danger); color: #fff;
}
button.btn-plain {
  background: transparent; color: var(--text); border: 1px solid var(--line-strong);
}
button.btn-plain:hover { opacity: 1; border-color: var(--text); }
a.btn-link {
  display: inline-block; padding: 0.5rem 1.2rem; border-radius: 8px;
  background: var(--text); color: var(--bg); text-decoration: none; font-weight: 500;
  border: 1px solid var(--text); cursor: pointer; margin: 0.2rem 0;
}
a.btn-link:hover { opacity: 0.85; text-decoration: none; }
"#;

/// Small compatibility layer loaded with 7.css (the default theme):
/// SEPL's own components restyled to sit inside a Windows 7 window.
pub const SEVEN_CSS: &str = r#"
body { background: #54718c; }
.sepl-window {
  max-width: 1080px; margin: 24px auto; min-height: calc(100vh - 48px);
  display: flex; flex-direction: column;
}
.sepl-window > .window-body { flex: 1 1 auto; padding: 0; }
main { max-width: 46rem; margin: 1.6rem auto 3rem; padding: 0 1.4rem; }
.subtitle { color: #5a5a5a; margin-top: -0.2rem; font-size: 1rem; }
.crumbs { color: #5a5a5a; font-size: 0.86rem; margin: 0.2rem 0 1.1rem; }
.crumbs .sep { margin: 0 0.45rem; }
.appbar {
  display: flex; align-items: center; justify-content: space-between;
  padding: 0.6rem 1.2rem; background: #f1f1f1; border-bottom: 1px solid #d8d8d8;
}
.appbar .brand { font-weight: 700; font-size: 1.05rem; color: #1a1a1a; }
.chip {
  border: 1px solid #b8b8b8; border-radius: 3px; background: #fdfdfd;
  padding: 0.2rem 0.8rem; font-size: 0.85rem; color: #333;
}
.shell { display: flex; align-items: stretch; }
.sidebar {
  width: 210px; flex: 0 0 210px; background: #f4f6f8; padding: 1rem 0.7rem;
  border-right: 1px solid #d8d8d8;
}
.sidebar a {
  display: block; color: #24406b; padding: 0.4rem 0.8rem; margin: 0.1rem 0;
  border-radius: 3px; font-weight: 500; font-size: 0.95rem;
}
.sidebar a:hover { background: #e2ecf8; text-decoration: none; }
.sidebar a.active { background: #d3e4f8; color: #10233d; font-weight: 600; }
.sidebar input { max-width: none; margin-bottom: 0.8rem; }
.shell main { flex: 1 1 auto; max-width: none; margin: 0; padding: 1.6rem 2rem 3rem; }
.stat {
  display: inline-block; vertical-align: top; width: calc(25% - 0.85rem);
  margin: 0 0.5rem 0.8rem 0; border-radius: 0; padding: 0.9rem 1rem;
  background: #fdfdfd; border: 1px solid #b8b8b8;
  box-shadow: inset 0 0 0 1px #fff;
}
.stat-num { font-size: 1.9rem; font-weight: 700; line-height: 1.15; }
.stat-label { font-size: 0.85rem; color: #5a5a5a; }
.stat-c0 .stat-num { color: #1a5fb4; }
.stat-c1 .stat-num { color: #1a7f43; }
.stat-c2 .stat-num { color: #a36410; }
.stat-c3 .stat-num { color: #b42318; }
.card {
  background: #fdfdfd; border: 1px solid #b8b8b8; border-radius: 0;
  box-shadow: inset 0 0 0 1px #fff; padding: 1rem 1.2rem; margin: 0 0 1.1rem;
}
.card h3 { margin: 0 0 0.7rem; font-size: 0.98rem; }
.badge {
  display: inline-block; padding: 0.1rem 0.55rem; border-radius: 999px;
  font-size: 0.78rem; font-weight: 600; vertical-align: middle;
  background: #e8e8e8; color: #444; margin: 0 0.15rem; border: 1px solid #c6c6c6;
}
.badge.green { background: #e2f2e5; color: #1a6b3c; border-color: #b4d8bd; }
.badge.red { background: #fbe6e4; color: #a02218; border-color: #e3b8b4; }
.badge.amber { background: #faf0dc; color: #7d5310; border-color: #e3d0a4; }
.badge.blue { background: #e2ecfa; color: #1a5fb4; border-color: #b4cbe8; }
.progress {
  background: #fff; border: 1px solid #b8b8b8; border-radius: 0; height: 16px;
  padding: 2px; margin: 0.3rem 0 0.9rem;
}
.progress-fill { background: linear-gradient(180deg, #7cb8ee, #2f74b8); height: 100%; }
.progress-label { font-size: 0.85rem; color: #5a5a5a; }
.bars { display: flex; align-items: flex-end; gap: 1.1rem; height: 170px; padding: 0.6rem 0.2rem 0; }
.bar-col { display: flex; flex-direction: column; align-items: center; justify-content: flex-end; height: 100%; min-width: 2.4rem; flex: 0 1 auto; }
.bar { width: 2rem; background: linear-gradient(180deg, #7cb8ee, #2f74b8); border: 1px solid #20599c; border-radius: 0; min-height: 2px; }
.bar-val { font-size: 0.76rem; color: #5a5a5a; margin-bottom: 0.3rem; }
.bar-name { font-size: 0.78rem; color: #5a5a5a; margin-top: 0.4rem; max-width: 5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.empty-state {
  border: 1px dashed #b8b8b8; padding: 2.2rem 1rem; text-align: center;
  color: #5a5a5a; margin: 0.6rem 0 1.1rem; font-size: 0.95rem; background: #fbfbfb;
}
.empty-icon { font-size: 1.6rem; margin-bottom: 0.3rem; opacity: 0.6; }
.avatar {
  display: inline-flex; align-items: center; justify-content: center;
  width: 2.1rem; height: 2.1rem; border-radius: 3px; font-size: 0.78rem;
  font-weight: 700; color: #fff; background: linear-gradient(180deg, #5a92cc, #2f74b8);
  border: 1px solid #20599c; vertical-align: middle; margin: 0 0.2rem;
}
.pager { margin: 1.1rem 0; }
.pager .pg {
  display: inline-block; min-width: 2rem; text-align: center; padding: 0.25rem 0.5rem;
  margin: 0 0.14rem; border-radius: 0; border: 1px solid #b8b8b8;
  color: #1a1a1a; text-decoration: none; font-size: 0.9rem; background: #fdfdfd;
}
.pager .pg:hover { border-color: #2f74b8; text-decoration: none; }
.pager .pg.on { background: #d3e4f8; border-color: #2f74b8; color: #10233d; font-weight: 600; }
.pager .pg.gap { border: none; background: transparent; }
dl.kv { margin: 0.4rem 0 1rem; }
dl.kv dt { font-size: 0.78rem; color: #5a5a5a; margin-top: 0.7rem; text-transform: uppercase; letter-spacing: 0.04em; }
dl.kv dd { margin: 0.1rem 0 0; font-size: 0.98rem; color: #1a1a1a; }
button.btn-danger { color: #fff; }
button.btn-plain { color: #1a1a1a; }
a.btn-link {
  display: inline-block; padding: 0.35rem 1.1rem; border-radius: 3px;
  background: linear-gradient(180deg, #7cb8ee, #2f74b8); color: #fff;
  text-decoration: none; font-weight: 500; border: 1px solid #20599c;
  cursor: pointer; margin: 0.2rem 0; font-size: 0.95rem;
}
a.btn-link:hover { text-decoration: none; filter: brightness(1.05); }
.notice, .warning, .error {
  border-radius: 0; padding: 0.7rem 1rem; margin: 0.9rem 0; font-weight: 500;
}
.notice { background: #e2f2e5; border: 1px solid #b4d8bd; color: #1a6b3c; }
.warning { background: #faf0dc; border: 1px solid #e3d0a4; color: #7d5310; }
.error { background: #fbe6e4; border: 1px solid #e3b8b4; color: #a02218; }
@media (max-width: 900px) {
  .stat { width: calc(50% - 0.55rem); }
}
@media (max-width: 720px) {
  .sepl-window { margin: 8px; min-height: calc(100vh - 16px); }
  .stat { width: 100%; margin-right: 0; }
  .shell { flex-direction: column; }
  .sidebar { width: 100%; flex: none; border-right: 0; border-bottom: 1px solid #d8d8d8; }
  .sidebar a { display: inline-block; }
  .shell main { padding: 1.1rem 1.2rem 2.5rem; }
  table { display: block; overflow-x: auto; white-space: nowrap; }
}
"#;

/// Compatibility layer loaded with Bootstrap (the default theme):
/// SEPL's own components restyled on top of Bootstrap's Reboot.
pub const BOOTSTRAP_CSS: &str = r#"
body { background: #f6f7f9; }
main { max-width: 46rem; margin: 2.2rem auto 4rem; padding: 0 1.25rem; }
h1, h2, h3 { font-weight: 600; }
h1 { font-size: 1.85rem; letter-spacing: -0.015em; }
a { text-decoration: none; }
a:hover { text-decoration: underline; }
main > a:first-child, main > p:first-child > a { border-radius: 50rem; }
main > a {
  display: inline-block; padding: 0.35rem 1rem; margin: 0 0.35rem 0.55rem 0;
  background: #fff; border: 1px solid #ced4da; border-radius: 50rem;
  font-weight: 500; font-size: 0.92rem; color: #212529;
}
main > a:hover { border-color: #0d6efd; color: #0d6efd; text-decoration: none; }
main > a:first-child { background: #0d6efd; border-color: #0d6efd; color: #fff; }
table {
  width: 100%; margin: 1rem 0; background: #fff; border: 1px solid #dee2e6;
  border-radius: 0.4rem; border-collapse: separate; border-spacing: 0;
  font-size: 0.95rem; overflow: hidden;
}
th, td { padding: 0.55rem 0.9rem; text-align: left; }
th { font-weight: 600; font-size: 0.8rem; text-transform: uppercase;
     letter-spacing: 0.05em; color: #6c757d; border-bottom: 2px solid #dee2e6; }
tr + tr td { border-top: 1px solid #dee2e6; }
form {
  background: #fff; border: 1px solid #dee2e6; border-radius: 0.5rem;
  padding: 1.15rem 1.3rem; margin: 1.1rem 0;
}
.field { margin: 0.85rem 0; display: flex; flex-direction: column; gap: 0.35rem; }
.field.check { flex-direction: row; align-items: center; gap: 0.55rem; }
.field.check input { width: auto; }
label { font-weight: 500; font-size: 0.92rem; }
input, textarea, select {
  font: inherit; padding: 0.45rem 0.7rem; border: 1px solid #ced4da;
  border-radius: 0.4rem; background: #fff; color: #212529;
  width: 100%; max-width: 26rem;
}
input:focus, textarea:focus, select:focus {
  outline: none; border-color: #86b7fe;
  box-shadow: 0 0 0 0.2rem rgba(13, 110, 253, 0.25);
}
button {
  font: inherit; font-weight: 500; padding: 0.45rem 1.2rem; border: 1px solid #0d6efd;
  border-radius: 0.4rem; background: #0d6efd; color: #fff; cursor: pointer;
  width: auto; transition: background 0.15s;
}
button:hover { background: #0b5ed7; border-color: #0a58ca; }
.notice, .warning, .error {
  border-radius: 0.4rem; padding: 0.75rem 1rem; margin: 0.9rem 0; font-weight: 500;
}
.notice { background: #d1e7dd; border: 1px solid #a3cfbb; color: #0a3622; }
.warning { background: #fff3cd; border: 1px solid #ffe69c; color: #664d03; }
.error { background: #f8d7da; border: 1px solid #f1aeb5; color: #842029; }
.subtitle { color: #6c757d; margin-top: -0.2rem; font-size: 1rem; }
.crumbs { color: #6c757d; font-size: 0.86rem; margin: 0.2rem 0 1.1rem; }
.crumbs .sep { margin: 0 0.45rem; }
.appbar {
  display: flex; align-items: center; justify-content: space-between;
  padding: 0.65rem 1.3rem; background: #0d6efd;
}
.appbar .brand { font-weight: 600; font-size: 1.05rem; color: #fff; }
.chip {
  border: 1px solid rgba(255, 255, 255, 0.5); border-radius: 50rem;
  padding: 0.2rem 0.85rem; font-size: 0.88rem; font-weight: 500; color: #fff;
}
.shell { display: flex; align-items: stretch; }
.sidebar {
  width: 220px; flex: 0 0 220px; background: #fff; padding: 1.1rem 0.8rem;
  border-right: 1px solid #dee2e6;
}
.sidebar a {
  display: block; color: #495057; padding: 0.45rem 0.85rem; margin: 0.1rem 0;
  border-radius: 0.4rem; font-weight: 500; font-size: 0.95rem;
}
.sidebar a:hover { color: #0d6efd; background: #f1f7ff; text-decoration: none; }
.sidebar a.active { background: #0d6efd; color: #fff; font-weight: 600; }
.sidebar input { max-width: none; margin-bottom: 0.8rem; }
.shell main { flex: 1 1 auto; max-width: none; margin: 0; padding: 1.7rem 2.1rem 3.5rem; }
.stat {
  display: inline-block; vertical-align: top; width: calc(25% - 0.85rem);
  margin: 0 0.5rem 0.8rem 0; border-radius: 0.5rem; padding: 1rem 1.1rem;
  background: #fff; border: 1px solid #dee2e6;
}
.stat-num { font-size: 1.9rem; font-weight: 700; line-height: 1.15; letter-spacing: -0.02em; }
.stat-label { font-size: 0.86rem; color: #6c757d; }
.stat-c0 .stat-num { color: #0d6efd; }
.stat-c1 .stat-num { color: #198754; }
.stat-c2 .stat-num { color: #ffc107; }
.stat-c3 .stat-num { color: #dc3545; }
.card {
  background: #fff; border: 1px solid #dee2e6; border-radius: 0.5rem;
  padding: 1.1rem 1.3rem; margin: 0 0 1.2rem;
  box-shadow: 0 1px 2px rgba(16, 24, 40, 0.05);
}
.card h3 { margin: 0 0 0.8rem; font-size: 1rem; }
.badge {
  display: inline-block; padding: 0.14rem 0.6rem; border-radius: 50rem;
  font-size: 0.78rem; font-weight: 600; vertical-align: middle;
  background: #e9ecef; color: #495057; margin: 0 0.15rem;
}
.badge.green { background: #d1e7dd; color: #0a3622; }
.badge.red { background: #f8d7da; color: #842029; }
.badge.amber { background: #fff3cd; color: #664d03; }
.badge.blue { background: #cfe2ff; color: #084298; }
.progress { background: #e9ecef; border-radius: 50rem; height: 8px; overflow: hidden; margin: 0.35rem 0 0.9rem; }
.progress-fill { background: #0d6efd; height: 100%; border-radius: 50rem; }
.progress-label { font-size: 0.86rem; color: #6c757d; }
.bars { display: flex; align-items: flex-end; gap: 1.1rem; height: 170px; padding: 0.6rem 0.2rem 0; }
.bar-col { display: flex; flex-direction: column; align-items: center; justify-content: flex-end; height: 100%; min-width: 2.4rem; flex: 0 1 auto; }
.bar { width: 2rem; background: #0d6efd; border-radius: 0.25rem 0.25rem 0 0; min-height: 2px; }
.bar-val { font-size: 0.76rem; color: #6c757d; margin-bottom: 0.3rem; }
.bar-name { font-size: 0.78rem; color: #6c757d; margin-top: 0.4rem; max-width: 5rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.empty-state {
  border: 1px dashed #ced4da; border-radius: 0.5rem; padding: 2.4rem 1rem;
  text-align: center; color: #6c757d; margin: 0.6rem 0 1.2rem; font-size: 0.95rem;
}
.empty-icon { font-size: 1.6rem; margin-bottom: 0.3rem; opacity: 0.5; }
.avatar {
  display: inline-flex; align-items: center; justify-content: center;
  width: 2.1rem; height: 2.1rem; border-radius: 50%; font-size: 0.78rem;
  font-weight: 600; color: #fff; background: #0d6efd;
  vertical-align: middle; margin: 0 0.2rem;
}
.pager { margin: 1.15rem 0; }
.pager .pg {
  display: inline-block; min-width: 2rem; text-align: center; padding: 0.28rem 0.55rem;
  margin: 0 0.14rem; border-radius: 0.4rem; border: 1px solid #dee2e6;
  color: #0d6efd; text-decoration: none; font-size: 0.9rem; background: #fff;
}
.pager .pg:hover { border-color: #0d6efd; text-decoration: none; }
.pager .pg.on { background: #0d6efd; border-color: #0d6efd; color: #fff; }
.pager .pg.gap { border: none; background: transparent; }
dl.kv { margin: 0.4rem 0 1rem; }
dl.kv dt { font-size: 0.8rem; color: #6c757d; margin-top: 0.7rem; text-transform: uppercase; letter-spacing: 0.04em; }
dl.kv dd { margin: 0.1rem 0 0; font-size: 0.98rem; }
button.btn-danger {
  background: #dc3545; border-color: #dc3545; color: #fff;
}
button.btn-danger:hover { background: #bb2d3b; border-color: #b02a37; }
button.btn-plain {
  background: #fff; color: #212529; border: 1px solid #ced4da;
}
button.btn-plain:hover { background: #f8f9fa; border-color: #ced4da; }
a.btn-link {
  display: inline-block; padding: 0.45rem 1.2rem; border-radius: 0.4rem;
  background: #0d6efd; color: #fff; text-decoration: none; font-weight: 500;
  border: 1px solid #0d6efd; cursor: pointer; margin: 0.2rem 0;
}
a.btn-link:hover { background: #0b5ed7; text-decoration: none; }
@media (max-width: 900px) {
  .stat { width: calc(50% - 0.55rem); }
}
@media (max-width: 720px) {
  .stat { width: 100%; margin-right: 0; }
  .shell { flex-direction: column; }
  .sidebar { width: 100%; flex: none; border-right: 0; border-bottom: 1px solid #dee2e6; padding: 0.7rem 0.8rem; }
  .sidebar a { display: inline-block; }
  .shell main { padding: 1.2rem 1.25rem 3rem; }
  table { display: block; overflow-x: auto; white-space: nowrap; }
}
"#;

/// Shared by every theme: the hidden checkbox and hamburger button that
/// collapse and reopen the sidebar, plus the rule that hides it.
pub const SIDEBAR_TOGGLE_CSS: &str = r#"
.sepl-nav-toggle { display: none; }
.sepl-nav-btn {
  cursor: pointer; user-select: none; font-size: 1.25rem; line-height: 1;
  padding: 0.1rem 0.6rem; margin-left: 0.6rem;
  border: 1px solid var(--line-strong, #ced4da); border-radius: 6px;
}
.sepl-nav-btn:hover { border-color: var(--accent, #0d6efd); color: var(--accent, #0d6efd); }
#sepl-nav:checked ~ .shell .sidebar { display: none; }
"#;

/// Assemble a full page. The default theme is Bootstrap; "set the theme
/// to \"7\"" renders a Windows 7 window (7.css), and "set the theme to
/// \"plain\"" keeps the built-in minimal stylesheet instead.
pub fn wrap_html(title: &str, theme: &str, content: &str) -> String {
    let head_css = |links: &str, css: &str| {
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>{}</title>\n{}\n<style>\n{}\n{}\n</style>\n</head>\n<body>\n{}\n</body>\n</html>\n",
            html_escape(title),
            links,
            css,
            SIDEBAR_TOGGLE_CSS,
            content
        )
    };
    match theme {
        "plain" | "minimal" | "none" | "sepl" => head_css("", DEFAULT_CSS),
        "7" | "seven" | "win7" => head_css(
            "<link rel=\"stylesheet\" href=\"https://unpkg.com/7.css\">",
            SEVEN_CSS,
        ),
        _ => head_css(
            "<link rel=\"stylesheet\" href=\"https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/css/bootstrap.min.css\">",
            BOOTSTRAP_CSS,
        ),
    }
}

/// Build an error response; uses the site's own error.se page if it has one.
fn error_response(docroot: &Path, req: &Request, msg: &str, line: usize, status: u16) -> Response {
    let error_page = docroot.join("error.se");
    if error_page.exists() {
        let mut interp = Interp::new(docroot.to_path_buf());
        interp.base_dir = docroot.to_path_buf();
        interp.error_message = msg.to_string();
        interp.error_line = line;
        interp.begin_page(req.clone());
        if let Ok(stmts) = parse_cached(&error_page) {
            let stmts_ref: &[crate::ast::Stmt] = &stmts;
            if interp.run(stmts_ref).is_ok() {
                let page = interp.page.take().unwrap_or(crate::interp::PageState {
                    title: String::new(),
                    body: String::new(),
                    redirect: None,
                    done: false,
                    form_open: false,
                    content_type: None,
                    status: None,
                    extra_headers: Vec::new(),
                    file_out: None,
                    layout: None,
                    theme: None,
                    appbar: String::new(),
                    userchip: String::new(),
                    sidebar: String::new(),
                    in_sidebar: false,
                    stat_index: 0,
                });
                return Response {
                    status: page.status.unwrap_or(status),
                    content_type: page
                        .content_type
                        .unwrap_or_else(|| "text/html; charset=utf-8".into()),
                    body: wrap_html(
                        &page.title,
                        page.theme.as_deref().unwrap_or("bootstrap"),
                        &format!("<main>\n{}\n</main>", page.body),
                    )
                    .into_bytes(),
                    location: page.redirect,
                    cookie: sessions::cookie_for(interp.session_id.as_deref()),
                    headers: page.extra_headers,
                    cache: "no-store".to_string(),
                };
            }
        }
    }
    let escaped = html_escape(msg);
    Response {
        status,
        content_type: "text/html; charset=utf-8".into(),
        location: None,
        cookie: None,
        headers: Vec::new(),
        cache: "no-store".to_string(),
        body: format!("<pre>{}</pre>", escaped).into_bytes(),
    }
}

/// Run one SEPL page and build the response.
pub fn serve_page(docroot: &Path, req: &Request) -> Response {
    serve_page_as(docroot, req, None)
}

/// index_override: the page to show for "/" when the site was started with
/// a page file instead of a folder (sepl --http 8000 examples/index.se).
pub fn serve_page_as(docroot: &Path, req: &Request, index_override: Option<&str>) -> Response {
    // plain files (images, uploads, css) are served straight from the disk
    if !req.path.split('?').next().unwrap_or("").ends_with(".se") {
        if let Some(resp) = serve_static(docroot, &req.path) {
            return resp;
        }
    }
    // security: if this visitor has a form token, a POST must carry it
    if req.method == "POST" {
        let sid = sessions::session_from(req);
        if !sessions::csrf_read(docroot, sid.as_deref()).is_empty() {
            let sent = req
                .post
                .iter()
                .find(|(k, _)| k == "seplcsrf")
                .map(|(_, v)| v.as_str())
                .unwrap_or("");
            let expected = sessions::csrf_read(docroot, sid.as_deref());
            if sent != expected {
                return error_response(
                    docroot,
                    req,
                    "This form was not sent by this site (its security token did not match). Go back, load the page again and try once more.",
                    0,
                    403,
                );
            }
        }
    }
    let (file, pieces) = match page_file(docroot, &req.path, index_override) {
        Some(f) => f,
        None => {
            return error_response(
                docroot,
                req,
                "That page does not exist.",
                0,
                404,
            );
        }
    };
    let mut req = req.clone();
    req.pieces = pieces;
    let mut interp = Interp::new(docroot.to_path_buf());
    interp.base_dir = docroot.to_path_buf();
    interp.begin_page(req.clone());
    let stmts = match parse_cached(&file) {
        Ok(s) => s,
        Err(e) => {
            let msg = format!(
                "SEPL cannot read that line.\nIn {} on line {}\n{}{}",
                file.display(),
                e.line,
                e.msg,
                if e.correction.is_empty() {
                    String::new()
                } else {
                    format!("\nDid you mean: {}?", e.correction)
                }
            );
            return error_response(docroot, &req, &msg, e.line, 500);
        }
    };
    let title_default = format!("{} - SEPL", file.file_stem().unwrap_or_default().to_string_lossy());
    let stmts_ref: &[crate::ast::Stmt] = &stmts;
    let result = interp.run(stmts_ref);
    let page = interp.page.take().unwrap_or(crate::interp::PageState {
        title: String::new(),
        body: String::new(),
        redirect: None,
        done: false,
        form_open: false,
        content_type: None,
        status: None,
        extra_headers: Vec::new(),
        file_out: None,
        layout: None,
        theme: None,
        appbar: String::new(),
        userchip: String::new(),
        sidebar: String::new(),
        in_sidebar: false,
        stat_index: 0,
    });
    if let Err(e) = result {
        let msg = format!(
            "SEPL error.\nIn {} on line {}\n{}{}",
            file.display(),
            e.line,
            e.msg,
            if e.correction.is_empty() {
                String::new()
            } else {
                format!("\nDid you mean: {}?", e.correction)
            }
        );
        return error_response(docroot, &req, &msg, e.line, 500);
    }
    if let Some(loc) = &page.redirect {
        return Response {
            status: 303,
            content_type: "text/html; charset=utf-8".into(),
            location: Some(loc.clone()),
            cookie: cookie_header(&req, interp.session_id.as_deref()),
            body: Vec::new(),
            headers: page.extra_headers,
            cache: "no-store".to_string(),
        };
    }
    // a page that sets its own non-HTML response type (a JSON API) gets its
    // body sent as-is, without the page wrapper
    if let Some(ct) = &page.content_type {
        if !ct.contains("text/html") {
            return Response {
                status: page.status.unwrap_or(200),
                content_type: ct.clone(),
                location: None,
                cookie: sessions::cookie_for(interp.session_id.as_deref()),
                headers: page.extra_headers,
                cache: "no-store".to_string(),
                body: page.body.into_bytes(),
            };
        }
    }
    // a page can render itself inside a layout: the layout runs with
    // "the page content" holding what the page produced
    let mut body = page.body;
    let mut title = if page.title.is_empty() {
        title_default
    } else {
        page.title
    };
    let mut theme = page.theme.clone().unwrap_or_else(|| "bootstrap".into());
    let mut layout_status = page.status;
    let mut layout_headers = page.extra_headers;
    let mut appbar = page.appbar.clone();
    let mut userchip = page.userchip.clone();
    let mut sidebar = page.sidebar.clone();
    if let Some(layout_name) = &page.layout {
        let layout_path = docroot.join(crate::web::safe_relative(layout_name));
        if layout_path.is_file() && layout_path.starts_with(docroot) {
            if let Ok(layout_stmts) = parse_cached(&layout_path) {
                let mut li = Interp::new(docroot.to_path_buf());
                li.base_dir = docroot.to_path_buf();
                li.page_content = body.clone();
                li.begin_page(req.clone());
                let ls_ref: &[crate::ast::Stmt] = &layout_stmts;
                if li.run(ls_ref).is_ok() {
                    if let Some(lp) = li.page.take() {
                        if !lp.body.is_empty() {
                            body = lp.body;
                        }
                        if !lp.title.is_empty() {
                            title = lp.title;
                        }
                        if let Some(t) = &lp.theme {
                            theme = t.clone();
                        }
                        if lp.status.is_some() {
                            layout_status = lp.status;
                        }
                        if !lp.extra_headers.is_empty() {
                            layout_headers = lp.extra_headers;
                        }
                        // the shell (app bar, sidebar) lives in the layout
                        if !lp.appbar.is_empty() {
                            appbar = lp.appbar;
                        }
                        if !lp.userchip.is_empty() {
                            userchip = lp.userchip;
                        }
                        if !lp.sidebar.is_empty() {
                            sidebar = lp.sidebar;
                        }
                    }
                }
            }
        }
    }
    let cookie = cookie_header(&req, interp.session_id.as_deref());
    let content = if appbar.is_empty() && sidebar.is_empty() {
        format!("<main>\n{}\n</main>", body)
    } else {
        let chip = if userchip.is_empty() {
            String::new()
        } else {
            format!("<span class=\"chip\">{}</span>", html_escape(&userchip))
        };
        let side = if sidebar.is_empty() {
            String::new()
        } else {
            format!("<aside class=\"sidebar\">\n{}\n</aside>", sidebar)
        };
        format!(
            "<input type=\"checkbox\" id=\"sepl-nav\" class=\"sepl-nav-toggle\">\n\
             <div class=\"appbar\"><span class=\"brand\">{}</span>{}\
             <label for=\"sepl-nav\" class=\"sepl-nav-btn\" title=\"Show or hide the menu\">&#9776;</label></div>\n\
             <div class=\"shell\">{}<main>\n{}\n</main></div>",
            html_escape(&appbar),
            chip,
            side,
            body
        )
    };
    let html = wrap_html(&title, &theme, &content);
    let mut headers = vec![
        ("X-Content-Type-Options".to_string(), "nosniff".to_string()),
        ("X-Frame-Options".to_string(), "SAMEORIGIN".to_string()),
        ("Referrer-Policy".to_string(), "strict-origin-when-cross-origin".to_string()),
    ];
    headers.extend(layout_headers);
    Response {
        status: layout_status.unwrap_or(200),
        content_type: page
            .content_type
            .unwrap_or_else(|| "text/html; charset=utf-8".into()),
        location: None,
        cookie,
        headers,
        cache: "no-store".to_string(),
        body: html.into_bytes(),
    }
}

/// The session cookie for a response; Secure is added when the request
/// arrived over HTTPS (directly or through a reverse proxy).
fn cookie_header(req: &Request, sid: Option<&str>) -> Option<String> {
    let https = req
        .headers
        .iter()
        .any(|(k, v)| {
            (k.eq_ignore_ascii_case("x-forwarded-proto") && v.eq_ignore_ascii_case("https"))
                || k.eq_ignore_ascii_case("front-end-https") && v.trim() == "on"
        });
    sessions::cookie_for(sid).map(|c| {
        if https {
            format!("{}; Secure", c)
        } else {
            c
        }
    })
}


fn write_http_response(stream: &mut TcpStream, resp: &Response, head_only: bool) {
    let reason = match resp.status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: {}\r\n",
        resp.status,
        reason,
        resp.content_type,
        resp.body.len(),
        resp.cache
    );
    if let Some(loc) = &resp.location {
        head.push_str(&format!("Location: {}\r\n", loc));
    }
    if let Some(c) = &resp.cookie {
        head.push_str(&format!("Set-Cookie: {}\r\n", c));
    }
    for (k, v) in &resp.headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    if !head_only {
        let _ = stream.write_all(&resp.body);
    }
    let _ = stream.flush();
}

// ---- built-in HTTP server (for trying pages without a web server) ---------

/// Decide the site root from the argument: a folder serves itself; a page
/// file serves its folder with that page as the home page.
pub fn site_root(arg: &Path) -> std::io::Result<(PathBuf, Option<String>)> {
    if arg.is_file() {
        let name = arg
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .ok_or_else(|| std::io::Error::other("bad page name"))?;
        let dir = arg
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        return Ok((dir, Some(name)));
    }
    if !arg.is_dir() {
        return Err(std::io::Error::other(format!(
            "the folder '{}' does not exist",
            arg.display()
        )));
    }
    Ok((arg.to_path_buf(), None))
}

pub fn run_http_on(
    host: &str,
    port: u16,
    docroot: PathBuf,
    quiet: bool,
) -> std::io::Result<()> {
    let (docroot, index_override) = site_root(&docroot)?;
    let listener = TcpListener::bind((host, port))?;
    eprintln!("SEPL web server running at http://{}:{}/", host, port);
    eprintln!("Serving pages from {}", docroot.display());
    eprintln!("Stop it with Ctrl+C.");
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let root = docroot.clone();
        let index_override = index_override.clone();
        thread::spawn(move || {
            let mut stream = stream;
            let started = std::time::Instant::now();
            let req = match read_http_request(&mut stream) {
                Ok(r) => r,
                Err(status) => {
                    let resp = Response {
                        status,
                        content_type: "text/html; charset=utf-8".into(),
                        location: None,
                        cookie: None,
                        headers: Vec::new(),
                        cache: "no-store".to_string(),
                        body: if status == 413 {
                            b"<h1>413</h1><p>That is too big to upload here.</p>".to_vec()
                        } else {
                            b"<h1>400</h1><p>The request could not be read.</p>".to_vec()
                        },
                    };
                    write_http_response(&mut stream, &resp, false);
                    return;
                }
            };
            let head_only = req.1;
            let remote = req.0.remote.clone();
            let what = format!("{} {}", req.0.method, req.0.path);
            let resp = serve_page_as(&root, &req.0, index_override.as_deref());
            write_http_response(&mut stream, &resp, head_only);
            if !quiet {
                log_request(&remote, &what, resp.status, started.elapsed());
            }
        });
    }
    Ok(())
}

/// One access-log line per request: who asked, what, the answer, how long.
fn log_request(remote: &str, what: &str, status: u16, took: std::time::Duration) {
    eprintln!(
        "{} {} -> {} ({} ms)",
        remote,
        what,
        status,
        took.as_millis()
    );
}

fn read_http_request(stream: &mut TcpStream) -> Result<(Request, bool), u16> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).ok().ok_or(400u16)?;
        if n == 0 {
            return Err(400);
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            header_end = pos;
            break;
        }
        if buf.len() > 1_000_000 {
            return Err(400);
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().ok_or(400u16)?.to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or(400u16)?.to_uppercase();
    let uri = parts.next().ok_or(400u16)?.to_string();
    let mut content_length = 0usize;
    let mut content_type = String::new();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut cookie_header = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_string();
            let v = v.trim().to_string();
            let lower = k.to_lowercase();
            if lower == "content-length" {
                content_length = v.parse().unwrap_or(0);
            } else if lower == "content-type" {
                content_type = v.clone();
            } else if lower == "cookie" {
                cookie_header = Some(v.clone());
            }
            headers.push((k, v));
        }
    }
    // refuse unreasonable uploads early
    if content_length > 32_000_000 {
        return Err(413);
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok().ok_or(400u16)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    let (path_part, query_part) = match uri.split_once('?') {
        Some((p, q)) => (p.to_string(), Some(q.to_string())),
        None => (uri.clone(), None),
    };
    let is_head = method == "HEAD";
    let (post, files) = parse_body(&method, &content_type, &body);
    Ok((
        Request {
            method,
            path: url_decode(&path_part),
            query: query_part.map(|q| parse_pairs(&q)).unwrap_or_default(),
            post,
            cookies: cookie_pairs(cookie_header.as_deref()),
            headers,
            files,
            pieces: vec![],
            remote: stream
                .peer_addr()
                .map(|a| a.ip().to_string())
                .unwrap_or_default(),
            raw_body: String::from_utf8_lossy(&body).to_string(),
        },
        is_head,
    ))
}

/// Parse a POST body: urlencoded fields or multipart/form-data (uploads).
fn parse_body(method: &str, content_type: &str, body: &[u8]) -> (Vec<(String, String)>, Vec<(String, String, Vec<u8>)>) {
    if method != "POST" && method != "PUT" {
        return (vec![], vec![]);
    }
    if content_type.to_lowercase().starts_with("multipart/form-data") {
        let boundary = content_type
            .split(';')
            .map(|p| p.trim())
            .find_map(|p| p.strip_prefix("boundary="))
            .unwrap_or("")
            .trim_matches('"');
        if boundary.is_empty() {
            return (vec![], vec![]);
        }
        return parse_multipart(body, boundary);
    }
    (parse_pairs(&String::from_utf8_lossy(body)), vec![])
}

/// Minimal multipart/form-data parser: fields and files.
fn parse_multipart(
    body: &[u8],
    boundary: &str,
) -> (Vec<(String, String)>, Vec<(String, String, Vec<u8>)>) {
    let mut fields = Vec::new();
    let mut files = Vec::new();
    let delim = format!("--{}", boundary);
    for part in split_bytes(body, delim.as_bytes()) {
        // each part: optional \r\n, headers, \r\n\r\n, content, \r\n
        let part = strip_leading_crlf(part);
        let head_end = match find_subsequence(part, b"\r\n\r\n") {
            Some(p) => p,
            None => continue,
        };
        let head = String::from_utf8_lossy(&part[..head_end]).to_string();
        let mut content = &part[head_end + 4..];
        if content.ends_with(b"\r\n") {
            content = &content[..content.len() - 2];
        }
        let mut name = String::new();
        let mut filename = String::new();
        for line in head.split("\r\n") {
            let lower = line.to_lowercase();
            if lower.starts_with("content-disposition:") {
                for attr in line.split(';').map(|a| a.trim()) {
                    if let Some(v) = attr.strip_prefix("name=") {
                        name = v.trim_matches('"').to_string();
                    } else if let Some(v) = attr.strip_prefix("filename=") {
                        filename = v.trim_matches('"').to_string();
                    }
                }
            }
        }
        if name.is_empty() {
            continue;
        }
        if filename.is_empty() {
            fields.push((name, String::from_utf8_lossy(content).to_string()));
        } else if !content.is_empty() {
            files.push((name, filename, content.to_vec()));
        }
    }
    (fields, files)
}

fn split_bytes<'a>(haystack: &'a [u8], needle: &[u8]) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut rest = haystack;
    while let Some(pos) = find_subsequence(rest, needle) {
        out.push(&rest[..pos]);
        rest = &rest[pos + needle.len()..];
    }
    out.push(rest);
    out
}

fn strip_leading_crlf(b: &[u8]) -> &[u8] {
    if b.starts_with(b"\r\n") {
        &b[2..]
    } else if b.starts_with(b"\n") {
        &b[1..]
    } else {
        b
    }
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|w| w == needle)
}

// ---- FastCGI ---------------------------------------------------------------

const FCGI_VERSION: u8 = 1;
const FCGI_BEGIN_REQUEST: u8 = 1;
const FCGI_ABORT_REQUEST: u8 = 2;
const FCGI_END_REQUEST: u8 = 3;
const FCGI_PARAMS: u8 = 4;
const FCGI_STDIN: u8 = 5;
const FCGI_STDOUT: u8 = 6;

pub fn run_fcgi_on(
    host: &str,
    port: u16,
    docroot: PathBuf,
    _quiet: bool,
) -> std::io::Result<()> {
    let (docroot, _index_override) = site_root(&docroot)?;
    let listener = TcpListener::bind((host, port))?;
    eprintln!("SEPL FastCGI server listening on {}:{}", host, port);
    eprintln!("Serving pages from {}", docroot.display());
    eprintln!("Point your web server's FastCGI at this port (role: responder).");
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let root = docroot.clone();
        thread::spawn(move || handle_fcgi_connection(stream, &root));
    }
    Ok(())
}

fn read_exact_vec(stream: &mut TcpStream, n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0u8; n];
    stream.read_exact(&mut buf)?;
    Ok(buf)
}

fn handle_fcgi_connection(mut stream: TcpStream, docroot: &Path) {
    let mut params_raw: Vec<u8> = Vec::new();
    let mut stdin_raw: Vec<u8> = Vec::new();
    let mut params_done = false;
    let mut request_id = 0u16;
    loop {
        // --- one record header
        let header = match read_exact_vec(&mut stream, 8) {
            Ok(h) => h,
            Err(_) => return,
        };
        let version = header[0];
        if version != FCGI_VERSION {
            return;
        }
        let rec_type = header[1];
        let rid = u16::from_be_bytes([header[2], header[3]]);
        let content_length =
            u16::from_be_bytes([header[4], header[5]]) as usize;
        let padding = header[6] as usize;
        let content = match read_exact_vec(&mut stream, content_length + padding) {
            Ok(c) => c.split_at(content_length).0.to_vec(),
            Err(_) => return,
        };
        match rec_type {
            FCGI_BEGIN_REQUEST => {
                // role = content[0..2]; we only answer the responder role
                params_raw.clear();
                stdin_raw.clear();
                params_done = false;
                request_id = rid;
            }
            FCGI_ABORT_REQUEST => {
                return;
            }
            FCGI_PARAMS => {
                params_raw.extend_from_slice(&content);
                if content.is_empty() {
                    params_done = true;
                }
            }
            FCGI_STDIN => {
                stdin_raw.extend_from_slice(&content);
                if params_done && content.is_empty() {
                    // end of params + end of stdin: run the page
                    let params = decode_params(&params_raw);
                    let req = request_from_params(&params, &stdin_raw);
                    let resp = serve_page(docroot, &req);
                    if send_fcgi_response(&mut stream, request_id, &resp).is_err()
                    {
                        return;
                    }
                    params_raw.clear();
                    stdin_raw.clear();
                    params_done = false;
                }
            }
            _ => {}
        }
    }
}

fn decode_params(raw: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < raw.len() {
        let read_len = |raw: &[u8], i: &mut usize| -> u32 {
            let b = raw[*i];
            if b & 0x80 != 0 {
                let v = u32::from_be_bytes([
                    raw[*i] & 0x7F,
                    raw[*i + 1],
                    raw[*i + 2],
                    raw[*i + 3],
                ]);
                *i += 4;
                v
            } else {
                *i += 1;
                b as u32
            }
        };
        let klen = read_len(raw, &mut i) as usize;
        let vlen = read_len(raw, &mut i) as usize;
        if i + klen + vlen > raw.len() {
            break;
        }
        let key = String::from_utf8_lossy(&raw[i..i + klen]).to_string();
        let val = String::from_utf8_lossy(&raw[i + klen..i + klen + vlen]).to_string();
        i += klen + vlen;
        out.push((key, val));
    }
    out
}

fn request_from_params(params: &[(String, String)], stdin: &[u8]) -> Request {
    let get = |k: &str| -> String {
        params
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    let request_uri = get("REQUEST_URI");
    let script_name = get("SCRIPT_NAME");
    let path = if !script_name.is_empty() && script_name.ends_with(".se") {
        script_name.clone()
    } else if !request_uri.is_empty() {
        request_uri.split('?').next().unwrap_or("/").to_string()
    } else {
        "/index.se".to_string()
    };
    let query_string = get("QUERY_STRING");
    let query = if query_string.is_empty() {
        request_uri
            .split_once('?')
            .map(|(_, q)| parse_pairs(q))
            .unwrap_or_default()
    } else {
        parse_pairs(&query_string)
    };
    let method = {
        let m = get("REQUEST_METHOD");
        if m.is_empty() { "GET".to_string() } else { m.to_uppercase() }
    };
    let content_type = get("CONTENT_TYPE");
    let (post, files) = parse_body(&method, &content_type, stdin);
    let cookie_header = get("HTTP_COOKIE");
    let mut headers: Vec<(String, String)> = Vec::new();
    for (k, v) in params {
        if let Some(h) = k.strip_prefix("HTTP_") {
            headers.push((h.replace('_', "-"), v.clone()));
        }
    }
    Request {
        method,
        path: url_decode(&path),
        query,
        post,
        cookies: cookie_pairs(if cookie_header.is_empty() { None } else { Some(&cookie_header) }),
        headers,
        files,
        pieces: vec![],
        remote: get("REMOTE_ADDR"),
        raw_body: String::from_utf8_lossy(stdin).to_string(),
    }
}

fn send_fcgi_response(
    stream: &mut TcpStream,
    request_id: u16,
    resp: &Response,
) -> std::io::Result<()> {
    // headers + body go over STDOUT
    let reason = match resp.status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let mut head = format!(
        "Status: {} {}\r\nContent-Type: {}\r\nCache-Control: {}\r\n",
        resp.status, reason, resp.content_type, resp.cache
    );
    if let Some(loc) = &resp.location {
        head.push_str(&format!("Location: {}\r\n", loc));
    }
    if let Some(c) = &resp.cookie {
        head.push_str(&format!("Set-Cookie: {}\r\n", c));
    }
    for (k, v) in &resp.headers {
        head.push_str(&format!("{}: {}\r\n", k, v));
    }
    head.push_str("\r\n");
    let mut stdout = Vec::with_capacity(head.len() + resp.body.len());
    stdout.extend_from_slice(head.as_bytes());
    stdout.extend_from_slice(&resp.body);
    for chunk in stdout.chunks(65000) {
        write_record(stream, request_id, FCGI_STDOUT, chunk)?;
    }
    write_record(stream, request_id, FCGI_STDOUT, b"")?;
    // END_REQUEST: appStatus=0 (BE), protocolStatus=0 (REQUEST_COMPLETE)
    let end = [0, 0, 0, 0, 0, 0, 0, 0];
    write_record(stream, request_id, FCGI_END_REQUEST, &end)?;
    Ok(())
}

fn write_record(
    stream: &mut TcpStream,
    request_id: u16,
    rec_type: u8,
    content: &[u8],
) -> std::io::Result<()> {
    let mut header = vec![FCGI_VERSION, rec_type];
    header.extend_from_slice(&request_id.to_be_bytes());
    header.extend_from_slice(&(content.len() as u16).to_be_bytes());
    header.push(0); // padding
    header.push(0); // reserved
    stream.write_all(&header)?;
    stream.write_all(content)?;
    stream.flush()
}
