//! Which files may pass, and under which name. What is inside decides, and the name has to fit.
//! Nothing gets unpacked. Of a package only its table of contents is read.

use super::Refusal;
use crate::room::clean;

const NAME: usize = 80;
/// Pictures of more pixels than this could take a browser down that shows them.
const PIXELS: u64 = 50_000_000;
const SIDE: u32 = 16_384;
/// A document has far fewer parts, and takes far less space once it is unpacked.
const PARTS: usize = 10_000;
const UNPACKED: u64 = 1 << 30;

#[derive(Debug, PartialEq)]
pub struct Checked {
    pub name: String,
    pub mime: &'static str,
    /// Width and height of a picture
    pub size: Option<(u32, u32)>,
}

pub fn check(name: &str, data: &[u8]) -> Result<Checked, Refusal> {
    let (stem, end) = tidy(name);
    if data.is_empty() {
        return Err(Refusal::Empty);
    }
    let checked = |end: &str, mime, size| Checked {
        name: format!("{stem}.{end}"),
        mime,
        size,
    };
    if let Some(picture) = picture(data) {
        // People rename pictures without converting them, so here the right ending is put back.
        if !matches!(&*end, "" | "png" | "jpg" | "jpeg" | "webp" | "gif") {
            return Err(Refusal::Kind);
        }
        let (width, height) = picture.size;
        if width > SIDE || height > SIDE || u64::from(width) * u64::from(height) > PIXELS {
            return Err(Refusal::TooLarge);
        }
        let end = match picture.end {
            "jpg" if end == "jpeg" => "jpeg",
            right => right,
        };
        return Ok(checked(end, picture.mime, Some(picture.size)));
    }
    let mime = document(&end, data)?;
    Ok(checked(&end, mime, None))
}

/// The name without its ending, and the ending in small letters. Folders, and characters that could
/// make a name look like another one, are gone.
fn tidy(name: &str) -> (String, String) {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let invisible = |c: &char| matches!(c, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{2028}'..='\u{2029}' | '\u{E0000}'..='\u{E007F}');
    let name: String = clean(name, usize::MAX)
        .chars()
        .filter(|c| !invisible(c))
        .map(|c| if r#"<>:"|?*"#.contains(c) { '_' } else { c })
        .collect();
    let name = name.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    let stem: String = stem.trim().chars().take(NAME).collect();
    let stem = if stem.is_empty() { "file" } else { &stem };
    (stem.into(), end.to_ascii_lowercase())
}

struct Picture {
    end: &'static str,
    mime: &'static str,
    size: (u32, u32),
}

/// The bytes from `at` on, when there are that many
fn part<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at.checked_add(N)?)?.try_into().ok()
}
fn le16(data: &[u8], at: usize) -> Option<u32> {
    part(data, at).map(|b| u16::from_le_bytes(b).into())
}
fn le32(data: &[u8], at: usize) -> Option<u32> {
    part(data, at).map(u32::from_le_bytes)
}
fn be16(data: &[u8], at: usize) -> Option<u32> {
    part(data, at).map(|b| u16::from_be_bytes(b).into())
}

fn picture(data: &[u8]) -> Option<Picture> {
    let (end, mime, size) = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let side = |at| part(data, at).map(u32::from_be_bytes);
        let size = (data.get(12..16)? == b"IHDR").then_some((side(16)?, side(20)?))?;
        ("png", "image/png", size)
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        ("gif", "image/gif", (le16(data, 6)?, le16(data, 8)?))
    } else if data.starts_with(b"RIFF") && data.get(8..12)? == b"WEBP" {
        ("webp", "image/webp", webp(data)?)
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("jpg", "image/jpeg", jpeg(data)?)
    } else {
        return None;
    };
    (size.0 > 0 && size.1 > 0).then_some(Picture { end, mime, size })
}

fn webp(data: &[u8]) -> Option<(u32, u32)> {
    match data.get(12..16)? {
        // Three bytes each, and one less than the length of the side
        b"VP8X" => {
            let side = |at: usize| le32(data, at - 1).map(|n| (n >> 8) + 1);
            Some((side(24)?, side(27)?))
        }
        b"VP8L" if *data.get(20)? == 0x2F => {
            let bits = le32(data, 21)?;
            Some(((bits & 0x3FFF) + 1, (bits >> 14 & 0x3FFF) + 1))
        }
        b"VP8 " if data.get(23..26)? == [0x9D, 0x01, 0x2A] => {
            Some((le16(data, 26)? & 0x3FFF, le16(data, 28)? & 0x3FFF))
        }
        _ => None,
    }
}

/// Goes from part to part until the one that holds the size.
fn jpeg(data: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        if *data.get(at)? != 0xFF {
            return None;
        }
        match *data.get(at + 1)? {
            0xFF => at += 1,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Some((be16(data, at + 7)?, be16(data, at + 5)?));
            }
            // The picture itself begins, or something is wrong.
            0x00 | 0x01 | 0xD0..=0xDA => return None,
            _ => at += 2 + be16(data, at + 2)?.max(2) as usize,
        }
    }
}

fn document(end: &str, data: &[u8]) -> Result<&'static str, Refusal> {
    let sure = |ok: bool, mime| ok.then_some(mime).ok_or(Refusal::Kind);
    match end {
        "pdf" => sure(data.starts_with(b"%PDF-"), "application/pdf"),
        "txt" => sure(is_text(data), "text/plain"),
        "csv" => sure(is_text(data), "text/csv"),
        "md" => sure(is_text(data), "text/markdown"),
        "mp3" => sure(is_mp3(data), "audio/mpeg"),
        "m4a" => sure(is_mp4(data), "audio/mp4"),
        "mp4" => sure(is_mp4(data), "video/mp4"),
        "webm" => {
            let head = &data[..data.len().min(64)];
            let ok = head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) && holds(head, b"webm");
            sure(ok, "video/webm")
        }
        _ => office(end, data),
    }
}

/// Whether the bytes hold this word, in small or capital letters
fn holds(data: &[u8], word: &[u8]) -> bool {
    data.windows(word.len())
        .any(|w| w.eq_ignore_ascii_case(word))
}

/// Text in any encoding that keeps the plain letters. Excel still writes lists in old ones. What
/// begins like a script or a web page is refused, although it would only open in an editor.
fn is_text(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let plain = |b: &u8| *b >= b' ' && *b != 0x7F || matches!(b, b'\t' | b'\n' | b'\r' | 0x0C);
    let start = data.trim_ascii_start();
    let runs: [&[u8]; 7] = [
        b"#!",
        b"<!doctype",
        b"<html",
        b"<script",
        b"<svg",
        b"<?xml",
        b"<?php",
    ];
    let begins = |word: &&[u8]| {
        start
            .get(..word.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(word))
    };
    data.iter().all(plain) && !runs.iter().any(begins)
}

fn is_mp3(data: &[u8]) -> bool {
    // A tag, or the first piece of sound: layer 3, with a bit rate and a sample rate that exist
    data.starts_with(b"ID3")
        || matches!(data, [0xFF, b, c, ..] if b & 0xE0 == 0xE0 && b >> 1 & 3 == 1 && c >> 4 != 15 && c >> 2 & 3 != 3)
}

fn is_mp4(data: &[u8]) -> bool {
    const BRANDS: [&[u8; 4]; 15] = [
        b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"mp41", b"mp42", b"avc1", b"dash",
        b"MSNV", b"M4A ", b"M4B ", b"M4V ", b"mp71",
    ];
    data.get(4..8) == Some(b"ftyp") && part(data, 8).is_some_and(|brand| BRANDS.contains(&&brand))
}

/// Office documents are zip packages. What belongs into one has to be there, and nothing that runs.
fn office(end: &str, data: &[u8]) -> Result<&'static str, Refusal> {
    let (mime, folder) = match end {
        "docx" => (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Some("word/"),
        ),
        "xlsx" => (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Some("xl/"),
        ),
        "pptx" => (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            Some("ppt/"),
        ),
        "odt" => ("application/vnd.oasis.opendocument.text", None),
        "ods" => ("application/vnd.oasis.opendocument.spreadsheet", None),
        "odp" => ("application/vnd.oasis.opendocument.presentation", None),
        _ => return Err(Refusal::Kind),
    };
    let names = contents(data).ok_or(Refusal::Kind)?;
    let fits = match folder {
        Some(folder) => {
            names.iter().any(|n| n == "[content_types].xml")
                && names.iter().any(|n| n.starts_with(folder))
        }
        None => is_open_document(data, mime),
    };
    if !fits {
        return Err(Refusal::Kind);
    }
    let runs = |name: &String| {
        let words = [
            "vbaproject",
            "vbadata",
            "activex",
            "macrosheets",
            "oleobject",
        ];
        let ends = [".docm", ".xlsm", ".pptm", ".xlsb", ".exe"];
        words.iter().any(|word| name.contains(word))
            || ends.iter().any(|end| name.ends_with(end))
            || ["basic/", "scripts/"].iter().any(|f| name.starts_with(f))
    };
    // A name that the table of contents leaves out still stands in front of its part.
    if names.iter().any(runs) || holds(data, b"vbaproject") {
        return Err(Refusal::Macros);
    }
    Ok(mime)
}

/// Its first part says what it is, without being packed.
fn is_open_document(data: &[u8], mime: &str) -> bool {
    let start = 38 + le16(data, 28).unwrap_or(0) as usize;
    data.get(30..38) == Some(b"mimetype")
        && le32(data, 18) == Some(mime.len() as u32)
        && data.get(start..start + mime.len()) == Some(mime.as_bytes())
}

/// The names in a zip package, in small letters. Nothing when it is not a plain one from its first
/// byte to its last, because programs could read such a package in different ways.
fn contents(data: &[u8]) -> Option<Vec<String>> {
    const END: usize = 22;
    if !data.starts_with(b"PK\x03\x04") {
        return None;
    }
    let last = data.len().checked_sub(END)?;
    // A comment of up to 64 KB may follow.
    let end = (last.saturating_sub(0xFFFF)..=last).rev().find(|&at| {
        data[at..].starts_with(b"PK\x05\x06")
            && le16(data, at + 20).is_some_and(|comment| at + END + comment as usize == data.len())
    })?;
    let count = le16(data, end + 10)? as usize;
    let mut at = le32(data, end + 16)? as usize;
    if count > PARTS || at.checked_add(le32(data, end + 12)? as usize)? != end {
        return None;
    }
    let mut names = Vec::with_capacity(count);
    let mut unpacked = 0;
    for _ in 0..count {
        let head = data.get(at..end)?;
        let encrypted = le16(head, 8)? & 1 == 1;
        if !head.starts_with(b"PK\x01\x02") || encrypted {
            return None;
        }
        unpacked += u64::from(le32(head, 24)?);
        let [name, extra, comment] = [28, 30, 32].map(|at| le16(head, at).map(|n| n as usize));
        let name = head.get(46..46 + name?)?;
        at += 46 + name.len() + extra? + comment?;
        let name = String::from_utf8_lossy(name).to_lowercase();
        names.push(name.replace('\\', "/"));
    }
    (at == end && unpacked <= UNPACKED).then_some(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_what_could_deceive() {
        let name = |name: &str| {
            let (stem, end) = tidy(name);
            format!("{stem}.{end}")
        };
        assert_eq!(name("C:\\fakepath\\My Plan.PDF"), "My Plan.pdf");
        assert_eq!(name("../../etc/passwd.txt"), "passwd.txt");
        // Would read "invoiceexe.pdf"
        assert_eq!(name("invoice\u{202E}fdp.exe"), "invoicefdp.exe");
        assert_eq!(name("a.pdf\u{200B}\u{61C}.exe"), "a.pdf.exe");
        assert_eq!(name("a\r\nX-Evil: 1.txt"), "aX-Evil_ 1.txt");
        assert_eq!(name("a.pdf. . "), "a.pdf");
        assert_eq!(name(".txt"), "txt.");
        assert_eq!(name("  .  "), "file.");
        assert_eq!(name("\" .txt"), "_.txt");
        let long = name(&format!("{}.txt", "ğ".repeat(500)));
        assert_eq!((long.chars().count(), long.ends_with(".txt")), (84, true));
    }

    #[test]
    fn pictures_are_known_by_their_bytes() {
        let size = |data: &[u8]| picture(data).map(|p| (p.end, p.size));
        let gif = b"GIF89a\x40\x01\xF0\0\0\0";
        assert_eq!(size(gif), Some(("gif", (320, 240))));
        let jpeg = b"\xFF\xD8\xFF\xE0\0\x04ab\xFF\xFF\xC2\0\x11\x08\0\xF0\x01\x40\x03";
        assert_eq!(size(jpeg), Some(("jpg", (320, 240))));
        let lossy = b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0abc\x9D\x01\x2A\x40\x01\xF0\0";
        assert_eq!(size(lossy), Some(("webp", (320, 240))));
        let lossless = b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2F\x3F\xC1\x3B\0";
        assert_eq!(size(lossless), Some(("webp", (320, 240))));
        let extended = b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0\x3F\x01\0\xEF\0\0";
        assert_eq!(size(extended), Some(("webp", (320, 240))));
        // Every piece of one is nothing, and no reason to fall over.
        for whole in [&gif[..], jpeg, lossy, lossless, extended] {
            (0..9).for_each(|n| assert_eq!(size(&whole[..n]), None));
            for n in 9..whole.len() {
                let _ = size(&whole[..n]);
            }
        }
        assert_eq!(size(b"\xFF\xD8\xFF\xD8\xFF\xD8"), None);
        let checked = check("holiday.png", jpeg).unwrap();
        assert_eq!(
            (&*checked.name, checked.mime),
            ("holiday.jpg", "image/jpeg")
        );
        assert_eq!(check("IMG.JPEG", jpeg).unwrap().name, "IMG.jpeg");
        assert_eq!(check("pasted", jpeg).unwrap().name, "pasted.jpg");
    }

    #[test]
    fn a_damaged_package_is_no_document() {
        let mut package = b"PK\x03\x04".to_vec();
        package.extend([0; 40]);
        package.extend(b"PK\x05\x06\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\0\0");
        assert_eq!(contents(&package), None);
        assert_eq!(contents(b"PK\x03\x04"), None);
        // Claims one part and has none
        let at = package.len() - 14;
        package[at..].copy_from_slice(b"\x01\0\x01\0\0\0\0\0\x2C\0\0\0\0\0");
        assert_eq!(contents(&package), None);
        package[at..at + 4].fill(0);
        assert_eq!(contents(&package), Some(vec![]));
        package.push(b'!');
        assert_eq!(contents(&package), None, "something follows its end");
    }

    #[test]
    fn sound_and_film_are_told_from_noise() {
        assert!(is_mp3(&[0xFF, 0xFB, 0x90, 0x64]) && is_mp3(b"ID3\x03"));
        assert!(!is_mp3(&[0xFF, 0xFF, 0xFF, 0xFF]) && !is_mp3(&[0xFF, 0xFE, b'a', 0]));
        assert!(!is_mp4(b"\0\0\0\x18ftypheic") && !is_mp4(b"\0\0\0\x18ftyp"));
        let webm = [&[0x1A, 0x45, 0xDF, 0xA3, 0x9F][..], b"\x42\x82\x84webm"].concat();
        assert_eq!(document("webm", &webm), Ok("video/webm"));
        assert_eq!(document("webm", &webm[..6]), Err(Refusal::Kind));
    }
}
