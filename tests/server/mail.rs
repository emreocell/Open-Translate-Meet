//! Notes and transcripts by mail, against a mail server of our own.

use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::*;

const FROM: &str = "meet@example.com";
const ADA: &str = "ada@example.org";
const BORA: &str = "bora@example.org";

#[derive(Clone)]
struct Mail {
    from: String,
    to: Vec<String>,
    data: String,
}

/// A mail server that keeps what it gets, like one on the same computer.
#[derive(Clone)]
struct Mailbox {
    url: String,
    mails: Arc<Mutex<Vec<Mail>>>,
}

impl Mailbox {
    /// Mails to this address are refused.
    const NOBODY: &str = "nobody@example.org";

    async fn open() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mailbox = Self {
            url: format!("smtp://{}", listener.local_addr().unwrap()),
            mails: Arc::default(),
        };
        let mails = mailbox.mails.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(Self::serve(stream, mails.clone()));
            }
        });
        mailbox
    }

    async fn serve(stream: TcpStream, mails: Arc<Mutex<Vec<Mail>>>) -> std::io::Result<()> {
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        write.write_all(b"220 ready\r\n").await?;
        let (mut from, mut to) = (String::new(), Vec::new());
        while let Some(line) = lines.next_line().await? {
            let path = |line: &str| {
                let inside = line.split(['<', '>']).nth(1);
                inside.unwrap_or_default().to_string()
            };
            let answer = match line.split(' ').next().unwrap() {
                "MAIL" => {
                    from = path(&line);
                    "250 ok"
                }
                "RCPT" if path(&line) == Self::NOBODY => "550 no such user nobody@example.org",
                "RCPT" => {
                    to.push(path(&line));
                    "250 ok"
                }
                "DATA" => {
                    write.write_all(b"354 go on\r\n").await?;
                    let mut data = String::new();
                    while let Some(line) = lines.next_line().await?.filter(|l| l != ".") {
                        data += line.strip_prefix('.').unwrap_or(&line);
                        data += "\r\n";
                    }
                    mails.lock().unwrap().push(Mail {
                        from: std::mem::take(&mut from),
                        to: std::mem::take(&mut to),
                        data,
                    });
                    "250 ok"
                }
                "QUIT" => {
                    write.write_all(b"221 bye\r\n").await?;
                    return Ok(());
                }
                _ => "250 ok",
            };
            write.write_all(format!("{answer}\r\n").as_bytes()).await?;
        }
        Ok(())
    }

    fn all(&self) -> Vec<Mail> {
        self.mails.lock().unwrap().clone()
    }

    /// Waits until so many have come, and makes sure that no more do.
    async fn holds(&self, count: usize) -> Vec<Mail> {
        for _ in 0..100 {
            if self.all().len() >= count {
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
        sleep(Duration::from_millis(500)).await;
        let all = self.all();
        let to: Vec<_> = all.iter().map(|m| &m.to).collect();
        assert_eq!(all.len(), count, "{to:?}");
        all
    }

    fn to(&self, address: &str) -> Vec<Mail> {
        let all = self.all().into_iter();
        all.filter(|m| m.to == [address]).collect()
    }

    async fn code(&self, address: &str) -> String {
        self.newer_code(address, 0).await
    }

    /// The code in the mail that comes after so many others to this address
    async fn newer_code(&self, address: &str, known: usize) -> String {
        for _ in 0..100 {
            if let Some(mail) = self.to(address).get(known) {
                let words = mail.part("text/plain");
                let code = words.split_whitespace().find(|w| is_code(w));
                return code.expect("a code").to_string();
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("no mail for {address}");
    }
}

fn is_code(word: &str) -> bool {
    word.len() == 6 && word.bytes().all(|b| b.is_ascii_digit())
}

impl Mail {
    /// The first part of this kind, readable
    fn part(&self, kind: &str) -> String {
        let parts = self.data.split("\r\n--");
        let mut parts = parts.filter_map(|p| p.split_once("\r\n\r\n"));
        let (head, body) = parts
            .find(|(head, _)| head.contains(&format!("Content-Type: {kind}")))
            .unwrap_or_else(|| panic!("no {kind} in {}", self.data));
        let bytes = if head.contains("base64") {
            STANDARD.decode(body.replace("\r\n", "")).unwrap()
        } else if head.contains("quoted-printable") {
            let body = body.replace("=\r\n", "");
            let mut bytes = body.bytes();
            std::iter::from_fn(|| match bytes.next()? {
                b'=' => {
                    let hex = [bytes.next()?, bytes.next()?];
                    u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).ok()
                }
                byte => Some(byte),
            })
            .collect()
        } else {
            body.as_bytes().to_vec()
        };
        String::from_utf8(bytes).unwrap().replace("\r\n", "\n")
    }
}

async fn start(mailbox: &Mailbox, more: &[(&str, &str)]) -> Server {
    let mail = [
        ("OTM_SMTP_URL", mailbox.url.as_str()),
        ("OTM_MAIL_FROM", FROM),
    ];
    Server::start(&[&mail, more].concat()).await
}

fn ask(address: &str) -> Value {
    json!({ "type": "mailCode", "address": address, "ui": "en", "zone": 0 })
}

impl Socket {
    async fn mail(&mut self, message: Value) -> (String, Value) {
        self.send(message).await;
        let answer = self.wait_for("mail").await;
        (
            answer["state"].as_str().unwrap().into(),
            answer["error"].clone(),
        )
    }

    /// Does what a person does to get the mail.
    async fn wants_mail(&mut self, mailbox: &Mailbox, address: &str) {
        let known = mailbox.to(address).len();
        assert_eq!(
            self.mail(ask(address)).await,
            ("code".into(), Value::Null),
            "{address}"
        );
        let code = mailbox.newer_code(address, known).await;
        let prove = json!({ "type": "mailProve", "code": code });
        assert_eq!(self.mail(prove).await, ("on".into(), Value::Null));
    }

    async fn says(&mut self, text: &str) {
        self.send(json!({ "type": "chat", "text": text })).await;
        self.wait_for("chat").await;
    }
}

fn host(room: &Room, name: &str) -> Value {
    json!({ "name": name, "lang": "en", "hostKey": room.host_key })
}

#[tokio::test]
async fn a_mail_comes_once_to_who_proved_their_address() {
    let (text, asked) = counting_text().await;
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[("OTM_TEXT_URL", &text)]).await;
    let room = server
        .create(json!({ "name": "Weekly\r\nBcc: eve@example.org" }))
        .await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "tr")).await;
    let (mut cem, _) = seated(&server, &room.id, guest("Cem", "en")).await;
    let (mut eve, _) = seated(&server, &room.id, guest("Eve", "en")).await;

    ada.says("<b>Hello</b> & welcome").await;
    ada.wants_mail(&mailbox, ADA).await;
    cem.wants_mail(&mailbox, "cem@example.org").await;
    bora.wants_mail(&mailbox, BORA).await;
    // She never proves that it is hers.
    assert_eq!(eve.mail(ask("victim@example.org")).await.0, "code");
    let code = mailbox.code("victim@example.org").await;
    assert!(is_code(&code));
    let codes = mailbox.holds(4).await;
    for mail in &codes {
        assert_eq!(mail.from, FROM);
        // Nothing that somebody in the meeting chose goes to a stranger.
        for chosen in ["Weekly", "Ada", "Eve", "Hello"] {
            let all = mail.data.clone() + &mail.part("text/plain") + &mail.part("text/html");
            assert!(!all.contains(chosen), "{chosen}");
        }
    }

    // Who left still gets it.
    bora.send(json!({ "type": "leave" })).await;
    ada.wait(|m| m["type"] == "left").await;
    let heard = ada.until_pong().await;
    assert!(!json!(heard).to_string().contains('@'), "{heard:?}");
    ada.says("The end").await;
    ada.send(json!({ "type": "end" })).await;

    let mails = mailbox.holds(7).await.split_off(4);
    let mut to: Vec<_> = mails.iter().map(|m| m.to.join(",")).collect();
    to.sort();
    assert_eq!(to, [ADA, BORA, "cem@example.org"]);
    // Once per language, not per person.
    let asked = asked.lock().unwrap();
    let notes = asked.iter().filter(|(_, b)| b.contains("meeting notes"));
    assert_eq!(notes.count(), 2);
    let mail = mails.iter().find(|m| m.to == [ADA]).unwrap();
    let head = mail.data.split("\r\n\r\n").next().unwrap();
    assert!(head.contains("Subject: "), "{head}");
    assert!(!head.contains("\r\nBcc:"), "{head}");
    assert!(head.contains("Auto-Submitted: auto-generated"), "{head}");
    let words = mail.part("text/plain");
    assert!(words.contains("Hello\n"), "the notes: {words}");
    assert!(words.contains("<b>Hello</b> & welcome"), "{words}");
    assert!(words.contains("The end"), "{words}");
    let html = mail.part("text/html");
    assert!(html.contains("&lt;b&gt;Hello&lt;/b&gt; &amp; welcome"));
    assert!(!html.contains("<b>Hello"));
    for remote in ["src=", "http", "url("] {
        assert!(!html.contains(remote), "{remote} in the mail");
    }
    assert!(mail.data.contains("Content-Disposition: attachment"));
}

#[tokio::test]
async fn without_an_account_or_words_there_is_no_mail() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let mut ada = server.join(&room.id, host(&room, "Ada")).await;
    let welcome = ada.wait_for("welcome").await;
    assert_eq!(welcome["features"]["mail"], false);
    ada.send(ask(ADA)).await;
    let answers = ada.until_pong().await;
    assert!(answers.iter().all(|m| m["type"] != "mail"));

    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let mut ada = server.join(&room.id, host(&room, "Ada")).await;
    let welcome = ada.wait_for("welcome").await;
    assert_eq!(welcome["features"]["mail"], true);
    assert_eq!(welcome["mail"]["state"], "off");
    ada.wants_mail(&mailbox, ADA).await;

    // A page that comes back knows about it.
    drop(ada);
    let hello = json!({ "name": "Ada", "lang": "en", "resume": welcome["resume"] });
    let mut ada = server.join(&room.id, hello).await;
    let welcome = ada.wait_for("welcome").await;
    assert_eq!(
        (&welcome["mail"]["state"], &welcome["mail"]["address"]),
        (&json!("on"), &json!(ADA))
    );
    // Nobody said anything.
    ada.send(json!({ "type": "end" })).await;
    ada.wait_for("removed").await;
    mailbox.holds(1).await;

    let config = server.url("/api/config");
    let config = http().get(config).send().await.unwrap();
    assert!(!config.text().await.unwrap().contains("smtp"));
}

#[tokio::test]
async fn a_wrong_code_gets_five_tries() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let prove = |code: &str| json!({ "type": "mailProve", "code": code });
    assert_eq!(ada.mail(prove("123456")).await.0, "off", "nobody asked");

    ada.mail(ask(ADA)).await;
    let code = mailbox.code(ADA).await;
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for _ in 0..4 {
        assert_eq!(
            ada.mail(prove(wrong)).await,
            ("code".into(), json!("wrong"))
        );
    }
    assert_eq!(
        ada.mail(prove(wrong)).await,
        ("off".into(), json!("expired"))
    );
    assert_eq!(ada.mail(prove(&code)).await.0, "off");

    // The next code works, and people can change their mind.
    ada.mail(ask(ADA)).await;
    mailbox.holds(2).await;
    let code = mailbox.newer_code(ADA, 1).await;
    assert_eq!(ada.mail(prove(&format!(" {code} "))).await.0, "on");
    ada.says("Hello").await;
    assert_eq!(ada.mail(json!({ "type": "mailStop" })).await.0, "off");
    ada.send(json!({ "type": "end" })).await;
    mailbox.holds(2).await;
}

#[tokio::test]
async fn only_one_plain_address_is_taken() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let long = format!("{}@example.org", "a".repeat(65));
    for address in [
        "",
        "ada",
        "ada@",
        "@example.org",
        "ada@localhost",
        "ada@127.0.0.1",
        "ada@[127.0.0.1]",
        "ada@example.org\r\nBcc: eve@example.org",
        "ada@example.org\nRCPT TO:<eve@example.org>",
        "ada@example.org, eve@example.org",
        "ada@example.org;eve@example.org",
        "Ada <ada@example.org>",
        "<ada@example.org>",
        "\"ada eve\"@example.org",
        "ada@eve@example.org",
        "ada%eve@example.org",
        "ada@exam ple.org",
        "ada@-example.org",
        "ada@example..org",
        "ada@example.org.",
        "ada\u{202e}@example.org",
        long.as_str(),
    ] {
        assert_eq!(
            ada.mail(ask(address)).await,
            ("off".into(), json!("address")),
            "{address:?}"
        );
    }
    // What does not exist looks the same as what does.
    assert_eq!(
        ada.mail(ask(Mailbox::NOBODY)).await,
        ("code".into(), Value::Null)
    );
    mailbox.holds(0).await;
    ada.wants_mail(&mailbox, " ada.lovelace+meet@sub.example.org ".trim())
        .await;
}

#[tokio::test]
async fn nobody_can_write_to_strangers_with_it() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[PROXY]).await;
    let busy = ("off".to_string(), json!("busy"));
    let sent = ("code".to_string(), Value::Null);
    let arrive = async |room: &str, ip: &str| {
        let mut person = server.join_from(room, ip, "TR", guest("Eve", "en")).await;
        assert_eq!(person.outcome().await, "welcome");
        person
    };

    // One person
    let room = server.create(json!({})).await;
    let mut eve = arrive(&room.id, "192.0.2.1").await;
    for n in 0..3 {
        assert_eq!(eve.mail(ask(&format!("a{n}@example.org"))).await, sent);
    }
    // The last code still works.
    let (state, error) = eve.mail(ask("a3@example.org")).await;
    assert_eq!((state.as_str(), error), ("code", json!("busy")));

    // One address, however it is written and whoever asks
    for (n, address) in [
        "v.ictim@example.org",
        "VICTIM@Example.org",
        "victim+1@example.org",
    ]
    .iter()
    .enumerate()
    {
        let room = server.create(json!({})).await;
        let mut eve = arrive(&room.id, &format!("192.0.2.{}", 10 + n)).await;
        assert_eq!(eve.mail(ask(address)).await, sent, "{address}");
    }
    let mut eve = arrive(&room.id, "192.0.2.20").await;
    assert_eq!(eve.mail(ask("victim@example.org")).await, busy);

    // One visitor with many tabs, meetings and addresses of one network
    let mut reached = 0;
    for n in 0..8 {
        let room = server.create(json!({})).await;
        let mut eve = arrive(&room.id, &format!("2001:db8:1:1:{n}::1")).await;
        for k in 0..3 {
            let (state, _) = eve.mail(ask(&format!("b{n}{k}@example.org"))).await;
            reached += usize::from(state == "code");
        }
    }
    assert_eq!(reached, 15);

    // One server and day, last messages included
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[("OTM_MAIL_PER_DAY", "4")]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "tr")).await;
    ada.wants_mail(&mailbox, ADA).await;
    assert_eq!(bora.mail(ask(BORA)).await, sent);
    let (mut cem, _) = seated(&server, &room.id, guest("Cem", "tr")).await;
    assert_eq!(cem.mail(ask("cem@example.org")).await, busy);
    ada.says("Hello").await;
    ada.send(json!({ "type": "end" })).await;
    let mails = mailbox.holds(3).await;
    assert_eq!(mails[2].to, [ADA]);
}

#[tokio::test]
async fn one_meeting_has_ten_addresses_and_each_of_them_once() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[PROXY]).await;
    let room = server.create(json!({})).await;
    let mut people = Vec::new();
    for n in 0..11 {
        let hello = guest("Somebody", "en");
        let ip = format!("192.0.2.{n}");
        let mut person = server.join_from(&room.id, &ip, "TR", hello).await;
        assert_eq!(person.outcome().await, "welcome");
        if n < 9 {
            let address = format!("person{n}@example.org");
            person.wants_mail(&mailbox, &address).await;
        }
        people.push(person);
    }
    // The same person twice, for example on a phone and a computer
    people[9].wants_mail(&mailbox, "person0@example.org").await;
    people[10].wants_mail(&mailbox, ADA).await;
    assert_eq!(
        people[9].mail(ask(BORA)).await,
        ("on".into(), json!("full"))
    );
    people[0].says("Hello").await;
    let mut ada = server.join(&room.id, host(&room, "Ada")).await;
    ada.wait_for("welcome").await;
    ada.send(json!({ "type": "end" })).await;
    let mails = mailbox.holds(11 + 10).await;
    let mut to: Vec<_> = mails[11..].iter().map(|m| m.to.join(",")).collect();
    to.sort();
    to.dedup();
    assert_eq!(to.len(), 10);
}

#[tokio::test]
async fn who_was_removed_gets_no_mail() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let (mut eve, id) = seated(&server, &room.id, guest("Eve", "en")).await;
    eve.wants_mail(&mailbox, "eve@example.org").await;
    ada.send(json!({ "type": "remove", "id": id })).await;
    eve.wait_for("removed").await;
    ada.says("Now we can talk").await;
    ada.send(json!({ "type": "end" })).await;
    mailbox.holds(1).await;
}

#[tokio::test]
async fn who_leaves_early_gets_nothing_that_was_said_later() {
    let (text, asked) = counting_text().await;
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[("OTM_TEXT_URL", &text)]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "en")).await;
    let (mut cem, cem_id) = seated(&server, &room.id, guest("Cem", "en")).await;
    let mut dora = guest("Dora", "en");
    dora["device"] = "the browser of Dora".into();
    let (mut doras, _) = seated(&server, &room.id, dora.clone()).await;
    let (mut eve, _) = seated(&server, &room.id, guest("Eve", "en")).await;
    let address = |name: &str| format!("{name}@example.org");
    for (person, name) in [(&mut ada, "ada"), (&mut bora, "bora"), (&mut cem, "cem")] {
        person.wants_mail(&mailbox, &address(name)).await;
    }
    doras.wants_mail(&mailbox, &address("dora")).await;
    eve.wants_mail(&mailbox, &address("eve")).await;
    ada.send(json!({ "type": "promote", "id": cem_id, "on": true }))
        .await;
    cem.wait(|m| m["type"] == "person" && m["id"] == cem_id && m["role"] == "cohost")
        .await;

    eve.says("Hello all").await;
    for person in [&mut bora, &mut cem, &mut doras] {
        person.send(json!({ "type": "leave" })).await;
        ada.wait_for("left").await;
    }
    eve.says("Between us now").await;
    // She is back, and a host who left trusts the others anyway.
    let (mut doras, _) = seated(&server, &room.id, dora).await;
    let again = doras.mail(json!({ "type": "mailProve", "code": "" })).await;
    assert_eq!(again.0, "on");
    eve.send(json!({ "type": "leave" })).await;
    ada.wait_for("left").await;
    ada.send(json!({ "type": "end" })).await;

    let mails = mailbox.holds(10).await.split_off(5);
    for name in ["ada", "bora", "cem", "dora", "eve"] {
        let mail = mails.iter().find(|m| m.to == [address(name)]).unwrap();
        // The attached file comes last.
        let file = mail.data.rfind("Content-Type: text/plain").unwrap();
        let file = Mail {
            data: format!("\r\n--\r\n{}", &mail.data[file..]),
            ..mail.clone()
        };
        for words in [
            mail.part("text/plain"),
            mail.part("text/html"),
            file.part("text/plain"),
        ] {
            assert!(words.contains("Hello all"), "{name}: {words}");
            let later = words.contains("Between us now");
            assert_eq!(later, name != "bora", "{name}: {words}");
        }
    }
    // Nothing was said after Eve left, so she shares the notes of the others.
    let asked = asked.lock().unwrap();
    let notes = asked.iter().filter(|(_, b)| b.contains("meeting notes"));
    let mut later: Vec<_> = notes.map(|(_, b)| b.contains("Between us now")).collect();
    later.sort();
    assert_eq!(later, [false, true]);
}

#[tokio::test]
async fn a_lost_connection_counts_from_when_it_was_lost() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    let mut tokens = Vec::new();
    for name in ["bora", "cem"] {
        let mut person = server.join(&room.id, guest(name, "en")).await;
        tokens.push(person.wait_for("welcome").await["resume"].clone());
        let address = format!("{name}@example.org");
        person.wants_mail(&mailbox, &address).await;
        ada.until_pong().await;
        // The page is closed or loads again.
        person.send(json!({ "type": "away" })).await;
        ada.wait(|m| m["type"] == "person" && m["away"] == true)
            .await;
    }
    ada.says("Only for who is still here").await;
    let mut cem = guest("cem", "en");
    cem["resume"] = tokens[1].clone();
    let _cem = seated(&server, &room.id, cem).await;
    ada.says("The end").await;
    ada.wait_for("left").await;
    ada.send(json!({ "type": "end" })).await;
    // Nothing at all was said before Bora was gone.
    let mail = mailbox.holds(3).await.pop().unwrap();
    assert_eq!(mail.to, ["cem@example.org"]);
    assert!(
        mail.part("text/plain")
            .contains("Only for who is still here")
    );
}

#[tokio::test]
async fn a_mail_without_notes_says_so() {
    let (text, asked) = counting_text().await;
    let mailbox = Mailbox::open().await;
    // Somebody from a country that no free key may work for
    let settings = [
        ("OTM_TEXT", "gemini"),
        ("OTM_TEXT_URL", text.as_str()),
        ("OTM_TEXT_KEY", "free-test-key"),
        ("OTM_PAID_ONLY_IN", "EEA"),
        PROXY,
    ];
    let server = start(&mailbox, &settings).await;
    let room = server.create(json!({})).await;
    let mut hans = server
        .join_from(&room.id, "203.0.113.1", "DE", guest("Hans", "en"))
        .await;
    assert_eq!(hans.outcome().await, "welcome");
    hans.wants_mail(&mailbox, "hans@example.org").await;
    hans.says("private words").await;
    let (mut ada, _) = seated(&server, &room.id, host(&room, "Ada")).await;
    hans.send(json!({ "type": "leave" })).await;
    ada.wait_for("left").await;
    ada.send(json!({ "type": "end" })).await;
    let mail = mailbox.holds(2).await.pop().unwrap();
    let words = mail.part("text/plain");
    assert!(words.contains("The notes could not be written"), "{words}");
    assert!(words.contains("private words"), "{words}");
    assert!(asked.lock().unwrap().is_empty(), "no free key saw it");
}

#[tokio::test]
async fn a_meeting_is_over_when_it_stays_empty() {
    let mailbox = Mailbox::open().await;
    let server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, guest("Ada", "en")).await;
    ada.wants_mail(&mailbox, ADA).await;
    ada.says("Just a thought").await;
    ada.send(json!({ "type": "leave" })).await;

    // An AI that stays behind does not keep the meeting going for people.
    let room = server.create(json!({})).await;
    let (mut bora, _) = seated(&server, &room.id, guest("Bora", "en")).await;
    bora.wants_mail(&mailbox, BORA).await;
    let hello = json!({ "name": "Helper", "language": "en" });
    let _helper = server.bot(&room.id, hello).await;
    bora.says("You may go on").await;
    bora.send(json!({ "type": "leave" })).await;

    sleep(Duration::from_secs(56)).await;
    assert_eq!(mailbox.all().len(), 2, "they could still come back");
    sleep(Duration::from_secs(5)).await;
    let mut to: Vec<_> = mailbox.holds(4).await.split_off(2);
    to.sort_by(|a, b| a.to.cmp(&b.to));
    assert_eq!((&to[0].to[0], &to[1].to[0]), (&ADA.into(), &BORA.into()));
}

/// Windows has no gentle way to stop a program from outside.
#[cfg(unix)]
#[tokio::test]
async fn a_server_that_stops_sends_what_it_has() {
    let mailbox = Mailbox::open().await;
    let mut server = start(&mailbox, &[]).await;
    let room = server.create(json!({})).await;
    let (mut ada, _) = seated(&server, &room.id, guest("Ada", "en")).await;
    ada.wants_mail(&mailbox, ADA).await;
    ada.says("Hello").await;
    let id = server.process.id().to_string();
    Command::new("kill").arg(id).status().unwrap();
    assert_eq!(mailbox.holds(2).await[1].to, [ADA]);
    assert!(server.process.wait().unwrap().success());
}

#[tokio::test]
async fn half_an_account_is_an_error() {
    for settings in [
        [("OTM_SMTP_URL", "smtp://127.0.0.1:9"), ("OTM_BRAND", "")],
        [
            ("OTM_SMTP_URL", "http://user:hunter2@127.0.0.1"),
            ("OTM_MAIL_FROM", FROM),
        ],
        [
            ("OTM_SMTP_URL", "smtps://user:hunter2@mail.example.com"),
            ("OTM_MAIL_FROM", "nobody"),
        ],
    ] {
        let data = std::env::temp_dir().join(format!("otm-test-{}", free_port()));
        let output = Command::new(env!("CARGO_BIN_EXE_otm"))
            .env_clear()
            .envs(std::env::var_os("SystemRoot").map(|v| ("SystemRoot", v)))
            .env("OTM_CONFIG", data.join("none.env"))
            .env("OTM_LISTEN", "127.0.0.1:0")
            .env("OTM_MEDIA_PORT", "0")
            .env("OTM_PUBLIC_IP", "127.0.0.1")
            .env("OTM_DATA_DIR", &data)
            .envs(settings)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!output.status.success());
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(said.contains("OTM_MAIL_FROM") || said.contains("OTM_SMTP_URL"));
        assert!(!said.contains("hunter2"), "{said}");
    }
}
