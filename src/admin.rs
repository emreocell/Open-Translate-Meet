//! For whoever runs the server: how busy it is, how its keys do, and other keys without a restart.
//!
//! Keys only ever go in. What comes out are their last characters, enough to tell them apart.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use axum::extract::{Path as UrlPath, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::config::{Config, write_private};
use crate::hub::{Scope, hash};
use crate::room::{Ai, Control};
use crate::same_secret;
use crate::server::{App, bearer, refuse};

const MOST_KEYS: usize = 100;

/// Gemini keys that were changed while the server ran. From then on they count instead of the ones
/// in the settings.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Stored {
    gemini: Vec<String>,
    paid: Vec<String>,
}

pub struct Keys {
    file: PathBuf,
    /// The settings with the keys that count now
    config: Mutex<Config>,
    started: Instant,
}

fn file(config: &Config) -> PathBuf {
    config.data_dir.join("keys.json")
}

/// Puts the keys of an earlier run in place of those from the settings.
pub fn with_stored_keys(mut config: Config) -> anyhow::Result<Config> {
    let file = file(&config);
    let stored: Stored = match std::fs::read(&file) {
        Ok(data) => serde_json::from_slice(&data)
            .map_err(|e| anyhow::anyhow!("{} is damaged: {e}", file.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(config),
        Err(e) => return Err(e.into()),
    };
    config.gemini_api_key = stored.gemini;
    config.gemini_paid_api_key = stored.paid;
    Ok(config.normalized())
}

fn id(key: &str) -> String {
    hash("key", key)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect()
}

fn end(key: &str) -> String {
    let length = key.chars().count();
    key.chars().skip(length.max(4) - 4).collect()
}

impl Keys {
    pub fn new(config: &Config) -> Self {
        Self {
            file: file(config),
            config: Mutex::new(config.clone()),
            started: Instant::now(),
        }
    }

    fn save(file: &Path, config: &Config) -> std::io::Result<()> {
        let stored = Stored {
            gemini: config.gemini_api_key.clone(),
            paid: config.gemini_paid_api_key.clone(),
        };
        write_private(file, &serde_json::to_vec(&stored)?)
    }
}

pub fn router(app: App) -> Router<App> {
    Router::new()
        .route("/", get(status))
        .route("/keys", post(add))
        .route("/keys/{id}", delete(remove))
        .layer(axum::middleware::from_fn_with_state(app, guard))
}

async fn guard(State(app): State<App>, request: Request, next: Next) -> Response {
    let Some(key) = &app.hub.config.admin_key else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !bearer(request.headers()).is_some_and(|given| same_secret(key, given)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    next.run(request).await
}

async fn status(State(app): State<App>) -> Json<Value> {
    let hub = &app.hub;
    let ai = hub.ctx.ai();
    let mut people = Vec::new();
    for room in hub.running(&Scope::Everything) {
        people.push(hub.people(&room.id).await.unwrap_or_default().len());
    }
    let keys = hub.keys.config.lock().unwrap().gemini_keys();
    let keys: Vec<Value> = keys
        .iter()
        .enumerate()
        .map(|(n, (key, free))| {
            let name = format!("gemini key {}", n + 1);
            json!({
                "id": id(key),
                "end": end(key),
                "free": free,
                "speech": ai.speech.lane(&name),
                "text": ai.text.lane(&name),
            })
        })
        .collect();
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "seconds": hub.keys.started.elapsed().as_secs(),
        // How many people are in each meeting. Which meetings these are is nobody's business.
        "meetings": people,
        "maxSessions": hub.config.max_sessions,
        "files": { "bytes": hub.ctx.files.used(), "most": hub.ctx.files.most() },
        "speech": ai.speech.summary,
        "paidOnlyIn": hub.config.paid_only_in,
        "keys": keys,
    }))
}

#[derive(Deserialize)]
struct NewKey {
    key: String,
    #[serde(default)]
    paid: bool,
}

async fn add(State(app): State<App>, Json(new): Json<NewKey>) -> Response {
    let key = new.key.trim().to_string();
    // A comma would become two keys in the settings, and headers take nothing but plain letters.
    let plain = key.chars().all(|c| c.is_ascii_graphic() && c != ',');
    if !plain || !(8..=300).contains(&key.len()) {
        return refuse(StatusCode::BAD_REQUEST, "badKey");
    }
    change(&app, |config| {
        let known = config.gemini_keys();
        if known.iter().any(|(k, _)| *k == key) {
            return Err((StatusCode::CONFLICT, "known"));
        }
        if known.len() >= MOST_KEYS {
            return Err((StatusCode::CONFLICT, "tooMany"));
        }
        match new.paid {
            true => config.gemini_paid_api_key.push(key.clone()),
            false => config.gemini_api_key.push(key.clone()),
        }
        Ok(())
    })
}

async fn remove(State(app): State<App>, UrlPath(gone): UrlPath<String>) -> Response {
    change(&app, |config| {
        let before = config.gemini_keys().len();
        config.gemini_api_key.retain(|k| id(k) != gone);
        config.gemini_paid_api_key.retain(|k| id(k) != gone);
        match config.gemini_keys().len() < before {
            true => Ok(()),
            false => Err((StatusCode::NOT_FOUND, "notFound")),
        }
    })
}

/// New work gets the new keys at once. Meetings go on, with their next words on a new key.
fn change(
    app: &App,
    edit: impl FnOnce(&mut Config) -> Result<(), (StatusCode, &'static str)>,
) -> Response {
    let hub = &app.hub;
    let mut config = hub.keys.config.lock().unwrap();
    let mut next = config.clone();
    if let Err((status, error)) = edit(&mut next) {
        return refuse(status, error);
    }
    let ai = match Ai::new(&next) {
        Ok(ai) => ai,
        Err(e) => {
            tracing::warn!("these keys do not work with the settings: {e:#}");
            return refuse(StatusCode::CONFLICT, "settings");
        }
    };
    if let Err(e) = Keys::save(&hub.keys.file, &next) {
        tracing::error!("could not save {}: {e}", hub.keys.file.display());
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "notSaved");
    }
    hub.ctx.replace_ai(ai);
    *config = next;
    tracing::info!(
        "now working with {} Gemini keys",
        config.gemini_keys().len()
    );
    drop(config);
    hub.tell_all(|| Control::NewKeys);
    StatusCode::NO_CONTENT.into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_end_of_a_key_is_shown() {
        assert_eq!(end("AIza-something-WXYZ"), "WXYZ");
        assert_eq!(end("abc"), "abc");
        assert_eq!(id("one").len(), 16);
        assert_ne!(id("one"), id("two"));
    }
}
