//! `quibble-server` — run Quibble's UI in any browser, backed by the native core.
//!
//!     cargo run -p quibble-server            # serves ./ui on http://127.0.0.1:4777
//!     cargo run -p quibble-server -- --port 5000 --ui path/to/ui
//!
//! Endpoints (same-origin only, loopback only):
//!   POST /rpc      {"method": "...", "params": {...}}  → the core's reply
//!   POST /http     an HttpRequest built by the core    → {"status", "body"}  (so the page is not blocked by CORS)
//!   GET  /sysinfo  → {"ram_gb": 16}
//!   GET  /*        static files from the UI folder

use quibble_core::llm::HttpRequest;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use tiny_http::{Header, Method, Response, Server};

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn json_response(v: Value, status: u16) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(v.to_string())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let port: u16 = flag("--port").and_then(|p| p.parse().ok()).unwrap_or(4777);
    let ui = PathBuf::from(flag("--ui").unwrap_or_else(|| "ui".into()));
    if !ui.join("index.html").exists() {
        eprintln!(
            "No UI found at {} — run from the repository root or pass --ui <folder>.",
            ui.display()
        );
        std::process::exit(1);
    }
    // Loopback only: this server can make outbound requests on the page's behalf.
    let server = Server::http(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!("Could not listen on port {port}: {e}");
        std::process::exit(1);
    });
    let origins = [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    ];
    println!("📚 Quibble is at http://127.0.0.1:{port}  (Ctrl+C to stop)");

    for mut request in server.incoming_requests() {
        let url = request.url().to_string();
        let path = url.split('?').next().unwrap_or("/").to_string();
        let origin = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Origin"))
            .map(|h| h.value.as_str().to_string());
        let same_origin = origin.as_ref().map(|o| origins.contains(o)).unwrap_or(true);

        let response = match (request.method(), path.as_str()) {
            (Method::Post, "/rpc") | (Method::Post, "/http") if !same_origin => {
                json_response(json!({"error": "cross-origin requests are refused"}), 403)
            }
            (Method::Post, "/rpc") => {
                let mut body = String::new();
                let _ = request
                    .as_reader()
                    .take(64 * 1024 * 1024)
                    .read_to_string(&mut body);
                let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let method = v.get("method").and_then(|m| m.as_str()).unwrap_or("");
                let params = v.get("params").cloned().unwrap_or(Value::Null);
                Response::from_string(quibble_core::call(method, &params.to_string()))
                    .with_header(header("Content-Type", "application/json"))
            }
            (Method::Post, "/http") => {
                let mut body = String::new();
                let _ = request
                    .as_reader()
                    .take(16 * 1024 * 1024)
                    .read_to_string(&mut body);
                match serde_json::from_str::<HttpRequest>(&body) {
                    Ok(req) => match quibble_native::http(&req) {
                        Ok(r) => json_response(json!({"status": r.status, "body": r.body}), 200),
                        Err(e) => json_response(json!({"error": e}), 200),
                    },
                    Err(e) => json_response(json!({"error": e.to_string()}), 400),
                }
            }
            (Method::Get, "/sysinfo") => {
                json_response(json!({"ram_gb": quibble_native::memory_gb()}), 200)
            }
            (Method::Get, _) => {
                let rel = if path == "/" {
                    "index.html"
                } else {
                    path.trim_start_matches('/')
                };
                let rel = Path::new(rel);
                // no "..", no absolute paths
                if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
                    json_response(json!({"error": "bad path"}), 400)
                } else {
                    let full = ui.join(rel);
                    match std::fs::read(&full) {
                        Ok(bytes) => Response::from_data(bytes)
                            .with_header(header("Content-Type", mime(&full)))
                            .with_header(header("Cache-Control", "no-store")),
                        Err(_) => json_response(json!({"error": "not found"}), 404),
                    }
                }
            }
            _ => json_response(json!({"error": "method not allowed"}), 405),
        };
        let _ = request.respond(response);
    }
}
