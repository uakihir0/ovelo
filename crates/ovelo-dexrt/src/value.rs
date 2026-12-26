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
        fields: hashbrown::HashMap<u64, V>,
        /// Dense slot storage shadowing `fields` for declared instance
        /// fields (cont.8226 dense-layout step 1): position is the field's
        /// index in the class layout (`Vm::field_layout_of`), valid across
        /// the hierarchy by the shared-superclass-prefix invariant.
        /// Materialized lazily empty at allocation — resized once on the
        /// first slotted iput. WRITE-ONLY until the step-2 dense read;
        /// nothing may read this yet.
        slots: Box<[V]>,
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
        /// Pseudo/field values keyed like `Instance` fields.
        fields: hashbrown::HashMap<u64, V>,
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
        fields: hashbrown::HashMap<u64, V>,
        /// Builtin state chosen by the class descriptor.
        state: HostState,
    },
}

/// Shared endpoint backing a `java.net.DatagramSocket`.
#[derive(Debug, Default)]
pub struct UdpSocketState {
    /// Bound/connected UDP socket; created at construction like the JDK.
    pub sock: Option<std::net::UdpSocket>,
    /// Close requested through `close`.
    pub closed: bool,
    /// Last `setSoTimeout` timeout in milliseconds.
    pub read_timeout_ms: u64,
    /// Connected remote address when `connect` ran.
    pub remote: Option<std::net::SocketAddr>,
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
    /// SHA-224.
    Sha224(sha2::Sha224),
    /// SHA3-256.
    Sha3_256(sha3::Sha3_256),
    /// SHA3-512.
    Sha3_512(sha3::Sha3_512),
    /// Keccak-256 (pre-standardization SHA3 padding — Ethereum/web3).
    Keccak256(sha3::Keccak256),
    /// SHA-256.
    Sha256(sha2::Sha256),
    /// SHA-384.
    Sha384(sha2::Sha384),
    /// SHA-512.
    Sha512(sha2::Sha512),
}

/// Builtin payload of a [`Obj::Host`]. Objects whose class needs no
/// internal state carry `Empty` — methods then key off the descriptor.
/// Shared state for the `java.io.Piped*` pairs — one queue, two
/// half-close flags; both ends hold the same `Rc`.
#[derive(Debug)]
pub struct Pipe {
    /// Buffered units (bytes for the stream pair, utf16 for readers).
    pub buf: std::collections::VecDeque<i32>,
    /// Write end closed — the reader sees EOF once the queue drains.
    pub write_closed: bool,
    /// Read end closed — writes throw IOException ("Pipe closed").
    pub read_closed: bool,
    /// Whether both ends were ever connected (unconnected writes throw
    /// "Pipe not connected").
    pub connected: bool,
}

/// Payload carried by host-minted framework objects (builders, channels,
/// collections, sockets). Variants double as the object protocol: dispatch
/// matches on the variant to select behavior.
#[derive(Debug)]
/// Per-class payload carried by host objects: the backing state the
/// jdk lanes read and mutate while emulating the framework type.
pub enum HostState {
    /// No payload (Intent, managers, stub services).
    Empty,
    /// `StringBuilder`/`StringBuffer` buffer.
    StrBuf(String),
    /// Ordered elements: `ArrayList`/`LinkedList`/`*Deque`/`*Set`.
    List(Vec<V>),
    /// Insertion-ordered entries: `HashMap`/`LinkedHashMap`/`Hashtable`.
    Map(Vec<(V, V)>),
    /// Hash-bucketed accelerator over a `Map` backing's positions —
    /// a pure cache referenced only from the owning map's pseudo
    /// field. Rebuilt from the pairs vector whenever the owner's
    /// mutation generation diverges; inserts maintain it
    /// incrementally since a push never moves existing positions.
    /// Positions are vec indices, NOT handles — no GC interaction.
    MapIndex {
        /// Frozen-insertion-hash -> vec positions, in insertion order.
        by_hash: std::collections::HashMap<i32, Vec<u32>>,
        /// Positions whose key hash evaluated to None — scanned always.
        none_positions: Vec<u32>,
        /// Owner mutation generation at build/last maintenance.
        generation: u64,
        /// Pairs length the index was built/maintained against.
        pairs_len: u32,
    },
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
    /// Shared pipe buffer backing `PipedInputStream`/`PipedOutputStream`
    /// and `PipedReader`/`PipedWriter` — i32 units (bytes as 0-255 for the
    /// stream pair, utf16 units for the reader/writer pair).
    Pipe(std::rc::Rc<std::cell::RefCell<Pipe>>),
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
    /// A streaming `java.util.zip.ZipOutputStream`: entries accumulate
    /// fully in memory and the archive is emitted into the wrapped
    /// stream on finish/close (fully buffered writes mean every header
    /// field is final — no data descriptors needed).
    ZipOut {
        /// Wrapped sink stream handle.
        out: u32,
        /// Finalized entries: (name, method, raw bytes).
        entries: Vec<(String, u8, Vec<u8>)>,
        /// Open entry accumulating writes: (name, method, raw bytes).
        cur: Option<(String, u8, Vec<u8>)>,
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
    /// UDP socket backing `java.net.DatagramSocket`/`MulticastSocket`.
    UdpSocket(std::rc::Rc<std::cell::RefCell<UdpSocketState>>),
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
    /// Running Adler-32 of the uncompressed output (java.util.zip
    /// .Inflater.getAdler) — packed as (b << 16) | a, initial 1.
    pub adler: u32,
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
        /// Porter-Duff SRC_IN: the flood survives only where the
        /// destination already has alpha (vector-tinting mask step).
        src_in: bool,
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

/// Reference to the bitmap backing a `BitmapShader`, together with its
/// tiling behavior. The heap handle is enough here because Android's
/// shader itself is a live reference to the bitmap, not a copy of its
/// pixels.
#[derive(Debug, Clone, Copy)]
pub struct BitmapShaderRef {
    /// Bitmap heap handle sampled by the shader.
    pub bitmap: u32,
    /// Horizontal tile mode: 0 clamp, 1 repeat, 2 mirror.
    pub tile_x: u8,
    /// Vertical tile mode: 0 clamp, 1 repeat, 2 mirror.
    pub tile_y: u8,
}

/// Gradient shader snapshot: LinearGradient/RadialGradient geometry and
/// stops captured at construction. Colors cap at 8 stops (AOSP allows any
/// count; shadow/edge gradients in practice use 2-3).
#[derive(Debug, Clone, Copy)]
pub struct GradientRef {
    /// 1 = linear, 2 = radial.
    pub kind: u8,
    /// Linear: x0,y0,x1,y1. Radial: cx,cy,radius,(unused).
    pub geo: [f32; 4],
    /// Stop colors, `count` used.
    pub colors: [i32; 8],
    /// Stop positions 0..1, `count` used; `has_pos` false = evenly spaced.
    pub positions: [f32; 8],
    pub count: u8,
    pub has_pos: bool,
    /// Tile mode: 0 clamp, 1 repeat, 2 mirror.
    pub tile: u8,
}

impl GradientRef {
    /// Interpolated color at parameter t (pre-tiling).
    pub fn color_at(&self, t: f32) -> i32 {
        let t = match self.tile {
            1 => t - t.floor(),
            2 => {
                let m = t.rem_euclid(2.0);
                if m > 1.0 { 2.0 - m } else { m }
            }
            _ => t.clamp(0.0, 1.0),
        };
        let n = self.count as usize;
        if n == 0 {
            return 0;
        }
        if n == 1 {
            return self.colors[0];
        }
        let pos = |i: usize| -> f32 {
            if self.has_pos {
                self.positions[i]
            } else {
                i as f32 / (n - 1) as f32
            }
        };
        // Before the first stop / past the last: edge colors clamp.
        if t <= pos(0) {
            return self.colors[0];
        }
        if t >= pos(n - 1) {
            return self.colors[n - 1];
        }
        for i in 1..n {
            let p1 = pos(i);
            if t <= p1 {
                let p0 = pos(i - 1);
                let f = if p1 > p0 { (t - p0) / (p1 - p0) } else { 1.0 };
                let c0 = self.colors[i - 1] as u32;
                let c1 = self.colors[i] as u32;
                let lerp = |sh: u32| -> u32 {
                    let a = (c0 >> sh) & 0xff;
                    let b = (c1 >> sh) & 0xff;
                    (a as f32 + (b as f32 - a as f32) * f).round() as u32 & 0xff
                };
                return ((lerp(24) << 24) | (lerp(16) << 16) | (lerp(8) << 8) | lerp(0)) as i32;
            }
        }
        self.colors[n - 1]
    }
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
    /// `setShader(new BitmapShader(...))`, when one is installed.
    pub bitmap_shader: Option<BitmapShaderRef>,
    /// `setShader(new LinearGradient/RadialGradient(...))`, when one is installed.
    pub gradient: Option<GradientRef>,
    /// Custom-font registry key from the paint's typeface; 0 = platform.
    pub font_key: u32,
    /// Numeric typeface weight (100-900; 0 = unspecified) — Minikin
    /// weight matching for sans-serif-medium/-light typefaces.
    pub weight: u16,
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
    /// Malformed input — the pull-parser contract throws
    /// XmlPullParserException when the cursor reaches this event
    /// rather than silently truncating the document.
    Malformed { message: String },
}

/// One `XmlPullParser` event inside an [`HostState::Xml`] stream.
#[derive(Debug, Clone, PartialEq)]
pub enum XmlEvent {
    /// `XmlPullParser.START_DOCUMENT`.
    StartDocument,
    /// `XmlPullParser.START_TAG` for element at the given index.
    Start(usize),
    /// `XmlPullParser.TEXT` — compiled-xml CDATA content. Binary xml
    /// stores element text as CDATA chunks; data-driven apps parse their
    /// entire corpora through these events.
    Text(String),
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
        for t in &el.texts {
            events.push(XmlEvent::Text(t.clone()));
        }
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
    /// Per-slot generation counters: recycled slots bump their generation
    /// so stale handles (still held as raw integers in identity hashes and
    /// handle-keyed caches) decode to the wrong generation and read as dead
    /// instead of silently aliasing the recycled object. Handle layout when
    /// OVELO_GCMODERN is set: high 8 bits generation, low 24 bits slot+1.
    gens: Vec<u8>,
    /// Pseudo-field storage for `Obj::Str` handles: strings have no field
    /// map, but Android framework semantics attach marker state to
    /// CharSequence objects (selection spans on editables). Keyed by
    /// (handle, pseudo key); slot reuse is generation-guarded by the
    /// handle itself.
    str_pseudos: HashMap<(u32, u64), V>,
}

pub(crate) fn gmodern() -> bool {
    // Generational handles are the default: they close the stale-numeric-
    // handle corruption class (cont.589-591). OVELO_GCLEGACY opts back into
    // raw handles for bisection only.
    static G: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *G.get_or_init(|| std::env::var_os("OVELO_GCLEGACY").is_none())
}

/// Decode a handle into (slot_index, generation-valid) — without generations
/// the slot is the handle minus one.
pub(crate) fn decode_slot(h: u32, gens: &[u8]) -> Option<usize> {
    if h == 0 {
        return None;
    }
    if gmodern() {
        let slot = (h & 0x00ff_ffff) as usize;
        if slot == 0 || slot > gens.len() {
            return None;
        }
        if gens[slot - 1] != (h >> 24) as u8 {
            return None;
        }
        Some(slot - 1)
    } else if (h as usize) <= gens.len() {
        Some(h as usize - 1)
    } else {
        None
    }
}

/// Encode a slot index as a handle.
pub(crate) fn encode_handle(slot: usize, gens: &[u8]) -> u32 {
    if gmodern() {
        ((gens[slot] as u32) << 24) | (slot as u32 + 1)
    } else {
        slot as u32 + 1
    }
}

impl Heap {
    /// Iterate live objects for diagnostics.
    pub fn iter_objs(&self) -> impl Iterator<Item = &Obj> {
        self.objs.iter().filter_map(|o| o.as_ref())
    }

    /// Allocate; returns the handle (1-based; 0 is reserved for null).
    pub fn alloc(&mut self, o: Obj) -> u32 {
        // Provenance hunt (cont.5468): the translator/JNA failure keys on an
        // opaque host-backed Class object with EMPTY state — no represented
        // type anywhere. Host-form Class objects are only ever minted with
        // StrBuf state via class_obj, so an Empty one is corruption or a raw
        // allocation site. Catch it at the central funnel with a backtrace.
        static HOSTWATCH: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *HOSTWATCH.get_or_init(|| std::env::var_os("OVELO_HOSTWATCH").is_some()) {
            let wd = match &o {
                Obj::Host { desc, state, .. } => {
                    if desc == "Ljava/lang/Class;" && matches!(state, crate::value::HostState::Empty) {
                        Some("EMPTY-Class")
                    } else if desc == "Lcom/sun/jna/ToNativeConverter;" {
                        Some("host-IfConverter")
                    } else if desc == "Ljava/lang/Object;" && matches!(state, crate::value::HostState::Empty) {
                        Some("EMPTY-Object")
                    } else {
                        None
                    }
                }
                // An INSTANCE typed as a bare interface is impossible in
                // valid dex — catching its birth names the fabrication
                // site directly (cont.5468 cascaded-stub hunt).
                Obj::Instance { class_idx, .. } if *class_idx != u64::MAX => None,
                _ => None,
            };
            if let Some(tag) = wd {
                // Predict the handle (fresh-push path; boot-time heaps never
                // reach the overflow reuse branch) so probe output can be
                // correlated with downstream consumers of the object.
                eprintln!(
                    "[hostwatch] {tag} alloc h{}\n{}",
                    self.objs.len() + 1,
                    std::backtrace::Backtrace::force_capture()
                );
            }
        }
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
        // Experiment knob: never reuse freed slots. If the nondeterministic
        // type-confusion corruption is use-after-free via slot reuse, this
        // converts it into a distinct failure (dead-slot access) instead.
        static NOREUSE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*NOREUSE.get_or_init(|| std::env::var_os("OVELO_NOREUSE").is_some()) {
            // Experiment: OVELO_GC_OLDESTFIRST reuses the oldest freed slot
            // instead of the newest — if type-confusion corruption depends on
            // quick reuse of recently-freed slots, the pattern shifts.
            static OLDESTFIRST: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let h = if *OLDESTFIRST.get_or_init(|| std::env::var_os("OVELO_GC_OLDESTFIRST").is_some()) {
                if self.free.is_empty() {
                    None
                } else {
                    Some(self.free.remove(0))
                }
            } else {
                self.free.pop()
            };
            if let Some(h) = h {
                let slot = h as usize - 1;
                if gmodern() {
                    // Recycle: bump the generation so any stale handle still
                    // holding the previous generation decodes as dead.
                    self.gens[slot] = self.gens[slot].wrapping_add(1);
                    self.objs[slot] = Some(o);
                    return encode_handle(slot, &self.gens);
                }
                self.objs[slot] = Some(o);
                return h;
            }
        }
        // Fresh slots must stay within the 24-bit handle payload when
        // generations are active — beyond that, fall back to no reuse so a
        // slot overflow never corrupts the generation bits.
        if gmodern() && self.objs.len() >= 0x00ff_ffff {
            if let Some(h) = self.free.pop() {
                let slot = h as usize - 1;
                self.gens[slot] = self.gens[slot].wrapping_add(1);
                self.objs[slot] = Some(o);
                return encode_handle(slot, &self.gens);
            }
        }
        let newslot = self.objs.len();
        self.objs.push(Some(o));
        if gmodern() && self.gens.len() > newslot {
            // Slot position previously used and tail-truncated by the
            // sweep: the generation history survives in gens — continue it
            // so a stale handle from the truncated object's life still
            // mismatches instead of aliasing this fresh object.
            self.gens[newslot] = self.gens[newslot].wrapping_add(1);
        } else {
            // The generation table must cover every slot encode_handle can
            // index. A single push was not enough when the invariant
            // gens.len() + 1 == objs.len() had already been broken upstream
            // (observed as a fatal encode_handle bounds panic in the
            // AnkiDroid JNI byte-array path) — close any gap, and say so
            // once per boot when the gap is more than the normal one.
            let gap = (newslot + 1).saturating_sub(self.gens.len());
            if gap > 1 {
                eprintln!(
                    "[gens] invariant gap {gap} at newslot={newslot} gens_len={} objs_len={}",
                    self.gens.len(),
                    self.objs.len()
                );
            }
            while self.gens.len() <= newslot {
                self.gens.push(0);
            }
        }
        encode_handle(newslot, &self.gens)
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
            .filter_map(|(i, o)| o.as_ref().map(|_| encode_handle(i, &self.gens)))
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
        // Roots carry full handles — generational bits included. Decode and
        // validate each: a stale handle (generation mismatch) is NOT a root
        // for the recycled object, which is precisely the point.
        let mut wl: Vec<u32> = roots
            .into_iter()
            .chain(self.interned.values().copied())
            .filter(|&h| decode_slot(h, &self.gens).is_some())
            .collect();
        while let Some(h) = wl.pop() {
            let Some(i) = decode_slot(h, &self.gens) else {
                continue;
            };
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
                Some(Obj::Throwable { fields, .. }) => {
                    wl.extend(fields.values().filter_map(handle));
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
                                // Generational handles carry high bits —
                                // a raw `<= len` range check rejects every
                                // recycled-slot node as "out of range" and
                                // the child layer is swept while still
                                // displayed. Decode validates generation.
                                CanvasOp::Nested { node }
                                    if decode_slot(*node, &self.gens).is_some() =>
                                {
                                    Some(*node)
                                }
                                _ => None,
                            }));
                        }
                        // DOM nodes reference children/parent by handle —
                        // without tracing, a node reachable only through the
                        // tree is swept and its slot reused.
                        HostState::Dom { children, parent, .. } => {
                            wl.extend(children.iter().filter_map(handle));
                            wl.extend(handle(parent));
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
        let i = decode_slot(h, &self.gens)?;
        self.objs.get(i).and_then(|o| o.as_ref())
    }

    /// Borrow mutably.
    pub fn get_mut(&mut self, h: u32) -> Option<&mut Obj> {
        let i = decode_slot(h, &self.gens)?;
        self.objs.get_mut(i).and_then(|o| o.as_mut())
    }

    /// Allocate a non-interned string value. Runtime-produced Java
    /// strings are ordinary objects; only literals and explicit
    /// `String.intern()` are identity-canonicalized.
    pub fn alloc_str(&mut self, s: &str) -> u32 {
        self.alloc(Obj::Str(s.to_string()))
    }

    /// Read a pseudo field off a string object (side-table backed).
    pub fn str_pseudo_get(&self, h: u32, key: u64) -> Option<V> {
        self.str_pseudos.get(&(h, key)).copied()
    }

    /// Write a pseudo field on a string object (side-table backed).
    pub fn str_pseudo_set(&mut self, h: u32, key: u64, v: V) {
        self.str_pseudos.insert((h, key), v);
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

#[cfg(test)]
mod tests {
    use super::V;

    /// V::default_for pin (cont.7335): fresh field and array slots
    /// must carry the descriptor-correct typed zero — a width-typed
    /// default mismatch (e.g. long field defaulting to I32) corrupts
    /// every read before the first write.
    #[test]
    fn default_for_returns_descriptor_typed_zero() {
        assert!(matches!(V::default_for("J"), V::I64(0)));
        assert!(matches!(V::default_for("I"), V::I32(0)));
        assert!(matches!(V::default_for("Z"), V::I32(0)));
        assert!(matches!(V::default_for("B"), V::I32(0)));
        assert!(matches!(V::default_for("S"), V::I32(0)));
        assert!(matches!(V::default_for("C"), V::I32(0)));
        assert!(matches!(V::default_for("F"), V::F32(f) if f == 0.0));
        assert!(matches!(V::default_for("D"), V::F64(f) if f == 0.0));
        assert!(matches!(V::default_for("Ljava/lang/String;"), V::Ref(0)));
        assert!(matches!(V::default_for("[I"), V::Ref(0)));
    }

    /// PaintState::draw_argb pin (cont.7336): untinted paint draws its
    /// own color verbatim; a color-filter tint contributes its RGB
    /// with alpha MULTIPLIED by the paint alpha (PorterDuff SRC_IN
    /// semantics) — the alpha arithmetic is the classic off-by-one
    /// (255 vs 256 divisor) corruption source.
    #[test]
    fn paint_draw_argb_tint_alpha_multiplies() {
        use super::PaintState;
        let p = PaintState {
            argb: 0xFF112233u32 as i32,
            tint_argb: None,
            text_size: 0.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 0.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        };
        assert_eq!(p.draw_argb(), 0xFF112233u32 as i32, "untinted verbatim");
        // full-alpha tint over full-alpha paint: tint color, alpha intact
        let tinted = PaintState { tint_argb: Some(0xFF00FF00u32 as i32), ..PaintState {
            argb: 0xFF112233u32 as i32,
            tint_argb: None,
            text_size: 0.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 0.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        } };
        assert_eq!(tinted.draw_argb(), 0xFF00FF00u32 as i32, "full-alpha tint");
        // half-alpha paint + full-alpha tint: alpha halves (128*255/255=128)
        let half = PaintState { argb: 0x80112233u32 as i32, tint_argb: Some(0xFF00FF00u32 as i32), ..PaintState {
            argb: 0,
            tint_argb: None,
            text_size: 0.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 0.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        } };
        let got = half.draw_argb() as u32;
        assert_eq!(got >> 24, 128, "alpha multiplied");
        assert_eq!(got & 0x00FFFFFF, 0x00FF00, "rgb from tint");
    }

    fn grad(tile: u8) -> crate::value::GradientRef {
        let mut g = crate::value::GradientRef {
            kind: 1,
            geo: [0.0; 4],
            colors: [0; 8],
            positions: [0.0; 8],
            count: 3,
            has_pos: true,
            tile,
        };
        g.colors[0] = 0xFF00_0000u32 as i32; // opaque black
        g.colors[1] = 0x80FF_0000u32 as i32; // half red
        g.colors[2] = 0x0000_0000u32 as i32; // transparent
        g.positions[0] = 0.0;
        g.positions[1] = 0.5;
        g.positions[2] = 1.0;
        g
    }

    #[test]
    fn gradient_endpoints_clamp() {
        let g = grad(0);
        assert_eq!(g.color_at(-1.0) as u32, 0xFF00_0000, "before start = first stop");
        assert_eq!(g.color_at(0.0) as u32, 0xFF00_0000);
        assert_eq!(g.color_at(1.0) as u32, 0x0000_0000, "at end = last stop");
        assert_eq!(g.color_at(2.0) as u32, 0x0000_0000, "past end clamps");
    }

    #[test]
    fn gradient_midpoint_interpolates_per_channel() {
        let g = grad(0);
        let c = g.color_at(0.25) as u32;
        // halfway between opaque black and half-alpha red
        assert_eq!(c >> 24, 0xC0, "alpha lerp");
        assert_eq!((c >> 16) & 0xff, 0x80, "red lerp");
        assert_eq!(c & 0xffff, 0, "green/blue zero");
    }

    #[test]
    fn gradient_repeat_and_mirror_tile() {
        let rep = grad(1);
        assert_eq!(rep.color_at(1.25) as u32, rep.color_at(0.25) as u32, "repeat wraps");
        let mir = grad(2);
        assert_eq!(mir.color_at(1.25) as u32, mir.color_at(0.75) as u32, "mirror reflects");
    }

    #[test]
    fn gradient_even_spacing_without_positions() {
        let mut g = grad(0);
        g.has_pos = false;
        assert_eq!(g.color_at(0.5) as u32, 0x80FF_0000, "middle stop at t=0.5");
    }
}
