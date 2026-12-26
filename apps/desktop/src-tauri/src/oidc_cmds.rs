//! Sign-in with BlueID as a native app (RFC 8252; BlueID contract 1.19 §3.1, public client `blueoffice-desktop`).
//!
//! - The redirect is a one-shot loopback listener on `127.0.0.1` with a port chosen at run time (RFC 8252 §7.3); the
//!   browser's request is forwarded to the web view as the `auth-callback` event.
//! - Discovery and the token endpoint are called natively: the identity provider sends no CORS headers for the web view.
//!   `BLUEOFFICE_OIDC_CA` (a PEM file) replaces the Mozilla roots for a development identity provider with its own CA.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Path of the loopback redirect (`http://127.0.0.1:{port}/oauth/callback`, registered at BlueID without a port).
pub const CALLBACK_PATH: &str = "/oauth/callback";

/// How long the listener waits for the browser.
const WAIT: Duration = Duration::from_mins(10);

/// Page shown in the browser once the app has the answer (it cannot use the app's translations).
const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><title>BlueOffice</title>\
<p style=\"font:16px system-ui;margin:3em\">Signed in: you can close this page and return to BlueOffice.<br>\
<span lang=vi>Đã đăng nhập, bạn có thể đóng trang này và quay lại BlueOffice.</span></p>";

/// Starts the loopback listener and returns its port; the redirect arrives as `auth-callback`
/// (`http://127.0.0.1:{port}/oauth/callback?code=…&state=…`).
#[tauri::command]
pub fn oidc_loopback_start(app: AppHandle) -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        if let Some(target) = wait_for_callback(&listener, Instant::now() + WAIT) {
            let _ = app.emit("auth-callback", format!("http://127.0.0.1:{port}{target}"));
        }
    });
    Ok(port)
}

/// Accepts connections until one asks for the callback path; returns its request target (`/oauth/callback?…`).
fn wait_for_callback(listener: &TcpListener, deadline: Instant) -> Option<String> {
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(target) = answer(stream) {
                    return Some(target);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(_) => return None,
        }
    }
    None
}

/// Reads one request; the callback gets the done page, anything else 404.
fn answer(mut stream: TcpStream) -> Option<String> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    // The request line and headers only (8 KiB at most).
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 8192 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let target = request_target(&buf);
    let (status, body) = if target.is_some() {
        ("200 OK", DONE_PAGE)
    } else {
        ("404 Not Found", "")
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    target
}

/// `GET /oauth/callback?… HTTP/1.1` → `/oauth/callback?…`; anything else → `None`.
fn request_target(request: &[u8]) -> Option<String> {
    let line = std::str::from_utf8(request).ok()?.lines().next()?;
    let mut parts = line.split(' ');
    let (method, target) = (parts.next()?, parts.next()?);
    let path = target.split('?').next()?;
    (method == "GET" && path == CALLBACK_PATH).then(|| target.to_owned())
}

/// Answer of [`oidc_http`].
#[derive(Serialize)]
pub struct OidcHttpResponse {
    status: u16,
    body: String,
}

/// `GET url`, or `POST url` with a form body (`application/x-www-form-urlencoded`); HTTPS only, except loopback (tests).
#[tauri::command]
pub async fn oidc_http(url: String, form: Option<String>) -> Result<OidcHttpResponse, String> {
    if !(url.starts_with("https://")
        || url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://localhost:"))
    {
        return Err(format!("{url}: only https"));
    }
    tauri::async_runtime::spawn_blocking(move || request(&url, form.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

fn request(url: &str, form: Option<&str>) -> Result<OidcHttpResponse, String> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false);
    if let Some(path) = std::env::var_os("BLUEOFFICE_OIDC_CA") {
        let pem = std::fs::read(&path).map_err(|e| format!("BLUEOFFICE_OIDC_CA: {e}"))?;
        let ca = ureq::tls::Certificate::from_pem(&pem)
            .map_err(|e| format!("BLUEOFFICE_OIDC_CA: {e}"))?;
        config = config.tls_config(
            ureq::tls::TlsConfig::builder()
                .root_certs(ureq::tls::RootCerts::new_with_certs(&[ca]))
                .build(),
        );
    }
    let agent: ureq::Agent = config.build().into();
    let resp = match form {
        Some(body) => agent
            .post(url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .header("Accept", "application/json")
            .send(body),
        None => agent.get(url).header("Accept", "application/json").call(),
    };
    let mut resp = resp.map_err(|e| format!("{url}: {e}"))?;
    let status = resp.status().as_u16();
    let body = resp
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("{url}: {e}"))?;
    Ok(OidcHttpResponse { status, body })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_callback_path_is_taken() {
        assert_eq!(
            request_target(b"GET /oauth/callback?code=a&state=b HTTP/1.1\r\nHost: x\r\n\r\n")
                .as_deref(),
            Some("/oauth/callback?code=a&state=b")
        );
        assert_eq!(request_target(b"GET /favicon.ico HTTP/1.1\r\n\r\n"), None);
        assert_eq!(
            request_target(b"POST /oauth/callback HTTP/1.1\r\n\r\n"),
            None
        );
        assert_eq!(request_target(b"\xff\xfe"), None);
    }

    #[test]
    fn the_listener_answers_the_browser_and_returns_the_redirect() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let waiter = std::thread::spawn(move || {
            wait_for_callback(&listener, Instant::now() + Duration::from_secs(10))
        });

        // A stray request first (favicon), then the redirect.
        for (target, status) in [
            ("/favicon.ico", "404"),
            ("/oauth/callback?code=c1&state=s1", "200"),
        ] {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            assert!(out.starts_with(&format!("HTTP/1.1 {status}")), "{out}");
        }
        assert_eq!(
            waiter.join().unwrap().as_deref(),
            Some("/oauth/callback?code=c1&state=s1")
        );
    }
}
