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

// ---- sessions (in-process, keyed by the seplsid cookie) --------------------

fn sessions_store() -> &'static Mutex<HashMap<String, HashMap<String, String>>> {
    static STORE: LazyLock<Mutex<HashMap<String, HashMap<String, String>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    &STORE
}

pub mod sessions {
    use super::*;

    pub fn session_from(req: &Request) -> Option<String> {
        req.cookies
            .iter()
            .find(|(k, _)| k == "seplsid")
            .map(|(_, v)| v.clone())
    }

    fn new_sid() -> String {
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

    pub fn session_get(sid: Option<&str>, key: &str) -> crate::value::Value {
        let sid = match sid {
            Some(s) => s,
            None => return crate::value::Value::Text(String::new()),
        };
        let store = sessions_store().lock().unwrap();
        crate::value::Value::Text(
            store
                .get(sid)
                .and_then(|m| m.get(key).cloned())
                .unwrap_or_default(),
        )
    }

    pub fn session_set(
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
        key: &str,
        value: &str,
    ) {
        if sid.is_none() {
            // adopt an existing cookie from the request if there is one
            *sid = req.and_then(session_from);
        }
        let sid = sid.get_or_insert_with(new_sid).clone();
        let mut store = sessions_store().lock().unwrap();
        store.entry(sid).or_default().insert(key.to_string(), value.to_string());
        *changed = true;
    }

    pub fn cookie_for(sid: Option<&str>) -> Option<String> {
        sid.map(|s| format!("seplsid={}; Path=/; HttpOnly; SameSite=Lax", s))
    }

    /// Wipe a session's data (logout). A fresh empty session (with a fresh
    /// id) takes its place, so a flash message set after logging out is not
    /// lost — and the old id is dead either way.
    pub fn session_destroy(
        current: Option<&str>,
        req: Option<&Request>,
        sid_out: &mut Option<String>,
    ) {
        // adopt the request cookie if the page has not touched the session yet
        let sid = match current {
            Some(s) => Some(s.to_string()),
            None => req.and_then(session_from),
        };
        if let Some(s) = &sid {
            sessions_store().lock().unwrap().remove(s);
        }
        let fresh = new_sid();
        sessions_store().lock().unwrap().insert(fresh.clone(), HashMap::new());
        *sid_out = Some(fresh);
    }

    /// session_regenerate_id: keep the data, move it to a fresh id.
    pub fn session_renew(
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
    ) {
        if sid.is_none() {
            *sid = req.and_then(session_from);
        }
        let old = match sid.take() {
            Some(o) => o,
            None => return, // nothing to renew; a fresh id is made on first set
        };
        let new = new_sid();
        let mut store = sessions_store().lock().unwrap();
        let data = store.remove(&old).unwrap_or_default();
        store.insert(new.clone(), data);
        drop(store);
        *sid = Some(new);
        *changed = true;
    }

    const FLASH_PREFIX: &str = "__flash:";

    /// Set a flash message: remembered until the next page reads it.
    pub fn flash_set(
        sid: &mut Option<String>,
        req: Option<&Request>,
        changed: &mut bool,
        key: &str,
        value: &str,
    ) {
        session_set(sid, req, changed, &format!("{}{}", FLASH_PREFIX, key), value);
    }

    /// Read a flash message: returns it once, then it is gone.
    pub fn flash_get(sid: Option<&str>, key: &str) -> crate::value::Value {
        let sid = match sid {
            Some(s) => s,
            None => return crate::value::Value::Text(String::new()),
        };
        let full = format!("{}{}", FLASH_PREFIX, key);
        let mut store = sessions_store().lock().unwrap();
        if let Some(data) = store.get_mut(sid) {
            if let Some(v) = data.remove(&full) {
                return crate::value::Value::Text(v);
            }
        }
        crate::value::Value::Text(String::new())
    }
}

// ---- helpers ----------------------------------------------------------------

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
fn page_file(docroot: &Path, url_path: &str) -> Option<PathBuf> {
    let mut rel = url_path.trim_start_matches('/');
    if rel.is_empty() {
        rel = "index.se";
    }
    let mut candidate = docroot.join(rel);
    if candidate.is_dir() {
        candidate = candidate.join("index.se");
    }
    if !candidate.extension().map(|e| e == "se").unwrap_or(false)
        && !candidate.exists()
    {
        candidate.set_extension("se");
    }
    if candidate.exists() && candidate.starts_with(docroot) {
        Some(candidate)
    } else {
        None
    }
}

// ---- page execution -----------------------------------------------------------

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub location: Option<String>,
    pub cookie: Option<String>,
}

pub const DEFAULT_CSS: &str = r#"
:root { color-scheme: light dark; }
* { box-sizing: border-box; }
body {
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
  line-height: 1.6; margin: 0; background: #f6f7f9; color: #1c2430;
}
main { max-width: 46rem; margin: 2.5rem auto; padding: 0 1.25rem 4rem; }
h1, h2, h3 { line-height: 1.25; color: #122033; }
a { color: #0b62d6; text-decoration: none; }
a:hover { text-decoration: underline; }
table { border-collapse: collapse; margin: 1rem 0; background: #fff; width: 100%; }
th, td { border: 1px solid #d9dee6; padding: 0.45rem 0.8rem; text-align: left; }
th { background: #eef2f7; }
ul { padding-left: 1.4rem; }
img { max-width: 100%; border-radius: 6px; }
form { background: #fff; border: 1px solid #d9dee6; border-radius: 8px;
       padding: 1rem 1.25rem; margin: 1rem 0; }
.field { margin: 0.8rem 0; display: flex; flex-direction: column; gap: 0.3rem; }
.field.check { flex-direction: row; align-items: center; gap: 0.5rem; }
input, textarea, select {
  font: inherit; padding: 0.45rem 0.6rem; border: 1px solid #b9c2cf;
  border-radius: 6px; background: #fff; color: inherit; max-width: 24rem;
}
button {
  font: inherit; padding: 0.5rem 1.3rem; border: 0; border-radius: 6px;
  background: #0b62d6; color: #fff; cursor: pointer;
}
button:hover { background: #0951b4; }
code, pre { background: #eef2f7; border-radius: 4px; font-size: 0.95em; }
pre { padding: 0.8rem; overflow-x: auto; }
p.lead { font-size: 1.12em; color: #44515f; }
"#;

/// Run one SEPL page and build the response.
pub fn serve_page(docroot: &Path, req: &Request) -> Response {
    let mut interp = Interp::new(docroot.to_path_buf());
    interp.base_dir = docroot.to_path_buf();
    interp.begin_page(req.clone());
    let file = match page_file(docroot, &req.path) {
        Some(f) => f,
        None => {
            return Response {
                status: 404,
                content_type: "text/html; charset=utf-8".into(),
                location: None,
                cookie: None,
                body: b"<h1>404</h1><p>That page does not exist.</p>"
                    .to_vec(),
            };
        }
    };
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(_) => {
            return Response {
                status: 500,
                content_type: "text/html; charset=utf-8".into(),
                location: None,
                cookie: None,
                body: b"<h1>Error</h1><p>The page could not be read.</p>".to_vec(),
            };
        }
    };
    let stmts = match crate::parser::parse_source(&src) {
        Ok(s) => s,
        Err(e) => {
            let msg = html_escape(&format!(
                "SEPL cannot read that line.\nIn {} on line {}\n{}{}",
                file.display(),
                e.line,
                e.msg,
                if e.correction.is_empty() {
                    String::new()
                } else {
                    format!("\nDid you mean: {}?", e.correction)
                }
            ));
            return Response {
                status: 500,
                content_type: "text/html; charset=utf-8".into(),
                location: None,
                cookie: None,
                body: format!("<pre>{}</pre>", msg).into_bytes(),
            };
        }
    };
    let title_default = format!("{} - SEPL", file.file_stem().unwrap_or_default().to_string_lossy());
    let result = interp.run(&stmts);
    let page = interp.page.take().unwrap_or(crate::interp::PageState {
        title: String::new(),
        body: String::new(),
        redirect: None,
        done: false,
        form_open: false,
    });
    if let Err(e) = result {
        let msg = html_escape(&format!(
            "SEPL error.\nIn {} on line {}\n{}{}",
            file.display(),
            e.line,
            e.msg,
            if e.correction.is_empty() {
                String::new()
            } else {
                format!("\nDid you mean: {}?", e.correction)
            }
        ));
        return Response {
            status: 500,
            content_type: "text/html; charset=utf-8".into(),
            location: None,
            cookie: None,
            body: format!("<pre>{}</pre>", msg).into_bytes(),
        };
    }
    if let Some(loc) = &page.redirect {
        return Response {
            status: 303,
            content_type: "text/html; charset=utf-8".into(),
            location: Some(loc.clone()),
            cookie: sessions::cookie_for(interp.session_id.as_deref()),
            body: Vec::new(),
        };
    }
    let title = if page.title.is_empty() {
        title_default
    } else {
        page.title
    };
    let html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<style>{}</style>\n</head>\n<body>\n<main>\n{}\n</main>\n</body>\n</html>\n",
        html_escape(&title),
        DEFAULT_CSS,
        page.body
    );
    Response {
        status: 200,
        content_type: "text/html; charset=utf-8".into(),
        location: None,
        cookie: sessions::cookie_for(interp.session_id.as_deref()),
        body: html.into_bytes(),
    }
}

fn write_http_response(stream: &mut TcpStream, resp: &Response, head_only: bool) {
    let reason = match resp.status {
        200 => "OK",
        303 => "See Other",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n",
        resp.status,
        reason,
        resp.content_type,
        resp.body.len()
    );
    if let Some(loc) = &resp.location {
        head.push_str(&format!("Location: {}\r\n", loc));
    }
    if let Some(c) = &resp.cookie {
        head.push_str(&format!("Set-Cookie: {}\r\n", c));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    if !head_only {
        let _ = stream.write_all(&resp.body);
    }
    let _ = stream.flush();
}

// ---- built-in HTTP server (for trying pages without a web server) ---------

pub fn run_http(port: u16, docroot: PathBuf) -> std::io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    eprintln!("SEPL web server running at http://localhost:{}/", port);
    eprintln!("Serving pages from {}", docroot.display());
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(s) => s,
            Err(_) => continue,
        };
        let root = docroot.clone();
        thread::spawn(move || {
            let mut stream = stream;
            let req = match read_http_request(&mut stream) {
                Some(r) => r,
                None => return,
            };
            let head_only = req.1;
            let resp = serve_page(&root, &req.0);
            write_http_response(&mut stream, &resp, head_only);
        });
    }
    Ok(())
}

fn read_http_request(stream: &mut TcpStream) -> Option<(Request, bool)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            header_end = pos;
            break;
        }
        if buf.len() > 1_000_000 {
            return None;
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?.to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_uppercase();
    let uri = parts.next()?.to_string();
    let mut content_length = 0usize;
    let mut cookie_header = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let k = k.trim().to_lowercase();
            let v = v.trim();
            if k == "content-length" {
                content_length = v.parse().unwrap_or(0);
            } else if k == "cookie" {
                cookie_header = Some(v.to_string());
            }
        }
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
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
    let post = if method == "POST" {
        let body_text = String::from_utf8_lossy(&body);
        parse_pairs(&body_text)
    } else {
        vec![]
    };
    Some((
        Request {
            method,
            path: url_decode(&path_part),
            query: query_part.map(|q| parse_pairs(&q)).unwrap_or_default(),
            post,
            cookies: cookie_pairs(cookie_header.as_deref()),
        },
        is_head,
    ))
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

pub fn run_fcgi(port: u16, docroot: PathBuf) -> std::io::Result<()> {
    let listener = TcpListener::bind(("0.0.0.0", port))?;
    eprintln!("SEPL FastCGI server listening on port {}", port);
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
    let post = if method == "POST" {
        parse_pairs(&String::from_utf8_lossy(stdin))
    } else {
        vec![]
    };
    let cookie_header = get("HTTP_COOKIE");
    Request {
        method,
        path: url_decode(&path),
        query,
        post,
        cookies: cookie_pairs(if cookie_header.is_empty() { None } else { Some(&cookie_header) }),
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
        303 => "See Other",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let mut head = format!(
        "Status: {} {}\r\nContent-Type: {}\r\n",
        resp.status, reason, resp.content_type
    );
    if let Some(loc) = &resp.location {
        head.push_str(&format!("Location: {}\r\n", loc));
    }
    if let Some(c) = &resp.cookie {
        head.push_str(&format!("Set-Cookie: {}\r\n", c));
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
