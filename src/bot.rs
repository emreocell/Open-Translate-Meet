//! A plain WebSocket for voice bots, so they need no WebRTC. See docs/BOTS.md.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::audio::{VOICE_RATE, VoiceIn, pcm_from_bytes, pcm_to_bytes};
use crate::hub::{Agent, Caller, Hub};
use crate::limits::Budget;
use crate::room::log::Entry;
use crate::room::protocol::Refusal;
use crate::room::{Control, Handle, PeerId};
use crate::server::{App, MESSAGES, bearer, weight};
use crate::translate::resample;

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum BotMessage {
    Join {
        room: String,
        name: String,
        #[serde(default = "english")]
        language: String,
        /// Can be sent as an Authorization header instead
        #[serde(default)]
        token: Option<String>,
        /// Ask for everyone's audio
        #[serde(default)]
        listen: bool,
    },
    Chat {
        text: String,
    },
    Say {
        text: String,
    },
    /// Ask to see one picture of a camera or a screen
    Look {
        #[serde(default)]
        who: Option<PeerId>,
        #[serde(default)]
        screen: bool,
    },
    /// Stop speaking and drop what is queued
    Clear,
    Hand {
        up: bool,
    },
    Leave,
}

fn english() -> String {
    "en".into()
}

pub async fn connect(
    State(app): State<App>,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let ip = app.client_ip(&headers, socket);
    if !app.limits.allow(ip, "bot", 60, Duration::from_secs(60)) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    let token = bearer(&headers).map(String::from);
    upgrade
        .max_message_size(1 << 20)
        .on_upgrade(move |socket| run(app.hub, token, ip, socket))
}

async fn fail(mut socket: WebSocket, error: &str) {
    let _ = socket
        .send(Message::text(
            json!({ "type": "error", "error": error }).to_string(),
        ))
        .await;
    let _ = socket.send(Message::Close(None)).await;
    // Closing with something unread can throw away what was just sent, so this waits for the answer.
    let end = async { while let Some(Ok(_)) = socket.recv().await {} };
    let _ = tokio::time::timeout(Duration::from_secs(2), end).await;
}

/// As browsers get it, such as `full`
fn word(reason: Refusal) -> String {
    let reason = serde_json::to_value(reason).unwrap_or_default();
    reason.as_str().unwrap_or("refused").into()
}

async fn run(hub: Arc<Hub>, header: Option<String>, ip: IpAddr, mut socket: WebSocket) {
    let first = timeout(Duration::from_secs(10), socket.recv()).await;
    let Ok(Some(Ok(Message::Text(text)))) = first else {
        return;
    };
    let Ok(BotMessage::Join {
        room,
        name,
        language,
        token,
        listen,
    }) = serde_json::from_str(&text)
    else {
        return fail(socket, "the first message must be a join message").await;
    };
    let scope = token.or(header).and_then(|key| hub.authorize(&key));
    let Some(scope) = scope.filter(|s| s.covers(&room)) else {
        return fail(socket, "this key does not open that room").await;
    };
    let caller = Caller { scope, ip };
    let (hears, mut heard) = mpsc::channel(512);
    let joined = hub
        .join_agent(&room, &caller, &name, &language, listen.then_some(hears))
        .await;
    let (id, agent) = match joined {
        Ok(joined) => joined,
        Err(reason) => {
            return fail(socket, &word(reason)).await;
        }
    };
    // Stays the same for this bot, also when another provider with another rate takes over.
    let rate = hub.ctx.ai().speech.rate;
    let hello = json!({
        "type": "joined", "id": agent.peer,
        "input_rate": VOICE_RATE, "output_rate": rate
    });
    let _ = socket.send(Message::text(hello.to_string())).await;

    let (looks, mut looked) = mpsc::channel(4);
    let log = agent.handle.log.clone();
    let mut seen = log.last();
    let mut budget = Budget::new(MESSAGES);
    let mut alive = tokio::time::interval(Duration::from_secs(20));
    'meeting: loop {
        tokio::select! {
            Some(heard) = heard.recv() => {
                let mut frame = heard.speaker.0.to_le_bytes().to_vec();
                frame.extend(pcm_to_bytes(&resample(&heard.pcm, heard.rate, rate)));
                if socket.send(Message::binary(frame)).await.is_err() {
                    break;
                }
            }
            Some(picture) = looked.recv() => {
                if socket.send(Message::text(picture)).await.is_err() {
                    break;
                }
            }
            records = log.wait(agent.peer, seen, Duration::from_secs(60)) => {
                for record in &records {
                    seen = record.seq;
                    // Bots see their own words as well, but not how it went for others.
                    if matches!(record.entry, Entry::Speech { id, .. } if id != agent.peer) {
                        continue;
                    }
                    let text = serde_json::to_string(record).expect("records always serialize");
                    if socket.send(Message::text(text)).await.is_err() {
                        break 'meeting;
                    }
                }
                if let Some(reason) = agent.gone() {
                    hub.leave_agent(&id);
                    return fail(socket, &word(reason)).await;
                }
                if log.closed() {
                    break;
                }
            }
            _ = alive.tick() => {
                // Keeps the agent from expiring, and finds out when the bot is gone.
                let _ = hub.agent(&id, &crate::hub::Scope::Everything);
                if socket.send(Message::Ping(Default::default())).await.is_err() {
                    break;
                }
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Binary(data))) => {
                    let _ = agent.voice.send(VoiceIn::Pcm(pcm_from_bytes(&data)));
                }
                Some(Ok(Message::Text(text))) => {
                    if !budget.take(weight(text.len())) {
                        hub.leave_agent(&id);
                        return fail(socket, "too many messages").await;
                    }
                    let reply = match serde_json::from_str(&text) {
                        Ok(BotMessage::Leave) => break,
                        Ok(BotMessage::Look { who, screen }) => {
                            let (room, own) = (agent.handle.clone(), agent.peer);
                            tokio::spawn(look(room, own, who, screen, looks.clone()));
                            None
                        }
                        Ok(message) => handle(&hub, &agent, message).await,
                        Err(e) => Some(format!("unknown message: {e}")),
                    };
                    if let Some(error) = reply {
                        let error = json!({ "type": "error", "error": error }).to_string();
                        let _ = socket.send(Message::text(error)).await;
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                Some(Ok(_)) => {}
            }
        }
    }
    hub.leave_agent(&id);
}

/// Waits for the person to answer, while the bot goes on talking.
async fn look(
    room: Handle,
    own: PeerId,
    who: Option<PeerId>,
    screen: bool,
    out: mpsc::Sender<String>,
) {
    let answer = match room.look(own, who, screen).await {
        Ok(p) => json!({
            "type": "look", "who": p.id, "name": p.name, "screen": p.screen, "at": p.at,
            "image": p.image
        }),
        Err(error) => json!({ "type": "look", "error": error }),
    };
    let _ = out.send(answer.to_string()).await;
}

async fn handle(hub: &Arc<Hub>, agent: &Arc<Agent>, message: BotMessage) -> Option<String> {
    let control = &agent.handle.control;
    match message {
        BotMessage::Chat { text } => {
            let _ = control.send(Control::AgentChat {
                id: agent.peer,
                text,
            });
        }
        BotMessage::Hand { up } => {
            let _ = control.send(Control::AgentHand { id: agent.peer, up });
        }
        BotMessage::Clear => {
            let _ = agent.voice.send(VoiceIn::Clear);
            agent.speaker.clear();
        }
        BotMessage::Say { text } => return hub.say(agent, &text).await.err(),
        BotMessage::Join { .. } => return Some("already joined".into()),
        BotMessage::Leave | BotMessage::Look { .. } => {}
    }
    None
}
