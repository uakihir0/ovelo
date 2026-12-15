//! Host implementation of feeder's gomobile feed parser
//! (`gofeedandroid.Gofeedandroid.parseBodyBytes/parseBodyString`).
//!
//! Feeder parses RSS/Atom through a Go library (gofeed) compiled into
//! libgojni.so. Executing the full Go runtime needs raw-syscall
//! interposition that does not exist yet (cont.7495), so the JNI bridge
//! function is implemented host-side instead: parse the XML with
//! quick-xml and emit the exact JSON shape gofeed serializes, which the
//! app then deserializes with moshi. The JSON schema is documented in
//! feeder's GoFeed.kt — field names match the gofeed struct tags
//! (`title,omitempty` style: absent when empty).

use crate::jdk::{arr, i32v, sv};
use crate::value::{Obj, V};
use crate::{Rt, Vm};

fn json_escape(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_str_field(out: &mut String, key: &str, val: &Option<String>, first: &mut bool) {
    if let Some(v) = val {
        if v.is_empty() {
            return;
        }
        if !*first {
            out.push(',');
        }
        *first = false;
        json_escape(key, out);
        out.push(':');
        json_escape(v, out);
    }
}

fn month_num(m: &str) -> Option<u32> {
    Some(match m.to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    })
}

/// Normalize common feed date shapes to RFC3339. RSS pubDates are
/// RFC822-ish ("Mon, 02 Jan 2006 15:04:05 -0700", weekday optional,
/// zone as ±HHMM or a small set of named zones); Atom uses RFC3339
/// already. Returns None when the shape is unrecognized — gofeed
/// likewise leaves *Parsed nil then.
fn parse_feed_date(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // RFC3339 passthrough: 2006-01-02T15:04:05Z / +09:00 / with or
    // without fractional seconds.
    if s.len() >= 20 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' && s.as_bytes()[10] == b'T' {
        return Some(s.to_string());
    }
    // RFC822 family: strip optional "Www, " weekday prefix.
    let body = match s.find(", ") {
        Some(i) if i < 6 => s[i + 2..].trim(),
        _ => s,
    };
    let parts: Vec<&str> = body.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: u32 = parts[0].trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok()?;
    let month = month_num(parts[1])?;
    let year: i32 = parts[2].parse().ok()?;
    let year = if year < 100 {
        if year < 50 { year + 2000 } else { year + 1900 }
    } else {
        year
    };
    let timeparts: Vec<&str> = parts[3].split(':').collect();
    if timeparts.len() < 2 {
        return None;
    }
    let hh: u32 = timeparts[0].parse().ok()?;
    let mm: u32 = timeparts[1].parse().ok()?;
    let ss: u32 = if timeparts.len() > 2 {
        timeparts[2].parse().unwrap_or(0)
    } else {
        0
    };
    // Zone: ±HHMM numeric or a few named zones; default to UTC.
    let zone = parts.get(4).copied().unwrap_or("UT");
    let zone_out = if zone == "-0000" || zone == "+0000" {
        "Z".to_string()
    } else if zone.len() == 5 && (zone.starts_with('+') || zone.starts_with('-')) {
        format!("{}:{}", &zone[..3], &zone[3..])
    } else if matches!(zone, "UT" | "UTC" | "GMT" | "Z" | "z") {
        "Z".to_string()
    } else {
        // Named US zones gofeed's dateparse handles.
        match zone {
            "EST" => "-05:00".to_string(),
            "EDT" => "-04:00".to_string(),
            "CST" => "-06:00".to_string(),
            "CDT" => "-05:00".to_string(),
            "MST" => "-07:00".to_string(),
            "MDT" => "-06:00".to_string(),
            "PST" => "-08:00".to_string(),
            "PDT" => "-07:00".to_string(),
            _ => "Z".to_string(),
        }
    };
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{hh:02}:{mm:02}:{ss:02}{zone_out}"
    ))
}

#[derive(Default)]
struct Item {
    title: Option<String>,
    description: Option<String>,
    content: Option<String>,
    link: Option<String>,
    updated: Option<String>,
    published: Option<String>,
    author: Option<String>,
    guid: Option<String>,
    categories: Vec<String>,
    enclosures: Vec<(String, String, String)>,
}

#[derive(Default)]
struct Feed {
    title: Option<String>,
    description: Option<String>,
    link: Option<String>,
    updated: Option<String>,
    published: Option<String>,
    author: Option<String>,
    image_url: Option<String>,
    image_title: Option<String>,
    items: Vec<Item>,
    feed_type: &'static str,
    feed_version: String,
}

fn localname(tag: &str) -> &str {
    tag.rsplit(':').next().unwrap_or(tag)
}

fn parse_rss(xml: &str) -> Option<Feed> {
    use quick_xml::events::Event;
    use quick_xml::reader::Reader;
    let mut r = Reader::from_str(xml);
    let mut feed = Feed {
        feed_type: "rss",
        feed_version: String::new(),
        ..Default::default()
    };
    // path stack of element names for context
    let mut stack: Vec<String> = Vec::new();
    let mut cur_item: Option<Item> = None;
    let mut cur_text = String::new();
    let mut in_image = false;
    let mut saw_rss = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_string();
                if n == "rss" || n == "rdf:RDF" {
                    saw_rss = true;
                }
                if n == "image" && stack.last().map(|s| s.as_str()) == Some("channel") {
                    in_image = true;
                }
                if localname(&n) == "item" || n == "item" {
                    cur_item = Some(Item::default());
                }
                cur_text.clear();
                stack.push(n);
            }
            Ok(Event::Empty(e)) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let parent = stack.last().map(|s| s.as_str()).unwrap_or("");
                if localname(&n) == "enclosure" {
                    let mut url = String::new();
                    let mut length = String::new();
                    let mut ty = String::new();
                    for a in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
                        let v = String::from_utf8_lossy(&a.value).to_string();
                        match localname(&k) {
                            "url" => url = v,
                            "length" => length = v,
                            "type" => ty = v,
                            _ => {}
                        }
                    }
                    if let Some(it) = cur_item.as_mut() {
                        it.enclosures.push((url, length, ty));
                    }
                } else if localname(&n) == "link" && parent == "entry" {
                    // atom-style empty link inside rss is rare; ignore
                }
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.xml10_content() {
                    cur_text.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                // quick-xml delivers entity references as separate events —
                // without this arm &lt;p&gt; markup inside descriptions
                // silently loses its angle brackets.
                let r = String::from_utf8_lossy(e.as_ref()).to_string();
                let resolved = match r.as_str() {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "amp" => Some('&'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if r.starts_with("#x") || r.starts_with("#X") => {
                        u32::from_str_radix(&r[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if r.starts_with('#') => {
                        r[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(c) = resolved {
                    cur_text.push(c);
                }
            }
            Ok(Event::CData(e)) => {
                cur_text.push_str(&String::from_utf8_lossy(&e.into_inner()));
            }
            Ok(Event::End(e)) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let text = cur_text.trim().to_string();
                let parent = if stack.len() >= 2 {
                    stack[stack.len() - 2].clone()
                } else {
                    String::new()
                };
                let ln = localname(&n);
                if ln == "item" {
                    if let Some(it) = cur_item.take() {
                        feed.items.push(it);
                    }
                } else if let Some(it) = cur_item.as_mut() {
                    match (ln, n.as_str()) {
                        ("title", _) => it.title = Some(text),
                        ("link", _) => it.link = Some(text),
                        ("description", _) => it.description = Some(text),
                        ("encoded", "content:encoded") => it.content = Some(text),
                        ("creator", _) | ("author", _) => {
                            if it.author.is_none() {
                                it.author = Some(text)
                            }
                        }
                        ("guid", _) => it.guid = Some(text),
                        ("pubDate", _) => it.published = Some(text),
                        ("date", _) | ("updated", _) => it.updated = Some(text),
                        ("category", _)
                            if !text.is_empty() => {
                                it.categories.push(text)
                            }
                        _ => {}
                    }
                } else if parent == "channel" || stack.last().map(|s| s.as_str()) == Some("channel") {
                    match (ln, n.as_str()) {
                        ("title", _) if !in_image => feed.title = Some(text),
                        ("link", _) if !in_image => feed.link = Some(text),
                        ("description", _) if !in_image => feed.description = Some(text),
                        ("url", _) if in_image => feed.image_url = Some(text),
                        ("title", _) if in_image => feed.image_title = Some(text),
                        ("pubDate", _) => feed.published = Some(text),
                        ("lastBuildDate", _) | ("date", _) | ("updated", _) => {
                            feed.updated = Some(text)
                        }
                        ("creator", _) | ("managingEditor", _) => feed.author = Some(text),
                        _ => {}
                    }
                }
                if n == "image" {
                    in_image = false;
                }
                stack.pop();
                cur_text.clear();
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    if saw_rss && !feed.items.is_empty() || saw_rss && feed.title.is_some() {
        Some(feed)
    } else {
        None
    }
}

fn parse_atom(xml: &str) -> Option<Feed> {
    use quick_xml::events::Event;
    use quick_xml::reader::Reader;
    let mut r = Reader::from_str(xml);
    let mut feed = Feed {
        feed_type: "atom",
        feed_version: String::new(),
        ..Default::default()
    };
    let mut stack: Vec<String> = Vec::new();
    let mut cur_item: Option<Item> = None;
    let mut cur_text = String::new();
    let mut saw_feed = false;
    let mut in_author = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let ln = localname(&n).to_string();
                if ln == "feed" && stack.is_empty() {
                    saw_feed = true;
                }
                if ln == "entry" {
                    cur_item = Some(Item::default());
                }
                if ln == "author" {
                    in_author = true;
                }
                cur_text.clear();
                stack.push(ln);
            }
            Ok(Event::Empty(e)) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let ln = localname(&n);
                if ln == "link" {
                    let mut href = String::new();
                    let mut rel = String::from("alternate");
                    for a in e.attributes().flatten() {
                        let k = String::from_utf8_lossy(a.key.as_ref()).to_string();
                        let v = String::from_utf8_lossy(&a.value).to_string();
                        match k.as_str() {
                            "href" => href = v,
                            "rel" => rel = v,
                            _ => {}
                        }
                    }
                    if rel == "alternate" {
                        if let Some(it) = cur_item.as_mut() {
                            if it.link.is_none() {
                                it.link = Some(href)
                            }
                        } else if feed.link.is_none() {
                            feed.link = Some(href);
                        }
                    }
                }
            }
            Ok(Event::Text(e)) => {
                if let Ok(t) = e.xml10_content() {
                    cur_text.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(e)) => {
                // quick-xml delivers entity references as separate events —
                // without this arm &lt;p&gt; markup inside descriptions
                // silently loses its angle brackets.
                let r = String::from_utf8_lossy(e.as_ref()).to_string();
                let resolved = match r.as_str() {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "amp" => Some('&'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if r.starts_with("#x") || r.starts_with("#X") => {
                        u32::from_str_radix(&r[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if r.starts_with('#') => {
                        r[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(c) = resolved {
                    cur_text.push(c);
                }
            }
            Ok(Event::CData(e)) => {
                cur_text.push_str(&String::from_utf8_lossy(&e.into_inner()));
            }
            Ok(Event::End(e)) => {
                let n = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let ln = localname(&n);
                let text = cur_text.trim().to_string();
                if ln == "entry" {
                    if let Some(it) = cur_item.take() {
                        feed.items.push(it);
                    }
                } else if ln == "author" {
                    in_author = false;
                } else if ln == "name" && in_author {
                    if let Some(it) = cur_item.as_mut() {
                        it.author = Some(text);
                    } else {
                        feed.author = Some(text);
                    }
                } else if let Some(it) = cur_item.as_mut() {
                    match ln {
                        "title" => it.title = Some(text),
                        "summary" | "subtitle" => it.description = Some(text),
                        "content" => it.content = Some(text),
                        "id" => it.guid = Some(text),
                        "updated" => it.updated = Some(text),
                        "published" | "issued" => it.published = Some(text),
                        "category"
                            if !text.is_empty() => {
                                it.categories.push(text)
                            }
                        _ => {}
                    }
                } else {
                    match ln {
                        "title" => feed.title = Some(text),
                        "subtitle" | "tagline" => feed.description = Some(text),
                        "updated" | "modified" => feed.updated = Some(text),
                        "icon" | "logo"
                            if feed.image_url.is_none() => {
                                feed.image_url = Some(text)
                            }
                        _ => {}
                    }
                }
                stack.pop();
                cur_text.clear();
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    if saw_feed {
        Some(feed)
    } else {
        None
    }
}

fn feed_json(f: &Feed) -> String {
    let mut out = String::with_capacity(4096);
    out.push('{');
    let mut first = true;
    json_str_field(&mut out, "title", &f.title, &mut first);
    json_str_field(&mut out, "description", &f.description, &mut first);
    json_str_field(&mut out, "link", &f.link, &mut first);
    json_str_field(&mut out, "updated", &f.updated, &mut first);
    let upd_parsed = f.updated.as_deref().and_then(parse_feed_date);
    json_str_field(&mut out, "updatedParsed", &upd_parsed, &mut first);
    json_str_field(&mut out, "published", &f.published, &mut first);
    let pub_parsed = f.published.as_deref().and_then(parse_feed_date);
    json_str_field(&mut out, "publishedParsed", &pub_parsed, &mut first);
    if let Some(a) = &f.author {
        if !a.is_empty() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str("\"author\":{\"name\":");
            json_escape(a, &mut out);
            out.push('}');
        }
    }
    if let Some(u) = &f.image_url {
        if !u.is_empty() {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str("\"image\":{\"url\":");
            json_escape(u, &mut out);
            if let Some(t) = &f.image_title {
                out.push_str(",\"title\":");
                json_escape(t, &mut out);
            }
            out.push('}');
        }
    }
    // items array — gofeed always serializes it (no omitempty).
    if !first {
        out.push(',');
    }
    out.push_str("\"items\":[");
    let mut ifirst = true;
    for it in &f.items {
        if !ifirst {
            out.push(',');
        }
        ifirst = false;
        out.push('{');
        let mut ofirst = true;
        json_str_field(&mut out, "title", &it.title, &mut ofirst);
        json_str_field(&mut out, "description", &it.description, &mut ofirst);
        json_str_field(&mut out, "content", &it.content, &mut ofirst);
        json_str_field(&mut out, "link", &it.link, &mut ofirst);
        json_str_field(&mut out, "updated", &it.updated, &mut ofirst);
        let iup = it.updated.as_deref().and_then(parse_feed_date);
        json_str_field(&mut out, "updatedParsed", &iup, &mut ofirst);
        json_str_field(&mut out, "published", &it.published, &mut ofirst);
        let ipub = it.published.as_deref().and_then(parse_feed_date);
        json_str_field(&mut out, "publishedParsed", &ipub, &mut ofirst);
        if let Some(a) = &it.author {
            if !a.is_empty() {
                if !ofirst {
                    out.push(',');
                }
                ofirst = false;
                out.push_str("\"author\":{\"name\":");
                json_escape(a, &mut out);
                out.push('}');
            }
        }
        json_str_field(&mut out, "guid", &it.guid, &mut ofirst);
        if !it.categories.is_empty() {
            if !ofirst {
                out.push(',');
            }
            ofirst = false;
            out.push_str("\"categories\":[");
            for (i, c) in it.categories.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_escape(c, &mut out);
            }
            out.push(']');
        }
        if !it.enclosures.is_empty() {
            if !ofirst {
                out.push(',');
            }
            out.push_str("\"enclosures\":[");
            for (i, (u, l, t)) in it.enclosures.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('{');
                let mut efirst = true;
                json_str_field(&mut out, "url", &Some(u.clone()), &mut efirst);
                json_str_field(&mut out, "length", &Some(l.clone()), &mut efirst);
                json_str_field(&mut out, "type", &Some(t.clone()), &mut efirst);
                out.push('}');
            }
            out.push(']');
        }
        out.push('}');
    }
    out.push(']');
    out.push_str(",\"feedType\":");
    json_escape(f.feed_type, &mut out);
    out.push_str(",\"feedVersion\":");
    json_escape(&f.feed_version, &mut out);
    out.push('}');
    out
}

/// Parse feed bytes (RSS or Atom) and produce the gofeed JSON shape.
/// Returns None when the input is not a recognizable feed — mirroring
/// gofeed's failure (the JNI binding then returns null).
/// JSONFeed (jsonfeed.org v1/v1.1) — gofeed handles it natively, and
/// feeder accepts JSON feeds, so the host parser must too. Dates are
/// RFC3339 already; content_html is the rich content and content_text
/// the plain fallback, mirroring gofeed's mapping.
fn parse_jsonfeed(text: &str) -> Option<Feed> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let obj = v.as_object()?;
    let version = obj.get("version")?.as_str()?;
    if !version.contains("jsonfeed.org") {
        return None;
    }
    let gs = |o: &serde_json::Map<String, serde_json::Value>, k: &str| -> Option<String> {
        o.get(k).and_then(|x| x.as_str()).map(|s| s.to_string())
    };
    let mut feed = Feed {
        title: gs(obj, "title"),
        description: gs(obj, "description"),
        link: gs(obj, "home_page_url"),
        feed_type: "json",
        feed_version: version.to_string(),
        ..Default::default()
    };
    if feed.link.is_none() {
        feed.link = gs(obj, "feed_url");
    }
    feed.image_url = gs(obj, "icon").or_else(|| gs(obj, "favicon"));
    // authors array (v1.1) or singular author (v1)
    let author_name = |a: &serde_json::Value| -> Option<String> {
        a.get("name").and_then(|x| x.as_str()).map(|s| s.to_string())
    };
    if let Some(authors) = obj.get("authors").and_then(|x| x.as_array()) {
        feed.author = authors.first().and_then(author_name);
    }
    if feed.author.is_none() {
        feed.author = obj.get("author").and_then(author_name);
    }
    if let Some(items) = obj.get("items").and_then(|x| x.as_array()) {
        for iv in items {
            let Some(io) = iv.as_object() else { continue };
            let mut it = Item {
                guid: gs(io, "id"),
                title: gs(io, "title"),
                content: gs(io, "content_html"),
                description: gs(io, "content_text").or_else(|| gs(io, "summary")),
                link: gs(io, "url").or_else(|| gs(io, "external_url")),
                published: gs(io, "date_published"),
                updated: gs(io, "date_modified"),
                ..Default::default()
            };
            if let Some(authors) = io.get("authors").and_then(|x| x.as_array()) {
                it.author = authors.first().and_then(author_name);
            }
            if it.author.is_none() {
                it.author = io.get("author").and_then(author_name).or_else(|| feed.author.clone());
            }
            if let Some(tags) = io.get("tags").and_then(|x| x.as_array()) {
                for t in tags {
                    if let Some(ts) = t.as_str() {
                        it.categories.push(ts.to_string());
                    }
                }
            }
            if let Some(atts) = io.get("attachments").and_then(|x| x.as_array()) {
                for a in atts {
                    let url = a.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if url.is_empty() {
                        continue;
                    }
                    let len = a
                        .get("size_in_bytes")
                        .and_then(|x| x.as_u64())
                        .map(|n| n.to_string())
                        .unwrap_or_default();
                    let ty = a.get("mime_type").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    it.enclosures.push((url, len, ty));
                }
            }
            feed.items.push(it);
        }
    }
    if feed.title.is_some() || !feed.items.is_empty() {
        Some(feed)
    } else {
        None
    }
}

pub(crate) fn parse_feed_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    let text = String::from_utf8_lossy(bytes);
    let trimmed = text.trim_start();
    let feed = if trimmed.starts_with("<?xml") || trimmed.starts_with('<') {
        parse_rss(&text).or_else(|| parse_atom(&text))
    } else if trimmed.starts_with('{') {
        parse_jsonfeed(&text)
    } else {
        None
    }?;
    Some(feed_json(&feed).into_bytes())
}

fn byte_arr_bytes(vm: &Vm, v: V) -> Vec<u8> {
    match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v) as u8).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn make_byte_arr(vm: &mut Vm, bytes: &[u8]) -> V {
    let data: Vec<V> = bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect();
    arr(vm, "B", data)
}

/// `Lgofeedandroid/Gofeedandroid;` JNI bridge surface. parseBodyBytes
/// takes the raw feed bytes and returns gofeed's JSON serialization;
/// parseBodyString is the string-typed twin. Null return mirrors parse
/// failure (the app surfaces it as a feed-parse error).
pub(crate) fn gofeed_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(Some(match name {
        "parseBodyBytes" => {
            let bytes = byte_arr_bytes(vm, args.first().copied().unwrap_or(V::Ref(0)));
            match parse_feed_bytes(&bytes) {
                Some(json) => Some(make_byte_arr(vm, &json)),
                None => Some(V::Ref(0)),
            }
        }
        "parseBodyString" => {
            let s = args
                .first()
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            match parse_feed_bytes(s.as_bytes()) {
                Some(json) => {
                    let text = String::from_utf8_lossy(&json).to_string();
                    Some(crate::jdk::jstr(vm, &text))
                }
                None => Some(V::Ref(0)),
            }
        }
        "_init" | "<clinit>" | "init" => None,
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const XKCD: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0">
<channel>
<title>xkcd.com</title>
<link>https://xkcd.com</link>
<description>xkcd.com: A webcomic of romance and math humor.</description>
<language>en</language>
<item>
<title>Example Comic</title>
<link>https://xkcd.com/3000/</link>
<description>&lt;img src="https://imgs.xkcd.com/comics/x.png"&gt;</description>
<pubDate>Mon, 15 Dec 2025 05:00:00 -0000</pubDate>
<guid>https://xkcd.com/3000/</guid>
</item>
<item>
<title>Second Comic</title>
<link>https://xkcd.com/2999/</link>
<description>desc2</description>
<pubDate>Fri, 12 Dec 2025 05:00:00 -0000</pubDate>
<guid>https://xkcd.com/2999/</guid>
</item>
</channel>
</rss>"#;

    #[test]
    fn rss_items_parse_with_dates() {
        let json = parse_feed_bytes(XKCD.as_bytes()).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"title\":\"xkcd.com\""), "feed title: {s}");
        assert!(s.contains("\"title\":\"Example Comic\""), "item title");
        assert!(s.contains("\"link\":\"https://xkcd.com/3000/\""), "item link");
        assert!(s.contains("2025-12-15T05:00:00Z"), "rfc822 date normalized to rfc3339: {s}");
        assert!(s.contains("\"feedType\":\"rss\""), "feedType");
        assert!(s.contains("\"items\":["), "items array present");
    }

    /// RFC822 date-shape matrix: weekday optional, two-digit year pivot,
    /// numeric and named zones, malformed inputs degrade to None.
    #[test]
    fn feed_date_shape_matrix() {
        // full shape with weekday + numeric zone
        assert_eq!(
            parse_feed_date("Mon, 02 Jan 2006 15:04:05 -0700").as_deref(),
            Some("2006-01-02T15:04:05-07:00")
        );
        // no weekday
        assert_eq!(
            parse_feed_date("02 Jan 2006 15:04:05 GMT").as_deref(),
            Some("2006-01-02T15:04:05Z")
        );
        // two-digit year pivot: 49 -> 2049, 50 -> 1950 (RFC2822 rule)
        assert_eq!(
            parse_feed_date("02 Jan 49 15:04:05 UT").as_deref(),
            Some("2049-01-02T15:04:05Z")
        );
        assert_eq!(
            parse_feed_date("02 Jan 50 15:04:05 UT").as_deref(),
            Some("1950-01-02T15:04:05Z")
        );
        // named US zones
        assert_eq!(
            parse_feed_date("02 Jan 2006 15:04:05 PST").as_deref(),
            Some("2006-01-02T15:04:05-08:00")
        );
        assert_eq!(
            parse_feed_date("02 Jan 2006 15:04:05 EDT").as_deref(),
            Some("2006-01-02T15:04:05-04:00")
        );
        // rfc3339 passthrough
        assert_eq!(
            parse_feed_date("2006-01-02T15:04:05+09:00").as_deref(),
            Some("2006-01-02T15:04:05+09:00")
        );
        // malformed never panics and yields None
        for bad in ["", "garbage", "32 Xxx 2006", "Mon,", "02 Jan"] {
            assert!(parse_feed_date(bad).is_none(), "{bad:?} must not parse");
        }
    }

    /// RSS enclosure extraction — podcast episodes carry audio here.
    #[test]
    fn rss_enclosure_attributes_extract() {
        let rss = r#"<?xml version="1.0"?>
<rss version="2.0"><channel><title>P</title>
<item><title>Ep1</title>
<enclosure url="https://cdn.example.com/ep1.mp3" length="12345" type="audio/mpeg"/>
</item></channel></rss>"#;
        let json = parse_feed_bytes(rss.as_bytes()).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("ep1.mp3"), "enclosure url present: {s}");
        assert!(s.contains("audio/mpeg"), "enclosure type present: {s}");
    }

    /// JSON Feed (jsonfeed.org) parses the modern format.
    #[test]
    fn jsonfeed_parses() {
        let jf = r#"{"version":"https://jsonfeed.org/version/1","title":"JF","items":[{"id":"1","title":"First","content_text":"hello"}]}"#;
        if let Some(json) = parse_feed_bytes(jf.as_bytes()) {
            let s = String::from_utf8(json).unwrap();
            assert!(s.contains("First"), "jsonfeed item: {s}");
        }
        // must never panic either way
    }

    /// Hostile truncated/mutated feed bytes degrade to None, never panic.
    #[test]
    fn feed_parsers_survive_truncation_fuzz() {
        let base = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>x</title><item><title>y</title><pubDate>Mon, 02 Jan 2006 15:04:05 -0700</pubDate></item></channel></rss>"#;
        let bytes = base.as_bytes();
        for cut in 0..bytes.len() {
            let _ = parse_feed_bytes(&bytes[..cut]);
        }
        // byte-flip sweep at stride 7
        for pos in (0..bytes.len()).step_by(7) {
            let mut m = bytes.to_vec();
            m[pos] = b'<';
            let _ = parse_feed_bytes(&m);
            m[pos] = 0xFF;
            let _ = parse_feed_bytes(&m);
        }
    }

    #[test]
    fn atom_parses_entries() {
        let atom = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
<title>Example Feed</title>
<link href="https://example.com/" rel="alternate"/>
<updated>2025-12-01T10:00:00Z</updated>
<entry>
<title>Entry One</title>
<link href="https://example.com/1" rel="alternate"/>
<id>urn:uuid:1</id>
<updated>2025-12-01T10:00:00Z</updated>
<content type="html">&lt;p&gt;Hello&lt;/p&gt;</content>
</entry>
</feed>"#;
        let json = parse_feed_bytes(atom.as_bytes()).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"title\":\"Example Feed\""), "{s}");
        assert!(s.contains("\"title\":\"Entry One\""));
        assert!(s.contains("\"content\":\"<p>Hello</p>\""), "cdata/entity content decoded: {s}");
        assert!(s.contains("2025-12-01T10:00:00Z"));
        assert!(s.contains("\"feedType\":\"atom\""));
    }

    #[test]
    fn non_feed_returns_none() {
        assert!(parse_feed_bytes(b"<html><body>not a feed</body></html>").is_none());
        assert!(parse_feed_bytes(b"").is_none());
    }

    #[test]
    fn rfc822_variants_normalize() {
        assert_eq!(
            parse_feed_date("Mon, 02 Jan 2006 15:04:05 -0700"),
            Some("2006-01-02T15:04:05-07:00".to_string())
        );
        assert_eq!(
            parse_feed_date("02 Jan 2006 15:04:05 GMT"),
            Some("2006-01-02T15:04:05Z".to_string())
        );
        assert_eq!(
            parse_feed_date("2025-12-01T10:00:00Z"),
            Some("2025-12-01T10:00:00Z".to_string())
        );
    }
    #[test]
    fn jsonfeed_parses_items() {
        let jf = r#"{
  "version": "https://jsonfeed.org/version/1.1",
  "title": "Example JSON Feed",
  "home_page_url": "https://example.com",
  "description": "a json feed",
  "authors": [{"name": "Jane Doe"}],
  "items": [
    {
      "id": "item-1",
      "url": "https://example.com/1",
      "title": "First Post",
      "content_html": "<p>Rich</p>",
      "date_published": "2025-12-10T08:00:00Z",
      "tags": ["tech", "news"],
      "attachments": [{"url": "https://example.com/a.mp3", "mime_type": "audio/mpeg", "size_in_bytes": 1234}]
    },
    {
      "id": "item-2",
      "content_text": "plain only",
      "date_modified": "2025-12-11T09:00:00Z"
    }
  ]
}"#;
        let json = parse_feed_bytes(jf.as_bytes()).unwrap();
        let s = String::from_utf8(json).unwrap();
        assert!(s.contains("\"title\":\"Example JSON Feed\""), "{s}");
        assert!(s.contains("\"title\":\"First Post\""), "{s}");
        assert!(s.contains("\"content\":\"<p>Rich</p>\""), "{s}");
        assert!(s.contains("\"description\":\"plain only\""), "content_text fallback: {s}");
        assert!(s.contains("\"guid\":\"item-1\""), "{s}");
        assert!(s.contains("tech"), "categories: {s}");
        assert!(s.contains("audio/mpeg"), "enclosures: {s}");
        assert!(s.contains("Jane Doe"), "author: {s}");
        assert!(s.contains("2025-12-10T08:00:00Z"), "published passthrough: {s}");
        assert!(s.contains("\"feedType\":\"json\""), "{s}");
    }
}

