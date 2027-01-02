//! Files that people send in the chat of a meeting. They live in memory only, for as long as their
//! message does, and only people in the meeting reach them. See "Files in the chat" in SECURITY.md.

mod check;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{Stream, StreamExt, stream};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::Serialize;
use tokio::sync::{OwnedSemaphorePermit, mpsc, oneshot, watch};
use tokio::time::{Instant, timeout, timeout_at};

use crate::limits::{Rate, visitor};
use crate::room::protocol::SentFile;
use crate::room::{Control, Handle};
use crate::server::{App, bearer, refuse};

pub const MB: usize = 1 << 20;
/// The largest file
const FILE: usize = 10 * MB;
/// All files of one meeting, and those from one address in all meetings. The server has a limit of
/// its own, so that no one of them can take all of it.
const MEETING: usize = 50 * MB;
const VISITOR: usize = 50 * MB;
/// Uploads and downloads of one address in a minute. Many people can share one
const UPLOADS: u32 = 60;
const DOWNLOADS: u32 = 600;
const MINUTE: Duration = Duration::from_secs(60);
/// How much goes out to one address, in MB. Enough for an office, and too little for a file host
pub const SERVED: Rate = Rate {
    most: 2000.0,
    per_second: 1.0,
};
/// Nobody may hold on to memory with a slow connection: a file may take this long, and longer for
/// its size, and the next piece has to come soon.
const PATIENCE: Duration = Duration::from_secs(30);
const SLOWEST: usize = 32 * 1024;
const PAUSE: Duration = Duration::from_secs(20);
const PIECE: usize = 64 * 1024;

/// Why a file does not get through. The app has words for each
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// Not in the meeting, or not any more. Says no more than that
    NotHere,
    NotAllowed,
    NotFound,
    TooLarge,
    Empty,
    Kind,
    Macros,
    TooMany,
    MeetingFull,
    ServerFull,
    TooSlow,
    /// The connection broke on the way
    Broken,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let status = match self {
            Refusal::NotHere | Refusal::NotAllowed => StatusCode::FORBIDDEN,
            Refusal::NotFound => StatusCode::NOT_FOUND,
            Refusal::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Refusal::Kind | Refusal::Macros => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Refusal::TooMany => StatusCode::TOO_MANY_REQUESTS,
            Refusal::MeetingFull | Refusal::ServerFull => StatusCode::INSUFFICIENT_STORAGE,
            Refusal::TooSlow => StatusCode::REQUEST_TIMEOUT,
            Refusal::Empty | Refusal::Broken => StatusCode::BAD_REQUEST,
        };
        let word = serde_json::to_value(self).unwrap_or_default();
        refuse(status, word.as_str().unwrap_or_default())
    }
}

// ---- Memory ------------------------------------------------------------------------------------

/// How much memory files may take, and who takes how much of it.
pub struct Space {
    most: usize,
    used: Mutex<Used>,
}

#[derive(Default)]
struct Used {
    all: usize,
    meetings: HashMap<String, usize>,
    visitors: HashMap<IpAddr, usize>,
}

/// A part of the space. It is free again when this is dropped
pub struct Claim {
    space: Arc<Space>,
    meeting: String,
    visitor: IpAddr,
    bytes: usize,
}

impl Space {
    pub fn new(most: usize) -> Arc<Self> {
        Arc::new(Self {
            most,
            used: Mutex::default(),
        })
    }

    /// The largest file somebody can send. 0 when the server takes none
    pub fn largest(&self) -> usize {
        self.most.min(FILE)
    }

    pub fn most(&self) -> usize {
        self.most
    }

    pub fn used(&self) -> usize {
        self.used.lock().unwrap().all
    }

    pub fn claim(
        self: &Arc<Self>,
        meeting: &str,
        ip: IpAddr,
        bytes: usize,
    ) -> Result<Claim, Refusal> {
        if bytes > self.largest() {
            return Err(Refusal::TooLarge);
        }
        let visitor = visitor(ip);
        let mut used = self.used.lock().unwrap();
        let of = |used: Option<&usize>| used.copied().unwrap_or(0) + bytes;
        if of(used.meetings.get(meeting)) > MEETING.min(self.most) {
            return Err(Refusal::MeetingFull);
        }
        if of(used.visitors.get(&visitor)) > VISITOR || used.all + bytes > self.most {
            return Err(Refusal::ServerFull);
        }
        used.all += bytes;
        *used.meetings.entry(meeting.into()).or_default() += bytes;
        *used.visitors.entry(visitor).or_default() += bytes;
        Ok(Claim {
            space: self.clone(),
            meeting: meeting.into(),
            visitor,
            bytes,
        })
    }
}

impl Claim {
    /// Gives back what the file turned out not to need.
    fn shrink(&mut self, bytes: usize) {
        let back = self.bytes.saturating_sub(bytes);
        self.bytes -= back;
        let mut used = self.space.used.lock().unwrap();
        used.all -= back;
        give_back(&mut used.meetings, &self.meeting, back);
        give_back(&mut used.visitors, &self.visitor, back);
    }
}

fn give_back<K: std::hash::Hash + Eq>(of: &mut HashMap<K, usize>, key: &K, bytes: usize) {
    if let Some(used) = of.get_mut(key) {
        *used -= bytes;
        if *used == 0 {
            of.remove(key);
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.shrink(0);
    }
}

pub struct File {
    pub name: String,
    pub mime: &'static str,
    /// Width and height of a picture
    pub size: Option<(u32, u32)>,
    pub data: Vec<u8>,
    _claim: Claim,
}

// ---- HTTP --------------------------------------------------------------------------------------

/// Stays outside of the rest of the server, because nothing here may be compressed, kept by a cache,
/// or run by a browser.
pub fn router(app: App) -> Router {
    Router::new()
        .route("/api/rooms/{id}/files", post(upload))
        .route("/api/rooms/{id}/files/{file}", get(download))
        .layer(axum::middleware::map_response(
            async |mut response: Response| {
                let headers = [
                    (
                        header::CONTENT_SECURITY_POLICY,
                        "sandbox; default-src 'none'",
                    ),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    (header::REFERRER_POLICY, "no-referrer"),
                    (header::CACHE_CONTROL, "private, no-store"),
                    (
                        header::HeaderName::from_static("cross-origin-resource-policy"),
                        "same-origin",
                    ),
                ];
                for (name, value) in headers {
                    let value = HeaderValue::from_static(value);
                    response.headers_mut().insert(name, value);
                }
                response
            },
        ))
        .with_state(app)
}

/// The meeting, and the pass for its files. Browsers add neither by themselves, so no other site can
/// make one of them ask here. They also say when another site is behind a request.
fn door<'a>(app: &App, room: &str, headers: &'a HeaderMap) -> Result<(Handle, &'a str), Refusal> {
    let foreign = headers
        .get("sec-fetch-site")
        .is_some_and(|site| site != "same-origin");
    let pass = bearer(headers).filter(|_| !foreign);
    let handle = app.hub.handle(room).ok_or(Refusal::NotHere)?;
    Ok((handle, pass.ok_or(Refusal::NotHere)?))
}

async fn ask<T>(
    room: &Handle,
    make: impl FnOnce(oneshot::Sender<Result<T, Refusal>>) -> Control,
) -> Result<T, Refusal> {
    let (reply, answer) = oneshot::channel();
    let _ = room.control.send(make(reply));
    // No answer means that the meeting is over.
    answer.await.unwrap_or(Err(Refusal::NotHere))
}

async fn upload(
    State(app): State<App>,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(room): Path<String>,
    body: Body,
) -> Result<(StatusCode, Json<SentFile>), Refusal> {
    let ip = app.client_ip(&headers, socket);
    if !app.limits.allow(ip, "upload", UPLOADS, MINUTE) {
        return Err(Refusal::TooMany);
    }
    let (room, pass) = door(&app, &room, &headers)?;
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok()?.parse().ok());
    let size = length.unwrap_or(app.hub.ctx.files.largest());
    if size == 0 {
        return Err(Refusal::Empty);
    }
    let mut body = body.into_data_stream();
    let pass = pass.to_string();
    let asked = ask(&room, |reply| Control::Upload {
        pass,
        ip,
        size,
        reply,
    });
    let mut ticket = match asked.await {
        Ok(ticket) => ticket,
        Err(why) => {
            // Browsers show an answer only when they could send everything.
            if !matches!(why, Refusal::NotHere | Refusal::TooLarge) {
                let rest = async { while let Some(Ok(_)) = body.next().await {} };
                let _ = timeout(PATIENCE, rest).await;
            }
            return Err(why);
        }
    };
    let data = tokio::select! {
        biased;
        _ = ticket.here.changed() => return Err(Refusal::NotHere),
        data = read(body, length, size) => data?,
    };
    ticket.claim.shrink(data.len());
    let name = headers.get("x-file-name").map(HeaderValue::as_bytes);
    let name = name.and_then(|name| std::str::from_utf8(name).ok());
    let name = percent_decode_str(name.unwrap_or_default())
        .decode_utf8_lossy()
        .into_owned();
    // Reading through a large file takes a moment, in which nothing else should have to wait.
    let (data, checked) = tokio::task::spawn_blocking(move || {
        let checked = check::check(&name, &data);
        (data, checked)
    })
    .await
    .map_err(|_| Refusal::Broken)?;
    let checked = checked?;
    let file = File {
        name: checked.name,
        mime: checked.mime,
        size: checked.size,
        data,
        _claim: ticket.claim,
    };
    let by = ticket.by;
    let sent = ask(&room, |reply| Control::Uploaded { by, file, reply }).await?;
    Ok((StatusCode::CREATED, Json(sent)))
}

fn patience(size: usize) -> Instant {
    Instant::now() + PATIENCE + Duration::from_secs((size / SLOWEST) as u64)
}

/// Collects what comes, and never more than was claimed for it.
async fn read<E>(
    mut body: impl Stream<Item = Result<Bytes, E>> + Unpin,
    length: Option<usize>,
    most: usize,
) -> Result<Vec<u8>, Refusal> {
    let end = patience(most);
    let mut data = Vec::with_capacity(length.unwrap_or(0).min(most));
    loop {
        let next = timeout_at(end.min(Instant::now() + PAUSE), body.next());
        match next.await.map_err(|_| Refusal::TooSlow)? {
            Some(Ok(piece)) if data.len() + piece.len() > most => return Err(Refusal::TooLarge),
            Some(Ok(piece)) => data.extend_from_slice(&piece),
            Some(Err(_)) => return Err(Refusal::Broken),
            None => break,
        }
    }
    if length.is_some_and(|length| length != data.len()) {
        return Err(Refusal::Broken);
    }
    data.shrink_to_fit();
    Ok(data)
}

async fn download(
    State(app): State<App>,
    ConnectInfo(socket): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path((room, id)): Path<(String, String)>,
) -> Result<Response, Refusal> {
    let ip = app.client_ip(&headers, socket);
    if !app.limits.allow(ip, "download", DOWNLOADS, MINUTE) {
        return Err(Refusal::TooMany);
    }
    let (room, pass) = door(&app, &room, &headers)?;
    let pass = pass.to_string();
    let opened = ask(&room, |reply| Control::File { pass, id, reply }).await?;
    let (file, here) = (opened.file, opened.here);
    let turn = timeout(PATIENCE, opened.turns.acquire_owned()).await;
    let Ok(Ok(turn)) = turn else {
        return Err(Refusal::TooMany);
    };
    if !app
        .hub
        .ctx
        .served
        .take(ip, file.data.len() as f64 / MB as f64)
    {
        return Err(Refusal::TooMany);
    }
    let text = |value: String| HeaderValue::from_str(&value).map_err(|_| Refusal::NotFound);
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(file.mime)),
        (header::CONTENT_LENGTH, text(file.data.len().to_string())?),
        (header::CONTENT_DISPOSITION, text(disposition(&file.name))?),
    ];
    Ok((headers, send(file, here, turn)).into_response())
}

/// Sends piece by piece, and stops when the reader is no longer in the meeting. The pieces are
/// copies, so a reader who stands still does not hold on to the file.
fn send(file: Arc<File>, mut here: watch::Receiver<()>, turn: OwnedSemaphorePermit) -> Body {
    let (out, pieces) = mpsc::channel(1);
    tokio::spawn(async move {
        let _turn = turn;
        let end = patience(file.data.len());
        for piece in file.data.chunks(PIECE) {
            let piece = Ok::<_, std::io::Error>(Bytes::copy_from_slice(piece));
            tokio::select! {
                biased;
                _ = here.changed() => return,
                sent = timeout_at(end.min(Instant::now() + PAUSE), out.send(piece)) => {
                    if !matches!(sent, Ok(Ok(()))) {
                        return;
                    }
                }
            }
        }
    });
    Body::from_stream(stream::unfold(pieces, async |mut pieces| {
        let piece = pieces.recv().await?;
        Some((piece, pieces))
    }))
}

/// Everything is for saving, and nothing for showing. The app itself shows pictures, from memory.
/// A plain name for old programs comes first, then the real one as RFC 5987 wants it.
fn disposition(name: &str) -> String {
    const KEEP: &AsciiSet = &NON_ALPHANUMERIC.remove(b'.').remove(b'-').remove(b'_');
    let plain = |c: char| c.is_ascii_alphanumeric() || " ._-".contains(c);
    let fallback = name.replace(|c| !plain(c), "_");
    let exact = utf8_percent_encode(name, KEEP);
    format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{exact}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(n: u8) -> IpAddr {
        [192, 0, 2, n].into()
    }

    #[test]
    fn claims_are_counted_and_given_back() {
        let space = Space::new(120 * MB);
        let claim = |meeting: &str, from, mb: usize| space.claim(meeting, ip(from), mb * MB);
        let mut all: Vec<_> = (0..5).map(|n| claim("a", n, 10).unwrap()).collect();
        assert_eq!(claim("a", 9, 1).err(), Some(Refusal::MeetingFull));
        assert_eq!(claim("b", 9, 11).err(), Some(Refusal::TooLarge));
        // One address in many meetings
        all.extend((0..5).map(|n| claim(&format!("b{n}"), 9, 10).unwrap()));
        assert_eq!(claim("c", 9, 1).err(), Some(Refusal::ServerFull));
        all.extend([claim("c", 10, 10).unwrap(), claim("c", 11, 10).unwrap()]);
        assert_eq!(claim("d", 12, 1).err(), Some(Refusal::ServerFull));
        all[0].shrink(4 * MB);
        assert_eq!(space.used(), 114 * MB);
        all.clear();
        let used = space.used.lock().unwrap();
        assert!(used.all == 0 && used.meetings.is_empty() && used.visitors.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn slow_uploads_end() {
        // So many pieces of this size, and so many seconds between them
        let sends = async |size: usize, count: usize, seconds: u64, most: usize| {
            let pieces = Box::pin(stream::unfold(0, async |n| {
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                let piece = Ok::<_, ()>(Bytes::from(vec![0; size]));
                (n < count).then_some((piece, n + 1))
            }));
            read(pieces, None, most).await.map(|data| data.len())
        };
        assert_eq!(sends(1000, 20, 1, FILE).await, Ok(20_000));
        assert_eq!(sends(1000, 2, 21, FILE).await, Err(Refusal::TooSlow));
        // Never silent for long, and still far too slow
        assert_eq!(sends(1, 1000, 5, FILE).await, Err(Refusal::TooSlow));
        assert_eq!(sends(1000, 11, 1, 10_000).await, Err(Refusal::TooLarge));
        let cut = stream::iter([Ok::<_, ()>(Bytes::from_static(b"abc"))]);
        assert_eq!(read(cut, Some(4), 4).await, Err(Refusal::Broken));
    }

    #[test]
    fn a_name_cannot_leave_its_header() {
        assert_eq!(
            disposition("a\"; x=\r\nb'%.txt"),
            "attachment; filename=\"a__ x___b__.txt\"; filename*=UTF-8''a%22%3B%20x%3D%0D%0Ab%27%25.txt"
        );
    }
}
