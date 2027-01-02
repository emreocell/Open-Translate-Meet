//! Messages between the web app and a room, as JSON over a WebSocket.
//! The browser side lives in web/src/lib/protocol.ts.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::translate::State;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(transparent)]
pub struct PeerId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Track {
    Mic,
    Camera,
    Screen,
    ScreenAudio,
    /// The speaker's words in the listener's language
    Interpreter,
}

impl Track {
    pub fn is_video(self) -> bool {
        matches!(self, Track::Camera | Track::Screen)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Came with the meeting's host key
    Host,
    /// Made a host by a host, for this meeting only
    Cohost,
    Guest,
    /// A bot or an AI. The app always labels these
    Agent,
}

impl Role {
    /// Whether this person may act on others and change the meeting
    pub fn manages(self) -> bool {
        matches!(self, Role::Host | Role::Cohost)
    }
}

/// What guests need permission for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Power {
    Mic,
    Camera,
    Screen,
    Chat,
    Files,
}

/// What guests may do in this meeting. Hosts may do everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Allowed {
    pub mic: bool,
    pub camera: bool,
    pub screen: bool,
    pub chat: bool,
    /// Only together with `chat`
    pub files: bool,
}

impl Default for Allowed {
    fn default() -> Self {
        Self {
            mic: true,
            camera: true,
            screen: true,
            chat: true,
            files: true,
        }
    }
}

impl Allowed {
    pub fn has(&self, power: Power) -> bool {
        match power {
            Power::Mic => self.mic,
            Power::Camera => self.camera,
            Power::Screen => self.screen,
            Power::Chat => self.chat,
            Power::Files => self.files,
        }
    }
}

/// One picture: somebody's camera or their shared screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub id: PeerId,
    #[serde(default)]
    pub screen: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    Off,
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub name: String,
    /// The language this person speaks and wants to hear
    pub lang: String,
    /// Set only when they speak a different language than they listen in
    #[serde(default)]
    pub spoken: Option<String>,
    #[serde(default = "yes")]
    pub interpret: bool,
    #[serde(default)]
    pub captions: bool,
    #[serde(default)]
    pub host_key: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    /// From an earlier `Welcome`. Gets the same seat back after a dropped connection
    #[serde(default)]
    pub resume: Option<String>,
    /// A random name this browser gave itself, so that a host can block it
    #[serde(default)]
    pub device: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClientMessage {
    Join(Hello),
    Answer {
        sdp: String,
    },
    /// Where this browser can be reached from the internet. Sent when the server uses STUN
    Candidate {
        candidate: String,
    },
    Media {
        mic: bool,
        camera: bool,
        screen: bool,
        /// Hosts can record the meeting in their browser. Everybody gets to know
        #[serde(default)]
        recording: bool,
    },
    Language {
        lang: String,
        #[serde(default)]
        spoken: Option<String>,
        interpret: bool,
    },
    Captions {
        on: bool,
    },
    /// Which videos are on screen, and how large
    View {
        want: Vec<(PeerId, Quality)>,
    },
    Chat {
        text: String,
        /// The id that the upload returned
        #[serde(default)]
        file: Option<String>,
    },
    React {
        emoji: String,
    },
    Hand {
        up: bool,
    },
    Rename {
        name: String,
    },
    Notes,
    /// Wants the notes and the transcript by mail. A code goes to this address first
    MailCode {
        address: String,
        /// The language of the app, for the fixed words in the mail
        #[serde(default)]
        ui: String,
        /// Minutes that this person's clock is ahead of UTC
        #[serde(default)]
        zone: i32,
    },
    /// The code from that mail
    MailProve {
        code: String,
    },
    MailStop,
    AgentKey,
    /// This browser's connection became bad, or good again
    Weak {
        on: bool,
    },
    /// Own messages. Hosts can delete any
    DeleteChat {
        id: u64,
    },
    /// The answer to `ServerMessage::Look`. Without an image the person said no
    Looked {
        token: u64,
        /// A JPEG in base64
        #[serde(default)]
        image: Option<String>,
    },
    Ping,
    Leave,
    /// The page closes or reloads, so this connection is over
    Away,
    // Hosts and co-hosts only
    Admit {
        id: PeerId,
        ok: bool,
    },
    /// Turns something off: for one person, or for every guest when `id` is missing.
    /// Nobody can turn on what belongs to somebody else
    Stop {
        #[serde(default)]
        id: Option<PeerId>,
        what: Power,
    },
    /// Asks somebody to turn something on
    Ask {
        id: PeerId,
        what: Power,
    },
    /// Lets a silenced AI speak again
    Unsilence {
        id: PeerId,
    },
    Remove {
        id: PeerId,
        #[serde(default)]
        block: bool,
    },
    Unblock {
        id: u64,
    },
    /// Puts one picture in front for everybody
    Spotlight {
        #[serde(default)]
        at: Option<Spot>,
    },
    Promote {
        id: PeerId,
        on: bool,
    },
    /// One hand, or all when `id` is missing
    LowerHand {
        #[serde(default)]
        id: Option<PeerId>,
    },
    Settings {
        locked: bool,
        lobby: bool,
        #[serde(default)]
        allowed: Allowed,
    },
    RenameRoom {
        name: String,
    },
    /// Without a password the meeting is open to everyone who has the link
    Password {
        #[serde(default)]
        password: Option<String>,
    },
    /// Names and terms, one per line. See src/glossary.rs
    Glossary {
        text: String,
    },
    End,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: PeerId,
    pub name: String,
    pub role: Role,
    pub lang: String,
    pub spoken: String,
    pub mic: bool,
    pub camera: bool,
    pub screen: bool,
    pub recording: bool,
    pub hand: bool,
    /// When the hand went up, in milliseconds since the Unix epoch
    pub hand_at: Option<u64>,
    /// A host silenced this AI
    pub silenced: bool,
    /// This person's connection is bad
    pub weak: bool,
    /// What this person may turn on right now
    pub may: Allowed,
    pub away: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: u64,
    pub speaker: PeerId,
    pub name: String,
    /// Milliseconds since the Unix epoch
    pub at: u64,
    pub until: u64,
    pub text: String,
    pub lang: Option<String>,
    pub translations: BTreeMap<String, String>,
    pub done: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub id: u64,
    pub from: PeerId,
    pub name: String,
    pub at: u64,
    pub text: String,
    pub lang: String,
    pub translations: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<SentFile>,
}

/// What people see of a file before they open it
#[derive(Clone, Debug, Serialize)]
pub struct SentFile {
    pub id: String,
    pub name: String,
    pub mime: &'static str,
    pub size: usize,
    /// Of a picture
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot {
    pub mid: String,
    /// Missing when nobody uses the slot right now
    pub id: Option<PeerId>,
    pub track: Option<Track>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Uplink {
    pub mic: String,
    pub camera: String,
    pub screen: String,
    #[serde(rename = "screenAudio")]
    pub screen_audio: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    pub speech: bool,
    pub transcripts: bool,
    pub text: bool,
    pub mail: bool,
    /// The largest file somebody can send, in bytes. 0 when this server takes none
    pub files: usize,
}

/// Whether this person gets the meeting by mail. Nobody else sees it
#[derive(Clone, Debug, Serialize)]
pub struct MailState {
    /// `off`, `code` while a code is on its way, or `on`
    pub state: &'static str,
    pub address: Option<String>,
    pub error: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomInfo {
    pub id: String,
    pub name: String,
    pub locked: bool,
    pub lobby: bool,
    pub has_password: bool,
    pub allowed: Allowed,
    /// The picture a host put in front for everybody
    pub spotlight: Option<Spot>,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ServerMessage {
    /// At the door, until a host answers
    Waiting {
        /// Whether somebody who can open is in the meeting
        attended: bool,
    },
    Refused {
        reason: Refusal,
    },
    Welcome {
        id: PeerId,
        resume: String,
        /// Opens the files of this meeting, and nothing else
        pass: String,
        room: RoomInfo,
        people: Vec<Person>,
        lines: Vec<Line>,
        chat: Vec<Chat>,
        features: Features,
        mail: MailState,
        knocking: Vec<Knock>,
        blocked: Vec<Blocked>,
        /// Empty for guests, as it is when there is none
        glossary: String,
    },
    Offer {
        sdp: String,
        uplink: Uplink,
    },
    Slots {
        slots: Vec<Slot>,
    },
    Person(Person),
    Left {
        id: PeerId,
    },
    Room(RoomInfo),
    Speaking {
        ids: Vec<PeerId>,
    },
    Interpreter {
        speaker: PeerId,
        state: Option<State>,
        /// The speaker turned out to use the listener's language, so there is nothing to translate
        same: bool,
    },
    Line(Line),
    Chat(Chat),
    Reaction {
        id: PeerId,
        emoji: String,
    },
    Knocking {
        people: Vec<Knock>,
    },
    /// A host turned this off for you
    Stopped {
        what: Power,
        by: String,
    },
    /// A host asks you to turn this on
    Asked {
        what: Power,
        by: String,
    },
    ChatDeleted {
        id: u64,
    },
    /// Who may not come back. For hosts
    BlockedList {
        people: Vec<Blocked>,
    },
    /// Names and terms, as the server keeps them. For hosts
    Glossary {
        text: String,
    },
    /// An AI asks to see one picture of your camera or your screen
    Look {
        token: u64,
        /// Whoever allows this AI more than one picture remembers it by its id
        agent: PeerId,
        by: String,
        screen: bool,
    },
    /// The question of `Look` is over: too late, or the AI is gone
    LookOver {
        token: u64,
    },
    /// An AI got one picture. Everybody hears about it
    Looked {
        agent: PeerId,
        by: String,
        id: PeerId,
        screen: bool,
    },
    Mail(MailState),
    Notes {
        text: Option<String>,
        error: Option<String>,
    },
    /// Nothing when a host made all keys useless
    AgentKey {
        key: Option<String>,
    },
    Pong,
    Removed {
        reason: Refusal,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct Knock {
    pub id: PeerId,
    pub name: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Blocked {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    NotFound,
    Locked,
    Full,
    Password,
    Denied,
    Removed,
    Blocked,
    Ended,
    Elsewhere,
    TooManyTries,
    Invalid,
}

/// The languages Gemini Live Translate documents. Anything else is refused, so a client cannot
/// open sessions with made-up codes.
pub const LANGUAGES: &[&str] = &[
    "af", "ak", "sq", "am", "ar", "hy", "az", "eu", "be", "bn", "bg", "my", "ca", "zh-Hans",
    "zh-Hant", "hr", "cs", "da", "nl", "en", "et", "fil", "fi", "fr", "gl", "ka", "de", "el", "gu",
    "ha", "he", "hi", "hu", "is", "id", "it", "ja", "jv", "kn", "kk", "km", "rw", "ko", "lo", "lv",
    "lt", "mk", "ms", "ml", "mr", "mn", "ne", "no", "fa", "pl", "pt-BR", "pt-PT", "pa", "ro", "ru",
    "sr", "sd", "si", "sk", "sl", "es", "su", "sw", "sv", "ta", "te", "th", "tr", "uk", "ur", "uz",
    "vi", "zu",
];

pub fn language(code: &str) -> Option<&'static str> {
    LANGUAGES
        .iter()
        .find(|l| l.eq_ignore_ascii_case(code))
        .copied()
}

/// Brazilian and European Portuguese count as one language, like all other variants.
pub fn same_language(a: &str, b: &str) -> bool {
    let base = |s: &str| s.split('-').next().unwrap_or(s).to_ascii_lowercase();
    base(a) == base(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_match_by_base_code() {
        assert!(same_language("pt-BR", "pt"));
        assert!(!same_language("tr", "en"));
        assert_eq!(language("TR"), Some("tr"));
        assert_eq!(language("tr; drop"), None);
    }

    #[test]
    fn client_messages_parse() {
        let m: ClientMessage =
            serde_json::from_str(r#"{"type":"view","want":[[3,"high"]]}"#).unwrap();
        assert!(matches!(m, ClientMessage::View { want } if want == [(PeerId(3), Quality::High)]));
        let m = r#"{"type":"join","name":"A","lang":"tr","hostKey":"k"}"#;
        let ClientMessage::Join(hello) = serde_json::from_str(m).unwrap() else {
            panic!()
        };
        assert!(hello.interpret && hello.host_key.as_deref() == Some("k"));
    }
}
