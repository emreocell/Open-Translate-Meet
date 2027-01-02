//! Runs the real binary and talks to it the way browsers, bots and AI assistants do.

use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

#[path = "server/files.rs"]
mod files;
#[path = "server/mail.rs"]
mod mail;

const MASTER: &str = "test-master-key";

struct Server {
    process: Child,
    addr: SocketAddr,
    data: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.data);
    }
}

fn free_port() -> u16 {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().port()
}

impl Server {
    async fn start(settings: &[(&str, &str)]) -> Self {
        for _ in 0..3 {
            if let Some(server) = Self::try_start(settings).await {
                return server;
            }
        }
        panic!("the server did not start");
    }

    /// Nothing when something else took the free port in the meantime
    async fn try_start(settings: &[(&str, &str)]) -> Option<Self> {
        let addr = SocketAddr::from(([127, 0, 0, 1], free_port()));
        let data = std::env::temp_dir().join(format!("otm-test-{}", addr.port()));
        let mut command = Command::new(env!("CARGO_BIN_EXE_otm"));
        command
            .env_clear()
            // Windows needs this one to open sockets.
            .envs(std::env::var_os("SystemRoot").map(|v| ("SystemRoot", v)))
            .env("OTM_CONFIG", data.join("none.env"))
            .env("OTM_LISTEN", addr.to_string())
            .env("OTM_MEDIA_PORT", "0")
            .env("OTM_PUBLIC_IP", "127.0.0.1")
            .env("OTM_DATA_DIR", &data)
            .env("OTM_API_KEY", MASTER)
            .envs(settings.iter().copied())
            .stdout(Stdio::null());
        let mut server = Self {
            process: command.spawn().unwrap(),
            addr,
            data,
        };
        for _ in 0..100 {
            if let Some(status) = server.process.try_wait().unwrap() {
                eprintln!("the server stopped: {status}");
                return None;
            }
            // A connection alone proves nothing: on Linux it can even reach itself. And without a
            // limit, Windows retries a refused one for two seconds.
            let health = http().get(server.url("/health")).send();
            if let Ok(Ok(answer)) = timeout(Duration::from_millis(500), health).await
                && answer.status() == StatusCode::OK
            {
                return Some(server);
            }
            sleep(Duration::from_millis(50)).await;
        }
        None
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    async fn create(&self, options: Value) -> Room {
        let answer = http()
            .post(self.url("/api/rooms"))
            .json(&options)
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), StatusCode::CREATED);
        let room: Value = answer.json().await.unwrap();
        Room {
            id: room["id"].as_str().unwrap().into(),
            host_key: room["hostKey"].as_str().unwrap().into(),
        }
    }

    async fn socket(&self, path: &str) -> Socket {
        let url = format!("ws://{}{path}", self.addr);
        Socket(tokio_tungstenite::connect_async(url).await.unwrap().0)
    }

    async fn join(&self, room: &str, hello: Value) -> Socket {
        let mut socket = self.socket(&format!("/api/rooms/{room}/ws")).await;
        let mut hello = hello;
        hello["type"] = "join".into();
        socket.send(hello).await;
        socket
    }

    async fn bot(&self, room: &str, hello: Value) -> Socket {
        let mut socket = self.socket("/api/bot").await;
        let mut hello = hello;
        hello["type"] = "join".into();
        hello["room"] = room.into();
        hello["token"] = MASTER.into();
        socket.send(hello).await;
        socket.wait_for("joined").await;
        socket
    }
}

struct Room {
    id: String,
    host_key: String,
}

struct Socket(WebSocketStream<MaybeTlsStream<TcpStream>>);

impl Socket {
    async fn send(&mut self, message: Value) {
        let message = Message::text(message.to_string());
        self.0.send(message).await.unwrap();
    }

    async fn next(&mut self) -> Message {
        // Longer than the server waits for somebody whose page loads again
        let next = timeout(Duration::from_secs(20), self.0.next()).await;
        next.expect("no message in 20 seconds")
            .expect("closed")
            .unwrap()
    }

    /// Skips other messages until one passes the check.
    async fn wait(&mut self, check: impl Fn(&Value) -> bool) -> Value {
        loop {
            if let Message::Text(text) = self.next().await {
                let value: Value = serde_json::from_str(&text).unwrap();
                if check(&value) {
                    return value;
                }
            }
        }
    }

    async fn wait_for(&mut self, kind: &str) -> Value {
        self.wait(|m| m["type"] == kind).await
    }
}

fn http() -> reqwest::Client {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    reqwest::Client::new()
}

/// Half a second of a loud 24 kHz tone, in 20 ms pieces.
fn speech() -> Vec<Message> {
    let samples: Vec<u8> = (0..12_000)
        .map(|i| ((i as f32 * 0.115).sin() * 9000.0) as i16)
        .flat_map(i16::to_le_bytes)
        .collect();
    samples
        .chunks(960)
        .map(|c| Message::binary(c.to_vec()))
        .collect()
}

#[tokio::test]
async fn people_meet_and_chat_in_their_own_language() {
    let url = fake_text().await;
    let server = Server::start(&[("OTM_TEXT_URL", &url)]).await;
    let room = server.create(json!({ "name": "Weekly" })).await;

    let preview: Value = http()
        .get(server.url(&format!("/api/rooms/{}", room.id)))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(preview["name"], "Weekly");
    assert!(
        !preview.to_string().contains(&room.host_key),
        "the preview is public"
    );

    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut ada = server.join(&room.id, hello).await;
    let welcome = ada.wait_for("welcome").await;
    assert_eq!(welcome["people"][0]["role"], "host");
    let offer = ada.wait_for("offer").await;
    let sdp = offer["sdp"].as_str().unwrap();
    assert!(sdp.contains("opus/48000"));
    // Phones that hear of this leave it to the viewer to turn their pictures upright.
    assert!(!sdp.contains("video-orientation"));

    let mut bora = server
        .join(&room.id, json!({ "name": "Bora", "lang": "tr" }))
        .await;
    let welcome = bora.wait_for("welcome").await;
    assert_eq!(welcome["people"].as_array().unwrap().len(), 2);
    assert_eq!(welcome["people"][1]["role"], "guest");

    bora.send(json!({ "type": "chat", "text": "Merhaba" }))
        .await;
    let chat = ada
        .wait(|m| m["type"] == "chat" && m["translations"]["en"].is_string())
        .await;
    assert_eq!(chat["text"], "Merhaba");
    assert_eq!(chat["translations"]["en"], "Hello");

    // Only hosts can record, and everybody hears about it.
    let media = json!({ "type": "media", "mic": false, "camera": false, "screen": false, "recording": true });
    bora.send(media.clone()).await;
    let person = ada.wait_for("person").await;
    assert_eq!(person["recording"], false);
    ada.send(media).await;
    let person = bora
        .wait(|m| m["type"] == "person" && m["name"] == "Ada")
        .await;
    assert_eq!(person["recording"], true);

    // Only hosts can close the door or throw people out.
    bora.send(json!({ "type": "remove", "id": 1 })).await;
    bora.send(json!({ "type": "settings", "locked": true, "lobby": false }))
        .await;
    bora.send(json!({ "type": "ping" })).await;
    bora.wait_for("pong").await;
    ada.send(json!({ "type": "settings", "locked": true, "lobby": false }))
        .await;
    let info = bora.wait_for("room").await;
    assert_eq!(info["locked"], true);
    let mut late = server
        .join(&room.id, json!({ "name": "Late", "lang": "en" }))
        .await;
    assert_eq!(late.wait_for("refused").await["reason"], "locked");

    ada.send(json!({ "type": "end" })).await;
    assert_eq!(bora.wait_for("removed").await["reason"], "ended");
}

#[tokio::test]
async fn a_dropped_connection_gets_its_seat_back() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let mut ada = server
        .join(&room.id, json!({ "name": "Ada", "lang": "en" }))
        .await;
    let welcome = ada.wait_for("welcome").await;
    drop(ada);
    let hello = json!({ "name": "Ada", "lang": "en", "resume": welcome["resume"] });
    let mut again = server.join(&room.id, hello).await;
    let second = again.wait_for("welcome").await;
    assert_eq!(second["id"], welcome["id"]);
    assert_eq!(second["people"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn passwords_and_the_waiting_room_keep_people_out() {
    let server = Server::start(&[]).await;
    let missing = server
        .join("zzz-zzzz-zzz", json!({ "name": "A", "lang": "en" }))
        .await
        .wait_for("refused")
        .await;
    assert_eq!(missing["reason"], "notFound");

    let room = server
        .create(json!({ "password": "hunter2", "lobby": true }))
        .await;
    for password in [json!(null), json!("wrong")] {
        let hello = json!({ "name": "Eve", "lang": "en", "password": password });
        let mut eve = server.join(&room.id, hello).await;
        assert_eq!(eve.wait_for("refused").await["reason"], "password");
    }
    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut ada = server.join(&room.id, hello).await;
    ada.wait_for("welcome").await;

    let hello = json!({ "name": "Bora", "lang": "tr", "password": "hunter2" });
    let mut bora = server.join(&room.id, hello.clone()).await;
    bora.wait_for("waiting").await;
    let knock = ada
        .wait(|m| m["type"] == "knocking" && m["people"][0]["name"] == "Bora")
        .await;
    // Waiting people cannot talk to the room.
    bora.send(json!({ "type": "chat", "text": "let me in" }))
        .await;
    ada.send(json!({ "type": "admit", "id": knock["people"][0]["id"], "ok": true }))
        .await;
    let welcome = bora.wait_for("welcome").await;
    assert_eq!(welcome["chat"].as_array().unwrap().len(), 0);

    let mut hello = hello;
    hello["name"] = "Cem".into();
    let mut third = server.join(&room.id, hello).await;
    let knock = ada
        .wait(|m| m["type"] == "knocking" && m["people"][0]["name"] == "Cem")
        .await;
    ada.send(json!({ "type": "admit", "id": knock["people"][0]["id"], "ok": false }))
        .await;
    assert_eq!(third.wait_for("refused").await["reason"], "denied");
}

#[tokio::test]
async fn a_create_key_guards_new_meetings() {
    let server = Server::start(&[("OTM_CREATE_KEY", "open sesame")]).await;
    let try_with = async |key: Value| {
        let request = http().post(server.url("/api/rooms"));
        let body = json!({ "createKey": key });
        request.json(&body).send().await.unwrap().status()
    };
    assert_eq!(try_with(json!(null)).await, StatusCode::FORBIDDEN);
    assert_eq!(try_with(json!("nope")).await, StatusCode::FORBIDDEN);
    assert_eq!(try_with(json!("open sesame")).await, StatusCode::CREATED);
}

#[tokio::test]
async fn only_listed_sites_may_embed_meetings() {
    let policy = async |origins: &str| {
        let server = Server::start(&[("OTM_EMBED_ORIGINS", origins)]).await;
        let page = http().get(server.url("/")).send().await.unwrap();
        let policy = page.headers()["content-security-policy"].to_str().unwrap();
        policy.split_once("frame-ancestors ").unwrap().1.to_string()
    };
    assert_eq!(policy("").await, "'self'");
    assert_eq!(
        policy("https://a.example,https://b.example").await,
        "https://a.example https://b.example"
    );
}

#[tokio::test]
async fn the_app_learns_the_look_and_the_way_in() {
    let config = async |settings: &[(&str, &str)]| {
        let server = Server::start(settings).await;
        let answer = http().get(server.url("/api/config")).send().await.unwrap();
        answer.json::<Value>().await.unwrap()
    };
    let plain = config(&[]).await;
    assert_eq!(plain["theme"], "sky");
    assert_eq!(plain["stun"], Value::Null);
    let own = config(&[("OTM_THEME", "ember"), ("OTM_STUN", "stun:127.0.0.1")]).await;
    assert_eq!(own["theme"], "ember");
    assert_eq!(own["stun"], "127.0.0.1:3478");
}

/// Just enough of an MCP client to call tools over streamable HTTP.
struct Mcp {
    url: String,
    key: String,
    session: Option<String>,
}

impl Mcp {
    async fn open(server: &Server, key: &str) -> Self {
        let mut mcp = Self {
            url: server.url("/mcp"),
            key: key.into(),
            session: None,
        };
        let params = json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" }
        });
        let answer = mcp
            .post(json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": params }))
            .await;
        mcp.session = answer
            .headers()
            .get("mcp-session-id")
            .map(|v| v.to_str().unwrap().to_string());
        let hello = result(answer).await;
        assert_eq!(hello["serverInfo"]["name"], "open-translate-meet");
        mcp.post(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
            .await;
        mcp
    }

    async fn post(&self, body: Value) -> reqwest::Response {
        let mut request = http()
            .post(&self.url)
            .bearer_auth(&self.key)
            .header("accept", "application/json, text/event-stream")
            .json(&body);
        if let Some(session) = &self.session {
            request = request.header("mcp-session-id", session);
        }
        request.send().await.unwrap()
    }

    async fn request(&self, method: &str, params: Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        result(self.post(body).await).await
    }

    async fn call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let params = json!({ "name": tool, "arguments": arguments });
        let answer = self.request("tools/call", params).await;
        if answer["isError"] == true {
            return Err(answer["content"][0]["text"].as_str().unwrap().into());
        }
        Ok(answer["structuredContent"].clone())
    }
}

/// Answers come as plain JSON or as a stream of server-sent events.
async fn result(mut answer: reqwest::Response) -> Value {
    assert_eq!(answer.status(), StatusCode::OK);
    let mut text = String::new();
    while let Some(chunk) = answer.chunk().await.unwrap() {
        text.push_str(&String::from_utf8_lossy(&chunk));
        let found = text
            .lines()
            .map(|l| l.strip_prefix("data:").unwrap_or(l).trim())
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| v.get("result").is_some() || v.get("error").is_some());
        if let Some(found) = found {
            assert!(found.get("error").is_none(), "{found}");
            return found["result"].clone();
        }
    }
    panic!("no result in {text}");
}

#[tokio::test]
async fn an_assistant_joins_over_mcp() {
    let server = Server::start(&[]).await;
    let refused = http().post(server.url("/mcp")).body("{}").send().await;
    assert_eq!(refused.unwrap().status(), StatusCode::UNAUTHORIZED);

    let master = Mcp::open(&server, MASTER).await;
    let tools = master.request("tools/list", json!({})).await;
    assert_eq!(tools["tools"].as_array().unwrap().len(), 10);
    let made = master
        .call("create_meeting", json!({ "name": "Planning" }))
        .await
        .unwrap();
    let id = made["meeting_id"].as_str().unwrap().to_string();
    let host_key = made["host_path"]
        .as_str()
        .unwrap()
        .split_once("#host=")
        .unwrap()
        .1;

    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": host_key });
    let mut ada = server.join(&id, hello).await;
    ada.wait_for("welcome").await;
    ada.send(json!({ "type": "agentKey" })).await;
    let key = ada.wait_for("agentKey").await["key"].clone();

    // The key from the app opens this meeting and nothing else.
    let guest = Mcp::open(&server, key.as_str().unwrap()).await;
    let other = server.create(json!({})).await;
    let arguments = json!({ "meeting_id": other.id, "name": "Scribe" });
    assert!(guest.call("join_meeting", arguments).await.is_err());
    assert!(guest.call("create_meeting", json!({})).await.is_err());
    let listed = guest.call("list_meetings", json!({})).await.unwrap();
    assert_eq!(listed["meetings"].as_array().unwrap().len(), 1);

    let arguments = json!({ "meeting_id": id, "name": "Scribe" });
    let joined = guest.call("join_meeting", arguments).await.unwrap();
    let agent = joined["agent_id"].clone();
    let person = ada
        .wait(|m| m["type"] == "person" && m["name"] == "Scribe")
        .await;
    assert_eq!(person["role"], "agent");

    let listen = guest.call(
        "listen",
        json!({ "agent_id": agent, "after": joined["seq"], "wait_seconds": 8 }),
    );
    let talk = async {
        sleep(Duration::from_millis(300)).await;
        ada.send(json!({ "type": "chat", "text": "Scribe, are you there?" }))
            .await;
    };
    let (heard, ()) = tokio::join!(listen, talk);
    let heard = heard.unwrap();
    assert_eq!(heard["events"][0]["type"], "chat");
    assert_eq!(heard["events"][0]["text"], "Scribe, are you there?");

    guest
        .call(
            "send_chat",
            json!({ "agent_id": agent, "text": "Yes, listening." }),
        )
        .await
        .unwrap();
    let chat = ada
        .wait(|m| m["type"] == "chat" && m["name"] == "Scribe")
        .await;
    assert_eq!(chat["text"], "Yes, listening.");

    // An agent does not hear itself.
    let arguments = json!({ "agent_id": agent, "after": heard["seq"], "wait_seconds": 0 });
    let silence = guest.call("listen", arguments).await.unwrap();
    assert_eq!(silence["events"], json!([]));

    guest
        .call("leave_meeting", json!({ "agent_id": agent }))
        .await
        .unwrap();
    ada.wait_for("left").await;
}

#[tokio::test]
async fn bots_exchange_audio_without_webrtc() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let mut stranger = server.socket("/api/bot").await;
    stranger
        .send(json!({ "type": "join", "room": room.id, "name": "X", "token": "wrong" }))
        .await;
    stranger.wait_for("error").await;

    let mut ears = server
        .bot(&room.id, json!({ "name": "Ears", "listen": true }))
        .await;
    let mut mouth = server.bot(&room.id, json!({ "name": "Mouth" })).await;
    for frame in speech() {
        mouth.0.send(frame).await.unwrap();
    }
    let mut samples = Vec::new();
    while samples.len() < 6_000 {
        if let Message::Binary(data) = ears.next().await {
            assert_eq!(data[..4], 2u32.to_le_bytes(), "the frame names its speaker");
            let pcm = data[4..].as_chunks::<2>().0.iter();
            samples.extend(pcm.map(|b| i16::from_le_bytes(*b)));
        }
    }
    let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
    assert!((7_000..12_000).contains(&peak), "{peak}");
}

/// An OpenAI-compatible text model that knows one word.
async fn fake_text() -> String {
    use axum::{Json, Router, routing::post};
    let answer = || async { Json(json!({ "choices": [{ "message": { "content": "Hello" } }] })) };
    let app = Router::new().route("/chat/completions", post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    url
}

type Provider = WebSocketStream<TcpStream>;

const SPENT: &str = "spent-test-key";
/// Its connection announces its end in the middle of the first sentence
const LEAVING: &str = "leaving-test-key";

/// Plays Gemini's side of the Live API and reports what the server sent.
async fn fake_gemini() -> (String, mpsc::UnboundedReceiver<Value>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let (seen, seen_rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                let mut leaving = false;
                #[allow(clippy::result_large_err)]
                let check = |request: &Request, response: Response| {
                    let header = |name: &str| request.headers().get(name).cloned();
                    let key = header("x-goog-api-key").unwrap();
                    leaving = key == LEAVING;
                    let uri = request.uri().to_string();
                    let _ = seen.send(json!({ "uri": uri, "key": key.to_str().unwrap() }));
                    if key == SPENT {
                        let mut refusal = Response::new(());
                        *refusal.status_mut() = StatusCode::TOO_MANY_REQUESTS;
                        return Err(refusal.map(|()| None));
                    }
                    Ok(response)
                };
                if let Ok(socket) = tokio_tungstenite::accept_hdr_async(stream, check).await {
                    converse(socket, seen.clone(), leaving).await;
                }
            });
        }
    });
    (url, seen_rx)
}

async fn converse(mut socket: Provider, seen: mpsc::UnboundedSender<Value>, leaving: bool) {
    let mut chunks = 0;
    while let Some(Ok(message)) = socket.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        let replies = if value.get("setup").is_some() {
            let _ = seen.send(value);
            vec![json!({ "setupComplete": {} })]
        } else if value["realtimeInput"]["audioStreamEnd"] == true {
            if !leaving {
                continue;
            }
            vec![json!({ "serverContent": { "outputTranscription": { "text": "Günaydın." } } })]
        } else {
            chunks += 1;
            if leaving && chunks == 3 {
                let said = json!({ "inputTranscription": { "text": "Good morning.", "languageCode": "en" } });
                let goodbye = json!({ "serverContent": said, "goAway": { "timeLeft": "50s" } });
                socket
                    .send(Message::text(goodbye.to_string()))
                    .await
                    .unwrap();
                continue;
            }
            if chunks != 3 {
                continue;
            }
            let audio = STANDARD.encode([0u8; 960]);
            vec![
                json!({ "serverContent": { "inputTranscription": { "text": "Good morning", "languageCode": "en" } } }),
                json!({ "serverContent": {
                    "outputTranscription": { "text": "Günaydın" },
                    "modelTurn": { "parts": [{ "inlineData": { "mimeType": "audio/pcm;rate=24000", "data": audio } }] }
                } }),
            ]
        };
        for reply in replies {
            // The real API answers in binary frames.
            let reply = Message::binary(reply.to_string().into_bytes());
            socket.send(reply).await.unwrap();
        }
    }
}

#[tokio::test]
async fn speech_goes_through_gemini_and_comes_back_as_captions() {
    let (url, mut seen) = fake_gemini().await;
    let server = Server::start(&[
        ("GEMINI_API_KEY", "gemini-test-key"),
        ("OTM_SPEECH_URL", &url),
        // Nothing listens here, so no test ever calls the real API.
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
    ])
    .await;
    let room = server.create(json!({})).await;
    let mut bora = server
        .join(
            &room.id,
            json!({ "name": "Bora", "lang": "tr", "captions": true }),
        )
        .await;
    bora.wait_for("welcome").await;
    // Someone with the same language must not cost a second session.
    let mut can = server
        .join(&room.id, json!({ "name": "Can", "lang": "tr" }))
        .await;
    can.wait_for("welcome").await;

    let mut speaker = server
        .bot(&room.id, json!({ "name": "Speaker", "language": "en" }))
        .await;
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    let live = bora
        .wait(|m| m["type"] == "interpreter" && m["state"] == "live")
        .await;
    assert_eq!(live["same"], false);
    let line = bora
        .wait(|m| m["type"] == "line" && m["translations"]["tr"] == "Günaydın")
        .await;
    assert_eq!(line["text"], "Good morning");
    assert_eq!(line["lang"], "en");
    let done = bora
        .wait(|m| m["type"] == "line" && m["done"] == true)
        .await;
    assert_eq!(done["id"], line["id"]);

    let request = seen.recv().await.unwrap();
    assert_eq!(request["key"], "gemini-test-key");
    assert!(
        !request["uri"].as_str().unwrap().contains("key"),
        "keys stay out of URLs"
    );
    let setup = seen.recv().await.unwrap();
    assert_eq!(
        setup["setup"]["generationConfig"]["translationConfig"]["targetLanguageCode"],
        "tr"
    );
    assert!(
        seen.try_recv().is_err(),
        "one language needs one session, however many listen"
    );
}

#[tokio::test]
async fn another_key_takes_over_when_one_is_spent() {
    let (url, mut seen) = fake_gemini().await;
    let keys = format!("{SPENT}, good-test-key");
    let server = Server::start(&[
        ("GEMINI_API_KEY", &keys),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
    ])
    .await;
    let room = server.create(json!({})).await;
    let hello = json!({ "name": "Bora", "lang": "tr", "captions": true });
    let mut bora = server.join(&room.id, hello).await;
    bora.wait_for("welcome").await;
    let mut speaker = server
        .bot(&room.id, json!({ "name": "Speaker", "language": "en" }))
        .await;
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    // What was said while the first key was refused is not lost, and nobody sees a failure.
    let line = bora
        .wait(|m| {
            assert_ne!(m["state"], "failed");
            m["type"] == "line" && m["translations"]["tr"] == "Günaydın"
        })
        .await;
    assert_eq!(line["text"], "Good morning");
    assert_eq!(seen.recv().await.unwrap()["key"], SPENT);
    assert_eq!(seen.recv().await.unwrap()["key"], "good-test-key");
}

/// Somebody joins who listens in Turkish, from this country.
async fn arrive_from(server: &Server, room: &str, country: &str) -> Socket {
    let url = format!("ws://{}/api/rooms/{room}/ws", server.addr);
    let mut request = url.into_client_request().unwrap();
    let headers = request.headers_mut();
    headers.insert("cf-ipcountry", country.parse().unwrap());
    let mut bora = Socket(tokio_tungstenite::connect_async(request).await.unwrap().0);
    bora.send(json!({ "type": "join", "name": "Bora", "lang": "tr", "captions": true }))
        .await;
    bora.wait_for("welcome").await;
    bora
}

/// The same in a meeting where somebody speaks English
async fn listen_from(server: &Server, country: &str) -> (Socket, Socket) {
    let room = server.create(json!({})).await;
    let bora = arrive_from(server, &room.id, country).await;
    let mut speaker = server
        .bot(&room.id, json!({ "name": "Speaker", "language": "en" }))
        .await;
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    (bora, speaker)
}

#[tokio::test]
async fn some_countries_only_get_paid_keys() {
    let (url, mut seen) = fake_gemini().await;
    let settings = [
        ("GEMINI_API_KEY", "free-test-key"),
        ("OTM_SPEECH_URL", url.as_str()),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
        ("OTM_TRUST_PROXY", "true"),
        ("OTM_PAID_ONLY_IN", "EEA"),
        ("GEMINI_PAID_API_KEY", "paid-test-key"),
    ];
    let live = |m: &Value| m["type"] == "interpreter" && m["state"] == "live";
    let server = Server::start(&settings).await;
    for (country, key) in [("TR", "free-test-key"), ("DE", "paid-test-key")] {
        let (mut bora, _speaker) = listen_from(&server, country).await;
        bora.wait(live).await;
        assert_eq!(seen.recv().await.unwrap()["key"], key, "{country}");
        assert!(seen.recv().await.unwrap().get("setup").is_some());
    }

    // One person from there is enough, also when they come later.
    let room = server.create(json!({})).await;
    let mut bora = arrive_from(&server, &room.id, "TR").await;
    let hello = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&room.id, hello).await;
    for (country, key) in [("TR", "free-test-key"), ("DE", "paid-test-key")] {
        let _guest = arrive_from(&server, &room.id, country).await;
        for frame in speech() {
            speaker.0.send(frame).await.unwrap();
        }
        bora.wait(live).await;
        assert_eq!(seen.recv().await.unwrap()["key"], key, "{country}");
        assert!(seen.recv().await.unwrap().get("setup").is_some());
    }

    // Without a paid key people there still meet. They only have no interpreter, and learn it.
    let server = Server::start(&settings[..5]).await;
    let (mut bora, _speaker) = listen_from(&server, "DE").await;
    bora.wait(|m| m["type"] == "interpreter" && m["state"] == "unavailable")
        .await;
    assert!(seen.try_recv().is_err(), "nothing went to the free key");
}

#[tokio::test]
async fn keys_can_be_changed_while_people_talk() {
    let (url, mut seen) = fake_gemini().await;
    let settings = [
        ("GEMINI_API_KEY", SPENT),
        ("OTM_ADMIN_KEY", "test-admin-key"),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
    ];
    let server = Server::start(&settings).await;
    let ask = |method: reqwest::Method, path: &str, key: &str| {
        let url = server.url(&format!("/api/admin{path}"));
        http().request(method, url).bearer_auth(key)
    };
    let (get, post) = (reqwest::Method::GET, reqwest::Method::POST);
    // The master key opens meetings, not this.
    for key in ["", "wrong", MASTER] {
        let answer = ask(get.clone(), "", key).send().await.unwrap();
        assert_eq!(answer.status(), StatusCode::UNAUTHORIZED);
        let new = json!({ "key": "good-test-key" });
        let answer = ask(post.clone(), "/keys", key).json(&new).send().await;
        assert_eq!(answer.unwrap().status(), StatusCode::UNAUTHORIZED);
    }

    let (mut bora, mut speaker) = listen_from(&server, "TR").await;
    bora.wait(|m| m["type"] == "interpreter" && m["state"] == "failed")
        .await;
    let status = ask(get.clone(), "", "test-admin-key").send().await.unwrap();
    let status: Value = status.json().await.unwrap();
    assert_eq!(status["meetings"], json!([2]));
    assert_eq!(status["keys"][0]["end"], SPENT[SPENT.len() - 4..]);
    assert_eq!(status["keys"][0]["speech"]["spent"], true);
    assert!(!status.to_string().contains(SPENT), "keys never come out");

    for (key, expected) in [
        ("good-test-key", StatusCode::NO_CONTENT),
        ("good-test-key", StatusCode::CONFLICT),
        ("one-key,another-key", StatusCode::BAD_REQUEST),
    ] {
        let new = ask(post.clone(), "/keys", "test-admin-key").json(&json!({ "key": key }));
        assert_eq!(new.send().await.unwrap().status(), expected, "{key}");
    }
    let gone = format!("/keys/{}", status["keys"][0]["id"].as_str().unwrap());
    for expected in [StatusCode::NO_CONTENT, StatusCode::NOT_FOUND] {
        let answer = ask(reqwest::Method::DELETE, &gone, "test-admin-key").send();
        assert_eq!(answer.await.unwrap().status(), expected);
    }

    // The same meeting goes on with the new key.
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    bora.wait(|m| m["type"] == "line" && m["translations"]["tr"] == "Günaydın")
        .await;
    let mut last = Value::Null;
    while let Ok(request) = seen.try_recv() {
        if request["key"].is_string() {
            last = request["key"].clone();
        }
    }
    assert_eq!(last, "good-test-key");

    // The next start finds the new keys, not the ones from the settings.
    let data = server.data.to_str().unwrap();
    let mut settings = settings.to_vec();
    settings.push(("OTM_DATA_DIR", data));
    let again = Server::start(&settings).await;
    let status = http().get(again.url("/api/admin"));
    let status = status.bearer_auth("test-admin-key").send().await.unwrap();
    let status: Value = status.json().await.unwrap();
    assert_eq!(status["keys"].as_array().unwrap().len(), 1);
    assert_eq!(status["keys"][0]["end"], "-key");

    let closed = Server::start(&[]).await;
    let answer = http().get(closed.url("/api/admin")).bearer_auth("").send();
    assert_eq!(answer.await.unwrap().status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_second_meeting_gets_an_interpreter_when_the_first_holds_them_all() {
    let (url, _seen) = fake_gemini().await;
    let server = Server::start(&[
        ("GEMINI_API_KEY", "gemini-test-key"),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
        ("OTM_MAX_SESSIONS", "2"),
    ])
    .await;
    let live = |m: &Value| m["type"] == "interpreter" && m["state"] == "live";
    let first = server.create(json!({})).await;
    let mut listeners = Vec::new();
    for lang in ["tr", "es"] {
        let hello = json!({ "name": lang, "lang": lang });
        let mut listener = server.join(&first.id, hello).await;
        listener.wait_for("welcome").await;
        listeners.push(listener);
    }
    let hello = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&first.id, hello).await;
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    for listener in &mut listeners {
        listener.wait(live).await;
    }
    let (mut bora, _speaker) = listen_from(&server, "TR").await;
    let state = bora
        .wait(|m| m["type"] == "interpreter" && m["state"] != "connecting" && !m["state"].is_null())
        .await;
    assert_eq!(state["state"], "live");
}

#[tokio::test]
async fn a_sentence_is_finished_before_the_connection_is_renewed() {
    let (url, mut seen) = fake_gemini().await;
    let server = Server::start(&[
        ("GEMINI_API_KEY", LEAVING),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
    ])
    .await;
    let room = server.create(json!({})).await;
    let hello = json!({ "name": "Bora", "lang": "tr", "captions": true });
    let mut bora = server.join(&room.id, hello).await;
    bora.wait_for("welcome").await;
    let mut speaker = server
        .bot(&room.id, json!({ "name": "Speaker", "language": "en" }))
        .await;
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    // The translation comes after the goodbye, and still reaches the line it belongs to.
    let line = bora
        .wait(|m| m["type"] == "line" && m["translations"]["tr"] == "Günaydın.")
        .await;
    assert_eq!(line["text"], "Good morning.");

    // Whatever is said later gets a fresh connection.
    sleep(Duration::from_secs(5)).await;
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
    bora.wait(|m| m["type"] == "line" && m["id"] != line["id"])
        .await;
    let mut connections = 0;
    while let Ok(message) = seen.try_recv() {
        connections += usize::from(message.get("uri").is_some());
    }
    assert_eq!(connections, 2);
}

/// Somebody in the meeting, and what the server calls them.
async fn seated(server: &Server, room: &str, hello: Value) -> (Socket, u64) {
    let mut socket = server.join(room, hello).await;
    let id = socket.wait_for("welcome").await["id"].as_u64().unwrap();
    (socket, id)
}

#[tokio::test]
async fn hosts_turn_things_off_and_guests_cannot() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    let (mut bora, bora_id) =
        seated(&server, &room.id, json!({ "name": "Bora", "lang": "en" })).await;
    let (mut cem, cem_id) = seated(&server, &room.id, json!({ "name": "Cem", "lang": "en" })).await;
    let media = |mic: bool, camera: bool| json!({ "type": "media", "mic": mic, "camera": camera, "screen": false });
    bora.send(media(true, true)).await;
    cem.wait(|m| m["type"] == "person" && m["id"] == bora_id && m["mic"] == true)
        .await;

    // A guest has no say over others.
    cem.send(json!({ "type": "stop", "id": bora_id, "what": "camera" }))
        .await;
    cem.send(json!({ "type": "remove", "id": bora_id })).await;
    cem.send(json!({ "type": "spotlight", "at": { "id": cem_id } }))
        .await;
    cem.send(json!({ "type": "chat", "text": "done" })).await;
    let chat = bora
        .wait(|m| {
            ["chat", "stopped", "removed", "room"].contains(&m["type"].as_str().unwrap_or(""))
        })
        .await;
    assert_eq!(chat["type"], "chat");

    ada.send(json!({ "type": "stop", "id": bora_id, "what": "camera" }))
        .await;
    let stopped = bora.wait_for("stopped").await;
    assert_eq!(
        (&stopped["what"], &stopped["by"]),
        (&json!("camera"), &json!("Ada"))
    );
    cem.wait(|m| m["type"] == "person" && m["id"] == bora_id && m["camera"] == false)
        .await;

    // Guests may not speak now, whatever their browser says, until the host asks one of them.
    let allowed = json!({ "mic": false, "camera": true, "screen": true, "chat": true });
    ada.send(json!({ "type": "settings", "locked": false, "lobby": false, "allowed": allowed }))
        .await;
    // It is meant for everybody, so it does not look as if the host had picked somebody.
    let stopped = bora.wait_for("stopped").await;
    assert_eq!(
        (&stopped["what"], &stopped["by"]),
        (&json!("mic"), &json!(""))
    );
    bora.send(media(true, false)).await;
    assert_eq!(bora.wait_for("stopped").await["what"], "mic");
    ada.send(json!({ "type": "ask", "id": bora_id, "what": "mic" }))
        .await;
    bora.wait_for("asked").await;
    bora.send(media(true, false)).await;
    let on = |m: &Value| {
        m["type"] == "person" && m["id"] == bora_id && m["mic"] == true && m["camera"] == false
    };
    let mut person = cem.wait(on).await;
    // The first ones may still be from before the lock.
    while person["may"]["mic"] == false {
        person = cem.wait(on).await;
    }

    ada.send(json!({ "type": "spotlight", "at": { "id": bora_id } }))
        .await;
    cem.wait(|m| m["type"] == "room" && m["spotlight"]["id"] == bora_id)
        .await;
    bora.send(json!({ "type": "leave" })).await;
    cem.wait(|m| m["type"] == "room" && m["spotlight"].is_null())
        .await;
}

#[tokio::test]
async fn a_blocked_browser_stays_out_and_a_cohost_cannot_touch_the_host() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, ada_id) = seated(&server, &room.id, host).await;
    let guest = |name: &str| json!({ "name": name, "lang": "en", "device": format!("a-random-device-{name}") });
    let (mut bora, bora_id) = seated(&server, &room.id, guest("Bora")).await;
    let (mut cem, cem_id) = seated(&server, &room.id, guest("Cem")).await;

    ada.send(json!({ "type": "promote", "id": bora_id, "on": true }))
        .await;
    cem.wait(|m| m["type"] == "person" && m["id"] == bora_id && m["role"] == "cohost")
        .await;
    bora.send(json!({ "type": "remove", "id": ada_id, "block": true }))
        .await;
    bora.send(json!({ "type": "end" })).await;
    bora.send(json!({ "type": "remove", "id": cem_id, "block": true }))
        .await;
    assert_eq!(cem.wait_for("removed").await["reason"], "blocked");
    let list = ada
        .wait(|m| m["type"] == "blockedList" || m["type"] == "removed")
        .await;
    assert_eq!(list["people"][0]["name"], "Cem");

    let mut other = server.join(&room.id, guest("Somebody else")).await;
    other.wait_for("welcome").await;
    let mut again = server.join(&room.id, guest("Cem")).await;
    assert_eq!(again.wait_for("refused").await["reason"], "blocked");
    // Without a name for the browser, a person decides.
    let mut hidden = server
        .join(&room.id, json!({ "name": "Cem", "lang": "en" }))
        .await;
    hidden.wait_for("waiting").await;

    ada.send(json!({ "type": "unblock", "id": list["people"][0]["id"] }))
        .await;
    ada.wait(|m| m["type"] == "blockedList" && m["people"] == json!([]))
        .await;
    seated(&server, &room.id, guest("Cem")).await;
}

#[tokio::test]
async fn people_at_the_door_stay_unseen_whatever_a_host_does() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    let (mut cem, _) = seated(&server, &room.id, json!({ "name": "Cem", "lang": "en" })).await;
    let rules = |mic: bool| {
        json!({ "type": "settings", "locked": false, "lobby": true,
            "allowed": { "mic": mic, "camera": true, "screen": true, "chat": true } })
    };
    ada.send(rules(true)).await;
    let mut bora = server
        .join(&room.id, json!({ "name": "Bora", "lang": "en" }))
        .await;
    assert_eq!(bora.wait_for("waiting").await["attended"], true);
    let knock = ada
        .wait(|m| m["type"] == "knocking" && m["people"][0]["name"] == "Bora")
        .await;
    let id = &knock["people"][0]["id"];
    for message in [
        json!({ "type": "stop", "id": id, "what": "mic" }),
        json!({ "type": "ask", "id": id, "what": "camera" }),
        json!({ "type": "unsilence", "id": id }),
        rules(false),
        json!({ "type": "remove", "id": id }),
        json!({ "type": "chat", "text": "done" }),
    ] {
        ada.send(message).await;
    }
    let seen = cem
        .wait(|m| {
            let about = m["type"] == "person" || m["type"] == "left";
            (about && m["id"] == *id) || m["type"] == "chat"
        })
        .await;
    assert_eq!(seen["type"], "chat", "{seen}");
    let answer = bora.wait(|m| m["type"] != "pong").await;
    assert_eq!(answer["type"], "removed", "{answer}");
}

#[tokio::test]
async fn whoever_waits_learns_whether_somebody_can_open() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({ "lobby": true })).await;
    let guest = |name: &str| json!({ "name": name, "lang": "en" });
    let mut bora = server.join(&room.id, guest("Bora")).await;
    assert_eq!(bora.wait_for("waiting").await["attended"], false);
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    assert_eq!(bora.wait_for("waiting").await["attended"], true);

    // The host hands over and goes. The new co-host opens the door for the next one.
    let mut cem = server.join(&room.id, guest("Cem")).await;
    let knock = ada
        .wait(|m| m["type"] == "knocking" && m["people"][1]["name"] == "Cem")
        .await;
    ada.send(json!({ "type": "admit", "id": knock["people"][0]["id"], "ok": true }))
        .await;
    let bora_id = bora.wait_for("welcome").await["id"].clone();
    ada.send(json!({ "type": "promote", "id": bora_id, "on": true }))
        .await;
    ada.send(json!({ "type": "leave" })).await;
    let knock = bora
        .wait(|m| m["type"] == "knocking" && m["people"][0]["name"] == "Cem")
        .await;
    bora.send(json!({ "type": "admit", "id": knock["people"][0]["id"], "ok": true }))
        .await;
    cem.wait_for("welcome").await;

    let mut deniz = server.join(&room.id, guest("Deniz")).await;
    assert_eq!(deniz.wait_for("waiting").await["attended"], true);
    drop(bora);
    assert_eq!(deniz.wait_for("waiting").await["attended"], false);
}

#[tokio::test]
async fn removing_somebody_leaves_no_way_back_to_their_rights() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    let known = json!({ "name": "Bora", "lang": "en", "device": "a-random-device-Bora" });
    let (_bora, id) = seated(&server, &room.id, known.clone()).await;
    ada.send(json!({ "type": "promote", "id": id, "on": true }))
        .await;
    ada.send(json!({ "type": "remove", "id": id })).await;
    ada.wait(|m| m["type"] == "left" && m["id"] == id).await;
    let mut again = server.join(&room.id, known).await;
    let welcome = again.wait_for("welcome").await;
    assert_eq!(welcome["people"][1]["role"], "guest");

    // A browser that hides its name cannot be recognized, so a person decides from now on.
    let hidden = json!({ "name": "Eve", "lang": "en" });
    let (_eve, id) = seated(&server, &room.id, hidden.clone()).await;
    ada.send(json!({ "type": "remove", "id": id, "block": true }))
        .await;
    let list = ada.wait_for("blockedList").await;
    assert_eq!(list["people"][0]["name"], "Eve");
    let mut back = server.join(&room.id, hidden).await;
    back.wait_for("waiting").await;

    // Blocking an AI makes the keys that hosts still have on screen useless.
    ada.send(json!({ "type": "agentKey" })).await;
    let key = ada.wait_for("agentKey").await["key"].clone();
    assert!(key.is_string());
    let _bot = server.bot(&room.id, json!({ "name": "Robo" })).await;
    let robo = ada
        .wait(|m| m["type"] == "person" && m["name"] == "Robo")
        .await;
    ada.send(json!({ "type": "remove", "id": robo["id"], "block": true }))
        .await;
    assert_eq!(ada.wait_for("agentKey").await["key"], Value::Null);
}

#[tokio::test]
async fn a_lock_forgets_who_was_asked_and_a_bad_password_changes_nothing() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({ "password": "hunter2" })).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    let bora = json!({ "name": "Bora", "lang": "en", "password": "hunter2" });
    let (_bora, id) = seated(&server, &room.id, bora).await;
    let rules = |mic: bool| {
        json!({ "type": "settings", "locked": false, "lobby": false,
            "allowed": { "mic": mic, "camera": true, "screen": true, "chat": true } })
    };
    let may =
        |on: bool| move |m: &Value| m["type"] == "person" && m["id"] == id && m["may"]["mic"] == on;
    ada.send(rules(false)).await;
    ada.wait(may(false)).await;
    ada.send(json!({ "type": "ask", "id": id, "what": "mic" }))
        .await;
    ada.wait(may(true)).await;
    ada.send(rules(true)).await;
    ada.send(rules(false)).await;
    ada.wait(may(false)).await;

    ada.send(json!({ "type": "password", "password": "x".repeat(300) }))
        .await;
    ada.send(json!({ "type": "renameRoom", "name": "Weekly" }))
        .await;
    let info = ada
        .wait(|m| m["type"] == "room" && m["name"] == "Weekly")
        .await;
    assert_eq!(info["hasPassword"], true);
}

/// Looks like a JPEG to anybody who only checks its beginning, as the server does.
fn picture(bytes: usize) -> String {
    let mut data = vec![7u8; bytes];
    data[..4].copy_from_slice(&[0xFF, 0xD8, 0xFF, 0xE0]);
    STANDARD.encode(data)
}

impl Mcp {
    async fn joined(server: &Server, room: &str, name: &str) -> (Self, Value) {
        let mcp = Self::open(server, MASTER).await;
        let arguments = json!({ "meeting_id": room, "name": name });
        let joined = mcp.call("join_meeting", arguments).await.unwrap();
        (mcp, joined["agent_id"].clone())
    }

    /// Returns the text and the picture, or what went wrong.
    async fn look(&self, agent: &Value, more: Value) -> Result<(String, String), String> {
        let mut arguments = more;
        arguments["agent_id"] = agent.clone();
        let params = json!({ "name": "look", "arguments": arguments });
        let answer = self.request("tools/call", params).await;
        let text = answer["content"][0]["text"].as_str().unwrap().to_string();
        if answer["isError"] == true {
            return Err(text);
        }
        assert_eq!(answer["content"][1]["type"], "image");
        assert_eq!(answer["content"][1]["mimeType"], "image/jpeg");
        let image = answer["content"][1]["data"].as_str().unwrap();
        Ok((text, image.into()))
    }
}

fn shows(camera: bool, screen: bool) -> Value {
    json!({ "type": "media", "mic": false, "camera": camera, "screen": screen })
}

/// The server wants a pause between two looks of the same AI.
const BLINK: Duration = Duration::from_millis(2100);

#[tokio::test]
async fn an_ai_sees_one_picture_when_the_person_agrees() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let hello = |name: &str| json!({ "name": name, "lang": "en" });
    let (mut ada, ada_id) = seated(&server, &room.id, hello("Ada")).await;
    let (mut bora, _) = seated(&server, &room.id, hello("Bora")).await;
    let (claude, agent) = Mcp::joined(&server, &room.id, "Claude").await;

    // Nobody shows anything, so nobody is asked.
    let nobody = claude.look(&agent, json!({})).await.unwrap_err();
    assert!(nobody.contains("camera"), "{nobody}");
    let off = claude.look(&agent, json!({ "who": ada_id })).await;
    assert!(off.unwrap_err().contains("Ada"));
    let nobody = claude.look(&agent, json!({ "screen": true })).await;
    assert!(nobody.unwrap_err().contains("screen"));
    let nobody = claude.look(&agent, json!({ "who": 99 })).await;
    assert!(nobody.unwrap_err().contains("no one"));

    ada.send(shows(true, false)).await;
    ada.wait(|m| m["type"] == "person" && m["camera"] == true)
        .await;

    // The largest picture there may be, which is more than any other message may hold.
    let image = picture(600 * 1024);
    let answer = async {
        let asked = ada.wait_for("look").await;
        assert_eq!(asked["by"], "Claude");
        assert_eq!(asked["screen"], false);
        assert!(asked["agent"].is_u64());
        let token = asked["token"].as_u64().unwrap();
        assert!(token < 1 << 53, "JavaScript would round it");
        // Somebody else cannot answer for her.
        let reply = json!({ "type": "looked", "token": token, "image": picture(100) });
        bora.send(reply.clone()).await;
        bora.send(json!({ "type": "looked", "token": token })).await;
        bora.send(json!({ "type": "ping" })).await;
        bora.wait_for("pong").await;
        ada.send(json!({ "type": "looked", "token": token, "image": image }))
            .await;
        reply
    };
    // The only person with a camera is meant without saying so.
    let (seen, reply) = tokio::join!(claude.look(&agent, json!({})), answer);
    let (text, data) = seen.unwrap();
    assert!(text.starts_with("Camera of Ada, "), "{text}");
    assert!(data == image, "the picture arrives as it was sent");
    // Everybody hears of it, and nobody else gets the picture.
    let told = bora.wait_for("looked").await;
    assert_eq!(
        told,
        json!({ "type": "looked", "agent": 3, "by": "Claude", "id": ada_id, "screen": false })
    );
    ada.wait_for("looked").await;

    // An answer counts once.
    ada.send(reply).await;
    let hurry = claude.look(&agent, json!({})).await.unwrap_err();
    assert!(hurry.contains("too often"), "{hurry}");

    // No is an answer too.
    sleep(BLINK).await;
    let answer = async {
        let asked = ada
            .wait(|m| m["type"] == "look" || m["type"] == "looked")
            .await;
        assert_eq!(asked["type"], "look", "the old answer counted again");
        ada.send(json!({ "type": "looked", "token": asked["token"] }))
            .await;
    };
    let (seen, ()) = tokio::join!(claude.look(&agent, json!({ "who": ada_id })), answer);
    assert!(seen.unwrap_err().contains("said no"));
}

#[tokio::test]
async fn a_look_ends_with_what_it_looks_at() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, ada_id) = seated(&server, &room.id, host).await;
    let (claude, agent) = Mcp::joined(&server, &room.id, "Claude").await;
    let (gemini, other) = Mcp::joined(&server, &room.id, "Gemini").await;
    ada.send(shows(true, true)).await;
    ada.wait(|m| m["type"] == "person" && m["camera"] == true)
        .await;

    // Two AIs ask at the same time, and each gets its own answer.
    let answer = async {
        for _ in 0..2 {
            let asked = ada.wait_for("look").await;
            let size = if asked["by"] == "Claude" { 100 } else { 200 };
            assert_eq!(asked["screen"], asked["by"] == "Claude");
            let image = picture(size);
            ada.send(json!({ "type": "looked", "token": asked["token"], "image": image }))
                .await;
        }
    };
    let (first, second, ()) = tokio::join!(
        claude.look(&agent, json!({ "screen": true })),
        gemini.look(&other, json!({})),
        answer
    );
    let first = first.unwrap();
    assert!(first.0.starts_with("Screen of Ada, "), "{}", first.0);
    assert_eq!(first.1, picture(100));
    assert_eq!(second.unwrap().1, picture(200));

    // Whatever is not a picture stops here.
    let too_large = picture(600 * 1024 + 1);
    let png = STANDARD.encode(b"\x89PNG\r\n\x1a\n and so on");
    for bad in ["", "not base64!", &png, &too_large] {
        sleep(BLINK).await;
        let answer = async {
            let asked = ada.wait_for("look").await;
            ada.send(json!({ "type": "looked", "token": asked["token"], "image": bad }))
                .await;
        };
        let (seen, ()) = tokio::join!(claude.look(&agent, json!({})), answer);
        assert!(seen.unwrap_err().contains("could not take"));
    }

    // One question at a time. Calls that overlap need a session each, as they share an id.
    sleep(BLINK).await;
    let again = Mcp::open(&server, MASTER).await;
    let twice = async {
        let asked = ada.wait_for("look").await;
        let error = again.look(&agent, json!({})).await.unwrap_err();
        assert!(error.contains("not answered yet"), "{error}");
        // The camera goes off while the question is open.
        ada.send(shows(false, true)).await;
        let over = ada.wait_for("lookOver").await;
        assert_eq!(over["token"], asked["token"]);
    };
    let started = std::time::Instant::now();
    let (seen, ()) = tokio::join!(claude.look(&agent, json!({})), twice);
    assert!(seen.unwrap_err().contains("camera is off"));
    assert!(started.elapsed() < Duration::from_secs(5));

    // A host silenced this AI, so it keeps its eyes closed as well.
    ada.send(shows(true, false)).await;
    ada.send(json!({ "type": "stop", "id": 2, "what": "mic" }))
        .await;
    ada.wait(|m| m["type"] == "person" && m["silenced"] == true)
        .await;
    let error = claude.look(&agent, json!({})).await.unwrap_err();
    assert!(error.contains("silenced"), "{error}");

    // The AI leaves, and its question with it.
    let leave = async {
        let asked = ada.wait_for("look").await;
        gemini
            .call("leave_meeting", json!({ "agent_id": other }))
            .await
            .unwrap();
        let over = ada.wait_for("lookOver").await;
        assert_eq!(over["token"], asked["token"]);
    };
    let again = Mcp::open(&server, MASTER).await;
    let (seen, ()) = tokio::join!(again.look(&other, json!({ "who": ada_id })), leave);
    assert!(seen.is_err());
}

#[tokio::test]
async fn nobody_answers_and_nobody_is_seen() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let elsewhere = server.create(json!({})).await;
    let hello = json!({ "name": "Ada", "lang": "en" });
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    ada.send(json!({ "type": "agentKey" })).await;
    let key = ada.wait_for("agentKey").await["key"].clone();
    let (mut cem, cem_id) = seated(&server, &elsewhere.id, hello).await;
    cem.send(shows(true, false)).await;

    // An AI with a key for one meeting does not reach the person with that id in another one.
    let guest = Mcp::open(&server, key.as_str().unwrap()).await;
    let arguments = json!({ "meeting_id": room.id, "name": "Scribe" });
    let joined = guest.call("join_meeting", arguments).await.unwrap();
    let agent = &joined["agent_id"];
    let there = guest.look(agent, json!({ "who": cem_id })).await;
    assert!(there.unwrap_err().contains("camera is off"));
    let (_, stranger) = Mcp::joined(&server, &elsewhere.id, "Claude").await;
    let there = guest.look(&stranger, json!({})).await;
    assert!(there.unwrap_err().contains("unknown agent_id"));

    // It learns the ids of the people from the list.
    ada.send(shows(true, false)).await;
    ada.wait(|m| m["type"] == "person" && m["camera"] == true)
        .await;
    let arguments = json!({ "meeting_id": room.id });
    let meeting = guest.call("get_meeting", arguments).await.unwrap();
    let person = &meeting["participants"][0];
    assert_eq!(person["camera"], true);
    assert_eq!(person["screen"], false);

    // Silence is a no. Pings keep the connection, as in the app.
    let silence = async {
        let asked = ada.wait_for("look").await;
        let over = loop {
            ada.send(json!({ "type": "ping" })).await;
            let next = ada
                .wait(|m| m["type"] == "pong" || m["type"] == "lookOver")
                .await;
            if next["type"] == "lookOver" {
                break next;
            }
            sleep(Duration::from_secs(1)).await;
        };
        assert_eq!(over["token"], asked["token"]);
        // Too late.
        let late = json!({ "type": "looked", "token": asked["token"], "image": picture(100) });
        ada.send(late).await;
        ada.send(json!({ "type": "ping" })).await;
        let next = ada
            .wait(|m| m["type"] == "pong" || m["type"] == "looked")
            .await;
        assert_eq!(next["type"], "pong");
    };
    let look = guest.look(agent, json!({ "who": person["id"] }));
    let (seen, ()) = tokio::join!(look, silence);
    assert!(seen.unwrap_err().contains("did not answer"));
}

#[tokio::test]
async fn large_messages_need_a_question() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let hello = |name: &str| json!({ "name": name, "lang": "en" });
    let large =
        |token: &Value| json!({ "type": "looked", "token": token, "image": picture(300 * 1024) });
    let closes = async |mut socket: Socket| {
        let end = timeout(Duration::from_secs(5), async {
            while let Some(Ok(message)) = socket.0.next().await {
                if message.is_close() {
                    break;
                }
            }
        });
        assert!(end.await.is_ok(), "the connection stayed open");
    };
    let (mut bora, _) = seated(&server, &room.id, hello("Bora")).await;
    bora.send(large(&json!(1))).await;
    closes(bora).await;

    // One question makes room for one picture.
    let (mut ada, _) = seated(&server, &room.id, hello("Ada")).await;
    ada.send(shows(true, false)).await;
    ada.wait(|m| m["type"] == "person" && m["camera"] == true)
        .await;
    let (claude, agent) = Mcp::joined(&server, &room.id, "Claude").await;
    let answer = async {
        let asked = ada.wait_for("look").await;
        ada.send(large(&asked["token"])).await;
        asked
    };
    let (seen, asked) = tokio::join!(claude.look(&agent, json!({})), answer);
    assert!(seen.is_ok());
    ada.send(large(&asked["token"])).await;
    closes(ada).await;
}

#[tokio::test]
async fn bots_can_look_too() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let hello = json!({ "name": "Ada", "lang": "en" });
    let (mut ada, ada_id) = seated(&server, &room.id, hello).await;
    let mut bot = server.bot(&room.id, json!({ "name": "Echo" })).await;
    bot.send(json!({ "type": "look", "screen": true })).await;
    let answer = bot.wait_for("look").await;
    assert!(answer["error"].as_str().unwrap().contains("screen"));

    ada.send(shows(false, true)).await;
    ada.wait(|m| m["type"] == "person" && m["screen"] == true)
        .await;
    bot.send(json!({ "type": "look", "who": ada_id, "screen": true }))
        .await;
    let asked = ada.wait_for("look").await;
    ada.send(json!({ "type": "looked", "token": asked["token"], "image": picture(50) }))
        .await;
    let answer = bot.wait_for("look").await;
    assert_eq!(answer["image"], picture(50));
    assert_eq!(answer["who"], ada_id);
    assert_eq!(answer["name"], "Ada");
}

#[derive(Clone, Copy, PartialEq)]
enum Reads {
    Well,
    /// Works this many times, then its limit for the day is used up
    Times(usize),
    /// Answers the text instead of reading it
    Wrong,
    /// Accepts the text and never makes a sound
    Silent,
}

/// Plays every service that can read a text aloud, and reports who was asked for what.
#[derive(Clone)]
struct Voices {
    /// Model, key and what they do together. Everything else reads well.
    plan: &'static [(&'static str, &'static str, Reads)],
    asked: Asked,
    counts: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, usize>>>,
}

/// Models and keys, in the order of the requests
type Asked = std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>;

const LIVE: &str = "gemini-4-live";
const FLASH: &str = "gemini-3.8-flash-tts";
const LITE: &str = "gemini-3.8-flash-lite-tts";
const REALTIME: &str = "gpt-realtime-2.1-mini";

impl Voices {
    async fn start(plan: &'static [(&'static str, &'static str, Reads)]) -> (String, Asked) {
        use axum::Router;
        use axum::routing::{get, post};
        let voices = Self {
            plan,
            asked: Asked::default(),
            counts: Default::default(),
        };
        let asked = voices.asked.clone();
        let live = "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
        let app = Router::new()
            .route(live, get(Self::live))
            .route("/v1beta/interactions", post(Self::tts))
            .route("/v1/realtime", get(Self::realtime))
            .with_state(voices);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        (url, asked)
    }

    /// Notes the request. `None` means that the limit is used up.
    fn ask(&self, model: &str, key: &str) -> Option<Reads> {
        let mut asked = self.asked.lock().unwrap();
        asked.push((model.into(), key.into()));
        let mut counts = self.counts.lock().unwrap();
        let count = counts.entry(format!("{model} {key}")).or_insert(0);
        let before = *count;
        *count += 1;
        let plan = self.plan.iter().find(|p| p.0 == model && p.1 == key);
        match plan.map_or(Reads::Well, |p| p.2) {
            Reads::Times(most) if before >= most => None,
            Reads::Times(_) => Some(Reads::Well),
            reads => Some(reads),
        }
    }

    /// A loud tone, about as long as somebody needs to say this
    fn tone(text: &str) -> Vec<String> {
        let samples = (0..text.chars().count() * 1500)
            .map(|i| ((i as f32 * 0.115).sin() * 9000.0) as i16)
            .flat_map(i16::to_le_bytes)
            .collect::<Vec<u8>>();
        samples.chunks(9600).map(|c| STANDARD.encode(c)).collect()
    }

    fn spent() -> axum::response::Response {
        use axum::response::IntoResponse;
        let limit = "GenerateRequestsPerDayPerProjectPerModel-FreeTier";
        let details = json!([{ "violations": [{ "quotaId": limit }] }]);
        let error =
            json!({ "code": 429, "message": "You exceeded your quota", "details": details });
        let body = axum::Json(json!({ "error": error }));
        (axum::http::StatusCode::TOO_MANY_REQUESTS, body).into_response()
    }

    async fn live(
        axum::extract::State(voices): axum::extract::State<Self>,
        headers: axum::http::HeaderMap,
        upgrade: axum::extract::WebSocketUpgrade,
    ) -> axum::response::Response {
        let key = headers["x-goog-api-key"].to_str().unwrap().to_string();
        let Some(reads) = voices.ask(LIVE, &key) else {
            return Self::spent();
        };
        upgrade.on_upgrade(async move |mut socket| {
            let setup = Self::heard(&mut socket).await;
            assert_eq!(setup["setup"]["model"], format!("models/{LIVE}"));
            Self::tell(&mut socket, json!({ "setupComplete": {} })).await;
            let turn = Self::heard(&mut socket).await;
            assert_eq!(turn["clientContent"]["turnComplete"], true);
            let turn = &turn["clientContent"]["turns"][0]["parts"][0]["text"];
            let text = Self::quoted(turn);
            let words = match reads {
                Reads::Wrong => "Of course, I can help you with that. What do you need?",
                _ => &text,
            };
            if reads != Reads::Silent {
                let said = json!({ "outputTranscription": { "text": words } });
                for data in Self::tone(&text) {
                    let audio = json!({ "parts": [{ "inlineData": { "data": data } }] });
                    let audio = json!({ "serverContent": { "modelTurn": audio } });
                    Self::tell(&mut socket, audio).await;
                }
                Self::tell(&mut socket, json!({ "serverContent": said })).await;
                let end = json!({ "serverContent": { "turnComplete": true } });
                Self::tell(&mut socket, end).await;
            }
            while let Some(Ok(_)) = socket.recv().await {}
        })
    }

    async fn tts(
        axum::extract::State(voices): axum::extract::State<Self>,
        headers: axum::http::HeaderMap,
        axum::Json(body): axum::Json<Value>,
    ) -> axum::response::Response {
        use axum::response::IntoResponse;
        assert_eq!(body["stream"], true);
        let key = headers["x-goog-api-key"].to_str().unwrap();
        let text = body["input"].as_str().unwrap();
        let model = body["model"].as_str().unwrap();
        if voices.ask(model, key).is_none() {
            return Self::spent();
        }
        let mut stream = String::new();
        for data in Self::tone(text) {
            let delta = json!({ "type": "audio", "data": data });
            let event = json!({ "event_type": "step.delta", "delta": delta });
            stream += &format!("event: step.delta\ndata: {event}\n\n");
        }
        stream += "data: {\"event_type\":\"interaction.completed\"}\n\ndata: [DONE]\n\n";
        ([("content-type", "text/event-stream")], stream).into_response()
    }

    async fn realtime(
        axum::extract::State(voices): axum::extract::State<Self>,
        uri: axum::http::Uri,
        headers: axum::http::HeaderMap,
        upgrade: axum::extract::WebSocketUpgrade,
    ) -> axum::response::Response {
        let model = uri.query().unwrap().strip_prefix("model=").unwrap();
        let key = headers["authorization"].to_str().unwrap();
        let key = key.strip_prefix("Bearer ").unwrap();
        if voices.ask(model, key).is_none() {
            return Self::spent();
        }
        upgrade.on_upgrade(async move |mut socket| {
            let session = Self::heard(&mut socket).await;
            assert_eq!(session["session"]["output_modalities"], json!(["audio"]));
            let item = Self::heard(&mut socket).await;
            assert_eq!(Self::heard(&mut socket).await["type"], "response.create");
            for data in Self::tone(&Self::quoted(&item["item"]["content"][0]["text"])) {
                let delta = json!({ "type": "response.output_audio.delta", "delta": data });
                Self::tell(&mut socket, delta).await;
            }
            let done = json!({ "type": "response.done", "response": { "status": "completed" } });
            Self::tell(&mut socket, done).await;
        })
    }

    fn quoted(prompt: &Value) -> String {
        let (_, quoted) = prompt.as_str().unwrap().split_once('"').unwrap();
        quoted.trim_end_matches('"').into()
    }

    async fn heard(socket: &mut axum::extract::ws::WebSocket) -> Value {
        let message = socket.recv().await.unwrap().unwrap();
        serde_json::from_slice(&message.into_data()).unwrap()
    }

    async fn tell(socket: &mut axum::extract::ws::WebSocket, message: Value) {
        // The server may hang up at any time.
        let _ = socket.send(message.to_string().into()).await;
    }
}

/// A meeting with a host, an agent that speaks over MCP, and a bot that hears it.
struct Table {
    server: Server,
    ada: Socket,
    ears: Socket,
    mcp: Mcp,
    agent: Value,
    seq: Value,
}

impl Table {
    async fn set(settings: &[(&str, &str)]) -> Self {
        let mut all = vec![
            // Nothing listens here, so no test ever calls the real API.
            ("OTM_SPEECH_URL", "ws://127.0.0.1:9"),
            ("OTM_TEXT_URL", "http://127.0.0.1:9"),
        ];
        all.extend(settings);
        let server = Server::start(&all).await;
        let room = server.create(json!({})).await;
        let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
        let (ada, _) = seated(&server, &room.id, host).await;
        let ears = json!({ "name": "Ears", "listen": true });
        let ears = server.bot(&room.id, ears).await;
        let mcp = Mcp::open(&server, MASTER).await;
        let arguments = json!({ "meeting_id": room.id, "name": "Claude" });
        let joined = mcp.call("join_meeting", arguments).await.unwrap();
        Self {
            server,
            ada,
            ears,
            mcp,
            agent: joined["agent_id"].clone(),
            seq: joined["seq"].clone(),
        }
    }

    async fn say(&self, text: &str) -> Result<Value, String> {
        let arguments = json!({ "agent_id": self.agent, "text": text });
        self.mcp.call("say", arguments).await
    }

    async fn listen(&mut self, seconds: u64) -> Vec<Value> {
        let arguments =
            json!({ "agent_id": self.agent, "after": self.seq, "wait_seconds": seconds });
        let heard = self.mcp.call("listen", arguments).await.unwrap();
        self.seq = heard["seq"].clone();
        heard["events"].as_array().unwrap().clone()
    }

    /// What became of the next text. Good news alone does not end a wait, so this asks often.
    async fn outcome(&mut self) -> Value {
        for _ in 0..20 {
            let mut events = self.listen(1).await.into_iter();
            if let Some(speech) = events.find(|e| e["type"] == "speech") {
                return speech;
            }
        }
        panic!("the agent never learned what became of its words");
    }

    async fn first_sound(&mut self) {
        while !matches!(self.ears.next().await, Message::Binary(_)) {}
    }
}

fn models(asked: &Asked) -> Vec<(String, String)> {
    std::mem::take(&mut asked.lock().unwrap())
}

fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |(model, key): &(&str, &str)| (model.to_string(), key.to_string());
    expected.iter().map(own).collect()
}

#[tokio::test]
async fn an_agent_goes_on_listening_while_it_speaks() {
    let (url, asked) = Voices::start(&[]).await;
    let settings = [("GEMINI_API_KEY", "a"), ("OTM_VOICE_URL", &url)];
    let mut table = Table::set(&settings).await;
    let begun = std::time::Instant::now();
    let first = table
        .say("This is the first thing that I want to say.")
        .await;
    let second = table.say("And this is the second one.").await;
    let returned = begun.elapsed();
    assert_eq!(first.unwrap()["say_id"], 1);
    assert_eq!(second.unwrap()["say_id"], 2);
    table.first_sound().await;
    let sounded = begun.elapsed();
    println!("say returned twice after {returned:?}, first sound after {sounded:?}");
    assert!(returned < Duration::from_secs(1), "{returned:?}");
    assert!(sounded < Duration::from_secs(2), "{sounded:?}");

    // Somebody writes meanwhile, and the agent gets it at once.
    table
        .ada
        .send(json!({ "type": "chat", "text": "Go on" }))
        .await;
    let events = table.listen(5).await;
    assert_eq!(events.last().unwrap()["text"], "Go on");
    assert!(begun.elapsed() < Duration::from_millis(2500));
    assert_eq!(models(&asked).len(), 1, "one after the other");

    for say_id in [1, 2] {
        let speech = table.outcome().await;
        assert_eq!(speech["say_id"], say_id);
        assert_eq!(speech["result"], "finished");
        assert_eq!(speech["route"], Value::Null, "the usual voice");
    }
    let spoken = Duration::from_millis((43 + 27) * 62);
    assert!(begun.elapsed() > spoken, "they do not overlap");

    // Answering and listening in one step.
    let arguments =
        json!({ "agent_id": table.agent, "after": table.seq, "wait_seconds": 1, "say": "Yes." });
    let heard = table.mcp.call("listen", arguments).await.unwrap();
    assert_eq!(heard["events"][0]["say_id"], 3);
    // What an agent still wants to say is said before it leaves.
    table.say("Goodbye everybody.").await.unwrap();
    let begun = std::time::Instant::now();
    let arguments = json!({ "agent_id": table.agent });
    table.mcp.call("leave_meeting", arguments).await.unwrap();
    assert!(begun.elapsed() > Duration::from_secs(1));
}

#[tokio::test]
async fn the_best_voice_speaks_with_every_key_before_the_next_one() {
    let (url, asked) = Voices::start(&[
        (LIVE, "a", Reads::Times(1)),
        (LIVE, "b", Reads::Times(0)),
        (FLASH, "a", Reads::Times(0)),
        (FLASH, "b", Reads::Times(1)),
        (LITE, "a", Reads::Times(0)),
        (LITE, "b", Reads::Times(0)),
    ])
    .await;
    let settings = [
        ("GEMINI_API_KEY", "a,b"),
        ("OPENAI_API_KEY", "c"),
        ("OTM_VOICE_URL", &url),
    ];
    let mut table = Table::set(&settings).await;
    let steps: [(Value, &[(&str, &str)]); 4] = [
        (Value::Null, &[(LIVE, "a")]),
        (
            json!(FLASH),
            &[(LIVE, "b"), (LIVE, "a"), (FLASH, "a"), (FLASH, "b")],
        ),
        (
            json!(REALTIME),
            &[(FLASH, "b"), (LITE, "a"), (LITE, "b"), (REALTIME, "c")],
        ),
        // Whatever is used up is not asked again.
        (json!(REALTIME), &[(REALTIME, "c")]),
    ];
    for (route, expected) in steps {
        let begun = std::time::Instant::now();
        table.say("Good morning.").await.unwrap();
        let speech = table.outcome().await;
        println!("{} spoke, done after {:?}", route, begun.elapsed());
        assert_eq!(speech["result"], "finished");
        assert_eq!(speech["route"], route);
        assert_eq!(models(&asked), pairs(expected));
    }
}

#[tokio::test]
async fn a_voice_that_answers_or_stays_silent_is_replaced() {
    let (url, asked) =
        Voices::start(&[(LIVE, "a", Reads::Wrong), (LIVE, "b", Reads::Silent)]).await;
    let settings = [("GEMINI_API_KEY", "a,b"), ("OTM_VOICE_URL", &url)];
    let mut table = Table::set(&settings).await;
    let begun = std::time::Instant::now();
    table
        .say("Can you tell me where the station is?")
        .await
        .unwrap();
    let speech = table.outcome().await;
    println!("two bad voices, done after {:?}", begun.elapsed());
    assert_eq!(speech["result"], "finished");
    assert_eq!(speech["route"], FLASH);
    let expected = pairs(&[(LIVE, "a"), (LIVE, "b"), (FLASH, "a")]);
    assert_eq!(models(&asked), expected);
}

#[tokio::test]
async fn what_cannot_be_spoken_is_written_once() {
    const SPENT: Reads = Reads::Times(0);
    let (url, asked) = Voices::start(&[
        (LIVE, "a", SPENT),
        (FLASH, "a", SPENT),
        (LITE, "a", SPENT),
        (REALTIME, "c", SPENT),
    ])
    .await;
    let settings = [
        ("GEMINI_API_KEY", "a"),
        ("OPENAI_API_KEY", "c"),
        ("OTM_VOICE_URL", &url),
    ];
    let mut with_keys = Table::set(&settings).await;
    let mut without = Table::set(&[]).await;
    for table in [&mut with_keys, &mut without] {
        table.say("The answer is four.").await.unwrap();
        // This wakes a waiting agent at once.
        let events = table.listen(10).await;
        let speech = events.iter().find(|e| e["type"] == "speech").unwrap();
        assert_eq!(speech["result"], "failed");
        let note = speech["note"].as_str().unwrap();
        assert!(note.contains("in the chat") && note.contains("do not say or send it again"));

        let second = table.say("And five.").await.unwrap();
        assert!(second["note"].as_str().unwrap().contains("chat"));
        table.outcome().await;
        table
            .ada
            .send(json!({ "type": "chat", "text": "over" }))
            .await;
        let mut texts = Vec::new();
        while texts.last().is_none_or(|t| t != "over") {
            let chat = table.ada.wait_for("chat").await;
            texts.push(chat["text"].as_str().unwrap().to_string());
        }
        assert_eq!(texts, ["The answer is four.", "And five.", "over"]);
    }
    assert_eq!(models(&asked).len(), 4, "nobody is asked again");

    // The chat has its limits as well, and then the agent must not believe that it was read.
    for n in 0..20 {
        without.say(&format!("Number {n}.")).await.unwrap();
    }
    sleep(Duration::from_millis(300)).await;
    let events = without.listen(1).await;
    let note = events.last().unwrap()["note"].as_str().unwrap();
    assert!(note.contains("nobody got this text"), "{note}");
}

#[tokio::test]
async fn a_silenced_agent_is_told_and_costs_nothing() {
    let (url, asked) = Voices::start(&[]).await;
    let settings = [("GEMINI_API_KEY", "a"), ("OTM_VOICE_URL", &url)];
    let mut table = Table::set(&settings).await;
    let text = "I will now read you a very long list of things that nobody asked for. ".repeat(4);
    table.say(&text).await.unwrap();
    table.say("And more.").await.unwrap();
    table.first_sound().await;
    sleep(Duration::from_secs(2)).await;
    // Ada came first, then the ears, then the agent.
    table
        .ada
        .send(json!({ "type": "stop", "id": 3, "what": "mic" }))
        .await;
    let events = [table.listen(2).await, table.listen(1).await].concat();
    let speech: Vec<_> = events.iter().filter(|e| e["type"] == "speech").collect();
    assert_eq!(speech.len(), 2, "{events:?}");
    assert_eq!(speech[0]["result"], "interrupted");
    let heard = speech[0]["heard"].as_str().unwrap();
    assert!(
        !heard.is_empty() && heard.len() < 80 && text.starts_with(heard),
        "{heard}"
    );
    assert_eq!(speech[1]["heard"], "");
    assert_eq!(models(&asked).len(), 1);

    let refused = table.say("Hello?").await.unwrap_err();
    assert!(refused.contains("host silenced you"), "{refused}");
    assert_eq!(models(&asked).len(), 0);
    let _ = &table.server;
}

#[tokio::test]
async fn agents_get_a_sentence_soon_after_the_last_word() {
    // The one says `Good morning` and the other `Good morning.`
    for (key, at_least, at_most) in [("good-test-key", 1300, 2100), (LEAVING, 650, 1400)] {
        let (url, _seen) = fake_gemini().await;
        let server = Server::start(&[
            ("GEMINI_API_KEY", key),
            ("OTM_SPEECH_URL", &url),
            ("OTM_TEXT_URL", "http://127.0.0.1:9"),
        ])
        .await;
        let room = server.create(json!({})).await;
        let hello = json!({ "name": "Bora", "lang": "tr", "captions": true });
        let _bora = seated(&server, &room.id, hello).await;
        let ears = json!({ "name": "Ears", "listen": true });
        let mut ears = server.bot(&room.id, ears).await;
        let speaker = json!({ "name": "Speaker", "language": "en" });
        let mut speaker = server.bot(&room.id, speaker).await;
        for frame in speech() {
            speaker.0.send(frame).await.unwrap();
        }
        let mut last_sound = std::time::Instant::now();
        let said = loop {
            match ears.next().await {
                Message::Binary(_) => last_sound = std::time::Instant::now(),
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(&text).unwrap();
                    if value["type"] == "said" {
                        break value;
                    }
                }
                _ => {}
            }
        };
        let after = last_sound.elapsed().as_millis();
        println!("{} came {after} ms after the last sound", said["text"]);
        assert!(said["text"].as_str().unwrap().starts_with("Good morning"));
        assert_eq!(said["continues"], Value::Null);
        assert!((at_least..at_most).contains(&after), "{after}");
    }
}

#[tokio::test]
async fn others_learn_once_that_a_connection_is_weak() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let guest = |name: &str| json!({ "name": name, "lang": "en" });
    let (mut ada, _) = seated(&server, &room.id, guest("Ada")).await;
    let (mut bora, bora_id) = seated(&server, &room.id, guest("Bora")).await;

    let weak = |on: bool| json!({ "type": "weak", "on": on });
    let from_bora = |m: &Value| m["type"] == "person" && m["id"] == bora_id;
    bora.send(weak(true)).await;
    ada.wait(|m| from_bora(m) && m["weak"] == true).await;
    bora.send(weak(true)).await;
    bora.send(weak(false)).await;
    // The next word about Bora is the change, not the repetition.
    assert_eq!(ada.wait(from_bora).await["weak"], false);
}

// ---- Strangers, and what goes wrong -----------------------------------------------------------

/// Behind a proxy that says where visitors come from
const PROXY: (&str, &str) = ("OTM_TRUST_PROXY", "true");

impl Server {
    /// Somebody at this address and in this country, who may be let in or not.
    async fn join_from(&self, room: &str, ip: &str, country: &str, hello: Value) -> Socket {
        let url = format!("ws://{}/api/rooms/{room}/ws", self.addr);
        let mut request = url.into_client_request().unwrap();
        let headers = request.headers_mut();
        headers.insert("x-forwarded-for", ip.parse().unwrap());
        headers.insert("cf-ipcountry", country.parse().unwrap());
        let mut socket = Socket(tokio_tungstenite::connect_async(request).await.unwrap().0);
        let mut hello = hello;
        hello["type"] = "join".into();
        socket.send(hello).await;
        socket
    }
}

impl Socket {
    /// `welcome`, `waiting`, or the reason why not
    async fn outcome(&mut self) -> String {
        let kinds = ["welcome", "waiting", "refused"];
        let first = self
            .wait(|m| kinds.contains(&m["type"].as_str().unwrap_or("")))
            .await;
        let what = first["reason"].as_str().or(first["type"].as_str());
        what.unwrap().to_string()
    }

    async fn closes(mut self) {
        let end = timeout(Duration::from_secs(5), async {
            while let Some(Ok(message)) = self.0.next().await {
                if message.is_close() {
                    break;
                }
            }
        });
        assert!(end.await.is_ok(), "the connection stayed open");
    }

    /// Everything that arrives until the server answers a ping
    async fn until_pong(&mut self) -> Vec<Value> {
        self.send(json!({ "type": "ping" })).await;
        let mut seen = Vec::new();
        loop {
            if let Message::Text(text) = self.next().await {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["type"] == "pong" {
                    return seen;
                }
                seen.push(value);
            }
        }
    }
}

fn guest(name: &str, lang: &str) -> Value {
    json!({ "name": name, "lang": lang })
}

#[tokio::test]
async fn an_ai_that_was_removed_or_blocked_hears_nothing_more() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    ada.send(json!({ "type": "agentKey" })).await;
    let key = ada.wait_for("agentKey").await["key"].clone();
    let key = key.as_str().unwrap();
    let bot = async |name: &str, key: &str| {
        let mut bot = server.socket("/api/bot").await;
        bot.send(json!({ "type": "join", "room": room.id, "name": name, "token": key }))
            .await;
        let id = bot.wait_for("joined").await["id"].clone();
        (bot, id)
    };
    let (mut first, first_id) = bot("First", key).await;
    let (mut second, second_id) = bot("Second", key).await;
    let (third, _) = bot("Third", key).await;
    let (mut trusted, _) = bot("Trusted", MASTER).await;

    let mcp = Mcp::open(&server, key).await;
    let arguments = json!({ "meeting_id": room.id, "name": "Scribe" });
    let joined = mcp.call("join_meeting", arguments).await.unwrap();
    let agent = &joined["agent_id"];
    let scribe = ada
        .wait(|m| m["type"] == "person" && m["name"] == "Scribe")
        .await;

    // It waits for the next words while the host removes it.
    let listen = |after: &Value| json!({ "agent_id": agent, "after": after, "wait_seconds": 8 });
    let waiting = mcp.call("listen", listen(&joined["seq"]));
    let remove = async {
        sleep(Duration::from_millis(300)).await;
        ada.send(json!({ "type": "remove", "id": scribe["id"] }))
            .await;
        ada.send(json!({ "type": "chat", "text": "secret one" }))
            .await;
    };
    let begun = std::time::Instant::now();
    let (heard, ()) = tokio::join!(waiting, remove);
    assert!(begun.elapsed() < Duration::from_secs(4), "it need not wait");
    assert!(!format!("{heard:?}").contains("secret"), "{heard:?}");
    let heard = mcp.call("listen", listen(&json!(0))).await.unwrap_err();
    assert!(heard.contains("no longer in this meeting"), "{heard}");
    let arguments = json!({ "agent_id": agent, "text": "I am back" });
    assert!(mcp.call("send_chat", arguments).await.is_err());

    // Removing a bot ends its connection, and the others stay.
    ada.send(json!({ "type": "remove", "id": first_id })).await;
    ada.send(json!({ "type": "chat", "text": "secret two" }))
        .await;
    let next = first
        .wait(|m| m["type"] == "error" || m["text"] == "secret two")
        .await;
    assert_eq!(next["error"], "removed");
    first.closes().await;
    second.wait(|m| m["text"] == "secret two").await;

    // Blocking one makes the keys useless, also for whoever came in with them before.
    ada.send(json!({ "type": "remove", "id": second_id, "block": true }))
        .await;
    ada.send(json!({ "type": "chat", "text": "secret three" }))
        .await;
    for mut bot in [second, third] {
        let next = bot
            .wait(|m| m["type"] == "error" || m["text"] == "secret three")
            .await;
        assert_eq!(next["error"], "blocked");
        bot.closes().await;
    }
    // The key of the server does not belong to this meeting.
    trusted.wait(|m| m["text"] == "secret three").await;
}

/// Gemini whose connections for one language break on command.
async fn breaking_gemini() -> (
    String,
    tokio::sync::broadcast::Sender<&'static str>,
    mpsc::UnboundedReceiver<Value>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let (cut, _) = tokio::sync::broadcast::channel(16);
    let (seen, seen_rx) = mpsc::unbounded_channel();
    let cuts = cut.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (mut cut, seen) = (cuts.subscribe(), seen.clone());
            tokio::spawn(async move {
                let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
                let mut lang = Value::Null;
                loop {
                    tokio::select! {
                        message = socket.next() => {
                            let Some(Ok(Message::Text(text))) = message else { break };
                            let value: Value = serde_json::from_str(&text).unwrap();
                            let config = &value["setup"]["generationConfig"]["translationConfig"];
                            let audio = value["realtimeInput"]["audio"]["data"].as_str();
                            let audio = audio.or(value["audio"].as_str());
                            let reply = if config.is_object() {
                                lang = config["targetLanguageCode"].clone();
                                json!({ "setupComplete": {} })
                            } else if value["type"] == "session.update" {
                                json!({ "type": "session.updated" })
                            } else {
                                let length = audio.map_or(0, |a| a.len() / 4 * 3);
                                let _ = seen.send(json!({ "lang": lang, "bytes": length }));
                                continue;
                            };
                            socket.send(Message::text(reply.to_string())).await.unwrap();
                        }
                        who = cut.recv() => if lang == who.unwrap() { break },
                    }
                }
            });
        }
    });
    (url, cut, seen_rx)
}

async fn talk(speaker: &mut Socket) {
    for frame in speech() {
        speaker.0.send(frame).await.unwrap();
    }
}

fn interpreter(state: &'static str) -> impl Fn(&Value) -> bool {
    move |m| m["type"] == "interpreter" && m["state"] == state
}

#[tokio::test]
async fn an_interpreter_comes_back_after_every_key_had_trouble() {
    let (url, cut, _seen) = breaking_gemini().await;
    let server = Server::start(&[
        ("GEMINI_API_KEY", "key-one,key-two"),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
    ])
    .await;
    let room = server.create(json!({})).await;
    let (mut es, _) = seated(&server, &room.id, guest("Es", "es")).await;
    let (mut tr, _) = seated(&server, &room.id, guest("Tr", "tr")).await;
    let speaker = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&room.id, speaker).await;
    talk(&mut speaker).await;
    es.wait(interpreter("live")).await;
    tr.wait(interpreter("live")).await;
    // In a pause, first the one key breaks and then the other.
    sleep(Duration::from_millis(3200)).await;
    for lang in ["es", "tr"] {
        cut.send(lang).unwrap();
        sleep(Duration::from_millis(200)).await;
    }
    talk(&mut speaker).await;
    let state = es
        .wait(|m| m["type"] == "interpreter" && m["state"] != "live" && m["state"] != "connecting")
        .await;
    assert_eq!(state["state"], "failed");
    sleep(Duration::from_secs(4)).await;
    talk(&mut speaker).await;
    es.wait(interpreter("live")).await;
    tr.wait(interpreter("live")).await;
}

/// A text model that counts how often it is asked, and keeps the last request.
async fn counting_text() -> (String, Asked) {
    use axum::{Json, Router, http::HeaderMap, routing::post};
    let asked = Asked::default();
    let count = asked.clone();
    let answer = move |headers: HeaderMap, body: String| {
        let key = headers.get("x-goog-api-key");
        let key = key.map_or("", |k| k.to_str().unwrap()).to_string();
        count.lock().unwrap().push((key, body));
        async {
            let gemini = json!([{ "type": "model_output", "content": [{ "type": "text", "text": "Hello" }] }]);
            let openai = json!([{ "message": { "content": "Hello" } }]);
            Json(json!({ "choices": openai, "steps": gemini }))
        }
    };
    let app = Router::new()
        .route("/chat/completions", post(answer.clone()))
        .route("/v1beta/interactions", post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    (url, asked)
}

#[tokio::test]
async fn one_visitor_cannot_use_up_the_text_model() {
    let (url, asked) = counting_text().await;
    let server = Server::start(&[("OTM_TEXT_URL", &url), PROXY]).await;
    let languages = [
        "en", "tr", "es", "de", "fr", "it", "pt-BR", "ru", "ja", "ko", "ar", "hi", "nl", "pl",
        "sv", "uk", "cs", "ro", "el", "da",
    ];
    let mut most = 0;
    // A second meeting does not help.
    for _ in 0..2 {
        let room = server.create(json!({})).await;
        let mut tabs = Vec::new();
        for lang in languages {
            let hello = guest(lang, lang);
            let mut tab = server
                .join_from(&room.id, "198.51.100.1", "TR", hello)
                .await;
            assert_eq!(tab.outcome().await, "welcome");
            tabs.push(tab);
        }
        for tab in &mut tabs {
            for n in 0..10 {
                tab.send(json!({ "type": "chat", "text": format!("Number {n}") }))
                    .await;
            }
        }
        // Everything arrives, also what nobody translated.
        for _ in 0..200 {
            tabs[0]
                .wait(|m| m["type"] == "chat" && m["translations"] == json!({}))
                .await;
        }
        sleep(Duration::from_secs(1)).await;
        most = asked.lock().unwrap().len();
        // What is left fills up again slowly.
        assert!((200..400).contains(&most), "{most}");
    }

    // Somebody else notices nothing. Each language is asked for once, however many read it.
    let room = server.create(json!({})).await;
    let mut people = Vec::new();
    for lang in ["en", "tr", "tr", "de"] {
        let hello = guest(lang, lang);
        let mut person = server.join_from(&room.id, "203.0.113.9", "TR", hello).await;
        assert_eq!(person.outcome().await, "welcome");
        people.push(person);
    }
    people[0]
        .send(json!({ "type": "chat", "text": "Good morning" }))
        .await;
    people[1]
        .wait(|m| m["translations"].as_object().is_some_and(|t| t.len() == 2))
        .await;
    sleep(Duration::from_millis(300)).await;
    assert_eq!(asked.lock().unwrap().len(), most + 2);
}

#[tokio::test]
async fn notes_have_their_limits() {
    let (url, asked) = counting_text().await;
    let server = Server::start(&[("OTM_TEXT_URL", &url)]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, guest("Ada", "en")).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "en")).await;
    for person in [&mut ada, &mut bora] {
        for n in 0..20 {
            let text = format!("{n:04}{}", "x".repeat(3990));
            person.send(json!({ "type": "chat", "text": text })).await;
        }
        person.until_pong().await;
    }
    ada.send(json!({ "type": "notes" })).await;
    assert_eq!(ada.wait_for("notes").await["text"], "Hello");
    let (_, body) = asked.lock().unwrap().last().unwrap().clone();
    assert!(body.len() < 70_000, "{}", body.len());
    assert!(body.contains("0019xxx"), "the newest words count");
    assert!(body.find("0018xxx") < body.find("0019xxx"), "in order");
    bora.send(json!({ "type": "notes" })).await;
    assert_eq!(bora.wait_for("notes").await["error"], "busy");
}

#[tokio::test]
async fn a_flood_ends_only_the_connection_it_comes_from() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    let (mut eve, _) = seated(&server, &room.id, guest("Eve", "en")).await;

    // Somebody who taps too often is not thrown out. The others just see less of it.
    for _ in 0..60 {
        eve.send(json!({ "type": "react", "emoji": "x" })).await;
        eve.send(json!({ "type": "hand", "up": true })).await;
    }
    let echo = eve.until_pong().await;
    let reactions = echo.iter().filter(|m| m["type"] == "reaction").count();
    assert!((5..40).contains(&reactions), "{reactions}");
    let raised = echo.iter().filter(|m| m["hand"] == true).count();
    assert!((5..40).contains(&raised), "{raised}");

    let (mut tx, rx) = eve.0.split();
    let end = tokio::spawn(rx.for_each(|_| async {}));
    for _ in 0..300_000 {
        let flood = Message::text(r#"{"type":"captions","on":true}"#);
        if tx.feed(flood).await.is_err() {
            break;
        }
    }
    let _ = tx.flush().await;
    let end = timeout(Duration::from_secs(5), end).await;
    assert!(end.is_ok(), "the flood goes on");
    ada.until_pong().await;
}

#[tokio::test]
async fn a_large_meeting_may_arrive_all_at_once() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, guest("Ada", "en")).await;
    // About what a browser sends while a full meeting settles.
    for n in 0..30 {
        let candidate = format!("candidate:{n} 1 udp 1 203.0.113.9 {} typ host", 4000 + n);
        ada.send(json!({ "type": "candidate", "candidate": candidate }))
            .await;
        let want: Vec<_> = (0..50).map(|id| json!([id, "low"])).collect();
        ada.send(json!({ "type": "view", "want": want })).await;
        ada.send(shows(n % 2 == 0, false)).await;
    }
    let sdp = "v=0\r\n".repeat(20_000);
    ada.send(json!({ "type": "answer", "sdp": sdp })).await;
    ada.until_pong().await;
}

#[tokio::test]
async fn one_ipv6_network_counts_as_one_visitor() {
    let server = Server::start(&[PROXY]).await;
    let create = async |ip: &str, key: &str| {
        let request = http().post(server.url("/api/rooms")).bearer_auth(key);
        let request = request.header("x-forwarded-for", ip).json(&json!({}));
        request.send().await.unwrap().status()
    };
    for n in 0..30 {
        let ip = format!("2001:db8:1:1:{n}::1");
        assert_eq!(create(&ip, "").await, StatusCode::CREATED);
    }
    let too_many = StatusCode::TOO_MANY_REQUESTS;
    assert_eq!(create("2001:db8:1:1:ffff::9", "").await, too_many);
    assert_eq!(create("2001:db8:1:2::1", "").await, StatusCode::CREATED);
}

#[tokio::test]
async fn words_from_such_a_country_never_reach_a_free_key_later() {
    let (url, asked) = counting_text().await;
    let server = Server::start(&[
        ("OTM_TEXT", "gemini"),
        ("OTM_TEXT_URL", &url),
        ("OTM_TEXT_KEY", "free-test-key"),
        ("OTM_PAID_ONLY_IN", "EEA"),
        PROXY,
    ])
    .await;
    let room = server.create(json!({})).await;
    let arrive = async |country: &str| {
        let hello = guest(country, "tr");
        let mut person = server
            .join_from(&room.id, "203.0.113.1", country, hello)
            .await;
        assert_eq!(person.outcome().await, "welcome");
        person
    };
    let mut bora = arrive("TR").await;
    let mut hans = arrive("DE").await;
    hans.send(json!({ "type": "chat", "text": "private words" }))
        .await;
    bora.wait_for("chat").await;
    hans.send(json!({ "type": "leave" })).await;
    bora.wait_for("left").await;
    bora.send(json!({ "type": "notes" })).await;
    assert_eq!(bora.wait_for("notes").await["error"], "failed");
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn hosts_get_into_a_full_meeting_past_everybody_at_the_door() {
    let server = Server::start(&[("OTM_MAX_PARTICIPANTS", "2"), PROXY]).await;
    let room = server.create(json!({ "lobby": true })).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut door = Vec::new();
    for n in 0..20 {
        let hello = guest(&format!("Guest {n}"), "en");
        let mut knock = server
            .join_from(&room.id, "198.51.100.1", "TR", hello)
            .await;
        assert_eq!(knock.outcome().await, "waiting");
        door.push(knock);
    }
    // One visitor does not fill the door.
    let hello = || guest("Bora", "en");
    let mut more = server
        .join_from(&room.id, "198.51.100.1", "TR", hello())
        .await;
    assert_eq!(more.outcome().await, "full");
    let mut bora = server
        .join_from(&room.id, "203.0.113.9", "TR", hello())
        .await;
    assert_eq!(bora.outcome().await, "waiting");

    let mut ada = server.join(&room.id, host.clone()).await;
    let welcome = ada.wait_for("welcome").await;
    let admit = |n: usize| {
        let id = &welcome["knocking"][n]["id"];
        json!({ "type": "admit", "id": id, "ok": true })
    };
    ada.send(admit(0)).await;
    door[0].wait_for("welcome").await;
    // Two people are in the meeting now, and that is all it holds.
    let mut late = server.join_from(&room.id, "192.0.2.7", "TR", hello()).await;
    assert_eq!(late.outcome().await, "full");
    ada.send(admit(1)).await;
    assert_eq!(door[1].wait_for("refused").await["reason"], "full");
    // Except for a host who lost the connection and comes back with another browser.
    seated(&server, &room.id, host).await;
}

#[tokio::test]
async fn wrong_passwords_lock_out_only_who_guesses() {
    let server = Server::start(&[PROXY]).await;
    let room = server.create(json!({ "password": "right" })).await;
    let attempt = async |ip: &str, password: &str| {
        let hello = json!({ "name": "Eve", "lang": "en", "password": password });
        let mut eve = server.join_from(&room.id, ip, "TR", hello).await;
        eve.outcome().await
    };
    for n in 0..20 {
        let ip = format!("2001:db8:1:1::{n}");
        assert_eq!(attempt(&ip, "wrong").await, "password");
    }
    assert_eq!(attempt("2001:db8:1:1::99", "right").await, "tooManyTries");
    assert_eq!(attempt("203.0.113.9", "right").await, "welcome");
}

#[tokio::test]
async fn a_pause_is_not_lost_while_the_interpreter_connects() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let server = Server::start(&[("OTM_SPEECH", "bridge"), ("OTM_SPEECH_URL", &url)]).await;
    let (_bora, _speaker) = listen_from(&server, "TR").await;
    let (stream, _) = listener.accept().await.unwrap();
    let mut provider = tokio_tungstenite::accept_async(stream).await.unwrap();
    // By then the speaker has been silent for long enough.
    sleep(Duration::from_millis(3500)).await;
    let ready = json!({ "type": "ready" }).to_string();
    provider.send(Message::text(ready)).await.unwrap();
    let mut audio = 0;
    let pause = timeout(Duration::from_secs(2), async {
        while let Some(Ok(message)) = provider.next().await {
            match message {
                Message::Binary(data) => audio += data.len(),
                Message::Text(text) if text.contains("pause") => return audio,
                _ => {}
            }
        }
        0
    });
    let before = pause.await.expect("no pause came");
    assert!(before > 10_000, "all words come first: {before}");
}

#[tokio::test]
async fn new_keys_do_not_garble_who_speaks() {
    let (url, _cut, mut seen) = breaking_gemini().await;
    let settings = [
        ("OPENAI_API_KEY", "openai-test-key"),
        ("OTM_ADMIN_KEY", "test-admin-key"),
        ("OTM_SPEECH_URL", url.as_str()),
        ("OTM_TEXT", "none"),
    ];
    let server = Server::start(&settings).await;
    let room = server.create(json!({})).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "tr")).await;
    let ears = json!({ "name": "Ears", "listen": true });
    let mut ears = server.bot(&room.id, ears).await;
    let speaker = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&room.id, speaker).await;
    talk(&mut speaker).await;
    bora.wait(interpreter("live")).await;
    sleep(Duration::from_secs(4)).await;
    while seen.try_recv().is_ok() {}
    let add = http()
        .post(server.url("/api/admin/keys"))
        .bearer_auth("test-admin-key")
        .json(&json!({ "key": "gemini-test-key" }));
    assert_eq!(add.send().await.unwrap().status(), StatusCode::NO_CONTENT);

    // OpenAI takes 24 kHz and Gemini 16 kHz.
    while timeout(Duration::from_millis(200), ears.0.next())
        .await
        .is_ok()
    {}
    talk(&mut speaker).await;
    let mut bytes = 0;
    while let Ok(Some(audio)) = timeout(Duration::from_secs(4), seen.recv()).await {
        assert_eq!(audio["lang"], "tr", "Gemini has it");
        bytes += audio["bytes"].as_u64().unwrap();
    }
    assert!((14_000..20_000).contains(&bytes), "{bytes}");
    // Bots were told one rate when they came, so that one stays.
    let mut heard = 0;
    while let Ok(Some(Ok(message))) = timeout(Duration::from_millis(300), ears.0.next()).await {
        if let Message::Binary(data) = message {
            heard += data.len() - 4;
        }
    }
    assert!((22_000..28_000).contains(&heard), "{heard}");
}

#[tokio::test]
async fn whoever_comes_later_learns_who_is_interpreted() {
    let (url, _seen) = fake_gemini().await;
    let server = Server::start(&[
        ("GEMINI_API_KEY", "gemini-test-key"),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
    ])
    .await;
    let room = server.create(json!({})).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "tr")).await;
    let speaker = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&room.id, speaker).await;
    talk(&mut speaker).await;
    bora.wait(interpreter("live")).await;

    let (mut can, _) = seated(&server, &room.id, guest("Can", "tr")).await;
    let state = can.wait_for("interpreter").await;
    assert_eq!(state["state"], "live");
    assert_eq!(state["speaker"], 2);
    let (mut dora, _) = seated(&server, &room.id, guest("Dora", "en")).await;
    let speaks = |lang: &str| json!({ "type": "language", "lang": lang, "interpret": true });
    dora.send(speaks("tr")).await;
    assert_eq!(dora.wait_for("interpreter").await["state"], "live");
}

#[tokio::test]
async fn a_page_that_closes_holds_its_seat_for_a_short_while() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let (mut ada, _) = seated(&server, &room.id, host).await;
    let mut bora = server.join(&room.id, guest("Bora", "en")).await;
    let welcome = bora.wait_for("welcome").await;
    let id = &welcome["id"];
    let away = |on: bool| {
        let id = id.clone();
        move |m: &Value| m["type"] == "person" && m["id"] == id && m["away"] == on
    };
    bora.send(json!({ "type": "away" })).await;
    ada.wait(away(true)).await;
    // The old page has nothing to say any more.
    let _ = bora.0.send(Message::text(r#"{"type":"leave"}"#)).await;
    bora.closes().await;

    let mut hello = guest("Bora", "en");
    hello["resume"] = welcome["resume"].clone();
    let mut again = server.join(&room.id, hello).await;
    assert_eq!(again.wait_for("welcome").await["id"], *id);
    ada.wait(away(false)).await;

    again.send(json!({ "type": "away" })).await;
    ada.wait(away(true)).await;
    drop(again);
    let begun = std::time::Instant::now();
    sleep(Duration::from_secs(8)).await;
    for message in ada.until_pong().await {
        assert_ne!(message["type"], "left", "too soon for a slow page");
    }
    ada.wait(|m| m["type"] == "left" && m["id"] == *id).await;
    assert!(begun.elapsed() < Duration::from_secs(13));
}

#[tokio::test]
async fn only_pages_that_exist_are_found() {
    let server = Server::start(&[]).await;
    let page = async |path: &str| {
        let page = http().get(server.url(path)).send().await.unwrap();
        let hidden = page.headers().get("x-robots-tag").cloned();
        let hidden = hidden.is_some_and(|v| v == "noindex");
        let status = page.status().as_u16();
        let html = page.text().await.unwrap().contains("<html");
        (status, html, hidden)
    };
    assert_eq!(page("/").await, (200, true, false));
    assert_eq!(page("/?lang=tr").await, (200, true, false));
    assert_eq!(page("/r/abc-defg-hij").await, (200, true, true));
    assert_eq!(page("/r/ABC-defg-hij/?embed=1").await, (200, true, true));
    assert_eq!(page("/favicon.svg").await, (200, false, false));
    // People who mistyped an address still get a page that says so.
    for missing in ["/r/", "/r/abc", "/r/abc-defg-hij/more", "/wp-login.php"] {
        let (status, html, _) = page(missing).await;
        assert_eq!((status, html), (404, true), "{missing}");
    }
    assert_eq!(page("/assets/gone.js").await, (404, false, false));
}

#[tokio::test]
async fn pages_introduce_themselves_to_who_does_not_run_them() {
    let server = Server::start(&[("OTM_TRUST_PROXY", "true")]).await;
    let text = async |path: &str| {
        let request = http()
            .get(server.url(path))
            .header("host", "meet.example.com");
        let request = request.header("x-forwarded-proto", "https");
        request.send().await.unwrap().text().await.unwrap()
    };
    let start = text("/").await;
    assert!(
        start.contains(r#"content="https://meet.example.com/social.jpg""#),
        "{start}"
    );
    assert!(start.contains("application/ld+json") && start.contains("<noscript>"));
    // Whoever sees a link in a chat learns no more than that it is a meeting.
    let room = text("/r/abc-defg-hij").await;
    assert!(room.contains("Join the meeting") && !room.contains("ld+json"));
    assert!(
        text("/robots.txt")
            .await
            .contains("Sitemap: https://meet.example.com/sitemap.xml")
    );
    assert!(
        text("/sitemap.xml")
            .await
            .contains("<loc>https://meet.example.com/</loc>")
    );
    let llms = text("/llms.txt").await;
    assert!(
        llms.starts_with("# Open Translate Meet\n")
            && llms.contains("https://meet.example.com/mcp")
    );
}

#[tokio::test]
async fn rooms_for_later_are_made_with_a_key() {
    let create = async |server: &Server, options: Value, key: Option<&str>| {
        let mut request = http().post(server.url("/api/rooms")).json(&options);
        if let Some(key) = key {
            request = request.bearer_auth(key);
        }
        let room: Value = request.send().await.unwrap().json().await.unwrap();
        room["id"].as_str().map(String::from)
    };
    // What the server remembers about each of them, once it says so about the last one
    let lasts = async |server: &Server, rooms: &[&String], expected: &[bool]| {
        let mut found = Vec::new();
        for _ in 0..100 {
            let file = std::fs::read_to_string(server.data.join("rooms.json"));
            let file: Value = serde_json::from_str(&file.unwrap_or_default()).unwrap_or_default();
            let all = file.as_array().cloned().unwrap_or_default();
            let of = |id: &&String| all.iter().find(|r| r["id"] == **id)?["lasts"].as_bool();
            found = rooms.iter().map(of).collect();
            if found.iter().flatten().eq(expected) {
                return;
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("{found:?}");
    };

    let open = Server::start(&[]).await;
    let empty = create(&open, json!({}), None).await.unwrap();
    let wrong = create(&open, json!({}), Some("wrong")).await.unwrap();
    let used = create(&open, json!({}), None).await.unwrap();
    let later = create(&open, json!({}), Some(MASTER)).await.unwrap();
    let (_ada, _) = seated(&open, &used, guest("Ada", "en")).await;
    let rooms = [&empty, &wrong, &used, &later];
    lasts(&open, &rooms, &[false, false, true, true]).await;

    let closed = Server::start(&[("OTM_CREATE_KEY", "passphrase")]).await;
    assert_eq!(create(&closed, json!({}), None).await, None);
    let passphrase = json!({ "createKey": "passphrase" });
    let guest = create(&closed, passphrase, None).await.unwrap();
    let backend = create(&closed, json!({}), Some(MASTER)).await.unwrap();
    lasts(&closed, &[&guest, &backend], &[true, true]).await;
}

/// What the next new connection tells the model about words, if it says anything
async fn instructions(seen: &mut mpsc::UnboundedReceiver<Value>) -> String {
    loop {
        let message = timeout(Duration::from_secs(10), seen.recv()).await;
        let message = message.expect("no new connection").unwrap();
        if let Some(setup) = message.get("setup") {
            let text = setup["systemInstruction"]["parts"][0]["text"].as_str();
            return text.unwrap_or_default().to_string();
        }
    }
}

#[tokio::test]
async fn names_and_terms_reach_the_interpreter() {
    let (url, mut seen) = fake_gemini().await;
    let server = Server::start(&[
        ("GEMINI_API_KEY", "gemini-test-key"),
        ("OTM_SPEECH_URL", &url),
        ("OTM_TEXT_URL", "http://127.0.0.1:9"),
        ("OTM_GLOSSARY", "Acme Cloud, Webioo = not this"),
    ])
    .await;
    let terms = "Webioo\npipeline = es: canalización\npipeline = tr: dağıtım hattı";
    let room = server.create(json!({ "glossary": terms })).await;
    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut ada = server.join(&room.id, hello).await;
    assert_eq!(ada.wait_for("welcome").await["glossary"], terms);
    let mut bora = server.join(&room.id, guest("Bora", "tr")).await;
    assert_eq!(bora.wait_for("welcome").await["glossary"], "");
    let speaker = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&room.id, speaker).await;
    talk(&mut speaker).await;
    bora.wait(interpreter("live")).await;
    let told = instructions(&mut seen).await;
    for word in ["Webioo", "Acme Cloud", "dağıtım hattı", "Bora", "Speaker"] {
        assert!(told.contains(&format!("\"{word}\"")), "{word} in {told}");
    }
    for word in ["canalización", "not this"] {
        assert!(!told.contains(word), "{word} in {told}");
    }

    // Guests cannot change it, and who comes and goes interrupts nobody.
    bora.send(json!({ "type": "glossary", "text": "nonsense" }))
        .await;
    bora.until_pong().await;
    let (_cem, _) = seated(&server, &room.id, guest("Cem", "tr")).await;
    // A pause is over after 2.5 seconds, and the last words get 4 more.
    sleep(Duration::from_millis(7500)).await;
    talk(&mut speaker).await;
    sleep(Duration::from_millis(500)).await;
    assert!(seen.try_recv().is_err(), "the same interpreter goes on");

    // A change comes with the next sentence.
    ada.send(json!({ "type": "glossary", "text": " str0m \n\n" }))
        .await;
    assert_eq!(ada.wait_for("glossary").await["text"], "str0m");
    sleep(Duration::from_millis(1000)).await;
    assert!(seen.try_recv().is_err(), "the sentence is finished first");
    sleep(Duration::from_millis(6500)).await;
    talk(&mut speaker).await;
    let told = instructions(&mut seen).await;
    for word in ["str0m", "Acme Cloud", "Cem", "not this"] {
        assert!(told.contains(&format!("\"{word}\"")), "{word} in {told}");
    }
    assert!(!told.contains("dağıtım"), "{told}");
    let heard = bora.until_pong().await;
    assert!(heard.iter().all(|m| m["type"] != "glossary"), "only hosts");
}

#[tokio::test]
async fn names_and_terms_stay_with_the_room() {
    let server = Server::start(&[]).await;
    let long = vec!["term"; 101].join("s\n");
    let (right, wrong) = (
        "Öcel\nstr0m = str zero m",
        json!({ "glossary": "x".repeat(201) }),
    );
    for (body, expected) in [
        (&wrong, StatusCode::BAD_REQUEST),
        (&json!({ "glossary": long }), StatusCode::CREATED),
    ] {
        let request = http().post(server.url("/api/rooms")).json(body);
        assert_eq!(request.send().await.unwrap().status(), expected);
    }
    let mcp = Mcp::open(&server, MASTER).await;
    assert!(mcp.call("create_meeting", wrong).await.is_err());
    let made = mcp.call("create_meeting", json!({ "glossary": right }));
    let made = made.await.unwrap();
    let id = made["meeting_id"].as_str().unwrap();
    let path = made["host_path"].as_str().unwrap();
    let key = path.split_once("#host=").unwrap().1;
    let host = json!({ "name": "Ada", "lang": "en", "hostKey": key });

    let mut ada = server.join(id, host.clone()).await;
    assert_eq!(ada.wait_for("welcome").await["glossary"], right);
    // A co-host gets it as well, and can change it.
    let (mut bora, number) = seated(&server, id, guest("Bora", "tr")).await;
    ada.send(json!({ "type": "promote", "id": number, "on": true }))
        .await;
    assert_eq!(bora.wait_for("glossary").await["text"], right);
    bora.send(json!({ "type": "glossary", "text": "Webioo" }))
        .await;
    assert_eq!(ada.wait_for("glossary").await["text"], "Webioo");

    sleep(Duration::from_millis(1500)).await;
    let data = server.data.to_str().unwrap();
    let again = Server::start(&[("OTM_DATA_DIR", data)]).await;
    let mut ada = again.join(id, host).await;
    assert_eq!(ada.wait_for("welcome").await["glossary"], "Webioo");
}

#[tokio::test]
async fn names_and_terms_reach_chat_notes_and_other_providers() {
    let (url, asked) = counting_text().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let speech = format!("ws://{}", listener.local_addr().unwrap());
    let file = std::env::temp_dir().join(format!("otm-terms-{}.txt", free_port()));
    std::fs::write(&file, "\u{feff}str0m\r\nsprint = tr: koşu, hızlı\r\n").unwrap();
    let server = Server::start(&[
        ("OTM_TEXT_URL", &url),
        ("OTM_SPEECH", "bridge"),
        ("OTM_SPEECH_URL", &speech),
        ("OTM_GLOSSARY_FILE", file.to_str().unwrap()),
    ])
    .await;
    std::fs::remove_file(&file).unwrap();
    let room = server.create(json!({ "glossary": "Webioo" })).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "tr")).await;
    let (mut ada, _) = seated(&server, &room.id, guest("Ada", "en")).await;
    ada.send(json!({ "type": "chat", "text": "The SPRINT of Ada begins" }))
        .await;
    bora.wait(|m| m["translations"]["tr"] == "Hello").await;
    // Each word costs, so a message only takes along what is in it.
    let system = |body: &str| -> String {
        let body: Value = serde_json::from_str(body).unwrap();
        body["messages"][0]["content"].as_str().unwrap().into()
    };
    let told = system(&asked.lock().unwrap().last().unwrap().1);
    assert!(told.contains("\"sprint\"") && told.contains("\"koşu, hızlı\""));
    assert!(told.contains("\"Ada\"") && !told.contains("\"Bora\""));
    assert!(!told.contains("Webioo") && !told.contains("str0m"));

    bora.send(json!({ "type": "notes" })).await;
    assert_eq!(bora.wait_for("notes").await["text"], "Hello");
    let told = system(&asked.lock().unwrap().last().unwrap().1);
    for word in ["Webioo", "str0m", "sprint", "koşu, hızlı", "Bora"] {
        assert!(told.contains(&format!("\"{word}\"")), "{word} in {told}");
    }

    let speaker = json!({ "name": "Speaker", "language": "en" });
    let mut speaker = server.bot(&room.id, speaker).await;
    talk(&mut speaker).await;
    let (stream, _) = listener.accept().await.unwrap();
    let mut adapter = tokio_tungstenite::accept_async(stream).await.unwrap();
    let start = adapter.next().await.unwrap().unwrap();
    let start: Value = serde_json::from_str(start.to_text().unwrap()).unwrap();
    assert_eq!(start["target"], "tr");
    let terms = json!([
        { "term": "Webioo" },
        { "term": "str0m" },
        { "term": "sprint", "translation": "koşu, hızlı" }
    ]);
    assert_eq!(start["glossary"], terms);
    assert_eq!(start["names"], json!(["Bora", "Ada", "Speaker"]));
}
