//! okhttp3 `RealCall.getResponseWithInterceptorChain$okhttp`
//! interception — real HTTP(S) over the host's TLS stack
//! (ureq/rustls). Every call path (`Call.execute`, the dispatcher's
//! `AsyncCall.run`, and helpers like coil's `await`) funnels through
//! that one method, so intercepting it covers them all and the app's
//! own code delivers callbacks — no done-runnables needed. The method
//! parks the runnable while a host thread performs the request; on
//! re-run the finished response is synthesized through the app's own
//! `Response.Builder`, `Headers.of` and `ResponseBody.create` —
//! downstream guest code sees ordinary okhttp objects.

use hashbrown::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::*;
use crate::value::{Obj, V};
use crate::{errd, InvokeKind, E, GIdx, GX_NONE};
use ovelo_error::Result;

/// Ticket pseudo field — set on the RealCall while a fetch is in
/// flight so a re-run finds the request instead of starting another.
const P_HTTP: u64 = 0xFFFD_FF63;

struct HttpSpec {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

pub(crate) struct HttpResp {
    pub(crate) code: u16,
    pub(crate) message: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntityEncoding {
    Unencoded,
    Gzip,
    Unsupported,
}

pub(crate) fn entity_encoding<'a>(values: impl IntoIterator<Item = &'a str>) -> EntityEncoding {
    let mut tokens = values
        .into_iter()
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|token| !token.is_empty());
    let Some(first) = tokens.next() else {
        return EntityEncoding::Unencoded;
    };
    if tokens.next().is_some() {
        return EntityEncoding::Unsupported;
    }
    if first.eq_ignore_ascii_case("gzip") {
        EntityEncoding::Gzip
    } else if first.eq_ignore_ascii_case("identity") {
        EntityEncoding::Unencoded
    } else {
        EntityEncoding::Unsupported
    }
}

struct HttpSlot {
    started: Instant,
    result: Option<std::result::Result<HttpResp, String>>,
}

static HTTP_NEXT: AtomicU64 = AtomicU64::new(1);
static HTTP_SLOTS: OnceLock<Mutex<HashMap<u64, HttpSlot>>> = OnceLock::new();

fn slots() -> &'static Mutex<HashMap<u64, HttpSlot>> {
    HTTP_SLOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .new_agent()
    })
}

pub(crate) fn blocking_get(url: &str) -> std::result::Result<(u16, Vec<u8>), String> {
    let r = blocking_get_full(url)?;
    Ok((r.code, r.body))
}

pub(crate) fn blocking_get_full(url: &str) -> std::result::Result<HttpResp, String> {
    do_fetch(HttpSpec {
        method: "GET".into(),
        url: url.into(),
        headers: vec![("Accept".into(), "*/*".into())],
        body: vec![],
    })
}

/// Full-method request for `HttpURLConnection` — arbitrary verb,
/// request properties and an optional body.
pub(crate) fn blocking_request(
    method: &str,
    url: &str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
) -> std::result::Result<HttpResp, String> {
    do_fetch(HttpSpec {
        method: method.into(),
        url: url.into(),
        headers,
        body,
    })
}

fn do_fetch(spec: HttpSpec) -> std::result::Result<HttpResp, String> {
    let a = agent();
    // Build through `http::Request` so arbitrary methods (DELETE with a
    // body, PROPFIND, ...) keep their verb — the per-method Agent
    // helpers silently remap anything unlisted to GET.
    let mut req = ureq::http::Request::builder()
        .method(spec.method.as_str())
        .uri(spec.url.as_str());
    let has_accept_encoding = spec
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("accept-encoding"));
    let has_range = spec
        .headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("range"));
    for (k, v) in &spec.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if !has_accept_encoding && !has_range {
        // OkHttp's transport transparently asks for gzip when the
        // caller did not choose an encoding, but never for range
        // requests whose byte offsets belong to the representation the
        // server selects. ureq can do the same only by enabling its
        // gzip feature, but that implementation also strips
        // Content-Encoding/Content-Length before callers can preserve
        // them on bodyless HEAD/304 responses, so decoding is owned
        // explicitly below.
        req = req.header("Accept-Encoding", "gzip");
    }
    let mut resp =
        if spec.body.is_empty() && !matches!(spec.method.as_str(), "POST" | "PUT" | "PATCH") {
            let req = req
                .body(ureq::SendBody::none())
                .map_err(|e| e.to_string())?;
            a.run(req).map_err(|e| e.to_string())?
        } else {
            // An empty body vec still forces Content-Length: 0 — the write
            // methods expect it.
            let req = req.body(spec.body.clone()).map_err(|e| e.to_string())?;
            a.run(req).map_err(|e| e.to_string())?
        };
    let code = resp.status().as_u16();
    let message = resp
        .status()
        .canonical_reason()
        .unwrap_or_default()
        .to_string();
    let mut headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                v.to_str().unwrap_or_default().to_string(),
            )
        })
        .collect();
    // Apps routinely download multi-megabyte indexes and media, and
    // asset bundles legitimately clear a quarter gigabyte (unjumbleapp's
    // pictures.tar.gz is 557MB). Keep a generous explicit cap; the
    // honest ceiling is a full in-memory buffer — streaming bodies into
    // guest streams is the architectural answer, until then the cap is
    // memory we can afford on desktop.
    //
    // HEAD/1xx/204/304 responses have no body by definition even when
    // their entity headers describe the body an equivalent GET would
    // carry. Those headers must survive untouched for guests such as
    // F-Droid that inspect ETag/Content-Length through HEAD. Only
    // entity responses are gzip-decoded, at which point the wire
    // compression and compressed framing headers no longer describe the
    // body and are hidden just as OkHttp's transparent-gzip layer hides
    // them.
    let response_has_body =
        spec.method != "HEAD" && !(100..200).contains(&code) && code != 204 && code != 304;
    let wire_body = if response_has_body {
        resp.body_mut()
            .with_config()
            .limit(1024 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| e.to_string())?
    } else {
        Vec::new()
    };
    let encoding = entity_encoding(
        headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
            .map(|(_, v)| v.as_str()),
    );
    let gzip_encoded =
        response_has_body && !has_accept_encoding && !has_range && encoding == EntityEncoding::Gzip;
    let body = if gzip_encoded {
        use std::io::Read;

        const BODY_LIMIT: u64 = 1024 * 1024 * 1024;
        let mut decoded = Vec::new();
        let mut decoder =
            flate2::read::MultiGzDecoder::new(wire_body.as_slice()).take(BODY_LIMIT + 1);
        decoder
            .read_to_end(&mut decoded)
            .map_err(|e| format!("gzip decompression failed: {e}"))?;
        if decoded.len() as u64 > BODY_LIMIT {
            return Err("body exceeds 1073741824 byte limit".into());
        }
        headers.retain(|(k, _)| {
            !k.eq_ignore_ascii_case("content-encoding") && !k.eq_ignore_ascii_case("content-length")
        });
        decoded
    } else {
        wire_body
    };
    Ok(HttpResp {
        code,
        message,
        headers,
        body,
    })
}

fn spawn_fetch(spec: HttpSpec) -> u64 {
    let ticket = HTTP_NEXT.fetch_add(1, Ordering::Relaxed);
    slots().lock().unwrap().insert(
        ticket,
        HttpSlot {
            started: Instant::now(),
            result: None,
        },
    );
    std::thread::spawn(move || {
        let r = do_fetch(spec);
        if httpdbg() {
            match &r {
                Ok(resp) => eprintln!(
                    "[http] done ticket={ticket} code={} bytes={}",
                    resp.code,
                    resp.body.len()
                ),
                Err(e) => eprintln!("[http] done ticket={ticket} err={e}"),
            }
        }
        if let Some(s) = slots().lock().unwrap().get_mut(&ticket) {
            s.result = Some(r);
        }
    });
    ticket
}

/// Finished result for `ticket` — `None` while in flight, `Err` past
/// the 60s cap even if the fetch thread is still blocked.
fn take_result(ticket: u64) -> Option<std::result::Result<HttpResp, String>> {
    let mut m = slots().lock().unwrap();
    match m.get(&ticket) {
        Some(s) if s.result.is_some() => m.remove(&ticket).and_then(|s| s.result),
        Some(s) if s.started.elapsed() > Duration::from_secs(60) => {
            m.remove(&ticket);
            Some(Err("request timeout".into()))
        }
        _ => None,
    }
}

/// Wait for the host-side fetch to land. `Call.execute()` is
/// synchronous in OkHttp — block in place so the caller's continuation
/// runs exactly once. Parking-and-re-running the runnable replays its
/// already-completed side effects (e.g. rxjava `onSubscribe` →
/// `DisposableHelper.setOnce` fails on the second pass with
/// `ProtocolViolationException`). The fetch itself runs on a host
/// thread, so blocking the scheduler here only delays peer runnables
/// for the request's duration — the same stall a real blocking
/// `execute` imposes on its thread.
fn b64(bytes: &[u8], urlsafe: bool, pad: bool) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = ((c[0] as u32) << 16)
            | ((*c.get(1).unwrap_or(&0) as u32) << 8)
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i > c.len() {
                if pad {
                    out.push('=');
                }
            } else {
                let mut ch = A[((n >> (18 - 6 * i)) & 63) as usize] as char;
                if urlsafe {
                    ch = match ch {
                        '+' => '-',
                        '/' => '_',
                        c => c,
                    };
                }
                out.push(ch);
            }
        }
    }
    out
}

fn blocking_fetch(spec: HttpSpec) -> Option<HttpResp> {
    blocking_fetch_for(spec, 30_000)
}

fn blocking_fetch_for(spec: HttpSpec, timeout_ms: i64) -> Option<HttpResp> {
    let ticket = spawn_fetch(spec);
    let deadline = now_ms() + timeout_ms;
    loop {
        if let Some(r) = take_result(ticket) {
            return r.ok();
        }
        if now_ms() > deadline {
            slots().lock().unwrap().remove(&ticket);
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn park_or_block(vm: &mut Vm, call_h: u32, ticket: u64) -> Result<Option<V>> {
    let deadline = now_ms() + 30_000;
    loop {
        if let Some(r) = take_result(ticket) {
            if httpdbg() {
                eprintln!("[http] delivered ticket={ticket}");
            }
            let req = request_of(vm, call_h).unwrap_or(0);
            return match r {
                Ok(resp) => build_response(vm, req, resp).map(|h| Some(V::Ref(h))),
                Err(e) => Ok(Some(V::Ref(fake_failure(vm, req, &e)?))),
            };
        }
        if now_ms() > deadline {
            if httpdbg() {
                eprintln!("[http] deadline ticket={ticket}");
            }
            // Drop the slot too — `take_result` is never called for this
            // ticket again, so the entry would sit in the map forever.
            slots().lock().unwrap().remove(&ticket);
            let req = request_of(vm, call_h).unwrap_or(0);
            return Ok(Some(V::Ref(fake_failure(vm, req, "timeout")?)));
        }
        // Suspend the worker coroutine instead of hard-sleeping the host
        // thread: a plain sleep inside the invoke holds the VM mutex for
        // the entire fetch duration, starving the scheduler that must run
        // the very continuations the response will resume (the K-9
        // autodiscovery stall family, cont.892). Same pattern as
        // socket_read_paced — fall back to a real sleep only when the
        // caller is not a coroutine-hosted worker.
        let due = (now_ms().saturating_add(20)).max(0) as u64;
        if !crate::jdk::suspend_worker_until(vm, due) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Read the `Request` out of a RealCall — `Call.request()` first, the
/// `originalRequest` field as the fallback for okhttp versions that
/// keep it under a different accessor name.
fn request_of(vm: &mut Vm, call_h: u32) -> Result<u32> {
    if let Ok(Some(V::Ref(h))) = vm.call_virtual(call_h, "request", &[]) {
        if h != 0 {
            return Ok(h);
        }
    }
    let ci = vm.heap.class_of(call_h).unwrap_or(GX_NONE);
    if let Some(f) = vm.find_field_by_name(ci, "originalRequest", false, None) {
        if let Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) =
            vm.heap.get(call_h)
        {
            if let Some(V::Ref(h)) = fields.get(&f) {
                if *h != 0 {
                    return Ok(*h);
                }
            }
        }
    }
    if let Some(f) = vm.find_field_by_type(
        &vm.type_desc_of(ci).unwrap_or_default(),
        "Lokhttp3/Request;",
        false,
    ) {
        if let Some(V::Ref(h)) = vm.get_object_field_gidx(call_h, f) {
            if h != 0 {
                return Ok(h);
            }
        }
    }
    if httpdbg() {
        let cls = vm.type_desc_of(ci).unwrap_or_else(|_| "?".into());
        let f = vm.find_field_by_name(ci, "originalRequest", false, None);
        let shape = match vm.heap.get(call_h) {
            Some(Obj::Instance { .. }) => "instance",
            Some(Obj::Host { .. }) => "host",
            _ => "other",
        };
        eprintln!("[http] no_request h={call_h} class={cls} shape={shape} field={f:?}");
    }
    Err(errd("dexrt.http.no_request", "".into()))
}

/// Read an instance field by name (OkHttp 5 exposes `url`/`method`/
/// `headers`/`body` as public fields instead of getters).
fn field_v(vm: &Vm, h: u32, name: &str, want: Option<&str>) -> Option<V> {
    let ci = vm.heap.class_of(h)?;
    let f = vm.find_field_by_name(ci, name, false, want)?;
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.get(&f).copied()
        }
        _ => None,
    }
}

/// R8 renames the fields of even unrepacked library classes while keeping
/// their types and class-data declaration order. Use a typed lookup only for
/// fields whose type is unique on that object (Request.url/method/headers,
/// RealCall.originalRequest, Headers.namesAndValues in practice).
fn typed_field_v(vm: &Vm, h: u32, type_desc: &str) -> Option<V> {
    let ci = vm.heap.class_of(h)?;
    let owner = vm.type_desc_of(ci).ok()?;
    let f = vm.find_field_by_type(&owner, type_desc, false)?;
    vm.get_object_field_gidx(h, f)
}

fn set_typed_field(vm: &mut Vm, h: u32, type_desc: &str, ordinal: usize, v: V) -> bool {
    let Some(ci) = vm.heap.class_of(h) else {
        return false;
    };
    let Ok(owner) = vm.type_desc_of(ci) else {
        return false;
    };
    let Some(f) = vm
        .find_fields_by_type(&owner, type_desc, false)
        .get(ordinal)
        .copied()
    else {
        return false;
    };
    let f = vm.canon_field(f);
    vm.write_instance_field(h, f, v)
}

/// OkHttp 4 (`request.url()`) or OkHttp 5 (`request.url` field) —
/// try the getter first, then the field.
fn member_ref(vm: &mut Vm, h: u32, name: &str, want: Option<&str>) -> Option<u32> {
    match vm.call_virtual(h, name, &[]) {
        Ok(Some(V::Ref(r))) if r != 0 => Some(r),
        _ => match field_v(vm, h, name, want) {
            Some(V::Ref(r)) if r != 0 => Some(r),
            _ => None,
        },
    }
}

fn member_str(vm: &mut Vm, h: u32, name: &str) -> Option<String> {
    match vm.call_virtual(h, name, &[]) {
        Ok(Some(v)) => sv(vm, v),
        _ => field_v(vm, h, name, Some("Ljava/lang/String;")).and_then(|v| sv(vm, v)),
    }
}

fn request_spec(vm: &mut Vm, call_h: u32) -> Result<HttpSpec> {
    let req = request_of(vm, call_h)?;
    let url =
        match member_ref(vm, req, "url", Some("Lokhttp3/HttpUrl;")).or_else(|| match typed_field_v(
            vm,
            req,
            "Lokhttp3/HttpUrl;",
        ) {
            Some(V::Ref(h)) if h != 0 => Some(h),
            _ => None,
        }) {
            Some(h) => {
                // HttpUrl.toString() just returns its `url` String field —
                // read it directly so a busted toString path can't lose the
                // value.
                field_v(vm, h, "url", Some("Ljava/lang/String;"))
                    .and_then(|v| sv(vm, v))
                    .or_else(|| member_str(vm, h, "toString"))
                    .unwrap_or_default()
            }
            None => String::new(),
        };
    let method = member_str(vm, req, "method")
        .or_else(|| typed_field_v(vm, req, "Ljava/lang/String;").and_then(|v| sv(vm, v)))
        .unwrap_or_else(|| "GET".into());
    let mut headers = Vec::new();
    if let Some(hh) = member_ref(vm, req, "headers", Some("Lokhttp3/Headers;")).or_else(|| {
        match typed_field_v(vm, req, "Lokhttp3/Headers;") {
            Some(V::Ref(h)) if h != 0 => Some(h),
            _ => None,
        }
    }) {
        // OkHttp 5: flat `namesAndValues` String[] field, name/value pairs.
        // OkHttp 4: `size()`/`name(i)`/`value(i)` methods.
        let pairs = match field_v(vm, hh, "namesAndValues", Some("[Ljava/lang/String;"))
            .or_else(|| typed_field_v(vm, hh, "[Ljava/lang/String;"))
        {
            Some(V::Ref(arr)) => match vm.heap.get(arr) {
                Some(Obj::Array { data, .. }) => data
                    .iter()
                    .map(|v| sv(vm, *v).unwrap_or_default())
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        if !pairs.is_empty() {
            for w in pairs.chunks(2) {
                let k = &w[0];
                let v = w.get(1).map(|s| s.as_str()).unwrap_or_default();
                if !k.eq_ignore_ascii_case("content-length") && !k.is_empty() {
                    headers.push((k.clone(), v.to_string()));
                }
            }
        } else {
            let n = match vm.call_virtual(hh, "size", &[])? {
                Some(V::I32(n)) => n.max(0) as usize,
                _ => 0,
            };
            for i in 0..n {
                let k = vm
                    .call_virtual(hh, "name", &[V::I32(i as i32)])?
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default();
                let v = vm
                    .call_virtual(hh, "value", &[V::I32(i as i32)])?
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default();
                // The host stack sets these itself — passing them
                // through would double-send framing headers.
                if !k.eq_ignore_ascii_case("content-length") && !k.is_empty() {
                    headers.push((k, v));
                }
            }
        }
    }
    // POST/PUT/PATCH body: run `body.writeTo(buffer)` against the
    // app's own okio.Buffer, then read the bytes back out.
    let mut body = Vec::new();
    if let Some(bh) = member_ref(vm, req, "body", None).or_else(|| {
        match typed_field_v(vm, req, "Lokhttp3/RequestBody;") {
            Some(V::Ref(h)) if h != 0 => Some(h),
            _ => None,
        }
    }) {
        // `contentType()` returns a MediaType — read its `mediaType`
        // field, or stringify when the field layout differs.
        if let Ok(Some(V::Ref(mh))) = vm.call_virtual(bh, "contentType", &[]) {
            let ct = member_str(vm, mh, "mediaType").or_else(|| {
                vm.call_virtual(mh, "toString", &[])
                    .ok()
                    .flatten()
                    .and_then(|v| sv(vm, v))
            });
            // OkHttp keeps an explicit Content-Type header over the
            // body's own media type — don't append a second one.
            if let Some(ct) = ct {
                if !headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                {
                    headers.push(("Content-Type".into(), ct));
                }
            }
        }
        if let Ok(buf) = vm.instantiate("Lokio/Buffer;") {
            // OkHttp 5's `toRequestBody` bodies take a `RealBufferedSink`
            // and write into its `bufferField` — a bare `Buffer` leaves
            // that field null. Wrap ours; the ctor accepts any `Sink`.
            let sink = vm
                .instantiate_with("Lokio/RealBufferedSink;", &[V::Ref(buf)])
                .unwrap_or(buf);
            let w = vm.call_virtual(bh, "writeTo", &[V::Ref(sink)]);
            if httpdbg() {
                eprintln!("[http] writeTo buf={buf} sink={sink} ok={:?}", w.is_ok());
            }
            // A failed writeTo must fail the request — sending the empty
            // body silently corrupts every mutating call.
            w?;
            // `flush()` pushes chunks to our downstream `buf`; the
            // unflushed tail stays in the sink's `bufferField`. The
            // flushed bytes come first, so drain buf then bufferField.
            let drain = member_ref(vm, sink, "bufferField", None).unwrap_or(buf);
            body = drain_buffer(vm, buf);
            body.extend(drain_buffer(vm, drain));
        }
    }
    Ok(HttpSpec {
        method,
        url,
        headers,
        body,
    })
}

/// Read all bytes out of an okio `Buffer` — this okio only exposes
/// `readByteArray(long)`, so pull the size field ourselves.
fn drain_buffer(vm: &mut Vm, h: u32) -> Vec<u8> {
    let n = match field_v(vm, h, "size", Some("J")) {
        Some(v) => i64v(v),
        _ => match vm.call_virtual(h, "size", &[]) {
            Ok(Some(v)) => i64v(v),
            _ => 0,
        },
    };
    if n <= 0 {
        return Vec::new();
    }
    match vm.call_virtual_sig(h, "readByteArray", &["J"], &[V::I64(n)]) {
        Ok(Some(V::Ref(arr))) => match vm.heap.get(arr) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| i64v(*v) as u8).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Invoke a static by exact parameter list (`name` is shared across
/// overloads — `Headers.of(Map)` vs `of(String...)`).
fn static_sig(
    vm: &mut Vm,
    owner: &str,
    name: &str,
    params: &[&str],
    args: Vec<V>,
) -> Result<Option<V>> {
    let ci = vm.type_index_of(owner).unwrap_or(GX_NONE);
    let Some(midx) = vm.find_method_on_chain_sig(ci, name, params)? else {
        return Ok(None);
    };
    match vm.invoke_pub(midx, args, InvokeKind::Static) {
        Ok(v) => Ok(v),
        Err(E::Vm(e)) => Err(e),
        Err(E::Throw(t)) => {
            let d = vm.describe_throw(t);
            Err(errd("dexrt.exception.uncaught", d))
        }
    }
}

fn media_type(vm: &mut Vm, content_type: &str) -> Result<V> {
    if content_type.is_empty() {
        return Ok(V::Ref(0));
    }
    let s = jstr(vm, content_type);
    // OkHttp 5 exposes `get`; OkHttp 3/4 exposed `parse` before the
    // companion API was renamed. These are usually companion-object
    // instance methods, though some builds keep static bridges.
    if let Some(V::Ref(companion)) = vm
        .type_index_of("Lokhttp3/MediaType;")
        .and_then(|ci| vm.find_field_by_name(ci, "Companion", true, None))
        .and_then(|f| vm.sget_pub(f))
    {
        for name in ["get", "parse"] {
            if let Some(v) = vm
                .call_virtual_sig(companion, name, &["Ljava/lang/String;"], &[s])
                .ok()
                .flatten()
            {
                if matches!(v, V::Ref(h) if h != 0) {
                    return Ok(v);
                }
            }
        }
    }
    for name in ["get", "parse"] {
        if let Some(v) = static_sig(
            vm,
            "Lokhttp3/MediaType;",
            name,
            &["Ljava/lang/String;"],
            vec![s],
        )
        .ok()
        .flatten()
        {
            if matches!(v, V::Ref(h) if h != 0) {
                return Ok(v);
            }
        }
    }
    Ok(V::Ref(0))
}

/// `ResponseBody.create(MediaType?, byte[])` — the `@JvmStatic`
/// deprecated companion facade okhttp keeps for Java callers. OkHttp 5's
/// R8 build drops it; fall back to `RealResponseBody(String, long,
/// RealBufferedSource)` over a byte-backed `okio.Buffer`.
fn response_body(vm: &mut Vm, content_type: &str, bytes: Vec<u8>) -> Result<u32> {
    let len = bytes.len();
    if crate::hotflags().httpdbg && len > 1000 {
        // FNV-1a — enough to tell same-input from varied-input across runs
        let mut h: u64 = 0xcbf29ce484222325;
        for b in &bytes {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        eprintln!("[httpdbg] body len={} fnv={:016x} ct={}", len, h, content_type);
    }
    let mt = media_type(vm, content_type)?;
    let bytes = std::rc::Rc::new(bytes);

    // Build the body over `Okio.source(InputStream)`. The stream keeps
    // the wire bytes in one compact host buffer; okio then copies only
    // the small chunks the app asks for. Materializing the whole body as
    // a VM byte[] costs an order-of-magnitude more memory (V is a tagged
    // value, not a byte) and stalls large index downloads.
    let input = host(
        vm,
        "Ljava/io/ByteArrayInputStream;",
        HostState::Bytes(bytes.clone(), 0),
    );
    let source = static_sig(
        vm,
        "Lokio/Okio;",
        "source",
        &["Ljava/io/InputStream;"],
        vec![input],
    )
    .ok()
    .flatten();
    let buffered = source.and_then(|source| {
        static_sig(
            vm,
            "Lokio/Okio;",
            "buffer",
            &["Lokio/Source;"],
            vec![source],
        )
        .ok()
        .flatten()
    });
    if httpdbg() {
        eprintln!(
            "[http] stream_body buffered={} len={len}",
            buffered.is_some()
        );
    }
    if let Some(buffered) = buffered {
        let companion = vm
            .type_index_of("Lokhttp3/ResponseBody;")
            .and_then(|ci| vm.find_field_by_name(ci, "Companion", true, None))
            .and_then(|f| vm.sget_pub(f));
        if let Some(V::Ref(companion)) = companion {
            let created = vm
                .call_virtual_sig(
                    companion,
                    "create",
                    &["Lokio/BufferedSource;", "Lokhttp3/MediaType;", "J"],
                    &[buffered, mt, V::I64(len as i64)],
                )
                .ok()
                .flatten();
            if let Some(V::Ref(h)) = created {
                return Ok(h);
            }
        }
    }

    // OkHttp 4 keeps a concrete companion body whose source is a plain
    // okio Buffer. It remains the fallback for R8 builds that inline or
    // drop the Okio.source/Okio.buffer facade used above.
    {
        if let Ok(buf) = vm.instantiate("Lokio/Buffer;") {
            let mut wrote = true;
            for chunk in bytes.chunks(8192) {
                let vals: Vec<V> = chunk.iter().map(|b| V::I32(*b as i8 as i32)).collect();
                let arr = arr(vm, "B", vals);
                wrote = vm
                    .call_virtual_sig(buf, "write", &["[B"], &[arr])
                    .ok()
                    .flatten()
                    .is_some();
                if !wrote {
                    break;
                }
            }
            if wrote {
                // The generated companion constructor is not stable
                // across okhttp/R8 versions. Real APKs permute the same
                // three captures into (BufferedSource, MediaType, long),
                // (MediaType, long, Buffer|BufferedSource), (long, Buffer)
                // and (Buffer, long); AntennaPod's `(J, Lokio/Buffer;)`
                // shape left the source field null when the host assumed
                // foxydroid's ordering, so every string()/byteStream()
                // read died in readBomAsCharset. Read the declared proto
                // and place each capture by type instead of guessing a
                // positional layout.
                let body_desc = "Lokhttp3/ResponseBody$Companion$asResponseBody$1;";
                let mut best: Option<(usize, GIdx, Vec<V>)> = None;
                for (midx, params) in vm.ctor_list(body_desc) {
                    let mut args = Vec::with_capacity(params.len());
                    let mut has_len = false;
                    let mut has_source = false;
                    let mut recognized = true;
                    for p in &params {
                        match p.as_str() {
                            "J" => {
                                has_len = true;
                                args.push(V::I64(len as i64));
                            }
                            "Lokio/Buffer;" | "Lokio/BufferedSource;" => {
                                has_source = true;
                                args.push(V::Ref(buf));
                            }
                            "Lokhttp3/MediaType;" => args.push(mt),
                            _ => {
                                recognized = false;
                                break;
                            }
                        }
                    }
                    if recognized && has_len && has_source {
                        let score = params.len();
                        let better = best
                            .as_ref()
                            .is_none_or(|(best_score, _, _)| score > *best_score);
                        if better {
                            best = Some((score, midx, args));
                        }
                    }
                }
                if let Some((_, midx, args)) = best {
                    let body = vm.instantiate_ctor(body_desc, midx, &args)?;
                    if httpdbg() {
                        eprintln!("[http] stream_body direct len={len}");
                    }
                    return Ok(body);
                }
            }
        }
    }

    if httpdbg() {
        eprintln!("[http] stream_body fallback len={len}");
    }
    // Small/older-okhttp fallback: materialize through ResponseBody.create.
    let arr = vm.heap.alloc(Obj::Array {
        elem: "B".into(),
        data: bytes.iter().map(|b| V::I32(*b as i8 as i32)).collect(),
    });
    if let Some(V::Ref(h)) = static_sig(
        vm,
        "Lokhttp3/ResponseBody;",
        "create",
        &["Lokhttp3/MediaType;", "[B"],
        vec![mt, V::Ref(arr)],
    )? {
        return Ok(h);
    }
    if vm
        .type_index_of("Lokhttp3/internal/http/RealResponseBody;")
        .is_none()
    {
        return Ok(0);
    }
    let timeout = vm.instantiate("Lokio/Timeout;")?;
    let input_source =
        vm.instantiate_with("Lokio/InputStreamSource;", &[input, V::Ref(timeout)])?;
    let src = vm.instantiate_with("Lokio/RealBufferedSource;", &[V::Ref(input_source)])?;
    let ct = if content_type.is_empty() {
        V::Ref(0)
    } else {
        jstr(vm, content_type)
    };
    vm.instantiate_with(
        "Lokhttp3/internal/http/RealResponseBody;",
        &[ct, V::I64(len as i64), V::Ref(src)],
    )
}

/// A Response the guest can read `code()`/`message()`/`body()` off,
/// assembled from the wire result through okhttp's own Builder.
fn build_response(vm: &mut Vm, req_h: u32, resp: HttpResp) -> Result<u32> {
    const BLD: &str = "Lokhttp3/Response$Builder;";
    let b = vm.instantiate(BLD)?;
    // Protocol.HTTP_2 enum constant.
    let mut proto = vm
        .type_index_of("Lokhttp3/Protocol;")
        .and_then(|ci| vm.find_field_by_name(ci, "HTTP_2", true, None))
        .and_then(|f| vm.sget_pub(f))
        .unwrap_or(V::Ref(0));
    if matches!(proto, V::Ref(0)) {
        for f in vm.find_fields_by_type("Lokhttp3/Protocol;", "Lokhttp3/Protocol;", true) {
            let Some(V::Ref(ph)) = vm.sget_pub(f) else {
                continue;
            };
            let name = typed_field_v(vm, ph, "Ljava/lang/String;").and_then(|v| sv(vm, v));
            if name.as_deref() == Some("h2") {
                proto = V::Ref(ph);
                break;
            }
        }
    }
    let ct = resp
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let body = response_body(vm, &ct, resp.body)?;

    // OkHttp 5 rewrote Response.Builder as public fields; OkHttp 4
    // keeps setter methods. Pick by probing for the `code` field.
    let field_mode = vm
        .type_index_of(BLD)
        .and_then(|ci| vm.find_field_by_name(ci, "code", false, Some("I")))
        .is_some();
    let obfuscated_fields = typed_field_v(vm, b, "Lokhttp3/Request;").is_some()
        || vm
            .heap
            .class_of(b)
            .and_then(|ci| vm.type_desc_of(ci).ok())
            .map(|owner| {
                !vm.find_fields_by_type(&owner, "Lokhttp3/Request;", false)
                    .is_empty()
            })
            .unwrap_or(false);
    // The obfuscated positional layout applies only when the named-field
    // probe failed: okhttp5's public-field Builder ALSO has Request-typed
    // fields, so probing them alone misfires on every modern unobfuscated
    // okhttp — the obfuscated branch then attached a Headers.Builder whose
    // namesAndValues was never allocated and dex `build()` NPE'd on
    // `ArrayList.toArray` with a null receiver, silently killing every
    // response processing coroutine (K-9 autodiscovery stall, cont.890).
    if obfuscated_fields && !field_mode {
        if req_h != 0 {
            set_typed_field(vm, b, "Lokhttp3/Request;", 0, V::Ref(req_h));
        }
        set_typed_field(vm, b, "Lokhttp3/Protocol;", 0, proto);
        set_typed_field(vm, b, "I", 0, V::I32(resp.code as i32));
        let m = jstr(vm, &resp.message);
        set_typed_field(vm, b, "Ljava/lang/String;", 0, m);
        let hb = vm.instantiate("Lokhttp3/Headers$Builder;")?;
        set_typed_field(vm, b, "Lokhttp3/Headers$Builder;", 0, V::Ref(hb));
        if body != 0 {
            set_typed_field(vm, b, "Lokhttp3/ResponseBody;", 0, V::Ref(body));
        }
        let now = V::I64(now_ms());
        set_typed_field(vm, b, "J", 0, now);
        set_typed_field(vm, b, "J", 1, now);
    } else if field_mode {
        if httpdbg() {
            eprintln!("[httpdbg] build_response field_mode obf={obfuscated_fields}");
        }
        if req_h != 0 {
            vm.set_object_field(b, BLD, "request", V::Ref(req_h));
        }
        vm.set_object_field(b, BLD, "protocol", proto);
        vm.set_object_field(b, BLD, "code", V::I32(resp.code as i32));
        let m = jstr(vm, &resp.message);
        vm.set_object_field(b, BLD, "message", m);
        // `headers` is a Headers.Builder whose `namesAndValues` is a
        // flat ArrayList<String>. The class's only ctors take the list
        // or a dummy byte — instantiate skips a missing `<init>()`, so
        // allocate it and store the populated list directly.
        let hb = vm.instantiate("Lokhttp3/Headers$Builder;")?;
        let flat: Vec<V> = resp
            .headers
            .iter()
            .flat_map(|(k, v)| [jstr(vm, k), jstr(vm, v)])
            .collect();
        let list = host(vm, "Ljava/util/ArrayList;", HostState::List(flat));
        vm.set_object_field(hb, "Lokhttp3/Headers$Builder;", "namesAndValues", list);
        vm.set_object_field(b, BLD, "headers", V::Ref(hb));
        if httpdbg() {
            let rb = vm.get_object_field(hb, "Lokhttp3/Headers$Builder;", "namesAndValues");
            let rb2 = vm.get_object_field(b, BLD, "headers");
            eprintln!("[httpdbg] field_mode writeback nav={:?} hdrs={:?}", rb.is_some(), rb2.is_some());
        }
        if body != 0 {
            vm.set_object_field(b, BLD, "body", V::Ref(body));
        }
        let now = V::I64(now_ms());
        vm.set_object_field(b, BLD, "sentRequestAtMillis", now);
        vm.set_object_field(b, BLD, "receivedResponseAtMillis", now);
    } else {
        if req_h != 0 {
            vm.call_virtual(b, "request", &[V::Ref(req_h)])?;
        }
        vm.call_virtual(b, "protocol", &[proto])?;
        vm.call_virtual(b, "code", &[V::I32(resp.code as i32)])?;
        {
            let m = jstr(vm, &resp.message);
            vm.call_virtual(b, "message", &[m])?;
        }
        // Headers.of(vararg String).
        let flat: Vec<V> = resp
            .headers
            .iter()
            .flat_map(|(k, v)| [jstr(vm, k), jstr(vm, v)])
            .collect();
        let arr = vm.heap.alloc(Obj::Array {
            elem: "Ljava/lang/String;".into(),
            data: flat,
        });
        if let Some(hdrs) = static_sig(
            vm,
            "Lokhttp3/Headers;",
            "of",
            &["[Ljava/lang/String;"],
            vec![V::Ref(arr)],
        )? {
            vm.call_virtual(b, "headers", &[hdrs])?;
        }
        if body != 0 {
            vm.call_virtual(b, "body", &[V::Ref(body)])?;
        }
    }
    if httpdbg() {
        eprintln!("[httpdbg] build_response pre-build field_mode={field_mode} obf={obfuscated_fields}");
    }
    let bres = vm.call_virtual(b, "build", &[]);
    if httpdbg() {
        eprintln!("[httpdbg] build result ok={}", bres.is_ok());
    }
    match bres? {
        Some(V::Ref(h)) => Ok(h),
        _ => Err(errd("dexrt.http.build", "".into())),
    }
}

/// Transport failure inside `execute` — host fns can't raise a guest
/// exception, so answer with a response whose non-2xx code the app's
/// own error path handles (NewPipe checks `isSuccessful`).
fn fake_failure(vm: &mut Vm, req_h: u32, why: &str) -> Result<u32> {
    build_response(
        vm,
        req_h,
        HttpResp {
            code: 599,
            message: format!("Connect error: {why}"),
            headers: Vec::new(),
            body: Vec::new(),
        },
    )
}

fn httpdbg() -> bool {
    static V: OnceLock<bool> = OnceLock::new();
    *V.get_or_init(|| crate::dbg_flag("OVELO_HTTPDBG"))
}

fn do_execute(vm: &mut Vm, call_h: u32) -> Result<Option<V>> {
    if httpdbg() {
        eprintln!("[http] execute h={call_h}");
    }
    match pseudo_get(vm, call_h, P_HTTP) {
        Some(V::I64(ticket)) => match take_result(ticket as u64) {
            None => park_or_block(vm, call_h, ticket as u64),
            Some(Ok(resp)) => {
                pseudo_set(vm, call_h, P_HTTP, V::I32(0));
                let req = request_of(vm, call_h).unwrap_or(0);
                build_response(vm, req, resp).map(|h| Some(V::Ref(h)))
            }
            Some(Err(e)) => {
                pseudo_set(vm, call_h, P_HTTP, V::I32(0));
                let req = request_of(vm, call_h).unwrap_or(0);
                Ok(Some(V::Ref(fake_failure(vm, req, &e)?)))
            }
        },
        _ => {
            let spec = request_spec(vm, call_h)?;
            if httpdbg() {
                eprintln!("[http] fetch {} {}", spec.method, spec.url);
                for (k, v) in &spec.headers {
                    eprintln!("[http]   {k}: {v}");
                }
                if !spec.body.is_empty() {
                    let n = spec.body.len().min(600);
                    eprintln!(
                        "[http]   body {}B: {}",
                        spec.body.len(),
                        String::from_utf8_lossy(&spec.body[..n])
                    );
                }
            }
            let ticket = spawn_fetch(spec);
            pseudo_set(vm, call_h, P_HTTP, V::I64(ticket as i64));
            park_or_block(vm, call_h, ticket)
        }
    }
}

/// Host-side `coil3.RealImageLoader.enqueue`: coil's own pipeline is a
/// suspend chain (`execute` → `withContext`) whose continuations park
/// on a dispatcher that never resumes under our scheduler. Read the
/// request's `data` URL + `target.view` directly, fetch on the host
/// thread, and let `drain_coil` deliver a `BitmapDrawable` via
/// `setImageDrawable` once the bytes land.
fn coil_enqueue(vm: &mut Vm, a: &[V]) -> Result<Option<V>> {
    let req = match a.get(1) {
        Some(V::Ref(h)) => *h,
        _ => return Ok(Some(V::Ref(0))),
    };
    let url = field_v(vm, req, "data", Some("Ljava/lang/Object;")).and_then(|v| sv(vm, v));
    let target = field_v(vm, req, "target", Some("Lcoil3/target/Target;"));
    let view = match target {
        Some(V::Ref(t)) => field_v(vm, t, "view", Some("Landroid/widget/ImageView;")),
        _ => None,
    };
    let (Some(url), Some(V::Ref(view))) = (url, view) else {
        // Not a simple url→ImageView request (resource, Uri, listener
        // target): fall through to a null Disposable like a cancelled
        // load rather than fetching the wrong thing.
        return Ok(Some(V::Ref(0)));
    };
    if httpdbg() {
        eprintln!("[http] coil fetch {url}");
    }
    let ticket = spawn_fetch(HttpSpec {
        method: "GET".into(),
        url,
        headers: vec![("User-Agent".into(), "NewPipe/0.28".into())],
        body: vec![],
    });
    vm.coil_jobs.push((ticket, view));
    Ok(Some(V::Ref(0)))
}

/// Deliver finished coil fetches — called from `drain_runnables` each
/// pass. A completed ticket's body decodes through `image` (PNG/JPEG/
/// WebP) into a `BitmapDrawable` handed to the view.
pub(crate) fn drain_coil(vm: &mut Vm) {
    let jobs = std::mem::take(&mut vm.coil_jobs);
    if httpdbg() && !jobs.is_empty() {
        eprintln!("[http] coil drain n={}", jobs.len());
    }
    for (ticket, view) in jobs {
        let Some(res) = take_result(ticket) else {
            vm.coil_jobs.push((ticket, view));
            continue;
        };
        let Ok(resp) = res else {
            if httpdbg() {
                eprintln!("[http] coil ticket={ticket} fetch err");
            }
            continue;
        };
        if resp.code != 200 || resp.body.is_empty() {
            if httpdbg() {
                eprintln!(
                    "[http] coil ticket={ticket} code={} bytes={}",
                    resp.code,
                    resp.body.len()
                );
            }
            continue;
        }
        let Ok(img) = image::load_from_memory(&resp.body) else {
            if httpdbg() {
                let enc = resp
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                eprintln!(
                    "[http] coil ticket={ticket} decode fail {}B enc={enc} magic={:?}",
                    resp.body.len(),
                    &resp.body[..resp.body.len().min(12)]
                );
            }
            continue;
        };
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let bmp = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap {
                w,
                h,
                rgba: std::rc::Rc::new(rgba.into_raw()),
            },
        );
        let d = host(
            vm,
            "Landroid/graphics/drawable/BitmapDrawable;",
            HostState::Empty,
        );
        if let V::Ref(dh) = d {
            super::pseudo_set(vm, dh, P_BITMAP_SLOT, V::Ref(bmp));
            let r = vm.call_virtual(view, "setImageDrawable", &[V::Ref(dh)]);
            if httpdbg() {
                eprintln!("[http] coil delivered ticket={ticket} view={view} r={r:?}");
            }
        }
    }
}

/// Download the bytes addressed by an F-Droid `DownloadRequest`,
/// verifying the repository index hash when present.
fn fdroid_download_bytes(vm: &mut Vm, req: u32) -> Result<Option<(Vec<u8>, Option<String>)>> {
    let index_file = member_ref(vm, req, "getIndexFile", None);
    let name = index_file
        .and_then(|idx| member_str(vm, idx, "getName"))
        .unwrap_or_default();
    if name.is_empty() {
        return Ok(None);
    }
    let expected_sha256 = index_file.and_then(|idx| member_str(vm, idx, "getSha256"));
    let mut bases = Vec::new();
    if let Some(mirrors) = member_ref(vm, req, "getMirrors", None) {
        for i in 0..list_len(vm, mirrors).unwrap_or(0).min(8) {
            let mirror = list_get(vm, mirrors, i);
            let candidate = match mirror {
                Some(V::Ref(h)) if h != 0 => member_str(vm, h, "getBaseUrl"),
                _ => None,
            };
            let Some(candidate) = candidate else { continue };
            if !candidate.contains(".onion") {
                bases.push(candidate);
            }
        }
    }
    let using_fallback_mirror = bases.is_empty();
    if using_fallback_mirror {
        bases.push("https://f-droid.org/repo".into());
    }
    bases.sort_by_key(|b| !b.starts_with("https://"));
    bases.dedup();

    let username = member_str(vm, req, "getUsername");
    let password = member_str(vm, req, "getPassword").unwrap_or_default();
    let mut headers = vec![("User-Agent".into(), "F-Droid/2.0".into())];
    if !using_fallback_mirror {
        if let Some(username) = username.filter(|u| !u.is_empty()) {
            let raw = format!("{username}:{password}");
            headers.push((
                "Authorization".into(),
                format!("Basic {}", b64(raw.as_bytes(), false, true)),
            ));
        }
    }

    let mut resp = None;
    for base in bases.iter().take(3) {
        let url = format!(
            "{}/{}",
            base.trim_end_matches('/'),
            name.trim_start_matches('/')
        );
        if httpdbg() {
            eprintln!("[http] fdroid coil fetch {url}");
        }
        let Some(r) = blocking_fetch_for(
            HttpSpec {
                method: "GET".into(),
                url,
                headers: headers.clone(),
                body: vec![],
            },
            600_000,
        ) else {
            continue;
        };
        if r.code != 200 || r.body.is_empty() {
            if httpdbg() {
                eprintln!("[http] fdroid coil code={} bytes={}", r.code, r.body.len());
            }
            continue;
        }
        if let Some(expected) = expected_sha256
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            use sha2::Digest as _;
            let digest = sha2::Sha256::digest(&r.body);
            let hex = digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            let matches = expected.eq_ignore_ascii_case(&hex)
                || expected == b64(&digest, false, true)
                || expected == b64(&digest, true, true)
                || expected == b64(&digest, true, false);
            if !matches {
                if httpdbg() {
                    eprintln!("[http] fdroid coil sha256 mismatch");
                }
                continue;
            }
        }
        resp = Some(r);
        break;
    }
    let Some(resp) = resp else {
        return Ok(None);
    };
    let mime = resp
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.split(';').next().unwrap_or(v).trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(Some((resp.body, mime)))
}

/// Complete F-Droid's APK downloader host-side. The app's Ktor/okio
/// streaming pipeline is much larger than the Coil fetch surface and
/// currently loses response-body state in completion handlers; the
/// request itself is still the same authenticated mirror + index-file
/// contract, so reuse the verified download helper and write the exact
/// output file the guest downloader was given.
fn fdroid_download_file(vm: &mut Vm, a: &[V]) -> Result<Option<V>> {
    let this = match a.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => return Ok(None),
    };
    let req = match typed_field_v(vm, this, "Lorg/fdroid/download/DownloadRequest;") {
        Some(V::Ref(h)) if h != 0 => h,
        _ => return Ok(None),
    };
    let out = match typed_field_v(vm, this, "Ljava/io/File;").or_else(|| {
        vm.find_field_by_type("Lorg/fdroid/download/Downloader;", "Ljava/io/File;", false)
            .and_then(|f| vm.get_object_field_gidx(this, f))
    }) {
        Some(v @ V::Ref(_)) => v,
        _ => return Ok(None),
    };
    let Some(guest_path) = super::io::stream_arg_path(vm, out) else {
        return Ok(None);
    };
    let Some((body, _)) = fdroid_download_bytes(vm, req)? else {
        match vm.throw_builtin("Ljava/io/IOException;", "download failed") {
            E::Throw(t) => {
                vm.host_throw = Some(t);
                return Ok(None);
            }
            E::Vm(e) => return Err(e),
        }
    };
    let path = super::io::fspath(vm, &guest_path);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::fs::write(&path, &body).is_err() {
        match vm.throw_builtin("Ljava/io/IOException;", "download write failed") {
            E::Throw(t) => {
                vm.host_throw = Some(t);
                return Ok(None);
            }
            E::Vm(e) => return Err(e),
        }
    }
    if httpdbg() {
        eprintln!("[http] fdroid apk downloaded {} bytes", body.len());
    }
    Ok(None)
}

/// Fetch an F-Droid `DownloadRequest` icon through the host network
/// stack and answer Coil's fetcher with its own `SourceFetchResult`.
/// The app's Ktor pipeline is a large suspend/IO surface; keeping this
/// bridge at the fetcher boundary preserves Coil's decoder, memory
/// cache, size handling, and Compose handoff while avoiding the Ktor
/// client implementation.
fn fdroid_coil_fetch(vm: &mut Vm, a: &[V]) -> Result<Option<V>> {
    let this = match a.first() {
        Some(V::Ref(h)) => *h,
        _ => return Ok(Some(V::Ref(0))),
    };
    let req = match field_v(
        vm,
        this,
        "downloadRequest",
        Some("Lorg/fdroid/download/DownloadRequest;"),
    ) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => return Ok(Some(V::Ref(0))),
    };
    let Some((body, mime_text)) = fdroid_download_bytes(vm, req)? else {
        return Ok(Some(V::Ref(0)));
    };
    let input = host(
        vm,
        "Ljava/io/ByteArrayInputStream;",
        HostState::Bytes(std::rc::Rc::new(body), 0),
    );
    let Some(source) = static_sig(
        vm,
        "Lokio/Okio;",
        "source",
        &["Ljava/io/InputStream;"],
        vec![input],
    )?
    else {
        return Ok(Some(V::Ref(0)));
    };
    let Some(buffered) = static_sig(
        vm,
        "Lokio/Okio;",
        "buffer",
        &["Lokio/Source;"],
        vec![source],
    )?
    else {
        return Ok(Some(V::Ref(0)));
    };
    let fs = vm
        .type_index_of("Lokio/FileSystem;")
        .and_then(|ci| vm.find_field_by_name(ci, "SYSTEM", true, None))
        .and_then(|f| vm.sget_pub(f))
        .unwrap_or(V::Ref(0));
    let image_source = vm.instantiate_with(
        "Lcoil3/decode/SourceImageSource;",
        &[buffered, fs, V::Ref(0)],
    )?;
    let data_source = vm
        .type_index_of("Lcoil3/decode/DataSource;")
        .and_then(|ci| vm.find_field_by_name(ci, "NETWORK", true, None))
        .and_then(|f| vm.sget_pub(f))
        .unwrap_or(V::Ref(0));
    let mime = mime_text.map(|s| jstr(vm, &s)).unwrap_or(V::Ref(0));
    let out = vm.instantiate_with(
        "Lcoil3/fetch/SourceFetchResult;",
        &[V::Ref(image_source), mime, data_source],
    )?;
    Ok(Some(V::Ref(out)))
}

fn coil_data_source(vm: &mut Vm, name: &str) -> V {
    vm.type_index_of("Lcoil3/decode/DataSource;")
        .and_then(|ci| vm.find_field_by_name(ci, name, true, None))
        .and_then(|f| vm.sget_pub(f))
        .unwrap_or(V::Ref(0))
}

fn coil_success_result(
    vm: &mut Vm,
    req: u32,
    w: u32,
    h: u32,
    rgba: std::rc::Rc<Vec<u8>>,
    source_name: &str,
) -> Result<u32> {
    let bmp = vm.alloc_host(
        "Landroid/graphics/Bitmap;",
        HostState::Bitmap { w, h, rgba },
    );
    let image_obj = vm.instantiate_with("Lcoil3/BitmapImage;", &[V::Ref(bmp), V::I32(0)])?;
    let data_source = coil_data_source(vm, source_name);
    let out = vm.instantiate_with(
        "Lcoil3/request/SuccessResult;",
        &[
            V::Ref(image_obj),
            V::Ref(req),
            data_source,
            V::Ref(0),
            V::Ref(0),
            V::I32(0),
            V::I32(0),
        ],
    )?;
    Ok(out)
}

fn coil_error_result(vm: &mut Vm, req: u32, detail: &str) -> Result<u32> {
    let throwable = vm.heap.alloc(Obj::Throwable {
        descriptor: "Ljava/lang/RuntimeException;".into(),
        detail: detail.into(),
        fields: Default::default(),
    });
    vm.instantiate_with(
        "Lcoil3/request/ErrorResult;",
        &[V::Ref(0), V::Ref(req), V::Ref(throwable)],
    )
}

fn boxed_resource_id(vm: &Vm, h: u32) -> Option<u32> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            desc,
            state: HostState::Slot(v),
            ..
        }) if desc == "Ljava/lang/Integer;" => {
            let id = i32v(*v);
            (id > 0).then_some(id as u32)
        }
        _ => None,
    }
}

/// Host-side Coil `execute` for simple bitmap requests. Coil's own
/// suspend pipeline can strand continuations on a dispatcher; completing
/// the small network/decode pipeline here preserves Compose image loads.
fn coil_execute(vm: &mut Vm, a: &[V]) -> Result<Option<V>> {
    let req = match a.get(1) {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => return Ok(Some(V::Ref(0))),
    };
    let data = field_v(vm, req, "data", Some("Ljava/lang/Object;"));
    if let Some(V::Ref(h)) = data {
        if let Some(res_id) = boxed_resource_id(vm, h) {
            let bitmap =
                super::vector::rctx(vm).and_then(|r| super::vector::drawable_bitmap(r, res_id));
            if let Some((w, hgt, rgba)) = bitmap {
                let out = coil_success_result(vm, req, w, hgt, rgba, "DISK")?;
                return Ok(Some(V::Ref(out)));
            }
            let out = coil_error_result(vm, req, "unsupported image resource")?;
            return Ok(Some(V::Ref(out)));
        }
    }
    let downloaded = match data {
        Some(V::Ref(h)) if h != 0 => {
            if let Some(url) = sv(vm, V::Ref(h)) {
                blocking_fetch(HttpSpec {
                    method: "GET".into(),
                    url,
                    headers: vec![("User-Agent".into(), "F-Droid/2.0".into())],
                    body: vec![],
                })
                .filter(|r| r.code == 200 && !r.body.is_empty())
                .map(|r| (r.body, None))
            } else {
                fdroid_download_bytes(vm, h)?
            }
        }
        _ => None,
    };
    let Some((body, _)) = downloaded else {
        let out = coil_error_result(vm, req, "image download failed")?;
        return Ok(Some(V::Ref(out)));
    };
    let Ok(img) = image::load_from_memory(&body) else {
        let out = coil_error_result(vm, req, "image decode failed")?;
        return Ok(Some(V::Ref(out)));
    };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let out = coil_success_result(vm, req, w, h, std::rc::Rc::new(rgba.into_raw()), "NETWORK")?;
    if httpdbg() {
        eprintln!(
            "[http] coil execute delivered bytes={} out={out}",
            body.len()
        );
    }
    Ok(Some(V::Ref(out)))
}

/// Called from `Vm::add_dex` — intercept the single method every
/// okhttp call path funnels through (`execute`, `enqueue` via
/// `RealCall$AsyncCall.run`, coil's `await`, Rx wrappers).
pub(crate) fn install(vm: &mut Vm) {
    for class in [
        "Lokhttp3/internal/connection/RealCall;",
        "Lokhttp3/RealCall;",
    ] {
        let ok = vm.register_host(
            class,
            "getResponseWithInterceptorChain$okhttp",
            "()Lokhttp3/Response;",
            std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
                let this = match a.first() {
                    Some(V::Ref(h)) => *h,
                    _ => 0,
                };
                do_execute(vm, this)
            })),
        );
        if httpdbg() {
            eprintln!("[http] registered {class} interceptorChain={ok:?}");
        }
    }
    // Compose image loading calls the suspend `execute` entry point;
    // complete simple bitmap requests host-side because the decoder
    // continuation otherwise strands on an IO dispatcher.
    let execute_cb = std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
        coil_execute(vm, a)
    }));
    for sig in [
        "(Lcoil3/request/ImageRequest;ILkotlin/coroutines/Continuation;)Ljava/lang/Object;",
        "(Lcoil3/request/ImageRequest;Lkotlin/coroutines/Continuation;)Ljava/lang/Object;",
        // R8 full-mode rewrites the Continuation interface to its concrete
        // implementation class in method signatures — match that form too.
        "(Lcoil3/request/ImageRequest;ILkotlin/coroutines/jvm/internal/ContinuationImpl;)Ljava/lang/Object;",
        "(Lcoil3/request/ImageRequest;Lkotlin/coroutines/jvm/internal/ContinuationImpl;)Ljava/lang/Object;",
    ] {
        let ok = vm.register_host(
            "Lcoil3/RealImageLoader;",
            "execute",
            sig,
            execute_cb.clone(),
        );
        if httpdbg() {
            eprintln!("[http] registered coil3 execute {sig}={ok:?}");
        }
    }
    // Coil3's suspend pipeline parks on a dispatcher we never resume —
    // the host bridge fetches `request.data` straight to the target's
    // ImageView instead (`drain_coil` delivers).
    let enqueue_cb = std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
        coil_enqueue(vm, a)
    }));
    for sig in [
        "(Lcoil3/request/ImageRequest;)Lcoil3/request/Disposable;",
        // R8 strips the return type to void in bridge/override methods.
        "(Lcoil3/request/ImageRequest;)V",
    ] {
        let ok = vm.register_host(
            "Lcoil3/RealImageLoader;",
            "enqueue",
            sig,
            enqueue_cb.clone(),
        );
        if httpdbg() {
            eprintln!("[http] registered coil3 enqueue {sig}={ok:?}");
        }
    }
    let ok = vm.register_host(
        "Lorg/fdroid/download/coil/DownloadRequestFetcher;",
        "fetch",
        "(Lkotlin/coroutines/Continuation;)Ljava/lang/Object;",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
            fdroid_coil_fetch(vm, a)
        })),
    );
    if httpdbg() {
        eprintln!("[http] registered fdroid coil fetch={ok:?}");
    }
    let ok = vm.register_host(
        "Lorg/fdroid/download/HttpDownloaderV2;",
        "download",
        "()V",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
            fdroid_download_file(vm, a)
        })),
    );
    if httpdbg() {
        eprintln!("[http] registered fdroid apk download={ok:?}");
    }
    // Navigation3 treats a missing z-index as zero when seeding current/target
    // scenes. Preserve that fallback if a transient scene entry is missing.
    {
        let ok = vm.register_host(
            "Landroidx/collection/ObjectFloatMap;",
            "get",
            "(Ljava/lang/Object;)F",
            std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
                let ci = vm
                    .type_index_of("Landroidx/collection/ObjectFloatMap;")
                    .unwrap_or(GX_NONE);
                let midx = vm
                    .find_method_on_chain_sig(ci, "get", &["Ljava/lang/Object;"])?
                    .unwrap_or(GX_NONE);
                match vm.invoke_no_host(midx, a.to_vec(), InvokeKind::Virtual) {
                    Ok(v) => Ok(v),
                    Err(E::Vm(e)) => Err(e),
                    Err(E::Throw(t)) => {
                        let nav_key = matches!(
                            a.get(1),
                            Some(V::Ref(h))
                                if *h != 0 && vm.dbg_class_of(*h) == "Landroidx/navigation3/ui/AnimatedSceneKey;"
                        );
                        if nav_key {
                            return Ok(Some(V::F32(0.0)));
                        }
                        vm.host_throw = Some(t);
                        Ok(Some(V::F32(0.0)))
                    }
                }
            })),
        );
        let _ = ok;
    }
    // OkHttp 5's `toCanonicalHost` runs a bundled punycode/IDNA dex
    // pipeline; a miss anywhere in it rejects every host with
    // "Invalid URL host". ASCII hosts only need lowercase + pass
    // through, which is all NewPipe et al. hit in practice.
    let class = "Lokhttp3/internal/_HostnamesCommonKt;";
    let ok = vm.register_host(
        class,
        "toCanonicalHost",
        "(Ljava/lang/String;)Ljava/lang/String;",
        std::rc::Rc::new(std::cell::RefCell::new(|vm: &mut Vm, a: &[V]| {
            let t = sv(vm, a.first().copied().unwrap_or(V::Ref(0))).unwrap_or_default();
            Ok(Some(jstr(vm, &t.to_lowercase())))
        })),
    );
    if httpdbg() {
        eprintln!("[http] registered {class} toCanonicalHost={ok:?}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn content_encoding_list_parsing_follows_http_list_rules() {
        use super::EntityEncoding::*;
        assert_eq!(super::entity_encoding(Vec::<&str>::new()), Unencoded);
        assert_eq!(super::entity_encoding(["gzip"]), Gzip);
        assert_eq!(super::entity_encoding(["gzip", "", " , "]), Gzip);
        assert_eq!(super::entity_encoding([" GZip "]), Gzip);
        assert_eq!(super::entity_encoding(["identity"]), Unencoded);
        assert_eq!(super::entity_encoding(["gzip", "br"]), Unsupported);
        assert_eq!(super::entity_encoding(["gzip, br"]), Unsupported);
        assert_eq!(super::entity_encoding(["br"]), Unsupported);
    }

    /// cont.7523: RFC 4648 oracle for the base64 helper — padding shape
    /// and urlsafe alphabet substitution both pinned (auth-header and
    /// multipart payloads corrupt silently on either axis).
    #[test]
    fn b64_matches_rfc4648_vectors_and_urlsafe_alphabet() {
        // RFC 4648 test vectors
        assert_eq!(super::b64(b"", false, true), "");
        assert_eq!(super::b64(b"f", false, true), "Zg==");
        assert_eq!(super::b64(b"fo", false, true), "Zm8=");
        assert_eq!(super::b64(b"foo", false, true), "Zm9v");
        assert_eq!(super::b64(b"foob", false, true), "Zm9vYg==");
        assert_eq!(super::b64(b"fooba", false, true), "Zm9vYmE=");
        assert_eq!(super::b64(b"foobar", false, true), "Zm9vYmFy");
        // unpadded variant drops the fill entirely
        assert_eq!(super::b64(b"f", false, false), "Zg");
        assert_eq!(super::b64(b"fo", false, false), "Zm8");
        // urlsafe alphabet: 0xfb/0xff bytes hit + and / in the standard alphabet
        let std = super::b64(&[0xfb, 0xff, 0xfe], false, true);
        assert!(std.contains('+') || std.contains('/'), "standard alphabet uses +/");
        let safe = super::b64(&[0xfb, 0xff, 0xfe], true, true);
        assert!(!safe.contains('+') && !safe.contains('/'), "urlsafe never emits +/");
        // same length, substitution-only relationship
        assert_eq!(safe.len(), std.len());
        let reverted: String = safe.chars().map(|c| match c { '-' => '+', '_' => '/', c => c }).collect();
        assert_eq!(reverted, std, "urlsafe is a pure substitution of standard");
    }

    /// base64 pin (cont.7341): RFC 4648 vectors — padding, chunking,
    /// and the urlsafe alphabet substitution. Auth headers, JWTs and
    /// data URIs all corrupt if any of the three modes is off.
    #[test]
    fn b64_rfc4648_vectors_and_urlsafe() {
        use super::b64;
        assert_eq!(b64(b"f", false, true), "Zg==");
        assert_eq!(b64(b"fo", false, true), "Zm8=");
        assert_eq!(b64(b"foo", false, true), "Zm9v");
        assert_eq!(b64(b"foob", false, true), "Zm9vYg==");
        assert_eq!(b64(b"fooba", false, true), "Zm9vYmE=");
        assert_eq!(b64(b"foobar", false, true), "Zm9vYmFy");
        assert_eq!(b64(b"", false, true), "", "empty input empty output");
        assert_eq!(b64(b"f", false, false), "Zg", "no-pad mode drops padding");
        assert_eq!(b64(&[0xfb], false, true), "+w==", "std alphabet plus");
        assert_eq!(b64(&[0xfb], true, true), "-w==", "urlsafe substitution");
        assert_eq!(b64(&[0xff, 0xef], true, false), "_-8", "urlsafe slash-to-underscore");
    }

    /// RFC 9110: a HEAD response never carries a body, even when its
    /// entity headers describe the body an equivalent GET would have
    /// carried. F-Droid's index HEAD carries `Content-Encoding: gzip`;
    /// trying to decode that absent body makes ureq fail with a spurious
    /// truncated-gzip error before the guest ever sees the successful
    /// headers.
    #[test]
    fn head_response_with_entity_headers_does_not_read_a_body() {
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let addr = listener.local_addr().expect("test server addr");
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test request");
            let mut received = Vec::new();
            let mut buf = [0u8; 1024];
            while !received.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).expect("read test request");
                if n == 0 {
                    break;
                }
                received.extend_from_slice(&buf[..n]);
            }
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Length: 29\r\nConnection: close\r\n\r\n",
                )
                .expect("write test response");
        });

        let resp = super::do_fetch(super::HttpSpec {
            method: "HEAD".into(),
            url: format!("http://{addr}/index-v2.json"),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .expect("HEAD response succeeds without decoding a nonexistent body");
        assert_eq!(resp.code, 200);
        assert!(resp.body.is_empty());
        let header = |name: &str| {
            resp.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(header("content-encoding"), Some("gzip"));
        assert_eq!(header("content-length"), Some("29"));
    }

    /// Transparent gzip is a transport concern: entity responses are
    /// decoded before crossing into the guest, and the wire framing
    /// headers that no longer describe the decoded body are hidden.
    #[test]
    fn gzip_entity_response_is_decoded_and_reframed() {
        use std::io::{Read, Write};

        let plaintext = b"{\"index\":[1,2,3]}".repeat(128);
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&plaintext).expect("gzip test body");
        let compressed = encoder.finish().expect("finish gzip test body");

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let addr = listener.local_addr().expect("test server addr");
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test request");
            let mut received = Vec::new();
            let mut buf = [0u8; 1024];
            while !received.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).expect("read test request");
                if n == 0 {
                    break;
                }
                received.extend_from_slice(&buf[..n]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Encoding: gzip\r\nContent-Encoding:\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                compressed.len()
            )
            .expect("write test response headers");
            stream
                .write_all(&compressed)
                .expect("write compressed test body");
        });

        let resp = super::do_fetch(super::HttpSpec {
            method: "GET".into(),
            url: format!("http://{addr}/index-v2.json"),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .expect("gzip response decodes");
        assert_eq!(resp.code, 200);
        assert_eq!(resp.body, plaintext);
        assert!(
            !resp
                .headers
                .iter()
                .any(|(k, _)| {
                    k.eq_ignore_ascii_case("content-encoding")
                        || k.eq_ignore_ascii_case("content-length")
                }),
            "decoded bodies no longer carry wire compression/framing headers: {:?}",
            resp.headers
        );
    }

    /// Transparent gzip is only transport transparent when the host
    /// injected the Accept-Encoding itself. A caller-selected encoding
    /// belongs to the guest, exactly as in OkHttp's BridgeInterceptor.
    #[test]
    fn explicit_gzip_request_passes_through_for_guest_decoding() {
        use std::io::{Read, Write};

        let plaintext = b"explicit-gzip-body";
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(plaintext).expect("gzip test body");
        let compressed = encoder.finish().expect("finish gzip test body");

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let addr = listener.local_addr().expect("test server addr");
        let server_compressed = compressed.clone();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test request");
            let mut received = Vec::new();
            let mut buf = [0u8; 1024];
            while !received.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).expect("read test request");
                if n == 0 {
                    break;
                }
                received.extend_from_slice(&buf[..n]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_compressed.len()
            )
            .expect("write test response headers");
            stream
                .write_all(&server_compressed)
                .expect("write compressed test body");
        });

        let resp = super::do_fetch(super::HttpSpec {
            method: "GET".into(),
            url: format!("http://{addr}/payload"),
            headers: vec![("Accept-Encoding".into(), "gzip".into())],
            body: Vec::new(),
        })
        .expect("explicit gzip response passes through");
        assert_eq!(resp.code, 200);
        assert_eq!(resp.body, compressed);
        assert!(
            resp.headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("content-encoding") && v == "gzip"),
            "caller-selected gzip keeps its wire metadata: {:?}",
            resp.headers
        );
        assert!(
            resp.headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-length")),
            "caller-selected gzip keeps compressed framing metadata"
        );
    }

    /// Content-Encoding is a list. If any coding besides gzip is present
    /// the host cannot transparently decode the complete representation;
    /// stripping the headers after decoding only the gzip layer would
    /// deliver corrupt bytes as if they were the final entity.
    #[test]
    fn mixed_content_encodings_pass_through_undecoded() {
        use std::io::{Read, Write};

        let plaintext = b"mixed-encoding-body";
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(plaintext).expect("gzip test body");
        let compressed = encoder.finish().expect("finish gzip test body");

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test server");
        let addr = listener.local_addr().expect("test server addr");
        let server_compressed = compressed.clone();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept test request");
            let mut received = Vec::new();
            let mut buf = [0u8; 1024];
            while !received.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).expect("read test request");
                if n == 0 {
                    break;
                }
                received.extend_from_slice(&buf[..n]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Encoding: gzip\r\nContent-Encoding: br\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_compressed.len()
            )
            .expect("write test response headers");
            stream
                .write_all(&server_compressed)
                .expect("write compressed test body");
        });

        let resp = super::do_fetch(super::HttpSpec {
            method: "GET".into(),
            url: format!("http://{addr}/payload"),
            headers: Vec::new(),
            body: Vec::new(),
        })
        .expect("mixed-encoding response passes through");
        assert_eq!(resp.code, 200);
        assert_eq!(resp.body, compressed);
        let encodings: Vec<&str> = resp
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-encoding"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(encodings, ["gzip", "br"]);
        assert!(
            resp.headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("content-length")),
            "undecoded wire body keeps its compressed framing header"
        );
    }

    /// Build a minimal okhttp/okio fixture whose generated response-body
    /// class has exactly one constructor shape. The constructor writes the
    /// source argument into a uniquely named marker field; because the
    /// legacy manual `$contentType`/`$this_asResponseBody` writes do not
    /// know that name, a populated marker proves the dex constructor itself
    /// was selected and executed.
    fn response_body_ctor_fixture_vm(
        params: &'static [&'static str],
        source_reg: u8,
    ) -> crate::Vm {
        use ovelo_dex::testdex::{build, C, M};

        let slots: u16 = 1 + params
            .iter()
            .map(|p| match *p {
                "J" | "D" => 2u16,
                _ => 1u16,
            })
            .sum::<u16>();
        let iput_marker = 0x5b | ((source_reg as u16) << 8);
        let body_class = "Lokhttp3/ResponseBody$Companion$asResponseBody$1;";
        let classes = [
            C {
                ext: false,
                class: "Lokio/Buffer;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &["Lokio/BufferedSource;"],
                sfields: &[],
                ifields: &[],
                methods: vec![M {
                    name: "write",
                    ret: "I",
                    params: &["[B"],
                    is_virtual: true,
                    regs: 2,
                    ins: 2,
                    outs: 0,
                    insns: vec![0x1012, 0x000f], // const/4 v0,1; return v0
                    tries: vec![],
                    lits: &[],
                }],
            },
            C {
                ext: true,
                class: "Lokio/BufferedSource;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: true,
                class: "Lokhttp3/MediaType;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: true,
                class: "Lokhttp3/ResponseBody;",
                sup: Some("Ljava/lang/Object;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: body_class,
                sup: Some("Lokhttp3/ResponseBody;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[("Lokio/BufferedSource;", "marker")],
                methods: vec![M {
                    name: "<init>",
                    ret: "V",
                    params,
                    is_virtual: false,
                    regs: slots,
                    ins: slots,
                    outs: 0,
                    insns: vec![iput_marker, 0x0000, 0x000e],
                    tries: vec![],
                    lits: &[],
                }],
            },
        ];
        let (mut bytes, ix) = build(&classes);
        let field = ix.f(body_class, "marker") as u16;
        let mut patched = false;
        for i in (0..bytes.len().saturating_sub(4)).step_by(2) {
            let op = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            let hole = u16::from_le_bytes([bytes[i + 2], bytes[i + 3]]);
            if op == iput_marker && hole == 0 {
                bytes[i + 2..i + 4].copy_from_slice(&field.to_le_bytes());
                patched = true;
            }
        }
        assert!(patched, "constructor fixture field patch applied");
        crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn assert_response_body_ctor_shape(params: &'static [&'static str], source_reg: u8) {
        let mut vm = response_body_ctor_fixture_vm(params, source_reg);
        let body = super::response_body(&mut vm, "", b"abc".to_vec())
            .expect("response body construction");
        assert!(body != 0, "fixture must produce a body object");
        let marker_written = match vm.heap.get(body) {
            Some(crate::Obj::Instance { fields, .. }) => !fields.is_empty(),
            _ => false,
        };
        assert!(
            marker_written,
            "constructor shape {params:?} was not executed; source field stayed empty"
        );
    }

    /// OkHttp/R8 versions permute the generated `asResponseBody$1`
    /// constructor freely: `(long, Buffer)`, `(Buffer, long)`,
    /// `(MediaType, long, Buffer|BufferedSource)`, and
    /// `(BufferedSource, MediaType, long)` all occur in real APKs. The
    /// host bridge must read the declared proto and place arguments in
    /// that order instead of assuming one canonical ordering.
    #[test]
    fn response_body_constructor_argument_order_is_proto_driven() {
        const LONG_BUFFER: &[&str] = &["J", "Lokio/Buffer;"];
        const BUFFER_LONG: &[&str] = &["Lokio/Buffer;", "J"];
        const MT_LONG_BUFFER: &[&str] = &["Lokhttp3/MediaType;", "J", "Lokio/Buffer;"];
        const SOURCE_MT_LONG: &[&str] = &[
            "Lokio/BufferedSource;",
            "Lokhttp3/MediaType;",
            "J",
        ];
        const MT_LONG_SOURCE: &[&str] = &[
            "Lokhttp3/MediaType;",
            "J",
            "Lokio/BufferedSource;",
        ];

        assert_response_body_ctor_shape(LONG_BUFFER, 3);
        assert_response_body_ctor_shape(BUFFER_LONG, 1);
        assert_response_body_ctor_shape(MT_LONG_BUFFER, 4);
        assert_response_body_ctor_shape(SOURCE_MT_LONG, 1);
        assert_response_body_ctor_shape(MT_LONG_SOURCE, 4);
    }

}

#[cfg(test)]
mod ence_probe_tests {

    /// entity_encoding matrix oracle: single gzip → Gzip, identity or
    /// absent → Unencoded, multi-token or unknown → Unsupported — the
    /// conservative decoding posture the response pipeline keys on.
    #[test]
    fn probe_entity_encoding_matrix() {
        use super::{entity_encoding, EntityEncoding};
        assert_eq!(entity_encoding(["gzip"]), EntityEncoding::Gzip);
        assert_eq!(entity_encoding(["GZIP"]), EntityEncoding::Gzip);
        assert_eq!(entity_encoding(["identity"]), EntityEncoding::Unencoded);
        assert_eq!(entity_encoding(Vec::<&str>::new()), EntityEncoding::Unencoded);
        assert_eq!(entity_encoding(["gzip, br"]), EntityEncoding::Unsupported);
        assert_eq!(entity_encoding(["deflate"]), EntityEncoding::Unsupported);
    }
}
