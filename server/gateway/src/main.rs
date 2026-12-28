//! Figaro gateway: the only door from the internet to the models on a GPU
//! server. It checks a token on every request, counts requests per token and
//! passes the work to the model servers, which listen on the private network only.
//!
//! `gateway serve` runs it; `gateway token add|list|revoke` manages tokens.
//! Protocol: server/README.md.

use axum::body::{Body, Bytes};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SESSION_TTL: Duration = Duration::from_secs(600);

struct Config {
    tokens: PathBuf,
    holo: String,
    holo_model: String,
    whisper: String,
    whisper_model: String,
    voice: String,
    per_minute: u32,
}

struct App {
    cfg: Config,
    http: reqwest::Client,
    /// short-lived session token -> (device name, expiry)
    sessions: Mutex<HashMap<String, (String, Instant)>>,
    /// device name -> (minute window start, requests in it)
    usage: Mutex<HashMap<String, (Instant, u32)>>,
}

type Shared = Arc<App>;

fn env(k: &str, d: &str) -> String {
    std::env::var(k).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| d.to_string())
}

fn config() -> Config {
    Config {
        tokens: PathBuf::from(env("GATEWAY_TOKENS", "data/tokens")),
        holo: env("HOLO_URL", "http://holo:8000"),
        holo_model: env("HOLO_MODEL", "holo"),
        whisper: env("WHISPER_URL", "http://whisper:8000"),
        whisper_model: env("WHISPER_MODEL", "whisper"),
        voice: env("VOICE_URL", "http://voice:8000"),
        per_minute: env("GATEWAY_PER_MINUTE", "240").parse().unwrap_or(240),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = config();
    let r = match args.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        [] | ["serve"] => serve(cfg),
        ["token", "add", name] => token_add(&cfg, name),
        ["token", "list"] => token_list(&cfg),
        ["token", "revoke", name] => token_revoke(&cfg, name),
        _ => Err("usage: gateway serve | gateway token add NAME | token list | token revoke NAME".into()),
    };
    if let Err(e) = r {
        eprintln!("{}", e);
        std::process::exit(1);
    }
}

// ---------- tokens ----------

fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{:02x}", b)).collect()
}

fn random_hex(bytes: usize) -> String {
    (0..bytes).map(|_| format!("{:02x}", rand::random::<u8>())).collect()
}

/// `name sha256` lines; the token itself is shown once and never stored.
fn read_tokens(cfg: &Config) -> Vec<(String, String)> {
    std::fs::read_to_string(&cfg.tokens)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((it.next()?.to_string(), it.next()?.to_string()))
        })
        .collect()
}

fn write_tokens(cfg: &Config, list: &[(String, String)]) -> Result<(), String> {
    if let Some(dir) = cfg.tokens.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text: String = list.iter().map(|(n, h)| format!("{} {}\n", n, h)).collect();
    std::fs::write(&cfg.tokens, text).map_err(|e| format!("{}: {}", cfg.tokens.display(), e))
}

fn token_add(cfg: &Config, name: &str) -> Result<(), String> {
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("a name is letters, digits, - and _".into());
    }
    let mut list = read_tokens(cfg);
    if list.iter().any(|(n, _)| n == name) {
        return Err(format!("{} already has a token: revoke it first", name));
    }
    let token = format!("sdk_{}", random_hex(24));
    list.push((name.to_string(), hash(&token)));
    write_tokens(cfg, &list)?;
    println!("{}", token);
    eprintln!("Token for {}: shown once, keep it on that computer only.", name);
    Ok(())
}

fn token_list(cfg: &Config) -> Result<(), String> {
    for (n, _) in read_tokens(cfg) {
        println!("{}", n);
    }
    Ok(())
}

fn token_revoke(cfg: &Config, name: &str) -> Result<(), String> {
    let list = read_tokens(cfg);
    let left: Vec<_> = list.iter().filter(|(n, _)| n != name).cloned().collect();
    if left.len() == list.len() {
        return Err(format!("no token named {}", name));
    }
    write_tokens(cfg, &left)?;
    eprintln!("Revoked {}: its sessions end within {} min.", name, SESSION_TTL.as_secs() / 60);
    Ok(())
}

// ---------- auth and limits ----------

enum Deny {
    NoToken,
    BadToken,
    TooMany,
}

impl IntoResponse for Deny {
    fn into_response(self) -> Response {
        let (code, msg) = match self {
            Deny::NoToken => (StatusCode::UNAUTHORIZED, "token required: Authorization: Bearer <token>"),
            Deny::BadToken => (StatusCode::UNAUTHORIZED, "unknown or expired token"),
            Deny::TooMany => (StatusCode::TOO_MANY_REQUESTS, "too many requests for this token, wait a minute"),
        };
        (code, Json(json!({"error": msg}))).into_response()
    }
}

fn bearer(h: &HeaderMap) -> Option<String> {
    let v = h.get(header::AUTHORIZATION)?.to_str().ok()?;
    v.strip_prefix("Bearer ").map(|t| t.trim().to_string())
}

/// Equal-time compare of two hex hashes.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The device name behind a device or session token, counted against its limit.
fn check(app: &App, token: Option<String>) -> Result<String, Deny> {
    let token = token.ok_or(Deny::NoToken)?;
    let name = if token.starts_with("sds_") {
        let mut s = app.sessions.lock().unwrap();
        s.retain(|_, (_, exp)| *exp > Instant::now());
        s.get(&token).map(|(n, _)| n.clone()).ok_or(Deny::BadToken)?
    } else {
        let h = hash(&token);
        read_tokens(&app.cfg).into_iter().find(|(_, th)| same(th, &h)).map(|(n, _)| n).ok_or(Deny::BadToken)?
    };
    count(app, &name)?;
    Ok(name)
}

/// One more request for `name`: refused when its token was revoked or it is over the limit.
fn count(app: &App, name: &str) -> Result<(), Deny> {
    // a revoked device loses its sessions and open sockets too
    if !read_tokens(&app.cfg).iter().any(|(n, _)| n == name) {
        return Err(Deny::BadToken);
    }
    let mut u = app.usage.lock().unwrap();
    let e = u.entry(name.to_string()).or_insert((Instant::now(), 0));
    if e.0.elapsed() > Duration::from_secs(60) {
        *e = (Instant::now(), 0);
    }
    e.1 += 1;
    if e.1 > app.cfg.per_minute {
        return Err(Deny::TooMany);
    }
    Ok(())
}

fn log(name: &str, what: &str, status: u16, t0: Instant) {
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    // who and how long, never the content
    println!("{}", json!({"at": at, "who": name, "what": what, "status": status, "ms": t0.elapsed().as_millis() as u64}));
}

// ---------- server ----------

fn serve(cfg: Config) -> Result<(), String> {
    let listen = env("GATEWAY_LISTEN", "0.0.0.0:8080");
    let max_mb: usize = env("GATEWAY_MAX_MB", "25").parse().unwrap_or(25);
    if read_tokens(&cfg).is_empty() {
        eprintln!("No tokens yet: nobody can get in. Add one: gateway token add NAME");
    }
    let app = Arc::new(App {
        cfg,
        http: reqwest::Client::builder().timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?,
        sessions: Mutex::new(HashMap::new()),
        usage: Mutex::new(HashMap::new()),
    });
    let router = Router::new()
        .route("/health", get(health))
        .route("/v1/session", post(session))
        .route("/v1/models", get(models))
        .route("/v1/chat/completions", post(chat))
        .route("/v1/audio/transcriptions", post(transcriptions))
        .route("/v1/audio/speech", post(speech))
        .route("/v1/voices", get(voices))
        .route("/v1/ground", post(ground_http))
        .route("/v1/transcribe", post(transcribe_http))
        .route("/v1/realtime", get(realtime))
        .layer(DefaultBodyLimit::max(max_mb * 1024 * 1024))
        .with_state(app);
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let l = tokio::net::TcpListener::bind(&listen).await.map_err(|e| format!("{}: {}", listen, e))?;
        eprintln!("gateway on {}", listen);
        axum::serve(l, router)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
            .map_err(|e| e.to_string())
    })
}

async fn up(app: &App, base: &str) -> bool {
    app.http.get(format!("{}/health", base)).timeout(Duration::from_secs(2)).send().await.map(|r| r.status().is_success()).unwrap_or(false)
}

/// No token needed: only whether the models are up.
async fn health(State(app): State<Shared>) -> Json<Value> {
    let (h, w, v) = tokio::join!(up(&app, &app.cfg.holo), up(&app, &app.cfg.whisper), up(&app, &app.cfg.voice));
    Json(json!({"ok": true, "holo": h, "whisper": w, "voice": v}))
}

/// Trade a device token for a 10-minute session token (for a WebSocket from a
/// browser, or anything that should not hold the device token).
async fn session(State(app): State<Shared>, h: HeaderMap) -> Result<Json<Value>, Deny> {
    let name = check(&app, bearer(&h))?;
    let token = format!("sds_{}", random_hex(24));
    app.sessions.lock().unwrap().insert(token.clone(), (name.clone(), Instant::now() + SESSION_TTL));
    log(&name, "session", 200, Instant::now());
    Ok(Json(json!({"token": token, "expires_in": SESSION_TTL.as_secs()})))
}

async fn models(State(app): State<Shared>, h: HeaderMap) -> Result<Json<Value>, Deny> {
    check(&app, bearer(&h))?;
    Ok(Json(json!({"object": "list", "data": [
        {"id": app.cfg.holo_model, "object": "model", "kind": "vision"},
        {"id": app.cfg.whisper_model, "object": "model", "kind": "transcription"},
    ]})))
}

/// Pass a request through to a model server as it is.
async fn pass(app: &App, name: &str, what: &str, url: String, h: &HeaderMap, body: Bytes) -> Response {
    let t0 = Instant::now();
    let mut req = app.http.post(url).body(body);
    if let Some(ct) = h.get(header::CONTENT_TYPE) {
        req = req.header(header::CONTENT_TYPE, ct.clone());
    }
    match req.send().await {
        Ok(r) => {
            let status = r.status().as_u16();
            let ct = r.headers().get(header::CONTENT_TYPE).cloned();
            let synth = r.headers().get("x-synthesis-ms").cloned();
            log(name, what, status, t0);
            let mut out = Response::builder().status(status);
            if let Some(ct) = ct {
                out = out.header(header::CONTENT_TYPE, ct);
            }
            if let Some(v) = synth {
                out = out.header("x-synthesis-ms", v);
            }
            out.body(Body::from_stream(r.bytes_stream())).unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
        }
        Err(e) => {
            log(name, what, 502, t0);
            (StatusCode::BAD_GATEWAY, Json(json!({"error": format!("model server: {}", e)}))).into_response()
        }
    }
}

/// OpenAI-compatible chat (the vision model), for `pilot --planner local`.
async fn chat(State(app): State<Shared>, h: HeaderMap, body: Bytes) -> Response {
    let name = match check(&app, bearer(&h)) {
        Ok(n) => n,
        Err(d) => return d.into_response(),
    };
    pass(&app, &name, "chat", format!("{}/v1/chat/completions", app.cfg.holo), &h, body).await
}

/// OpenAI-compatible transcription (multipart, as OpenAI takes it).
async fn transcriptions(State(app): State<Shared>, h: HeaderMap, body: Bytes) -> Response {
    let name = match check(&app, bearer(&h)) {
        Ok(n) => n,
        Err(d) => return d.into_response(),
    };
    pass(&app, &name, "transcriptions", format!("{}/v1/audio/transcriptions", app.cfg.whisper), &h, body).await
}

/// OpenAI-compatible speech: `{"model":"supertonic"|"qwen-tts","input","voice","language"}` -> WAV.
async fn speech(State(app): State<Shared>, h: HeaderMap, body: Bytes) -> Response {
    let name = match check(&app, bearer(&h)) {
        Ok(n) => n,
        Err(d) => return d.into_response(),
    };
    pass(&app, &name, "speech", format!("{}/v1/audio/speech", app.cfg.voice), &h, body).await
}

/// The voices and languages of the speech engines that run here.
async fn voices(State(app): State<Shared>, h: HeaderMap) -> Response {
    if let Err(d) = check(&app, bearer(&h)) {
        return d.into_response();
    }
    match app.http.get(format!("{}/v1/voices", app.cfg.voice)).send().await {
        Ok(r) => (StatusCode::OK, [(header::CONTENT_TYPE, "application/json")], r.bytes().await.unwrap_or_default()).into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"error": "no voice service here (COMPOSE_PROFILES=voice)"}))).into_response(),
    }
}

// ---------- grounding: where to click ----------

/// Width and height from a PNG or JPEG header.
fn image_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() > 24 && b.starts_with(b"\x89PNG") {
        let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
        return Some((w, h));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            // start-of-frame markers carry the size
            if matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                return Some((w, h));
            }
            i += 2 + len;
        }
    }
    None
}

/// Base64 or a data URL in, raw bytes and their media type out.
fn decode_image(s: &str) -> Result<(Vec<u8>, &'static str), String> {
    let b64 = s.split_once("base64,").map(|(_, b)| b).unwrap_or(s);
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|e| format!("image: {}", e))?;
    let mime = if bytes.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/png" };
    Ok((bytes, mime))
}

/// Ask the vision model where `target` is. The answer is in image pixels and
/// in 0..1 of the image.
async fn ground(app: &App, image: &str, target: &str) -> Result<Value, String> {
    let t0 = Instant::now();
    let (bytes, mime) = decode_image(image)?;
    let (w, h) = image_size(&bytes).ok_or("image: not a PNG or JPEG")?;
    let schema = json!({"type": "object", "properties": {
        "x": {"type": "integer", "minimum": 0, "maximum": 1000},
        "y": {"type": "integer", "minimum": 0, "maximum": 1000}}, "required": ["x", "y"]});
    let prompt = format!(
        "Localize an element on the GUI image according to the provided target and output a click position.\n * You must output a valid JSON following the format: {}\n Your target is:\n{}",
        schema, target
    );
    let url = format!("data:{};base64,{}", mime, base64::engine::general_purpose::STANDARD.encode(&bytes));
    let body = json!({
        "model": app.cfg.holo_model, "temperature": 0.0, "max_tokens": 64,
        "messages": [{"role": "user", "content": [{"type": "image_url", "image_url": {"url": url}}, {"type": "text", "text": prompt}]}],
        "chat_template_kwargs": {"enable_thinking": false},
        // valid JSON every time: the free answer once came back as {"x":141,":390}
        "structured_outputs": {"json": schema},
    });
    let r: Value = app
        .http
        .post(format!("{}/v1/chat/completions", app.cfg.holo))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("model server: {}", e))?
        .json()
        .await
        .map_err(|e| format!("model server: {}", e))?;
    let raw = r["choices"][0]["message"]["content"].as_str().ok_or_else(|| format!("model server: {}", r))?;
    let p: Value = serde_json::from_str(raw.get(raw.find('{').unwrap_or(0)..raw.rfind('}').map(|i| i + 1).unwrap_or(raw.len())).unwrap_or(raw))
        .map_err(|_| format!("model answer is not a point: {}", raw))?;
    let (nx, ny) = (p["x"].as_f64().unwrap_or(-1.0) / 1000.0, p["y"].as_f64().unwrap_or(-1.0) / 1000.0);
    if !(0.0..=1.0).contains(&nx) || !(0.0..=1.0).contains(&ny) {
        return Err(format!("model answer is not a point: {}", raw));
    }
    Ok(json!({
        "x": (nx * w as f64).round(), "y": (ny * h as f64).round(),
        "nx": nx, "ny": ny, "width": w, "height": h,
        "ms": t0.elapsed().as_millis() as u64,
    }))
}

async fn ground_http(State(app): State<Shared>, h: HeaderMap, body: Bytes) -> Response {
    let t0 = Instant::now();
    // the token first: nothing about the request is looked at before it
    let name = match check(&app, bearer(&h)) {
        Ok(n) => n,
        Err(d) => return d.into_response(),
    };
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let (Some(image), Some(target)) = (v["image"].as_str(), v["target"].as_str()) else {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "need image (base64 PNG/JPEG) and target"}))).into_response();
    };
    let r = ground(&app, image, target).await;
    log(&name, "ground", if r.is_ok() { 200 } else { 502 }, t0);
    match r {
        Ok(p) => Json(p).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({"error": e}))).into_response(),
    }
}

// ---------- speech ----------

/// 16-bit mono PCM at `rate` Hz into a WAV file.
fn wav(pcm: &[u8], rate: u32) -> Vec<u8> {
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

async fn transcribe(app: &App, audio: Vec<u8>, language: Option<&str>) -> Result<Value, String> {
    let t0 = Instant::now();
    let part = reqwest::multipart::Part::bytes(audio).file_name("audio.wav").mime_str("audio/wav").map_err(|e| e.to_string())?;
    let mut form = reqwest::multipart::Form::new().part("file", part).text("model", app.cfg.whisper_model.clone());
    if let Some(l) = language {
        form = form.text("language", l.to_string());
    }
    let r: Value = app
        .http
        .post(format!("{}/v1/audio/transcriptions", app.cfg.whisper))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("speech server: {}", e))?
        .json()
        .await
        .map_err(|e| format!("speech server: {}", e))?;
    let text = r["text"].as_str().ok_or_else(|| format!("speech server: {}", r))?;
    Ok(json!({"text": text.trim(), "ms": t0.elapsed().as_millis() as u64}))
}

/// A WAV file as the body; `?language=ru` optional.
async fn transcribe_http(State(app): State<Shared>, h: HeaderMap, Query(q): Query<HashMap<String, String>>, body: Bytes) -> Response {
    let t0 = Instant::now();
    let name = match check(&app, bearer(&h)) {
        Ok(n) => n,
        Err(d) => return d.into_response(),
    };
    let r = transcribe(&app, body.to_vec(), q.get("language").map(|s| s.as_str())).await;
    log(&name, "transcribe", if r.is_ok() { 200 } else { 502 }, t0);
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_GATEWAY, Json(json!({"error": e}))).into_response(),
    }
}

// ---------- realtime: one WebSocket for voice and clicks ----------

/// The token comes as `Authorization: Bearer` or, where a client cannot set
/// headers (browsers), as `?token=` with a session token.
async fn realtime(State(app): State<Shared>, h: HeaderMap, Query(q): Query<HashMap<String, String>>, ws: WebSocketUpgrade) -> Response {
    let token = bearer(&h).or_else(|| q.get("token").filter(|t| t.starts_with("sds_")).cloned());
    match check(&app, token) {
        Ok(name) => ws.max_message_size(25 * 1024 * 1024).on_upgrade(move |s| run_socket(app, name, s)),
        Err(d) => d.into_response(),
    }
}

async fn run_socket(app: Shared, name: String, mut ws: WebSocket) {
    let opened = Instant::now();
    let mut audio: Vec<u8> = Vec::new();
    let mut rate = 16000u32;
    let send = |v: Value| Message::Text(v.to_string().into());
    while let Some(Ok(msg)) = ws.recv().await {
        let Message::Text(t) = msg else {
            if matches!(msg, Message::Close(_)) {
                break;
            }
            continue;
        };
        let Ok(ev) = serde_json::from_str::<Value>(&t) else {
            let _ = ws.send(send(json!({"type": "error", "message": "not JSON"}))).await;
            continue;
        };
        let id = ev.get("id").cloned().unwrap_or(Value::Null);
        // every event counts against the token's limit, audio chunks aside
        if ev["type"] != "audio.append" {
            match count(&app, &name) {
                Ok(()) => {}
                Err(Deny::TooMany) => {
                    let _ = ws.send(send(json!({"type": "error", "id": id, "message": "too many requests for this token, wait a minute"}))).await;
                    continue;
                }
                Err(_) => {
                    let _ = ws.send(send(json!({"type": "error", "message": "token revoked"}))).await;
                    break;
                }
            }
        }
        let reply = match ev["type"].as_str().unwrap_or("") {
            "ping" => json!({"type": "pong", "id": id}),
            "audio.append" => {
                if let Some(r) = ev["rate"].as_u64() {
                    rate = r as u32;
                }
                match base64::engine::general_purpose::STANDARD.decode(ev["audio"].as_str().unwrap_or("")) {
                    Ok(b) if audio.len() + b.len() <= 16_000 * 2 * 120 => {
                        audio.extend_from_slice(&b);
                        continue;
                    }
                    Ok(_) => json!({"type": "error", "id": id, "message": "more than 2 minutes of audio: commit or clear"}),
                    Err(e) => json!({"type": "error", "id": id, "message": format!("audio: {}", e)}),
                }
            }
            "audio.clear" => {
                audio.clear();
                continue;
            }
            "audio.commit" => {
                let t0 = Instant::now();
                let pcm = std::mem::take(&mut audio);
                let r = transcribe(&app, wav(&pcm, rate), ev["language"].as_str()).await;
                log(&name, "rt.transcribe", if r.is_ok() { 200 } else { 502 }, t0);
                match r {
                    Ok(mut v) => {
                        v["type"] = json!("transcript");
                        v["id"] = id;
                        v
                    }
                    Err(e) => json!({"type": "error", "id": id, "message": e}),
                }
            }
            "ground" => {
                let t0 = Instant::now();
                let r = ground(&app, ev["image"].as_str().unwrap_or(""), ev["target"].as_str().unwrap_or("")).await;
                log(&name, "rt.ground", if r.is_ok() { 200 } else { 502 }, t0);
                match r {
                    Ok(mut v) => {
                        v["type"] = json!("point");
                        v["id"] = id;
                        v
                    }
                    Err(e) => json!({"type": "error", "id": id, "message": e}),
                }
            }
            other => json!({"type": "error", "id": id, "message": format!("unknown event type «{}»", other)}),
        };
        if ws.send(send(reply)).await.is_err() {
            break;
        }
    }
    log(&name, "rt.closed", 200, opened);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(dir: &std::path::Path) -> App {
        App {
            cfg: Config {
                tokens: dir.join("tokens"),
                holo: String::new(),
                holo_model: "holo".into(),
                whisper: String::new(),
                whisper_model: "whisper".into(),
                voice: String::new(),
                per_minute: 3,
            },
            http: reqwest::Client::new(),
            sessions: Mutex::new(HashMap::new()),
            usage: Mutex::new(HashMap::new()),
        }
    }

    #[test]
    fn tokens_are_checked_limited_and_revoked() {
        let dir = std::env::temp_dir().join(format!("gw-test-{}", random_hex(6)));
        let a = app(&dir);
        let token = "sdk_secret";
        write_tokens(&a.cfg, &[("mac".into(), hash(token))]).unwrap();
        // only the hash is on disk
        assert!(!std::fs::read_to_string(&a.cfg.tokens).unwrap().contains(token));
        assert!(matches!(check(&a, None), Err(Deny::NoToken)));
        assert!(matches!(check(&a, Some("sdk_wrong".into())), Err(Deny::BadToken)));
        assert_eq!(check(&a, Some(token.into())).ok().as_deref(), Some("mac"));
        // a session token stands for its device
        a.sessions.lock().unwrap().insert("sds_x".into(), ("mac".into(), Instant::now() + SESSION_TTL));
        assert_eq!(check(&a, Some("sds_x".into())).ok().as_deref(), Some("mac"));
        // 3 a minute
        assert!(matches!(check(&a, Some(token.into())), Ok(_)));
        assert!(matches!(check(&a, Some(token.into())), Err(Deny::TooMany)));
        // revoking the device ends its sessions too
        token_revoke(&a.cfg, "mac").unwrap();
        assert!(matches!(check(&a, Some("sds_x".into())), Err(Deny::BadToken)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn expired_sessions_are_refused() {
        let dir = std::env::temp_dir().join(format!("gw-test-{}", random_hex(6)));
        let a = app(&dir);
        write_tokens(&a.cfg, &[("mac".into(), hash("sdk_a"))]).unwrap();
        a.sessions.lock().unwrap().insert("sds_old".into(), ("mac".into(), Instant::now() - Duration::from_secs(1)));
        assert!(matches!(check(&a, Some("sds_old".into())), Err(Deny::BadToken)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn image_size_from_png_and_jpeg() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1280u32.to_be_bytes());
        png.extend_from_slice(&720u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        assert_eq!(image_size(&png), Some((1280, 720)));
        // SOI, an APP0 of 4 bytes, then SOF0 with height 600 and width 800
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0x02, 0x58, 0x03, 0x20, 3, 0, 0, 0];
        assert_eq!(image_size(&jpg), Some((800, 600)));
        assert_eq!(image_size(b"GIF89a"), None);
    }

    #[test]
    fn wav_header_matches_the_audio() {
        let w = wav(&[0u8; 3200], 16000);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(w.len(), 44 + 3200);
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 16000);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 3200);
    }

    #[test]
    fn data_urls_and_plain_base64_decode() {
        let b = base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 1]);
        assert_eq!(decode_image(&format!("data:image/jpeg;base64,{}", b)).unwrap().1, "image/jpeg");
        assert_eq!(decode_image(&b).unwrap().0, vec![0xFF, 0xD8, 1]);
    }
}
