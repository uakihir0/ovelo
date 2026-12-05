//! Runtime value model and object heap (design §04 "Heap and threads").

use hashbrown::HashMap;

/// A register / field value. Wide values (`I64`, `F64`) are stored whole in
/// one slot; the DEX pair-register convention is handled by the VM mirroring
/// the value into the odd register.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum V {
    /// 32-bit int (also boolean/byte/char/short).
    I32(i32),
    /// 64-bit long.
    I64(i64),
    /// 32-bit float (raw bits preserved).
    F32(f32),
    /// 64-bit double.
    F64(f64),
    /// Heap handle; `0` is null.
    Ref(u32),
}

impl V {
    /// Default for a descriptor's slot.
    pub fn default_for(descriptor: &str) -> V {
        match descriptor {
            "J" => V::I64(0),
            "F" => V::F32(0.0),
            "D" => V::F64(0.0),
            "Z" | "B" | "S" | "C" | "I" => V::I32(0),
            _ => V::Ref(0), // object/array descriptors
        }
    }
}

/// A heap object. `Instance` fields are keyed by global `field_idx`
/// (`(dex_i << 32) | local_idx`), not by slot — field order differences
/// across classes can't alias, and multi-dex indexes can't collide.
#[derive(Debug)]
pub enum Obj {
    /// Class instance.
    Instance {
        /// Global `type_idx` of the class.
        class_idx: u64,
        /// Global `field_idx` → value.
        fields: HashMap<u64, V>,
    },
    /// Array (primitive or reference — elements keep their own type).
    Array {
        /// Element type descriptor (e.g. `I`, `Ljava/lang/String;`).
        elem: String,
        /// Element values.
        data: Vec<V>,
    },
    /// Interned `java.lang.String`.
    Str(String),
    /// `java.lang.Class` mirror for `const-class`.
    Class {
        /// Global `type_idx` the literal names.
        type_idx: u64,
    },
    /// Throwable object (thrown by VM builtins or guest `throw`).
    Throwable {
        /// Descriptor of the throwable class (`Ljava/lang/Throwable;`).
        descriptor: String,
        /// Diagnostic detail (message).
        detail: String,
    },
    /// Host-provided class (framework/JDK): the class isn't defined in
    /// the DEX, so all behavior comes from builtins. `fields` keeps
    /// guest-visible field values (e.g. `PackageInfo.versionCode` read
    /// through iget); `state` is the builtin payload the class's methods
    /// operate on (StringBuilder buffer, collection contents, …).
    Host {
        /// Global `type_idx` of the referenced class — `u64::MAX` when the
        /// descriptor isn't in any loaded DEX's type table (builtin-created
        /// objects); `desc` always names the class.
        class_idx: u64,
        /// Class descriptor (e.g. `Ljava/util/ArrayList;`).
        desc: String,
        /// Global `field_idx` → value, same keying as `Instance`.
        fields: HashMap<u64, V>,
        /// Builtin state chosen by the class descriptor.
        state: HostState,
    },
}

/// Shared listener backing a `java.net.ServerSocket`. The acceptor
/// thread owns a cloned listener and queues accepted streams; the guest
/// `accept()` pops them.
#[derive(Debug, Default)]
pub struct ServerSocketState {
    /// Accepted-but-not-yet-consumed streams.
    pub accepted: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<std::net::TcpStream>>>,
    /// Set when the server socket closes — the acceptor thread exits.
    pub closed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Local port after a successful bind (0 when unbound).
    pub local_port: u16,
    /// `setSoTimeout` accept timeout in milliseconds (0 = forever).
    pub accept_timeout_ms: u64,
    /// Whether a bind ever succeeded.
    pub bound: bool,
    /// Whether the listener has been closed.
    pub is_closed: bool,
}

/// Shared endpoint backing a `java.net.Socket` and its streams.
#[derive(Debug, Default)]
pub struct SocketState {
    /// TLS-over-TCP stream.
    pub tls: Option<rustls::StreamOwned<rustls::ClientConnection, std::net::TcpStream>>,
    /// Plain TCP stream.
    pub plain: Option<std::net::TcpStream>,
    /// Close requested through either the socket or one of its streams.
    pub closed: bool,
    /// Whether this endpoint is TLS.
    pub is_tls: bool,
    /// Last `setSoTimeout` timeout in milliseconds.
    pub read_timeout_ms: u64,
    /// Layered TLS socket created with `autoClose=false`.
    pub keep_underlying_on_close: bool,
}

impl SocketState {
    /// Read bytes from whichever transport is connected.
    pub fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        use std::io::Read as _;
        if let Some(tls) = self.tls.as_mut() {
            tls.read(out)
        } else if let Some(plain) = self.plain.as_mut() {
            plain.read(out)
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "socket not connected",
            ))
        }
    }

    /// Write bytes to whichever transport is connected.
    pub fn write_all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write as _;
        if let Some(tls) = self.tls.as_mut() {
            tls.write_all(bytes)?;
            tls.flush()
        } else if let Some(plain) = self.plain.as_mut() {
            plain.write_all(bytes)?;
            plain.flush()
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::NotConnected,
                "socket not connected",
            ))
        }
    }

    /// Set the underlying TCP timeout.
    pub fn set_read_timeout(&mut self, millis: u64) {
        self.read_timeout_ms = millis;
        let timeout = if millis == 0 {
            None
        } else {
            Some(std::time::Duration::from_millis(millis))
        };
        if let Some(tls) = self.tls.as_mut() {
            let _ = tls.sock.set_read_timeout(timeout);
            let _ = tls.sock.set_write_timeout(timeout);
        } else if let Some(plain) = self.plain.as_mut() {
            let _ = plain.set_read_timeout(timeout);
            let _ = plain.set_write_timeout(timeout);
        }
    }

    /// Shutdown the underlying TCP transport.
    pub fn shutdown(&mut self) {
        self.closed = true;
        if self.keep_underlying_on_close {
            self.tls = None;
            return;
        }
        if let Some(tls) = self.tls.as_mut() {
            let _ = tls.sock.shutdown(std::net::Shutdown::Both);
        } else if let Some(plain) = self.plain.as_mut() {
            let _ = plain.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// Streaming message-digest state.
#[derive(Debug)]
pub enum DigestState {
    /// MD5.
    Md5(md5::Md5),
    /// SHA-1.
    Sha1(sha1::Sha1),
    /// SHA-256.
    Sha256(sha2::Sha256),
    /// SHA-384.
    Sha384(sha2::Sha384),
    /// SHA-512.
    Sha512(sha2::Sha512),
}

/// Builtin payload of a [`Obj::Host`]. Objects whose class needs no
/// internal state carry `Empty` — methods then key off the descriptor.
#[derive(Debug)]
pub enum HostState {
    /// No payload (Intent, managers, stub services).
    Empty,
    /// `StringBuilder`/`StringBuffer` buffer.
    StrBuf(String),
    /// Ordered elements: `ArrayList`/`LinkedList`/`*Deque`/`*Set`.
    List(Vec<V>),
    /// Insertion-ordered entries: `HashMap`/`LinkedHashMap`/`Hashtable`.
    Map(Vec<(V, V)>),
    /// Iterator over a snapshot taken at `iterator()` time.
    Iter(std::rc::Rc<Vec<V>>, usize),
    /// Epoch milliseconds (`Date`/`Calendar`/`Instant`-like).
    Millis(i64),
    /// One mutable slot (`Atomic*` holders, boxed primitives).
    Slot(V),
    /// A `java.util.UUID` as most/least significant bits.
    Uuid {
        /// Most significant 64 bits.
        msb: i64,
        /// Least significant 64 bits.
        lsb: i64,
    },
    /// A filesystem path (`java.io.File`).
    Path(String),
    /// A streaming `java.security.MessageDigest`.
    Digest(Box<DigestState>),
    /// A `javax.crypto.Mac`: algorithm plus the key/data inputs. The
    /// concrete HMAC is computed at doFinal so one state type covers all
    /// digest widths.
    Mac {
        /// JCA algorithm name.
        algorithm: String,
        /// Initialized key bytes; empty means uninitialized.
        key: Vec<u8>,
        /// Buffered input bytes.
        data: Vec<u8>,
    },
    /// A `javax.crypto.Cipher`: parsed transformation plus key/iv inputs.
    /// `buffer` accumulates `update` input; `doFinal` applies padding.
    Cipher {
        /// Transformation string as declared (`AES/CBC/PKCS5Padding`).
        algorithm: String,
        /// CBC mode (vs ECB) — whether the IV chains blocks.
        mode_cbc: bool,
        /// Key bytes from `init`.
        key: Vec<u8>,
        /// IV bytes from `init` (empty for ECB).
        iv: Vec<u8>,
        /// true for ENCRYPT_MODE, false for DECRYPT_MODE.
        encrypt: bool,
        /// Buffered `update` input until `doFinal`.
        buffer: Vec<u8>,
    },
    /// Raw key bytes (`javax.crypto.spec.SecretKeySpec`).
    Key {
        /// JCA key algorithm.
        algorithm: String,
        /// Encoded key bytes.
        bytes: Vec<u8>,
    },
    /// A regex pattern string (`java.util.regex.Pattern`).
    Regex(String),
    /// A readable byte stream (`InputStream` over real bytes — raw
    /// resources, asset files): buffer + read cursor.
    Bytes(std::rc::Rc<Vec<u8>>, usize),
    /// A readable char stream (`Reader` over UTF-16 units —
    /// `StringReader`/`CharArrayReader`/`InputStreamReader`):
    /// buffer + read cursor + mark.
    Chars(std::rc::Rc<Vec<u16>>, usize, usize),
    /// A small W3C DOM node used by javax.xml.parsers DocumentBuilder.
    Dom {
        /// DOM node type (`ELEMENT_NODE=1`, `TEXT_NODE=3`, `DOCUMENT_NODE=9`).
        node_type: i32,
        /// Element tag/local name, or the DOM pseudo-name for text/document.
        name: String,
        /// Text content for text nodes.
        text: String,
        /// Element attributes.
        attrs: Vec<TextXmlAttr>,
        /// Child node handles.
        children: Vec<V>,
        /// Parent node handle, or null for the document.
        parent: V,
        /// Index within the parent's child list.
        index: usize,
    },
    /// A parsed ZIP/JAR archive.
    ZipArchive {
        /// Complete archive bytes.
        bytes: std::rc::Rc<Vec<u8>>,
        /// Central-directory entries.
        entries: std::rc::Rc<Vec<ovelo_apk::zip::CentralEntry>>,
        /// Verified first signer certificate DER, when v1 signing is present.
        cert_der: Option<std::rc::Rc<Vec<u8>>>,
    },
    /// One ZIP/JAR entry, carrying enough archive data to open it later.
    ZipEntry {
        /// Complete archive bytes.
        bytes: std::rc::Rc<Vec<u8>>,
        /// Central-directory record for this entry.
        entry: ovelo_apk::zip::CentralEntry,
        /// Verified signer certificate DER inherited from the archive.
        cert_der: Option<std::rc::Rc<Vec<u8>>>,
    },
    /// A streaming `java.util.zip.ZipInputStream`. Small resource ZIPs are
    /// buffered once and exposed one entry at a time; this preserves the
    /// sequential API without implementing deflate streaming state.
    ZipStream {
        /// Complete archive bytes.
        bytes: std::rc::Rc<Vec<u8>>,
        /// Central-directory entries in archive order.
        entries: std::rc::Rc<Vec<ovelo_apk::zip::CentralEntry>>,
        /// Index of the next entry `getNextEntry` will expose.
        next: usize,
        /// Uncompressed bytes of the current entry.
        current: Option<std::rc::Rc<Vec<u8>>>,
        /// Read cursor into `current`.
        pos: usize,
    },
    /// A real writable file (`FileOutputStream` — SAF
    /// `openOutputStream` resolves documents to host files).
    File(std::fs::File),

    /// A connected or connectable network socket. Input/output stream
    /// objects share this cell with the owning Socket.
    Socket(std::rc::Rc<std::cell::RefCell<SocketState>>),
    /// A listening server socket (`java.net.ServerSocket`).
    ServerSocket(std::rc::Rc<std::cell::RefCell<ServerSocketState>>),
    /// A decoded image (`Bitmap`).
    Bitmap {
        /// Width in pixels.
        w: u32,
        /// Height in pixels.
        h: u32,
        /// Straight (non-premultiplied) RGBA8 pixel buffer.
        rgba: std::rc::Rc<Vec<u8>>,
    },
    /// An `XmlResourceParser`: binary-XML elements plus a precomputed
    /// pull-parser event stream and the cursor into it.
    Xml {
        /// Document elements in document order (start-elements only).
        elements: std::rc::Rc<Vec<ovelo_apk::manifest::Element>>,
        /// Pull-parser events; element indices refer into `elements`.
        events: Vec<XmlEvent>,
        /// Cursor: index of the current event in `events`.
        pos: usize,
    },
    /// A namespace-aware text XML pull parser/SAX event stream.
    TextXml {
        /// Complete document events.
        events: std::rc::Rc<Vec<TextXmlEvent>>,
        /// Cursor: index of the current event in `events`.
        pos: usize,
    },
    /// SAX `Attributes` snapshot for one start-element callback.
    XmlAttrs(Vec<TextXmlAttr>),
    /// An `android.graphics.Path`: absolute drawing commands in the
    /// path's own coordinate space.
    GraphicsPath(Vec<PathCmd>),
    /// A recording `android.graphics.Canvas`: draw calls from a guest
    /// `View.onDraw` append [`CanvasOp`]s the host view materializer
    /// replays into the real surface.
    CanvasOps(Vec<CanvasOp>),
    /// A streaming `java.util.zip.Inflater`.
    Inflater(Box<InflaterState>),
    /// An `android.util.JsonReader` cursor.
    JsonReader(Box<JsonReaderState>),
}

/// Streaming state for `java.util.zip.Inflater`.
pub struct InflaterState {
    /// Low-level deflate engine.
    pub engine: flate2::Decompress,
    /// Current compressed input bytes.
    pub input: Vec<u8>,
    /// Read cursor into `input`.
    pub pos: usize,
    /// Whether the stream expects a zlib wrapper.
    pub zlib_header: bool,
    /// Whether the deflate stream reached its end.
    pub finished: bool,
}

impl std::fmt::Debug for InflaterState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InflaterState")
            .field("pos", &self.pos)
            .field("remaining", &(self.input.len().saturating_sub(self.pos)))
            .field("finished", &self.finished)
            .finish()
    }
}

/// One absolute `android.graphics.Path` command. Relative path methods
/// are resolved when the builtin records them.
#[derive(Debug, Clone, Copy)]
pub enum PathCmd {
    /// Start a new contour.
    MoveTo {
        /// X coordinate.
        x: f32,
        /// Y coordinate.
        y: f32,
    },
    /// Straight segment.
    LineTo {
        /// End x.
        x: f32,
        /// End y.
        y: f32,
    },
    /// Quadratic Bézier segment.
    QuadTo {
        /// Control x.
        cx: f32,
        /// Control y.
        cy: f32,
        /// End x.
        x: f32,
        /// End y.
        y: f32,
    },
    /// Cubic Bézier segment.
    CubicTo {
        /// First control x.
        cx1: f32,
        /// First control y.
        cy1: f32,
        /// Second control x.
        cx2: f32,
        /// Second control y.
        cy2: f32,
        /// End x.
        x: f32,
        /// End y.
        y: f32,
    },
    /// Close the current contour.
    Close,
}

/// One recorded `Canvas` call from a guest `View.onDraw`, in local
/// (view-relative) coordinates, for host-side replay.
#[derive(Debug, Clone)]
pub enum CanvasOp {
    /// `save()` — snapshot transform+clip.
    Save,
    /// `restore()` — pop the last save.
    Restore,
    /// `translate(dx, dy)`.
    Translate {
        /// Horizontal shift px.
        dx: f32,
        /// Vertical shift px.
        dy: f32,
    },
    /// Affine matrix concat/scale/rotate/skew (`[a,b,c,d,e,f]`).
    Matrix {
        /// Row-major affine coefficients.
        m: [f32; 6],
    },
    /// `clipPath` approximated by the path's bounding box (intersect).
    /// Exact for rectangular clips, near-exact for the rounded-rect
    /// shapes compose Material uses everywhere; circular clips overdraw
    /// into the corners. A true implementation needs mask-based clipping
    /// in the surface, which the renderer does not have.
    ClipPathBBox {
        /// Left edge.
        l: f32,
        /// Top edge.
        t: f32,
        /// Right edge.
        r: f32,
        /// Bottom edge.
        b: f32,
    },
    /// `clipRect(l, t, r, b)` (intersect).
    ClipRect {
        /// Left edge.
        l: f32,
        /// Top edge.
        t: f32,
        /// Right edge.
        r: f32,
        /// Bottom edge.
        b: f32,
    },
    /// `drawColor`/`drawPaint` — fill the clip with the paint color.
    Color {
        /// Packed ARGB.
        argb: i32,
        /// Porter-Duff CLEAR: erase destination pixels.
        clear: bool,
        /// Porter-Duff SRC / GL clear: replace destination pixels.
        replace: bool,
    },
    /// `drawRect` (all rect-typed overloads flatten to edges).
    Rect {
        /// Left edge.
        l: f32,
        /// Top edge.
        t: f32,
        /// Right edge.
        r: f32,
        /// Bottom edge.
        b: f32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// `drawRoundRect`.
    RoundRect {
        /// Left edge.
        l: f32,
        /// Top edge.
        t: f32,
        /// Right edge.
        r: f32,
        /// Bottom edge.
        b: f32,
        /// Corner x radius.
        rx: f32,
        /// Corner y radius.
        ry: f32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// `drawOval`.
    Oval {
        /// Left edge.
        l: f32,
        /// Top edge.
        t: f32,
        /// Right edge.
        r: f32,
        /// Bottom edge.
        b: f32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// `drawCircle`.
    Circle {
        /// Center x.
        cx: f32,
        /// Center y.
        cy: f32,
        /// Radius.
        r: f32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// `drawLine`.
    Line {
        /// Start x.
        x0: f32,
        /// Start y.
        y0: f32,
        /// End x.
        x1: f32,
        /// End y.
        y1: f32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// `drawText` (pen at `(x, baseline)`).
    Text {
        /// The string content.
        text: String,
        /// Pen x.
        x: f32,
        /// Baseline y.
        y: f32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// Flat-color convex polygon (GL triangle fan/strip flattened to
    /// a fill) — `pts` is x,y pairs in canvas space.
    FillPoly {
        /// x,y vertex pairs.
        pts: Vec<f32>,
        /// Packed ARGB.
        argb: i32,
    },
    /// `drawPath` — fill or stroke the recorded contours.
    Path {
        /// Absolute path commands.
        cmds: Vec<PathCmd>,
        /// Android Path.FillType ordinal (0 winding, 1 even-odd).
        fill_type: i32,
        /// Paint at call time.
        paint: PaintState,
    },
    /// `drawBitmap` — decoded pixels at `(x, y)`, scaled to `(w, h)`
    /// when both are nonzero (else natural size).
    Bitmap {
        /// Dest x.
        x: f32,
        /// Dest y.
        y: f32,
        /// Dest width (0 = natural).
        w: u32,
        /// Dest height (0 = natural).
        h: u32,
        /// Source bitmap width.
        src_w: u32,
        /// Source bitmap height.
        src_h: u32,
        /// Straight RGBA8 pixels (`src_w` × `src_h`).
        rgba: std::rc::Rc<Vec<u8>>,
        /// Paint at call time (color filters tint bitmap draws).
        paint: PaintState,
    },
    /// `drawRenderNode` — a *reference* to the node's recording, not a
    /// copy: a re-recorded child layer must show through without the
    /// parent re-recording (AOSP display lists store node references).
    /// Expanded against the live heap when ops leave the runtime —
    /// framework replay never sees this variant.
    Nested {
        /// `RenderNode` heap handle.
        node: u32,
    },
    /// `drawArc` — a partial oval sweep. `start`/`sweep` are degrees
    /// clockwise from 3 o'clock (AOSP canvas convention); `use_center`
    /// closes the arc through the center (pie) instead of the chord.
    Arc {
        /// Left edge.
        l: f32,
        /// Top edge.
        t: f32,
        /// Right edge.
        r: f32,
        /// Bottom edge.
        b: f32,
        /// Start angle degrees.
        start: f32,
        /// Sweep degrees.
        sweep: f32,
        /// Pie vs chord.
        use_center: bool,
        /// Paint at call time.
        paint: PaintState,
    },
}

/// Parsed JSON value for `android.util.JsonReader`.
#[derive(Debug, Clone)]
pub enum JsonValue {
    /// Object entries in document order.
    Obj(Vec<(String, JsonValue)>),
    /// Array items in document order.
    Arr(Vec<JsonValue>),
    /// JSON string.
    Str(String),
    /// JSON number.
    Num(f64),
    /// JSON boolean.
    Bool(bool),
    /// JSON null.
    Null,
}

/// Traversal frame for a materialized JSON object/array.
#[derive(Debug, Clone)]
pub enum JsonFrame {
    /// Object cursor; `pending` is the entry whose name was returned.
    Obj {
        /// Entries in document order.
        entries: Vec<(String, JsonValue)>,
        /// Next unnamed entry.
        idx: usize,
        /// Name already consumed, value not yet consumed.
        pending: Option<usize>,
    },
    /// Array cursor.
    Arr {
        /// Items in document order.
        items: Vec<JsonValue>,
        /// Next item.
        idx: usize,
    },
}

/// Streaming-API cursor over a fully parsed JSON document.
#[derive(Debug, Clone)]
pub struct JsonReaderState {
    /// Document root.
    pub root: JsonValue,
    /// Open object/array frames.
    pub stack: Vec<JsonFrame>,
    /// Whether the root value was consumed.
    pub root_used: bool,
}

/// Snapshot of a `Paint` object's state at draw time.
#[derive(Debug, Clone, Copy)]
pub struct PaintState {
    /// `setColor` ARGB.
    pub argb: i32,
    /// SRC_IN-style color-filter tint, when one is installed.
    pub tint_argb: Option<i32>,
    /// `setTextSize` px (0 = unset).
    pub text_size: f32,
    /// `setTextScaleX` horizontal text scale.
    pub text_scale_x: f32,
    /// `setTextAlign`: 0 LEFT, 1 CENTER, 2 RIGHT.
    pub align: u8,
    /// `setStyle`: 0 FILL, 1 STROKE, 2 FILL_AND_STROKE.
    pub style: u8,
    /// `setStrokeWidth` px.
    pub stroke_w: f32,
    /// `setFakeBoldText`.
    pub fake_bold: bool,
    /// `setBlendMode`: 0 = SRC_OVER/default, 1 = CLEAR.
    pub blend_mode: u8,
}

impl PaintState {
    /// Color used for solid fills/strokes after color-filter tinting.
    pub fn draw_argb(&self) -> i32 {
        match self.tint_argb {
            Some(tint) => {
                let paint_a = (self.argb as u32) >> 24;
                let tint_a = (tint as u32) >> 24;
                let a = tint_a * paint_a / 255;
                ((a << 24) | ((tint as u32) & 0x00ff_ffff)) as i32
            }
            None => self.argb,
        }
    }
}

/// One XML attribute in a text document, with both namespace-aware and
/// qualified names retained for SAX/pull-parser lookup.
#[derive(Debug, Clone)]
pub struct TextXmlAttr {
    /// Local attribute name.
    pub name: String,
    /// Qualified source name including any prefix.
    pub qname: String,
    /// Namespace URI, empty for unprefixed attributes.
    pub namespace: String,
    /// Entity-decoded value.
    pub value: String,
}

/// One element in a text XML document.
#[derive(Debug, Clone)]
pub struct TextXmlElement {
    /// Local element name.
    pub name: String,
    /// Qualified source name including any prefix.
    pub qname: String,
    /// Resolved namespace URI.
    pub namespace: String,
    /// Element attributes.
    pub attrs: Vec<TextXmlAttr>,
    /// Depth in the document (root element is 0).
    pub depth: usize,
}

/// Events for text XML parsing. Prefix mapping events are consumed by SAX
/// and skipped by pull-parser cursor movement.
#[derive(Debug, Clone)]
pub enum TextXmlEvent {
    /// `XmlPullParser.START_DOCUMENT`.
    StartDocument,
    /// Element start.
    Start(TextXmlElement),
    /// Character or CDATA data.
    Text(String),
    /// Element end.
    End(TextXmlElement),
    /// SAX startPrefixMapping.
    StartPrefixMapping { prefix: String, uri: String },
    /// SAX endPrefixMapping.
    EndPrefixMapping { prefix: String },
    /// `XmlPullParser.END_DOCUMENT`.
    EndDocument,
}

/// One `XmlPullParser` event inside an [`HostState::Xml`] stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XmlEvent {
    /// `XmlPullParser.START_DOCUMENT`.
    StartDocument,
    /// `XmlPullParser.START_TAG` for element at the given index.
    Start(usize),
    /// `XmlPullParser.END_TAG` for element at the given index.
    End(usize),
    /// `XmlPullParser.END_DOCUMENT`.
    EndDocument,
}

/// Build the pull-parser event stream for flat start-elements:
/// `START_DOCUMENT`, per-element `START_TAG`/`END_TAG` reconstructed
/// from recorded depths, then `END_DOCUMENT`.
pub fn xml_events(elements: &[ovelo_apk::manifest::Element]) -> Vec<XmlEvent> {
    let mut events = vec![XmlEvent::StartDocument];
    let mut stack: Vec<usize> = Vec::new();
    for (i, el) in elements.iter().enumerate() {
        while stack.len() > el.depth {
            if let Some(open) = stack.pop() {
                events.push(XmlEvent::End(open));
            }
        }
        events.push(XmlEvent::Start(i));
        stack.push(i);
    }
    while let Some(open) = stack.pop() {
        events.push(XmlEvent::End(open));
    }
    events.push(XmlEvent::EndDocument);
    events
}

/// Object heap with string interning.
#[derive(Default)]
pub struct Heap {
    objs: Vec<Option<Obj>>,
    interned: HashMap<String, u32>,
    /// Sweep-freed slots (1-based handles) recycled by `alloc`.
    free: Vec<u32>,
}

impl Heap {
    /// Iterate live objects for diagnostics.
    pub fn iter_objs(&self) -> impl Iterator<Item = &Obj> {
        self.objs.iter().filter_map(|o| o.as_ref())
    }

    /// Allocate; returns the handle (1-based; 0 is reserved for null).
    pub fn alloc(&mut self, o: Obj) -> u32 {
        // Allocation-kind census (cont.200 decision input): what churns
        // through the heap decides whether the flat-slot redesign's
        // allocation/GC-side payoff is real. Instance-heavy churn
        // justifies it; array/string-dominated churn kills it.
        static ACEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *ACEN.get_or_init(|| std::env::var_os("OVELO_ALLOCCENSUS").is_some()) {
            thread_local! {
                static KINDS: std::cell::RefCell<[u64; 8]> =
                    const { std::cell::RefCell::new([0; 8]) };
                static AN: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
            }
            let k = match &o {
                Obj::Instance { .. } => 0,
                Obj::Array { .. } => 1,
                Obj::Str(_) => 2,
                Obj::Class { .. } => 3,
                Obj::Throwable { .. } => 4,
                Obj::Host { .. } => 5,
            };
            KINDS.with(|c| c.borrow_mut()[k] += 1);
            let n = AN.with(|c| {
                let v = c.get() + 1;
                c.set(v);
                v
            });
            if n.is_multiple_of(200_000) {
                let c = KINDS.with(|c| *c.borrow());
                eprintln!(
                    "[alloccen] inst={} arr={} str={} class={} thr={} host={} other={}",
                    c[0], c[1], c[2], c[3], c[4], c[5], c[6]
                );
            }
        }
        if let Some(h) = self.free.pop() {
            self.objs[h as usize - 1] = Some(o);
            return h;
        }
        self.objs.push(Some(o));
        self.objs.len() as u32
    }

    /// Coarse live-slot/byte histogram for memory diagnostics. Bytes are
    /// estimates of the dominant payload, not full allocator overhead.
    pub fn kind_stats(&self) -> Vec<(String, usize, usize)> {
        let mut out: HashMap<String, (usize, usize)> = HashMap::new();
        let mut add = |k: String, bytes: usize| {
            let e = out.entry(k).or_default();
            e.0 += 1;
            e.1 += bytes;
        };
        for slot in &self.objs {
            match slot {
                Some(Obj::Instance { class_idx, fields }) => add(
                    format!("instance:{class_idx}"),
                    fields.len() * (std::mem::size_of::<(u64, V)>() + 24),
                ),
                Some(Obj::Array { elem, data }) => add(
                    format!("array:{elem}"),
                    data.len() * std::mem::size_of::<V>(),
                ),
                Some(Obj::Str(s)) => add("str".into(), s.len()),
                Some(Obj::Class { .. }) => add("class".into(), 32),
                Some(Obj::Throwable { descriptor, detail }) => {
                    add(format!("throw:{descriptor}"), detail.len())
                }
                Some(Obj::Host { desc, fields, .. }) => add(
                    format!("host:{desc}"),
                    fields.len() * (std::mem::size_of::<(u64, V)>() + 24),
                ),
                None => {}
            }
        }
        let mut v: Vec<_> = out.into_iter().map(|(k, (n, b))| (k, n, b)).collect();
        v.sort_by_key(|(_, _, b)| std::cmp::Reverse(*b));
        v
    }

    /// Number of slots ever allocated (live + free).
    pub fn len(&self) -> usize {
        self.objs.len()
    }

    /// Slots currently holding an object (live plus not-yet-swept
    /// garbage). Unlike `len` — a never-shrinking high-water mark —
    /// this grows exactly at the allocation rate, so it is the right
    /// input for the collection trigger.
    pub fn occupied(&self) -> usize {
        self.objs.len() - self.free.len()
    }

    /// True when no objects were ever allocated.
    pub fn is_empty(&self) -> bool {
        self.objs.is_empty()
    }

    /// Live object handles, for rare whole-heap maintenance scans.
    pub fn live_handles(&self) -> Vec<u32> {
        self.objs
            .iter()
            .enumerate()
            .filter_map(|(i, o)| o.as_ref().map(|_| i as u32 + 1))
            .collect()
    }

    /// Stop-the-world mark-sweep: `roots` plus every interned string
    /// are kept; unmarked slots are freed and their handles recycled.
    /// Returns the number of freed objects.
    /// Read-only mark pass: reachability bitset from `roots` plus the
    /// interned strings. Shared by the sweep and by diagnostics that
    /// measure which root group keeps how much alive.
    fn mark(&self, roots: impl IntoIterator<Item = u32>) -> Vec<bool> {
        fn handle(v: &V) -> Option<u32> {
            match v {
                V::Ref(h) if *h != 0 => Some(*h),
                _ => None,
            }
        }
        let mut marked = vec![false; self.objs.len()];
        let mut wl: Vec<u32> = roots
            .into_iter()
            .chain(self.interned.values().copied())
            .filter(|&h| h != 0 && (h as usize) <= self.objs.len())
            .collect();
        while let Some(h) = wl.pop() {
            let i = h as usize - 1;
            if marked[i] {
                continue;
            }
            marked[i] = true;
            match &self.objs[i] {
                Some(Obj::Instance { fields, .. }) => {
                    wl.extend(fields.values().filter_map(handle));
                }
                Some(Obj::Array { data, .. }) => {
                    wl.extend(data.iter().filter_map(handle));
                }
                Some(Obj::Host { fields, state, .. }) => {
                    wl.extend(fields.values().filter_map(handle));
                    match state {
                        HostState::List(l) => {
                            wl.extend(l.iter().filter_map(handle));
                        }
                        HostState::Map(m) => {
                            wl.extend(m.iter().flat_map(|(k, v)| [k, v]).filter_map(handle));
                        }
                        HostState::Iter(rc, _) => {
                            wl.extend(rc.iter().filter_map(handle));
                        }
                        HostState::Slot(v) => {
                            wl.extend(handle(v));
                        }
                        // Display-list recordings reference RenderNode
                        // handles — a node reachable only through a
                        // parent's display list must survive or child
                        // layers vanish after a GC.
                        HostState::CanvasOps(ops) => {
                            wl.extend(ops.iter().filter_map(|op| match op {
                                CanvasOp::Nested { node }
                                    if *node != 0 && (*node as usize) <= self.objs.len() =>
                                {
                                    Some(*node)
                                }
                                _ => None,
                            }));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        marked
    }

    /// Number of objects reachable from these roots, for diagnostics.
    pub fn count_reachable(&self, roots: impl IntoIterator<Item = u32>) -> usize {
        self.mark(roots).into_iter().filter(|m| *m).count()
    }

    /// Stop-the-world mark-sweep: `roots` plus every interned string
    /// are kept; unmarked slots are freed and their handles recycled.
    /// Returns the number of freed objects.
    pub fn collect(&mut self, roots: impl IntoIterator<Item = u32>) -> usize {
        let marked = self.mark(roots);
        if crate::dbg_flag("OVELO_MEMDBG") {
            let mut kinds: HashMap<&'static str, usize> = HashMap::new();
            for (i, slot) in self.objs.iter().enumerate() {
                if marked[i] {
                    *kinds
                        .entry(match slot {
                            Some(Obj::Instance { .. }) => "instance",
                            Some(Obj::Array { .. }) => "array",
                            Some(Obj::Str(_)) => "str",
                            Some(Obj::Class { .. }) => "class",
                            Some(Obj::Throwable { .. }) => "throwable",
                            Some(Obj::Host { .. }) => "host",
                            None => "none",
                        })
                        .or_default() += 1;
                }
            }
            eprintln!("[gc-kinds] {kinds:?} interned={}", self.interned.len());
        }
        let mut freed = 0;
        for (i, slot) in self.objs.iter_mut().enumerate() {
            if slot.is_some() && !marked[i] {
                *slot = None;
                self.free.push(i as u32 + 1);
                freed += 1;
            }
        }
        // Trailing free slots keep len() (and the memory behind it)
        // pinned at the all-time high-water mark — drop them so the
        // vector tracks live objects instead.
        while self.objs.last().is_some_and(Option::is_none) {
            self.objs.pop();
        }
        self.free.retain(|&h| (h as usize) <= self.objs.len());
        if self.objs.capacity() > (1 << 16) && self.objs.len() < self.objs.capacity() / 4 {
            self.objs.shrink_to_fit();
        }
        freed
    }

    /// Borrow an object by handle.
    pub fn get(&self, h: u32) -> Option<&Obj> {
        if h == 0 {
            return None; // null is not a heap slot
        }
        self.objs.get(h as usize - 1).and_then(|o| o.as_ref())
    }

    /// Borrow mutably.
    pub fn get_mut(&mut self, h: u32) -> Option<&mut Obj> {
        if h == 0 {
            return None;
        }
        self.objs.get_mut(h as usize - 1).and_then(|o| o.as_mut())
    }

    /// Allocate a non-interned string value. Runtime-produced Java
    /// strings are ordinary objects; only literals and explicit
    /// `String.intern()` are identity-canonicalized.
    pub fn alloc_str(&mut self, s: &str) -> u32 {
        self.alloc(Obj::Str(s.to_string()))
    }

    /// Intern an existing string object, returning the pooled handle.
    /// Unlike `intern_str`, first-time interning keeps the receiver as
    /// the canonical object, preserving Java's `s.intern() == s` for a
    /// newly pooled runtime string.
    pub fn intern_handle(&mut self, s: &str, h: u32) -> u32 {
        if let Some(&existing) = self.interned.get(s) {
            return existing;
        }
        self.interned.insert(s.to_string(), h);
        h
    }

    /// Intern a string value; the same `V::Ref` comes back for equal text.
    pub fn intern_str(&mut self, s: &str) -> u32 {
        if let Some(&h) = self.interned.get(s) {
            return h;
        }
        let h = self.alloc(Obj::Str(s.to_string()));
        self.interned.insert(s.to_string(), h);
        h
    }

    /// The interned text behind a string handle.
    pub fn str_val(&self, h: u32) -> Option<&str> {
        match self.get(h) {
            Some(Obj::Str(s)) => Some(s),
            _ => None,
        }
    }

    /// Global class type index of a handle (`Instance`/`Host`/`Throwable`
    /// report their class descriptor index where applicable).
    pub fn class_of(&self, h: u32) -> Option<u64> {
        match self.get(h)? {
            Obj::Instance { class_idx, .. } | Obj::Host { class_idx, .. } => Some(*class_idx),
            _ => None,
        }
    }
}
