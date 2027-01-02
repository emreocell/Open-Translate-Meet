//! What the mails say and look like. Everything from a meeting is only ever text in them.

use std::collections::BTreeMap;
use std::fmt::Write;

use lettre::Message;
use lettre::address::Address;
use lettre::message::header::{ContentType, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox, MessageBuilder, MultiPart};

use super::words::{Words, words};
use crate::room::protocol::same_language;

/// Gmail hides what comes after about 100 KB. The rest is in the attached file.
const SHOWN: usize = 70_000;

/// How one reader wants it
#[derive(Clone, Copy)]
pub struct Style {
    words: &'static Words,
    /// The language they listen in
    pub lang: &'static str,
    /// Minutes that their clock is ahead of UTC
    zone: i64,
}

impl Style {
    pub fn new(ui: &str, lang: &'static str, zone: i32) -> Self {
        Self {
            words: words(ui),
            lang,
            zone: zone.clamp(-14 * 60, 14 * 60).into(),
        }
    }

    /// `2027-01-02` and `14:05`
    fn clock(&self, at: u64) -> (String, String) {
        let minutes = at as i64 / 60_000 + self.zone;
        let (days, minutes) = (minutes.div_euclid(24 * 60), minutes.rem_euclid(24 * 60));
        // Howard Hinnant's civil_from_days. Years start in March, so leap days come last.
        let days = days + 719_468;
        let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
        let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let day = day - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = year + era * 400 + i64::from(month < 3);
        (
            format!("{year}-{month:02}-{day:02}"),
            format!("{:02}:{:02}", minutes / 60, minutes % 60),
        )
    }
}

/// Everything that was said in a meeting
pub struct Minutes {
    pub meeting: String,
    pub said: Vec<Said>,
    /// The beginning was too long ago to be still here
    pub cut: bool,
    /// A host made a recording
    pub recorded: bool,
}

pub struct Said {
    pub name: String,
    pub at: u64,
    pub chat: bool,
    pub text: String,
    pub lang: Option<String>,
    pub translations: BTreeMap<String, String>,
}

pub enum Notes {
    /// This server writes none
    Off,
    Failed,
    Ready(String),
}

impl Said {
    /// What this reader sees first, and the original when that is a translation. Like in the app.
    fn shown(&self, reader: &str) -> (&str, Option<&str>) {
        let original = self.text.trim();
        let own = self
            .lang
            .as_deref()
            .is_some_and(|l| same_language(l, reader));
        let translated = self.translations.get(reader).map(|t| t.trim());
        match translated.filter(|t| !own && !t.is_empty()) {
            Some(text) => (text, Some(original).filter(|o| !o.is_empty())),
            None => (original, None),
        }
    }
}

/// The same for everybody. Nothing that somebody in a meeting chose goes to a stranger.
pub fn code(from: &Mailbox, to: Address, code: &str, style: Style) -> anyhow::Result<Message> {
    let w = style.words;
    let text = format!(
        "{}\n\n{code}\n\n{}\n\n{}\n",
        w.code, w.code_use, w.code_ignore
    );
    let body = format!(
        "<h1 class=\"ink\" style=\"{H1}\">{}</h1>\
         <p class=\"code ink\" dir=\"ltr\" style=\"{CODE}\">{code}</p>\
         <p class=\"ink\" style=\"{P}\">{}</p><p class=\"soft\" style=\"{SMALL}\">{}</p>",
        w.code, w.code_use, w.code_ignore
    );
    let html = page(from, w, &body, "");
    let subject = format!("{}: {code}", w.code);
    Ok(head(from, to, subject).multipart(MultiPart::alternative_plain_html(text, html))?)
}

pub fn minutes(
    from: &Mailbox,
    to: Address,
    minutes: &Minutes,
    notes: &Notes,
    style: Style,
) -> anyhow::Result<Message> {
    let w = style.words;
    let name = minutes.meeting.split_whitespace().collect::<Vec<_>>();
    let name = name.join(" ");
    let title = if name.is_empty() { w.meeting } else { &name };
    let (first, last) = (minutes.said.first(), minutes.said.last());
    let (day, start) = style.clock(first.map_or(0, |s| s.at));
    let (_, end) = style.clock(last.map_or(0, |s| s.at));
    let when = format!("{day} · {start}–{end}");

    let mut remarks = Vec::new();
    remarks.extend(matches!(notes, Notes::Failed).then_some(w.no_notes));
    remarks.extend(minutes.cut.then_some(w.cut));
    remarks.extend(minutes.recorded.then_some(w.recorded));

    let mut head_text = format!("{title}\n{when}\n");
    let mut body = format!(
        "<h1 class=\"ink\" dir=\"auto\" style=\"{H1}\">{}</h1>\
         <p class=\"soft\" style=\"{SMALL}\">{when}</p>",
        escape(title)
    );
    for remark in &remarks {
        write!(head_text, "\n{remark}\n")?;
        write!(body, "<p class=\"note\" style=\"{REMARK}\">{remark}</p>")?;
    }
    if let Notes::Ready(notes) = notes {
        write!(head_text, "\n{}\n\n{}\n", w.notes, notes.trim())?;
        write!(
            body,
            "<h2 class=\"ink line\" style=\"{H2}\">{}</h2>{}",
            w.notes,
            markdown(notes)
        )?;
    }
    write!(head_text, "\n{}\n\n", w.transcript)?;
    write!(
        body,
        "<h2 class=\"ink line\" style=\"{H2}\">{}</h2>",
        w.transcript
    )?;

    let (mut all, mut shown) = (head_text.clone(), head_text);
    let mut whole = true;
    for said in &minutes.said {
        let (text, original) = said.shown(style.lang);
        if text.is_empty() {
            continue;
        }
        let (_, time) = style.clock(said.at);
        let chat = if said.chat { w.chat } else { "" };
        let gap = if said.chat { " · " } else { "" };
        let mut line = format!("[{time}] {}{gap}{chat}: {text}\n", said.name);
        let mut row = format!(
            "<p class=\"who\" dir=\"auto\">{}{gap}{chat} <span>{time}</span></p>\
             <p class=\"say\" dir=\"auto\">{}</p>",
            escape(&said.name),
            escape(text).replace('\n', "<br>")
        );
        if let Some(original) = original {
            writeln!(line, "        ({original})")?;
            write!(
                row,
                "<p class=\"own\" dir=\"auto\">{}</p>",
                escape(original)
            )?;
        }
        all += &line;
        whole = whole && body.len() + row.len() < SHOWN;
        if whole {
            shown += &line;
            body += &row;
        }
    }
    let rest = if whole { w.attached } else { w.rest };
    write!(shown, "\n{rest}\n\n{}\n{}\n", w.machine, w.goodbye)?;
    write!(body, "<p class=\"note\" style=\"{REMARK}\">{rest}</p>")?;
    let html = page(from, w, &body, &format!("{}<br>{}", w.machine, w.goodbye));

    let subject = if name.is_empty() {
        w.meeting.to_string()
    } else {
        format!("{}: {name}", w.meeting)
    };
    let file = Attachment::new(format!("meeting-{day}.txt")).body(all, ContentType::TEXT_PLAIN);
    let parts = MultiPart::mixed()
        .multipart(MultiPart::alternative_plain_html(shown, html))
        .singlepart(file);
    Ok(head(from, to, subject).multipart(parts)?)
}

fn head(from: &Mailbox, to: Address, subject: String) -> MessageBuilder {
    // So that no robot answers
    let automatic = HeaderName::new_from_ascii_str("Auto-Submitted");
    let domain = from.email.domain();
    Message::builder()
        .from(from.clone())
        .to(Mailbox::new(None, to))
        .subject(subject)
        .date_now()
        .message_id(Some(format!("<{}@{domain}>", crate::secret(18))))
        .raw_header(HeaderValue::new(automatic, "auto-generated".into()))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            c => out.push(c),
        }
    }
    out
}

/// Headings, lists and bold words, which is all that notes use. The rest stays as it is.
fn markdown(text: &str) -> String {
    let mut out = String::new();
    for row in text.lines().map(str::trim).filter(|r| !r.is_empty()) {
        let title = row.trim_start_matches('#');
        let item = row.strip_prefix("- ").or_else(|| row.strip_prefix("* "));
        let (open, row, close) = match item {
            _ if title.len() < row.len() && title.starts_with(' ') => {
                ("<h3 class=\"ink\" dir=\"auto\">", title.trim(), "</h3>")
            }
            Some(item) => ("<p class=\"item\" dir=\"auto\">•&nbsp; ", item, "</p>"),
            None => ("<p class=\"say\" dir=\"auto\">", row, "</p>"),
        };
        out += open;
        let escaped = escape(row);
        let parts: Vec<_> = escaped.split("**").collect();
        for (n, part) in parts.iter().enumerate() {
            // Two stars without a partner are just stars.
            match n % 2 {
                1 if n + 1 < parts.len() => out += &format!("<b>{part}</b>"),
                1 => out += &format!("**{part}"),
                _ => out += part,
            }
        }
        out += close;
    }
    out
}

const FONT: &str =
    "font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";
const H1: &str = "margin:0 0 6px;font-size:24px;line-height:1.3;font-weight:650;color:#121a2b";
const H2: &str = "margin:28px 0 12px;padding-top:22px;border-top:1px solid #e3e8f2;\
                  font-size:18px;line-height:1.35;font-weight:650;color:#121a2b";
const P: &str = "margin:0 0 14px;font-size:16px;line-height:1.55;color:#121a2b";
const SMALL: &str = "margin:0;font-size:14px;line-height:1.5;color:#5a6780";
const REMARK: &str = "margin:16px 0 0;padding:12px 16px;border-radius:12px;background:#eef3fc;\
                      font-size:14px;line-height:1.5;color:#33415c";
const CODE: &str = "margin:18px 0;padding:18px 0;border-radius:14px;background:#eef3fc;\
                    text-align:center;font-size:34px;line-height:1.2;font-weight:700;\
                    letter-spacing:8px;color:#121a2b";

/// The frame around both mails. Outlook only understands tables, and what it does not know in the
/// styles at the top it leaves out.
fn page(from: &Mailbox, w: &Words, body: &str, foot: &str) -> String {
    let brand = escape(from.name.as_deref().unwrap_or_default());
    let (lang, dir) = (w.lang, if w.lang == "ar" { "rtl" } else { "ltr" });
    format!(
        "<!doctype html><html lang=\"{lang}\" dir=\"{dir}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta name=\"color-scheme\" content=\"light dark\">\
         <meta name=\"supported-color-schemes\" content=\"light dark\">\
         <title>{brand}</title><style>{STYLES}</style>\
         <style>{TURNED}</style></head>\
         <body class=\"back\" style=\"margin:0;padding:0;background:#eaeff8\">\
         <table role=\"presentation\" class=\"back\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" \
         border=\"0\" style=\"background:#eaeff8\"><tr><td align=\"center\" class=\"pad\" \
         style=\"padding:32px 16px\">\
         <table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" \
         style=\"max-width:600px;{FONT}\">\
         <tr><td class=\"brand\" style=\"padding:0 8px 16px;font-size:15px;font-weight:650;\
         color:#1b4aca\">{brand}</td></tr>\
         <tr><td class=\"card\" style=\"padding:32px;background:#ffffff;border-radius:20px\">{body}</td></tr>\
         <tr><td class=\"soft foot\" style=\"padding:18px 8px 0;font-size:13px;line-height:1.55;\
         color:#5a6780\">{foot}</td></tr>\
         </table></td></tr></table></body></html>"
    )
}

const STYLES: &str = ":root{color-scheme:light dark;supported-color-schemes:light dark}\
h3{margin:18px 0 6px;font-size:16px;line-height:1.4;font-weight:650;color:#121a2b}\
.say,.item{margin:0 0 4px;font-size:16px;line-height:1.55;color:#121a2b;overflow-wrap:anywhere}\
.item{margin:0 0 6px;padding:0 14px;text-indent:-14px}\
.who{margin:16px 0 2px;font-size:13px;line-height:1.5;font-weight:600;color:#5a6780}\
.who span{font-weight:400}\
.own{margin:0 0 4px;font-size:14px;line-height:1.5;color:#5a6780;overflow-wrap:anywhere}\
@media (max-width:480px){.pad{padding:20px 10px!important}.card{padding:24px 20px!important}\
.code{font-size:28px!important;letter-spacing:6px!important}}\
@media (prefers-color-scheme:dark){.back{background:#0c111d!important}\
.card{background:#161d2d!important}.ink,.say,.item,h3{color:#edf1fa!important}\
.soft,.who,.own{color:#a3b0c9!important}.note,.code{background:#212b42!important}\
.note{color:#d3dcee!important}.line{border-color:#2b364f!important}.brand{color:#9cbcff!important}}";

/// For programs that turn the colors of a mail around by themselves, such as Outlook's apps.
/// On its own, because a program that does not understand one rule may leave out its whole block.
const TURNED: &str = "[data-ogsc] .ink,[data-ogsc] .say,[data-ogsc] .item,[data-ogsc] h3{color:#edf1fa!important}\
[data-ogsc] .soft,[data-ogsc] .who,[data-ogsc] .own{color:#a3b0c9!important}\
[data-ogsc] .note{color:#d3dcee!important}[data-ogsc] .brand{color:#9cbcff!important}\
[data-ogsb] .card{background:#161d2d!important}\
[data-ogsb] .note,[data-ogsb] .code{background:#212b42!important}";

#[cfg(test)]
mod tests {
    use super::*;

    fn said(at: u64, text: &str) -> Said {
        Said {
            name: "Ada".into(),
            at,
            chat: false,
            text: text.into(),
            lang: Some("en".into()),
            translations: BTreeMap::from([("tr".into(), "Merhaba".into())]),
        }
    }

    #[test]
    fn times_are_those_of_the_reader() {
        let at = |zone, ms| Style::new("en", "en", zone).clock(ms);
        // 2024-02-29T23:30:00Z
        let leap = 1_709_249_400_000;
        assert_eq!(at(0, leap), ("2024-02-29".into(), "23:30".into()));
        assert_eq!(at(180, leap), ("2024-03-01".into(), "02:30".into()));
        assert_eq!(at(-570, leap).1, "14:00");
        assert_eq!(at(0, 1_798_848_000_000).0, "2027-01-02");
        assert_eq!(at(i32::MAX, 0).1, "14:00");
    }

    #[test]
    fn notes_keep_their_shape_and_nothing_else() {
        let html = markdown("## <i>Plan</i>\n\n- **Ada** writes\n2 ** 3\n#hashtag");
        assert!(
            html.contains("dir=\"auto\">&lt;i&gt;Plan&lt;/i&gt;</h3>"),
            "{html}"
        );
        assert!(html.contains("<b>Ada</b> writes</p>"), "{html}");
        assert!(html.contains("2 ** 3</p>") && html.contains("#hashtag</p>"));
    }

    #[test]
    fn readers_see_their_language_first() {
        let hello = said(0, "Hello");
        assert_eq!(hello.shown("tr"), ("Merhaba", Some("Hello")));
        assert_eq!(hello.shown("en-GB"), ("Hello", None));
        assert_eq!(hello.shown("de"), ("Hello", None));
    }

    #[test]
    fn a_long_meeting_fits_into_a_mail() {
        let from = Mailbox::new(
            Some("A&B".into()),
            Address::new("meet", "example.com").unwrap(),
        );
        let meeting = Minutes {
            meeting: "Weekly".into(),
            said: (0..900)
                .map(|n| said(n, &format!("{n} {}", "word ".repeat(40))))
                .collect(),
            cut: true,
            recorded: true,
        };
        let to = Address::new("ada", "example.org").unwrap();
        let style = Style::new("en", "en", 0);
        let mail = minutes(&from, to, &meeting, &Notes::Failed, style).unwrap();
        let mail = String::from_utf8(mail.formatted()).unwrap();
        let parts: Vec<_> = mail.split("Content-Type: ").collect();
        let html = parts.iter().find(|p| p.starts_with("text/html")).unwrap();
        assert!(html.len() < 102_000, "{}", html.len());
        assert!(!html.contains("899 word"));
        assert!(
            parts.last().unwrap().contains("899 word"),
            "the file has all of it"
        );
        for words in [style.words.cut, style.words.recorded, style.words.no_notes] {
            assert!(html.replace("=\r\n", "").contains(words), "{words}");
        }
        assert!(html.contains("A&amp;B"));
    }
}
