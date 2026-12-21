//! Book names: ComicInfo.xml first, then the filename.

use quick_xml::events::Event;

#[derive(Debug, Default, PartialEq, Eq, Clone)]
pub struct Meta {
    pub title: String,
    pub series: Option<String>,
    pub issue: Option<String>,
    pub volume: Option<String>,
    pub authors: Option<String>,
    pub manga: bool,
}

#[derive(Debug, Default)]
pub struct ComicInfo {
    title: Option<String>,
    series: Option<String>,
    number: Option<String>,
    volume: Option<String>,
    writer: Option<String>,
    penciller: Option<String>,
    manga: bool,
}

pub fn parse_comicinfo(bytes: &[u8]) -> ComicInfo {
    let text = match bytes {
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let mut reader = quick_xml::Reader::from_str(&text);
    let mut info = ComicInfo::default();
    let mut depth = 0usize;
    let mut tag = String::new();
    let mut value = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                depth += 1;
                if depth == 2 {
                    tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                    value.clear();
                }
            }
            Ok(Event::Text(t)) if depth == 2 => value.push_str(&t.decode().unwrap_or_default()),
            Ok(Event::CData(t)) if depth == 2 => value.push_str(&t.decode().unwrap_or_default()),
            // "&amp;" and friends arrive as their own events.
            Ok(Event::GeneralRef(r)) if depth == 2 => {
                if let Ok(Some(c)) = r.resolve_char_ref() {
                    value.push(c);
                } else {
                    value.push_str(match r.decode().unwrap_or_default().as_ref() {
                        "amp" => "&",
                        "lt" => "<",
                        "gt" => ">",
                        "quot" => "\"",
                        "apos" => "'",
                        _ => "",
                    });
                }
            }
            Ok(Event::End(_)) => {
                if depth == 2 {
                    info.set(&tag, value.trim());
                }
                depth = depth.saturating_sub(1);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    info
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&c| unit(c)).collect();
    String::from_utf16_lossy(&units)
}

impl ComicInfo {
    fn set(&mut self, tag: &str, value: &str) {
        // ComicRack writes -1 for "unknown".
        if value.is_empty() || value == "-1" {
            return;
        }
        let v = Some(value.to_owned());
        match tag {
            "Title" => self.title = v,
            "Series" => self.series = v,
            "Number" => self.number = v,
            "Volume" => self.volume = v,
            "Writer" => self.writer = v,
            "Penciller" => self.penciller = v,
            "Manga" => self.manga = value == "Yes" || value == "YesAndRightToLeft",
            _ => {}
        }
    }
}

/// Combines ComicInfo (when present) with what the filename says.
pub fn describe(stem: &str, info: Option<ComicInfo>) -> Meta {
    let name = parse_filename(stem);
    let info = info.unwrap_or_default();
    let series = info.series.or(name.series);
    let mut authors: Vec<&str> = Vec::new();
    for list in [&info.writer, &info.penciller].into_iter().flatten() {
        for a in list.split(',').map(str::trim).filter(|a| !a.is_empty()) {
            if !authors.contains(&a) {
                authors.push(a);
            }
        }
    }
    Meta {
        title: series.clone().or(info.title).unwrap_or(name.title),
        series,
        issue: info.number.or(name.issue),
        volume: info.volume.or(name.volume),
        authors: (!authors.is_empty()).then(|| authors.join(", ")),
        manga: info.manga,
    }
}

/// Drops "(2024)", "[group]" and "{...}" tags and tidies separators.
fn clean(stem: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in stem.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            }
            '_' if depth == 0 => out.push(' '),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    // "Moth.Signal.003" uses dots as spaces; "12.5" keeps its dot.
    if !out.trim().contains(' ') {
        let chars: Vec<char> = out.chars().collect();
        out = chars
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let decimal = i > 0
                    && chars[i - 1].is_ascii_digit()
                    && chars.get(i + 1).is_some_and(char::is_ascii_digit);
                if c == '.' && !decimal {
                    ' '
                } else {
                    c
                }
            })
            .collect();
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = joined.trim_matches([' ', '-']);
    if trimmed.is_empty() {
        stem.trim().to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// "003" -> "3", "012.5" -> "12.5"; None if not a number.
fn number(s: &str) -> Option<String> {
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    let digits = |d: &str| !d.is_empty() && d.len() <= 6 && d.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !frac.is_none_or(digits) {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    Some(match frac {
        Some(f) => format!("{whole}.{f}"),
        None => whole.to_owned(),
    })
}

pub fn parse_filename(stem: &str) -> Meta {
    let title = clean(stem);
    let tokens: Vec<&str> = title.split(' ').collect();
    let lower: Vec<String> = tokens
        .iter()
        .map(|t| t.trim_end_matches(',').to_lowercase())
        .collect();
    let mut volume = None;
    let mut issue = None;
    let mut first_marker = tokens.len();

    let mut i = 0;
    while i < lower.len() {
        let t = lower[i].as_str();
        let next = lower.get(i + 1).and_then(|n| number(n));
        let mut used = 0;
        if matches!(t, "vol" | "vol." | "volume" | "cilt") && next.is_some() {
            volume = next;
            used = 2;
        } else if let Some(n) = t
            .strip_prefix("vol.")
            .or_else(|| t.strip_prefix('v'))
            .and_then(number)
        {
            volume = Some(n);
            used = 1;
        } else if matches!(
            t,
            "#" | "ch" | "ch." | "chapter" | "issue" | "no." | "sayı" | "sayi" | "bölüm"
        ) && next.is_some()
        {
            issue = next;
            used = 2;
        } else if let Some(n) = t
            .strip_prefix('#')
            .or_else(|| t.strip_prefix('c').filter(|d| d.len() >= 3))
            .and_then(number)
        {
            issue = Some(n);
            used = 1;
        }
        if used > 0 {
            first_marker = first_marker.min(i);
        }
        i += used.max(1);
    }

    if issue.is_none() {
        // A bare number: at the end, or zero-padded and followed by " - Subtitle".
        let found = (1..lower.len()).rev().find_map(|i| {
            let t = lower[i].as_str();
            let n = number(t)?;
            let taken = matches!(
                lower[i - 1].as_str(),
                "vol" | "vol." | "volume" | "cilt"
            );
            let year = t.len() == 4 && (t.starts_with("19") || t.starts_with("20"));
            let last = i + 1 == lower.len() && !year;
            let padded = t.len() > 1 && t.starts_with('0') && lower.get(i + 1).is_some_and(|n| n == "-");
            (!taken && (last || padded)).then_some((i, n))
        });
        if let Some((i, n)) = found {
            issue = Some(n);
            first_marker = first_marker.min(i);
        }
    }

    let series = (issue.is_some() || volume.is_some())
        .then(|| {
            tokens[..first_marker]
                .join(" ")
                .trim_matches([' ', '-', '–', ',', ':'])
                .to_owned()
        })
        .filter(|s| !s.is_empty());
    Meta {
        title: series.clone().unwrap_or(title),
        series,
        issue,
        volume,
        authors: None,
        manga: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filename_table() {
        type Row = (&'static str, &'static str, Option<&'static str>, Option<&'static str>, Option<&'static str>);
        // file stem, title, series, issue, volume
        let table: &[Row] = &[
            ("Moth Signal 003 (2024) (Digital)", "Moth Signal", Some("Moth Signal"), Some("3"), None),
            ("Berserk v01", "Berserk", Some("Berserk"), None, Some("1")),
            ("Akira Vol. 2", "Akira", Some("Akira"), None, Some("2")),
            ("Saga #12", "Saga", Some("Saga"), Some("12"), None),
            ("X-Men - 05", "X-Men", Some("X-Men"), Some("5"), None),
            ("100 Bullets 001", "100 Bullets", Some("100 Bullets"), Some("1"), None),
            ("Invincible 012.5 (of 20) [group]", "Invincible", Some("Invincible"), Some("12.5"), None),
            ("Monster v02 005", "Monster", Some("Monster"), Some("5"), Some("2")),
            ("Vinland_Saga_c012", "Vinland Saga", Some("Vinland Saga"), Some("12"), None),
            ("Moth.Signal.004.(2024)", "Moth Signal", Some("Moth Signal"), Some("4"), None),
            ("Akira 01 - Tetsuo", "Akira", Some("Akira"), Some("1"), None),
            ("Kara Şövalye İntikamı 07", "Kara Şövalye İntikamı", Some("Kara Şövalye İntikamı"), Some("7"), None),
            ("Teks Cilt 3", "Teks", Some("Teks"), None, Some("3")),
            ("Zagor Sayı 41", "Zagor", Some("Zagor"), Some("41"), None),
            ("Batman - Year One", "Batman - Year One", None, None, None),
            ("Spider-Man 2099", "Spider-Man 2099", None, None, None),
            ("1984", "1984", None, None, None),
            ("v03", "v03", None, None, Some("3")),
            ("(2024)", "(2024)", None, None, None),
        ];
        for &(stem, title, series, issue, volume) in table {
            let m = parse_filename(stem);
            assert_eq!(
                (m.title.as_str(), m.series.as_deref(), m.issue.as_deref(), m.volume.as_deref()),
                (title, series, issue, volume),
                "{stem}"
            );
        }
    }

    #[test]
    fn comicinfo_fields() {
        let xml = "<?xml version=\"1.0\"?><ComicInfo><Title>Night</Title><Series>Tom &amp; Jerry &#350;</Series>\
            <Number>4</Number><Volume>-1</Volume><Writer>Ayşe, Bo</Writer><Penciller>Bo</Penciller>\
            <Manga>YesAndRightToLeft</Manga><Pages><Page Image=\"0\"/></Pages></ComicInfo>";
        let m = describe("x v02", Some(parse_comicinfo(xml.as_bytes())));
        assert_eq!(m.title, "Tom & Jerry Ş");
        assert_eq!(m.issue.as_deref(), Some("4"));
        assert_eq!(m.volume.as_deref(), Some("2"));
        assert_eq!(m.authors.as_deref(), Some("Ayşe, Bo"));
        assert!(m.manga);

        let mut wide = vec![0xff, 0xfe];
        wide.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(describe("x", Some(parse_comicinfo(&wide))).title, "Tom & Jerry Ş");

        let broken = describe("Real Name 2", Some(parse_comicinfo(b"<ComicInfo><Series>")));
        assert_eq!(broken.title, "Real Name");
    }
}
