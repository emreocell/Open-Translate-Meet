//! Settings come from the command line, the environment, or `otm.env`, in that order.

use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};

use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "otm", version, about, args_override_self = true)]
pub struct Cli {
    #[command(flatten)]
    pub config: Config,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Answer a few questions and write otm.env
    Setup,
    /// Check that a running server is healthy (used by the Docker image)
    Health,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum SpeechProvider {
    /// Gemini Live Translate
    Gemini,
    /// OpenAI Realtime Translation, or a server that speaks the same protocol
    Openai,
    /// Your own WebSocket adapter, see docs/PROVIDERS.md
    Bridge,
    /// Meetings without translation
    None,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub enum TextProvider {
    Gemini,
    /// Any OpenAI-compatible chat completions endpoint: OpenAI, Ollama, Groq, OpenRouter...
    Openai,
    None,
}

/// The themes of the web app, see web/src/lib/themes.ts.
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Sky,
    Dusk,
    Forest,
    Ember,
    Rose,
    Graphite,
}

#[derive(Args, Clone)]
pub struct Config {
    /// Address for the web app and API
    #[arg(long, env = "OTM_LISTEN", default_value = "0.0.0.0:8080")]
    pub listen: SocketAddr,

    /// Port for audio and video. Open it for UDP, and for TCP as a fallback
    #[arg(long, env = "OTM_MEDIA_PORT", default_value_t = 3478)]
    pub media_port: u16,

    /// Address browsers can reach this server on, when it sits behind NAT. Repeat or separate with commas
    #[arg(long, env = "OTM_PUBLIC_IP", value_delimiter = ',')]
    pub public_ip: Vec<IpAddr>,

    /// Domain name. Turns on HTTPS on port 443 with a free Let's Encrypt certificate
    #[arg(long, env = "OTM_DOMAIN")]
    pub domain: Option<String>,

    /// Contact address for Let's Encrypt expiry notices
    #[arg(long, env = "OTM_ACME_EMAIL")]
    pub acme_email: Option<String>,

    /// ACME directory of another certificate authority
    #[arg(long, env = "OTM_ACME_DIRECTORY")]
    pub acme_directory: Option<String>,

    /// PEM file with the root certificate of that authority, when it is a private one
    #[arg(long, env = "OTM_ACME_ROOT")]
    pub acme_root: Option<PathBuf>,

    /// Serve HTTPS with a certificate made on the spot. Handy for phones on the same network
    #[arg(long, env = "OTM_SELF_SIGNED", default_value_t = false, num_args = 0..=1, default_missing_value = "true")]
    pub self_signed: bool,

    /// Share this server through a free Cloudflare Tunnel. Needs the `cloudflared` program
    #[arg(long, env = "OTM_TUNNEL", default_value_t = false, num_args = 0..=1, default_missing_value = "true")]
    pub tunnel: bool,

    /// Token of your own Cloudflare Tunnel, for an address that stays the same
    #[arg(long, env = "OTM_TUNNEL_TOKEN", hide_env_values = true)]
    pub tunnel_token: Option<String>,

    /// Give every device in your own Tailscale network an https address for this server. Needs
    /// Tailscale on this computer and on theirs
    #[arg(long, env = "OTM_TAILSCALE", default_value_t = false, num_args = 0..=1, default_missing_value = "true")]
    pub tailscale: bool,

    /// STUN server that finds a way for sound and pictures through your router. On with a tunnel
    #[arg(long, env = "OTM_STUN")]
    pub stun: Option<String>,

    /// Folder for certificates and the list of rooms
    #[arg(long, env = "OTM_DATA_DIR", default_value = "data")]
    pub data_dir: PathBuf,

    /// Who translates speech. Several, separated by commas, step in for each other in that order.
    /// Picked from the keys you set when left out
    #[arg(long, env = "OTM_SPEECH", value_enum, value_delimiter = ',')]
    pub speech: Vec<SpeechProvider>,

    /// Speech model of the first provider. Each has a sensible default
    #[arg(long, env = "OTM_SPEECH_MODEL")]
    pub speech_model: Option<String>,

    /// WebSocket base URL of the speech provider. Required for `bridge`
    #[arg(long, env = "OTM_SPEECH_URL")]
    pub speech_url: Option<String>,

    /// Key for the speech provider, when it differs from the ones below
    #[arg(long, env = "OTM_SPEECH_KEY", hide_env_values = true)]
    pub speech_key: Option<String>,

    /// Prebuilt voice for translated speech. Gemini keeps the speaker's own voice when left out
    #[arg(long, env = "OTM_SPEECH_VOICE")]
    pub speech_voice: Option<String>,

    /// Gemini Live model that reads aloud what AI agents say
    #[arg(long, env = "OTM_VOICE_MODEL")]
    pub voice_model: Option<String>,

    /// Address of a stand-in for all voices of agents, for tests
    #[arg(long, env = "OTM_VOICE_URL", hide = true)]
    pub voice_url: Option<String>,

    /// Who translates chat and writes notes. Works like the speech setting
    #[arg(long, env = "OTM_TEXT", value_enum, value_delimiter = ',')]
    pub text: Vec<TextProvider>,

    #[arg(long, env = "OTM_TEXT_MODEL")]
    pub text_model: Option<String>,

    /// Base URL such as http://localhost:11434/v1 for Ollama
    #[arg(long, env = "OTM_TEXT_URL")]
    pub text_url: Option<String>,

    #[arg(long, env = "OTM_TEXT_KEY", hide_env_values = true)]
    pub text_key: Option<String>,

    /// Key from https://aistudio.google.com/apikey. Several, separated by commas, share the work
    #[arg(
        long,
        env = "GEMINI_API_KEY",
        hide_env_values = true,
        value_delimiter = ','
    )]
    pub gemini_api_key: Vec<String>,

    /// Keys of Gemini projects with billing. They help out when the ones above are used up, and
    /// do all the work for the countries in OTM_PAID_ONLY_IN
    #[arg(
        long,
        env = "GEMINI_PAID_API_KEY",
        hide_env_values = true,
        value_delimiter = ','
    )]
    pub gemini_paid_api_key: Vec<String>,

    /// Countries whose people never use a free key, such as DE,FR. EEA stands for the European
    /// Economic Area, Switzerland and the United Kingdom. Needs Cloudflare in front of the server
    #[arg(long, env = "OTM_PAID_ONLY_IN", value_delimiter = ',')]
    pub paid_only_in: Vec<String>,

    /// Key from https://platform.openai.com/api-keys, or several
    #[arg(
        long,
        env = "OPENAI_API_KEY",
        hide_env_values = true,
        value_delimiter = ','
    )]
    pub openai_api_key: Vec<String>,

    /// Names and terms for every meeting, separated by commas: `Webioo, sprint = tr: koşu`
    #[arg(long, env = "OTM_GLOSSARY", value_delimiter = ',')]
    pub glossary: Vec<String>,

    /// File with more of them, one per line
    #[arg(long, env = "OTM_GLOSSARY_FILE")]
    pub glossary_file: Option<String>,

    /// Translation sessions that may run at once, across all rooms. This caps what you spend
    #[arg(long, env = "OTM_MAX_SESSIONS", default_value_t = 32)]
    pub max_sessions: usize,

    /// People allowed in one room
    #[arg(long, env = "OTM_MAX_PARTICIPANTS", default_value_t = 50)]
    pub max_participants: usize,

    /// Memory for files that people send in chats, in MB, for all meetings together. 0 turns files off
    #[arg(long, env = "OTM_FILES_MB", default_value_t = 200)]
    pub files_mb: usize,

    /// Hours an empty room stays available
    #[arg(long, env = "OTM_ROOM_TTL_HOURS", default_value_t = 72)]
    pub room_ttl_hours: u64,

    /// Ask for this passphrase before someone can start a new meeting
    #[arg(long, env = "OTM_CREATE_KEY", hide_env_values = true)]
    pub create_key: Option<String>,

    /// Master key for the API, MCP and bots. Room keys work without it
    #[arg(long, env = "OTM_API_KEY", hide_env_values = true)]
    pub api_key: Option<String>,

    /// Key that shows how busy the server is and changes its Gemini keys, over /api/admin. Leave it
    /// out to turn that off
    #[arg(long, env = "OTM_ADMIN_KEY", hide_env_values = true)]
    pub admin_key: Option<String>,

    /// Page where people can book a meeting with you. Puts a button on the start page
    #[arg(long, env = "OTM_BOOKING_URL")]
    pub booking_url: Option<String>,

    /// Mail account that sends people the notes and the transcript of their meeting, such as
    /// smtps://user:password@mail.example.com or smtp://user:password@mail.example.com:587
    #[arg(long, env = "OTM_SMTP_URL", hide_env_values = true)]
    pub smtp_url: Option<String>,

    /// Sender of these mails, such as meet@example.com
    #[arg(long, env = "OTM_MAIL_FROM")]
    pub mail_from: Option<String>,

    /// Mails that may leave within 24 hours, codes included
    #[arg(long, env = "OTM_MAIL_PER_DAY", default_value_t = 200)]
    pub mail_per_day: u32,

    /// Sites allowed to embed meetings, separated by commas. Use * for any site
    #[arg(long, env = "OTM_EMBED_ORIGINS", value_delimiter = ',')]
    pub embed_origins: Vec<String>,

    /// Name shown in the app
    #[arg(long, env = "OTM_BRAND", default_value = "Open Translate Meet")]
    pub brand: String,

    /// Colors for people who have not picked their own
    #[arg(long, env = "OTM_THEME", value_enum, default_value_t = Theme::Sky)]
    pub theme: Theme,

    /// Trust X-Forwarded-For. Only turn this on behind your own reverse proxy
    #[arg(long, env = "OTM_TRUST_PROXY", default_value_t = false, num_args = 0..=1, default_missing_value = "true")]
    pub trust_proxy: bool,
}

pub const FILE: &str = "otm.env";

/// Where the terms of the Gemini API ask for paid keys: the European Economic Area, Switzerland and
/// the United Kingdom. https://aistudio.google.com/docs/terms
const EEA: [&str; 32] = [
    "AT", "BE", "BG", "CH", "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GB", "GR", "HR", "HU",
    "IE", "IS", "IT", "LI", "LT", "LU", "LV", "MT", "NL", "NO", "PL", "PT", "RO", "SE", "SI", "SK",
];

impl Cli {
    pub fn load() -> Self {
        let file = std::env::var("OTM_CONFIG").unwrap_or_else(|_| FILE.into());
        let entries = std::fs::read_to_string(Path::new(&file))
            .map(|text| parse_env_file(&text))
            .unwrap_or_default();
        let args = merge(entries, std::env::args().collect(), |name| {
            std::env::var_os(name).is_some()
        });
        let matches = Cli::command().get_matches_from(args);
        Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit())
    }
}

/// Puts file entries in front of the real arguments, so the command line wins. Entries that the
/// environment already sets are skipped, so the environment wins over the file too.
fn merge(
    entries: Vec<(String, String)>,
    argv: Vec<String>,
    in_env: impl Fn(&str) -> bool,
) -> Vec<String> {
    let command = Cli::command();
    let mut argv = argv.into_iter();
    let mut out: Vec<String> = argv.next().into_iter().collect();
    for (name, value) in entries {
        if value.is_empty() || in_env(&name) {
            continue;
        }
        let long = command
            .get_arguments()
            .find(|a| a.get_env().is_some_and(|e| e == name.as_str()))
            .and_then(|a| a.get_long());
        match long {
            Some(long) => out.push(format!("--{long}={value}")),
            None => eprintln!("{FILE}: ignoring unknown setting {name}"),
        }
    }
    out.extend(argv);
    out
}

fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| {
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(v);
            (k.trim().to_string(), v.to_string())
        })
        .collect()
}

impl Config {
    /// Treats blank values as unset. Compose files often pass `KEY=` for a missing key.
    pub fn normalized(mut self) -> Self {
        for value in [
            &mut self.domain,
            &mut self.acme_email,
            &mut self.acme_directory,
            &mut self.tunnel_token,
            &mut self.stun,
            &mut self.speech_model,
            &mut self.speech_url,
            &mut self.speech_key,
            &mut self.speech_voice,
            &mut self.voice_model,
            &mut self.voice_url,
            &mut self.text_model,
            &mut self.text_url,
            &mut self.text_key,
            &mut self.glossary_file,
            &mut self.create_key,
            &mut self.api_key,
            &mut self.admin_key,
            &mut self.booking_url,
            &mut self.smtp_url,
            &mut self.mail_from,
        ] {
            if value.as_ref().is_some_and(|v| v.trim().is_empty()) {
                *value = None;
            }
        }
        self.embed_origins.retain(|o| !o.trim().is_empty());
        self.paid_only_in.retain(|c| !c.trim().is_empty());
        for keys in [
            &mut self.gemini_api_key,
            &mut self.gemini_paid_api_key,
            &mut self.openai_api_key,
        ] {
            let mut seen = Vec::new();
            for key in keys.iter().map(|k| k.trim()).filter(|k| !k.is_empty()) {
                if !seen.iter().any(|s| s == key) {
                    seen.push(key.to_string());
                }
            }
            *keys = seen;
        }
        let paid = &self.gemini_paid_api_key;
        self.gemini_api_key.retain(|key| !paid.contains(key));
        self
    }

    /// All Gemini keys, free ones first, and whether each is a free one
    pub fn gemini_keys(&self) -> Vec<(String, bool)> {
        let free = self.gemini_api_key.iter().map(|k| (k.clone(), true));
        let paid = self.gemini_paid_api_key.iter().map(|k| (k.clone(), false));
        free.chain(paid).collect()
    }

    /// Whether somebody from this country may only be served with paid keys. A country that nobody
    /// knows counts as one of them.
    pub fn paid_only(&self, country: Option<&str>) -> bool {
        let known = country.filter(|c| !matches!(*c, "" | "XX" | "T1"));
        let listed = |country: &str| {
            self.paid_only_in.iter().map(|c| c.trim()).any(|c| {
                c.eq_ignore_ascii_case(country)
                    || c.eq_ignore_ascii_case("EEA") && EEA.contains(&country)
            })
        };
        !self.paid_only_in.is_empty() && known.is_none_or(listed)
    }

    /// In the order they are asked. Empty for meetings without translation
    pub fn speech_providers(&self) -> Vec<SpeechProvider> {
        if !self.speech.is_empty() {
            let mut all = self.speech.clone();
            all.retain(|p| *p != SpeechProvider::None);
            return all;
        }
        let gemini = (!self.gemini_keys().is_empty()).then_some(SpeechProvider::Gemini);
        let openai = (!self.openai_api_key.is_empty()).then_some(SpeechProvider::Openai);
        gemini.into_iter().chain(openai).collect()
    }

    pub fn text_providers(&self) -> Vec<TextProvider> {
        if !self.text.is_empty() {
            let mut all = self.text.clone();
            all.retain(|p| *p != TextProvider::None);
            return all;
        }
        // Setting a URL means someone brings their own model. Then nothing may go elsewhere.
        if self.text_url.is_some() {
            return vec![TextProvider::Openai];
        }
        let gemini = (!self.gemini_keys().is_empty()).then_some(TextProvider::Gemini);
        let openai = (!self.openai_api_key.is_empty()).then_some(TextProvider::Openai);
        gemini.into_iter().chain(openai).collect()
    }

    /// Where a program on this computer reaches the web app.
    pub fn local_url(&self) -> String {
        let ip = self.listen.ip();
        if ip.is_unspecified() {
            format!("http://127.0.0.1:{}", self.listen.port())
        } else {
            format!("http://{}", self.listen)
        }
    }

    pub fn tunneling(&self) -> bool {
        self.tunnel || self.tunnel_token.is_some()
    }

    /// The STUN server as `host:port`, when one is in use.
    pub fn stun(&self) -> Option<String> {
        let server = match &self.stun {
            Some(server) => server.strip_prefix("stun:").unwrap_or(server),
            None if self.tunneling() => "stun.cloudflare.com",
            None => return None,
        };
        Some(if server.contains(':') {
            server.into()
        } else {
            format!("{server}:3478")
        })
    }

    pub fn https(&self) -> bool {
        self.domain.is_some() || self.self_signed
    }
}

/// `otm setup`: the shortest path from a download to a working server.
pub fn setup() -> anyhow::Result<()> {
    use std::io::{Write, stdin, stdout};
    let ask = |question: &str| -> anyhow::Result<String> {
        print!("{question}\n> ");
        stdout().flush()?;
        let mut line = String::new();
        stdin().read_line(&mut line)?;
        Ok(line.trim().to_string())
    };
    if Path::new(FILE).exists() {
        let answer = ask(&format!("{FILE} already exists. Replace it? [y/N]"))?;
        if !answer.eq_ignore_ascii_case("y") {
            return Ok(());
        }
    }
    let mut out = String::from("# Written by `otm setup`. All settings: docs/CONFIGURATION.md\n");
    let gemini = ask(
        "Gemini API key (https://aistudio.google.com/apikey, several separated by commas, \
         blank to skip)",
    )?;
    if !gemini.is_empty() {
        out.push_str(&format!("GEMINI_API_KEY={gemini}\n"));
    }
    let openai = ask(if gemini.is_empty() {
        "OpenAI API key (blank to run without translation)"
    } else {
        "OpenAI API key, for when Gemini is not available (blank to skip)"
    })?;
    if !openai.is_empty() {
        out.push_str(&format!("OPENAI_API_KEY={openai}\n"));
    }
    let domain = ask("Domain that points at this server (blank to run on localhost)")?;
    if !domain.is_empty() {
        out.push_str(&format!("OTM_DOMAIN={domain}\n"));
        let create = ask("Passphrase for starting new meetings (blank to let anyone)")?;
        if !create.is_empty() {
            out.push_str(&format!("OTM_CREATE_KEY={create}\n"));
        }
    }
    write_private(Path::new(FILE), out.as_bytes())?;
    println!("\nSaved {FILE}. Start the server with: otm");
    Ok(())
}

/// Writes through a temporary file, so a crash never leaves half a file behind. On Unix the
/// file is readable by its owner only.
pub fn write_private(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temp)?;
    std::io::Write::write_all(&mut file, content)?;
    file.sync_all()?;
    std::fs::rename(&temp, path)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn load(file: &str, args: &[&str], env: &[&str]) -> Config {
        let argv = std::iter::once("otm")
            .chain(args.iter().copied())
            .map(String::from)
            .collect();
        let merged = merge(parse_env_file(file), argv, |n| env.contains(&n));
        Cli::try_parse_from(merged).unwrap().config.normalized()
    }

    #[test]
    fn command_line_beats_file() {
        let file = "OTM_MEDIA_PORT=5000\nOTM_BRAND=\"File Brand\"";
        let c = load(file, &["--media-port", "6000"], &[]);
        assert_eq!(c.media_port, 6000);
        assert_eq!(c.brand, "File Brand");
    }

    #[test]
    fn environment_beats_file() {
        let c = load("OTM_MEDIA_PORT=5000", &[], &["OTM_MEDIA_PORT"]);
        assert_eq!(c.media_port, 3478);
    }

    #[test]
    fn paid_keys_come_last_and_some_countries_need_them() {
        let c = load(
            "GEMINI_API_KEY=a, b\nGEMINI_PAID_API_KEY=b\nOTM_PAID_ONLY_IN=eea, us",
            &[],
            &[],
        );
        let keys = c.gemini_keys();
        assert_eq!(keys, [("a".into(), true), ("b".into(), false)]);
        for country in ["DE", "GB", "CH", "NO", "US", "XX", "T1"] {
            assert!(c.paid_only(Some(country)), "{country}");
        }
        assert!(c.paid_only(None), "nobody knows where that is");
        assert!(!c.paid_only(Some("TR")));
        let open = load("GEMINI_PAID_API_KEY=b", &[], &[]);
        assert_eq!(open.speech_providers(), [SpeechProvider::Gemini]);
        assert!(!open.paid_only(None) && !open.paid_only(Some("DE")));
    }

    #[test]
    fn providers_follow_the_keys_that_are_set() {
        use SpeechProvider::{Bridge, Gemini, Openai};
        let none = load("", &["--gemini-api-key", " "], &[]);
        assert_eq!(none.speech_providers(), []);
        assert_eq!(none.text_providers(), []);
        let both = load("OPENAI_API_KEY=o\nGEMINI_API_KEY=k", &[], &[]);
        assert_eq!(both.speech_providers(), [Gemini, Openai]);
        let order = "OPENAI_API_KEY=o\nGEMINI_API_KEY=k\nOTM_SPEECH=openai,gemini";
        assert_eq!(load(order, &[], &[]).speech_providers(), [Openai, Gemini]);
        let mixed = load("GEMINI_API_KEY=k\nOTM_SPEECH=bridge", &[], &[]);
        assert_eq!(mixed.speech_providers(), [Bridge]);
        assert_eq!(mixed.text_providers(), [TextProvider::Gemini]);
        let off = load("GEMINI_API_KEY=k\nOTM_SPEECH=none", &[], &[]);
        assert_eq!(off.speech_providers(), []);
    }

    #[test]
    fn an_own_text_model_keeps_chat_to_itself() {
        let own = load(
            "GEMINI_API_KEY=k\nOTM_TEXT_URL=http://localhost:1",
            &[],
            &[],
        );
        assert_eq!(own.text_providers(), [TextProvider::Openai]);
    }

    #[test]
    fn several_keys_are_separated_by_commas() {
        let c = load("GEMINI_API_KEY=a, b,,a", &[], &[]);
        assert_eq!(c.gemini_api_key, ["a", "b"]);
    }

    #[test]
    fn comments_quotes_and_unknown_names() {
        let c = load(
            "# hi\n\nOTM_SELF_SIGNED=true\nNOPE=1\nOTM_DOMAIN=\"a.example\"",
            &[],
            &[],
        );
        assert!(c.self_signed);
        assert_eq!(c.domain.as_deref(), Some("a.example"));
    }
}
