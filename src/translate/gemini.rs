//! Gemini Live API. https://aistudio.google.com/docs/live-api/live-translate

use http::Request;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use super::{Dialect, Event, Reply, Target, decode_pcm, encode_pcm, parse};
use crate::glossary::Hints;

const HOST: &str = "wss://generativelanguage.googleapis.com";
const PATH: &str = "/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
const TRANSLATE: &str = "gemini-4-live-translate";
const TRANSCRIBE: &str = "gemini-transcribe-live-1";

pub struct Gemini {
    base: String,
    key: String,
    model: String,
    voice: Option<String>,
    free: bool,
}

impl Gemini {
    pub fn new(
        url: Option<String>,
        model: Option<String>,
        voice: Option<String>,
        key: String,
        free: bool,
    ) -> Self {
        Self {
            base: url.unwrap_or_else(|| HOST.into()),
            key,
            model: model.unwrap_or_else(|| TRANSLATE.into()),
            voice,
            free,
        }
    }
}

pub(crate) fn request(base: &str, key: &str) -> anyhow::Result<Request<()>> {
    let url = format!("{}{PATH}", base.trim_end_matches('/'));
    let mut request = super::request_with_auth(&url, None)?;
    // As a header the key stays out of URLs, and so out of logs and error messages.
    request.headers_mut().insert("x-goog-api-key", key.parse()?);
    Ok(request)
}

impl Dialect for Gemini {
    fn request(&self, _: &Target) -> anyhow::Result<Request<()>> {
        request(&self.base, &self.key)
    }

    fn free(&self) -> bool {
        self.free
    }

    fn limits_by_the_minute(&self) -> bool {
        true
    }

    fn hello(&self, target: &Target, hints: &Hints) -> Vec<Message> {
        let setup = match target {
            Target::Lang(lang) => {
                let mut generation = json!({
                    "responseModalities": ["AUDIO"],
                    "translationConfig": { "targetLanguageCode": lang, "echoTargetLanguage": false }
                });
                if let Some(voice) = &self.voice {
                    generation["speechConfig"] =
                        json!({ "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": voice } } });
                }
                let mut setup = json!({
                    "model": format!("models/{}", self.model.trim_start_matches("models/")),
                    "generationConfig": generation,
                    "inputAudioTranscription": {},
                    "outputAudioTranscription": {}
                });
                let words = hints.prompt();
                if !words.is_empty() {
                    setup["systemInstruction"] = json!({ "parts": [{ "text": words }] });
                }
                setup
            }
            // Nothing says that this model takes instructions.
            Target::Transcript => json!({
                "model": format!("models/{TRANSCRIBE}"),
                "generationConfig": { "responseModalities": ["TEXT"] },
                "inputAudioTranscription": { "languageCodes": [] }
            }),
        };
        vec![super::json(json!({ "setup": setup }))]
    }

    fn waits_for_ready(&self) -> bool {
        true
    }

    fn audio(&self, pcm: &[i16]) -> Message {
        super::json(json!({ "realtimeInput": { "audio": {
            "data": encode_pcm(pcm), "mimeType": "audio/pcm;rate=16000"
        } } }))
    }

    fn pause(&self) -> Vec<Message> {
        vec![super::json(
            json!({ "realtimeInput": { "audioStreamEnd": true } }),
        )]
    }

    fn decode(&self, message: &Message) -> Vec<Reply> {
        let Some(value) = parse(message) else {
            return vec![];
        };
        let mut out = Vec::new();
        if value.get("setupComplete").is_some() {
            out.push(Reply::Ready);
        }
        if let Some(error) = value.get("error") {
            let text = error["message"].as_str().unwrap_or("unknown error");
            out.push(Reply::Error(text.to_string()));
        }
        let content = &value["serverContent"];
        let text = |v: &Value| {
            v["text"]
                .as_str()
                .filter(|t| !t.is_empty())
                .map(String::from)
        };
        if let Some(said) = text(&content["inputTranscription"]) {
            let lang = content["inputTranscription"]["languageCode"]
                .as_str()
                .map(String::from);
            out.push(Reply::Event(Event::Source { text: said, lang }));
        }
        if let Some(text) = text(&content["outputTranscription"]) {
            out.push(Reply::Event(Event::Translation { text }));
        }
        for part in content["modelTurn"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let audio = part["inlineData"]["data"].as_str().and_then(decode_pcm);
            out.extend(audio.map(Reply::Event));
        }
        if value.get("goAway").is_some() {
            out.push(Reply::Renew);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glossary::{Glossary, Words};

    fn gemini() -> Gemini {
        Gemini {
            base: HOST.into(),
            key: "secret".into(),
            model: TRANSLATE.into(),
            voice: None,
            free: true,
        }
    }

    #[test]
    fn key_travels_in_a_header_not_in_the_url() {
        let r = gemini().request(&Target::Transcript).unwrap();
        assert!(!r.uri().to_string().contains("secret"));
        assert_eq!(r.headers()["x-goog-api-key"], "secret");
    }

    #[test]
    fn setup_matches_the_documented_shape() {
        let hello = gemini().hello(&Target::Lang("tr".into()), &Hints::default());
        let setup = &parse(&hello[0]).unwrap()["setup"];
        assert_eq!(setup["model"], "models/gemini-4-live-translate");
        let generation = &setup["generationConfig"];
        assert_eq!(generation["translationConfig"]["targetLanguageCode"], "tr");
        assert!(
            generation.get("speechConfig").is_none(),
            "keeps the speaker's own voice"
        );
        assert!(setup["inputAudioTranscription"].is_object());
        assert!(setup.get("systemInstruction").is_none());
    }

    #[test]
    fn the_glossary_goes_into_the_instructions_of_the_translator() {
        let words = Words {
            own: Glossary::from("Cloud Run\ndeployment pipeline = es: canalización".to_string()),
            ..Words::default()
        };
        let hints = words.hints(Some("es"));
        let target = Target::Lang("es".into());
        let hello = gemini().hello(&target, &hints);
        let text = hints.prompt();
        assert!(text.contains("\"deployment pipeline\" as \"canalización\""));
        let expected = json!({ "setup": {
            "model": "models/gemini-4-live-translate",
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "translationConfig": { "targetLanguageCode": "es", "echoTargetLanguage": false }
            },
            "systemInstruction": { "parts": [{ "text": text }] },
            "inputAudioTranscription": {},
            "outputAudioTranscription": {}
        } });
        assert_eq!(parse(&hello[0]).unwrap(), expected);
        let hello = gemini().hello(&Target::Transcript, &hints);
        assert!(!hello[0].to_text().unwrap().contains("Cloud Run"));
    }

    #[test]
    fn decodes_audio_and_both_transcripts_from_a_binary_frame() {
        let frame = json!({ "serverContent": {
            "inputTranscription": { "text": "Merhaba", "languageCode": "tr" },
            "outputTranscription": { "text": "Hello" },
            "modelTurn": { "parts": [{ "inlineData": { "data": "AQD//w==", "mimeType": "audio/pcm;rate=24000" } }] }
        }});
        let replies = gemini().decode(&Message::binary(frame.to_string().into_bytes()));
        assert_eq!(
            replies,
            vec![
                Reply::Event(Event::Source {
                    text: "Merhaba".into(),
                    lang: Some("tr".into())
                }),
                Reply::Event(Event::Translation {
                    text: "Hello".into()
                }),
                Reply::Event(Event::Audio(vec![1, -1])),
            ]
        );
    }

    #[test]
    fn go_away_asks_for_a_new_connection() {
        let frame = Message::text(r#"{"goAway":{"timeLeft":"50s"}}"#);
        assert_eq!(gemini().decode(&frame), vec![Reply::Renew]);
    }
}
