//! Files in the chat: who gets in, what gets in, and that nothing stays.

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

const MB: usize = 1 << 20;
const ADMIN: (&str, &str) = ("OTM_ADMIN_KEY", "test-admin-key");

struct Seated {
    socket: Socket,
    pass: String,
    welcome: Value,
}

impl Server {
    async fn sit(&self, room: &str, hello: Value) -> Seated {
        let mut socket = self.join(room, hello).await;
        let welcome = socket.wait_for("welcome").await;
        let pass = welcome["pass"].as_str().unwrap().to_string();
        Seated {
            socket,
            pass,
            welcome,
        }
    }

    fn files(&self, room: &str) -> String {
        self.url(&format!("/api/rooms/{room}/files"))
    }

    async fn upload(
        &self,
        room: &str,
        pass: &str,
        name: &str,
        data: Vec<u8>,
    ) -> (StatusCode, Value) {
        let request = http()
            .post(self.files(room))
            .bearer_auth(pass)
            .header("x-file-name", name)
            .body(data);
        let answer = request.send().await.unwrap();
        (answer.status(), answer.json().await.unwrap_or_default())
    }

    async fn download(&self, room: &str, pass: &str, file: &str) -> reqwest::Response {
        let url = format!("{}/{file}", self.files(room));
        http().get(url).bearer_auth(pass).send().await.unwrap()
    }

    /// Bytes that files take up right now
    async fn held(&self) -> usize {
        let request = http()
            .get(self.url("/api/admin"))
            .bearer_auth("test-admin-key");
        let status: Value = request.send().await.unwrap().json().await.unwrap();
        status["files"]["bytes"].as_u64().unwrap() as usize
    }

    async fn holds(&self, bytes: usize) {
        for _ in 0..100 {
            if self.held().await == bytes {
                return;
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("{} bytes instead of {bytes}", self.held().await);
    }

    /// Begins an upload by hand, and sends only part of it.
    async fn begin(&self, room: &str, pass: &str, headers: &str, data: &[u8]) -> TcpStream {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let head = format!(
            "POST /api/rooms/{room}/files HTTP/1.1\r\nHost: a\r\nAuthorization: Bearer {pass}\r\n\
             X-File-Name: a.txt\r\n{headers}\r\n\r\n"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        stream.write_all(data).await.unwrap();
        stream
    }
}

async fn answer_of(stream: &mut TcpStream) -> String {
    let mut buffer = vec![0; 4096];
    let read = timeout(Duration::from_secs(10), stream.read(&mut buffer)).await;
    let length = read.expect("no answer").unwrap_or(0);
    String::from_utf8_lossy(&buffer[..length]).into()
}

fn png() -> Vec<u8> {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend(640u32.to_be_bytes());
    data.extend(480u32.to_be_bytes());
    data.extend([8, 2, 0, 0, 0]);
    data.extend([0xAB; 200_000]);
    data
}

fn text(length: usize) -> Vec<u8> {
    vec![b'a'; length]
}

/// A package with these entries, all empty and stored
fn zip(names: &[&str]) -> Vec<u8> {
    let (mut data, mut list) = (Vec::new(), Vec::new());
    for name in names {
        let at = data.len() as u32;
        let sizes = [&[0; 12][..], &(name.len() as u16).to_le_bytes(), &[0, 0]].concat();
        data.extend(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0");
        data.extend(&sizes);
        data.extend(name.as_bytes());
        list.extend(b"PK\x01\x02\x14\0\x14\0\0\0\0\0\0\0\0\0");
        list.extend(&sizes);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let count = (names.len() as u16).to_le_bytes();
    let at = data.len() as u32;
    let size = list.len() as u32;
    data.extend(list);
    data.extend(b"PK\x05\x06\0\0\0\0");
    data.extend([count, count].concat());
    data.extend([size.to_le_bytes(), at.to_le_bytes()].concat());
    data.extend([0, 0]);
    data
}

#[tokio::test]
async fn a_picture_and_its_text_reach_everybody_in_the_meeting() {
    let server = Server::start(&[ADMIN]).await;
    let room = server.create(json!({})).await;
    let mut ada = server
        .sit(&room.id, json!({ "name": "Ada", "lang": "en" }))
        .await;
    let mut bora = server
        .sit(&room.id, json!({ "name": "Bora", "lang": "tr" }))
        .await;
    assert_eq!(ada.welcome["features"]["files"], 10 * MB);
    assert_ne!(ada.pass, bora.pass);
    assert_ne!(ada.pass, ada.welcome["resume"].as_str().unwrap());

    let name = "../gizli/K%C4%B1%C5%9F%20%E2%80%AEgnp.%22tatil%22.PNG";
    let (status, file) = server.upload(&room.id, &ada.pass, name, png()).await;
    assert_eq!(status, StatusCode::CREATED, "{file}");
    assert_eq!(file["name"], "Kış gnp._tatil_.png");
    assert_eq!(file["mime"], "image/png");
    assert_eq!([&file["width"], &file["height"]], [640, 480]);
    let id = file["id"].as_str().unwrap();

    // Until it is part of a message, nobody knows of it.
    let early = server.download(&room.id, &bora.pass, id).await;
    assert_eq!(early.status(), StatusCode::NOT_FOUND);

    let message = json!({ "type": "chat", "text": "Our holiday", "file": id });
    // Nobody can send what somebody else has uploaded, or the same file twice.
    bora.socket.send(message.clone()).await;
    ada.socket.send(message.clone()).await;
    ada.socket.send(message).await;
    ada.socket
        .send(json!({ "type": "chat", "text": "after" }))
        .await;
    let chat = bora.socket.wait_for("chat").await;
    assert_eq!(
        (&chat["from"], &chat["text"]),
        (&json!(1), &json!("Our holiday"))
    );
    assert_eq!(chat["file"], file);
    assert_eq!(bora.socket.wait_for("chat").await["text"], "after");

    let answer = server.download(&room.id, &bora.pass, id).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let headers = answer.headers().clone();
    let header = |name: &str| headers[name].to_str().unwrap();
    assert_eq!(header("content-type"), "image/png");
    assert_eq!(header("content-length"), png().len().to_string());
    assert_eq!(header("x-content-type-options"), "nosniff");
    assert_eq!(
        header("content-security-policy"),
        "sandbox; default-src 'none'"
    );
    assert_eq!(header("cache-control"), "private, no-store");
    assert_eq!(header("cross-origin-resource-policy"), "same-origin");
    assert_eq!(header("referrer-policy"), "no-referrer");
    assert_eq!(
        header("content-disposition"),
        "attachment; filename=\"K__ gnp._tatil_.png\"; \
         filename*=UTF-8''K%C4%B1%C5%9F%20gnp._tatil_.png"
    );
    assert!(!headers.contains_key("access-control-allow-origin"));
    assert!(answer.bytes().await.unwrap() == png());

    // Somebody who comes later sees it as well.
    let cem = server
        .sit(&room.id, json!({ "name": "Cem", "lang": "tr" }))
        .await;
    assert_eq!(cem.welcome["chat"][0]["file"]["id"], id);
    server.holds(png().len()).await;
}

#[tokio::test]
async fn only_people_in_the_meeting_reach_its_files() {
    let server = Server::start(&[ADMIN]).await;
    let room = server.create(json!({ "lobby": true })).await;
    let other = server.create(json!({})).await;
    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut ada = server.sit(&room.id, hello).await;
    let (_, file) = server.upload(&room.id, &ada.pass, "a.txt", text(100)).await;
    let id = file["id"].as_str().unwrap().to_string();
    ada.socket
        .send(json!({ "type": "chat", "text": "", "file": id }))
        .await;
    ada.socket.wait_for("chat").await;

    let refused = async |room: &str, pass: &str, why: &str| {
        let (status, answer) = server.upload(room, pass, "b.txt", text(10)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{why}: {answer}");
        assert_eq!(answer["error"], "notHere", "{why}");
        let answer = server.download(room, pass, &id).await;
        assert_eq!(answer.status(), StatusCode::FORBIDDEN, "{why}");
    };
    let stranger = server
        .sit(&other.id, json!({ "name": "Eve", "lang": "en" }))
        .await;
    refused(&room.id, "", "no pass").await;
    refused(&room.id, "nonsense", "a made-up pass").await;
    refused(&room.id, &stranger.pass, "the pass of another meeting").await;
    let resume = ada.welcome["resume"].as_str().unwrap();
    refused(&room.id, resume, "the key to a seat is no pass").await;
    refused("zzz-zzzz-zzz", &ada.pass, "no such meeting").await;
    // Not even in their own meeting with the pass from there.
    let answer = server.download(&other.id, &stranger.pass, &id).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);

    // Another site cannot do it in somebody's name, whatever it got hold of.
    let request = http().post(server.files(&room.id)).bearer_auth(&ada.pass);
    let request = request
        .header("x-file-name", "a.txt")
        .header("sec-fetch-site", "cross-site");
    let answer = request.body("hello").send().await.unwrap();
    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    let asks = http().request(reqwest::Method::OPTIONS, server.files(&room.id));
    let asks = asks
        .header("origin", "https://evil.example")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "authorization");
    let answer = asks.send().await.unwrap();
    assert!(!answer.status().is_success());
    assert!(!answer.headers().contains_key("access-control-allow-origin"));

    // People at the door have no pass. They get one with their seat, and lose it with that.
    let mut bora = server
        .join(&room.id, json!({ "name": "Bora", "lang": "tr" }))
        .await;
    let waiting = bora.wait_for("waiting").await;
    assert!(waiting.get("pass").is_none() && waiting.get("resume").is_none());
    let knock = ada
        .socket
        .wait(|m| m["type"] == "knocking" && m["people"][0]["name"] == "Bora")
        .await;
    let guest = knock["people"][0]["id"].clone();
    ada.socket
        .send(json!({ "type": "admit", "id": guest, "ok": true }))
        .await;
    let welcome = bora.wait_for("welcome").await;
    let pass = welcome["pass"].as_str().unwrap();
    let answer = server.download(&room.id, pass, &id).await;
    assert_eq!(answer.status(), StatusCode::OK);

    // An upload that is on its way when a host removes its sender ends right there.
    let mut stream = server
        .begin(&room.id, pass, "Content-Length: 1000000", &text(1000))
        .await;
    server.holds(100 + 1_000_000).await;
    ada.socket
        .send(json!({ "type": "remove", "id": guest }))
        .await;
    bora.wait_for("removed").await;
    assert!(answer_of(&mut stream).await.contains("notHere"));
    server.holds(100).await;
    refused(&room.id, pass, "removed").await;
}

#[tokio::test]
async fn whoever_leaves_loses_the_files_and_whoever_returns_keeps_them() {
    let server = Server::start(&[ADMIN]).await;
    let room = server.create(json!({})).await;
    let hello = json!({ "name": "Ada", "lang": "en" });
    let mut ada = server.sit(&room.id, hello.clone()).await;
    let mut bora = server
        .sit(&room.id, json!({ "name": "Bora", "lang": "tr" }))
        .await;
    let (_, file) = server
        .upload(&room.id, &ada.pass, "a.txt", text(8 * MB))
        .await;
    let id = file["id"].as_str().unwrap();
    ada.socket
        .send(json!({ "type": "chat", "text": "", "file": id }))
        .await;
    bora.socket.wait_for("chat").await;

    // The connection drops and comes back while an upload goes on.
    let mut stream = server
        .begin(&room.id, &ada.pass, "Content-Length: 10", b"hello")
        .await;
    let resume = ada.welcome["resume"].clone();
    drop(ada.socket);
    let mut again = hello.clone();
    again["resume"] = resume;
    let ada_again = server.sit(&room.id, again).await;
    assert_eq!(ada_again.pass, ada.pass);
    stream.write_all(b"world").await.unwrap();
    assert!(answer_of(&mut stream).await.contains("201 Created"));
    let answer = server.download(&room.id, &ada.pass, id).await;
    assert_eq!(answer.bytes().await.unwrap().len(), 8 * MB);

    // Somebody takes the file very slowly, and leaves meanwhile.
    let mut slow = TcpStream::connect(server.addr).await.unwrap();
    let head = format!(
        "GET /api/rooms/{}/files/{id} HTTP/1.1\r\nHost: a\r\nAuthorization: Bearer {}\r\n\r\n",
        room.id, bora.pass
    );
    slow.write_all(head.as_bytes()).await.unwrap();
    assert!(answer_of(&mut slow).await.contains("200 OK"));
    bora.socket.send(json!({ "type": "leave" })).await;
    while let Message::Text(_) = bora.socket.next().await {}
    let mut rest = Vec::new();
    let _ = timeout(Duration::from_secs(10), slow.read_to_end(&mut rest))
        .await
        .expect("the download goes on");
    assert!(rest.len() < 8 * MB - 4096, "all of it arrived");
    let answer = server.download(&room.id, &bora.pass, id).await;
    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn nothing_that_can_run_gets_through() {
    let server = Server::start(&[ADMIN]).await;
    let room = server.create(json!({})).await;
    let word = ["[Content_Types].xml", "word/document.xml"];
    let odt = {
        let mut data = zip(&["mimetype", "content.xml"]);
        // The first entry holds the type, as it is.
        let mime = b"application/vnd.oasis.opendocument.text";
        data[18..22].copy_from_slice(&(mime.len() as u32).to_le_bytes());
        data[22..26].copy_from_slice(&(mime.len() as u32).to_le_bytes());
        data.splice(38..38, mime.iter().copied());
        // The list moved by as much.
        let at = data.len() - 6;
        let offset = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        data[at..at + 4].copy_from_slice(&(offset + mime.len() as u32).to_le_bytes());
        data
    };
    let mut ok = vec![
        ("a.pdf", b"%PDF-1.7 and so on".to_vec()),
        ("notes.md", b"# Plan\n\n- one\n".to_vec()),
        ("list.csv", b"name;caf\xe9\r\n".to_vec()),
        ("letter.docx", zip(&word)),
        ("letter.odt", odt),
        ("song.mp3", b"ID3\x04\0\0\0\0\0\0and sound".to_vec()),
        (
            "clip.mp4",
            b"\0\0\0\x18ftypisom\0\0\0\0and pictures".to_vec(),
        ),
    ];
    // Ten in a minute is the limit, so several people share the work.
    let mut wrong: Vec<(&str, Vec<u8>, &str)> = vec![
        ("invoice.pdf.exe", b"MZ\x90\0\x03".to_vec(), "kind"),
        ("invoice.pdf", b"MZ\x90\0\x03".to_vec(), "kind"),
        ("invoice.pdf%00.exe", b"%PDF-1.7".to_vec(), "kind"),
        ("run.sh", b"#!/bin/sh".to_vec(), "kind"),
        ("run.txt", b"#!/bin/sh".to_vec(), "kind"),
        ("page.html", b"<!doctype html>".to_vec(), "kind"),
        (
            "page.txt",
            b"\xef\xbb\xbf \n<!DOCTYPE HTML>".to_vec(),
            "kind",
        ),
        ("page.md", b"<script>alert(1)</script>".to_vec(), "kind"),
        ("drawing.svg", b"<svg xmlns='a'/>".to_vec(), "kind"),
        ("drawing.png", b"<svg xmlns='a'/>".to_vec(), "kind"),
        ("drawing.exe", png(), "kind"),
        ("all.zip", zip(&word), "kind"),
        ("disk.iso", vec![0; 4000], "kind"),
        ("link.lnk", b"L\0\0\0\x01\x14\x02\0".to_vec(), "kind"),
        ("data.txt", b"a\0b".to_vec(), "kind"),
        ("noname", b"hello".to_vec(), "kind"),
        ("letter.docm", zip(&word), "kind"),
        ("letter.xlsx", zip(&word), "kind"),
        (
            "letter.docx",
            b"PK\x03\x04 and nothing else".to_vec(),
            "kind",
        ),
        (
            "letter.docx",
            zip(&[word[0], word[1], "word/vbaProject.bin"]),
            "macros",
        ),
        (
            "letter.docx",
            zip(&[word[0], word[1], "word/embeddings/oleObject1.bin"]),
            "macros",
        ),
        ("nothing.txt", vec![], "empty"),
    ];
    // What the list of a package does not mention is found as well.
    let mut hidden = zip(&["word/vbaProject.bin"]);
    hidden.truncate(30 + 19);
    let skip = hidden.len();
    let mut package = zip(&word);
    let at = package.len() - 6;
    let offset = u32::from_le_bytes(package[at..at + 4].try_into().unwrap());
    package[at..at + 4].copy_from_slice(&(offset + skip as u32).to_le_bytes());
    hidden.extend(package);
    wrong.push(("letter.docx", hidden, "macros"));
    // A picture that would take gigabytes on everybody's screen
    let mut huge = png();
    huge[16..24].copy_from_slice(&[0, 0, 0x7F, 0xFF, 0, 0, 0x7F, 0xFF]);
    wrong.push(("huge.png", huge, "tooLarge"));

    let mut people = Vec::new();
    for n in 0..4 {
        let hello = json!({ "name": format!("P{n}"), "lang": "en" });
        people.push(server.sit(&room.id, hello).await);
    }
    let mut turns = people.iter().cycle();
    let mut kept = 0;
    for (name, data) in ok.drain(..) {
        let pass = &turns.next().unwrap().pass;
        let length = data.len();
        let (status, file) = server.upload(&room.id, pass, name, data).await;
        assert_eq!(status, StatusCode::CREATED, "{name}: {file}");
        assert_eq!(
            (&file["name"], &file["size"]),
            (&json!(name), &json!(length))
        );
        kept += length;
    }
    for (name, data, why) in wrong {
        let pass = &turns.next().unwrap().pass;
        let (status, answer) = server.upload(&room.id, pass, name, data).await;
        assert!(status.is_client_error(), "{name}: {status}");
        assert_eq!(answer["error"], why, "{name}");
    }
    server.holds(kept).await;
}

#[tokio::test]
async fn files_have_limits_and_give_back_what_they_took() {
    let server = Server::start(&[ADMIN, ("OTM_FILES_MB", "12")]).await;
    let [one, two] = [
        server.create(json!({})).await,
        server.create(json!({})).await,
    ];
    let hello = |name: &str| json!({ "name": name, "lang": "en" });
    let mut ada = server.sit(&one.id, hello("Ada")).await;
    let mut eve = server.sit(&two.id, hello("Eve")).await;

    // The size alone is enough to refuse. Sending the file would only race with the answer.
    let headers = format!("Content-Length: {}", 10 * MB + 1);
    let mut stream = server.begin(&one.id, &ada.pass, &headers, b"").await;
    let answer = answer_of(&mut stream).await;
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
    assert!(answer.contains("tooLarge"), "{answer}");
    // Without a length the bytes are counted while they come.
    let headers = "Transfer-Encoding: chunked";
    let mut stream = server.begin(&one.id, &ada.pass, headers, b"").await;
    server.holds(10 * MB).await;
    let chunk = [b"100000\r\n".as_slice(), &text(MB), b"\r\n"].concat();
    for _ in 0..11 {
        if stream.write_all(&chunk).await.is_err() {
            break;
        }
    }
    // The connection closes, sometimes before the answer could be read.
    let answer = answer_of(&mut stream).await;
    assert!(answer.is_empty() || answer.contains("tooLarge"), "{answer}");
    server.holds(0).await;

    let (status, big) = server
        .upload(&one.id, &ada.pass, "a.txt", text(10 * MB))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{big}");
    let (status, answer) = server
        .upload(&one.id, &ada.pass, "b.txt", text(3 * MB))
        .await;
    assert_eq!(status, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!(answer["error"], "meetingFull");
    let (_, answer) = server
        .upload(&two.id, &eve.pass, "b.txt", text(3 * MB))
        .await;
    assert_eq!(answer["error"], "serverFull");

    // Deleting the message deletes the file.
    ada.socket
        .send(json!({ "type": "chat", "text": "", "file": big["id"] }))
        .await;
    let chat = ada.socket.wait_for("chat").await;
    ada.socket
        .send(json!({ "type": "deleteChat", "id": chat["id"] }))
        .await;
    server.holds(0).await;
    let id = big["id"].as_str().unwrap();
    let answer = server.download(&one.id, &ada.pass, id).await;
    assert_eq!(answer.status(), StatusCode::NOT_FOUND);

    // So does leaving before the message went out, and giving up halfway.
    let (status, _) = server
        .upload(&two.id, &eve.pass, "b.txt", text(3 * MB))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    server.holds(3 * MB).await;
    eve.socket.send(json!({ "type": "leave" })).await;
    server.holds(0).await;
    let stream = server
        .begin(&one.id, &ada.pass, "Content-Length: 5000000", &text(1000))
        .await;
    server.holds(5_000_000).await;
    drop(stream);
    server.holds(0).await;
}

#[tokio::test]
async fn the_end_of_a_meeting_is_the_end_of_its_files() {
    let server = Server::start(&[ADMIN]).await;
    let room = server.create(json!({})).await;
    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut ada = server.sit(&room.id, hello).await;
    let (_, file) = server.upload(&room.id, &ada.pass, "a.txt", text(MB)).await;
    ada.socket
        .send(json!({ "type": "chat", "text": "", "file": file["id"] }))
        .await;
    ada.socket.wait_for("chat").await;
    server.holds(MB).await;
    ada.socket.send(json!({ "type": "end" })).await;
    server.holds(0).await;
    let id = file["id"].as_str().unwrap();
    let answer = server.download(&room.id, &ada.pass, id).await;
    assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    // Nothing was written anywhere.
    for entry in std::fs::read_dir(&server.data).unwrap() {
        assert!(entry.unwrap().metadata().unwrap().len() < 10_000);
    }
}

#[tokio::test]
async fn one_person_sends_a_few_files_at_once_and_ten_in_a_minute() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let ada = server
        .sit(&room.id, json!({ "name": "Ada", "lang": "en" }))
        .await;
    let length = "Content-Length: 100";
    let mut open = Vec::new();
    for _ in 0..3 {
        open.push(server.begin(&room.id, &ada.pass, length, b"a").await);
    }
    sleep(Duration::from_millis(300)).await;
    let (status, answer) = server.upload(&room.id, &ada.pass, "a.txt", text(5)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answer["error"], "tooMany");
    drop(open);
    sleep(Duration::from_millis(300)).await;
    let mut done = 3;
    loop {
        let (status, answer) = server.upload(&room.id, &ada.pass, "a.txt", text(5)).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            assert_eq!(answer["error"], "tooMany");
            break;
        }
        assert_eq!(status, StatusCode::CREATED);
        done += 1;
        assert!(done < 15);
    }
    assert!(done >= 10, "only {done}");
}

#[tokio::test]
async fn hosts_decide_whether_guests_send_files() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let hello = json!({ "name": "Ada", "lang": "en", "hostKey": room.host_key });
    let mut ada = server.sit(&room.id, hello).await;
    let mut bora = server
        .sit(&room.id, json!({ "name": "Bora", "lang": "tr" }))
        .await;
    assert_eq!(bora.welcome["room"]["allowed"]["files"], true);
    let (_, early) = server.upload(&room.id, &bora.pass, "a.txt", text(5)).await;

    for (chat, files) in [(true, false), (false, true)] {
        let allowed =
            json!({ "mic": true, "camera": true, "screen": true, "chat": chat, "files": files });
        ada.socket
            .send(
                json!({ "type": "settings", "locked": false, "lobby": false, "allowed": allowed }),
            )
            .await;
        bora.socket
            .wait(|m| {
                let may = &m["may"];
                m["name"] == "Bora" && may["files"] == files && may["chat"] == chat
            })
            .await;
        let (status, answer) = server.upload(&room.id, &bora.pass, "a.txt", text(5)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(answer["error"], "notAllowed");
        // Not even one that was on the server before
        bora.socket
            .send(json!({ "type": "chat", "text": "see", "file": early["id"] }))
            .await;
        let (status, file) = server.upload(&room.id, &ada.pass, "b.txt", text(5)).await;
        assert_eq!(status, StatusCode::CREATED);
        ada.socket
            .send(json!({ "type": "chat", "text": "", "file": file["id"] }))
            .await;
        let chat = bora.socket.wait_for("chat").await;
        assert_eq!(chat["name"], "Ada");
        let id = file["id"].as_str().unwrap();
        let answer = server.download(&room.id, &bora.pass, id).await;
        assert_eq!(answer.status(), StatusCode::OK);
    }
}

#[tokio::test]
async fn a_server_can_do_without_files() {
    let server = Server::start(&[ADMIN, ("OTM_FILES_MB", "0")]).await;
    let room = server.create(json!({})).await;
    let ada = server
        .sit(&room.id, json!({ "name": "Ada", "lang": "en" }))
        .await;
    assert_eq!(ada.welcome["features"]["files"], 0);
    let (status, _) = server.upload(&room.id, &ada.pass, "a.txt", text(5)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn nothing_else_takes_large_requests() {
    let server = Server::start(&[]).await;
    let body = json!({ "name": "a".repeat(70_000) });
    let request = http().post(server.url("/api/rooms")).json(&body);
    let status = request.send().await.unwrap().status();
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn agents_learn_that_a_file_was_sent_and_no_more() {
    let server = Server::start(&[]).await;
    let room = server.create(json!({})).await;
    let mut ada = server
        .sit(&room.id, json!({ "name": "Ada", "lang": "en" }))
        .await;
    let mut bot = server
        .bot(&room.id, json!({ "name": "Scribe", "language": "en" }))
        .await;
    for name in ["one.txt", "two.txt"] {
        let (_, file) = server.upload(&room.id, &ada.pass, name, text(5)).await;
        ada.socket
            .send(json!({ "type": "chat", "text": "", "file": file["id"] }))
            .await;
    }
    let chat = bot.wait_for("chat").await;
    let note = json!({ "name": "one.txt", "mime": "text/plain", "size": 5 });
    assert_eq!(chat["file"], note);
    assert_eq!(chat.as_object().unwrap().len(), 7, "{chat}");

    // Deleting the first one leaves the second one to those who read later.
    let first = ada.socket.wait_for("chat").await;
    ada.socket
        .send(json!({ "type": "deleteChat", "id": first["id"] }))
        .await;
    ada.socket.wait_for("chatDeleted").await;
    let late = Mcp::open(&server, MASTER).await;
    let joined = late
        .call(
            "join_meeting",
            json!({ "meeting_id": room.id, "name": "Late" }),
        )
        .await
        .unwrap();
    let asked = json!({ "agent_id": joined["agent_id"], "after": 0 });
    let heard = late.call("listen", asked).await.unwrap().to_string();
    assert!(
        heard.contains("two.txt") && !heard.contains("one.txt"),
        "{heard}"
    );
}
