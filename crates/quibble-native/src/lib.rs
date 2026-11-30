//! Native-only helpers shared by the desktop/mobile app and the dev server.
//!
//! The core is sans-IO; this crate is the I/O: HTTP (no CORS in the way), a
//! key-value store on disk, Google sign-in via the loopback flow, and memory
//! detection for the model recommender.

use base64::Engine;
use quibble_core::llm::HttpRequest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Serialize, Deserialize)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// Perform a request built by the core. Non-2xx replies are returned, not treated as errors,
/// so the core can surface the provider's own error message.
pub fn http(req: &HttpRequest) -> Result<HttpResponse, String> {
    if !(req.url.starts_with("http://") || req.url.starts_with("https://")) {
        return Err("Only http(s) addresses are allowed.".into());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .build();
    let mut r = agent.request(&req.method, &req.url);
    for (k, v) in &req.headers {
        r = r.set(k, v);
    }
    let result = if req.body.is_empty() && req.method.eq_ignore_ascii_case("GET") {
        r.call()
    } else {
        r.send_string(&req.body)
    };
    match result {
        Ok(resp) => {
            let status = resp.status();
            Ok(HttpResponse {
                status,
                body: resp.into_string().map_err(|e| e.to_string())?,
            })
        }
        Err(ureq::Error::Status(status, resp)) => Ok(HttpResponse {
            status,
            body: resp.into_string().unwrap_or_default(),
        }),
        Err(ureq::Error::Transport(t)) => Err(friendly_transport_error(&req.url, &t.to_string())),
    }
}

fn friendly_transport_error(url: &str, raw: &str) -> String {
    if url.contains("localhost:11434") || url.contains("127.0.0.1:11434") {
        format!("Could not reach Ollama at {}. Is it running? Start the Ollama app or run `ollama serve`. ({raw})", url.split("/api").next().unwrap_or(url))
    } else {
        format!("Network error: {raw}")
    }
}

/// Total physical memory in GB, rounded to the nearest whole number.
pub fn memory_gb() -> f32 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    (sys.total_memory() as f64 / 1024.0 / 1024.0 / 1024.0).round() as f32
}

/// A flat key → JSON-text store: one file per key under a directory.
/// Used for settings, habits and locally saved notebooks.
pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl AsRef<Path>) -> Result<Self, String> {
        std::fs::create_dir_all(dir.as_ref()).map_err(|e| e.to_string())?;
        Ok(Store {
            dir: dir.as_ref().to_path_buf(),
        })
    }

    fn path(&self, key: &str) -> Result<PathBuf, String> {
        if key.is_empty()
            || key.len() > 120
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
            || key.contains("..")
        {
            return Err(format!("invalid storage key “{key}”"));
        }
        Ok(self.dir.join(format!("{}.json", key.replace(':', "__"))))
    }

    pub fn get(&self, key: &str) -> Result<Option<String>, String> {
        match std::fs::read_to_string(self.path(key)?) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Write-then-rename so a crash mid-save never leaves half a notebook.
    pub fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let path = self.path(key)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, value).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    pub fn delete(&self, key: &str) -> Result<(), String> {
        match std::fs::remove_file(self.path(key)?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn keys(&self, prefix: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(&self.dir).map_err(|e| e.to_string())? {
            let name = entry
                .map_err(|e| e.to_string())?
                .file_name()
                .to_string_lossy()
                .to_string();
            if let Some(stem) = name.strip_suffix(".json") {
                let key = stem.replace("__", ":");
                if key.starts_with(prefix) {
                    out.push(key);
                }
            }
        }
        out.sort();
        Ok(out)
    }
}

// ----------------------------------------------------------------------------------------------
// Google sign-in (OAuth 2.0 loopback flow with PKCE), for Drive's `drive.file` scope.
// ----------------------------------------------------------------------------------------------

pub const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct GoogleToken {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: String,
}

fn random_urlsafe(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::getrandom(&mut buf).map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf))
}

fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn form_post(url: &str, fields: &[(&str, &str)]) -> Result<GoogleToken, String> {
    let body = fields
        .iter()
        .map(|(k, v)| format!("{k}={}", pct(v)))
        .collect::<Vec<_>>()
        .join("&");
    let req = HttpRequest {
        url: url.into(),
        method: "POST".into(),
        headers: [(
            "Content-Type".to_string(),
            "application/x-www-form-urlencoded".to_string(),
        )]
        .into(),
        body,
    };
    let resp = http(&req)?;
    let v: serde_json::Value = serde_json::from_str(&resp.body)
        .map_err(|_| "Google returned an unreadable reply.".to_string())?;
    if let Some(e) = v.get("error") {
        return Err(format!(
            "Google sign-in failed: {} {}",
            e.as_str().unwrap_or(""),
            v.get("error_description")
                .and_then(|d| d.as_str())
                .unwrap_or("")
        ));
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// Run the sign-in. `open_browser` is called with the URL the user must visit;
/// the function then waits (up to 3 minutes) for Google to redirect back to a
/// one-shot listener on 127.0.0.1.
///
/// `client_id`/`client_secret` are the user's own "Desktop app" OAuth client.
/// (Google issues a secret for desktop clients but does not treat it as confidential.)
pub fn google_sign_in(
    client_id: &str,
    client_secret: &str,
    open_browser: impl FnOnce(&str),
) -> Result<GoogleToken, String> {
    if client_id.trim().is_empty() {
        return Err("Add your Google OAuth client ID in Settings → Google Drive first (docs/SETUP.md shows how).".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}");
    let verifier = random_urlsafe(48)?;
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(verifier.as_bytes()));
    let state = random_urlsafe(16)?;
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&access_type=offline&prompt=consent",
        pct(client_id.trim()),
        pct(&redirect),
        pct(DRIVE_SCOPE),
        challenge,
        state
    );
    open_browser(&url);

    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    let code = loop {
        if std::time::Instant::now() > deadline {
            return Err("Timed out waiting for Google sign-in.".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false).ok();
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).ok();
                let path = line.split_whitespace().nth(1).unwrap_or("");
                let query = path.split_once('?').map(|x| x.1).unwrap_or("");
                let get = |k: &str| {
                    query.split('&').find_map(|kv| {
                        kv.split_once('=')
                            .filter(|(a, _)| *a == k)
                            .map(|(_, v)| v.to_string())
                    })
                };
                let (msg, result) = match (get("code"), get("state"), get("error")) {
                    (Some(c), Some(s), _) if s == state => (
                        "Signed in. You can close this tab and go back to Quibble.",
                        Some(Ok(c)),
                    ),
                    (_, _, Some(e)) => (
                        "Sign-in was cancelled.",
                        Some(Err(format!("Google sign-in was not completed ({e})"))),
                    ),
                    _ => ("Nothing to see here.", None), // favicon etc.
                };
                let page = format!("<!doctype html><meta charset=utf-8><title>Quibble</title><body style='font:18px system-ui;background:#f6f4e6;color:#34402f;display:grid;place-items:center;height:90vh'><p>📚 {msg}</p>");
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
                match result {
                    Some(Ok(c)) => break c,
                    Some(Err(e)) => return Err(e),
                    None => continue,
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(150))
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    // codes arrive percent-encoded
    let code = percent_decode(&code);
    form_post(
        "https://oauth2.googleapis.com/token",
        &[
            ("client_id", client_id.trim()),
            ("client_secret", client_secret.trim()),
            ("code", &code),
            ("code_verifier", &verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ],
    )
}

pub fn google_refresh(
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<GoogleToken, String> {
    let mut t = form_post(
        "https://oauth2.googleapis.com/token",
        &[
            ("client_id", client_id.trim()),
            ("client_secret", client_secret.trim()),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ],
    )?;
    if t.refresh_token.is_empty() {
        t.refresh_token = refresh_token.to_string();
    }
    Ok(t)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            // work on bytes: the two characters after '%' may not be ASCII at all
            let hex = b
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok());
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_round_trip_and_key_safety() {
        let dir = std::env::temp_dir().join(format!("quibble-test-{}", std::process::id()));
        let s = Store::new(&dir).unwrap();
        s.set("notebook:abc", "{\"a\":1}").unwrap();
        s.set("settings", "{}").unwrap();
        assert_eq!(s.get("notebook:abc").unwrap().unwrap(), "{\"a\":1}");
        assert_eq!(s.keys("notebook:").unwrap(), vec!["notebook:abc"]);
        assert!(s.get("missing").unwrap().is_none());
        assert!(s.set("../evil", "x").is_err());
        assert!(s.set("a/b", "x").is_err());
        s.delete("notebook:abc").unwrap();
        assert!(s.keys("notebook:").unwrap().is_empty());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn decoding() {
        assert_eq!(percent_decode("4%2F0Ab_c%2Dd"), "4/0Ab_c-d");
        assert_eq!(pct("a b/c"), "a%20b%2Fc");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%é+x"), "%é x");
    }

    #[test]
    fn memory_is_detected() {
        assert!(memory_gb() >= 1.0);
    }

    #[test]
    fn refuses_non_http() {
        let r = HttpRequest {
            url: "file:///etc/passwd".into(),
            method: "GET".into(),
            headers: Default::default(),
            body: String::new(),
        };
        assert!(http(&r).is_err());
    }
}
