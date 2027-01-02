//! Sends people the notes and the transcript of their meeting, when the server has a mail account.
//! Nobody gets such a mail before they proved with a code that the address is theirs. Addresses and
//! words are only ever in memory, and never in a log.

mod letter;
mod words;

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, ensure};
use lettre::address::{Address, Envelope};
use lettre::message::Mailbox;
use lettre::transport::smtp::extension::ClientId;
use lettre::transport::smtp::{self, AsyncSmtpTransport};
use lettre::{AsyncTransport, Message, Tokio1Executor};
use reqwest::Url;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

use crate::config::Config;
use crate::limits::{RateLimit, Windows};
pub use letter::{Minutes, Notes, Said, Style};

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Codes that one visitor may ask for in an hour, and that may go to one address
const PER_VISITOR: u32 = 15;
const PER_ADDRESS: u32 = 3;
/// Mails that wait for something. More than this only come from a flood.
const JOBS: u32 = 500;
/// How long the mail server may take, and when to try again
const PATIENCE: Duration = Duration::from_secs(20);
const PAUSES: [Duration; 3] = [
    Duration::from_secs(20),
    Duration::from_secs(60),
    Duration::from_secs(180),
];

pub struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
    per_day: u32,
    today: Windows<()>,
    visitors: RateLimit,
    /// By a hash that only this process can make, so that no address is kept here
    addresses: Windows<u64>,
    salt: RandomState,
    /// Connections to the mail server at once
    lines: Semaphore,
    jobs: Arc<Semaphore>,
    pauses: Vec<Duration>,
    stopping: watch::Sender<bool>,
}

/// Held by work that the server should finish before it stops.
pub type Job = OwnedSemaphorePermit;

impl Mailer {
    /// Nothing without an account.
    pub fn new(config: &Config) -> anyhow::Result<Option<Arc<Self>>> {
        let (url, from) = match (&config.smtp_url, &config.mail_from) {
            (Some(url), Some(from)) => (url, from),
            (None, None) => return Ok(None),
            _ => anyhow::bail!("mail needs both OTM_SMTP_URL and OTM_MAIL_FROM"),
        };
        let from = address(from)
            .context("OTM_MAIL_FROM is not a mail address. It looks like meet@example.com")?;
        Ok(Some(Arc::new(Self {
            transport: transport(url, from.domain(), is_local)?,
            from: Mailbox::new(Some(config.brand.clone()), from),
            per_day: config.mail_per_day,
            today: Windows::default(),
            visitors: RateLimit::default(),
            addresses: Windows::default(),
            salt: RandomState::new(),
            lines: Semaphore::new(4),
            jobs: Arc::new(Semaphore::new(JOBS as usize)),
            pauses: PAUSES.to_vec(),
            stopping: watch::Sender::new(false),
        })))
    }

    /// People never learn that the account does not work, so its owner has to.
    pub fn check(self: &Arc<Self>) {
        let mailer = self.clone();
        tokio::spawn(async move {
            match mailer.transport.test_connection().await {
                Ok(true) => tracing::info!("the mail server answers"),
                Ok(false) => tracing::warn!("the mail server does not answer"),
                Err(e) => tracing::warn!("no mail can leave: {}", why(&e)),
            }
        });
    }

    /// Whether a code may go to this address because this visitor says so
    pub fn may_ask(&self, ip: IpAddr, to: &Address) -> bool {
        self.visitors.allow(ip, "mail", PER_VISITOR, HOUR)
            && self
                .addresses
                .allow(self.salt.hash_one(one_person(to)), PER_ADDRESS, HOUR)
            // A code is of no use without the mail it is for.
            && self.today.allow((), self.per_day.saturating_sub(1), DAY)
    }

    /// Keeps a place for the mail after the meeting.
    pub fn reserve(&self) -> bool {
        self.today.allow((), self.per_day, DAY)
    }

    /// Nothing is said about how it went. Whoever asks could learn which addresses exist.
    pub fn send_code(self: &Arc<Self>, to: Address, code: &str, style: Style) {
        let Some(job) = self.job() else { return };
        let letter = letter::code(&self.from, to, code, style);
        self.send(job, letter);
    }

    pub fn send_minutes(
        self: &Arc<Self>,
        job: Job,
        to: Address,
        minutes: &Minutes,
        notes: &Notes,
        style: Style,
    ) {
        let letter = letter::minutes(&self.from, to, minutes, notes, style);
        self.send(job, letter);
    }

    pub fn job(&self) -> Option<Job> {
        let job = self.jobs.clone().try_acquire_owned().ok();
        if job.is_none() {
            tracing::warn!("a mail was dropped: too many wait already");
        }
        job
    }

    /// Resolves when the server is about to stop.
    pub async fn stopping(&self) {
        let _ = self.stopping.subscribe().wait_for(|stop| *stop).await;
    }

    /// Gives what still waits one last try, and this long for it.
    pub async fn finish(&self, patience: Duration) {
        self.stopping.send_replace(true);
        let all = tokio::time::timeout(patience, self.jobs.acquire_many(JOBS)).await;
        if all.is_err() {
            tracing::warn!("some mails did not leave before the server stopped");
        }
    }

    fn send(self: &Arc<Self>, job: Job, letter: anyhow::Result<Message>) {
        let letter = match letter {
            Ok(letter) => letter,
            Err(e) => return tracing::error!("a mail could not be written: {e}"),
        };
        let mailer = self.clone();
        tokio::spawn(async move {
            let _job = job;
            mailer.deliver(letter.envelope(), &letter.formatted()).await;
        });
    }

    async fn deliver(&self, envelope: &Envelope, letter: &[u8]) {
        for pause in self.pauses.iter().map(Some).chain([None]) {
            let result = {
                let _line = self.lines.acquire().await;
                self.transport.send_raw(envelope, letter).await
            };
            let Err(e) = result else { return };
            let Some(pause) = pause.filter(|_| !e.is_permanent() && !*self.stopping.borrow())
            else {
                return tracing::warn!("a mail was dropped: {}", why(&e));
            };
            tracing::warn!("a mail has to wait: {}", why(&e));
            tokio::select! {
                _ = tokio::time::sleep(*pause) => {}
                _ = self.stopping() => {}
            }
        }
    }
}

/// What went wrong, without the words of the mail server. They often hold the address.
fn why(e: &smtp::Error) -> String {
    match e.status() {
        Some(code) => format!("the mail server said {code}"),
        None if e.is_timeout() => "the mail server took too long".into(),
        None if e.is_tls() => "no safe connection to the mail server".into(),
        None if e.is_client() => "the mail server offers no safe connection or login".into(),
        None => "no connection to the mail server".into(),
    }
}

fn is_local(host: &str) -> bool {
    let ip = host.trim_matches(['[', ']']).parse::<IpAddr>();
    host == "localhost" || ip.is_ok_and(|ip| ip.is_loopback())
}

/// A password and what people said only travel encrypted, except to a program on this computer.
fn transport(
    url: &str,
    name: &str,
    may_be_open: fn(&str) -> bool,
) -> anyhow::Result<AsyncSmtpTransport<Tokio1Executor>> {
    // Errors about the address would show the password in it.
    let wrong = "OTM_SMTP_URL has to look like smtps://user:password@mail.example.com. \
                 Special characters in the password are written like in a web address, such as %40 for @";
    let mut url = Url::parse(url).ok().context(wrong)?;
    ensure!(matches!(url.scheme(), "smtp" | "smtps"), wrong);
    let host = url.host_str().context(wrong)?;
    if url.scheme() == "smtp" && !may_be_open(host) {
        url.set_query(Some("tls=required"));
    }
    let builder = AsyncSmtpTransport::<Tokio1Executor>::from_url(url.as_str())
        .ok()
        .context(wrong)?;
    Ok(builder
        .hello_name(ClientId::Domain(name.to_string()))
        .timeout(Some(PATIENCE))
        .build())
}

/// Takes one plain address and nothing else. What is rare in real life is not worth the risk that
/// some mail server on the way reads it as something else.
pub fn address(text: &str) -> Option<Address> {
    let text = text.trim();
    let (user, domain) = text.split_once('@')?;
    let user_ok = user.len() <= 64
        && user.split('.').all(|part| {
            let fits = |c: char| c.is_ascii_alphanumeric() || "&'*+-/=?^_{}~#$".contains(c);
            !part.is_empty() && part.chars().all(fits)
        });
    let labels: Vec<_> = domain.split('.').collect();
    let domain_ok = labels.len() > 1
        && labels.iter().all(|label| {
            let fits = |c: char| c.is_ascii_alphanumeric() || c == '-';
            (1..=63).contains(&label.len())
                && label.chars().all(fits)
                && !label.starts_with('-')
                && !label.ends_with('-')
        })
        // Numbers at the end make it an IP address.
        && labels.last().is_some_and(|l| l.len() > 1 && !l.starts_with(|c: char| c.is_ascii_digit()));
    if text.len() > 254 || !user_ok || !domain_ok {
        return None;
    }
    Address::new(user, domain).ok()
}

/// Many providers deliver all these spellings to the same person.
fn one_person(address: &Address) -> String {
    let user = address.user().split('+').next().unwrap_or_default();
    format!("{}@{}", user.replace('.', ""), address.domain()).to_ascii_lowercase()
}

/// Six digits, so that they are quickly typed
pub fn new_code() -> String {
    format!("{:06}", rand::random_range(0..1_000_000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    fn mailer(url: &str) -> Mailer {
        let file = format!("OTM_SMTP_URL={url}\nOTM_MAIL_FROM=meet@example.com");
        let config = crate::config::tests::load(&file, &[], &[]);
        Arc::into_inner(Mailer::new(&config).unwrap().unwrap()).unwrap()
    }

    /// A mail server without TLS that refuses the first mails. Returns every command it gets.
    async fn server(refuse: usize, code: u32) -> (String, tokio::sync::mpsc::Receiver<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("smtp://user:hunter2@{}", listener.local_addr().unwrap());
        let (seen, all) = tokio::sync::mpsc::channel(100);
        tokio::spawn(async move {
            let mut left = refuse;
            while let Ok((mut stream, _)) = listener.accept().await {
                let (read, mut write) = stream.split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"220 ready\r\n").await.unwrap();
                while let Ok(Some(line)) = lines.next_line().await {
                    seen.send(line.clone()).await.unwrap();
                    let answer = match line.split(' ').next().unwrap() {
                        "EHLO" => "250-hi\r\n250 AUTH PLAIN\r\n".to_string(),
                        "AUTH" => "235 ok\r\n".into(),
                        "RCPT" if left > 0 => {
                            left -= 1;
                            format!("{code} no <ada@example.org>\r\n")
                        }
                        "DATA" => "354 go on\r\n".into(),
                        "." | "MAIL" | "RCPT" | "RSET" | "NOOP" => "250 ok\r\n".into(),
                        "QUIT" => break,
                        _ => continue,
                    };
                    write.write_all(answer.as_bytes()).await.unwrap();
                }
            }
        });
        (url, all)
    }

    fn tries(all: &mut tokio::sync::mpsc::Receiver<String>) -> usize {
        std::iter::from_fn(|| all.try_recv().ok())
            .filter(|line| line.starts_with("RCPT"))
            .count()
    }

    async fn deliver(mailer: &Mailer) {
        let to = address("ada@example.org").unwrap();
        let style = Style::new("en", "en", 0);
        let mail = letter::code(&mailer.from, to, "123456", style).unwrap();
        mailer.deliver(mail.envelope(), &mail.formatted()).await;
    }

    #[tokio::test]
    async fn no_word_and_no_password_leaves_without_encryption() {
        let (url, mut seen) = server(0, 0).await;
        let mut mailer = mailer(&url);
        mailer.pauses.clear();
        // Like a server somewhere else
        mailer.transport = transport(&url, "example.com", |_| false).unwrap();
        deliver(&mailer).await;
        while let Ok(line) = seen.try_recv() {
            assert!(line.starts_with("EHLO") || line == "QUIT", "{line}");
        }
        // The same server on this computer may be open.
        mailer.transport = transport(&url, "example.com", is_local).unwrap();
        deliver(&mailer).await;
        assert_eq!(tries(&mut seen), 1);
    }

    #[test]
    fn only_this_computer_counts_as_local() {
        for host in ["localhost", "127.0.0.1", "[::1]"] {
            assert!(is_local(host), "{host}");
        }
        for host in [
            "localhost.example.com",
            "10.0.0.1",
            "mail",
            "127.0.0.1.nip.io",
        ] {
            assert!(!is_local(host), "{host}");
        }
    }

    #[tokio::test]
    async fn a_busy_mail_server_is_asked_again_but_not_forever() {
        for (refuse, code, expected) in [(2, 451, 3), (9, 451, 4), (1, 550, 1)] {
            let (url, mut seen) = server(refuse, code).await;
            let mut mailer = mailer(&url);
            mailer.pauses = vec![Duration::from_millis(10); 3];
            deliver(&mailer).await;
            assert_eq!(tries(&mut seen), expected, "{refuse} times {code}");
        }
    }

    #[tokio::test]
    async fn a_server_that_stops_does_not_wait_for_the_next_try() {
        let (url, mut seen) = server(1, 451).await;
        let mailer = Arc::new(mailer(&url));
        let to = address("ada@example.org").unwrap();
        mailer.send_code(to, "123456", Style::new("en", "en", 0));
        while !seen.recv().await.unwrap().starts_with("RCPT") {}
        // Now it waits for the next try.
        tokio::time::sleep(Duration::from_millis(200)).await;
        mailer.finish(Duration::from_secs(5)).await;
        assert_eq!(tries(&mut seen), 1);
    }

    #[test]
    fn all_spellings_of_an_address_are_one_person() {
        let same = |a, b| one_person(&address(a).unwrap()) == one_person(&address(b).unwrap());
        assert!(same("a.da+meet@Example.org", "ADA@example.org"));
        assert!(!same("ada@example.org", "ada@example.com"));
    }
}
