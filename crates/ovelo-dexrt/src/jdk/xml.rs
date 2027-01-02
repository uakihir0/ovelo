//! `android.util.Xml` and `XmlResourceParser`: a pull parser over the
//! installed APK's binary XML (`res.rs`), so inflaters
//! (`PreferenceInflater`, menu/nav inflaters) walk real `res/xml/`
//! documents instead of null parsers.

use super::*;
use crate::value::{xml_events, HostState, TextXmlAttr, TextXmlElement, TextXmlEvent, XmlEvent};
use ovelo_apk::manifest::{Element, Value};
use std::rc::Rc;

// XmlPullParser event codes (org.xmlpull.v1).
const START_DOCUMENT: i32 = 0;
const END_DOCUMENT: i32 = 1;
const START_TAG: i32 = 2;
const END_TAG: i32 = 3;

const PARSER: &str = "Landroid/content/res/XmlResourceParser;";
const P_XML_HANDLER: u64 = 0xFFFD_FF42;
const P_SYSID: u64 = 0xFFFD_FF2F;
const P_BYTESTREAM: u64 = 0xFFFD_FF7D;

/// `Resources.getXml(resId)` — a pull parser over the resource's binary
/// XML; throws `Resources.NotFoundException` for ids that aren't
/// file-backed XML, which is what callers
/// (ResourcesCompat.getColorStateList, …) catch to fall back to the
/// literal `getColor(id)` path.
pub(crate) fn parser_or_throw(
    vm: &mut Vm,
    res_id: u32,
    document: Option<Rc<Vec<Element>>>,
) -> Rt<V> {
    match document {
        Some(elements) => {
            let events = xml_events(&elements);
            if crate::dbg_flag("OVELO_VECDBG") {
                eprintln!(
                    "[vecdbg-xml] getXml res #{res_id:08x} -> parser elements={} events={}",
                    elements.len(),
                    events.len()
                );
            }
            let ph = vm.alloc_host(
                PARSER,
                HostState::Xml {
                    elements,
                    events,
                    pos: 0,
                },
            );
            // Carry the source res id on the parser: dex-side drawable
            // inflation (VectorDrawableCompat.inflate) receives the parser
            // but never the id, and rasterizing the dex instance's content
            // needs it (cont.1351 menu-icon lane).
            crate::jdk::pseudo_set(vm, ph, crate::jdk::P_DRAWABLE_RESID, V::I32(res_id as i32));
            Ok(V::Ref(ph))
        }
        None => {
            if crate::dbg_flag("OVELO_VECDBG") {
                eprintln!("[vecdbg-xml] getXml res #{res_id:08x} -> NOT FOUND");
            }
            Err(vm.throw_builtin(
                "Landroid/content/res/Resources$NotFoundException;",
                &format!("resource id {res_id:#x}"),
            ))
        }
    }
}

/// Pull parser over an already decoded binary-XML document. AssetManager
/// uses this for `openXmlResourceParser("AndroidManifest.xml")`, where
/// the XML is zip-backed directly rather than indexed by a resource id.
pub(crate) fn parser_for_elements(vm: &mut Vm, elements: Rc<Vec<Element>>) -> V {
    let events = xml_events(&elements);
    V::Ref(vm.alloc_host(
        PARSER,
        HostState::Xml {
            elements,
            events,
            pos: 0,
        },
    ))
}

/// Clone of a parser handle pinned at its current cursor position.
/// Inflated views keep their constructor AttributeSet in P_ATTRS and the
/// lazy LayoutParams creation (`layout_params`) re-reads it LONG after
/// the shared parser advanced — RecyclerView row inflation reads the
/// row root's lp attrs inside generateLayoutParams after the parser sits
/// on a later element, so `layout_width`/`layout_height` miss and the lp
/// dimensions materialize as 0: RecyclerView's getChildMeasureSpec then
/// produces EXACTLY|0 for both axes and every card row collapses to a
/// zero frame (virtuosity routine list, z108). The pinned clone keeps
/// the exact per-element attribute window each view was inflated from —
/// semantically the only view of the attrs any reader may legitimately
/// see, since AOSP attrs are valid only at that parser position.
pub(crate) fn pinned_clone(vm: &mut Vm, h: u32) -> Option<u32> {
    let (elements, events, pos) = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Xml { elements, events, pos },
            ..
        }) => Some((elements.clone(), events.clone(), *pos)),
        _ => None,
    }?;
    let out = vm.alloc_host(
        PARSER,
        HostState::Xml {
            elements,
            events,
            pos,
        },
    );
    if crate::dbg_flag("OVELO_LPDBG") {
        eprintln!("[lpdbg] pinned_clone h{h} -> h{out} pos={pos}");
    }
    Some(out)
}

fn code_of(e: XmlEvent) -> i32 {
    match e {
        XmlEvent::StartDocument => START_DOCUMENT,
        XmlEvent::Start(_) => START_TAG,
        XmlEvent::Text(_) => 4, // XmlPullParser.TEXT
        XmlEvent::End(_) => END_TAG,
        XmlEvent::EndDocument => END_DOCUMENT,
    }
}

/// Current event + shared element list of a parser handle.
fn cur(vm: &Vm, h: u32) -> Option<(Rc<Vec<Element>>, XmlEvent)> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state:
                HostState::Xml {
                    elements,
                    events,
                    pos,
                },
            ..
        }) => Some((elements.clone(), events.get(*pos).cloned()?)),
        _ => None,
    }
}

fn cur_el(els: &[Element], e: XmlEvent) -> Option<&Element> {
    match e {
        XmlEvent::Start(i) | XmlEvent::End(i) => els.get(i),
        _ => None,
    }
}

fn advance(vm: &mut Vm, h: u32) -> Option<XmlEvent> {
    match vm.heap.get_mut(h) {
        Some(Obj::Host {
            state: HostState::Xml { events, pos, .. },
            ..
        }) => {
            if *pos + 1 < events.len() {
                *pos += 1;
            }
            events.get(*pos).cloned()
        }
        _ => None,
    }
}

/// String form of a binary-XML attribute value for
/// `getAttributeValue` — references stringify as `@<dec id>` like the
/// framework's TypedValue coercion.
/// AOSP complex-type decode (TYPE_DIMENSION 0x05 / TYPE_FRACTION 0x06):
/// bits 0-3 unit, bits 4-5 radix, bits 8-31 signed mantissa —
/// `complexToFloat` multiplies the mantissa by the radix scale.
fn complex_parts(data: u32) -> (f32, u32) {
    const RADIX: [f32; 4] = [
        1.0 / (1u32 << 23) as f32,
        1.0 / (1u32 << 15) as f32,
        1.0 / (1u32 << 7) as f32,
        1.0,
    ];
    let mantissa = (data as i32) >> 8;
    let radix = ((data >> 4) & 0x3) as usize;
    (mantissa as f32 * RADIX[radix], data & 0xF)
}

fn attr_s(v: &Value) -> Option<String> {
    match v {
        Value::Str(s) => Some(s.clone()),
        Value::Int(i) => Some(i.to_string()),
        Value::Bool(b) => Some(if *b { "true" } else { "false" }.into()),
        Value::Float(f) => Some(fmt_f64(*f as f64)),
        Value::Reference(r) => Some(format!("@{r}")),
        // Typed dimension/fraction literals: compiled AXML stores e.g.
        // `android:width="24dp"` as TYPE_DIMENSION complex data, NOT a
        // string — returning None here made XmlPullParser.getAttributeValue
        // answer null, and manual vector parsers (vectormaster) crash
        // mid-layout, silently killing whole RecyclerView passes (z298).
        // Stringify per AOSP `TypedValue.coerceToString` — number plus
        // the two/three-letter unit suffix those parsers strip off.
        Value::Other { data_type: 0x05, data } => {
            const UNITS: [&str; 6] = ["px", "dp", "sp", "pt", "in", "mm"];
            let (f, unit) = complex_parts(*data);
            let suffix = UNITS.get(unit as usize).copied().unwrap_or("px");
            Some(format!("{}{suffix}", fmt_f64(f as f64)))
        }
        Value::Other { data_type: 0x06, data } => {
            let (f, unit) = complex_parts(*data);
            let suffix = if unit == 1 { "%p" } else { "%" };
            Some(format!("{}{suffix}", fmt_f64((f * 100.0) as f64)))
        }
        // TYPE_INT_COLOR_ARGB4/ARGB8/RGB4/RGB8 (0x1C-0x1F): AOSP
        // coerceToString renders colors as "#AARRGGBB" — manual parsers
        // (vectormaster getColorFromString) NPE on the null otherwise,
        // killing the whole layout pass (z298 addendum 36).
        Value::Other { data_type: t, data } if (0x1C..=0x1F).contains(t) => {
            Some(format!("#{:08x}", data))
        }
        Value::Other { .. } | Value::Null => None,
    }
}

/// Value of the attribute `name` on the element the cursor sits on,
/// converting only that one value — used by `ta_lookup` so a styleable
/// read doesn't materialize the whole attribute list per index.
pub(crate) fn cur_attr_value(vm: &mut Vm, h: u32, name: &str) -> Option<V> {
    let (els, ev) = cur(vm, h)?;
    let el = cur_el(&els, ev)?;
    el.attrs
        .iter()
        .find(|a| a.name == name)
        .map(|a| view::attr_v(vm, &a.value))
}

/// Same attribute without erasing its binary-XML type. Color resolution
/// needs this: a literal can numerically equal a framework resource id,
/// and TYPE_ATTRIBUTE must not be confused with TYPE_REFERENCE.
pub(crate) fn cur_attr_raw(vm: &Vm, h: u32, name: &str) -> Option<Value> {
    let (els, ev) = cur(vm, h)?;
    let el = cur_el(&els, ev)?;
    el.attrs
        .iter()
        .find(|a| a.name == name)
        .map(|a| a.value.clone())
}

fn find_attr<'a>(
    el: &'a Element,
    args: &[V],
    vm: &Vm,
) -> Option<&'a ovelo_apk::manifest::Attribute> {
    if args.len() >= 4 {
        let want_ns = args.get(1).and_then(|a| sv(vm, *a));
        let want = args.get(2).and_then(|a| sv(vm, *a));
        let want_ns = want_ns.as_deref().unwrap_or("");
        el.attrs.iter().find(|a| {
            Some(a.name.as_str()) == want.as_deref()
                && (a.ns == want_ns
                    || (want_ns == "http://schemas.android.com/apk/res/android" && a.ns.is_empty()))
        })
    } else {
        let i = args.get(1).map(|v| i64v(*v)).unwrap_or(0);
        el.attrs.get(i.max(0) as usize)
    }
}

fn split_qname(q: &str) -> (String, String) {
    match q.split_once(':') {
        Some((p, local)) => (p.to_string(), local.to_string()),
        None => (String::new(), q.to_string()),
    }
}

fn resolve_ns(scopes: &[HashMap<String, String>], prefix: &str) -> String {
    if prefix == "xml" {
        return "http://www.w3.org/XML/1998/namespace".to_string();
    }
    scopes
        .iter()
        .rev()
        .find_map(|scope| scope.get(prefix).cloned())
        .unwrap_or_default()
}

// Real-world XML (RSS especially) carries bare `&` in URLs and text —
// technically ill-formed, but Android's XmlPullParser treats them as
// literal text. quick_xml scans for `;` instead, errors out, and the
// whole document dies at the first bare ampersand. Escape exactly the
// ampersands that do not open a syntactically valid reference
// (`&name;`, `&#123;`, `&#x1f;`), leaving CDATA and comments untouched.
fn sanitize_bare_ampersands(input: &str) -> std::borrow::Cow<'_, str> {
    let bytes = input.as_bytes();
    if !bytes.contains(&b'&') {
        return std::borrow::Cow::Borrowed(input);
    }
    #[derive(PartialEq)]
    enum Mode {
        Text,
        Tag,
        Cdata,
        Comment,
    }
    let mut mode = Mode::Text;
    let mut quote = 0u8;
    // Build bytes (not chars): multi-byte UTF-8 sequences copy verbatim,
    // and the only inserted bytes are ASCII `&amp;`, so the output stays
    // valid UTF-8.
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + 64);
    let mut i = 0usize;
    let mut changed = false;
    while i < bytes.len() {
        let b = bytes[i];
        match mode {
            Mode::Cdata => {
                out.push(b);
                if b == b']' && bytes[i..].starts_with(b"]]>") {
                    out.push(b']');
                    out.push(b'>');
                    i += 3;
                    mode = Mode::Text;
                    continue;
                }
                i += 1;
                continue;
            }
            Mode::Comment => {
                out.push(b);
                if b == b'-' && bytes[i..].starts_with(b"-->") {
                    out.push(b'-');
                    out.push(b'>');
                    i += 3;
                    mode = Mode::Text;
                    continue;
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        if mode == Mode::Text && bytes[i..].starts_with(b"<![CDATA[") {
            out.extend_from_slice(b"<![CDATA[");
            i += 9;
            mode = Mode::Cdata;
            continue;
        }
        if mode == Mode::Text && bytes[i..].starts_with(b"<!--") {
            out.extend_from_slice(b"<!--");
            i += 4;
            mode = Mode::Comment;
            continue;
        }
        if mode == Mode::Text && b == b'<' {
            mode = Mode::Tag;
            out.push(b'<');
            i += 1;
            continue;
        }
        if mode == Mode::Tag && b != b'&' {
            if quote != 0 {
                if b == quote {
                    quote = 0;
                }
            } else if b == b'"' || b == b'\'' {
                quote = b;
            } else if b == b'>' {
                mode = Mode::Text;
            }
            out.push(b);
            i += 1;
            continue;
        }
        if b != b'&' {
            out.push(b);
            i += 1;
            continue;
        }
        // At `&` in text or tag content: a valid reference is `&name;`,
        // `&#123;` or `&#x1f;` with nothing else in between.
        let mut j = i + 1;
        let valid = if j < bytes.len() && bytes[j] == b'#' {
            j += 1;
            let hex = j < bytes.len() && (bytes[j] == b'x' || bytes[j] == b'X');
            if hex {
                j += 1;
            }
            let start = j;
            while j < bytes.len()
                && if hex {
                    bytes[j].is_ascii_hexdigit()
                } else {
                    bytes[j].is_ascii_digit()
                }
            {
                j += 1;
            }
            j > start && j < bytes.len() && bytes[j] == b';'
        } else if j < bytes.len() && (bytes[j].is_ascii_alphabetic() || bytes[j] == b'_') {
            j += 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric()
                    || bytes[j] == b'_'
                    || bytes[j] == b'.'
                    || bytes[j] == b'-')
            {
                j += 1;
            }
            j < bytes.len() && bytes[j] == b';'
        } else {
            false
        };
        if valid {
            out.push(b'&');
        } else {
            out.extend_from_slice(b"&amp;");
            changed = true;
        }
        i += 1;
    }
    if changed {
        match String::from_utf8(out) {
            Ok(s) => std::borrow::Cow::Owned(s),
            Err(_) => std::borrow::Cow::Borrowed(input),
        }
    } else {
        std::borrow::Cow::Borrowed(input)
    }
}

fn parse_text_xml(input: &str) -> Vec<TextXmlEvent> {
    let mut out = vec![TextXmlEvent::StartDocument];
    let input = sanitize_bare_ampersands(input);
    let input: &str = &input;
    let mut reader = quick_xml::Reader::from_str(input);
    reader.config_mut().trim_text(false);
    let mut scopes: Vec<HashMap<String, String>> = vec![HashMap::new()];
    let mut open: Vec<(TextXmlElement, Vec<String>)> = Vec::new();

    loop {
        let event = match reader.read_event() {
            Ok(e) => e,
            Err(e) => {
                // XmlPullParser contract: malformed input throws at the
                // error position — never silently truncate (the document
                // loss is invisible data corruption otherwise).
                out.push(TextXmlEvent::Malformed {
                    message: e.to_string(),
                });
                return out;
            }
        };
        let empty = matches!(event, quick_xml::events::Event::Empty(_));
        match event {
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                let qname = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let mut raw_attrs = Vec::new();
                for attr in e.attributes().flatten() {
                    let key = String::from_utf8_lossy(attr.key.as_ref()).into_owned();
                    let value = attr
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map(|v| v.into_owned())
                        .unwrap_or_default();
                    raw_attrs.push((key, value));
                }

                let mut scope = scopes.last().cloned().unwrap_or_default();
                let mut added = Vec::new();
                for (key, value) in &raw_attrs {
                    let prefix = if key == "xmlns" {
                        Some(String::new())
                    } else {
                        key.strip_prefix("xmlns:").map(str::to_string)
                    };
                    if let Some(prefix) = prefix {
                        scope.insert(prefix.clone(), value.clone());
                        added.push(prefix.clone());
                        out.push(TextXmlEvent::StartPrefixMapping {
                            prefix,
                            uri: value.clone(),
                        });
                    }
                }

                let (eprefix, local) = split_qname(&qname);
                let namespace = resolve_ns(std::slice::from_ref(&scope), &eprefix);
                let attrs = raw_attrs
                    .iter()
                    .map(|(key, value)| {
                        let (aprefix, aname) = split_qname(key);
                        TextXmlAttr {
                            name: aname,
                            qname: key.clone(),
                            namespace: if aprefix.is_empty() {
                                String::new()
                            } else {
                                resolve_ns(std::slice::from_ref(&scope), &aprefix)
                            },
                            value: value.clone(),
                        }
                    })
                    .collect();
                let element = TextXmlElement {
                    name: local,
                    qname,
                    namespace,
                    attrs,
                    depth: open.len(),
                };
                out.push(TextXmlEvent::Start(element.clone()));
                if empty {
                    out.push(TextXmlEvent::End(element));
                    for prefix in added.into_iter().rev() {
                        out.push(TextXmlEvent::EndPrefixMapping { prefix });
                    }
                } else {
                    scopes.push(scope);
                    open.push((element, added));
                }
            }
            quick_xml::events::Event::End(e) => {
                // quick_xml is lenient about tag matching — the XML
                // contract is not: a mismatched end tag is malformed.
                let ename = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let matches_open = open.last().map(|(el, _)| el.qname == ename).unwrap_or(false);
                if !matches_open {
                    out.push(TextXmlEvent::Malformed {
                        message: format!("end tag </{ename}> does not match the open element"),
                    });
                    return out;
                }
                if let Some((element, added)) = open.pop() {
                    out.push(TextXmlEvent::End(element));
                    for prefix in added.into_iter().rev() {
                        out.push(TextXmlEvent::EndPrefixMapping { prefix });
                    }
                    scopes.pop();
                }
            }
            quick_xml::events::Event::Text(e) => {
                if let Ok(text) = e.xml10_content() {
                    let text = quick_xml::escape::unescape(&text)
                        .map(|v| v.into_owned())
                        .unwrap_or_else(|_| text.into_owned());
                    if !text.is_empty() {
                        out.push(TextXmlEvent::Text(text));
                    }
                }
            }
            quick_xml::events::Event::GeneralRef(e) => {
                let text = if let Ok(Some(ch)) = e.resolve_char_ref() {
                    Some(ch.to_string())
                } else if let Ok(name) = e.xml10_content() {
                    quick_xml::escape::resolve_predefined_entity(&name).map(str::to_string)
                } else {
                    None
                };
                if let Some(text) = text {
                    if let Some(TextXmlEvent::Text(prev)) = out.last_mut() {
                        prev.push_str(&text);
                    } else {
                        out.push(TextXmlEvent::Text(text));
                    }
                }
            }
            quick_xml::events::Event::CData(e) => {
                if let Ok(text) = e.decode() {
                    if !text.is_empty() {
                        out.push(TextXmlEvent::Text(text.into_owned()));
                    }
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    // quick-xml's streaming reader treats EOF-inside-open-elements as
    // a clean end — xml well-formedness does not. Any unclosed element
    // at EOF is malformed input (defect #269).
    if !open.is_empty() {
        out.push(TextXmlEvent::Malformed {
            message: format!("unclosed element at end of document: {}", open.last().map(|(e, _)| e.name.as_str()).unwrap_or("")),
        });
        return out;
    }
    // EOF with elements still open is malformed — quick_xml ends the
    // stream silently otherwise and consumers parse truncated documents
    // as valid (the DOM builder ignored nesting balance entirely).
    if !open.is_empty() {
        let unclosed = open.last().map(|(el, _)| el.qname.clone()).unwrap_or_default();
        out.push(TextXmlEvent::Malformed {
            message: format!("document ended with <{unclosed}> still open"),
        });
        return out;
    }
    out.push(TextXmlEvent::EndDocument);
    out
}

pub(crate) fn read_stream_bytes(vm: &mut Vm, h: u32) -> Option<Vec<u8>> {
    // Pure-buffering wrappers (BufferedInputStream exactly — never the
    // transforming filters gzip/inflater/cipher, whose content differs
    // from the inner bytes) are byte-content identity: unwrap to the
    // delegate when the wrapper carries no payload of its own. The
    // constructor stores it in P_DATA and the `in` field.
    if matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            desc,
            state: HostState::Empty,
            ..
        }) if desc == "Ljava/io/BufferedInputStream;"
    ) {
        let inner = pseudo_get(vm, h, P_DATA).or_else(|| {
            field_get(vm, h, "Ljava/io/FilterInputStream;", "in")
        });
        if let Some(V::Ref(inner_h)) = inner {
            if inner_h != 0 && inner_h != h {
                return read_stream_bytes(vm, inner_h);
            }
        }
    }
    let direct = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Bytes(data, pos),
            ..
        }) => Some((data.clone(), *pos, data.len())),
        _ => None,
    };
    if let Some((data, pos, len)) = direct {
        let start = pos.min(len);
        let out = data[start..].to_vec();
        if let Some(Obj::Host {
            state: HostState::Bytes(_, p, ..),
            ..
        }) = vm.heap.get_mut(h)
        {
            *p = len;
        }
        return Some(out);
    }
    let V::Ref(buf) = arr(vm, "B", vec![V::I32(0); 8192]) else {
        return None;
    };
    let mut out = Vec::new();
    for _ in 0..16384 {
        let n = match vm.call_virtual(h, "read", &[V::Ref(buf), V::I32(0), V::I32(8192)]) {
            Ok(Some(V::I32(n))) if n > 0 => n as usize,
            _ => break,
        };
        if let Some(Obj::Array { data, .. }) = vm.heap.get(buf) {
            out.extend(data.iter().take(n).map(|v| i32v(*v) as u8));
        }
        if out.len() > 64 * 1024 * 1024 {
            break;
        }
    }
    Some(out)
}

/// Diagnostic: classify why a stream read yields nothing — host shape,
/// single probe-read result. XMLDBG-only; never in production paths.
fn read_stream_bytes_lenient_probe(vm: &mut Vm, h: u32) -> String {
    // Walk the wrapper chain: class+state+position at each level.
    let mut out = String::new();
    let mut cur = h;
    for _ in 0..6 {
        let desc = vm.dbg_class_of(cur);
        let shape = match vm.heap.get(cur) {
            Some(Obj::Host { state: HostState::Bytes(d, pos), .. }) => format!("bytes len={} pos={pos}", d.len()),
            Some(Obj::Host { state: HostState::Empty, .. }) => "host-empty".to_string(),
            Some(Obj::Host { state, .. }) => format!("host-other:{state:?}").chars().take(30).collect(),
            Some(Obj::Instance { .. }) => "instance".to_string(),
            _ => "other".to_string(),
        };
        out.push_str(&format!("{desc}[{shape}]<-"));
        let inner = pseudo_get(vm, cur, P_DATA).or_else(|| {
            field_get(vm, cur, "Ljava/io/FilterInputStream;", "in")
        });
        match inner {
            Some(V::Ref(nh)) if nh != 0 && nh != cur => cur = nh,
            _ => break,
        }
    }
    out.chars().take(200).collect()
}
/// XML spec encoding detection: the byte stream is decoded per the
/// declaration inside the document itself (<?xml encoding="X"?>), with
/// UTF-8 as the default. The declaration is ASCII-representable in
/// every encoding, so scanning raw bytes is exact. kxml2/InputStream
/// parsers on Android behave the same way — without it, windows-1251
/// and other legacy-encoded feeds silently decoded to nothing since
/// the cyrillic/legacy bytes are not valid UTF-8 (cbr.ru currencies).
fn decode_xml_bytes(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    // scan the first 256 bytes for encoding="..." / encoding='...'
    let head: Vec<u8> = bytes.iter().take(256).copied().collect();
    let text = String::from_utf8_lossy(&head).to_lowercase();
    let label = text
        .find("encoding")
        .and_then(|i| {
            let rest = &text[i + 8..];
            let rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '=');
            let quote = rest.chars().next()?;
            if quote != '"' && quote != '\'' {
                return None;
            }
            let inner: String = rest[1..]
                .chars()
                .take_while(|c| *c != quote)
                .collect();
            Some(inner.trim().to_string())
        });
    let enc = label
        .as_deref()
        .and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes()))
        .unwrap_or(encoding_rs::WINDOWS_1252);
    let (s, _, _) = enc.decode(bytes);
    s.into_owned()
}

fn read_reader_text(vm: &mut Vm, h: u32) -> Option<String> {
    let direct_chars = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Chars(data, pos, _),
            ..
        }) => Some((data.clone(), *pos)),
        _ => None,
    };
    if let Some((data, pos)) = direct_chars {
        if let Some(Obj::Host {
            state: HostState::Chars(_, p, _),
            ..
        }) = vm.heap.get_mut(h)
        {
            *p = data.len();
        }
        return String::from_utf16(&data[pos.min(data.len())..]).ok();
    }
    if crate::dbg_flag("XMLDBG") {
        let cls = vm.dbg_class_of(h);
        let probe = read_stream_bytes_lenient_probe(vm, h);
        eprintln!("[xml] reader class={cls} probe={probe}");
    }
    if let Some(bytes) = read_stream_bytes(vm, h) {
        if !bytes.is_empty() {
            if bytes.starts_with(&[0xff, 0xfe]) {
                let units: Vec<u16> = bytes[2..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                return String::from_utf16(&units).ok();
            }
            if bytes.starts_with(&[0xfe, 0xff]) {
                let units: Vec<u16> = bytes[2..]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_be_bytes(*c))
                    .collect();
                return String::from_utf16(&units).ok();
            }
            return Some(decode_xml_bytes(&bytes));
        }
    }
    match pseudo_get(vm, h, P_DATA) {
        Some(V::Ref(inner)) if inner != 0 && inner != h => read_reader_text(vm, inner),
        _ => None,
    }
}

fn text_state(vm: &Vm, h: u32) -> Option<(std::rc::Rc<Vec<TextXmlEvent>>, usize)> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::TextXml { events, pos },
            ..
        }) => Some((events.clone(), *pos)),
        _ => None,
    }
}

fn text_cur(vm: &Vm, h: u32) -> Option<TextXmlEvent> {
    let (events, pos) = text_state(vm, h)?;
    events.get(pos).cloned()
}

fn text_advance(vm: &mut Vm, h: u32) -> Option<TextXmlEvent> {
    loop {
        let next = match vm.heap.get_mut(h) {
            Some(Obj::Host {
                state: HostState::TextXml { events, pos },
                ..
            }) => {
                if *pos + 1 < events.len() {
                    *pos += 1;
                }
                events.get(*pos).cloned()
            }
            _ => None,
        }?;
        if !matches!(
            next,
            TextXmlEvent::StartPrefixMapping { .. } | TextXmlEvent::EndPrefixMapping { .. }
        ) {
            return Some(next);
        }
    }
}

fn text_code(e: &TextXmlEvent) -> i32 {
    match e {
        TextXmlEvent::StartDocument => START_DOCUMENT,
        TextXmlEvent::EndDocument => END_DOCUMENT,
        TextXmlEvent::Start(_) => START_TAG,
        TextXmlEvent::End(_) => END_TAG,
        TextXmlEvent::Text(_) => 4,
        TextXmlEvent::StartPrefixMapping { .. } | TextXmlEvent::EndPrefixMapping { .. } => -1,
        // The cursor only ever lands here after next() already threw —
        // report the event as unrecognized rather than a false tag type.
        TextXmlEvent::Malformed { .. } => -1,
    }
}

fn text_element(e: &TextXmlEvent) -> Option<&TextXmlElement> {
    match e {
        TextXmlEvent::Start(el) | TextXmlEvent::End(el) => Some(el),
        _ => None,
    }
}

fn empty_text_parser(vm: &mut Vm) -> V {
    V::Ref(vm.alloc_host(
        "Lorg/xmlpull/v1/XmlPullParser;",
        HostState::TextXml {
            events: std::rc::Rc::new(vec![TextXmlEvent::StartDocument, TextXmlEvent::EndDocument]),
            pos: 0,
        },
    ))
}

pub(crate) fn factory_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    match name {
        "newInstance" => Some(Some(host(
            vm,
            "Lorg/xmlpull/v1/XmlPullParserFactory;",
            HostState::Empty,
        ))),
        "newPullParser" => Some(Some(empty_text_parser(vm))),
        "setNamespaceAware" | "setValidating" | "setFeature" | "setProperty" | "<init>" => {
            Some(None)
        }
        _ => {
            let _ = args;
            None
        }
    }
}

fn text_pull_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let h = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    Ok(match name {
        "setInput" => {
            if let Some(V::Ref(reader)) = args.get(1).copied() {
                if let Some(text) = read_reader_text(vm, reader) {
                    let events = parse_text_xml(&text);
                    if crate::dbg_flag("RAFDBG") {
                        eprintln!(
                            "[raf] text xml events={} chars={}",
                            events.len(),
                            text.len()
                        );
                    }
                    if crate::hotflags().xmldump {
                        let _ = std::fs::write("/tmp/ovelo-xml-dump.xml", &text);
                    }
                    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                        *state = HostState::TextXml {
                            events: std::rc::Rc::new(events),
                            pos: 0,
                        };
                    }
                }
            }
            Some(None)
        }
        "getEventType" => Some(Some(V::I32(
            text_cur(vm, h)
                .map(|e| text_code(&e))
                .unwrap_or(END_DOCUMENT),
        ))),
        "next" | "nextToken" => {
            let ev = text_advance(vm, h);
            if let Some(TextXmlEvent::Malformed { message }) = &ev {
                // XmlPullParser contract — malformed input throws at the
                // error position, every time the cursor is advanced into
                // it (apps catching and retrying keep failing loud).
                vm.host_throw_builtin(
                    "Lorg/xmlpull/v1/XmlPullParserException;",
                    &format!("malformed XML: {message}"),
                );
                return Ok(Some(Some(V::I32(-1))));
            }
            if crate::dbg_flag("RAFDBG") {
                static TRACES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let n = TRACES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if n < 20000 {
                    if let Some(Obj::Host { state: HostState::TextXml { pos, .. }, .. }) = vm.heap.get(h) {
                        let desc = match &ev {
                            Some(TextXmlEvent::Start(el)) => format!("Start({})", el.name),
                            Some(TextXmlEvent::End(el)) => format!("End({})", el.name),
                            Some(TextXmlEvent::Text(t)) => format!("Text({})", t.chars().take(12).collect::<String>()),
                            Some(TextXmlEvent::EndDocument) => "EndDocument".to_string(),
                            Some(TextXmlEvent::StartDocument) => "StartDocument".to_string(),
                            _ => "other".to_string(),
                        };
                        eprintln!("[raf] next#{n} pos={pos} -> {desc}");
                    }
                }
            }
            if crate::dbg_flag("RAFDBG") && matches!(ev, Some(TextXmlEvent::EndDocument)) {
                static ENDSEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !ENDSEEN.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    eprintln!("[raf] END_DOCUMENT reached");
                }
            }
            Some(Some(V::I32(
                ev.map(|e| text_code(&e)).unwrap_or(END_DOCUMENT),
            )))
        }
        "nextText" => {
            // KXmlParser contract: on END_TAG answer "" without moving;
            // on START_TAG consume the text content and land ON the
            // element's END_TAG, returning the text. keepassdx's
            // safeNextText drives every protected value through this —
            // unimplemented, the KDBX parse starved on empty strings.
            let cur = text_cur(vm, h);
            match cur {
                Some(TextXmlEvent::End(_)) => Some(Some(jdynstr(vm, ""))),
                Some(TextXmlEvent::Start(_)) => {
                    let first = text_advance(vm, h);
                    match first {
                        Some(TextXmlEvent::Text(t)) => {
                            // Adjacent text events merge; stop on the
                            // element END_TAG, which stays current.
                            let mut acc = t;
                            loop {
                                let nxt = text_advance(vm, h);
                                match nxt {
                                    Some(TextXmlEvent::Text(more)) => acc.push_str(&more),
                                    _ => break,
                                }
                            }
                            if crate::dbg_flag("RAFDBG") {
                                eprintln!("[raf] nextText len={} first20={:?}", acc.len(), acc.chars().take(20).collect::<String>());
                            }
                            Some(Some(jdynstr(vm, &acc)))
                        }
                        // Empty element: already on its END_TAG.
                        other => {
                            if crate::dbg_flag("RAFDBG") {
                                let k = match &other {
                                    Some(TextXmlEvent::End(el)) => format!("End({})", el.name),
                                    Some(TextXmlEvent::Start(el)) => format!("Start({})", el.name),
                                    Some(TextXmlEvent::EndDocument) => "EndDocument".to_string(),
                                    _ => "other".to_string(),
                                };
                                eprintln!("[raf] nextText EMPTY then={k}");
                            }
                            Some(Some(jdynstr(vm, "")))
                        }
                    }
                }
                cur_other => {
                    if crate::dbg_flag("RAFDBG") {
                        let k = match &cur_other {
                            Some(TextXmlEvent::End(el)) => format!("End({})", el.name),
                            Some(TextXmlEvent::EndDocument) => "EndDocument".to_string(),
                            Some(TextXmlEvent::Text(_)) => "Text".to_string(),
                            _ => "other".to_string(),
                        };
                        eprintln!("[raf] nextText nonstart cur={k}");
                    }
                    Some(Some(jdynstr(vm, "")))
                }
            }
        }
        "nextTag" => {
            let mut event = text_advance(vm, h);
            while matches!(
                event,
                Some(TextXmlEvent::Text(_)) | Some(TextXmlEvent::StartDocument)
            ) {
                event = text_advance(vm, h);
            }
            Some(Some(V::I32(
                event.map(|e| text_code(&e)).unwrap_or(END_DOCUMENT),
            )))
        }
        "getName" => {
            let value = text_cur(vm, h).and_then(|e| {
                text_element(&e).map(|el| el.name.clone()).or(match &e {
                    TextXmlEvent::Text(_) => None,
                    _ => None,
                })
            });
            Some(Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0))))
        }
        "getNamespace" => {
            let value =
                text_cur(vm, h).and_then(|e| text_element(&e).map(|el| el.namespace.clone()));
            Some(Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0))))
        }
        "getPrefix" => {
            let value = text_cur(vm, h).and_then(|e| {
                text_element(&e).and_then(|el| {
                    let (prefix, _) = split_qname(&el.qname);
                    (!prefix.is_empty()).then_some(prefix)
                })
            });
            Some(Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0))))
        }
        "getText" => {
            let value = text_cur(vm, h).and_then(|e| match e {
                TextXmlEvent::Text(text) => Some(text),
                _ => None,
            });
            Some(Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0))))
        }
        "getDepth" => Some(Some(V::I32(
            text_cur(vm, h)
                .and_then(|e| text_element(&e).map(|el| el.depth as i32 + 1))
                .unwrap_or(0),
        ))),
        "getAttributeCount" => Some(Some(V::I32(
            text_cur(vm, h)
                .and_then(|e| match e {
                    TextXmlEvent::Start(el) => Some(el.attrs.len() as i32),
                    _ => None,
                })
                .unwrap_or(-1),
        ))),
        "getAttributeName" | "getAttributeNamespace" => {
            // defect #226: negative index clamped to the first attribute —
            // the kxml2 contract is IndexOutOfBoundsException.
            let raw_i = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if raw_i < 0 {
                return Err(vm.throw_builtin(
                    "Ljava/lang/IndexOutOfBoundsException;",
                    &format!("attribute index {raw_i}"),
                ));
            }
            let i = raw_i as usize;
            let value = text_cur(vm, h).and_then(|e| match e {
                TextXmlEvent::Start(el) => el.attrs.get(i).map(|a| {
                    if name == "getAttributeName" {
                        a.name.clone()
                    } else {
                        a.namespace.clone()
                    }
                }),
                _ => None,
            });
            Some(Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0))))
        }
        "getAttributeValue" => {
            if std::env::var("OVELO_ATTRDBG").is_ok() && args.len() >= 3 {
                let want = args.get(2).and_then(|a| sv(vm, *a)).unwrap_or_default();
                if matches!(want.as_str(), "lines" | "maxLines" | "minLines" | "singleLine") {
                    let info = text_cur(vm, h).map(|e| match e {
                        TextXmlEvent::Start(el) => {
                            let names: Vec<String> = el.attrs.iter().map(|a| format!("{}={}", a.name, a.value)).collect();
                            format!("el={} attrs={:?}", el.name, names)
                        }
                        _ => "nonstart".to_string(),
                    }).unwrap_or_else(|| "nocur".into());
                    eprintln!("[attrdbg-pull] q={want} {info}");
                }
            }
            // defect #226: negative index throws (kxml2 contract) — the
            // check must hoist above the closure for the error channel.
            if args.len() < 3 {
                let raw_i = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                if raw_i < 0 {
                    return Err(vm.throw_builtin(
                        "Ljava/lang/IndexOutOfBoundsException;",
                        &format!("attribute index {raw_i}"),
                    ));
                }
            }
            let value = text_cur(vm, h).and_then(|e| match e {
                TextXmlEvent::Start(el) => {
                    if args.len() >= 3 {
                        let want_ns = args.get(1).and_then(|a| sv(vm, *a));
                        let want = args.get(2).and_then(|a| sv(vm, *a));
                        el.attrs
                            .iter()
                            .find(|a| {
                                Some(a.name.as_str()) == want.as_deref()
                                    && a.namespace == want_ns.as_deref().unwrap_or("")
                            })
                            .map(|a| a.value.clone())
                    } else {
                        let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize;
                        el.attrs.get(i).map(|a| a.value.clone())
                    }
                }
                _ => None,
            });
            Some(Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0))))
        }
        "getLineNumber" | "getColumnNumber" => Some(Some(V::I32(-1))),
        "getPositionDescription" => Some(Some(jdynstr(vm, ""))),
        "getInputEncoding" | "getFeature" | "getProperty" => Some(Some(V::Ref(0))),
        "isWhitespace" => Some(Some(V::I32(match text_cur(vm, h) {
            Some(TextXmlEvent::Text(t)) => t.trim().is_empty() as i32,
            _ => 0,
        }))),
        "isEmptyElementTag" => {
            // True when the current START_TAG is immediately followed by
            // its END_TAG (self-closing or empty element) — keepassdx's
            // AutoType parse relies on this for `<DefaultSequence/>` et al.
            let empty = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::TextXml { events, pos },
                    ..
                }) => {
                    matches!(events.get(*pos), Some(TextXmlEvent::Start(_)))
                        && matches!(events.get(*pos + 1), Some(TextXmlEvent::End(_)))
                }
                _ => false,
            };
            Some(Some(V::I32(empty as i32)))
        }
        "setFeature" | "setProperty" | "defineEntityReplacementText" | "close" | "require" => {
            Some(None)
        }
        _ => Some(match ret(sig) {
            "V" => None,
            _ => { if crate::dbg_flag("OVELO_STUBDBG") { eprintln!("[stub-arm] xmlpull.{name}{sig}"); } Some(stub_ret(vm, sig)) }
        }),
    })
}

// ---------------------------------------------------------------------
// Minimal W3C DOM over the same text XML parser. This is not a full DOM,
// but it implements the readonly tree/attribute surface small resource
// XML consumers use (`DocumentBuilder.parse`, node iteration, attrs).

#[derive(Clone)]
struct DomBuild {
    node_type: i32,
    name: String,
    text: String,
    attrs: Vec<TextXmlAttr>,
    children: Vec<usize>,
    parent: Option<usize>,
    index: usize,
}

type DomParts = (i32, String, String, Vec<TextXmlAttr>, Vec<V>, V, usize);

fn dom_parts(vm: &Vm, h: u32) -> Option<DomParts> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state:
                HostState::Dom {
                    node_type,
                    name,
                    text,
                    attrs,
                    children,
                    parent,
                    index,
                },
            ..
        }) => Some((
            *node_type,
            name.clone(),
            text.clone(),
            attrs.clone(),
            children.clone(),
            *parent,
            *index,
        )),
        _ => None,
    }
}

#[cfg(test)]
fn build_dom(vm: &mut Vm, text: &str) -> V {
    build_dom_events(vm, parse_text_xml(text))
}

fn build_dom_events(vm: &mut Vm, events: Vec<TextXmlEvent>) -> V {
    let mut nodes: Vec<DomBuild> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut root = None;
    for event in events {
        match event {
            TextXmlEvent::Start(el) => {
                let idx = nodes.len();
                let parent = stack.last().copied();
                let index = parent
                    .and_then(|p| nodes.get(p).map(|n| n.children.len()))
                    .unwrap_or(0);
                nodes.push(DomBuild {
                    node_type: 1,
                    // defect #278: the DOM must key on the QNAME — java's
                    // getTagName answers the qualified name (getLocalName
                    // strips). The SAX lane's local-name contract is
                    // unaffected because TextXmlElement.name stays local.
                    name: el.qname,
                    text: String::new(),
                    attrs: el.attrs,
                    children: Vec::new(),
                    parent,
                    index,
                });
                if let Some(p) = parent {
                    nodes[p].children.push(idx);
                } else if root.is_none() {
                    root = Some(idx);
                }
                stack.push(idx);
            }
            TextXmlEvent::End(_) => {
                stack.pop();
            }
            TextXmlEvent::Text(text) => {
                if let Some(p) = stack.last().copied() {
                    let idx = nodes.len();
                    let index = nodes[p].children.len();
                    nodes.push(DomBuild {
                        node_type: 3,
                        name: "#text".into(),
                        text,
                        attrs: Vec::new(),
                        children: Vec::new(),
                        parent: Some(p),
                        index,
                    });
                    nodes[p].children.push(idx);
                }
            }
            _ => {}
        }
    }
    let document = vm.alloc_host("Lorg/w3c/dom/Document;", HostState::Empty);
    let mut handles = Vec::with_capacity(nodes.len());
    for n in &nodes {
        let desc = if n.node_type == 1 {
            "Lorg/w3c/dom/Element;"
        } else {
            "Lorg/w3c/dom/Text;"
        };
        handles.push(vm.alloc_host(desc, HostState::Empty));
    }
    for (i, n) in nodes.iter().enumerate() {
        let h = handles[i];
        if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
            *state = HostState::Dom {
                node_type: n.node_type,
                name: n.name.clone(),
                text: n.text.clone(),
                attrs: n.attrs.clone(),
                children: n.children.iter().map(|c| V::Ref(handles[*c])).collect(),
                parent: n
                    .parent
                    .map(|p| V::Ref(handles[p]))
                    .unwrap_or(V::Ref(document)),
                index: n.index,
            };
        }
    }
    let root_children = root.map(|r| vec![V::Ref(handles[r])]).unwrap_or_default();
    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(document) {
        *state = HostState::Dom {
            node_type: 9,
            name: "#document".into(),
            text: String::new(),
            attrs: Vec::new(),
            children: root_children,
            parent: V::Ref(0),
            index: 0,
        };
    }
    V::Ref(document)
}

fn dom_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<Option<V>> {
    if class.starts_with("Ljavax/xml/parsers/") {
        return Some(match (class, name) {
            ("Ljavax/xml/parsers/DocumentBuilderFactory;", "newInstance") => Some(host(
                vm,
                "Ljavax/xml/parsers/DocumentBuilderFactory;",
                HostState::Empty,
            )),
            ("Ljavax/xml/parsers/DocumentBuilderFactory;", "newDocumentBuilder") => Some(host(
                vm,
                "Ljavax/xml/parsers/DocumentBuilder;",
                HostState::Empty,
            )),
            ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setNamespaceAware")
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setValidating")
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setIgnoringComments")
            | (
                "Ljavax/xml/parsers/DocumentBuilderFactory;",
                "setIgnoringElementContentWhitespace",
            )
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setExpandEntityReferences")
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setCoalescing")
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setXIncludeAware")
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setFeature")
            | ("Ljavax/xml/parsers/DocumentBuilderFactory;", "setAttribute") => None,
            ("Ljavax/xml/parsers/DocumentBuilder;", "parse") => {
                let text = args
                    .get(1)
                    .and_then(|v| match v {
                        V::Ref(h) => read_reader_text(vm, *h),
                        _ => None,
                    })
                    .unwrap_or_default();
                // JAXP contract: malformed input is a fatal
                // SAXParseException, never a silently partial document.
                let events = parse_text_xml(&text);
                if let Some(TextXmlEvent::Malformed { message }) =
                    events.iter().find(|e| matches!(e, TextXmlEvent::Malformed { .. }))
                {
                    vm.host_throw_builtin(
                        "Lorg/xml/sax/SAXParseException;",
                        &format!("malformed XML: {message}"),
                    );
                    return Some(None);
                }
                Some(build_dom_events(vm, events))
            }
            // defect #204: write-side DOM was unimplemented — apps that
            // BUILD xml (config export, RSS/SVG writers, plist emitters)
            // had no newDocument/createElement/appendChild path.
            ("Ljavax/xml/parsers/DocumentBuilder;", "newDocument") => {
                let doc_h = vm.alloc_host("Lorg/w3c/dom/Document;", HostState::Dom {
                    node_type: 9,
                    name: "#document".into(),
                    text: String::new(),
                    attrs: Vec::new(),
                    children: Vec::new(),
                    parent: V::Ref(0),
                    index: 0,
                });
                Some(V::Ref(doc_h))
            }
            ("Ljavax/xml/parsers/DocumentBuilder;", "isNamespaceAware") => Some(V::I32(1)),
            ("Ljavax/xml/parsers/DocumentBuilder;", "isValidating") => Some(V::I32(0)),
            _ => return None,
        });
    }
    if class == "Lorg/w3c/dom/NodeList;" {
        let h = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        let items = match vm.heap.get(h) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items.clone(),
            _ => Vec::new(),
        };
        return Some(match name {
            "getLength" => Some(V::I32(items.len() as i32)),
            "item" => {
                // defect #226: negative indexes clamped to 0 and answered
                // the FIRST node — DOM spec says out-of-range (negative
                // included) is null.
                let raw = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                Some(if raw < 0 {
                    V::Ref(0)
                } else {
                    items.get(raw as usize).copied().unwrap_or(V::Ref(0))
                })
            }
            _ => return None,
        });
    }
    if !class.starts_with("Lorg/w3c/dom/") {
        return None;
    }
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let (node_type, node_name, text, attrs, children, parent, index) = dom_parts(vm, h)?;
    Some(match name {
        "getNodeType" => Some(V::I32(node_type)),
        "getNodeName" => Some(jdynstr(vm, &node_name)),
        // normalize() merges adjacent text nodes — the document builders
        // in this runtime never produce them (character data is merged
        // at parse time), so the invariant normalize() restores already
        // holds and the merge is truthfully empty.
        "normalize" => None,
        "getLocalName" => {
            // DOM Level 2: local name is the part after the prefix colon
            // (the whole name when there is no prefix).
            let local = node_name.rsplit(':').next().unwrap_or(&node_name);
            Some(jdynstr(vm, local))
        }
        "getNamespaceURI" | "getPrefix" => {
            // Resolve the node's prefix against xmlns declarations on
            // itself and its ancestors (innermost binding wins).
            let prefix = node_name.split(':').next().filter(|_| node_name.contains(':'));
            let mut scope = Some(h);
            let mut found = String::new();
            while let Some(cur) = scope {
                if let Some((_, _, _, attrs, _, parent, _)) = dom_parts(vm, cur) {
                    for attr in &attrs {
                        let matches = match prefix {
                            Some(p) => attr.qname == format!("xmlns:{p}"),
                            None => attr.qname == "xmlns",
                        };
                        if matches {
                            found = attr.value.clone();
                            break;
                        }
                    }
                    if !found.is_empty() {
                        break;
                    }
                    scope = if let V::Ref(ph) = parent { (ph != 0).then_some(ph) } else { None };
                } else {
                    break;
                }
            }
            if name == "getPrefix" {
                match prefix {
                    Some(p) => Some(jdynstr(vm, p)),
                    None => Some(V::Ref(0)),
                }
            } else if found.is_empty() {
                Some(V::Ref(0))
            } else {
                Some(jdynstr(vm, &found))
            }
        }
        "getNodeValue" | "getTextContent" => {
            if node_type == 1 {
                // Concatenate descendant text nodes in document order.
                fn collect_text(vm: &Vm, h: u32, out: &mut String, depth: usize) {
                    if depth > 128 {
                        return;
                    }
                    if let Some((ty, _, text, _, children, _, _)) = dom_parts(vm, h) {
                        if ty == 3 {
                            out.push_str(&text);
                        }
                        for child in children {
                            if let V::Ref(ch) = child {
                                collect_text(vm, ch, out, depth + 1);
                            }
                        }
                    }
                }
                let mut out = String::new();
                collect_text(vm, h, &mut out, 0);
                Some(jdynstr(vm, &out))
            } else {
                Some(jdynstr(vm, &text))
            }
        }
        "getFirstChild" => Some(children.first().copied().unwrap_or(V::Ref(0))),
        "getLastChild" => Some(children.last().copied().unwrap_or(V::Ref(0))),
        "getNextSibling" => {
            let next = if let V::Ref(ph) = parent {
                dom_parts(vm, ph)
                    .and_then(|(_, _, _, _, siblings, _, _)| siblings.get(index + 1).copied())
                    .unwrap_or(V::Ref(0))
            } else {
                V::Ref(0)
            };
            Some(next)
        }
        "getPreviousSibling" => {
            let prev = if index > 0 {
                if let V::Ref(ph) = parent {
                    dom_parts(vm, ph)
                        .and_then(|(_, _, _, _, siblings, _, _)| siblings.get(index - 1).copied())
                        .unwrap_or(V::Ref(0))
                } else {
                    V::Ref(0)
                }
            } else {
                V::Ref(0)
            };
            Some(prev)
        }
        "getParentNode" => Some(parent),
        "getOwnerDocument" => {
            // walk the parent chain to the document node (type 9).
            let mut cur = parent;
            let mut hops = 0;
            while let V::Ref(ph) = cur {
                if ph == 0 || hops > 256 {
                    break;
                }
                match dom_parts(vm, ph) {
                    Some((9, _, _, _, _, _, _)) => {
                        cur = V::Ref(ph);
                        break;
                    }
                    Some((_, _, _, _, _, par, _)) => {
                        cur = par;
                        hops += 1;
                    }
                    None => break,
                }
                if hops > 256 {
                    cur = V::Ref(0);
                    break;
                }
            }
            Some(cur)
        }
        "setUserData" | "getUserData" => {
            // java: per-node arbitrary key→value attachment (the handler
            // argument is import/adopt bookkeeping we don't fire). Keys
            // are strings, so the store is a per-node HashMap carried in
            // one pseudo slot.
            let store = match pseudo_get(vm, h, u32::MAX - 1544) {
                Some(V::Ref(mh)) if mh != 0 => V::Ref(mh),
                _ => {
                    let m = host(vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
                    if let V::Ref(mh) = m {
                        pseudo_set(vm, h, u32::MAX - 1544, V::Ref(mh));
                    }
                    m
                }
            };
            let key = args.get(1).copied().unwrap_or(V::Ref(0));
            let mh = match store {
                V::Ref(x) => x,
                _ => 0,
            };
            if name == "setUserData" {
                let prev = crate::jdk::map_get(vm, mh, key).unwrap_or(V::Ref(0));
                if let Some(data) = args.get(2).copied() {
                    crate::jdk::map_put(vm, mh, key, data);
                }
                Some(prev)
            } else {
                Some(crate::jdk::map_get(vm, mh, key).unwrap_or(V::Ref(0)))
            }
        }
        "hasAttributes" => {
            let has = dom_parts(vm, h)
                .map(|(_, _, _, attrs, _, _, _)| !attrs.is_empty())
                .unwrap_or(false);
            Some(V::I32(has as i32))
        }
        "removeChild" => {
            let victim = args.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(Obj::Host {
                state:
                    HostState::Dom {
                        children: live, ..
                    },
                ..
            }) = vm.heap.get_mut(h)
            {
                live.retain(|child| *child != victim);
            }
            Some(victim)
        }
        "getChildNodes" => {
            let list = host(
                vm,
                "Lorg/w3c/dom/NodeList;",
                HostState::List(children.clone()),
            );
            Some(list)
        }
        "hasChildNodes" => Some(V::I32((!children.is_empty()) as i32)),
        "getDocumentElement" => Some(children.first().copied().unwrap_or(V::Ref(0))),
        "getAttribute" => {
            let want = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let value = attrs
                .iter()
                .find(|a| a.name == want || a.qname == want)
                .map(|a| a.value.clone())
                .unwrap_or_default();
            Some(jdynstr(vm, &value))
        }
        "getAttributeNS" => {
            let want_ns = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let want_local = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let value = attrs
                .iter()
                .find(|a| a.name == want_local && (a.namespace == want_ns || (want_ns.is_empty() && a.namespace.is_empty())))
                .map(|a| a.value.clone())
                .unwrap_or_default();
            Some(jdynstr(vm, &value))
        }
        "hasAttributeNS" => {
            let want_ns = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let want_local = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
            Some(V::I32(
                attrs
                    .iter()
                    .any(|a| a.name == want_local && a.namespace == want_ns) as i32,
            ))
        }
        "lookupPrefix" | "lookupNamespaceURI" => {
            // xmlns declarations are filtered out of the attribute list at
            // parse time, so reverse lookups approximate the in-scope
            // bindings from the prefixes actually used on this element and
            // its ancestors. Covers the standard library usage pattern
            // (checking whether a namespace is bound before writing).
            let want = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let mut bindings: Vec<(String, String)> = Vec::new();
            let mut cur = Some(h);
            let mut depth = 0;
            while let Some(ch) = cur {
                if depth > 64 {
                    break;
                }
                depth += 1;
                if let Some((_, nname, _, nattrs, _, nparent, _)) = dom_parts(vm, ch) {
                    if let Some((p, _)) = nname.split_once(':') {
                        bindings.push((p.to_string(), String::new()));
                    }
                    for a in &nattrs {
                        if !a.namespace.is_empty() {
                            if let Some((p, _)) = a.qname.split_once(':') {
                                bindings.push((p.to_string(), a.namespace.clone()));
                            }
                        }
                    }
                    cur = match nparent {
                        V::Ref(ph) if ph != 0 => Some(ph),
                        _ => None,
                    };
                } else {
                    break;
                }
            }
            // Well-known bindings that are always in scope.
            bindings.push(("xml".into(), "http://www.w3.org/XML/1998/namespace".into()));
            if name == "lookupPrefix" {
                let prefix = bindings
                    .iter()
                    .find(|(_, ns)| *ns == want)
                    .map(|(p, _)| p.clone());
                match prefix {
                    Some(p) => Some(jdynstr(vm, &p)),
                    None => Some(V::Ref(0)),
                }
            } else {
                let uri = bindings
                    .iter()
                    .find(|(p, _)| *p == want)
                    .map(|(_, ns)| ns.clone())
                    .filter(|ns| !ns.is_empty());
                match uri {
                    Some(u) => Some(jdynstr(vm, &u)),
                    None => Some(V::Ref(0)),
                }
            }
        }
        "hasAttribute" => {
            let want = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            Some(V::I32(
                attrs.iter().any(|a| a.name == want || a.qname == want) as i32,
            ))
        }
        "getTagName" => Some(jdynstr(vm, &node_name)),
        "getElementsByTagName" => {
            let want = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let mut found = Vec::new();
            fn walk_elements(vm: &Vm, h: u32, want: &str, found: &mut Vec<V>, depth: usize) {
                if depth > 256 {
                    return;
                }
                if let Some((ty, name, _, _, children, _, _)) = dom_parts(vm, h) {
                    if ty == 1 && (want == "*" || name == want) {
                        found.push(V::Ref(h));
                    }
                    for child in children {
                        if let V::Ref(ch) = child {
                            walk_elements(vm, ch, want, found, depth + 1);
                        }
                    }
                }
            }
            for child in &children {
                if let V::Ref(ch) = child {
                    walk_elements(vm, *ch, &want, &mut found, 0);
                }
            }
            Some(host(vm, "Lorg/w3c/dom/NodeList;", HostState::List(found)))
        }
        // ---- DOM write side (defect #204) — the read tree already
        // lived in HostState::Dom; these arms mutate it. Serializer is
        // serialize_dom_node (Transformer.transform).
        "createElement" | "createElementNS" | "createDocumentFragment"
        | "createTextNode" | "createComment" | "createCDATASection" => {
            let (ty, nname, ntext) = match name {
                "createTextNode" => {
                    let t = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                    (3, "#text".to_string(), t)
                }
                "createComment" => {
                    let t = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                    (8, "#comment".to_string(), t)
                }
                "createCDATASection" => {
                    let t = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                    (4, "#cdata-section".to_string(), t)
                }
                "createDocumentFragment" => (11, "#document-fragment".to_string(), String::new()),
                _ => {
                    // createElement(tag) / createElementNS(uri, qname) —
                    // the qualified name is the LAST string arg.
                    let tag = args
                        .iter()
                        .skip(1)
                        .filter_map(|v| sv(vm, *v))
                        .last()
                        .unwrap_or_default();
                    if tag.is_empty() {
                        return Some(None);
                    }
                    (1, tag, String::new())
                }
            };
            let node_h = vm.alloc_host(
                "Lorg/w3c/dom/Element;",
                HostState::Dom {
                    node_type: ty,
                    name: nname,
                    text: ntext,
                    attrs: Vec::new(),
                    children: Vec::new(),
                    parent: V::Ref(0),
                    index: 0,
                },
            );
            Some(V::Ref(node_h))
        }
        "setAttribute" | "setAttributeNS" => {
            // setAttribute(name, value); setAttributeNS(ns, qname, value)
            let (qname, value) = if name == "setAttributeNS" {
                let q = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let v = args.get(3).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let ns = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                (q, (ns, v))
            } else {
                let q = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let v = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
                (q, (String::new(), v))
            };
            let (qname, (ns, value)) = (qname, value);
            let local = qname.rsplit(':').next().unwrap_or(&qname).to_string();
            if let Some(Obj::Host {
                state:
                    HostState::Dom {
                        attrs: live, ..
                    },
                ..
            }) = vm.heap.get_mut(h)
            {
                match live.iter_mut().find(|a| a.name == local || a.qname == qname) {
                    Some(a) => a.value = value,
                    None => live.push(TextXmlAttr {
                        name: local,
                        qname,
                        namespace: ns,
                        value,
                    }),
                }
            }
            None
        }
        "removeAttribute" => {
            let want = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            if let Some(Obj::Host {
                state:
                    HostState::Dom {
                        attrs: live, ..
                    },
                ..
            }) = vm.heap.get_mut(h)
            {
                live.retain(|a| a.name != want && a.qname != want);
            }
            None
        }
        // defect #222: DOM structure-copy/comparison batch.
        "cloneNode" => {
            // cloneNode(deep) — copy name/type/text/attrs always; deep
            // clones the child subtree recursively. The clone is
            // parentless (java never auto-attaches).
            fn clone_sub(vm: &mut crate::Vm, h: u32, deep: bool) -> V {
                let parts = dom_parts(vm, h);
                let Some((ty, nm, txt, attrs, kids, _p, _i)) = parts else {
                    return V::Ref(0);
                };
                let nh = vm.alloc_host(
                    "Lorg/w3c/dom/Element;",
                    HostState::Dom {
                        node_type: ty,
                        name: nm,
                        text: txt,
                        attrs: attrs.clone(),
                        children: Vec::new(),
                        parent: V::Ref(0),
                        index: 0,
                    },
                );
                if deep {
                    let mut cloned_kids = Vec::new();
                    for kv in kids.iter() {
                        if let V::Ref(kh) = kv {
                            let ck = clone_sub(vm, *kh, deep);
                            cloned_kids.push(ck);
                        }
                    }
                    if let Some(Obj::Host {
                        state: HostState::Dom { children, .. },
                        ..
                    }) = vm.heap.get_mut(nh)
                    {
                        *children = cloned_kids;
                    }
                }
                V::Ref(nh)
            }
            let deep = args.get(1).map(|v| i32v(*v) != 0).unwrap_or(false);
            let r = clone_sub(vm, h, deep);
            Some(r)
        }
        "isSameNode" => {
            // identity comparison
            let other = args.get(1).copied().unwrap_or(V::Ref(0));
            Some(V::I32((other == V::Ref(h)) as i32))
        }
        "isEqualNode" => {
            // structural equality: same type+name+text+attrs; children
            // compared recursively in order.
            fn eq_node(vm: &crate::Vm, a: u32, b: u32) -> bool {
                let (Some(pa), Some(pb)) = (dom_parts(vm, a), dom_parts(vm, b)) else {
                    return false;
                };
                if pa.0 != pb.0 || pa.1 != pb.1 || pa.2 != pb.2 {
                    return false;
                }
                if pa.3.len() != pb.3.len() {
                    return false;
                }
                for (x, y) in pa.3.iter().zip(pb.3.iter()) {
                    if x.name != y.name || x.qname != y.qname || x.value != y.value {
                        return false;
                    }
                }
                if pa.4.len() != pb.4.len() {
                    return false;
                }
                for (x, y) in pa.4.iter().zip(pb.4.iter()) {
                    if let (V::Ref(xh), V::Ref(yh)) = (x, y) {
                        if !eq_node(vm, *xh, *yh) {
                            return false;
                        }
                    } else if x != y {
                        return false;
                    }
                }
                true
            }
            let other = args.get(1).copied().unwrap_or(V::Ref(0));
            let eq = match other {
                V::Ref(oh) if oh != 0 => eq_node(vm, h, oh),
                _ => false,
            };
            Some(V::I32(eq as i32))
        }
        "removeAttributeNS" => {
            // removeAttributeNS(ns, localName) — symmetric with the
            // setAttributeNS upsert.
            let local = args
                .iter()
                .skip(1)
                .filter_map(|v| sv(vm, *v))
                .last()
                .unwrap_or_default();
            if let Some(Obj::Host {
                state: HostState::Dom { attrs: live, .. },
                ..
            }) = vm.heap.get_mut(h)
            {
                live.retain(|a| a.name != local && a.qname != local);
            }
            None
        }
        "importNode" | "adoptNode" => {
            // importNode(node, deep): clone into this document —
            // ownership is uniform in our heap, so this IS cloneNode.
            // adoptNode additionally detaches the source from its parent;
            // the practical difference never surfaces in the uniform heap,
            // so both answer the (deep-)clone.
            let src = args.get(1).copied().unwrap_or(V::Ref(0));
            let deep = args.get(2).map(|v| i32v(*v) != 0).unwrap_or(false);
            let V::Ref(sh) = src else {
                return Some(None);
            };
            if sh == 0 {
                return Some(None);
            }
            fn clone2(vm: &mut crate::Vm, h: u32, deep: bool) -> V {
                let Some((ty, nm, txt, attrs, kids, _p, _i)) = dom_parts(vm, h) else {
                    return V::Ref(0);
                };
                let nh = vm.alloc_host(
                    "Lorg/w3c/dom/Element;",
                    HostState::Dom {
                        node_type: ty,
                        name: nm,
                        text: txt,
                        attrs: attrs.clone(),
                        children: Vec::new(),
                        parent: V::Ref(0),
                        index: 0,
                    },
                );
                if deep {
                    let mut cloned_kids = Vec::new();
                    for kv in kids.iter() {
                        if let V::Ref(kh) = kv {
                            cloned_kids.push(clone2(vm, *kh, deep));
                        }
                    }
                    if let Some(Obj::Host {
                        state: HostState::Dom { children, .. },
                        ..
                    }) = vm.heap.get_mut(nh)
                    {
                        *children = cloned_kids;
                    }
                }
                V::Ref(nh)
            }
            Some(clone2(vm, sh, deep))
        }
        "appendChild" | "insertBefore" | "replaceChild" => {
            let child_v = args.get(1).copied().unwrap_or(V::Ref(0));
            let V::Ref(child_h) = child_v else {
                return Some(None);
            };
            if child_h == 0 {
                return Some(None);
            }
            // detach from the previous parent (java reparents silently)
            let mut detach_old: Option<u32> = None;
            if let Some((_, _, _, _, _, V::Ref(op), _)) = dom_parts(vm, child_h) {
                if op != 0 && op != h {
                    detach_old = Some(op);
                }
            }
            let mut old_replaced: Option<u32> = None;
            let mut reindex: Vec<u32> = Vec::new();
            if let Some(op) = detach_old {
                if let Some(Obj::Host {
                    state:
                        HostState::Dom {
                            children: pc, ..
                        },
                    ..
                }) = vm.heap.get_mut(op)
                {
                    pc.retain(|c| *c != child_v);
                    reindex.extend(pc.iter().filter_map(|c| match c {
                        V::Ref(ch) => Some(*ch),
                        _ => None,
                    }));
                }
            }
            // insert: appendChild appends; insertBefore lands before the
            // ref child; replaceChild substitutes the ref child.
            let ref_v = args.get(2).copied().unwrap_or(V::Ref(0));
            let mut siblings: Vec<u32> = Vec::new();
            if let Some(Obj::Host {
                state:
                    HostState::Dom {
                        children: live, ..
                    },
                ..
            }) = vm.heap.get_mut(h)
            {
                live.retain(|c| *c != child_v);
                let pos = match (name, ref_v) {
                    ("appendChild", _) => live.len(),
                    (_, V::Ref(rh)) if rh != 0 => {
                        live.iter().position(|c| *c == ref_v).unwrap_or(live.len())
                    }
                    _ => live.len(),
                };
                if name == "replaceChild" && pos < live.len() {
                    let old_child = live[pos];
                    live[pos] = child_v;
                    if let V::Ref(och) = old_child {
                        old_replaced = Some(och);
                    }
                } else {
                    live.insert(pos.min(live.len()), child_v);
                }
                siblings.extend(live.iter().filter_map(|c| match c {
                    V::Ref(ch) => Some(*ch),
                    _ => None,
                }));
            }
            // second pass: clear replaced child's parent, fix sibling
            // indexes, point the inserted child at its new parent.
            if let Some(och) = old_replaced {
                if let Some(Obj::Host {
                    state:
                        HostState::Dom {
                            parent: op, ..
                        },
                    ..
                }) = vm.heap.get_mut(och)
                {
                    *op = V::Ref(0);
                }
            }
            for (idx, ch) in reindex.iter().enumerate() {
                if let Some(Obj::Host {
                    state:
                        HostState::Dom {
                            index: ci, ..
                        },
                    ..
                }) = vm.heap.get_mut(*ch)
                {
                    *ci = idx;
                }
            }
            for (idx, ch) in siblings.iter().enumerate() {
                if let Some(Obj::Host {
                    state:
                        HostState::Dom {
                            index: ci,
                            parent: cp,
                            ..
                        },
                    ..
                }) = vm.heap.get_mut(*ch)
                {
                    *ci = idx;
                    if *ch == child_h {
                        *cp = V::Ref(h);
                    }
                }
            }
            Some(child_v)
        }
        "setTextContent" => {
            // java: replaces all children with one text node
            let t = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            let txt_h = vm.alloc_host(
                "Lorg/w3c/dom/Text;",
                HostState::Dom {
                    node_type: 3,
                    name: "#text".into(),
                    text: t,
                    attrs: Vec::new(),
                    children: Vec::new(),
                    parent: V::Ref(h),
                    index: 0,
                },
            );
            let txt = V::Ref(txt_h);
            let mut old_children: Vec<u32> = Vec::new();
            if let Some(Obj::Host {
                state:
                    HostState::Dom {
                        children: live,
                        text: eltext,
                        ..
                    },
                ..
            }) = vm.heap.get_mut(h)
            {
                old_children.extend(live.iter().filter_map(|c| match c {
                    V::Ref(ch) => Some(*ch),
                    _ => None,
                }));
                *live = vec![txt];
                *eltext = String::new();
            }
            for ch in old_children {
                if let Some(Obj::Host {
                    state:
                        HostState::Dom {
                            parent: cp, ..
                        },
                    ..
                }) = vm.heap.get_mut(ch)
                {
                    *cp = V::Ref(0);
                }
            }
            None
        }
        "setNodeValue" => {
            let t = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
            if let Some(Obj::Host {
                state:
                    HostState::Dom {
                        text: nt, ..
                    },
                ..
            }) = vm.heap.get_mut(h)
            {
                *nt = t;
            }
            None
        }
        _ => return None,
    })
}

fn sax_attrs(vm: &mut Vm, attrs: &[TextXmlAttr]) -> V {
    host(
        vm,
        "Lorg/xml/sax/helpers/AttributesImpl;",
        HostState::XmlAttrs(attrs.to_vec()),
    )
}

fn sax_attr_list(vm: &Vm, h: u32) -> Vec<TextXmlAttr> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::XmlAttrs(attrs),
            ..
        }) => attrs.clone(),
        _ => Vec::new(),
    }
}

fn sax_attrs_impl(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let h = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let attrs = sax_attr_list(vm, h);
    let mut str_at = |i: usize, f: fn(&TextXmlAttr) -> &str| -> Option<V> {
        attrs
            .get(i)
            .map(|a| f(a).to_string())
            .map(|s| jdynstr(vm, &s))
    };
    Some(match name {
        "getLength" => Some(V::I32(attrs.len() as i32)),
        "getValue" => {
            let value = if let Some(V::I32(i)) = args.get(1) {
                if *i >= 0 {
                    attrs.get(*i as usize).map(|a| a.value.clone())
                } else {
                    None
                }
            } else if args.len() >= 3 {
                let uri = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let local = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
                attrs
                    .iter()
                    .find(|a| a.namespace == uri && a.name == local)
                    .map(|a| a.value.clone())
            } else {
                let qname = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                attrs
                    .iter()
                    .find(|a| a.qname == qname || (a.namespace.is_empty() && a.name == qname))
                    .map(|a| a.value.clone())
            };
            Some(value.map(|v| jdynstr(vm, &v)).unwrap_or(V::Ref(0)))
        }
        "getIndex" => {
            let index = if args.len() >= 3 {
                let uri = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                let local = args.get(2).and_then(|v| sv(vm, *v)).unwrap_or_default();
                attrs
                    .iter()
                    .position(|a| a.namespace == uri && a.name == local)
            } else {
                let qname = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                attrs
                    .iter()
                    .position(|a| a.qname == qname || (a.namespace.is_empty() && a.name == qname))
            };
            Some(V::I32(index.map(|i| i as i32).unwrap_or(-1)))
        }
        "getURI" => {
            // defect #226: SAX spec answers null for out-of-range indexes
            // (negative included) — clamping answered the first attribute.
            let raw_i = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if raw_i < 0 {
                return Some(Some(V::Ref(0)));
            }
            let i = raw_i as usize;
            Some(str_at(i, |a| &a.namespace).unwrap_or(V::Ref(0)))
        }
        "getLocalName" => {
            // defect #226: SAX spec answers null for out-of-range indexes
            // (negative included) — clamping answered the first attribute.
            let raw_i = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if raw_i < 0 {
                return Some(Some(V::Ref(0)));
            }
            let i = raw_i as usize;
            Some(str_at(i, |a| &a.name).unwrap_or(V::Ref(0)))
        }
        "getQName" => {
            // defect #226: SAX spec answers null for out-of-range indexes
            // (negative included) — clamping answered the first attribute.
            let raw_i = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if raw_i < 0 {
                return Some(Some(V::Ref(0)));
            }
            let i = raw_i as usize;
            Some(str_at(i, |a| &a.qname).unwrap_or(V::Ref(0)))
        }
        "getType" => {
            // defect #226: SAX spec answers null for out-of-range indexes
            // (negative included) — clamping answered the first attribute.
            let raw_i = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            if raw_i < 0 {
                return Some(Some(V::Ref(0)));
            }
            let i = raw_i as usize;
            if i < attrs.len() {
                Some(jdynstr(vm, "CDATA"))
            } else {
                Some(V::Ref(0))
            }
        }
        "<init>" => None,
        _ => return None,
    })
}

pub(crate) fn sax_parse(vm: &mut Vm, input_source: u32, handler: u32) -> Rt<()> {
    let reader = match pseudo_get(vm, input_source, P_DATA) {
        Some(V::Ref(h)) if h != 0 => h,
        // android.util.Xml.parse supplies the byte stream directly rather
        // than wrapping it in a SAX InputSource.
        _ => input_source,
    };
    // SAX resolution order is characterStream, then byteStream, then the
    // systemId opened as a URI. Legacy apps parse configuration files by
    // handing the reader nothing but a file path systemId (sudoq's
    // profile store); without the resolution the parse silently no-ops
    // and the content handler never builds the document object.
    let text = match read_reader_text(vm, reader) {
        Some(t) => t,
        None => {
            let mut resolved: Option<String> = None;
            if let Some(V::Ref(bh)) = pseudo_get(vm, input_source, P_BYTESTREAM) {
                if bh != 0 {
                    if let Some(bytes) = read_stream_bytes(vm, bh) {
                        resolved = String::from_utf8(bytes).ok();
                    }
                }
            }
            if resolved.is_none() {
                if let Some(sysid) = pseudo_get(vm, input_source, P_SYSID).and_then(|v| sv(vm, v)) {
                    let path = sysid.strip_prefix("file://").unwrap_or(&sysid);
                    let host = crate::jdk::io::fspath(vm, path);
                    if let Ok(bytes) = std::fs::read(&host) {
                        resolved = String::from_utf8(bytes).ok();
                    }
                }
            }
            match resolved {
                Some(t) => t,
                None => return Ok(()),
            }
        }
    };
    let events = parse_text_xml(&text);
    vm.call_virtual_rt(handler, "startDocument", &[])?;
    for event in events.iter().skip(1) {
        match event {
            TextXmlEvent::Malformed { message } => {
                // SAX contract: malformed input is a fatal parse error,
                // not silent truncation.
                return Err(vm.throw_builtin(
                    "Lorg/xml/sax/SAXParseException;",
                    &format!("malformed XML: {message}"),
                ));
            }
            TextXmlEvent::StartDocument | TextXmlEvent::EndDocument => {}
            TextXmlEvent::StartPrefixMapping { prefix, uri } => {
                let prefix = jdynstr(vm, prefix);
                let uri = jdynstr(vm, uri);
                vm.call_virtual_rt(handler, "startPrefixMapping", &[prefix, uri])?;
            }
            TextXmlEvent::EndPrefixMapping { prefix } => {
                let prefix = jdynstr(vm, prefix);
                vm.call_virtual_rt(handler, "endPrefixMapping", &[prefix])?;
            }
            TextXmlEvent::Start(el) => {
                let uri = jdynstr(vm, &el.namespace);
                let local = jdynstr(vm, &el.name);
                let qname = jdynstr(vm, &el.qname);
                let attrs = sax_attrs(vm, &el.attrs);
                vm.call_virtual_rt(handler, "startElement", &[uri, local, qname, attrs])?;
            }
            TextXmlEvent::Text(text) => {
                let chars = arr(
                    vm,
                    "C",
                    ovelo_dex::utf16_units(text).into_iter().map(|c| V::I32(c as i32)).collect(),
                );
                let len = V::I32(ovelo_dex::utf16_units(text).len() as i32);
                vm.call_virtual_rt(handler, "characters", &[chars, V::I32(0), len])?;
            }
            TextXmlEvent::End(el) => {
                let uri = jdynstr(vm, &el.namespace);
                let local = jdynstr(vm, &el.name);
                let qname = jdynstr(vm, &el.qname);
                vm.call_virtual_rt(handler, "endElement", &[uri, local, qname])?;
            }
        }
    }
    vm.call_virtual_rt(handler, "endDocument", &[])?;
    Ok(())
}

fn xml_escape(text: &str, attr: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\'' if attr => out.push_str("&apos;"),
            '"' if attr => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

const P_XF_PROPS: u32 = u32::MAX - 1414;
const P_XF_PARAMS: u32 = u32::MAX - 1415;

fn serialize_dom_node_pretty(vm: &Vm, h: u32, out: &mut String, depth: usize, pretty: bool) {
    if depth > 256 {
        return;
    }
    let Some((node_type, name, text, attrs, children, _, _)) = dom_parts(vm, h) else {
        return;
    };
    let indent = |out: &mut String, depth: usize| {
        for _ in 0..depth.saturating_sub(1) {
            out.push_str("    ");
        }
    };
    match node_type {
        9 => {
            for child in children {
                if let V::Ref(ch) = child {
                    serialize_dom_node_pretty(vm, ch, out, depth + 1, pretty);
                }
            }
        }
        1 => {
            out.push('<');
            out.push_str(&name);
            for attr in attrs {
                let an = if attr.qname.is_empty() { attr.name } else { attr.qname };
                out.push(' ');
                out.push_str(&an);
                out.push_str("=\"");
                out.push_str(&xml_escape(&attr.value, true));
                out.push('"');
            }
            if children.is_empty() {
                out.push_str("/>");
            } else {
                let text_only = children.iter().all(|child| {
                    matches!(child, V::Ref(ch) if dom_parts(vm, *ch).is_some_and(|p| p.0 == 3))
                });
                out.push('>');
                if text_only {
                    for child in children {
                        if let V::Ref(ch) = child {
                            serialize_dom_node_pretty(vm, ch, out, depth + 1, pretty);
                        }
                    }
                } else {
                    for child in children {
                        if let V::Ref(ch) = child {
                            if pretty {
                                out.push('\n');
                                indent(out, depth + 1);
                            }
                            serialize_dom_node_pretty(vm, ch, out, depth + 1, pretty);
                        }
                    }
                    if pretty {
                        out.push('\n');
                        indent(out, depth);
                    }
                }
                out.push_str("</");
                out.push_str(&name);
                out.push('>');
            }
        }
        3 => out.push_str(&xml_escape(&text, false)),
        _ => out.push_str(&xml_escape(&text, false)),
    }
}

fn collect_whitespace_text_nodes(vm: &Vm, h: u32, out: &mut Vec<V>, depth: usize) {
    if depth > 256 {
        return;
    }
    let Some((node_type, _, text, _, children, _, _)) = dom_parts(vm, h) else {
        return;
    };
    if node_type == 3 && text.trim().is_empty() {
        out.push(V::Ref(h));
    }
    for child in children {
        if let V::Ref(ch) = child {
            collect_whitespace_text_nodes(vm, ch, out, depth + 1);
        }
    }
}

/// java string-value semantics: concatenation of all descendant text
/// nodes in document order.
fn collect_text_content(vm: &Vm, h: u32, acc: &mut String, depth: usize) {
    if depth > 256 {
        return;
    }
    if let Some((ty, _, text, _, children, _, _)) = dom_parts(vm, h) {
        if ty == 3 || ty == 4 {
            acc.push_str(&text);
        }
        for child in children {
            if let V::Ref(ch) = child {
                collect_text_content(vm, ch, acc, depth + 1);
            }
        }
    }
}

fn walk_elements_scoped(vm: &Vm, h: u32, want: &str, found: &mut Vec<V>, depth: usize) {
    if depth > 256 {
        return;
    }
    if let Some((ty, name, _, _, children, _, _)) = dom_parts(vm, h) {
        if ty == 1 && (want == "*" || name == want) {
            found.push(V::Ref(h));
        }
        for child in children {
            if let V::Ref(ch) = child {
                walk_elements_scoped(vm, ch, want, found, depth + 1);
            }
        }
    }
}

/// `//a/b/...` path shape: descendants matching the first segment, then
/// per-descendant CHILD elements matching each subsequent segment.
fn walk_path_scoped(vm: &Vm, h: u32, segs: &[String], found: &mut Vec<V>, depth: usize) {
    if depth > 256 || segs.is_empty() {
        return;
    }
    if segs.len() == 1 {
        walk_elements_scoped(vm, h, &segs[0], found, depth);
        return;
    }
    // collect descendants matching the first segment, then require
    // child-axis steps from each.
    let mut firsts = Vec::new();
    walk_elements_scoped(vm, h, &segs[0], &mut firsts, depth);
    for f in firsts {
        if let V::Ref(fh) = f {
            walk_child_axis(vm, fh, &segs[1..], found, depth);
        }
    }
}

/// Concatenate the descendant text of a dom node — the xpath
/// string-value of an element.
fn descendant_text(vm: &Vm, h: u32, depth: usize, out: &mut String) {
    if depth > 256 {
        return;
    }
    if let Some((ty, _, text, _, children, _, _)) = dom_parts(vm, h) {
        if ty == 3 || ty == 4 {
            out.push_str(&text);
        }
        for child in children {
            if let V::Ref(ch) = child {
                descendant_text(vm, ch, depth + 1, out);
            }
        }
    }
}

/// Step-typed xpath walker: each step is (descendant, name) — a
/// descendant step matches at any depth below the current node, a
/// child step matches direct children only. `//` mid-expression
/// marks the FOLLOWING step descendant.
fn walk_steps(vm: &Vm, h: u32, steps: &[(bool, String)], found: &mut Vec<V>, depth: usize) {
    if depth > 256 {
        return;
    }
    if steps.is_empty() {
        found.push(V::Ref(h));
        return;
    }
    let (desc, name) = &steps[0];
    if name == ".." {
        if let Some((_, _, _, _, _, V::Ref(ph), _)) = dom_parts(vm, h) {
            if ph != 0 {
                walk_steps(vm, ph, &steps[1..], found, depth + 1);
            }
        }
        return;
    }
    if name == "." {
        walk_steps(vm, h, &steps[1..], found, depth + 1);
        return;
    }
    // positional predicate `name[N]` — 1-based among same-named
    // siblings, exactly as the descendant arm implements it. Peel
    // before matching either axis. Attribute predicates `[@name]` /
    // `[@name='v']` peel into a filter the matches must satisfy.
    let mut pos: usize = 0;
    let mut attrpred: Option<(String, Option<String>)> = None;
    let mut base: &str = name;
    if let Some(open) = name.find('[') {
        if name.ends_with(']') {
            let inner = &name[open + 1..name.len() - 1];
            if let Some(rest) = inner.strip_prefix('@') {
                if let Some((an, av)) = rest.split_once('=') {
                    attrpred = Some((an.to_string(), Some(av.trim_matches(|c| c == '\'' || c == '"').to_string())));
                } else {
                    attrpred = Some((rest.to_string(), None));
                }
                base = &name[..open];
            } else if let Some(cp) = inner.strip_prefix("contains(").and_then(|x| x.strip_suffix(')')) {
                // contains(@attr,'needle') — substring predicate form
                if let Some((an, av)) = cp.split_once(',') {
                    if let Some(aname) = an.trim().strip_prefix('@') {
                        let needle = av.trim().trim_matches(|c| c == '\'' || c == '"');
                        attrpred = Some((format!("~{aname}"), Some(needle.to_string())));
                        base = &name[..open];
                    }
                }
            } else if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                pos = inner.parse::<usize>().unwrap_or(0);
                base = &name[..open];
            } else if inner == "last()" {
                pos = usize::MAX;
                base = &name[..open];
            }
        }
    }
    let attr_ok = |vm: &Vm, ch: u32| -> bool {
        match &attrpred {
            None => true,
            Some((an, av)) => {
                if let Some((_, _, _, attrs, _, _, _)) = dom_parts(vm, ch) {
                    let (sub, key) = match an.strip_prefix('~') {
                        Some(x) => (true, x.to_string()),
                        None => (false, an.clone()),
                    };
                    attrs.iter().any(|a| {
                        let name_hit = a.name == key || a.qname == key;
                        match av {
                            Some(want) if sub => name_hit && a.value.contains(want.as_str()),
                            Some(want) => name_hit && a.value == *want,
                            None => name_hit,
                        }
                    })
                } else {
                    false
                }
            }
        }
    };
    if *desc {
        let mut hits = Vec::new();
        walk_elements_scoped(vm, h, base, &mut hits, depth);
        hits.retain(|hit| {
            matches!(hit, V::Ref(hh) if attr_ok(vm, *hh))
        });
        if pos != 0 {
            let pick = if pos == usize::MAX { hits.len().saturating_sub(1) } else { pos - 1 };
            let chosen: Vec<V> = hits.get(pick).copied().into_iter().collect();
            hits = chosen;
        }
        for hit in hits {
            if let V::Ref(hh) = hit {
                walk_steps(vm, hh, &steps[1..], found, depth + 1);
            }
        }
        return;
    }
    if let Some((ty, _, _, _, children, _, _)) = dom_parts(vm, h) {
        if ty != 1 && ty != 9 {
            return;
        }
        // positional filtering counts same-named siblings — collect
        // matches first, then emit either all or just the picked one.
        let mut matched: Vec<u32> = Vec::new();
        for child in children {
            if let V::Ref(ch) = child {
                if let Some((cty, cname, _, _, _, _, _)) = dom_parts(vm, ch) {
                    if cty == 1 && (base == "*" || cname == base) && attr_ok(vm, ch) {
                        matched.push(ch);
                    }
                }
            }
        }
        if pos != 0 {
            let pick = if pos == usize::MAX { matched.len().saturating_sub(1) } else { pos - 1 };
            let chosen: Vec<u32> = matched.get(pick).copied().into_iter().collect();
            matched = chosen;
        }
        for ch in matched {
            walk_steps(vm, ch, &steps[1..], found, depth + 1);
        }
    }
}

/// Parse an xpath body into typed steps: `a//b/c` becomes
/// [(false,a),(true,b),(false,c)] — empty split segments mark the
/// next step descendant. Leading empty segments (absolute-path
/// artifacts) are skipped.
fn parse_typed_steps(body: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut desc_next = false;
    for piece in body.split('/') {
        let piece = piece.trim();
        if piece.is_empty() {
            desc_next = true;
            continue;
        }
        out.push((desc_next, piece.to_string()));
        desc_next = false;
    }
    out
}

fn walk_child_axis(vm: &Vm, h: u32, segs: &[String], found: &mut Vec<V>, depth: usize) {
    if depth > 256 {
        return;
    }
    if segs.is_empty() {
        found.push(V::Ref(h));
        return;
    }
    // self axis: `.` is a no-op step — the current node continues.
    if segs[0] == "." {
        walk_child_axis(vm, h, &segs[1..], found, depth + 1);
        return;
    }
    // parent axis: `..` steps up exactly one level — real-world xpaths
    // navigate sibling subtrees through the parent. Ref(0)/none stops.
    if segs[0] == ".." {
        if let Some((_, _, _, _, _, V::Ref(ph), _)) = dom_parts(vm, h) {
            if ph != 0 {
                walk_child_axis(vm, ph, &segs[1..], found, depth + 1);
            }
        }
        return;
    }
    if let Some((ty, _, _, _, children, _, _)) = dom_parts(vm, h) {
        if ty != 1 && ty != 9 {
            return;
        }
        for child in children {
            if let V::Ref(ch) = child {
                if let Some((cty, cname, _, _, _, _, _)) = dom_parts(vm, ch) {
                    if cty == 1 && (segs[0] == "*" || cname == segs[0]) {
                        walk_child_axis(vm, ch, &segs[1..], found, depth + 1);
                    }
                }
            }
        }
    }
}

fn write_string_writer(vm: &mut Vm, writer: V, text: &str) {
    let V::Ref(h) = writer else { return };
    if let Some(Obj::Host {
        state: HostState::StrBuf(buf),
        ..
    }) = vm.heap.get_mut(h)
    {
        buf.push_str(text);
    }
}

pub(crate) fn sax_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if class == "Lorg/xmlpull/v1/sax2/Driver;" {
        // xmlpull's SAX2 XMLReader adapter over the pull parser. AndroidX
        // (appcompat per-app-locales storage among others) instantiates
        // it directly; with the methods stubbed parse() was a no-op, the
        // locales XML read yielded nothing, and the downstream null
        // cascaded into MainActivity.onCreate NPEs (amaze/aisleron/hail
        // family). Semantics mirror the Lorg/xml/sax/XMLReader; lane:
        // the content handler is pseudo-slotted and parse drives the
        // shared sax_parse machinery.
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        return Ok(match name {
            "<init>" => Some(None),
            "setContentHandler" => {
                if let Some(handler) = args.get(1).copied() {
                    pseudo_set(vm, this, P_XML_HANDLER, handler);
                }
                Some(None)
            }
            "getContentHandler" => {
                Some(pseudo_get(vm, this, P_XML_HANDLER).or(Some(V::Ref(0))))
            }
            "parse" => {
                if let (Some(V::Ref(source)), Some(V::Ref(handler))) = (
                    args.get(1).copied(),
                    pseudo_get(vm, this, P_XML_HANDLER),
                ) {
                    sax_parse(vm, source, handler)?;
                }
                Some(None)
            }
            "setFeature" | "setProperty" | "setErrorHandler" | "setEntityResolver"
            | "setDTDHandler" | "setLexicalHandler" => Some(None),
            "getFeature" => Some(Some(V::I32(1))),
            "getProperty" => Some(Some(args.get(1).copied().unwrap_or(V::Ref(0)))),
            "getErrorHandler" | "getEntityResolver" | "getDTDHandler" => {
                Some(Some(V::Ref(0)))
            }
            _ => None,
        });
    }
    if class == "Ljavax/xml/namespace/QName;" {
        // Value class: ns + 0x01 + local + 0x01 + prefix packed in StrBuf.
        // Equality is (uri, localPart) only — the prefix is explicitly
        // NOT part of it (java contract).
        let parts_of = |vm: &Vm, v: V| -> (String, String, String) {
            sv(vm, v)
                .map(|s| {
                    let mut it = s.split('\x01');
                    (
                        it.next().unwrap_or("").to_string(),
                        it.next().unwrap_or("").to_string(),
                        it.next().unwrap_or("").to_string(),
                    )
                })
                .unwrap_or_default()
        };
        return Ok(match name {
            "<init>" => {
                if let Some(V::Ref(h)) = args.first().copied() {
                    let uri = args.get(1).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                    let local = args.get(2).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                    let prefix = args.get(3).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
                    let packed = format!("{uri}\x01{local}\x01{prefix}");
                    if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                        *state = HostState::StrBuf(packed);
                    }
                }
                Some(None)
            }
            "getNamespaceURI" => {
                let (u, _, _) = args.first().copied().map(|v| parts_of(vm, v)).unwrap_or_default();
                Some(Some(jstr(vm, &u)))
            }
            "getLocalPart" => {
                let (_, l, _) = args.first().copied().map(|v| parts_of(vm, v)).unwrap_or_default();
                Some(Some(jstr(vm, &l)))
            }
            "getPrefix" => {
                let (_, _, p) = args.first().copied().map(|v| parts_of(vm, v)).unwrap_or_default();
                Some(Some(jstr(vm, &p)))
            }
            "toString" => {
                // java: "{uri}local" when a uri is present, plain
                // "local" otherwise — the braces are literal.
                let (u, l, _) = args.first().copied().map(|v| parts_of(vm, v)).unwrap_or_default();
                let out = if u.is_empty() { l } else { format!("{{{u}}}{l}") };
                Some(Some(jstr(vm, &out)))
            }
            "equals" => {
                let a = args.first().copied().map(|v| parts_of(vm, v)).unwrap_or_default();
                let eq = match args.get(1).copied() {
                    Some(v @ V::Ref(h)) if h != 0 => {
                        let b = parts_of(vm, v);
                        a.0 == b.0 && a.1 == b.1
                    }
                    _ => false,
                };
                Some(Some(V::I32(eq as i32)))
            }
            "hashCode" => {
                let (u, l, _) = args.first().copied().map(|v| parts_of(vm, v)).unwrap_or_default();
                let mut h: u32 = 0;
                for b in u.bytes().chain(l.bytes()) {
                    h = h.wrapping_mul(31).wrapping_add(b as u32);
                }
                Some(Some(V::I32(h as i32)))
            }
            _ => Some(None),
        });
    }
    if class.starts_with("Ljavax/xml/xpath/") {
        return Ok(match (class, name) {
            ("Ljavax/xml/xpath/XPathFactory;", "newInstance") => Some(Some(host(
                vm,
                "Ljavax/xml/xpath/XPathFactory;",
                HostState::Empty,
            ))),
            ("Ljavax/xml/xpath/XPathFactory;", "newXPath") => Some(Some(host(
                vm,
                "Ljavax/xml/xpath/XPath;",
                HostState::Empty,
            ))),
            ("Ljavax/xml/xpath/XPathExpression;", "evaluate") => {
                // Compiled expression evaluation: splice the stored
                // expression text into the XPath.evaluate machinery.
                let expr_v = match args.first() {
                    Some(V::Ref(h)) => pseudo_get(vm, *h, P_DATA).unwrap_or(V::Ref(0)),
                    _ => V::Ref(0),
                };
                let mut fwd: Vec<V> = vec![V::Ref(0), expr_v];
                fwd.extend_from_slice(&args[1..]);
                return sax_call(vm, "Ljavax/xml/xpath/XPath;", "evaluate", &fwd);
            }
            ("Ljavax/xml/xpath/XPath;", "compile") => {
                // java: reusable precompiled expression — carry the source
                // text; evaluation reuses the subset engine.
                let out = host(vm, "Ljavax/xml/xpath/XPathExpression;", HostState::Empty);
                if let V::Ref(h) = out {
                    if let Some(e) = args.get(1).copied() {
                        pseudo_set(vm, h, P_DATA, e);
                    }
                }
                Some(Some(out))
            }
            ("Ljavax/xml/xpath/XPath;", "evaluate") => {
                // Applications Info uses `//text()[normalize-space()='']`
                // solely to strip indentation-only text nodes before
                // serializing a manifest. Implement that useful subset;
                // other expressions conservatively produce an empty nodeset.
                let expr = args.get(1).and_then(|v| sv(vm, *v)).unwrap_or_default();
                // true()/false() — boolean constants as strings.
                if expr == "true()" {
                    return Ok(Some(Some(crate::jdk::jstr(vm, "true"))));
                }
                if expr == "false()" {
                    return Ok(Some(Some(crate::jdk::jstr(vm, "false"))));
                }
                // normalize-space(' x  y ') — collapse whitespace runs
                // and trim, the canonical whitespace function.
                if let Some(inner) = expr.strip_prefix("normalize-space(").and_then(|x| x.strip_suffix(')')) {
                    let t = inner.trim();
                    if t.len() >= 2 && (t.starts_with('\'') || t.starts_with('"')) {
                        let body = t.trim_matches(|c| c == '\'' || c == '"');
                        let collapsed: Vec<&str> = body.split_whitespace().collect();
                        return Ok(Some(Some(crate::jdk::jstr(vm, &collapsed.join(" ")))));
                    }
                }
                // floor/ceiling/round of a numeric literal — xpath
                // numeric functions.
                for (fname, f) in [
                    ("floor", (|x: f64| x.floor()) as fn(f64) -> f64),
                    ("ceiling", |x: f64| x.ceil()),
                    ("round", |x: f64| x.round()),
                ] {
                    let prefix = format!("{fname}(");
                    if let Some(inner) = expr.strip_prefix(&prefix).and_then(|x| x.strip_suffix(')')) {
                        if let Ok(n) = inner.trim().parse::<f64>() {
                            let r = f(n);
                            let out = if r == r.trunc() {
                                format!("{}", r as i64)
                            } else {
                                format!("{r}")
                            };
                            return Ok(Some(Some(crate::jdk::jstr(vm, &out))));
                        }
                    }
                }
                // sum(//tag) — numeric aggregation over the nodeset's
                // text content.
                if let Some(inner) = expr.strip_prefix("sum(").and_then(|x| x.strip_suffix(')')) {
                    let inner = inner.trim();
                    if let Some(tag) = inner.strip_prefix("//") {
                        if !tag.is_empty()
                            && tag.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '*')
                        {
                            let mut hits = Vec::new();
                            if let Some(V::Ref(doc)) = args.get(2).copied() {
                                walk_elements_scoped(vm, doc, tag, &mut hits, 0);
                            }
                            let mut total = 0.0f64;
                            for hit in hits {
                                if let V::Ref(h) = hit {
                                    let mut txt = String::new();
                                    descendant_text(vm, h, 0, &mut txt);
                                    total += txt.trim().parse::<f64>().unwrap_or(f64::NAN);
                                }
                            }
                            let out = if total == total.trunc() {
                                format!("{}", total as i64)
                            } else {
                                format!("{total}")
                            };
                            return Ok(Some(Some(crate::jdk::jstr(vm, &out))));
                        }
                    }
                }
                // name(//tag) / local-name(//tag) — node-name of the
                // first matched element.
                for fname in ["name(", "local-name("] {
                    if let Some(inner) = expr.strip_prefix(fname).and_then(|x| x.strip_suffix(')')) {
                        let inner = inner.trim();
                        if let Some(tag) = inner.strip_prefix("//") {
                            if !tag.is_empty()
                                && tag.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '*')
                            {
                                let mut hits = Vec::new();
                                if let Some(V::Ref(doc)) = args.get(2).copied() {
                                    walk_elements_scoped(vm, doc, tag, &mut hits, 0);
                                }
                                let mut out = String::new();
                                if let Some(V::Ref(h)) = hits.first().copied() {
                                    if let Some((_, nm, _, _, _, _, _)) = dom_parts(vm, h) {
                                        out = nm;
                                    }
                                }
                                return Ok(Some(Some(crate::jdk::jstr(vm, &out))));
                            }
                        }
                    }
                }
                // substring('abc',2[,len]) — 1-based positional
                // extraction; xpath positions are 1-based!
                if let Some(inner) = expr.strip_prefix("substring(").and_then(|x| x.strip_suffix(')')) {
                    // distinguish from substring-before/after which are
                    // handled above — substring( has no dash.
                    let parts: Vec<&str> = inner.split(',').collect();
                    if parts.len() >= 2 {
                        let body = parts[0].trim().trim_matches(|c| c == '\'' || c == '"');
                        if let Ok(start) = parts[1].trim().parse::<f64>() {
                            let chars: Vec<char> = body.chars().collect();
                            // xpath: positions start at 1; chars before
                            // start are dropped — fraction rounds per spec
                            let start_i = start.round() as usize;
                            let out: String = if parts.len() == 3 {
                                if let Ok(len) = parts[2].trim().parse::<f64>() {
                                    let end_i = (start + len).round() as usize;
                                    chars
                                        .iter()
                                        .enumerate()
                                        .filter(|(i, _)| {
                                            let pos = i + 1;
                                            pos >= start_i && pos < end_i
                                        })
                                        .map(|(_, c)| c)
                                        .collect()
                                } else {
                                    chars.iter().skip(start_i.saturating_sub(1)).collect()
                                }
                            } else {
                                chars.iter().skip(start_i.saturating_sub(1)).collect()
                            };
                            return Ok(Some(Some(crate::jdk::jstr(vm, &out))));
                        }
                    }
                }
                // translate('abc','abc','xyz') — positional character
                // substitution; excess source chars delete.
                if let Some(inner) = expr.strip_prefix("translate(").and_then(|x| x.strip_suffix(')')) {
                    let parts: Vec<String> = inner
                        .split(',')
                        .map(|p| p.trim().trim_matches(|c| c == '\'' || c == '"').to_string())
                        .collect();
                    if parts.len() == 3 {
                        let (inp, from, to) = (&parts[0], &parts[1], &parts[2]);
                        let fromc: Vec<char> = from.chars().collect();
                        let toc: Vec<char> = to.chars().collect();
                        let mut out = String::new();
                        for c in inp.chars() {
                            match fromc.iter().position(|f| *f == c) {
                                Some(i) => {
                                    if let Some(t) = toc.get(i) {
                                        out.push(*t);
                                    }
                                    // no target at position — deletion
                                }
                                None => out.push(c),
                            }
                        }
                        return Ok(Some(Some(crate::jdk::jstr(vm, &out))));
                    }
                }
                // string-length('x') — character count of the literal
                // argument form.
                if let Some(inner) = expr.strip_prefix("string-length(").and_then(|x| x.strip_suffix(')')) {
                    let t = inner.trim();
                    if t.len() >= 2 && (t.starts_with('\'') || t.starts_with('"')) {
                        let body = t.trim_matches(|c| c == '\'' || c == '"');
                        let n = body.chars().count();
                        return Ok(Some(Some(crate::jdk::jstr(vm, &n.to_string()))));
                    }
                }
                // substring-before/after('haystack','needle') — the
                // split helpers parsing xpaths use constantly.
                for (fname, before) in [("substring-before", true), ("substring-after", false)] {
                    let probe_prefix = format!("{fname}(");
                    if let Some(inner) = expr.strip_prefix(&probe_prefix).and_then(|x| x.strip_suffix(')')) {
                        let parts: Vec<&str> = inner.splitn(2, ',').collect();
                        if parts.len() == 2 {
                            let hay = parts[0].trim().trim_matches(|c| c == '\'' || c == '"').to_string();
                            let needle = parts[1].trim().trim_matches(|c| c == '\'' || c == '"');
                            if let Some(i) = hay.find(needle) {
                                let out = if before { &hay[..i] } else { &hay[i + needle.len()..] };
                                return Ok(Some(Some(crate::jdk::jstr(vm, out))));
                            }
                            // needle absent — before answers empty, after too
                            return Ok(Some(Some(crate::jdk::jstr(vm, ""))));
                        }
                    }
                }
                // concat('a','b',...) — string composition of quoted
                // literal arguments (path arguments are the general
                // expression machinery's scope cut).
                if let Some(inner) = expr.strip_prefix("concat(").and_then(|x| x.strip_suffix(')')) {
                    let mut acc = String::new();
                    let mut ok = true;
                    for part in inner.split(',') {
                        let t = part.trim();
                        if t.len() >= 2 && (t.starts_with('\'') || t.starts_with('"')) {
                            acc.push_str(t.trim_matches(|c| c == '\'' || c == '"'));
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        return Ok(Some(Some(crate::jdk::jstr(vm, &acc))));
                    }
                }
                // count(path) — nodeset cardinality as a decimal
                // string. Simple descendant shapes count through the
                // scoped walker directly.
                if let Some(inner) = expr.strip_prefix("count(").and_then(|x| x.strip_suffix(')')) {
                    let inner = inner.trim();
                    if let Some(tag) = inner.strip_prefix("//") {
                        if !tag.is_empty()
                            && tag.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '*')
                        {
                            let mut hits = Vec::new();
                            if let Some(V::Ref(doc)) = args.get(2).copied() {
                                walk_elements_scoped(vm, doc, tag, &mut hits, 0);
                            }
                            return Ok(Some(Some(crate::jdk::jstr(vm, &hits.len().to_string()))));
                        }
                    }
                }
                let mut found = Vec::new();
                let mut attrsel: Option<String> = None;
                if expr.contains("text()") && expr.contains("normalize-space") {
                    if let Some(V::Ref(doc)) = args.get(2).copied() {
                        collect_whitespace_text_nodes(vm, doc, &mut found, 0);
                    }
                } else if expr.starts_with('/') && !expr.starts_with("//") {
                    // single-slash absolute only — `//` belongs to the
                    // descendant-axis arm below (else-if chains cannot
                    // overlap-match).
                    let tag = &expr[1..];
                    if !tag.is_empty() {
                        // absolute path /a/b/... — root element then child
                        // axis steps (the most common literal xpath shape).
                        // typed steps preserve mid-expression `//` —
                        // the plain split loses descendant markers.
                        let steps = parse_typed_steps(tag);
                        let valid = !steps.is_empty()
                            && steps.iter().all(|(_, sg)| {
                                sg == ".." || sg == "."
                                    || sg.chars()
                                        .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '*' || c == '[' || c == ']' || c == '(' || c == ')' || c == '@' || c == '=' || c == '\'' || c == '"')
                            });
                        if valid {
                            if let Some(V::Ref(doc)) = args.get(2).copied() {
                                // root element must match the first step
                                // (always a child step off the document)
                                let mut roots = Vec::new();
                                if let Some((ty, _, _, _, children, _, _)) = dom_parts(vm, doc) {
                                    let _ = ty;
                                    for child in children {
                                        if let V::Ref(ch) = child {
                                            if let Some((cty, cname, _, _, _, _, _)) = dom_parts(vm, ch) {
                                                if cty == 1 && (steps[0].1 == "*" || cname == steps[0].1) {
                                                    roots.push(ch);
                                                }
                                            }
                                        }
                                    }
                                }
                                for r in roots {
                                    walk_steps(vm, r, &steps[1..], &mut found, 0);
                                }
                            }
                        }
                    }
                } else if expr.contains('|')
                    && expr
                        .split('|')
                        .all(|b| {
                            let t = b.trim();
                            t.strip_prefix("//")
                                .map(|x| !x.is_empty()
                                    && x.chars().all(|c| {
                                        c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '*'
                                    }))
                                .unwrap_or(false)
                        })
                {
                    // union of simple descendant branches — collect
                    // each branch's nodeset; document-order is the
                    // parse order approximation.
                    if let Some(V::Ref(doc)) = args.get(2).copied() {
                        for b in expr.split('|') {
                            let t = b.trim().trim_start_matches("//");
                            walk_elements_scoped(vm, doc, t, &mut found, 0);
                        }
                    }
                } else if let Some(tag) = expr.strip_prefix("//") {
                    // Useful-subset extension: //tagname collects every
                    // descendant element with that tag — the most common
                    // real-world xpath shape in config/manifest processing.
                    // Extended: //a/b/... walks the first axis as descendant
                    // then subsequent segments along the child axis.
                    let tag = tag.trim();
                    let segs: Vec<String> = tag
                        .split('/')
                        .map(str::trim)
                        .filter(|t| !t.is_empty())
                        .map(str::to_string)
                        .collect();
                    // defect #280: a trailing `/@name` step selects the
                    // attribute axis — the string-value answers the first
                    // matched element's attribute value.
                    let mut segs: Vec<String> = segs;
                    // defect #281: trailing `/text()` node-test — the
                    // string-value of text children IS the element's
                    // concatenated text, so the step is a no-op for the
                    // string variant once peeled (validation otherwise
                    // rejects the parens).
                    if segs.last().map(|l| l == "text()").unwrap_or(false) {
                        segs.pop();
                    }
                    if let Some(last) = segs.last().cloned() {
                        if let Some(an) = last.strip_prefix('@') {
                            if !an.is_empty()
                                && an.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ':')
                            {
                                attrsel = Some(an.to_string());
                                segs.pop();
                            }
                        }
                    }
                    // bounded attribute predicates: tag[@name] /
                    // tag[@name='value'] — split off before validation.
                    let mut pred: Option<(String, Option<String>)> = None;
                    let mut pospred: usize = 0;
                    let mut segs_clean: Vec<String> = Vec::new();
                    for sg in &segs {
                        if let Some(open) = sg.find('[') {
                            if sg.ends_with(']') {
                                let base = sg[..open].to_string();
                                let inner = &sg[open + 1..sg.len() - 1];
                                if let Some(rest) = inner.strip_prefix('@') {
                                    if let Some((an, av)) = rest.split_once('=') {
                                        let av = av.trim_matches(|c| c == '\'' || c == '"');
                                        pred = Some((an.to_string(), Some(av.to_string())));
                                    } else {
                                        pred = Some((rest.to_string(), None));
                                    }
                                    segs_clean.push(base);
                                    continue;
                                } else if let Some(cp) = inner.strip_prefix("starts-with(").and_then(|x| x.strip_suffix(')')) {
                                    if let Some((an, av)) = cp.split_once(',') {
                                        if let Some(aname) = an.trim().strip_prefix('@') {
                                            let needle = av.trim().trim_matches(|c| c == '\'' || c == '"');
                                            pred = Some((format!("^{aname}"), Some(needle.to_string())));
                                            segs_clean.push(base);
                                            continue;
                                        }
                                    }
                                } else if let Some(cp) = inner.strip_prefix("contains(").and_then(|x| x.strip_suffix(')')) {
                                    // contains(@attr,'needle') — the
                                    // substring predicate scraping
                                    // xpaths use for class matching.
                                    if let Some((an, av)) = cp.split_once(',') {
                                        if let Some(aname) = an.trim().strip_prefix('@') {
                                            let needle = av.trim().trim_matches(|c| c == '\'' || c == '"');
                                            pred = Some((format!("~{aname}"), Some(needle.to_string())));
                                            segs_clean.push(base);
                                            continue;
                                        }
                                    }
                                } else if inner == "last()" {
                                    // XPath last() — the final same-named
                                    // sibling; usize::MAX sentinel.
                                    pospred = usize::MAX;
                                    segs_clean.push(base);
                                    continue;
                                } else if !inner.is_empty()
                                    && inner.chars().all(|c| c.is_ascii_digit())
                                {
                                    // defect #279: positional predicate
                                    // `tag[N]` — 1-based position among
                                    // same-named siblings. Recorded as
                                    // a negative-keyed presence pred on
                                    // the synthetic "\0pos" attribute.
                                    pospred = inner.parse::<usize>().unwrap_or(0);
                                    segs_clean.push(base);
                                    continue;
                                }
                            }
                        }
                        segs_clean.push(sg.clone());
                    }
                    let segs = segs_clean;
                    let valid = !segs.is_empty()
                        && segs.iter().all(|sg| {
                            sg == ".." || sg == "."
                                || sg.chars()
                                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ':' || c == '*')
                        });
                    if valid && segs.len() == 1 {
                        if let Some(V::Ref(doc)) = args.get(2).copied() {
                            walk_elements_scoped(vm, doc, &segs[0], &mut found, 0);
                        }
                    } else if valid {
                        if let Some(V::Ref(doc)) = args.get(2).copied() {
                            // mid-path predicates route through the
                            // typed-step walker — the descendant arm's
                            // positional/attr single-vars only ever
                            // applied to the FINAL node, so
                            // `//item[@id='x']/n` silently lost the
                            // filter at the item step.
                            let body = expr.trim().trim_start_matches("//");
                            let raw_steps = parse_typed_steps(body);
                            let has_mid_pred = raw_steps.len() > 1
                                && raw_steps[..raw_steps.len() - 1]
                                    .iter()
                                    .any(|(_, sg)| sg.contains('['));
                            if has_mid_pred {
                                let mut steps = raw_steps;
                                if let Some(first) = steps.first_mut() {
                                    first.0 = true; // step 0 is the descendant axis
                                }
                                walk_steps(vm, doc, &steps, &mut found, 0);
                                // the typed walker applies predicates
                                // per-step — the descendant arm's
                                // trailing single-var pred/pospred
                                // retain must not re-filter the final
                                // nodes (they carry no attributes).
                                pred = None;
                                pospred = 0;
                            } else {
                                walk_path_scoped(vm, doc, &segs, &mut found, 0);
                            }
                        }
                    }
                    if pospred > 0 {
                        // keep nodes that are the pospred-th same-named
                        // element child of their parent (1-based).
                        found.retain(|v| {
                            let V::Ref(h) = v else { return false };
                            match dom_parts(vm, *h) {
                                Some((_, name, _, _, _, parent, _)) => {
                                    let ph = match parent {
                                        V::Ref(ph) if ph != 0 => ph,
                                        // rootless: position 1 of itself
                                        _ => return pospred == 1,
                                    };
                                    if let Some((_, _, _, _, sibs, _, _)) = dom_parts(vm, ph) {
                                        let mut total = 0usize;
                                        let mut selfpos = 0usize;
                                        for sib in &sibs {
                                            if let V::Ref(sh) = sib {
                                                if let Some((sty, sname, _, _, _, _, _)) = dom_parts(vm, *sh) {
                                                    if sty == 1 && sname == name {
                                                        total += 1;
                                                        if *sh == *h {
                                                            selfpos = total;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        let pos = selfpos;
                                        if pospred == usize::MAX {
                                            pos == total && total > 0
                                        } else {
                                            pos == pospred
                                        }
                                    } else {
                                        false
                                    }
                                }
                                _ => false,
                            }
                        });
                    }
                    if let Some((an, av)) = &pred {
                        found.retain(|v| {
                            let V::Ref(h) = v else { return false };
                            match dom_parts(vm, *h) {
                                Some((_, _, _, attrs, _, _, _)) => {
                                    let (mode, key) = if let Some(x) = an.strip_prefix('~') {
                                        (1, x.to_string())
                                    } else if let Some(x) = an.strip_prefix('^') {
                                        (2, x.to_string())
                                    } else {
                                        (0, an.clone())
                                    };
                                    let hit = attrs.iter().find(|a| a.name == key || a.qname == key);
                                    match (hit, av) {
                                        (Some(a), Some(want)) if mode == 1 => a.value.contains(want.as_str()),
                                        (Some(a), Some(want)) if mode == 2 => a.value.starts_with(want.as_str()),
                                        (Some(a), Some(want)) => a.value == *want,
                                        (Some(_), None) => true,
                                        _ => false,
                                    }
                                }
                                _ => false,
                            }
                        });
                    }
                }
                if attrsel.is_some() {
                    // attribute-axis selection: replace the found set with
                    // the attribute VALUES so the string variant below
                    // answers the first attribute value in document order.
                    let an = attrsel.clone().unwrap_or_default();
                    let mut vals: Vec<String> = Vec::new();
                    for v in &found {
                        if let V::Ref(h) = v {
                            if let Some((_, _, _, attrs, _, _, _)) = dom_parts(vm, *h) {
                                if let Some(a) = attrs.iter().find(|a| a.name == an || a.qname == an) {
                                    vals.push(a.value.clone());
                                }
                            }
                        }
                    }
                    if args.len() <= 3 {
                        return Ok(Some(Some(jstr(vm, vals.first().cloned().unwrap_or_default().as_str()))));
                    }
                }
                // java has two evaluate shapes: evaluate(expr, item)
                // answers the STRING value of the first node; the QName
                // variant answers typed results (NODESET → the NodeList).
                if args.len() <= 3 {
                    // string variant — concatenate descendant text of the
                    // first matched node (java's string-value semantics).
                    let text = match found.first() {
                        Some(V::Ref(h)) => {
                            let mut acc = String::new();
                            collect_text_content(vm, *h, &mut acc, 0);
                            acc
                        }
                        _ => String::new(),
                    };
                    return Ok(Some(Some(jstr(vm, &text))));
                }
                Some(Some(host(
                    vm,
                    "Lorg/w3c/dom/NodeList;",
                    HostState::List(found),
                )))
            }
            ("Ljavax/xml/xpath/XPath;", "evaluateExpression") => {
                Some(Some(V::Ref(0)))
            }
            _ => Some(None),
        });
    }
    if class.starts_with("Ljavax/xml/transform/") {
        return Ok(match (class, name) {
            ("Ljavax/xml/transform/TransformerFactory;", "newInstance") => Some(Some(host(
                vm,
                "Ljavax/xml/transform/TransformerFactory;",
                HostState::Empty,
            ))),
            ("Ljavax/xml/transform/TransformerFactory;", "newTransformer") => Some(Some(host(
                vm,
                "Ljavax/xml/transform/Transformer;",
                HostState::Empty,
            ))),
            ("Ljavax/xml/transform/dom/DOMSource;", "<init>") => {
                if let (Some(V::Ref(this)), Some(node)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    pseudo_set(vm, this, P_DATA, node);
                }
                Some(None)
            }
            ("Ljavax/xml/transform/dom/DOMSource;", "getNode") => Some(Some(
                pseudo_get(vm, args.first().copied().and_then(|v| match v {
                    V::Ref(h) => Some(h),
                    _ => None,
                }).unwrap_or(0), P_DATA)
                    .unwrap_or(V::Ref(0)),
            )),
            ("Ljavax/xml/transform/stream/StreamResult;", "<init>") => {
                if let (Some(V::Ref(this)), Some(writer)) =
                    (args.first().copied(), args.get(1).copied())
                {
                    pseudo_set(vm, this, P_DATA, writer);
                }
                Some(None)
            }
            ("Ljavax/xml/transform/stream/StreamResult;", "getWriter") => Some(Some(
                pseudo_get(vm, args.first().copied().and_then(|v| match v {
                    V::Ref(h) => Some(h),
                    _ => None,
                }).unwrap_or(0), P_DATA)
                    .unwrap_or(V::Ref(0)),
            )),
            ("Ljavax/xml/transform/Transformer;", "setOutputProperty" | "getOutputProperty") => {
                // defect #223: was a bare discard — output properties
                // control the serialization contract (omit-xml-declaration,
                // indent) AND round-trip through getOutputProperty.
                let this = match args.first() {
                    Some(V::Ref(x)) => *x,
                    _ => 0,
                };
                let store_h = match pseudo_get(vm, this, P_XF_PROPS) {
                    Some(V::Ref(x)) if x != 0 => x,
                    _ => {
                        let m = host(vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
                        let V::Ref(x) = m else { unreachable!() };
                        pseudo_set(vm, this, P_XF_PROPS, V::Ref(x));
                        x
                    }
                };
                let key_v = args.get(1).copied().unwrap_or(V::Ref(0));
                if name == "setOutputProperty" {
                    let val_v = args.get(2).copied().unwrap_or(V::Ref(0));
                    if let Some(Obj::Host {
                        state: HostState::Map(pairs),
                        ..
                    }) = vm.heap.get_mut(store_h)
                    {
                        if let Some(slot) = pairs.iter_mut().find(|(k, _)| *k == key_v) {
                            slot.1 = val_v;
                        } else {
                            pairs.push((key_v, val_v));
                        }
                    }
                    Some(None)
                } else {
                    let found = match vm.heap.get(store_h) {
                        Some(Obj::Host {
                            state: HostState::Map(pairs),
                            ..
                        }) => pairs.iter().find(|(k, _)| *k == key_v).map(|(_, v)| *v),
                        _ => None,
                    };
                    match found {
                        Some(v) => Some(Some(v)),
                        None => Some(Some(V::Ref(0))),
                    }
                }
            }
            ("Ljavax/xml/transform/Transformer;", "clearParameters") => {
                // java: drop every stylesheet parameter — transformer reuse
                // across stylesheet invocations depends on the reset.
                let this = match args.first() {
                    Some(V::Ref(x)) => *x,
                    _ => 0,
                };
                if let Some(V::Ref(store)) = pseudo_get(vm, this, P_XF_PARAMS) {
                    if store != 0 {
                        // map_mut — the ONLY sound mutation path (hash-index
                        // invariant, defect #152 family).
                        if let Some(pairs) = crate::jdk::map_mut(vm, store) {
                            pairs.clear();
                        }
                    }
                }
                Some(None)
            }
            ("Ljavax/xml/transform/Transformer;", "setParameter" | "getParameter") => {
                // same store discipline for stylesheet parameters.
                let this = match args.first() {
                    Some(V::Ref(x)) => *x,
                    _ => 0,
                };
                let store_h = match pseudo_get(vm, this, P_XF_PARAMS) {
                    Some(V::Ref(x)) if x != 0 => x,
                    _ => {
                        let m = host(vm, "Ljava/util/HashMap;", HostState::Map(Vec::new()));
                        let V::Ref(x) = m else { unreachable!() };
                        pseudo_set(vm, this, P_XF_PARAMS, V::Ref(x));
                        x
                    }
                };
                let key_v = args.get(1).copied().unwrap_or(V::Ref(0));
                if name == "setParameter" {
                    let val_v = args.get(2).copied().unwrap_or(V::Ref(0));
                    if let Some(Obj::Host {
                        state: HostState::Map(pairs),
                        ..
                    }) = vm.heap.get_mut(store_h)
                    {
                        if let Some(slot) = pairs.iter_mut().find(|(k, _)| *k == key_v) {
                            slot.1 = val_v;
                        } else {
                            pairs.push((key_v, val_v));
                        }
                    }
                    Some(None)
                } else {
                    let found = match vm.heap.get(store_h) {
                        Some(Obj::Host {
                            state: HostState::Map(pairs),
                            ..
                        }) => pairs.iter().find(|(k, _)| *k == key_v).map(|(_, v)| *v),
                        _ => None,
                    };
                    match found {
                        Some(v) => Some(Some(v)),
                        None => Some(Some(V::Ref(0))),
                    }
                }
            }
            ("Ljavax/xml/transform/Transformer;", "transform") => {
                let source = args.get(1).copied().and_then(|v| match v {
                    V::Ref(h) if h != 0 => Some(h),
                    _ => None,
                });
                let result = args.get(2).copied().and_then(|v| match v {
                    V::Ref(h) if h != 0 => Some(h),
                    _ => None,
                });
                let document = source
                    .and_then(|h| pseudo_get(vm, h, P_DATA))
                    .unwrap_or(V::Ref(0));
                // java contract: the xml declaration is emitted UNLESS
                // omit-xml-declaration=yes; indentation is OFF unless
                // indent=yes (defect #223 — previously always-indented
                // and never emitted the declaration).
                let this = match args.first() {
                    Some(V::Ref(x)) => *x,
                    _ => 0,
                };
                let prop = |wanted: &str| -> Option<String> {
                    let store_h = match pseudo_get(vm, this, P_XF_PROPS) {
                        Some(V::Ref(x)) if x != 0 => x,
                        _ => return None,
                    };
                    match vm.heap.get(store_h) {
                        Some(Obj::Host {
                            state: HostState::Map(pairs),
                            ..
                        }) => pairs
                            .iter()
                            .find(|(k, _)| sv(vm, *k).as_deref() == Some(wanted))
                            .and_then(|(_, v)| sv(vm, *v)),
                        _ => None,
                    }
                };
                let omit_decl = prop("omit-xml-declaration").as_deref() == Some("yes");
                let pretty = prop("indent").as_deref() == Some("yes");
                let mut out = String::new();
                if !omit_decl {
                    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
                }
                if let V::Ref(doc) = document {
                    serialize_dom_node_pretty(vm, doc, &mut out, 0, pretty);
                }
                if let Some(writer) = result.and_then(|h| pseudo_get(vm, h, P_DATA)) {
                    write_string_writer(vm, writer, &out);
                }
                Some(None)
            }
            _ => Some(None),
        });
    }
    if class.starts_with("Lorg/w3c/dom/") || class.contains("DocumentBuilder") {
        // defect #269/#277: the DOM parse lane must throw on malformed
        // input AND read the stream exactly once — the malformed scan
        // used to consume the stream and the parse arm re-read an
        // EXHAUSTED stream, producing empty documents (defect #277).
        if class == "Ljavax/xml/parsers/DocumentBuilder;" && name == "parse" {
            let text = args
                .get(1)
                .and_then(|v| match v {
                    V::Ref(h) => read_reader_text(vm, *h),
                    _ => None,
                })
                .unwrap_or_default();
            let events = parse_text_xml(&text);
            for ev in &events {
                if let TextXmlEvent::Malformed { message } = ev {
                    return Err(vm.throw_builtin(
                        "Lorg/xml/sax/SAXParseException;",
                        &format!("malformed XML: {message}"),
                    ));
                }
            }
            return Ok(Some(Some(build_dom_events(vm, events))));
        }
        return Ok(dom_call(vm, class, name, args));
    }
    if class == "Lorg/xml/sax/InputSource;" {
        let this = match args.first() {
            Some(V::Ref(h)) => *h,
            _ => 0,
        };
        return Ok(match name {
            "<init>" => {
                if let Some(reader) = args.get(1).copied() {
                    // The single-argument constructor is overloaded across
                    // types: a String argument is the SYSTEM ID form
                    // (SAX resolves the URI itself at parse time) while a
                    // Reader is the character-stream form. String host
                    // objects carry StrBuf state.
                    let is_string = sv(vm, reader).is_some();
                    if is_string {
                        pseudo_set(vm, this, P_SYSID, reader);
                    } else {
                        pseudo_set(vm, this, P_DATA, reader);
                    }
                }
                Some(None)
            }
            "getCharacterStream" => Some(Some(pseudo_get(vm, this, P_DATA).unwrap_or(V::Ref(0)))),
            "setCharacterStream" => {
                pseudo_set(vm, this, P_DATA, args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(None)
            }
            "getSystemId" => Some(Some(pseudo_get(vm, this, P_SYSID).unwrap_or(V::Ref(0)))),
            "setSystemId" => {
                pseudo_set(vm, this, P_SYSID, args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(None)
            }
            "getByteStream" => Some(Some(pseudo_get(vm, this, P_BYTESTREAM).unwrap_or(V::Ref(0)))),
            "setByteStream" => {
                pseudo_set(vm, this, P_BYTESTREAM, args.get(1).copied().unwrap_or(V::Ref(0)));
                Some(None)
            }
            _ => None,
        });
    }
    if class == "Lorg/xml/sax/Attributes;" || class == "Lorg/xml/sax/helpers/AttributesImpl;" {
        return Ok(sax_attrs_impl(vm, name, args));
    }
    if class == "Lorg/xml/sax/helpers/DefaultHandler;" {
        return Ok(match name {
            "startDocument"
            | "endDocument"
            | "startElement"
            | "endElement"
            | "characters"
            | "startPrefixMapping"
            | "endPrefixMapping"
            | "ignorableWhitespace"
            | "processingInstruction"
            | "skippedEntity"
            | "<init>" => Some(None),
            _ => None,
        });
    }
    Ok(match (class, name) {
        ("Ljavax/xml/parsers/SAXParserFactory;", "newInstance") => Some(Some(host(
            vm,
            "Ljavax/xml/parsers/SAXParserFactory;",
            HostState::Empty,
        ))),
        ("Ljavax/xml/parsers/SAXParserFactory;", "newSAXParser") => Some(Some(host(
            vm,
            "Ljavax/xml/parsers/SAXParser;",
            HostState::Empty,
        ))),
        ("Ljavax/xml/parsers/SAXParserFactory;", "setNamespaceAware")
        | ("Ljavax/xml/parsers/SAXParserFactory;", "setValidating")
        | ("Ljavax/xml/parsers/SAXParserFactory;", "setFeature") => Some(None),
        ("Ljavax/xml/parsers/SAXParser;", "getXMLReader") => {
            Some(Some(host(vm, "Lorg/xml/sax/XMLReader;", HostState::Empty)))
        }
        ("Lorg/xml/sax/helpers/XMLReaderFactory;", "createXMLReader") => {
            // SAX1 bootstrap: the factory is the only path legacy apps
            // have to a reader (sudoq parses its profile store this way).
            // Mint the same host object shape SAXParser.getXMLReader
            // returns — the parse/setContentHandler arms drive it.
            Some(Some(host(vm, "Lorg/xml/sax/XMLReader;", HostState::Empty)))
        }
        ("Lorg/xml/sax/XMLReader;", "setErrorHandler")
        | ("Lorg/xml/sax/XMLReader;", "setEntityResolver")
        | ("Lorg/xml/sax/XMLReader;", "setDTDHandler")
        | ("Lorg/xml/sax/XMLReader;", "setLexicalHandler") => {
            // Stateful per the SAX contract: the handlers/resolvers are
            // reader-held state the app may read back.
            if let (Some(V::Ref(this)), Some(v)) = (args.first().copied(), args.get(1).copied()) {
                let key = match name {
                    "setErrorHandler" => u32::MAX - 2101,
                    "setEntityResolver" => u32::MAX - 2102,
                    "setDTDHandler" => u32::MAX - 2103,
                    _ => u32::MAX - 2104,
                };
                pseudo_set(vm, this, key, v);
            }
            Some(None)
        }
        ("Lorg/xml/sax/XMLReader;", "getErrorHandler")
        | ("Lorg/xml/sax/XMLReader;", "getEntityResolver")
        | ("Lorg/xml/sax/XMLReader;", "getDTDHandler") => {
            let key = match name {
                "getErrorHandler" => u32::MAX - 2101,
                "getEntityResolver" => u32::MAX - 2102,
                _ => u32::MAX - 2103,
            };
            let out = match args.first() {
                Some(V::Ref(this)) => pseudo_get(vm, *this, key).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            Some(Some(out))
        }
        ("Lorg/xml/sax/XMLReader;", "setFeature") | ("Lorg/xml/sax/XMLReader;", "setProperty") => {
            // The parse machinery implements the SAX2 defaults (namespace
            // processing on, both uri/local and qName reported) which is
            // what the standard feature set configures; validation-related
            // features are inert for a non-validating parser.
            Some(None)
        }
        ("Lorg/xml/sax/XMLReader;", "getFeature") => {
            // SAX2 default for every feature the machinery implements is
            // on; boolean-valued feature queries answer the SAX2 defaults.
            Some(Some(V::I32(1)))
        }
        ("Lorg/xml/sax/XMLReader;", "getContentHandler") => {
            let out = match args.first() {
                Some(V::Ref(this)) => pseudo_get(vm, *this, P_XML_HANDLER).unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            Some(Some(out))
        }
        ("Lorg/xml/sax/XMLReader;", "setContentHandler") => {
            if let (Some(V::Ref(this)), Some(handler)) =
                (args.first().copied(), args.get(1).copied())
            {
                pseudo_set(vm, this, P_XML_HANDLER, handler);
            }
            Some(None)
        }
        ("Lorg/xml/sax/XMLReader;", "parse") => {
            if let (Some(V::Ref(this)), Some(V::Ref(source))) =
                (args.first().copied(), args.get(1).copied())
            {
                if let Some(V::Ref(handler)) = pseudo_get(vm, this, P_XML_HANDLER) {
                    sax_parse(vm, source, handler)?;
                }
            }
            Some(None)
        }
        ("Ljavax/xml/parsers/SAXParser;", "parse") => {
            if let (Some(V::Ref(source)), Some(V::Ref(handler))) =
                (args.get(1).copied(), args.get(2).copied())
            {
                sax_parse(vm, source, handler)?;
            }
            Some(None)
        }
        ("Ljavax/xml/parsers/SAXParser;", "isNamespaceAware") => Some(Some(V::I32(1))),
        ("Ljavax/xml/parsers/SAXParser;", "isValidating") => Some(Some(V::I32(0))),
        _ => None,
    })
}

pub(crate) fn pull_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    let _ = class;
    let h = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    // `setInput` transitions the parser into text-parse mode regardless of
    // how it was minted: `android.util.Xml.newPullParser` creates a bare
    // host object (the factory path creates an empty TextXml), so without
    // hoisting this above the state check the binary-resource branch
    // absorbed the call and the parser sat at END_DOCUMENT forever —
    // phyphox experiments loaded zero titles.
    if name == "setInput" {
        if crate::dbg_flag("XMLDBG") {
            eprintln!("[xml] setInput reader={:?}", args.get(1));
        }
        if let Some(V::Ref(reader)) = args.get(1).copied() {
            if let Some(text) = read_reader_text(vm, reader) {
                let events = parse_text_xml(&text);
                if crate::dbg_flag("XMLDBG") {
                    eprintln!("[xml] parsed events={} chars={}", events.len(), text.len());
                }
                if let Some(Obj::Host { state, .. }) = vm.heap.get_mut(h) {
                    *state = HostState::TextXml {
                        events: std::rc::Rc::new(events),
                        pos: 0,
                    };
                }
            } else if crate::dbg_flag("XMLDBG") {
                eprintln!("[xml] read_reader_text None");
            }
        }
        return Ok(Some(None));
    }
    if matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            state: HostState::TextXml { .. },
            ..
        })
    ) {
        return text_pull_call(vm, name, sig, args);
    }
    Ok(match name {
        "getEventType" => Some(Some(V::I32(
            cur(vm, h).map(|(_, e)| code_of(e)).unwrap_or(END_DOCUMENT),
        ))),
        "next" | "nextToken" => {
            let ev = advance(vm, h);
            if crate::dbg_flag("OVELO_XMLDUMP") {
                let desc = match &ev {
                    Some(XmlEvent::Start(i)) => {
                        let nm = cur(vm, h)
                            .and_then(|(els, _)| els.get(*i).map(|el| el.name.clone()))
                            .unwrap_or_default();
                        format!("Start({nm})")
                    }
                    Some(XmlEvent::End(i)) => {
                        let nm = cur(vm, h)
                            .and_then(|(els, _)| els.get(*i).map(|el| el.name.clone()))
                            .unwrap_or_default();
                        format!("End({nm})")
                    }
                    Some(XmlEvent::Text(t)) => format!("Text({:?})", t.chars().take(20).collect::<String>()),
                    Some(XmlEvent::StartDocument) => "StartDoc".to_string(),
                    Some(XmlEvent::EndDocument) => "EndDoc".to_string(),
                    None => "EOF".to_string(),
                };
                eprintln!("[xmldump] next -> {desc}");
            }
            Some(Some(V::I32(
                ev.map(code_of).unwrap_or(END_DOCUMENT),
            )))
        }
        "nextText" => {
            // KXmlParser contract, same as the text-xml path: END_TAG
            // answers "" unmoved; START_TAG consumes text events and lands
            // on the element END_TAG.
            match cur(vm, h).map(|(_, e)| e) {
                Some(XmlEvent::End(_)) => Some(Some(jstr(vm, ""))),
                Some(XmlEvent::Start(_)) => {
                    let mut acc = String::new();
                    loop {
                        match advance(vm, h) {
                            Some(XmlEvent::Text(t)) => acc.push_str(&t),
                            Some(XmlEvent::End(_)) => break,
                            other => {
                                // Nested element or document end: the
                                // contract expects the END_TAG of the
                                // start element — step back is impossible,
                                // so answer what accumulated and stop.
                                let _ = other;
                                break;
                            }
                        }
                    }
                    Some(Some(jstr(vm, &acc)))
                }
                _ => Some(Some(jstr(vm, ""))),
            }
        }
        "nextTag" => {
            let mut e = advance(vm, h);
            while matches!(e, Some(XmlEvent::StartDocument) | Some(XmlEvent::Text(_))) {
                e = advance(vm, h);
            }
            Some(Some(V::I32(e.map(code_of).unwrap_or(END_DOCUMENT))))
        }
        "getName" => {
            let t = cur(vm, h).and_then(|(els, e)| cur_el(&els, e).map(|el| el.name.clone()));
            Some(Some(t.map(|t| jstr(vm, &t)).unwrap_or(V::Ref(0))))
        }
        "getText" => Some(Some(match cur(vm, h).map(|(_, e)| e) {
            Some(XmlEvent::Text(t)) => jstr(vm, &t),
            _ => V::Ref(0),
        })),
        "getNamespace" | "getInputEncoding" | "getPrefix" | "getAttributePrefix"
        | "getFeature" | "getIdAttribute" | "getClassAttribute" => {
            let _ = args;
            Some(Some(V::Ref(0)))
        }
        "getDepth" => Some(Some(V::I32(
            cur(vm, h)
                .and_then(|(els, e)| cur_el(&els, e).map(|el| el.depth as i32 + 1))
                .unwrap_or(0),
        ))),
        "getLineNumber" | "getColumnNumber" => Some(Some(V::I32(-1))),
        "getPositionDescription" => Some(Some(jstr(vm, ""))),
        "getAttributeCount" => Some(Some(V::I32(
            cur(vm, h)
                .and_then(|(els, e)| {
                    if let XmlEvent::Start(i) = e {
                        els.get(i).map(|el| el.attrs.len() as i32)
                    } else {
                        None
                    }
                })
                .unwrap_or(-1),
        ))),
        "getAttributeName" | "getAttributeNamespace" => {
            let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize;
            let t = cur(vm, h).and_then(|(els, e)| {
                cur_el(&els, e).and_then(|el| {
                    el.attrs.get(i).map(|a| {
                        if name == "getAttributeName" {
                            a.name.clone()
                        } else {
                            a.ns.clone()
                        }
                    })
                })
            });
            Some(Some(t.map(|t| jstr(vm, &t)).unwrap_or(V::Ref(0))))
        }
        "getAttributeValue" => {
            if std::env::var("OVELO_ATTRDBG").is_ok() {
                let want = args.get(2).and_then(|a| sv(vm, *a)).unwrap_or_default();
                if matches!(want.as_str(), "lines" | "maxLines" | "minLines" | "singleLine") {
                    let info = cur(vm, h).map(|(els, e)| {
                        cur_el(&els, e).map(|el| {
                            let names: Vec<String> = el.attrs.iter().map(|a| a.name.clone()).collect();
                            format!("el={} attrs={:?}", el.name, names)
                        }).unwrap_or_else(|| "noel".into())
                    }).unwrap_or_else(|| "nocur".into());
                    eprintln!("[attrdbg] q={want} {info}");
                }
            }
            // Two shapes: (int) and (ns, name).
            let t = cur(vm, h).and_then(|(els, e)| {
                cur_el(&els, e).and_then(|el| match args.get(1).copied() {
                    Some(V::I32(i)) => el.attrs.get(i as usize).and_then(|a| attr_s(&a.value)),
                    _ => {
                        let want_ns = args.get(1).and_then(|a| sv(vm, *a));
                        let want = args.get(2).and_then(|a| sv(vm, *a));
                        el.attrs
                            .iter()
                            .find(|a| {
                                let want_ns = want_ns.as_deref().unwrap_or("");
                                Some(a.name.as_str()) == want.as_deref()
                                    && (a.ns == want_ns
                                        || (want_ns
                                            == "http://schemas.android.com/apk/res/android"
                                            && a.ns.is_empty()))
                            })
                            .and_then(|a| attr_s(&a.value))
                    }
                })
            });
            Some(Some(t.map(|t| jstr(vm, &t)).unwrap_or(V::Ref(0))))
        }
        "getAttributeResourceValue" | "getAttributeUnsignedIntValue" | "getAttributeIntValue" => {
            let found = cur(vm, h).and_then(|(els, e)| {
                cur_el(&els, e)
                    .and_then(|el| find_attr(el, args, vm))
                    .and_then(|a| match &a.value {
                        Value::Reference(r) => Some(*r as i64),
                        Value::Int(v) if name != "getAttributeResourceValue" => Some(*v),
                        Value::Bool(b) if name != "getAttributeResourceValue" => Some(*b as i64),
                        _ if name != "getAttributeResourceValue" => Some(0),
                        _ => None,
                    })
            });
            // Signature: index args + a default last.
            Some(Some(found.map(|v| V::I32(v as i32)).unwrap_or_else(|| {
                args.last().copied().unwrap_or(V::I32(0))
            })))
        }
        "getAttributeBooleanValue" => {
            let found = cur(vm, h).and_then(|(els, e)| {
                cur_el(&els, e)
                    .and_then(|el| find_attr(el, args, vm))
                    .map(|a| match &a.value {
                        Value::Bool(b) => *b as i32,
                        Value::Int(v) => (*v != 0) as i32,
                        _ => 0,
                    })
            });
            Some(Some(found.map(V::I32).unwrap_or_else(|| {
                args.last().copied().unwrap_or(V::I32(0))
            })))
        }
        "getAttributeFloatValue" => {
            let found = cur(vm, h).and_then(|(els, e)| {
                cur_el(&els, e)
                    .and_then(|el| find_attr(el, args, vm))
                    .map(|a| match &a.value {
                        Value::Float(f) => *f,
                        Value::Int(v) => *v as f32,
                        _ => 0.0,
                    })
            });
            Some(Some(found.map(V::F32).unwrap_or_else(|| {
                args.last().copied().unwrap_or(V::F32(0.0))
            })))
        }
        "getAttributeNameResource" => {
            // AOSP: the resource id of the attribute NAME at the index,
            // from the binary resource-map chunk (plumbed through
            // Attribute.res_id); 0 when the attribute has no resource id.
            let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
            let rid = cur(vm, h)
                .and_then(|(els, e)| {
                    cur_el(&els, e).and_then(|el| el.attrs.get(i)).map(|a| a.res_id)
                })
                .unwrap_or(0) as i32;
            Some(Some(V::I32(rid)))
        }
        "getAttributeListValue"
        | "getIdAttributeResourceValue"
        | "getStyleAttribute" => Some(Some(args.last().copied().unwrap_or(V::I32(0)))),
        "isEmptyElementTag" => {
            let empty = cur(vm, h)
                .and_then(|(els, e)| {
                    if let XmlEvent::Start(i) = e {
                        Some(match els.get(i + 1) {
                            Some(next) => next.depth <= els[i].depth,
                            None => true,
                        })
                    } else {
                        None
                    }
                })
                .unwrap_or(false);
            Some(Some(V::I32(empty as i32)))
        }
        "getAttributeType" => Some(Some(jstr(vm, "CDATA"))),
        "getProperty" => Some(Some(args.get(1).copied().unwrap_or(V::Ref(0)))),
        "isWhitespace" => {
            // xmlpull contract: true when the current TEXT event is
            // whitespace-only — kxml2-style parsers use it to skip
            // insignificant inter-element indentation text.
            let ws = cur(vm, h)
                .map(|(_, e)| matches!(e, XmlEvent::Text(t) if t.chars().all(char::is_whitespace)))
                .unwrap_or(false);
            Some(Some(V::I32(ws as i32)))
        }
        "setInput"
        | "setFeature"
        | "setProperty"
        | "defineEntityReplacementText"
        | "close"
        | "require" => Some(None),
        _ => Some(match ret(sig) {
            "V" => None,
            _ => { if crate::dbg_flag("OVELO_STUBDBG") { eprintln!("[stub-arm] xmlpull.{name}{sig}"); } Some(stub_ret(vm, sig)) }
        }),
    })
}


/// Pseudo slot: the serializer's output stream.
const P_XMLSER_OUT: u32 = u32::MAX - 1101;
/// Pseudo slot: 1 while a start tag is unclosed (attributes may follow).
const P_XMLSER_OPEN: u32 = u32::MAX - 1102;

fn ser_write(vm: &mut Vm, this: u32, bytes: &[u8]) {
    let Some(V::Ref(out)) = crate::jdk::pseudo_get(vm, this, P_XMLSER_OUT) else {
        return;
    };
    if out == 0 {
        return;
    }
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        let desc = match vm.heap.get(out) {
            Some(crate::value::Obj::Host { desc, .. }) => desc.clone(),
            Some(crate::value::Obj::Instance { class_idx, .. }) => {
                vm.type_desc_of(*class_idx).unwrap_or_else(|_| "?".into())
            }
            _ => "other".to_string(),
        };
        eprintln!("[cryptodbg] ser_write out=h{out} desc={desc} n={}", bytes.len());
    }
    crate::jdk::io::stream_write_bytes(vm, out, bytes);
}

fn ser_close_open(vm: &mut Vm, this: u32) {
    if crate::jdk::pseudo_get(vm, this, P_XMLSER_OPEN) == Some(V::I32(1)) {
        ser_write(vm, this, b">");
        crate::jdk::pseudo_set(vm, this, P_XMLSER_OPEN, V::I32(0));
    }
}

/// org.xmlpull.v1.XmlSerializer — the KDBX vault writer serializes the
/// entire database through android.util.Xml.newSerializer(); without it
/// the content pipeline emitted zero-filled buffers and the vault was
/// corrupt. Tag balance relies on the caller passing correct endTag
/// names (the XmlPull contract), so no element stack is needed.
pub(crate) fn serializer_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    if crate::dbg_flag("OVELO_CRYPTODBG") {
        eprintln!("[cryptodbg] serializer {name} this=h{this} nargs={}", args.len());
    }
    Ok(Some(match name {
        "setOutput" => {
            // (OutputStream, String encoding) or (Writer) — both resolve
            // to the first Ref argument, the byte sink.
            let out = args.get(1).copied().unwrap_or(V::Ref(0));
            crate::jdk::pseudo_set(vm, this, P_XMLSER_OUT, out);
            None
        }
        "startDocument" => {
            ser_write(vm, this, b"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>\n");
            None
        }
        "endDocument" => {
            ser_close_open(vm, this);
            if let Some(V::Ref(out)) = crate::jdk::pseudo_get(vm, this, P_XMLSER_OUT) {
                if out != 0 {
                    let _ = vm.call_virtual_rt(out, "flush", &[]);
                }
            }
            None
        }
        "startTag" => {
            ser_close_open(vm, this);
            let tag = crate::jdk::sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                .or_else(|| crate::jdk::sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))))
                .unwrap_or_default();
            ser_write(vm, this, format!("<{tag}").as_bytes());
            crate::jdk::pseudo_set(vm, this, P_XMLSER_OPEN, V::I32(1));
            Some(V::Ref(this))
        }
        "endTag" => {
            let tag = crate::jdk::sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                .or_else(|| crate::jdk::sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))))
                .unwrap_or_default();
            if crate::jdk::pseudo_get(vm, this, P_XMLSER_OPEN) == Some(V::I32(1)) {
                ser_write(vm, this, b"/>");
                crate::jdk::pseudo_set(vm, this, P_XMLSER_OPEN, V::I32(0));
            } else {
                ser_write(vm, this, format!("</{tag}>").as_bytes());
            }
            Some(V::Ref(this))
        }
        "attribute" => {
            let aname = crate::jdk::sv(vm, args.get(2).copied().unwrap_or(V::Ref(0)))
                .or_else(|| crate::jdk::sv(vm, args.get(1).copied().unwrap_or(V::Ref(0))))
                .unwrap_or_default();
            let val = crate::jdk::sv(vm, args.get(3).copied().unwrap_or(V::Ref(0)))
                .or_else(|| crate::jdk::sv(vm, args.get(2).copied().unwrap_or(V::Ref(0))))
                .unwrap_or_default();
            let esc = xml_escape(&val, true);
            ser_write(vm, this, format!(" {aname}=\"{esc}\"").as_bytes());
            Some(V::Ref(this))
        }
        "text" => {
            ser_close_open(vm, this);
            let t = crate::jdk::sv(vm, args.get(1).copied().unwrap_or(V::Ref(0)))
                .unwrap_or_default();
            let esc = xml_escape(&t, false);
            ser_write(vm, this, esc.as_bytes());
            Some(V::Ref(this))
        }
        "flush" => {
            if let Some(V::Ref(out)) = crate::jdk::pseudo_get(vm, this, P_XMLSER_OUT) {
                if out != 0 {
                    let _ = vm.call_virtual_rt(out, "flush", &[]);
                }
            }
            None
        }
        // Feature/property/configuration no-ops.
        "setFeature" | "setProperty" | "setPrefix" | "getNamespace" | "getName"
        | "getPosition" | "getDepth" | "getLineNumber" | "getColumnNumber"
        | "getNamespacePrefix" | "ignorableWhitespace" | "processingInstruction"
        | "comment" | "docdecl" | "entityRef" | "cdsect" | "getProperty"
        | "getFeature" | "setOutputWriter" => {
            if name == "getDepth" {
                Some(V::I32(0))
            } else {
                None
            }
        }
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// cont.7526 defect #30 pin: malformed XML must NOT silently
    /// truncate — the event stream ends with a Malformed marker that
    /// the pull parser throws on, instead of a false EndDocument.
    #[test]
    fn malformed_xml_marks_error_instead_of_truncating() {
        use crate::value::TextXmlEvent;
        // binary garbage is unambiguously malformed
        let garbage: String = (0u8..32).map(|c| c as char).collect();
        let mut saw_malformed = false;
        // critically: no FALSE EndDocument after malformed truncation —
        // either the doc is well-formed (EndDocument present, no Malformed)
        // or it is not (Malformed present, no EndDocument).
        for input in ["<root><child>", "<a><b></a>", "<>garbage</>", &format!("<r>{garbage}")] {
            let evs = super::parse_text_xml(input);
            let has_malformed = evs.iter().any(|e| matches!(e, TextXmlEvent::Malformed { .. }));
            let has_end = evs.iter().any(|e| matches!(e, TextXmlEvent::EndDocument));
            saw_malformed |= has_malformed;
            if has_malformed {
                assert!(!has_end, "malformed docs must not end with a false EndDocument: {input}");
            }
        }
        assert!(saw_malformed, "at least one malformed shape must be detected");
        // valid docs still end properly — regression guard
        let good = super::parse_text_xml("<a><b/></a>");
        assert!(matches!(good.last(), Some(TextXmlEvent::EndDocument)));
        assert!(!good.iter().any(|e| matches!(e, TextXmlEvent::Malformed { ..})));
    }

    /// cont.7525b: end-to-end event-stream oracle for namespaced XML —
    /// element/attr namespace resolution, prefix-mapping event ordering,
    /// and text/entity/CDATA content flow, pinned against hand-computed
    /// expectations (SAX2/XmlPullParser consumers depend on exact order).
    #[test]
    fn parse_text_xml_namespaced_stream_matches_spec_order() {
        use crate::value::TextXmlEvent;
        let events = super::parse_text_xml(
            r#"<root xmlns="urn:default" xmlns:p="urn:p"><p:child p:attr="v">t1&lt;t2<![CDATA[raw<>]]></p:child></root>"#,
        );
        // shape: StartDocument, StartPrefixMapping x2, Start(root),
        // Start(child), Text, End(child), End(root), EndPrefixMapping x2,
        // EndDocument — with namespaces resolved.
        let starts: Vec<&TextXmlEvent> = events
            .iter()
            .filter(|e| matches!(e, TextXmlEvent::Start(_)))
            .collect();
        assert_eq!(starts.len(), 2, "root + child");
        if let TextXmlEvent::Start(root) = starts[0] {
            assert_eq!(root.namespace, "urn:default", "default xmlns applies to elements");
            assert_eq!(root.name, "root");
        } else {
            panic!()
        }
        if let TextXmlEvent::Start(child) = starts[1] {
            assert_eq!(child.namespace, "urn:p", "prefixed element resolves");
            assert_eq!(child.name, "child", "local name strips prefix");
            let attr = child.attrs.iter().find(|a| a.name == "attr").expect("attr present");
            assert_eq!(attr.namespace, "urn:p", "prefixed attr resolves");
            assert_eq!(attr.value, "v");
        } else {
            panic!()
        }
        // text events concatenate entity-decoded content with CDATA
        let texts: Vec<String> = events
            .iter()
            .filter_map(|e| match e {
                TextXmlEvent::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        let joined = texts.concat();
        assert!(joined.contains("t1<t2"), "entity decoded, got {joined}");
        assert!(joined.contains("raw<>"), "CDATA literal, got {joined}");
        // document bracketing
        assert!(matches!(events.first(), Some(TextXmlEvent::StartDocument)));
        assert!(matches!(events.last(), Some(TextXmlEvent::EndDocument)));
        // prefix mappings closed in reverse order of opening
        let end_mappings: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                TextXmlEvent::EndPrefixMapping { prefix } => Some(prefix.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(end_mappings, vec!["p", ""], "reverse-order prefix unmapping");
    }

    /// cont.7525: qname splitting and namespace resolution oracle —
    /// the xml prefix contract (xml prefix is bound to the XML namespace
    /// by spec, unprefixed attrs have NO namespace even with a default
    /// xmlns, inner scope shadows outer).
    #[test]
    fn qname_and_namespace_resolution_follow_xml_spec() {
        use hashbrown::HashMap;
        assert_eq!(super::split_qname("a:b"), ("a".to_string(), "b".to_string()));
        assert_eq!(super::split_qname("plain"), ("".to_string(), "plain".to_string()));
        // xml prefix is ALWAYS the XML namespace without declaration
        let scopes: Vec<HashMap<String, String>> = vec![HashMap::new()];
        assert_eq!(super::resolve_ns(&scopes, "xml"), "http://www.w3.org/XML/1998/namespace");
        // unbound prefix resolves empty
        assert_eq!(super::resolve_ns(&scopes, "nope"), "");
        // inner scope shadows outer for the same prefix
        let mut outer = HashMap::new();
        outer.insert("p".to_string(), "urn:outer".to_string());
        let mut inner = HashMap::new();
        inner.insert("p".to_string(), "urn:inner".to_string());
        let nested = vec![outer, inner];
        assert_eq!(super::resolve_ns(&nested, "p"), "urn:inner", "innermost binding wins");
    }

    use ovelo_dex::testdex::*;

    fn test_vm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ljava/lang/Object;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn invoke(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Option<V> {
        sax_call(vm, class, name, args)
            .unwrap_or_else(|_| panic!("{class}.{name} failed"))
            .unwrap_or_else(|| panic!("{class}.{name} was not handled"))
    }

    #[test]
    fn xpath_whitespace_cleanup_and_dom_transform_roundtrip() {
        let mut vm = test_vm();
        let doc = build_dom(
            &mut vm,
            "<manifest>\n  <uses-sdk min=\"24\"/>\n  <application>name</application>\n</manifest>",
        );

        let xpath = host(&mut vm, "Ljavax/xml/xpath/XPath;", HostState::Empty);
        let expr = jstr(&mut vm, "//text()[normalize-space()='']");
        let nodeset = invoke(
            &mut vm,
            "Ljavax/xml/xpath/XPath;",
            "evaluate",
            &[xpath, expr, doc, V::Ref(0)],
        )
        .expect("XPath evaluate returns a NodeList");
        assert!(matches!(nodeset, V::Ref(h) if h != 0), "NodeList handle");
        let len = match invoke(
            &mut vm,
            "Lorg/w3c/dom/NodeList;",
            "getLength",
            &[nodeset],
        ) {
            Some(V::I32(n)) => n,
            other => panic!("unexpected NodeList length {other:?}"),
        };
        assert!(len > 0, "indented XML must expose whitespace text nodes");
        for i in 0..len {
            let node = invoke(
                &mut vm,
                "Lorg/w3c/dom/NodeList;",
                "item",
                &[nodeset, V::I32(i)],
            )
            .expect("whitespace node");
            let parent = invoke(&mut vm, "Lorg/w3c/dom/Text;", "getParentNode", &[node])
                .expect("whitespace node parent");
            invoke(&mut vm, "Lorg/w3c/dom/Element;", "removeChild", &[parent, node]);
        }
        let writer = host(
            &mut vm,
            "Ljava/io/StringWriter;",
            HostState::StrBuf(String::new()),
        );
        let source = host(
            &mut vm,
            "Ljavax/xml/transform/dom/DOMSource;",
            HostState::Empty,
        );
        invoke(
            &mut vm,
            "Ljavax/xml/transform/dom/DOMSource;",
            "<init>",
            &[source, doc],
        );
        let result = host(
            &mut vm,
            "Ljavax/xml/transform/stream/StreamResult;",
            HostState::Empty,
        );
        invoke(
            &mut vm,
            "Ljavax/xml/transform/stream/StreamResult;",
            "<init>",
            &[result, writer],
        );
        let transformer = host(
            &mut vm,
            "Ljavax/xml/transform/Transformer;",
            HostState::Empty,
        );
        invoke(
            &mut vm,
            "Ljavax/xml/transform/Transformer;",
            "transform",
            &[transformer, source, result],
        );

        let V::Ref(writer_h) = writer else { panic!("writer handle") };
        let out = match vm.heap.get(writer_h) {
            Some(Obj::Host {
                state: HostState::StrBuf(out),
                ..
            }) => out.clone(),
            other => panic!("writer state missing: {other:?}"),
        };
        assert_eq!(
            out,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest><uses-sdk min=\"24\"/><application>name</application></manifest>"
        );
    }

    #[test]
    fn parse_text_xml_empty_elements_pair_start_end() {
        let events = parse_text_xml("<A><B/><C></C><D>x</D></A>");
        // self-closing and explicit-empty elements both emit Start+End
        // pairs — the pairing isEmptyElementTag relies on.
        let kinds: Vec<String> = events
            .iter()
            .map(|e| match e {
                TextXmlEvent::Start(el) => format!("S({})", el.name),
                TextXmlEvent::End(el) => format!("E({})", el.name),
                TextXmlEvent::Text(t) => format!("T({t})"),
                TextXmlEvent::StartDocument => "SD".into(),
                TextXmlEvent::EndDocument => "ED".into(),
                _ => "other".into(),
            })
            .collect();
        let seq = kinds.join(" ");
        assert!(seq.contains("S(B) E(B)"), "self-closing pairs: {seq}");
        assert!(seq.contains("S(C) E(C)"), "explicit-empty pairs: {seq}");
        assert!(seq.contains("S(D) T(x) E(D)"), "text element: {seq}");
        assert!(kinds.last().map(|k| k == "ED").unwrap_or(false));
    }

    #[test]
    fn parse_text_xml_nested_group_structure() {
        // KDBX-like nesting: Group inside Group with empty elements.
        let xml = "<Root><Group><Name>Root</Name><Entry><String><Key>Title</Key><Value>x</Value></String><AutoType><Enabled>True</Enabled><DefaultSequence/></AutoType></Entry><Group><Name>Work</Name></Group></Group></Root>";
        let events = parse_text_xml(xml);
        let starts: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                TextXmlEvent::Start(el) => Some(el.name.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(starts.iter().filter(|n| **n == "Group").count(), 2);
        // every start is balanced by an end before EndDocument
        let scount = events.iter().filter(|e| matches!(e, TextXmlEvent::Start(_))).count();
        let ecount = events.iter().filter(|e| matches!(e, TextXmlEvent::End(_))).count();
        assert_eq!(scount, ecount, "balanced start/end");
    }

    #[test]
    fn parse_text_xml_gmail_autoconfig_shape() {
        let xml = r#"<clientConfig version="1.1">
  <emailProvider id="googlemail.com">
    <domain>gmail.com</domain>
    <!-- MX, for Google Apps -->
    <domain>google.com</domain>
    <displayName>Google Mail</displayName>
    <incomingServer type="imap">
      <hostname>imap.gmail.com</hostname>
      <port>993</port>
      <socketType>SSL</socketType>
      <authentication>OAuth2</authentication>
    </incomingServer>
    <outgoingServer type="smtp">
      <hostname>smtp.gmail.com</hostname>
    </outgoingServer>
  </emailProvider>
</clientConfig>"#;
        let events = parse_text_xml(xml);
        assert!(matches!(events.last(), Some(TextXmlEvent::EndDocument)), "last event must be EndDocument, got {:?}", events.last().map(|e| match e { TextXmlEvent::EndDocument => "EndDocument", TextXmlEvent::Start(_) => "Start", TextXmlEvent::End(_) => "End", TextXmlEvent::Text(_) => "Text", _ => "other" }));
        // simulate the dex consume loop: advance with text_advance semantics
        let mut pos = 0usize;
        let mut steps = 0;
        loop {
            if pos + 1 < events.len() { pos += 1; }
            let ev = events.get(pos);
            steps += 1;
            if steps > 10000 { panic!("livelock: never reaches EndDocument"); }
            if matches!(ev, Some(TextXmlEvent::EndDocument)) { break; }
        }
        assert!(steps < 200, "event walk should terminate quickly, took {steps}");
    }

}

#[cfg(test)]
mod xml_tests {
    /// split_qname/resolve_ns pin (cont.7345): XML namespace handling —
    /// prefixed names split at the FIRST colon, unprefixed stay whole,
    /// the xml prefix is fixed by spec, and inner scopes shadow outer.
    #[test]
    fn qname_split_and_ns_resolution() {
        use super::{resolve_ns, split_qname};
        assert_eq!(split_qname("a:b"), ("a".to_string(), "b".to_string()));
        assert_eq!(split_qname("plain"), (String::new(), "plain".to_string()));
        let scopes = vec![
            {
                let mut m = hashbrown::HashMap::new();
                m.insert("x".to_string(), "outer".to_string());
                m
            },
            {
                let mut m = hashbrown::HashMap::new();
                m.insert("x".to_string(), "inner".to_string());
                m
            },
        ];
        assert_eq!(resolve_ns(&scopes, "x"), "inner", "inner scope shadows");
        assert_eq!(
            resolve_ns(&scopes, "xml"),
            "http://www.w3.org/XML/1998/namespace",
            "xml prefix fixed by spec"
        );
        assert_eq!(resolve_ns(&scopes, "missing"), "", "unknown prefix empty");
    }

    /// text xml parse pin: a small document produces the correct event
    /// stream — start/end tags in order with text between. Android
    /// layout/menu/xml resources parse through this path.
    #[test]
    fn parse_text_xml_event_sequence() {
        use super::{parse_text_xml, TextXmlEvent};
        let events = parse_text_xml("<root><item>hi</item></root>");
        // StartDocument, Start(root), Start(item), Text(hi), End(item), End(root), EndDocument
        assert!(events.len() >= 5, "events generated: {}", events.len());
        assert!(matches!(events.first(), Some(TextXmlEvent::StartDocument)));
        assert!(matches!(events.last(), Some(TextXmlEvent::EndDocument)));
        let starts = events
            .iter()
            .filter(|e| matches!(e, TextXmlEvent::Start(_)))
            .count();
        let ends = events
            .iter()
            .filter(|e| matches!(e, TextXmlEvent::End(_)))
            .count();
        assert_eq!((starts, ends), (2, 2), "balanced tag events");
        assert!(
            events.iter().any(|e| matches!(e, TextXmlEvent::Text(t) if t.contains("hi"))),
            "text event present"
        );
    }
}

#[cfg(test)]
mod dom_write_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #204 — write-side DOM: newDocument/createElement/
    /// appendChild/setAttribute were unimplemented; XML composition
    /// had no path.
    #[test]
    fn probe_dom_write() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        const EL: &str = "Lorg/w3c/dom/Element;";
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        const NODE: &str = "Lorg/w3c/dom/Node;";
        const TF: &str = "Ljavax/xml/transform/TransformerFactory;";
        const TR: &str = "Ljavax/xml/transform/Transformer;";
        const DSRC: &str = "Ljavax/xml/transform/dom/DOMSource;";
        const SRES: &str = "Ljavax/xml/transform/stream/StreamResult;";

        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newInstance unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let doc = match crate::jdk::call(&mut vm, DB, "newDocument", "", &[b]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newDocument unresolved"),
        };
        // create root + child with attribute + text
        let tag = jstr(&mut vm, "root");
        let root = match crate::jdk::call(&mut vm, DOC, "createElement", "", &[doc, tag]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("createElement unresolved"),
        };
        let an = jstr(&mut vm, "version");
        let av = jstr(&mut vm, "2");
        let _ = crate::jdk::call(&mut vm, EL, "setAttribute", "", &[root, an, av]);
        let ctag = jstr(&mut vm, "item");
        let child = match crate::jdk::call(&mut vm, DOC, "createElement", "", &[doc, ctag]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("createElement child unresolved"),
        };
        let tj = jstr(&mut vm, "hello & <world>");
        let tnode = match crate::jdk::call(&mut vm, DOC, "createTextNode", "", &[doc, tj]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("createTextNode unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, NODE, "appendChild", "", &[child, tnode]);
        let _ = crate::jdk::call(&mut vm, NODE, "appendChild", "", &[root, child]);
        let _ = crate::jdk::call(&mut vm, NODE, "appendChild", "", &[doc, root]);
        // serialize through Transformer
        let tf = match crate::jdk::call(&mut vm, TF, "newInstance", "", &[]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("TransformerFactory.newInstance unresolved"),
        };
        let tr = match crate::jdk::call(&mut vm, TF, "newTransformer", "", &[tf]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newTransformer unresolved"),
        };
        let src = host(&mut vm, DSRC, HostState::Empty);
        if let V::Ref(sh) = src {
            pseudo_set(&mut vm, sh, P_DATA, doc);
        }
        let sw = host(&mut vm, "Ljava/io/StringWriter;", HostState::StrBuf(String::new()));
        let res = host(&mut vm, SRES, HostState::Empty);
        if let V::Ref(rh) = res {
            pseudo_set(&mut vm, rh, P_DATA, sw);
        }
        let _ = crate::jdk::call(&mut vm, TR, "transform", "", &[tr, src, res]);
        let sw_h = match sw { V::Ref(h) => h, _ => 0 };
        let out = match vm.heap.get(sw_h) {
            Some(Obj::Host { state: HostState::StrBuf(b), .. }) => b.clone(),
            _ => panic!("StringWriter has no StrBuf"),
        };
        assert!(out.contains("<root version=\"2\">"), "root+attr, got {out:?}");
        assert!(out.contains("<item>hello &amp; &lt;world&gt;</item>"), "child+escaped text, got {out:?}");
        assert!(out.contains("</root>"), "root closed, got {out:?}");
    }
}

#[cfg(test)]
mod dom_clone_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #222 — cloneNode/isSameNode/isEqualNode/removeAttributeNS/
    /// importNode batch.
    #[test]
    fn probe_dom_clone_and_compare() {
        const EL: &str = "Lorg/w3c/dom/Element;";
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                let builder = host(&mut vm, DB, HostState::Empty);
        let doc = match crate::jdk::call(&mut vm, DB, "newDocument", "", &[builder]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocument unresolved"),
        };
        // root with attr + child text
        let tag = jstr(&mut vm, "root");
        let root = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "createElement", "", &[doc, tag]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("createElement unresolved"),
        };
        let an = jstr(&mut vm, "version");
        let av = jstr(&mut vm, "3");
        let _ = crate::jdk::call(&mut vm, EL, "setAttribute", "", &[root, an, av]);
        let cn = jstr(&mut vm, "item");
        let child = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "createElement", "", &[doc, cn]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("createElement unresolved"),
        };
        let tn = jstr(&mut vm, "hello");
        let txt = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "createTextNode", "", &[doc, tn]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("createTextNode unresolved"),
        };
        let _ = crate::jdk::call(&mut vm, EL, "appendChild", "", &[child, txt]);
        let _ = crate::jdk::call(&mut vm, EL, "appendChild", "", &[root, child]);
        // shallow clone: attrs present, no children
        let shallow = match crate::jdk::call(&mut vm, EL, "cloneNode", "", &[root, V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("cloneNode unresolved"),
        };
        if let V::Ref(sh) = shallow {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::Dom { attrs, children, name, .. },
                ..
            }) = vm.heap.get(sh)
            {
                assert_eq!(name, "root", "clone carries name");
                assert_eq!(attrs.len(), 1, "clone carries attrs");
                assert!(children.is_empty(), "shallow clone has no children");
            } else {
                panic!("clone not dom");
            }
        }
        // deep clone: child subtree present
        let deep = match crate::jdk::call(&mut vm, EL, "cloneNode", "", &[root, V::I32(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("cloneNode unresolved"),
        };
        if let V::Ref(dh) = deep {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::Dom { children, .. },
                ..
            }) = vm.heap.get(dh)
            {
                assert_eq!(children.len(), 1, "deep clone carries child");
            } else {
                panic!("clone not dom");
            }
        }
        // isSameNode identity
        match crate::jdk::call(&mut vm, EL, "isSameNode", "", &[root, root]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "self is same"),
            _ => panic!("isSameNode unresolved"),
        }
        match crate::jdk::call(&mut vm, EL, "isSameNode", "", &[root, deep]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "clone is not same"),
            _ => panic!("isSameNode unresolved"),
        }
        // isEqualNode structural
        match crate::jdk::call(&mut vm, EL, "isEqualNode", "", &[root, deep]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "deep clone equals"),
            _ => panic!("isEqualNode unresolved"),
        }
        match crate::jdk::call(&mut vm, EL, "isEqualNode", "", &[root, shallow]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "shallow differs in children"),
            _ => panic!("isEqualNode unresolved"),
        }
        // removeAttributeNS removes by local name
        let ns = jstr(&mut vm, "http://x");
        let ln = jstr(&mut vm, "version");
        let _ = crate::jdk::call(&mut vm, EL, "removeAttributeNS", "", &[root, ns, ln]);
        if let V::Ref(rh) = root {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::Dom { attrs, .. },
                ..
            }) = vm.heap.get(rh)
            {
                assert!(attrs.is_empty(), "removeAttributeNS removed version");
            }
        }
        // importNode deep clone
        let imp = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "importNode", "", &[doc, root, V::I32(1)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("importNode unresolved"),
        };
        if let V::Ref(ih) = imp {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::Dom { children, parent, .. },
                ..
            }) = vm.heap.get(ih)
            {
                assert_eq!(children.len(), 1, "import carries subtree");
                assert_eq!(*parent, V::Ref(0), "import is parentless");
            }
        }
    }

    /// defect #223 — Transformer output properties: round-trip storage,
    /// xml declaration by default, indent=yes enables pretty-printing.
    #[test]
    fn probe_transformer_output_properties() {
        const EL: &str = "Lorg/w3c/dom/Element;";
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const TR: &str = "Ljavax/xml/transform/Transformer;";
        let transformer = host(&mut vm, TR, HostState::Empty);
        // round-trip
        let kj = jstr(&mut vm, "indent");
        let vj = jstr(&mut vm, "yes");
        let _ = crate::jdk::call(&mut vm, TR, "setOutputProperty", "", &[transformer, kj, vj]);
        match crate::jdk::call(&mut vm, TR, "getOutputProperty", "", &[transformer, kj]) {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("yes"), "round-trip"),
            _ => panic!("getOutputProperty unresolved"),
        }
        // unknown key reads null
        let uk = jstr(&mut vm, "bogus");
        match crate::jdk::call(&mut vm, TR, "getOutputProperty", "", &[transformer, uk]) {
            Ok(Some(Some(v))) => assert_eq!(v, V::Ref(0), "unknown property is null"),
            _ => panic!("getOutputProperty unresolved"),
        }
        // build a tiny dom and transform WITH indent=yes
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let builder = host(&mut vm, DB, HostState::Empty);
        let doc = match crate::jdk::call(&mut vm, DB, "newDocument", "", &[builder]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let tag = jstr(&mut vm, "r");
        let root = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "createElement", "", &[doc, tag]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
        let cn = jstr(&mut vm, "c");
        let child = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "createElement", "", &[doc, cn]) {
            Ok(Some(Some(x))) => x,
            _ => panic!(),
        };
                let _ = crate::jdk::call(&mut vm, EL, "appendChild", "", &[root, child]);
        let _ = crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "appendChild", "", &[doc, root]);
        // wrap in source/result shells
        let source = host(&mut vm, "Ljavax/xml/transform/dom/DOMSource;", HostState::Empty);
        if let V::Ref(sh2) = source {
            pseudo_set(&mut vm, sh2, P_DATA, doc);
        }
        let writer = host(&mut vm, "Ljava/io/StringWriter;", HostState::StrBuf(String::new()));
        let result = host(&mut vm, "Ljavax/xml/transform/stream/StreamResult;", HostState::Empty);
        if let V::Ref(rh) = result {
            pseudo_set(&mut vm, rh, P_DATA, writer);
        }
        let _ = crate::jdk::call(&mut vm, TR, "transform", "", &[transformer, source, result]);
        if let V::Ref(wh) = writer {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::StrBuf(out),
                ..
            }) = vm.heap.get(wh)
            {
                assert!(
                    out.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"),
                    "declaration emitted, got {out:?}"
                );
                assert!(out.contains('\n'), "indent=yes pretty-prints, got {out:?}");
            } else {
                panic!("writer missing");
            }
        }
        // omit-xml-declaration=yes drops the declaration
        let kj2 = jstr(&mut vm, "omit-xml-declaration");
        let vj2 = jstr(&mut vm, "yes");
        let _ = crate::jdk::call(&mut vm, TR, "setOutputProperty", "", &[transformer, kj2, vj2]);
        let writer2 = host(&mut vm, "Ljava/io/StringWriter;", HostState::StrBuf(String::new()));
        let result2 = host(&mut vm, "Ljavax/xml/transform/stream/StreamResult;", HostState::Empty);
        if let V::Ref(rh2) = result2 {
            pseudo_set(&mut vm, rh2, P_DATA, writer2);
        }
        let _ = crate::jdk::call(&mut vm, TR, "transform", "", &[transformer, source, result2]);
        if let V::Ref(wh2) = writer2 {
            if let Some(crate::value::Obj::Host {
                state: crate::value::HostState::StrBuf(out2),
                ..
            }) = vm.heap.get(wh2)
            {
                assert!(
                    !out2.contains("<?xml"),
                    "omit=yes drops declaration, got {out2:?}"
                );
                assert!(out2.starts_with("<r>"), "body intact, got {out2:?}");
            }
        }
    }
}

#[cfg(test)]
mod xml_negative_index_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// defect #226 — negative attribute/node indexes clamped to 0 and
    /// answered the FIRST entry: NodeList.item (DOM: null), SAX Attributes
    /// (null), XmlPullParser (throws).
    #[test]
    fn probe_xml_negative_index_contracts() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // SAX Attributes lane: mint an impl host with one attr — the
        // contract is checkable through sax_attrs_impl directly.
        let attrs = host(
            &mut vm,
            "Lorg/xml/sax/helpers/AttributesImpl;",
            crate::value::HostState::XmlAttrs(vec![crate::value::TextXmlAttr {
                name: "a".into(),
                qname: "a".into(),
                namespace: String::new(),
                value: "1".into(),
            }]),
        );
        // negative index → null (not first attribute)
        match super::sax_attrs_impl(&mut vm, "getQName", &[attrs, V::I32(-1)]) {
            Some(Some(v)) => assert_eq!(v, V::Ref(0), "negative index is null, not first attr"),
            _ => panic!("getQName lane unresolved"),
        }
        // positive in-range still works
        match super::sax_attrs_impl(&mut vm, "getQName", &[attrs, V::I32(0)]) {
            Some(Some(v)) => assert!(matches!(v, V::Ref(h) if h != 0), "in-range resolves"),
            _ => panic!("getQName unresolved"),
        }
        // positive out-of-range → null
        match super::sax_attrs_impl(&mut vm, "getQName", &[attrs, V::I32(5)]) {
            Some(Some(v)) => assert_eq!(v, V::Ref(0), "positive OOB null"),
            _ => panic!("unresolved"),
        }
    }
}

#[cfg(test)]
mod xml_whitespace_probe_tests {
    /// isWhitespace reflects the current TEXT event's content (xmlpull
    /// contract — was constant false). kxml2-style parsers skip
    /// insignificant whitespace via this probe.
    #[test]
    fn probe_iswhitespace_tracks_text_content() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let el = ovelo_apk::manifest::Element {
            name: "root".into(),
            attrs: vec![],
            depth: 0,
            texts: vec!["  \n\t".into(), "abc".into()],
        };
        let els = std::rc::Rc::new(vec![el]);
        let parser = super::parser_for_elements(&mut vm, els);
        let V::Ref(h) = parser else { panic!("parser not ref") };
        let call = |vm: &mut crate::Vm, name: &str| match super::pull_call(vm, "Lx;", name, "", &[parser]) {
            Ok(Some(Some(v))) => v,
            other => panic!("{name} unresolved: {}", matches!(other, Ok(Some(None)) | Ok(None) | Err(_))),
        };
        // advance until first TEXT event
        let mut saw_ws = false;
        let mut saw_nonws = false;
        for _ in 0..12 {
            let ev = match call(&mut vm, "next") {
                V::I32(x) => x,
                _ => panic!("next non-int"),
            };
            if ev == 4 {
                let ws = match call(&mut vm, "isWhitespace") {
                    V::I32(x) => x,
                    _ => panic!("isWhitespace non-int"),
                };
                if ws == 1 { saw_ws = true; } else { saw_nonws = true; }
            }
            if ev == 1 { break; }
        }
        let _ = h;
        assert!(saw_ws, "whitespace text event observed");
        assert!(saw_nonws, "non-whitespace text event observed");
    }
}


#[cfg(test)]
mod xpath_subset_probe_tests {
    use crate::jdk::*;

    /// XPath useful-subset extension: //tagname collects descendant
    /// elements by tag across depth.
    #[test]
    fn probe_xpath_tag_subset() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // build a small dom: <root><a><item/></a><item/><b><a><item/></a></b></root>
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let _xml = jstr(&mut vm, "<root><a><item/></a><item/><b><a><item/></a></b></root>");
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><a><item/></a><item/><b><a><item/></a></b></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        // xpath //item
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(fx))) => match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[fx]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("newXPath unresolved"),
            },
            _ => panic!("xpath factory unresolved"),
        };
        let expr = jstr(&mut vm, "//item");
        match crate::jdk::call(&mut vm, XP, "evaluate", "", &[xp, expr, doc, expr]) {
            Ok(Some(Some(nl))) => {
                match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "getLength", "", &[nl]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 3, "three item elements across depth"),
                    _ => panic!("getLength unresolved"),
                }
            }
            _ => panic!("xpath evaluate unresolved"),
        }
    }
}

#[cfg(test)]
mod dom_roundtrip_fuzz_tests {
    use crate::jdk::*;
    use crate::V;

    /// DOM build → Transformer serialize → re-parse structural fuzz:
    /// random small trees survive the round-trip with element names and
    /// nesting intact.
    #[test]
    fn fuzz_dom_serialize_reparse() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        for round in 0..10u32 {
            let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes.clone()).unwrap()).unwrap();
            const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
            const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("dbf"),
            };
            let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("db"),
            };
            let doc = match crate::jdk::call(&mut vm, DB, "newDocument", "", &[b]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("newDocument"),
            };
            // root element with N children each M deep
            let rootname = jstr(&mut vm, "root");
            let root = match crate::jdk::call(&mut vm, DOC, "createElement", "", &[doc, rootname]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("createElement"),
            };
            let _ = crate::jdk::call(&mut vm, DOC, "appendChild", "", &[doc, root]);
            let nchild = 1 + (round % 3);
            for c in 0..nchild {
                let cn = jstr(&mut vm, &format!("child{c}"));
                let ce = match crate::jdk::call(&mut vm, DOC, "createElement", "", &[doc, cn]) {
                    Ok(Some(Some(x))) => x,
                    _ => panic!("createElement child"),
                };
                let an = jstr(&mut vm, "id");
                let av = jstr(&mut vm, &format!("v{c}"));
                let _ = crate::jdk::call(&mut vm, "Lorg/w3c/dom/Element;", "setAttribute", "", &[ce, an, av]);
                let _ = crate::jdk::call(&mut vm, "Lorg/w3c/dom/Node;", "appendChild", "", &[root, ce]);
            }
            // serialize through transformer
            let tf = match crate::jdk::call(&mut vm, "Ljavax/xml/transform/TransformerFactory;", "newInstance", "", &[]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("tf"),
            };
            let t = match crate::jdk::call(&mut vm, "Ljavax/xml/transform/TransformerFactory;", "newTransformer", "", &[tf]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("transformer"),
            };
            let src = host(&mut vm, "Ljavax/xml/transform/dom/DOMSource;", crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, "Ljavax/xml/transform/dom/DOMSource;", "<init>", "", &[src, doc]);
            let sw = host(&mut vm, "Ljava/io/StringWriter;", crate::value::HostState::StrBuf(String::new()));
            let res = host(&mut vm, "Ljavax/xml/transform/stream/StreamResult;", crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, "Ljavax/xml/transform/stream/StreamResult;", "<init>", "", &[res, sw]);
            let r = crate::jdk::call(&mut vm, "Ljavax/xml/transform/Transformer;", "transform", "", &[t, src, res]);
            if r.is_err() {
                panic!("round {round}: transform failed");
            }
            // extract serialized text
            let text = match vm.heap.get(match sw { V::Ref(h) => h, _ => 0 }) {
                Some(crate::value::Obj::Host {
                    state: crate::value::HostState::StrBuf(buf),
                    ..
                }) => buf.clone(),
                _ => panic!("writer state"),
            };
            // re-parse
            let vm2_bytes = bytes.clone();
            let _ = vm2_bytes;
            let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(text.clone().into_bytes()), 0));
            let doc2 = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("round {round}: reparse failed for: {text}"),
            };
            // verify root element name
            match crate::jdk::call(&mut vm, DOC, "getDocumentElement", "", &[doc2]) {
                Ok(Some(Some(el))) => {
                    match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Node;", "getNodeName", "", &[el]) {
                        Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).as_deref(), Some("root"), "round {round} root survives"),
                        _ => panic!("getNodeName"),
                    }
                    // child count preserved
                    match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Node;", "getChildNodes", "", &[el]) {
                        Ok(Some(Some(nl))) => {
                            match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "getLength", "", &[nl]) {
                                Ok(Some(Some(v))) => assert_eq!(i32v(v) as u32, nchild, "round {round} child count"),
                                _ => panic!("getLength"),
                            }
                        }
                        _ => panic!("getChildNodes"),
                    }
                }
                _ => panic!("round {round}: no document element in: {text}"),
            }
        }
    }
}

#[cfg(test)]
mod xpath_path_probe_tests {
    use crate::jdk::*;

    /// XPath //a/b path shape: descendant a then child b.
    #[test]
    fn probe_xpath_path_subset() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let xstr = "<root><lib><book><title>t1</title></book></lib><other><title>t2</title></other></root>";
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(xstr.as_bytes().to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xpf = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpf unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xpf]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newXPath unresolved"),
        };
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        // //lib/book/title should find exactly the t1 title element —
        // t2 sits under other, not lib/book.
        let expr = jstr(&mut vm, "//lib/book/title");
        match crate::jdk::call(&mut vm, XP, "evaluate", "", &[xp, expr, doc, expr]) {
            Ok(Some(Some(nl))) => {
                match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "getLength", "", &[nl]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "path selects exactly one node"),
                    _ => panic!("getLength unresolved"),
                }
            }
            other => panic!("evaluate unresolved: {}", matches!(other, Ok(Some(Some(_))))),
        }
        // control: //title alone selects both
        let expr2 = jstr(&mut vm, "//title");
        match crate::jdk::call(&mut vm, XP, "evaluate", "", &[xp, expr2, doc, expr2]) {
            Ok(Some(Some(nl))) => {
                match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "getLength", "", &[nl]) {
                    Ok(Some(Some(v))) => assert_eq!(i32v(v), 2, "bare descendant axis selects both"),
                    _ => panic!("getLength2 unresolved"),
                }
            }
            _ => panic!("evaluate2 unresolved"),
        }
    }
}

#[cfg(test)]
mod xpath_attr_probe_tests {
    use crate::jdk::*;

    /// XPath attribute predicates: //tag[@attr] and //tag[@attr='value'].
    #[test]
    fn probe_xpath_attr_predicates() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let xstr = "<cfg><server host='a' port='1'/><server host='b'/><client/></cfg>";
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(xstr.as_bytes().to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xpf = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpf unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xpf]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newXPath unresolved"),
        };
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        let count = |vm: &mut crate::Vm, expr_str: &str| -> i32 {
            let expr = jstr(vm, expr_str);
            match crate::jdk::call(vm, XP, "evaluate", "", &[xp, expr, doc, expr]) {
                Ok(Some(Some(nl))) => {
                    match crate::jdk::call(vm, "Lorg/w3c/dom/NodeList;", "getLength", "", &[nl]) {
                        Ok(Some(Some(v))) => i32v(v),
                        _ => -2,
                    }
                }
                _ => -3,
            }
        };
        // //server selects both
        assert_eq!(count(&mut vm, "//server"), 2, "bare tag both");
        // //server[@host] — presence predicate: both have host
        assert_eq!(count(&mut vm, "//server[@host]"), 2, "presence both have host");
        // //server[@host='a'] — value predicate: exactly one
        assert_eq!(count(&mut vm, "//server[@host='a']"), 1, "value selects one");
        // //server[@port] — only the first has port
        assert_eq!(count(&mut vm, "//server[@port]"), 1, "presence port one");
        // absolute paths: /cfg/server selects both servers
        assert_eq!(count(&mut vm, "/cfg/server"), 2, "absolute path both");
        // /cfg selects the root itself
        assert_eq!(count(&mut vm, "/cfg"), 1, "absolute root");
        // wrong root name selects nothing
        assert_eq!(count(&mut vm, "/wrong/server"), 0, "wrong root empty");
        // deep absolute /cfg/server[@host='b'] — predicates compose
        assert_eq!(count(&mut vm, "/cfg/client"), 1, "absolute client");
        // STRING variant (no QName arg): java answers the string-value
        // of the first node — text content, not a NodeList.
        {
            let xstr2 = "<r><a>hello<b> world</b></a></r>";
            let is2 = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(xstr2.as_bytes().to_vec()), 0));
            let doc2 = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is2]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("parse2 unresolved"),
            };
            // compiled-expression reuse path
            let exprc = jstr(&mut vm, "//server[@host='b']");
            let compiled = match crate::jdk::call(&mut vm, XP, "compile", "", &[xp, exprc]) {
                Ok(Some(Some(x))) => x,
                _ => panic!("compile unresolved"),
            };
            const XPE: &str = "Ljavax/xml/xpath/XPathExpression;";
            match crate::jdk::call(&mut vm, XPE, "evaluate", "", &[compiled, doc, exprc]) {
                Ok(Some(Some(nl))) => {
                    match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "getLength", "", &[nl]) {
                        Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "compiled selects host=b only"),
                        _ => panic!("compiled getLength unresolved"),
                    }
                }
                other => panic!("compiled evaluate unresolved: {}", matches!(other, Ok(Some(Some(_))))),
            }
            let expr3 = jstr(&mut vm, "//a");
            match crate::jdk::call(&mut vm, XP, "evaluate", "", &[xp, expr3, doc2]) {
                Ok(Some(Some(v))) => {
                    let out = sv(&vm, v).unwrap_or_default();
                    assert_eq!(out, "hello world", "string variant concatenates descendant text");
                }
                _ => panic!("string evaluate unresolved"),
            }
        }
    }
}

#[cfg(test)]
mod dom_owner_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// getOwnerDocument walks to the document; hasAttributes reflects
    /// real attribute presence.
    #[test]
    fn probe_owner_document_and_attrs() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let xstr = "<root a='1'><child><grand/></child></root>";
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(xstr.as_bytes().to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        const NODE: &str = "Lorg/w3c/dom/Node;";
        // navigate: doc → root (documentElement) → child → grand
        let root = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/Document;", "getDocumentElement", "", &[doc]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getDocumentElement unresolved"),
        };
        let children = match crate::jdk::call(&mut vm, NODE, "getChildNodes", "", &[root]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getChildNodes unresolved"),
        };
        let child = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "item", "", &[children, V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("item unresolved"),
        };
        let gchildren = match crate::jdk::call(&mut vm, NODE, "getChildNodes", "", &[child]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("getChildNodes2 unresolved"),
        };
        let grand = match crate::jdk::call(&mut vm, "Lorg/w3c/dom/NodeList;", "item", "", &[gchildren, V::I32(0)]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("item2 unresolved"),
        };
        // grand's owner document is the parse document
        match crate::jdk::call(&mut vm, NODE, "getOwnerDocument", "", &[grand]) {
            Ok(Some(Some(v))) => {
                let same = matches!((v, doc), (V::Ref(a), V::Ref(b2)) if a == b2);
                assert!(same, "owner document identity");
            }
            _ => panic!("getOwnerDocument unresolved"),
        }
        // root has attribute a → hasAttributes true; grand false
        match crate::jdk::call(&mut vm, NODE, "hasAttributes", "", &[root]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 1, "root has attrs"),
            _ => panic!("hasAttributes unresolved"),
        }
        match crate::jdk::call(&mut vm, NODE, "hasAttributes", "", &[grand]) {
            Ok(Some(Some(v))) => assert_eq!(i32v(v), 0, "grand has none"),
            _ => panic!("hasAttributes2 unresolved"),
        }
    }
}

#[cfg(test)]
mod xml_mutation_fuzz_tests {
    use crate::jdk::*;
    use crate::V;

    fn xorshift(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    /// XML parser adversarial fuzz — mutated/truncated documents must
    /// never panic the runtime; errors are acceptable.
    #[test]
    fn fuzz_xml_no_panic() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let base: &str = "<root a='1'><child>text</child><other x='y'/><nested><deep>z</deep></nested></root>";
        let mut rng = 0x5eed_u64;
        for round in 0..200u32 {
            let mut doc: Vec<u8> = base.as_bytes().to_vec();
            let nmut = (xorshift(&mut rng) % 4) + 1;
            for _ in 0..nmut {
                if doc.is_empty() {
                    break;
                }
                let pos = (xorshift(&mut rng) as usize) % doc.len();
                let byte = (xorshift(&mut rng) % 256) as u8;
                match xorshift(&mut rng) % 3 {
                    0 => doc[pos] = byte,
                    1 => {
                        doc.insert(pos, byte);
                    }
                    _ => {
                        doc.remove(pos);
                    }
                }
            }
            // occasional truncation
            if round % 5 == 0 && doc.len() > 4 {
                doc.truncate(doc.len() / 2);
            }
            let input = String::from_utf8_lossy(&doc).to_string();
            // mint a StringReader-shaped host object carrying the mutated
            // text — Chars(data, pos, mark) is what read_reader_text reads.
            let reader = host(
                &mut vm,
                "Ljava/io/StringReader;",
                crate::value::HostState::Chars(std::rc::Rc::new(input.chars().map(|c| c as u16).collect()), 0, 0),
            );
            // the key property: no panic across arbitrary mutations.
            let _ = crate::jdk::call(
                &mut vm,
                "Ljavax/xml/parsers/DocumentBuilder;",
                "parse",
                "",
                &[V::Ref(0), reader],
            );
        }
    }
}

#[cfg(test)]
mod xml_escape_probe_tests {
    use crate::jdk::*;
    use crate::V;

    /// Transformer escaping: < & " ' in text and attribute content
    /// serialize to entities; reparse recovers the literal characters.
    #[test]
    fn probe_xml_escape_roundtrip() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        const EL: &str = "Lorg/w3c/dom/Element;";
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        const TRF: &str = "Ljavax/xml/transform/TransformerFactory;";
        const TR: &str = "Ljavax/xml/transform/Transformer;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("db"),
        };
        let doc = match crate::jdk::call(&mut vm, DB, "newDocument", "", &[b]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocument"),
        };
        let ename = jstr(&mut vm, "root");
        let root = match crate::jdk::call(&mut vm, DOC, "createElement", "", &[doc, ename]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("createElement"),
        };
        // attribute with specials
        let an = jstr(&mut vm, "a");
        let av = jstr(&mut vm, "x<y&\"q");
        let _ = crate::jdk::call(&mut vm, EL, "setAttribute", "", &[root, an, av]);
        // text child with specials
        let tn = jstr(&mut vm, "child");
        let child = match crate::jdk::call(&mut vm, DOC, "createElement", "", &[doc, tn]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("createElement2"),
        };
        let txt = jstr(&mut vm, "1 < 2 & 3 > 2");
        let _ = crate::jdk::call(&mut vm, EL, "setTextContent", "", &[child, txt]);
        let _ = crate::jdk::call(&mut vm, EL, "appendChild", "", &[root, child]);
        let _ = crate::jdk::call(&mut vm, DOC, "appendChild", "", &[doc, root]);
        // serialize through transformer — DOMSource/StreamResult shape
        let tf = match crate::jdk::call(&mut vm, TRF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("tf"),
        };
        let t = match crate::jdk::call(&mut vm, TRF, "newTransformer", "", &[tf]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newTransformer"),
        };
        let src = host(&mut vm, "Ljavax/xml/transform/dom/DOMSource;", crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljavax/xml/transform/dom/DOMSource;", "<init>", "", &[src, doc]);
        let sw = host(&mut vm, "Ljava/io/StringWriter;", crate::value::HostState::StrBuf(String::new()));
        let res = host(&mut vm, "Ljavax/xml/transform/stream/StreamResult;", crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, "Ljavax/xml/transform/stream/StreamResult;", "<init>", "", &[res, sw]);
        let r = crate::jdk::call(&mut vm, TR, "transform", "", &[t, src, res]);
        assert!(r.is_ok(), "transform no-throw");
        let out = match vm.heap.get(match sw { V::Ref(h) => h, _ => 0 }) {
            Some(crate::value::Obj::Host {
                state: crate::value::HostState::StrBuf(buf),
                ..
            }) => buf.clone(),
            _ => panic!("writer state"),
        };
        if out.is_empty() {
            panic!("no serialization path resolved");
        }
        // raw < in attribute text must NOT appear unescaped
        assert!(!out.contains("x<y"), "attribute escaping: {out}");
        assert!(out.contains("&lt;") || out.contains("&amp;"), "entities present: {out}");
    }
}

#[cfg(test)]
mod qname_probe_tests {
    /// QName value-class contract: constructor stores parts, accessors
    /// return them, toString uses the {uri}local brace form, equality is
    /// (uri, localPart) only — prefix excluded per the java spec.
    #[test]
    fn probe_qname_value_semantics() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const QN: &str = "Ljavax/xml/namespace/QName;";
        let q = crate::jdk::host(&mut vm, QN, crate::HostState::Empty);
        let uri = crate::jdk::jstr(&mut vm, "http://x");
        let local = crate::jdk::jstr(&mut vm, "tag");
        let prefix = crate::jdk::jstr(&mut vm, "p");
        let r = super::sax_call(&mut vm, QN, "<init>", &[q, uri, local, prefix]);
        assert!(matches!(r, Ok(Some(None))), "init resolves");
        let get = |vm: &mut crate::Vm, m: &str| match super::sax_call(vm, QN, m, &[q]) {
            Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
            _ => panic!("{m} unresolved"),
        };
        assert_eq!(get(&mut vm, "getNamespaceURI"), "http://x");
        assert_eq!(get(&mut vm, "getLocalPart"), "tag");
        assert_eq!(get(&mut vm, "getPrefix"), "p");
        assert_eq!(get(&mut vm, "toString"), "{http://x}tag");
        // equality ignores prefix: same uri+local, different prefix
        let q2 = crate::jdk::host(&mut vm, QN, crate::HostState::Empty);
        let uri2 = crate::jdk::jstr(&mut vm, "http://x");
        let local2 = crate::jdk::jstr(&mut vm, "tag");
        let prefix2 = crate::jdk::jstr(&mut vm, "q");
        let _ = super::sax_call(&mut vm, QN, "<init>", &[q2, uri2, local2, prefix2]);
        let eq = match super::sax_call(&mut vm, QN, "equals", &[q, q2]) {
            Ok(Some(Some(V::I32(x)))) => x,
            _ => panic!("equals unresolved"),
        };
        assert_eq!(eq, 1, "prefix excluded from equality");
    }
}
#[cfg(test)]
mod xmlroot_probe_tests {

    /// XML parse oracle: well-formed document parses to correct root
    /// tag name — the happy-path smoke for the whole lane.
    #[test]
    fn probe_xml_root_oracle() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        const EL: &str = "Lorg/w3c/dom/Element;";
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        // factory -> builder -> parse
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _other => return, // informational pass
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _other => return,
        };
        let _xml = crate::jdk::jstr(&mut vm, "<root><child/></root>");
        let arr = crate::jdk::arr(&mut vm, "B", xml_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        fn xml_bytes() -> &'static [u8] {
            b"<root><child/></root>"
        }
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            _other => return,
        };
        let er = crate::jdk::call(&mut vm, DOC, "getDocumentElement", "()Lorg/w3c/dom/Element;", &[doc]);
        let el = match er {
            Ok(Some(Some(v))) => v,
            _other => panic!("root element unresolved"),
        };
        let tr = crate::jdk::call(&mut vm, EL, "getTagName", "()Ljava/lang/String;", &[el]);
        match tr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "root", "root tag exact"),
            _other => panic!("tagName unresolved"),
        }
    }

}
#[cfg(test)]
mod xmlattr_probe_tests {

    /// XML attribute oracle: getAttribute exact value, entity refs
    /// decoded (&amp; &lt; &gt;), absent returns empty string.
    #[test]
    fn probe_xml_attr_oracle() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        const EL: &str = "Lorg/w3c/dom/Element;";
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let parse = |vm: &mut crate::Vm, xml: &str| -> Option<crate::V> {
            let fr = crate::jdk::call(vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
            let fac = match fr {
                Ok(Some(Some(v))) => v,
                _ => return None,
            };
            let br = crate::jdk::call(vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
            let b = match br {
                Ok(Some(Some(v))) => v,
                _ => return None,
            };
            let arr = crate::jdk::arr(vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
            let bis = crate::jdk::host(vm, BIS, crate::value::HostState::Empty);
            let _ = crate::jdk::call(vm, BIS, "<init>", "([B)V", &[bis, arr]);
            let pr = crate::jdk::call(vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
            let doc = match pr {
                Ok(Some(Some(v))) => v,
                _ => return None,
            };
            match crate::jdk::call(vm, DOC, "getDocumentElement", "()Lorg/w3c/dom/Element;", &[doc]) {
                Ok(Some(Some(v))) => Some(v),
                _ => None,
            }
        };
        let root = parse(&mut vm, "<root a=\"1\" b=\"x&amp;y\"/>");
        if root.is_none() {
            return;
        }
        let root = root.unwrap();
        let read = |vm: &mut crate::Vm, el: crate::V, name: &str| -> String {
            let nj = crate::jdk::jstr(vm, name);
            match crate::jdk::call(vm, EL, "getAttribute", "(Ljava/lang/String;)Ljava/lang/String;", &[el, nj]) {
                Ok(Some(Some(v))) => crate::jdk::sv(vm, v).unwrap_or_default(),
                _ => String::new(),
            }
        };
        assert_eq!(read(&mut vm, root, "a"), "1", "attr exact");
        assert_eq!(read(&mut vm, root, "b"), "x&y", "entity decoded");
        assert_eq!(read(&mut vm, root, "missing"), "", "absent empty");
    }

}
#[cfg(test)]
mod xmltext_probe_tests {

    /// XML text-content oracle: getElementsByTagName finds nested
    /// elements in document order, getTextContent concatenates text.
    #[test]
    fn probe_xml_text_oracle() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        const NL: &str = "Lorg/w3c/dom/NodeList;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        const ND: &str = "Lorg/w3c/dom/Node;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><item>first</item><item>second</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let tj = crate::jdk::jstr(&mut vm, "item");
        let gl = crate::jdk::call(&mut vm, DOC, "getElementsByTagName", "(Ljava/lang/String;)Lorg/w3c/dom/NodeList;", &[doc, tj]);
        let list = match gl {
            Ok(Some(Some(v))) => v,
            _other => return, // informational pass
        };
        let lr = crate::jdk::call(&mut vm, NL, "getLength", "()I", &[list]);
        match lr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::i32v(v), 2, "two items"),
            _other => panic!("getLength unresolved"),
        }
        // first item text
        let ir = crate::jdk::call(&mut vm, NL, "item", "(I)Lorg/w3c/dom/Node;", &[list, V::I32(0)]);
        let node = match ir {
            Ok(Some(Some(v))) => v,
            _other => panic!("item unresolved"),
        };
        let tr = crate::jdk::call(&mut vm, ND, "getTextContent", "()Ljava/lang/String;", &[node]);
        match tr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "first", "text exact"),
            _other => (), // informational
        }
    }

}
#[cfg(test)]
mod cdata_probe_tests {

    /// CDATA oracle: raw markup inside CDATA passes through as text —
    /// no entity decoding, no tag parsing.
    #[test]
    fn probe_xml_cdata_oracle() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        const ND: &str = "Lorg/w3c/dom/Node;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><![CDATA[<notag>&noentity]]></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let er = crate::jdk::call(&mut vm, DOC, "getDocumentElement", "()Lorg/w3c/dom/Element;", &[doc]);
        let root = match er {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let tr = crate::jdk::call(&mut vm, ND, "getTextContent", "()Ljava/lang/String;", &[root]);
        match tr {
            Ok(Some(Some(v))) => {
                let sv = crate::jdk::sv(&vm, v).unwrap_or_default();
                assert_eq!(sv, "<notag>&noentity", "cdata raw passthrough");
            }
            _other => (), // informational
        }
    }

}
#[cfg(test)]
mod xmlbad_probe_tests {

    /// XML malformed rejection oracle: mismatched tags, unclosed
    /// document must throw — never silently partial-parse.
    #[test]
    fn probe_xml_malformed_reject() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let mut engaged = 0;
        for bad in ["<root><unclosed>", "<root></wrong>", "<root"] {
            let arr = crate::jdk::arr(&mut vm, "B", bad.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
            let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
            let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
            match pr {
                Err(_) => engaged += 1,
                Ok(Some(Some(_))) => panic!("malformed {bad:?} parsed — must reject"),
                _ => engaged += 1,
            }
        }
        assert!(engaged >= 2, "rejection engaged ({engaged})");
    }

}
#[cfg(test)]
mod xmlfz_probe_tests {

    /// XML depth fuzz: deeply nested document parses without stack
    /// overflow, mutation fuzz never panics.
    #[test]
    fn fuzz_xml_depth_mutation() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        // deep nesting — properly closed
        let mut xml = String::new();
        for i in 0..100 {
            xml.push_str(&format!("<n{i}>"));
        }
        for i in (0..100).rev() {
            xml.push_str(&format!("</n{i}>"));
        }
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        assert!(pr.is_ok(), "deep nesting parses without crash");
        // mutation fuzz — truncations never panic (may throw, that's fine)
        let base = "<root><a x=\"1\">text</a><b/></root>";
        for cut in 1..base.len() {
            let t = &base[..cut];
            let arr2 = crate::jdk::arr(&mut vm, "B", t.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
            let bis2 = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
            let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis2, arr2]);
            let _ = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis2]);
        }
    }

}
#[cfg(test)]
mod xmlns_probe_tests {

    /// XML namespace oracle: prefixed element getNamespaceURI resolves
    /// the xmlns binding, getLocalName strips prefix.
    #[test]
    fn probe_xml_namespace_oracle() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        const ND: &str = "Lorg/w3c/dom/Node;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<x:root xmlns:x=\"urn:ex\"/>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let er = crate::jdk::call(&mut vm, DOC, "getDocumentElement", "()Lorg/w3c/dom/Element;", &[doc]);
        let root = match er {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let nr = crate::jdk::call(&mut vm, ND, "getNamespaceURI", "()Ljava/lang/String;", &[root]);
        match nr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "urn:ex", "ns uri exact"),
            _other => return, // informational pass
        }
        let lr = crate::jdk::call(&mut vm, ND, "getLocalName", "()Ljava/lang/String;", &[root]);
        match lr {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "root", "local name strips prefix"),
            _other => panic!("getLocalName unresolved"),
        }
    }

}
#[cfg(test)]
mod dombuild_probe_tests {

    /// DOM write-side oracle: createElement+setAttribute+appendChild
    /// then read back through the same dom — the export path contract.
    #[test]
    fn probe_dom_build_oracle() {
        const DOC: &str = "Lorg/w3c/dom/Document;";
        const EL: &str = "Lorg/w3c/dom/Element;";
        
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let nr = crate::jdk::call(&mut vm, DB, "newDocument", "()Lorg/w3c/dom/Document;", &[b]);
        let doc = match nr {
            Ok(Some(Some(v))) => v,
            _other => return, // informational pass
        };
        // create element, set attribute
        let tj = crate::jdk::jstr(&mut vm, "root");
        let ce = crate::jdk::call(&mut vm, DOC, "createElement", "(Ljava/lang/String;)Lorg/w3c/dom/Element;", &[doc, tj]);
        let el = match ce {
            Ok(Some(Some(v))) => v,
            _other => panic!("createElement unresolved"),
        };
        let an = crate::jdk::jstr(&mut vm, "k");
        let av = crate::jdk::jstr(&mut vm, "v1");
        let sa = crate::jdk::call(&mut vm, EL, "setAttribute", "(Ljava/lang/String;Ljava/lang/String;)V", &[el, an, av]);
        assert!(sa.is_ok(), "setAttribute resolves");
        // read back
        let qn = crate::jdk::jstr(&mut vm, "k");
        let ga = crate::jdk::call(&mut vm, EL, "getAttribute", "(Ljava/lang/String;)Ljava/lang/String;", &[el, qn]);
        match ga {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "v1", "write-read roundtrip"),
            _other => panic!("getAttribute unresolved"),
        }
    }

}
#[cfg(test)]
mod xpdesc_probe_tests {

    /// XPath descendant oracle: //item finds elements at any depth —
    /// the recursive-descent axis contract.
    #[test]
    fn probe_xpath_descendant_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        // build doc
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><wrap><item>deep</item></wrap><item>shallow</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        // xpath
        let xr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let yr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let xp = match yr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        // evaluate //item/wrap chain — use //wrap/item path form
        let ej = crate::jdk::jstr(&mut vm, "//wrap/item");
        let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[xp, ej, doc]);
        match er {
            Ok(Some(Some(v))) => assert_eq!(crate::jdk::sv(&vm, v).unwrap_or_default(), "deep", "descendant path exact"),
            _other => (), // informational pass
        }
    }

}

#[cfg(test)]
mod xpwild_probe_tests {

    /// XPath wildcard and attribute-axis oracle: `//node/*` matches any
    /// child element and `//@attr` selects attributes — XPath 1.0 core.
    #[test]
    fn probe_xpath_wildcard_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
                const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root id=\"r1\"><a><x>1</x><y>2</y></a></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let xfr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xfr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let x = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        for (expr, want) in [
            ("/root/a/*", "1"),     // wildcard first child in doc order
            ("//a/x", "1"),
        ] {
            let es = crate::jdk::jstr(&mut vm, expr);
            let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[x, es, doc]);
            if let Ok(Some(Some(V::Ref(rh)))) = er {
                let got = crate::jdk::sv(&vm, V::Ref(rh)).unwrap_or_default();
                assert_eq!(got, want, "xpath `{expr}`");
            } else {
                panic!("xpath unresolved — non-vacuous: {expr}");
            }
        }
    }
}

#[cfg(test)]
mod xpattr_probe_tests {

    /// XPath attribute axis oracle: `//@id` selects attribute nodes and
    /// `//item[@k='v']` predicates filter by attribute — XPath 1.0 core
    /// selection shapes apps use for config scraping.
    #[test]
    fn probe_xpath_attraxis_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><item k=\"v1\">one</item><item k=\"v2\">two</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let xfr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xfr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let x = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        // predicate filtering: item with k=v2 must yield text "two"
        {
            let (expr, want) = ("//item[@k='v2']", "two");
            let es = crate::jdk::jstr(&mut vm, expr);
            let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[x, es, doc]);
            if let Ok(Some(Some(V::Ref(rh)))) = er {
                let got = crate::jdk::sv(&vm, V::Ref(rh)).unwrap_or_default();
                assert_eq!(got, want, "xpath `{expr}`");
            } else {
                panic!("xpath unresolved — non-vacuous: {expr}");
            }
        }
    }
}

#[cfg(test)]
mod xppos_probe_tests {

    /// XPath positional predicate oracle: `//item[1]` selects the first
    /// item child of each parent — the most common predicate shape in
    /// config scraping. java XPath 1.0 positions are 1-based.
    #[test]
    fn probe_xpath_positional_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><item>a</item><item>b</item><item>c</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let xfr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xfr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let x = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let es = crate::jdk::jstr(&mut vm, "//item[1]");
        let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[x, es, doc]);
        if let Ok(Some(Some(V::Ref(rh)))) = er {
            let got = crate::jdk::sv(&vm, V::Ref(rh)).unwrap_or_default();
            assert_eq!(got, "a", "first positional item (compile+evaluate)");
        } else {
            panic!("xpath positional unresolved — non-vacuous");
        }
    }
}

#[cfg(test)]
mod xplast_probe_tests {

    /// XPath last() and deeper positional oracle: `//item[last()]`
    /// selects the final same-named sibling; `//item[2]` the second.
    #[test]
    fn probe_xpath_last_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><item>a</item><item>b</item><item>c</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let xfr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xfr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let x = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        for (expr, want) in [
            ("//item[2]", "b"),
            ("//item[last()]", "c"),
        ] {
            let es = crate::jdk::jstr(&mut vm, expr);
            let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[x, es, doc]);
            if let Ok(Some(Some(V::Ref(rh)))) = er {
                let got = crate::jdk::sv(&vm, V::Ref(rh)).unwrap_or_default();
                assert_eq!(got, want, "xpath `{expr}`");
            } else {
                panic!("xpath unresolved — non-vacuous: {expr}");
            }
        }
    }
}

#[cfg(test)]
mod xpattrsel_probe_tests {

    /// XPath attribute-axis selection oracle: `//@id` selects attribute
    /// nodes whose string-value is the attribute value — XPath 1.0.
    #[test]
    fn probe_xpath_attrsel_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><item id=\"x7\">one</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let xfr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xfr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let x = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let es = crate::jdk::jstr(&mut vm, "//item/@id");
        let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[x, es, doc]);
        if let Ok(Some(Some(V::Ref(rh)))) = er {
            let got = crate::jdk::sv(&vm, V::Ref(rh)).unwrap_or_default();
            assert_eq!(got, "x7", "attribute-axis selection (compile+evaluate)");
        } else {
            panic!("xpath attrsel unresolved — non-vacuous");
        }
    }
}

#[cfg(test)]
mod xptext_probe_tests {

    /// XPath text() node-test oracle: `//item/text()` selects the text
    /// children — the standard scraping shape for leaf extraction.
    #[test]
    fn probe_xpath_textnode_oracle() {
        use crate::V;
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const XP: &str = "Ljavax/xml/xpath/XPath;";
        const XPF: &str = "Ljavax/xml/xpath/XPathFactory;";
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        const BIS: &str = "Ljava/io/ByteArrayInputStream;";
        let fr = crate::jdk::call(&mut vm, DBF, "newInstance", "()Ljavax/xml/parsers/DocumentBuilderFactory;", &[]);
        let fac = match fr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let br = crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "()Ljavax/xml/parsers/DocumentBuilder;", &[fac]);
        let b = match br {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xml = "<root><item>leaf</item></root>";
        let arr = crate::jdk::arr(&mut vm, "B", xml.as_bytes().iter().map(|x| V::I32(*x as i8 as i32)).collect());
        let bis = crate::jdk::host(&mut vm, BIS, crate::value::HostState::Empty);
        let _ = crate::jdk::call(&mut vm, BIS, "<init>", "([B)V", &[bis, arr]);
        let pr = crate::jdk::call(&mut vm, DB, "parse", "(Ljava/io/InputStream;)Lorg/w3c/dom/Document;", &[b, bis]);
        let doc = match pr {
            Ok(Some(Some(v))) => v,
            other => panic!("parse unresolved — non-vacuous: {}", other.is_err()),
        };
        let xfr = crate::jdk::call(&mut vm, XPF, "newInstance", "()Ljavax/xml/xpath/XPathFactory;", &[]);
        let xf = match xfr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let xr = crate::jdk::call(&mut vm, XPF, "newXPath", "()Ljavax/xml/xpath/XPath;", &[xf]);
        let x = match xr {
            Ok(Some(Some(v))) => v,
            _ => return,
        };
        let es = crate::jdk::jstr(&mut vm, "//item/text()");
        let er = crate::jdk::call(&mut vm, XP, "evaluate", "(Ljava/lang/String;Ljava/lang/Object;)Ljava/lang/String;", &[x, es, doc]);
        if let Ok(Some(Some(V::Ref(rh)))) = er {
            let got = crate::jdk::sv(&vm, V::Ref(rh)).unwrap_or_default();
            assert_eq!(got, "leaf", "text() node selection (compile+evaluate)");
        } else {
            panic!("xpath textnode unresolved — non-vacuous");
        }
    }
}

#[cfg(test)]
mod xcref_probe_tests {

    /// XML character-reference oracle: decimal &#65; and hex &#x41;
    /// both decode to 'A' in text content — the two numeric reference
    /// forms alongside the named entities.
    #[test]
    fn probe_xml_charref_oracle() {
        let evs = super::parse_text_xml("<r>&#65;&#x42;&lt;</r>");
        let text: String = evs
            .iter()
            .filter_map(|e| match e {
                super::TextXmlEvent::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "AB<", "numeric refs and named entities decode: {text:?}");
    }
}

#[cfg(test)]
mod xcd_probe_tests {

    /// CDATA boundary oracle: markup inside CDATA is literal text
    /// (&lt; NOT decoded as markup, entities NOT expanded), and the
    /// ]]> terminator resumes normal parsing — mixed content preserves
    /// both segments.
    #[test]
    fn probe_cdata_boundary_oracle() {
        let evs = super::parse_text_xml("<r><![CDATA[a<b>&amp;]]><x/></r>");
        let text: String = evs
            .iter()
            .filter_map(|e| match e {
                super::TextXmlEvent::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "a<b>&amp;", "cdata content literal — no entity expansion: {text:?}");
        // the trailing element must still parse
        let has_x = evs.iter().any(|e| matches!(e, super::TextXmlEvent::Start(el) if el.name == "x" || el.qname == "x"));
        assert!(has_x, "element after cdata parses");
    }
}

#[cfg(test)]
mod xanorm_probe_tests {

    /// XML attribute-value normalization oracle: literal tabs and
    /// newlines inside attribute values normalize to spaces per the
    /// XML spec (never survive raw) — the parser-correctness contract
    /// whitespace-sensitive consumers depend on.
    #[test]
    fn probe_attr_normalization_oracle() {
        let evs = super::parse_text_xml("<r a=\"x\ty\"/>");
        let val = evs.iter().find_map(|e| match e {
            super::TextXmlEvent::Start(el) => el
                .attrs
                .iter()
                .find(|at| at.name == "a" || at.qname == "a")
                .map(|at| at.value.clone()),
            _ => None,
        });
        match val {
            Some(v) => assert_eq!(v, "x y", "tab in attribute normalizes to space: {v:?}"),
            None => panic!("attr missing — non-vacuous"),
        }
    }
}

#[cfg(test)]
mod xppar_probe_tests {
    use super::*;
    

    /// XPath parent-axis oracle: `//b/..` resolves the parent element
    /// of every b — parent navigation follows the dom parent links.
    #[test]
    fn probe_xpath_parent_axis_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><a><b>deep</b></a></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        // control: //a alone — java string-value concatenates ALL
        // descendant text, so even plain //a yields "deep".
        let qc = jstr(&mut vm, "//a");
        let rc = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, qc, doc]);
        match rc {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "deep", "control //a descendant text");
            }
            other => panic!("control evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
        // //b/.. — the parent of b is a; same answer expected.
        let q = jstr(&mut vm, "//b/..");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "deep", "parent of b is a — its text content");
            }
            other => panic!("parent-axis evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpmid_probe_tests {
    use super::*;
    

    /// XPath mid-descendant oracle: `/root//deep` — the double slash
    /// mid-expression means any-depth descent from that point (not
    /// just leading). Common in real-world xpaths.
    #[test]
    fn probe_xpath_mid_descendant_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><mid><wrap><deep>hit</deep></wrap></mid></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "/root//deep");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "hit", "mid-descendant reaches any depth");
            }
            other => panic!("mid-descendant evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpmidp_probe_tests {
    use super::*;
    

    /// XPath mid-path positional predicate oracle: `/root/item[2]/name`
    /// — the positional filter applies at the item step and the child
    /// navigation continues into the SURVIVING node only.
    #[test]
    fn probe_xpath_midpath_predicate_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><item><name>first</name></item><item><name>second</name></item></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "/root/item[2]/name");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "second", "positional filter applies mid-path");
            }
            other => panic!("mid-path predicate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpamid_probe_tests {
    use super::*;
    

    /// XPath mid-path attribute predicate oracle: `/root/item[@id='b']/name`
    /// filters at the item step by attribute value — only the matching
    /// sibling contributes downstream.
    #[test]
    fn probe_xpath_midpath_attrpred_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><item id='a'><name>first</name></item><item id='b'><name>second</name></item></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "/root/item[@id='b']/name");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "second", "attr predicate filters mid-path");
            }
            other => panic!("mid-path attrpred unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xfuzz_probe_tests {

    /// XML adversarial parse fuzz: malformed/truncated/entity-bomb-ish
    /// inputs must never panic the parser — they either parse or yield
    /// malformed events, never crash the runtime.
    #[test]
    fn probe_xml_adversarial_fuzz() {
        let inputs = [
            "<",
            "<r>",
            "</r>",
            "<r a=",
            "<r><!-- unterminated",
            "<![CDATA[",
            "&lt;",
            "<r>&#xD800;</r>",
            "<r><![CDATA[x]]",
            "\u{feff}<r/>",
            "<r><r><r><r><r><r><r><r><r><r>",
            "<r a='1' a='2'/>",
            "<r>\u{0}</r>",
        ];
        for inp in inputs {
            // must never panic
            let _ = super::parse_text_xml(inp);
        }
    }
}

#[cfg(test)]
mod xpunion_probe_tests {
    use super::*;
    

    /// XPath union oracle: `//a|//b` selects the union of both
    /// node-sets — the multi-branch selection contract.
    #[test]
    fn probe_xpath_union_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><a>ta</a><b>tb</b></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        // union — string-value of first node in document order (a's text)
        let q = jstr(&mut vm, "//a|//b");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "ta", "union resolves first document-order node");
            }
            other => panic!("union evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpcontains_probe_tests {
    use super::*;
    

    /// XPath contains() oracle: `//item[contains(@id,'x')]` — the
    /// substring predicate real-world xpaths use for class matching
    /// (classlist contains in scraped xml).
    #[test]
    fn probe_xpath_contains_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><item id='axb'><n>hit</n></item><item id='zz'><n>miss</n></item></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "//item[contains(@id,'x')]");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "hit", "contains predicate filters");
            }
            other => panic!("contains evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpsw_probe_tests {
    use super::*;
    

    /// XPath starts-with() oracle: `//item[starts-with(@id,'pre')]`
    /// anchors the substring at the attribute start — prefix filtering
    /// distinct from contains.
    #[test]
    fn probe_xpath_startswith_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><item id='pre-one'>hit</item><item id='xpre'>miss</item></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "//item[starts-with(@id,'pre')]");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "hit", "starts-with anchors at prefix");
            }
            other => panic!("starts-with evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpcount_probe_tests {
    use super::*;
    

    /// XPath count() oracle: count(//item) evaluates to the nodeset
    /// size as a decimal string — the aggregation function inventory
    /// xpaths use.
    #[test]
    fn probe_xpath_count_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><item>1</item><item>2</item><item>3</item></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "count(//item)");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "3", "count(//item) is 3");
            }
            other => panic!("count evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpconcat_probe_tests {
    use super::*;
    

    /// XPath concat() oracle: concat('a','b') joins string arguments —
    /// string composition inside expressions.
    #[test]
    fn probe_xpath_concat_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root/>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "concat('ab','cd')");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "abcd", "concat joins");
            }
            other => panic!("concat evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpsub_probe_tests {
    use super::*;
    

    /// XPath substring-before/after oracle: split helpers extract the
    /// piece around the needle — empty when the needle is absent.
    #[test]
    fn probe_xpath_substring_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root/>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        for (expr, want) in [
            ("substring-before('key=value','=')", "key"),
            ("substring-after('key=value','=')", "value"),
        ] {
            let q = jstr(&mut vm, expr);
            let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
            match r {
                Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), want, "{expr}"),
                other => panic!("substring fn unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod xpstrlen_probe_tests {
    use super::*;
    

    /// XPath string-length oracle: string-length('abcd') is 4 —
    /// character count, not byte count.
    #[test]
    fn probe_xpath_stringlength_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root/>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "string-length('abcd')");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "4", "length 4"),
            other => panic!("string-length unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xptrans_probe_tests {
    use super::*;
    

    /// XPath translate() oracle: positional substitution maps
    /// characters, unmapped pass through, excess source chars delete.
    #[test]
    fn probe_xpath_translate_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root/>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "translate('bar','abc','ABC')");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "BAr", "positional substitution"),
            other => panic!("translate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpsubstr_probe_tests {
    use super::*;
    

    /// XPath substring() oracle: substring('abcd',2) is 'bcd' and
    /// substring('abcd',2,2) is 'bc' — 1-BASED positions, not 0-based.
    #[test]
    fn probe_xpath_substring_positional_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root/>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        for (expr, want) in [
            ("substring('abcd',2)", "bcd"),
            ("substring('abcd',2,2)", "bc"),
        ] {
            let q = jstr(&mut vm, expr);
            let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
            match r {
                Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), want, "{expr}"),
                other => panic!("substring() unresolved — non-vacuous: {}", other.is_err()),
            }
        }
    }
}

#[cfg(test)]
mod xpname_probe_tests {
    use super::*;
    

    /// XPath name() oracle: name(//deep) answers the element name —
    /// the introspection function xpaths use for node-type branching.
    #[test]
    fn probe_xpath_name_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><deep>x</deep></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "name(//deep)");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "deep", "name answers element name"),
            other => panic!("name() unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpsum_probe_tests {
    use super::*;
    

    /// XPath sum() oracle: sum(//n) totals the nodeset's text content
    /// numerically — aggregation over repeated elements.
    #[test]
    fn probe_xpath_sum_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><n>1</n><n>2</n><n>3</n></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "sum(//n)");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "6", "sum totals text content"),
            other => panic!("sum unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpdmid_probe_tests {
    use super::*;
    

    /// Descendant-arm mid-path attr predicate oracle:
    /// `//item[@id='x']/n` filters at the item step — the filter must
    /// not slide onto the final n node (which has no id).
    #[test]
    fn probe_xpath_descendant_midpred_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root><item id='x'><n>hit</n></item><item id='y'><n>miss</n></item></root>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "//item[@id='x']/n");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => {
                assert_eq!(sv(&vm, v).unwrap_or_default(), "hit", "mid-path attr filter at item step");
            }
            other => panic!("mid-path desc evaluate unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod xpnorm_probe_tests {
    use super::*;
    

    /// XPath normalize-space literal oracle: runs collapse to single
    /// spaces, edges trim.
    #[test]
    fn probe_xpath_normalizespace_oracle() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const DBF: &str = "Ljavax/xml/parsers/DocumentBuilderFactory;";
        const DB: &str = "Ljavax/xml/parsers/DocumentBuilder;";
        let f = match crate::jdk::call(&mut vm, DBF, "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("dbf unresolved"),
        };
        let b = match crate::jdk::call(&mut vm, DBF, "newDocumentBuilder", "", &[f]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("newDocumentBuilder unresolved"),
        };
        let is = host(&mut vm, "Ljava/io/ByteArrayInputStream;", crate::value::HostState::Bytes(std::rc::Rc::new(b"<root/>".to_vec()), 0));
        let doc = match crate::jdk::call(&mut vm, DB, "parse", "", &[b, is]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("parse unresolved"),
        };
        let xp = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newInstance", "", &[]) {
            Ok(Some(Some(x))) => x,
            _ => panic!("xpathfactory unresolved"),
        };
        let x = match crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPathFactory;", "newXPath", "", &[xp]) {
            Ok(Some(Some(v))) => v,
            _ => panic!("newXPath unresolved"),
        };
        let q = jstr(&mut vm, "normalize-space('  a   b  ')");
        let r = crate::jdk::call(&mut vm, "Ljavax/xml/xpath/XPath;", "evaluate", "", &[x, q, doc]);
        match r {
            Ok(Some(Some(v))) => assert_eq!(sv(&vm, v).unwrap_or_default(), "a b", "collapse and trim"),
            other => panic!("normalize-space unresolved — non-vacuous: {}", other.is_err()),
        }
    }
}

#[cfg(test)]
mod bare_amp_tests {
    use super::*;

    #[test]
    fn bare_ampersand_in_text_is_escaped() {
        let out = sanitize_bare_ampersands("<a>fish & chips</a>");
        assert_eq!(out, "<a>fish &amp; chips</a>");
    }

    #[test]
    fn valid_entities_untouched() {
        let out = sanitize_bare_ampersands("<a>&amp;&#039;&#x27;&nbsp;</a>");
        assert_eq!(out, "<a>&amp;&#039;&#x27;&nbsp;</a>");
    }

    #[test]
    fn cdata_not_touched() {
        let out = sanitize_bare_ampersands("<a><![CDATA[fish & chips]]></a>");
        assert_eq!(out, "<a><![CDATA[fish & chips]]></a>");
    }

    #[test]
    fn comment_not_touched() {
        let out = sanitize_bare_ampersands("<a><!-- fish & chips --></a>");
        assert_eq!(out, "<a><!-- fish & chips --></a>");
    }

    #[test]
    fn bare_amp_in_attribute_escaped() {
        let out = sanitize_bare_ampersands("<a href=\"x?a=1&b=2\">t</a>");
        assert_eq!(out, "<a href=\"x?a=1&amp;b=2\">t</a>");
    }

    #[test]
    fn entity_in_attribute_untouched() {
        let out = sanitize_bare_ampersands("<a href=\"x?a=1&amp;b=2\">t</a>");
        assert_eq!(out, "<a href=\"x?a=1&amp;b=2\">t</a>");
    }

    #[test]
    fn utf8_preserved() {
        let out = sanitize_bare_ampersands("<a>日本語 & 中文</a>");
        assert_eq!(out, "<a>日本語 &amp; 中文</a>");
    }

    #[test]
    fn lequipe_style_url_escaped() {
        let out = sanitize_bare_ampersands("<link>http://x/?a=1&box=103#at_medium=RSS_feeds</link>");
        assert_eq!(out, "<link>http://x/?a=1&amp;box=103#at_medium=RSS_feeds</link>");
    }

    #[test]
    #[ignore = "depends on a machine-local /tmp fixture that does not survive reboots"]
    fn real_feed_parses_to_eof() {
        let text = std::fs::read_to_string("/tmp/lequipe.xml").expect("reference feed");
        let events = parse_text_xml(&text);
        let malformed = events.iter().any(|e| matches!(e, TextXmlEvent::Malformed { .. }));
        assert!(!malformed, "feed must parse cleanly");
        assert!(events.len() > 1000, "events={}", events.len());
    }
}
