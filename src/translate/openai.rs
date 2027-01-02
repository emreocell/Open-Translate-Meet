//! OpenAI Realtime Translation.
//! https://developers.openai.com/api/docs/guides/realtime-translation

use std::time::Duration;

use http::Request;
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

use super::{Dialect, Event, Reply, Target, decode_pcm, encode_pcm, parse, request_with_auth};
use crate::glossary::Hints;

const HOST: &str = "wss://api.openai.com";
const MODEL: &str = "gpt-realtime-translate";
const TRANSCRIBE: &str = "gpt-realtime-whisper";

pub struct OpenAi {
    base: String,
    key: String,
    model: String,
}

impl OpenAi {
    pub fn new(url: Option<String>, model: Option<String>, key: String) -> Self {
        Self {
            base: url.unwrap_or_else(|| HOST.into()),
            key,
            model: model.unwrap_or_else(|| MODEL.into()),
        }
    }
}

impl Dialect for OpenAi {
    fn rate(&self) -> u32 {
        24_000
    }

    fn chunk(&self) -> Duration {
        Duration::from_millis(200)
    }

    /// The translation endpoint has no mode without a target language.
    fn transcribes(&self) -> bool {
        false
    }

    fn request(&self, _: &Target) -> anyhow::Result<Request<()>> {
        let base = self.base.trim_end_matches('/');
        let url = format!("{base}/v1/realtime/translations?model={}", self.model);
        request_with_auth(&url, Some(&self.key))
    }

    /// The translation endpoint documents no instructions, so the glossary cannot go along.
    fn hello(&self, target: &Target, _: &Hints) -> Vec<Message> {
        let Target::Lang(lang) = target else {
            return vec![];
        };
        // The endpoint takes plain language codes.
        let lang = lang.split('-').next().unwrap_or(lang);
        vec![super::json(
            json!({ "type": "session.update", "session": { "audio": {
            "input": { "transcription": { "model": TRANSCRIBE } },
            "output": { "language": lang }
        } } }),
        )]
    }

    fn waits_for_ready(&self) -> bool {
        true
    }

    fn audio(&self, pcm: &[i16]) -> Message {
        super::json(
            json!({ "type": "session.input_audio_buffer.append", "audio": encode_pcm(pcm) }),
        )
    }

    /// There is no pause message. A second of silence makes the model finish the sentence.
    fn pause(&self) -> Vec<Message> {
        (0..5).map(|_| self.audio(&[0; 4800])).collect()
    }

    fn decode(&self, message: &Message) -> Vec<Reply> {
        let Some(value) = parse(message) else {
            return vec![];
        };
        let delta = || value["delta"].as_str().unwrap_or_default().to_string();
        let reply = match value["type"].as_str().unwrap_or_default() {
            "session.updated" => Reply::Ready,
            "session.output_audio.delta" => match decode_pcm(&delta()) {
                Some(event) => Reply::Event(event),
                None => return vec![],
            },
            "session.output_transcript.delta" => Reply::Event(Event::Translation { text: delta() }),
            "session.input_transcript.delta" => Reply::Event(Event::Source {
                text: delta(),
                lang: None,
            }),
            "session.closed" => Reply::Renew,
            "error" => {
                let error = &value["error"];
                let text = error["message"].as_str().or(error["code"].as_str());
                Reply::Error(text.unwrap_or("unknown error").to_string())
            }
            _ => return vec![],
        };
        vec![reply]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_translation_protocol() {
        let d = OpenAi {
            base: HOST.into(),
            key: "k".into(),
            model: MODEL.into(),
        };
        let target = Target::Lang("pt-BR".into());
        let request = d.request(&target).unwrap();
        assert_eq!(request.uri().path(), "/v1/realtime/translations");
        assert_eq!(request.headers()["authorization"], "Bearer k");
        let update = parse(&d.hello(&target, &Hints::default())[0]).unwrap();
        assert_eq!(update["session"]["audio"]["output"]["language"], "pt");
        let reply = d.decode(&Message::text(
            r#"{"type":"session.output_transcript.delta","delta":" olá"}"#,
        ));
        assert_eq!(
            reply,
            vec![Reply::Event(Event::Translation {
                text: " olá".into()
            })]
        );
    }
}
