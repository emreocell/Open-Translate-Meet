//! A tiny protocol for connecting any other model. See docs/PROVIDERS.md.
//!
//! Text frames carry JSON, binary frames carry 16-bit little-endian mono PCM:
//! 16 kHz towards the adapter, 24 kHz back.

use http::Request;
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

use super::{Dialect, Event, Reply, Target, parse, request_with_auth};
use crate::audio::{pcm_from_bytes, pcm_to_bytes};
use crate::glossary::Hints;

pub struct Bridge {
    pub url: String,
    pub key: Option<String>,
}

impl Dialect for Bridge {
    fn request(&self, _: &Target) -> anyhow::Result<Request<()>> {
        request_with_auth(&self.url, self.key.as_deref())
    }

    fn hello(&self, target: &Target, hints: &Hints) -> Vec<Message> {
        let target = match target {
            Target::Lang(lang) => json!(lang),
            Target::Transcript => json!(null),
        };
        let mut start = hints.fields();
        start["type"] = json!("start");
        start["target"] = target;
        start["input_rate"] = json!(16000);
        start["output_rate"] = json!(24000);
        vec![super::json(start)]
    }

    fn waits_for_ready(&self) -> bool {
        true
    }

    fn audio(&self, pcm: &[i16]) -> Message {
        Message::binary(pcm_to_bytes(pcm))
    }

    fn pause(&self) -> Vec<Message> {
        vec![super::json(json!({ "type": "pause" }))]
    }

    fn decode(&self, message: &Message) -> Vec<Reply> {
        if let Message::Binary(data) = message {
            return vec![Reply::Event(Event::Audio(pcm_from_bytes(data)))];
        }
        let Some(value) = parse(message) else {
            return vec![];
        };
        let text = || value["text"].as_str().unwrap_or_default().to_string();
        vec![match value["type"].as_str().unwrap_or_default() {
            "ready" => Reply::Ready,
            "source" => Reply::Event(Event::Source {
                text: text(),
                lang: value["lang"].as_str().map(String::from),
            }),
            "translation" => Reply::Event(Event::Translation { text: text() }),
            "error" => Reply::Error(text()),
            _ => return vec![],
        }]
    }
}
