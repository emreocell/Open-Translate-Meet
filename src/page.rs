//! What a page says about itself to chat apps, search engines and AI assistants, which do not run
//! the web app.

use std::fmt::Write;

use axum::http::{HeaderMap, Uri, header};
use serde_json::json;

use crate::config::Config;
use crate::room::protocol::LANGUAGES;

const SOURCE: &str = "https://github.com/emreocell/Open-Translate-Meet";
const NAME: &str = "Open Translate Meet";
const LINE: &str = "Video meetings with a live interpreter for everyone. Pick your language, talk \
    the way you always do, and hear and read the others in your own.";
/// The place in `index.html` for the tags below
const MARK: &str = "<!-- about -->";

/// The address people know this server by, such as `https://meet.example.com`. Without a domain
/// only the request tells it, and there anybody can write anything.
pub fn origin(config: &Config, headers: &HeaderMap, uri: &Uri) -> Option<String> {
    if let Some(domain) = &config.domain {
        return Some(format!("https://{domain}"));
    }
    let host = match uri.authority() {
        Some(host) => host.as_str(),
        None => headers.get(header::HOST)?.to_str().ok()?,
    };
    let fits = |b: u8| b.is_ascii_alphanumeric() || b"-.:[]".contains(&b);
    if host.is_empty() || host.len() > 255 || !host.bytes().all(fits) {
        return None;
    }
    let proxy = headers.get("x-forwarded-proto").filter(|_| {
        // The same ones that may say where a visitor comes from
        config.trust_proxy || config.tunneling() || config.tailscale
    });
    let secure = config.https() || proxy.is_some_and(|p| p == "https");
    Some(format!("http{}://{host}", if secure { "s" } else { "" }))
}

fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

/// Fills the page for whoever reads it without running it. An invitation says what it is, but never
/// the name of the meeting: a chat app fetches it for everybody who sees the link.
pub fn fill(html: &str, config: &Config, origin: Option<&str>, invitation: bool) -> String {
    let brand = &config.brand;
    let (title, text) = if invitation {
        (format!("Join the meeting · {brand}"), LINE)
    } else {
        (
            format!("{brand}: video meetings with a live interpreter"),
            LINE,
        )
    };
    let mut tags = String::new();
    let mut tag = |kind: &str, name: &str, content: &str| {
        let content = escape(content);
        let _ = writeln!(tags, r#"<meta {kind}="{name}" content="{content}" />"#);
    };
    tag("property", "og:type", "website");
    tag("property", "og:site_name", brand);
    tag("property", "og:title", &title);
    tag("property", "og:description", text);
    // The picture shows our own name.
    let picture = origin.filter(|_| brand == NAME);
    let card = if picture.is_some() {
        "summary_large_image"
    } else {
        "summary"
    };
    tag("name", "twitter:card", card);
    if let Some(origin) = picture {
        tag("property", "og:image", &format!("{origin}/social.jpg"));
        tag("property", "og:image:width", "1280");
        tag("property", "og:image:height", "640");
        tag(
            "property",
            "og:image:alt",
            "A video meeting in several languages",
        );
    }
    if let Some(origin) = origin.filter(|_| !invitation) {
        tag("property", "og:url", &format!("{origin}/"));
        let about = json!({
            "@context": "https://schema.org",
            "@type": "WebApplication",
            "name": brand,
            "url": format!("{origin}/"),
            "description": LINE,
            "applicationCategory": "CommunicationApplication",
            "operatingSystem": "Any",
            "browserRequirements": "Requires a current browser with WebRTC",
            "offers": { "@type": "Offer", "price": "0", "priceCurrency": "USD" },
            "isBasedOn": SOURCE,
            "featureList": [
                "Live interpretation of speech",
                "Captions, transcript and notes in every listener's language",
                "Translated chat",
                "Screen sharing",
                "AI agents can join over MCP",
            ],
        });
        // Nothing in it may end the script element.
        let about = about.to_string().replace('<', "\\u003c");
        let _ = writeln!(tags, r#"<link rel="canonical" href="{origin}/" />"#);
        let _ = writeln!(
            tags,
            r#"<script type="application/ld+json">{about}</script>"#
        );
    }
    let old = format!("<title>{NAME}</title>");
    html.replacen(&old, &format!("<title>{}</title>", escape(&title)), 1)
        .replacen(MARK, &tags, 1)
}

/// Meetings are not listed here. Their pages say themselves that nobody may keep them.
pub fn robots(origin: Option<&str>) -> String {
    let mut text = "User-agent: *\nDisallow: /api/\nDisallow: /mcp\n".to_string();
    if let Some(origin) = origin {
        let _ = write!(text, "\nSitemap: {origin}/sitemap.xml\n");
    }
    text
}

pub fn sitemap(origin: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n  \
         <url><loc>{origin}/</loc></url>\n</urlset>\n"
    )
}

/// For AI assistants, see llmstxt.org.
pub fn llms(config: &Config, origin: Option<&str>) -> String {
    let brand = &config.brand;
    let origin = origin.unwrap_or_default();
    let count = LANGUAGES.len();
    let mut text = format!(
        "# {brand}\n\n> {LINE}\n\n\
         This is a server of Open Translate Meet, free software for video meetings. Everybody \
         speaks their own language. The others hear an interpreter and read captions in theirs. \
         {count} languages can be spoken and heard.\n\n\
         ## How to use it\n\n"
    );
    if config.create_key.is_some() {
        text.push_str("- Starting a meeting here takes a key from whoever runs this server.\n");
    } else {
        let _ = writeln!(
            text,
            "- Start a meeting: open [{origin}/]({origin}/), pick a language and press Start a \
             meeting. It takes no account and no installation, and costs nothing."
        );
    }
    text.push_str(
        "- Invite people: send them the link of the meeting. They open it in a browser on a \
         computer or a phone.\n\
         - In the meeting: captions, transcript, notes, translated chat, screen sharing, \
         recording for the host, a waiting room and a password.\n",
    );
    if let Some(booking) = &config.booking_url {
        let _ = writeln!(
            text,
            "- Book a meeting with the owner: [{booking}]({booking})"
        );
    }
    let _ = write!(
        text,
        "\n## AI agents\n\n\
         - An AI can take part like a person, over MCP at {origin}/mcp. The host makes a key for it \
         in the meeting under Invite an AI.\n\
         - Voice bots use a plain WebSocket: [documentation]({SOURCE}/blob/main/docs/BOTS.md)\n\n\
         ## More\n\n\
         - [Source code and how to run your own server]({SOURCE})\n\
         - [Security and privacy]({SOURCE}/blob/main/SECURITY.md)\n"
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::tests::load;

    fn asked(pairs: &[(&str, &str)]) -> HeaderMap {
        let pair = |(n, v): &(&str, &str)| -> (header::HeaderName, header::HeaderValue) {
            (n.parse().unwrap(), v.parse().unwrap())
        };
        pairs.iter().map(pair).collect()
    }

    #[test]
    fn the_address_comes_from_who_may_say_it() {
        let uri = Uri::from_static("/");
        let host = asked(&[("host", "meet.example.com"), ("x-forwarded-proto", "https")]);
        let of = |file: &str, headers: &HeaderMap| origin(&load(file, &[], &[]), headers, &uri);
        let found = of("OTM_TRUST_PROXY=true", &host);
        assert_eq!(found.as_deref(), Some("https://meet.example.com"));
        let found = of("", &host);
        assert_eq!(found.as_deref(), Some("http://meet.example.com"));
        let found = of("OTM_DOMAIN=a.example", &host);
        assert_eq!(found.as_deref(), Some("https://a.example"));
        for bad in ["a\"><script>", "a/b", "a b", ""] {
            assert_eq!(of("", &asked(&[("host", bad)])), None, "{bad}");
        }
        assert_eq!(of("", &HeaderMap::new()), None);
    }

    #[test]
    fn a_page_says_what_it_is_and_an_invitation_keeps_quiet() {
        let html = format!("<head><title>{NAME}</title>{MARK}</head>");
        let here = Some("https://meet.example.com");
        let start = fill(&html, &load("", &[], &[]), here, false);
        assert!(start.contains(r#"content="https://meet.example.com/social.jpg""#));
        assert!(start.contains("application/ld+json") && !start.contains(MARK));
        let room = fill(&html, &load("", &[], &[]), here, true);
        assert!(room.contains("Join the meeting") && !room.contains("ld+json"));
        assert!(!room.contains("og:url"));

        let mut odd = load("", &[], &[]);
        odd.brand = "</script><b>\"A&B\"".into();
        let page = fill(&html, &odd, here, false);
        assert!(!page.contains("<b>") && !page.contains("social.jpg"));
        assert_eq!(page.matches("</script>").count(), 1);
    }
}
