//! Password-protected HTTP interface: a script-free HTML page plus a JSON API.

use std::error::Error;
use std::io::Read;
use std::sync::Arc;
use std::thread;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::audio::{Audio, Outcome, Status};

const USERNAME: &[u8] = b"car";
const MAX_BODY_BYTES: u64 = 16 * 1024;
const PAGE_TEMPLATE: &str = include_str!("index.html");
const PAGE_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

struct App {
    audio: Arc<Audio>,
    token: String,
}

/// Serve requests on `addr` with `workers` threads. Blocks forever.
pub fn serve(
    audio: Arc<Audio>,
    token: String,
    addr: &str,
    workers: usize,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let server = Arc::new(Server::http(addr)?);
    let app = Arc::new(App { audio, token });
    let handles: Vec<_> = (0..workers.max(1))
        .map(|_| {
            let server = Arc::clone(&server);
            let app = Arc::clone(&app);
            thread::spawn(move || {
                for request in server.incoming_requests() {
                    app.handle(request);
                }
            })
        })
        .collect();
    for handle in handles {
        let _ = handle.join();
    }
    Ok(())
}

type Reply = Response<std::io::Cursor<Vec<u8>>>;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("static header is valid")
}

fn text(status: u16, body: &str) -> Reply {
    Response::from_string(body)
        .with_status_code(status)
        .with_header(header("Content-Type", "text/plain; charset=utf-8"))
}

fn json_reply(status: u16, body: &Value) -> Reply {
    Response::from_string(body.to_string())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("Cache-Control", "no-store"))
}

fn outcome_json(outcome: Outcome) -> Reply {
    match outcome {
        Outcome::Accepted => json_reply(200, &json!({ "ok": true })),
        other => json_reply(other.http_status(), &json!({ "error": other.message() })),
    }
}

fn redirect_home(outcome: Outcome) -> Reply {
    Response::from_string("")
        .with_status_code(303)
        .with_header(header("Location", &format!("/?r={}", outcome.code())))
}

fn request_header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

/// Compare two byte strings without stopping at the first difference.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// True if the request is a form submission from this server's own page.
fn same_origin(request: &Request) -> bool {
    let Some(host) = request_header(request, "Host") else {
        return false;
    };
    let from_this_host = |url: &str| {
        let rest = url
            .strip_prefix("http://")
            .or_else(|| url.strip_prefix("https://"));
        rest.is_some_and(|rest| {
            rest == host || rest.strip_prefix(host).is_some_and(|p| p.starts_with('/'))
        })
    };
    if let Some(origin) = request_header(request, "Origin") {
        return from_this_host(origin);
    }
    if let Some(site) = request_header(request, "Sec-Fetch-Site") {
        return site == "same-origin";
    }
    request_header(request, "Referer").is_some_and(from_this_host)
}

fn read_body(request: &mut Request) -> String {
    let mut body = Vec::new();
    let _ = request
        .as_reader()
        .take(MAX_BODY_BYTES)
        .read_to_end(&mut body);
    String::from_utf8(body).unwrap_or_default()
}

fn form_field(body: &str, name: &str) -> Option<String> {
    form_urlencoded::parse(body.as_bytes())
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Replace `{{key}}` placeholders in one pass, so substituted text is never re-expanded.
fn fill_template(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = &after[..end];
                match values.iter().find(|(k, _)| *k == key) {
                    Some((_, value)) => out.push_str(value),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn render_page(status: &Status, outcome: Option<Outcome>) -> String {
    let track_options = if status.tracks.is_empty() {
        "<option value=\"\">No music found in the music folder</option>".to_owned()
    } else {
        status
            .tracks
            .iter()
            .map(|t| {
                let selected = if status.track.as_deref() == Some(t.as_str()) {
                    " selected"
                } else {
                    ""
                };
                let t = escape_html(t);
                format!("<option value=\"{t}\"{selected}>{t}</option>")
            })
            .collect()
    };
    let now_playing = match (&status.track, status.playing) {
        (Some(track), true) if status.paused => format!("Paused: {}", escape_html(track)),
        (Some(track), true) => format!("Now playing: {}", escape_html(track)),
        _ => "Nothing playing".to_owned(),
    };
    let message = match outcome {
        Some(outcome) => outcome.message(),
        None if status.speaking => "Speaking…",
        None => "Connected",
    };
    let volume = ((status.volume * 100.0).round() as u32).to_string();
    fill_template(
        PAGE_TEMPLATE,
        &[
            (
                "speak_disabled",
                if status.speaking { " disabled" } else { "" },
            ),
            ("track_options", &track_options),
            ("now_playing", &now_playing),
            ("volume", &volume),
            ("status", message),
        ],
    )
}

/// Parse a JSON volume the way the original API did: a number or numeric string.
fn json_volume(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

impl App {
    fn authorized(&self, request: &Request) -> bool {
        let Some(value) = request_header(request, "Authorization") else {
            return false;
        };
        let Some((scheme, encoded)) = value.split_once(' ') else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case("basic") {
            return false;
        }
        let Ok(decoded) = BASE64.decode(encoded.trim()) else {
            return false;
        };
        let Some(colon) = decoded.iter().position(|&b| b == b':') else {
            return false;
        };
        let (user, password) = (&decoded[..colon], &decoded[colon + 1..]);
        user == USERNAME && constant_time_eq(password, self.token.as_bytes())
    }

    fn handle(&self, mut request: Request) {
        let response = self.route(&mut request);
        let _ = request.respond(response);
    }

    fn route(&self, request: &mut Request) -> Reply {
        if !self.authorized(request) {
            return text(401, "Authentication required")
                .with_header(header("WWW-Authenticate", "Basic realm=\"Car audio\""));
        }
        let is_post = *request.method() == Method::Post;
        if is_post && request_header(request, "X-Car-Request") != Some("1") && !same_origin(request)
        {
            return text(403, "Forbidden");
        }
        let url = request.url().to_owned();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let method = request.method().clone();
        match (path, method) {
            ("/", Method::Get | Method::Head) => self.page(query),
            ("/api/status", Method::Get | Method::Head) => self.status_json(),
            ("/speak", Method::Post) => {
                let body = read_body(request);
                let text = form_field(&body, "preset")
                    .or_else(|| form_field(&body, "text"))
                    .unwrap_or_default();
                redirect_home(self.audio.speak(&text))
            }
            ("/music", Method::Post) => {
                let body = read_body(request);
                let action = form_field(&body, "action").unwrap_or_default();
                let track = form_field(&body, "track");
                let volume = form_field(&body, "value")
                    .and_then(|v| v.trim().parse::<f64>().ok())
                    .map(|v| v / 100.0);
                redirect_home(self.music(&action, track.as_deref(), volume))
            }
            ("/api/speak", Method::Post) => {
                let data: Value = serde_json::from_str(&read_body(request)).unwrap_or(Value::Null);
                let text = data.get("text").and_then(Value::as_str);
                outcome_json(text.map_or(Outcome::SpeechRejected, |t| self.audio.speak(t)))
            }
            ("/api/music", Method::Post) => {
                let data: Value = serde_json::from_str(&read_body(request)).unwrap_or(Value::Null);
                let action = data
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let track = data.get("track").and_then(Value::as_str);
                let volume = json_volume(data.get("value"));
                outcome_json(self.music(action, track, volume))
            }
            ("/" | "/api/status" | "/speak" | "/music" | "/api/speak" | "/api/music", _) => {
                text(405, "Method not allowed")
            }
            _ => text(404, "Not found"),
        }
    }

    fn music(&self, action: &str, track: Option<&str>, volume: Option<f64>) -> Outcome {
        match action {
            "volume" => volume.map_or(Outcome::InvalidVolume, |v| self.audio.set_volume(v)),
            "play" => self.audio.play(track),
            "pause" => self.audio.pause(),
            "resume" => self.audio.resume(),
            "stop" => self.audio.stop(),
            _ => Outcome::UnknownAction,
        }
    }

    fn page(&self, query: &str) -> Reply {
        let outcome = form_field(query, "r").and_then(|code| Outcome::from_code(&code));
        Response::from_string(render_page(&self.audio.status(), outcome))
            .with_header(header("Content-Type", "text/html; charset=utf-8"))
            .with_header(header("Cache-Control", "no-store"))
            .with_header(header("Content-Security-Policy", PAGE_CSP))
            .with_header(header("X-Frame-Options", "DENY"))
    }

    fn status_json(&self) -> Reply {
        let s = self.audio.status();
        json_reply(
            200,
            &json!({
                "tracks": s.tracks,
                "track": s.track,
                "speaking": s.speaking,
                "volume": s.volume,
                "playing": s.playing,
                "paused": s.paused,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_values_are_not_re_expanded() {
        let out = fill_template("a{{x}}b{{y}}c{{z}}", &[("x", "{{y}}"), ("y", "Y")]);
        assert_eq!(out, "a{{y}}bYc{{z}}");
    }

    #[test]
    fn escapes_markup() {
        assert_eq!(
            escape_html("<a href=\"x\">&'"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;"
        );
    }

    #[test]
    fn constant_time_eq_matches_equality() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }

    #[test]
    fn json_volume_accepts_numbers_and_numeric_strings() {
        assert_eq!(json_volume(Some(&json!(0.25))), Some(0.25));
        assert_eq!(json_volume(Some(&json!("1"))), Some(1.0));
        assert_eq!(json_volume(Some(&json!(true))), None);
        assert_eq!(json_volume(None), None);
    }

    #[test]
    fn outcome_codes_round_trip() {
        for outcome in [
            Outcome::Accepted,
            Outcome::UnknownTrack,
            Outcome::PlaybackFailed,
        ] {
            assert_eq!(Outcome::from_code(outcome.code()), Some(outcome));
        }
        assert_eq!(Outcome::from_code("nope"), None);
    }
}
