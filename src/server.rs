//! HTTP: the embedded web app, a small JSON API, and the WebSocket each browser talks through.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade, close_code};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};
use tower_http::compression::CompressionLayer;

use crate::config::Config;
use crate::glossary::Glossary;
use crate::hub::{Hub, Scope};
use crate::limits::{Budget, Rate, RateLimit};
use crate::page;
use crate::room::protocol::{ClientMessage, LANGUAGES};
use crate::room::{Control, Origin, look};
use crate::same_secret;

#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
struct Assets;

#[derive(Clone)]
pub struct App {
    pub hub: Arc<Hub>,
    pub limits: Arc<RateLimit>,
}

pub fn router(hub: Arc<Hub>) -> Router {
    let app = App {
        hub: hub.clone(),
        limits: Arc::default(),
    };
    let csp = content_policy(&hub.config.embed_origins);
    let files = if hub.ctx.files.largest() > 0 {
        crate::files::router(app.clone())
    } else {
        Router::new()
    };
    Router::new()
        .route("/api/config", get(config))
        .route("/api/rooms", post(create))
        .route("/api/rooms/{id}", get(preview))
        .route("/api/rooms/{id}/ws", get(join))
        .route("/api/bot", get(crate::bot::connect))
        .nest("/api/admin", crate::admin::router(app.clone()))
        .route("/health", get(|| async { "ok" }))
        .nest_service("/mcp", crate::mcp::service(hub))
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap))
        .route("/llms.txt", get(llms))
        .fallback(assets)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(axum::middleware::from_fn(move |request, next| {
            headers(csp.clone(), request, next)
        }))
        .layer(CompressionLayer::new())
        .with_state(app.clone())
        .merge(files)
}

fn content_policy(origins: &[String]) -> HeaderValue {
    let ancestors = if origins.is_empty() {
        "'self'".into()
    } else {
        origins.join(" ")
    };
    let policy = format!(
        "default-src 'self'; connect-src 'self' ws: wss:; img-src 'self' data: blob:; \
         media-src 'self' blob:; style-src 'self' 'unsafe-inline'; object-src 'none'; \
         base-uri 'none'; form-action 'self'; frame-ancestors {ancestors}"
    );
    policy.parse().unwrap_or_else(|_| {
        tracing::error!("OTM_EMBED_ORIGINS holds an invalid value, embedding stays off");
        HeaderValue::from_static("default-src 'self'; frame-ancestors 'self'")
    })
}

async fn headers(csp: HeaderValue, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let h = response.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, csp);
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // The room link is all it takes to join, so it must not leak to linked sites.
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    response
}

pub fn client_ip(config: &Config, headers: &HeaderMap, socket: SocketAddr) -> IpAddr {
    // cloudflared runs on this computer and says who is on the other end.
    if config.tunneling()
        && socket.ip().is_loopback()
        && let Some(ip) = headers.get("cf-connecting-ip")
        && let Some(ip) = ip.to_str().ok().and_then(|ip| ip.parse().ok())
    {
        return ip;
    }
    // So does Tailscale, in the header that other proxies use.
    let proxied = config.trust_proxy || (config.tailscale && socket.ip().is_loopback());
    if proxied
        && let Some(list) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok())
        // The last entry is the one our own proxy added. The rest can be made up.
        && let Some(ip) = list.rsplit(',').next().and_then(|ip| ip.trim().parse().ok())
    {
        return ip;
    }
    socket.ip()
}

impl App {
    pub fn client_ip(&self, headers: &HeaderMap, socket: SocketAddr) -> IpAddr {
        client_ip(&self.hub.config, headers, socket)
    }

    /// Where the visitor is, as Cloudflare says. Anybody else could make it up.
    fn country<'a>(&self, headers: &'a HeaderMap, socket: SocketAddr) -> Option<&'a str> {
        let config = &self.hub.config;
        let behind = config.trust_proxy || (config.tunneling() && socket.ip().is_loopback());
        let country = headers.get("cf-ipcountry").filter(|_| behind)?;
        country.to_str().ok()
    }
}

async fn robots(State(app): State<App>, uri: Uri, asked: HeaderMap) -> String {
    page::robots(page::origin(&app.hub.config, &asked, &uri).as_deref())
}

async fn sitemap(State(app): State<App>, uri: Uri, asked: HeaderMap) -> Response {
    match page::origin(&app.hub.config, &asked, &uri) {
        Some(origin) => {
            let kind = [(header::CONTENT_TYPE, "application/xml")];
            (kind, page::sitemap(&origin)).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn llms(State(app): State<App>, uri: Uri, asked: HeaderMap) -> String {
    let config = &app.hub.config;
    page::llms(config, page::origin(config, &asked, &uri).as_deref())
}

async fn assets(State(app): State<App>, uri: Uri, asked: HeaderMap) -> Response {
    let config = &app.hub.config;
    let origin = page::origin(config, &asked, &uri);
    let path = uri.path().trim_start_matches('/');
    let mut status = StatusCode::OK;
    let (file, path) = match Assets::get(path) {
        Some(file) if !path.is_empty() => (file, path),
        // A missing script must be a 404. Anything else is a page of the app.
        _ if path.starts_with("assets/") || path.starts_with("api/") => {
            return StatusCode::NOT_FOUND.into_response();
        }
        _ => match Assets::get("index.html") {
            Some(file) => {
                if !is_page(path) {
                    status = StatusCode::NOT_FOUND;
                }
                (file, "index.html")
            }
            None => {
                return "Build the web app first: cd web && pnpm install && pnpm build"
                    .into_response();
            }
        },
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    // Meetings are for the people who got the link, not for search engines.
    let invitation = uri.path().starts_with("/r/");
    let data = if path == "index.html" {
        let html = String::from_utf8_lossy(&file.data);
        page::fill(&html, config, origin.as_deref(), invitation)
            .into_bytes()
            .into()
    } else {
        file.data
    };
    let headers = [
        (header::CONTENT_TYPE, mime.as_ref()),
        (header::CACHE_CONTROL, cache),
    ];
    let mut response = (status, headers, data).into_response();
    if invitation {
        let hidden = HeaderValue::from_static("noindex");
        response.headers_mut().insert("x-robots-tag", hidden);
    }
    response
}

/// The start page and meetings. For everything else the app shows that there is nothing.
fn is_page(path: &str) -> bool {
    let code = path.strip_prefix("r/").map(|code| {
        let parts = code.strip_suffix('/').unwrap_or(code).split('-');
        parts.map(|p| {
            p.bytes()
                .all(|b| b.is_ascii_alphabetic())
                .then_some(p.len())
        })
    });
    path.is_empty() || code.is_some_and(|code| code.eq([Some(3), Some(4), Some(3)]))
}

async fn config(State(app): State<App>) -> Json<serde_json::Value> {
    let hub = &app.hub;
    let ai = hub.ctx.ai();
    Json(json!({
        "brand": hub.config.brand,
        "theme": hub.config.theme,
        "version": env!("CARGO_PKG_VERSION"),
        "needsCreateKey": hub.config.create_key.is_some(),
        "speech": ai.speech.enabled(),
        "text": ai.text.enabled(),
        "languages": LANGUAGES,
        "stun": hub.config.stun(),
        "address": hub.address.get(),
        "booking": hub.config.booking_url,
    }))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct NewRoom {
    name: Option<String>,
    password: Option<String>,
    lobby: bool,
    /// Names and terms, one per line
    glossary: Option<String>,
    create_key: Option<String>,
}

async fn create(
    State(app): State<App>,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(new): Json<NewRoom>,
) -> Response {
    let ip = app.client_ip(&headers, socket);
    if !app.limits.allow(ip, "create", 30, Duration::from_secs(600)) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "tooManyTries");
    }
    let master = bearer(&headers).and_then(|key| app.hub.authorize(key));
    let given = new.create_key.as_deref().unwrap_or_default();
    let create_key = app.hub.config.create_key.as_deref();
    let keyed =
        master == Some(Scope::Everything) || create_key.is_some_and(|key| same_secret(key, given));
    if create_key.is_some() && !keyed {
        return refuse(StatusCode::FORBIDDEN, "createKey");
    }
    let Some(glossary) = Glossary::from_api(new.glossary.as_deref()) else {
        return refuse(StatusCode::BAD_REQUEST, "glossary");
    };
    let (name, password) = (new.name.as_deref(), new.password.as_deref());
    // Strangers open a room right after they made it. With a key it can be for next week.
    let created = app.hub.create(name, password, new.lobby, glossary, keyed);
    match created {
        Some(created) => (StatusCode::CREATED, Json(created)).into_response(),
        None => refuse(StatusCode::SERVICE_UNAVAILABLE, "full"),
    }
}

pub fn refuse(status: StatusCode, error: &str) -> Response {
    (status, Json(json!({ "error": error }))).into_response()
}

async fn preview(
    State(app): State<App>,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let ip = app.client_ip(&headers, socket);
    if !app.limits.allow(ip, "look", 120, Duration::from_secs(60)) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "tooManyTries");
    }
    match app.hub.preview(&id) {
        Some(preview) => Json(preview).into_response(),
        None => refuse(StatusCode::NOT_FOUND, "notFound"),
    }
}

async fn join(
    State(app): State<App>,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let paid_only = app.hub.config.paid_only(app.country(&headers, socket));
    let ip = app.client_ip(&headers, socket);
    if !app.limits.allow(ip, "join", 60, Duration::from_secs(60)) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "tooManyTries");
    }
    upgrade
        .max_message_size(look::MAX_MESSAGE)
        .on_upgrade(move |socket| session(app, id, Origin { ip, paid_only }, socket))
}

/// What a browser says is short. Only a picture that an AI asked for may be larger.
const MESSAGE: usize = 256 * 1024;

/// The app pings every 10 seconds. Silence for this long means the network is gone.
const SILENCE: Duration = Duration::from_secs(30);

/// How much a browser or a bot may write: far more than any needs, also in the busy moment when a
/// large meeting begins. Whoever goes on after that is no person.
pub const MESSAGES: Rate = Rate {
    most: 200.0,
    per_second: 20.0,
};

/// A long message takes time to read, so it counts as several.
pub fn weight(length: usize) -> f64 {
    1.0 + (length / (32 * 1024)) as f64
}

async fn session(app: App, room: String, from: Origin, mut socket: WebSocket) {
    let first = timeout(Duration::from_secs(10), socket.recv()).await;
    let Ok(Some(Ok(Message::Text(text)))) = first else {
        return;
    };
    if text.len() > MESSAGE {
        return;
    }
    let Ok(ClientMessage::Join(_)) = serde_json::from_str::<ClientMessage>(&text) else {
        return;
    };

    let (out, mut outbox) = mpsc::channel(1024);
    let answer = app
        .hub
        .ask(&room, |reply| {
            let Ok(ClientMessage::Join(hello)) = serde_json::from_str(&text) else {
                unreachable!("the same text parsed above")
            };
            Control::Join {
                hello,
                from,
                out: out.clone(),
                reply,
            }
        })
        .await;
    drop(out);
    let Some((handle, (id, seat))) = answer else {
        let refusal = r#"{"type":"refused","reason":"notFound"}"#;
        let _ = socket.send(Message::text(refusal)).await;
        return;
    };

    let mut last = Instant::now();
    let mut pictures = 0;
    let mut budget = Budget::new(MESSAGES);
    loop {
        tokio::select! {
            message = outbox.recv() => match message {
                Some(text) => {
                    pictures += usize::from(look::asks(&text));
                    let send = timeout(Duration::from_secs(10), socket.send(Message::Text(text)));
                    if !matches!(send.await, Ok(Ok(()))) {
                        break;
                    }
                }
                // The room let go of this person, after sending the reason.
                None => {
                    let _ = socket.send(Message::Close(None)).await;
                    return;
                }
            },
            message = socket.recv() => {
                last = Instant::now();
                if matches!(&message, Some(Ok(Message::Text(text))) if text.len() > MESSAGE) {
                    // Each question makes room for one picture.
                    if pictures == 0 {
                        break;
                    }
                    pictures -= 1;
                }
                let length = match &message {
                    Some(Ok(Message::Text(text))) => text.len(),
                    Some(Ok(Message::Binary(data))) => data.len(),
                    _ => 0,
                };
                if !budget.take(weight(length)) {
                    let frame = CloseFrame {
                        code: close_code::POLICY,
                        reason: "too many messages".into(),
                    };
                    let _ = socket.send(Message::Close(Some(frame))).await;
                    break;
                }
                match message {
                    Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                        Ok(message) => {
                            let message = Control::Client { id, seat, message };
                            if handle.control.send(message).is_err() {
                                break;
                            }
                        }
                        Err(e) => tracing::debug!("ignoring a message: {e}"),
                    },
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => {}
                }
            }
            _ = tokio::time::sleep_until(last + SILENCE) => break,
        }
    }
    let _ = handle.control.send(Control::Gone { id, seat });
}

pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}
