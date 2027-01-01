//! Font registry and glyph metric sources.
//!
//! Real faces are parsed with `ttf-parser` and shaped with `rustybuzz`; the
//! layout engine works against the [`GlyphSource`] trait so tests can inject
//! deterministic fakes. Android font fallback ordering is modeled as an
//! ordered [`FontSet`]: the first font containing the glyph wins.

use ovelo_error::{ErrorCategory, OveloError, Phase, Result};

fn err(cause: &str, detail: impl std::fmt::Display) -> OveloError {
    OveloError::new(ErrorCategory::ServiceMissing, Phase::Ui, cause).with_detail(detail.to_string())
}

enum FontBytes {
    Owned(Vec<u8>),
    Mapped(memmap2::Mmap),
}

impl FontBytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            Self::Mapped(map) => map,
        }
    }
}

fn shared_file_bytes(path: &std::path::Path) -> Option<std::sync::Arc<FontBytes>> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() == 0 {
        return None;
    }
    #[cfg(target_os = "macos")]
    if path.starts_with("/System/Library/Fonts") {
        #[allow(unsafe_code)]
        if let Ok(map) = unsafe { memmap2::Mmap::map(&file) } {
            return Some(std::sync::Arc::new(FontBytes::Mapped(map)));
        }
    }
    std::fs::read(path)
        .ok()
        .map(|bytes| std::sync::Arc::new(FontBytes::Owned(bytes)))
}

/// One font's metric/shaping interface, in output pixels.
pub trait GlyphSource {
    /// Font family name for diagnostics.
    fn name(&self) -> &str;
    /// Horizontal advance for `c` at `size_px`, or `None` when the font has
    /// no glyph for it (triggers fallback).
    fn advance_for(&self, c: char, size_px: f32) -> Option<f32>;
    /// Whether the face is bold-weight — the bold run picker prefers
    /// these faces (Android's weight-matching fallback).
    fn is_bold(&self) -> bool {
        false
    }
    /// Numeric font weight (100-900, 400 = regular) — the weight-matched
    /// picker prefers faces closest to the requested weight. Derived
    /// from boldness for fonts without a finer declaration.
    fn weight(&self) -> u16 {
        if self.is_bold() {
            700
        } else {
            400
        }
    }
    /// Line ascent at `size_px`.
    fn ascent(&self, size_px: f32) -> f32;
    /// Line descent at `size_px` (positive downward).
    fn descent(&self, size_px: f32) -> f32;
    /// Shaped per-cluster advances (cluster byte offset, px advance) for
    /// `text`, when the font supports shaping. `None` = no shaping; layout
    /// then uses `advance_for` per char.
    fn shaped_advances(&self, _text: &str, _size_px: f32) -> Option<Vec<(usize, f32)>> {
        None
    }
    /// Raster coverage for `c`, or `None` when the font can't rasterize
    /// or doesn't cover the char (triggers fallback).
    /// `ymin` follows fontdue's font-coordinate convention: distance from
    /// the baseline to the bitmap's bottom edge, positive above baseline.
    fn raster_for(&self, _c: char, _size_px: f32) -> Option<GlyphBmp> {
        None
    }
    /// Shaped, positioned glyph run for `text` in direction `rtl`
    /// (ligatures, mark placement resolved by the shaper), or `None`
    /// when the font can't shape/rasterize.
    fn shaped_glyphs(&self, _text: &str, _rtl: bool, _size_px: f32) -> Option<Vec<ShapedGlyph>> {
        None
    }
    /// Whether [`GlyphSource::shaped_glyphs`] can produce a run — lets
    /// callers pick between the shaped path and per-char fallback
    /// without rasterizing to find out. The default probes
    /// `shaped_glyphs` once; implementations with a cheaper test should
    /// override.
    fn can_shape_glyphs(&self) -> bool {
        self.shaped_glyphs("", false, 1.0).is_some()
    }
}

/// App-provided font bytes registry (APK assets/resources/files loaded
/// through Typeface.createFrom*). Keys are 1-based; 0 means "no custom
/// font". Bytes live behind a global mutex because dex worker threads
/// register while the UI thread rasterizes.
static CUSTOM_FONT_BYTES: std::sync::Mutex<Vec<std::sync::Arc<FontBytes>>> =
    std::sync::Mutex::new(Vec::new());

/// Register app-bundled font bytes; returns the key (nonzero) or 0 when
/// the bytes do not parse as a font face.
pub fn register_custom_font(bytes: &[u8]) -> u32 {
    if bytes.is_empty() {
        return 0;
    }
    // Content-deduplicated: view lanes resolve font resources lazily on
    // every info rebuild, and re-registering the same bytes must not
    // grow the registry or lose the constructed-face cache.
    let hash = {
        use std::hash::Hasher;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        h.write(bytes);
        h.finish()
    };
    {
        let reg = CUSTOM_FONT_BYTES.lock().unwrap();
        for (i, arc) in reg.iter().enumerate() {
            if arc.as_slice().len() == bytes.len() && arc.as_slice() == bytes {
                return (i + 1) as u32;
            }
        }
        let _ = hash;
    }
    let arc = std::sync::Arc::new(FontBytes::Owned(bytes.to_vec()));
    if TtfFont::from_arc(arc.clone(), 0).is_err() {
        return 0;
    }
    let mut reg = CUSTOM_FONT_BYTES.lock().unwrap();
    reg.push(arc);
    reg.len() as u32
}

thread_local! {
    /// Per-thread constructed-face cache: registration and rasterization
    /// can happen on different threads, so only the bytes are global.
    static CUSTOM_FACE_CACHE: std::cell::RefCell<std::collections::HashMap<u32, std::rc::Rc<TtfFont>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn custom_face_cached(key: u32) -> Option<std::rc::Rc<TtfFont>> {
    if key == 0 {
        return None;
    }
    if let Some(f) = CUSTOM_FACE_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(f);
    }
    let arc = {
        let reg = CUSTOM_FONT_BYTES.lock().unwrap();
        reg.get(key as usize - 1).cloned()
    }?;
    let face = std::rc::Rc::new(TtfFont::from_arc(arc, 0).ok()?);
    CUSTOM_FACE_CACHE.with(|c| c.borrow_mut().insert(key, face.clone()));
    Some(face)
}

/// One glyph of a shaped run: coverage bitmap plus pen position data in px.
#[derive(Clone)]
pub struct ShapedGlyph {
    /// Rasterized coverage (rasterize_indexed). `w`/`h` may be 0 (space, marks).
    pub bmp: GlyphBmp,
    /// Pen advance after this glyph.
    pub x_adv: f32,
    /// Offset from the pen origin.
    pub x_off: f32,
    /// Baseline lift (positive = above baseline).
    pub y_off: f32,
}

/// A rasterized glyph: 8-bit coverage bitmap plus placement metrics.
#[derive(Clone)]
pub struct GlyphBmp {
    /// Left edge offset from the pen origin (may be negative).
    pub xmin: i32,
    /// Bottom edge offset from the baseline (positive = above).
    pub ymin: i32,
    /// Bitmap width px.
    pub w: usize,
    /// Bitmap height px.
    pub h: usize,
    /// Row-major coverage, `w * h` bytes.
    pub cov: std::sync::Arc<[u8]>,
}

type RasterCache = std::sync::Mutex<(std::collections::HashMap<(u16, u32), GlyphBmp>, usize)>;
type CoverageCache = std::sync::Mutex<std::collections::HashMap<char, Option<u16>>>;
type AdvanceCache = std::sync::Mutex<std::collections::HashMap<(char, u32), Option<f32>>>;
/// Shaping is deterministic per (text, size): re-parsing the face and
/// rebuilding the rustybuzz face on every call was the runtime's top
/// non-interpreter hot spot (sampled during typing — ttf_parser matched
/// the interpreter core). Cache shaped results; usage is heavily
/// repetitive (chrome labels redraw every frame).
type ShapeCache = std::sync::Mutex<std::collections::HashMap<(String, u32), std::sync::Arc<Vec<(usize, f32)>>>>;
type ShapedGlyphsCache = std::sync::Mutex<std::collections::HashMap<(String, bool, u32), std::sync::Arc<Vec<ShapedGlyph>>>>;

/// A TTF/OTF face backed by shared file bytes; `ttf_parser::Face` is rebuilt
/// per call (cheap table lookup, no self-referential struct needed).
pub struct TtfFont {
    bytes: std::sync::Arc<FontBytes>,
    name: String,
    /// Rasterizer face (fontdue) — built lazily on first use: fontdue
    /// eagerly parses every glyph outline at construction, which
    /// multi-GBs the process when a font directory is scanned.
    fd: std::sync::OnceLock<Option<fontdue::Font>>,
    raster_cache: RasterCache,
    coverage_cache: CoverageCache,
    advance_cache: AdvanceCache,
    shape_cache: ShapeCache,
    shaped_glyphs_cache: ShapedGlyphsCache,
    /// Face index inside a `.ttc` collection (0 for plain `ttf`/`otf`).
    index: u32,
    /// OS/2 weight class captured at construction — `weight()` otherwise
    /// re-parsed the whole face on every call, and `FontSet::for_weight`
    /// sorts by weight on every text measure: dense text screens re-parsed
    /// every font thousands of times per second (z147 sample: the entire
    /// layout cost was `Face::parse` inside the sort comparator).
    weight: u16,
}

impl TtfFont {
    /// Parse font bytes (`ttf`, `otf`; for a `.ttc` collection pick the
    /// face with [`Self::from_bytes_at`]).
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::from_bytes_at(bytes, 0)
    }

    /// Parse face `index` of a font file or TrueType collection.
    pub fn from_bytes_at(bytes: &[u8], index: u32) -> Result<Self> {
        Self::from_arc(
            std::sync::Arc::new(FontBytes::Owned(bytes.to_vec())),
            index,
        )
    }

    /// Same as [`Self::from_bytes_at`] but shares the file bytes
    /// between faces — a `.ttc` registered per-face otherwise carries
    /// one full copy of the collection each.
    fn from_arc(bytes: std::sync::Arc<FontBytes>, index: u32) -> Result<Self> {
        let face =
            ttf_parser::Face::parse(bytes.as_slice(), index).map_err(|e| err("ui.font.parse", e))?;
        if face.is_variable() {
            // Variable fonts need instance pinning for deterministic layout;
            // reject until pinning is implemented.
            return Err(err(
                "ui.font.variable",
                face.names()
                    .into_iter()
                    .find(|n| n.name_id == ttf_parser::name_id::FAMILY)
                    .and_then(|n| n.to_string())
                    .unwrap_or_default(),
            ));
        }
        let name = face
            .names()
            .into_iter()
            .find(|n| n.name_id == ttf_parser::name_id::FAMILY)
            .and_then(|n| n.to_string())
            .unwrap_or_else(|| "unnamed".into());
        let weight = face.weight().to_number();
        Ok(Self {
            bytes,
            name,
            weight,
            fd: std::sync::OnceLock::new(),
            raster_cache: std::sync::Mutex::new((std::collections::HashMap::new(), 0)),
            coverage_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            advance_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            shape_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            shaped_glyphs_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            index,
        })
    }

    /// fontdue rasterizer face, built on first call.
    fn fd(&self) -> Option<&fontdue::Font> {
        self.fd
            .get_or_init(|| {
                fontdue::Font::from_bytes(
                    self.bytes.as_slice(),
                    fontdue::FontSettings {
                        scale: 100.0,
                        collection_index: self.index,
                        ..fontdue::FontSettings::default()
                    },
                )
                .ok()
            })
            .as_ref()
    }

    fn face(&self) -> ttf_parser::Face<'_> {
        // Invariant: bytes were parse-checked in from_bytes_at.
        ttf_parser::Face::parse(self.bytes.as_slice(), self.index)
            .expect("font parsed at registration")
    }

    fn coverage_glyph(&self, c: char) -> Option<u16> {
        if let Some(hit) = self.coverage_cache.lock().expect("coverage cache").get(&c).copied() {
            return hit;
        }
        let hit = self.face().glyph_index(c).map(|g| g.0);
        let mut cache = self.coverage_cache.lock().expect("coverage cache");
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.insert(c, hit);
        hit
    }

    fn rasterize_indexed_cached(&self, glyph_id: u16, size_px: f32) -> GlyphBmp {
        const CACHE_CAP: usize = 1024 * 1024;
        let key = (glyph_id, size_px.to_bits());
        if let Some(bmp) = self.raster_cache.lock().expect("raster cache").0.get(&key).cloned() {
            return bmp;
        }
        let fd = self.fd().expect("caller checked rasterizer availability");
        let (m, cov) = fd.rasterize_indexed(glyph_id, size_px);
        let bmp = GlyphBmp {
            xmin: m.xmin,
            ymin: m.ymin,
            w: m.width,
            h: m.height,
            cov: cov.into(),
        };
        if bmp.cov.len() <= CACHE_CAP {
            let mut cache = self.raster_cache.lock().expect("raster cache");
            if cache.0.len() >= 2048 || cache.1 + bmp.cov.len() > CACHE_CAP {
                cache.0.clear();
                cache.1 = 0;
            }
            if cache.0.insert(key, bmp.clone()).is_none() {
                cache.1 += bmp.cov.len();
            }
        }
        bmp
    }

    /// Shape `text` with rustybuzz; returns per-cluster advances in px.
    /// Falls back to raw cmap advances when shaping yields no glyphs.
    pub fn shape(&self, text: &str, size_px: f32) -> Vec<(usize, f32)> {
        let key = (text.to_string(), size_px.to_bits());
        if let Some(hit) = self.shape_cache.lock().expect("shape cache").get(&key).cloned() {
            return (*hit).clone();
        }
        let out = self.shape_uncached(text, size_px);
        let mut cache = self.shape_cache.lock().expect("shape cache");
        if cache.len() >= 2048 {
            cache.clear();
        }
        cache.insert(key, std::sync::Arc::new(out.clone()));
        out
    }

    fn shape_glyphs_impl(&self, text: &str, rtl: bool, size_px: f32) -> Option<Vec<ShapedGlyph>> {
        self.fd()?;
        let upm = self.face().units_per_em() as f32;
        let scale = size_px / upm;
        let rb_face = rustybuzz::Face::from_slice(self.bytes.as_slice(), self.index)
            .expect("font parsed at registration");
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        buf.set_direction(if rtl {
            rustybuzz::Direction::RightToLeft
        } else {
            rustybuzz::Direction::LeftToRight
        });
        let glyph_buf = rustybuzz::shape(&rb_face, &[], buf);
        let mut out = Vec::new();
        for (info, pos) in glyph_buf
            .glyph_infos()
            .iter()
            .zip(glyph_buf.glyph_positions())
        {
            out.push(ShapedGlyph {
                bmp: self.rasterize_indexed_cached(info.glyph_id as u16, size_px),
                x_adv: pos.x_advance as f32 * scale,
                x_off: pos.x_offset as f32 * scale,
                y_off: pos.y_offset as f32 * scale,
            });
        }
        Some(out)
    }

    fn shape_uncached(&self, text: &str, size_px: f32) -> Vec<(usize, f32)> {
        let upm = self.face().units_per_em() as f32;
        let scale = size_px / upm;
        let rb_face = rustybuzz::Face::from_slice(self.bytes.as_slice(), self.index)
            .expect("font parsed at registration");
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        let glyph_buf = rustybuzz::shape(&rb_face, &[], buf);
        let mut out: Vec<(usize, f32)> = Vec::new();
        for (info, pos) in glyph_buf
            .glyph_infos()
            .iter()
            .zip(glyph_buf.glyph_positions())
        {
            out.push((info.cluster as usize, pos.x_advance as f32 * scale));
        }
        out
    }
}

impl GlyphSource for TtfFont {
    fn is_bold(&self) -> bool {
        self.weight >= 700
    }
    fn weight(&self) -> u16 {
        self.weight
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn advance_for(&self, c: char, size_px: f32) -> Option<f32> {
        let key = (c, size_px.to_bits());
        if let Some(hit) = self.advance_cache.lock().expect("advance cache").get(&key).copied() {
            return hit;
        }
        let hit = (|| {
            let face = self.face();
            let gid = face.glyph_index(c)?;
            let upm = face.units_per_em() as f32;
            let adv = face.glyph_hor_advance(gid)? as f32;
            Some(adv * size_px / upm)
        })();
        let mut cache = self.advance_cache.lock().expect("advance cache");
        if cache.len() >= 8192 {
            cache.clear();
        }
        cache.insert(key, hit);
        hit
    }
    fn ascent(&self, size_px: f32) -> f32 {
        let face = self.face();
        face.ascender() as f32 * size_px / face.units_per_em() as f32
    }
    fn descent(&self, size_px: f32) -> f32 {
        let face = self.face();
        -face.descender() as f32 * size_px / face.units_per_em() as f32
    }
    fn shaped_advances(&self, text: &str, size_px: f32) -> Option<Vec<(usize, f32)>> {
        Some(self.shape(text, size_px))
    }
    fn raster_for(&self, c: char, size_px: f32) -> Option<GlyphBmp> {
        // fontdue falls back to .notdef for missing chars — check coverage
        // first so FontSet::raster can continue down the fallback chain.
        self.coverage_glyph(c)?;
        let fd = self.fd()?;
        Some(self.rasterize_indexed_cached(fd.lookup_glyph_index(c), size_px))
    }
    fn shaped_glyphs(&self, text: &str, rtl: bool, size_px: f32) -> Option<Vec<ShapedGlyph>> {
        let key = (text.to_string(), rtl, size_px.to_bits());
        if let Some(hit) = self.shaped_glyphs_cache.lock().expect("shaped glyphs cache").get(&key).cloned() {
            return Some((*hit).clone());
        }
        let out = self.shape_glyphs_impl(text, rtl, size_px)?;
        let mut cache = self.shaped_glyphs_cache.lock().expect("shaped glyphs cache");
        if cache.len() >= 1024 {
            cache.clear();
        }
        cache.insert(key, std::sync::Arc::new(out.clone()));
        Some(out)
    }


    fn can_shape_glyphs(&self) -> bool {
        self.fd().is_some()
    }
}

/// Split `text` into visual-order bidi runs: `(byte range, is_rtl)`.
fn bidi_runs(text: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    let info = unicode_bidi::BidiInfo::new(text, None);
    let mut out = Vec::new();
    for para in &info.paragraphs {
        let (levels, runs) = info.visual_runs(para, para.range.clone());
        for r in runs {
            out.push((r.clone(), levels[r.start].is_rtl()));
        }
    }
    out
}

/// NFC-compose `s` (canonical composition: a base char plus its
/// combining marks folds into the precomposed form where one exists).
fn nfc_str(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfc().collect()
}

/// Mark/ZWJ chars that must stay in their base char's font run (the
/// common combining blocks — enough for cluster-joined shaping).
fn is_combining(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF
        | 0x05C1..=0x05C2 | 0x0610..=0x061A | 0x064B..=0x065F | 0x0670
        | 0x06D6..=0x06ED | 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E
        | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x200D
        | 0x20D0..=0x20FF | 0x3099..=0x309A | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F
        // Hangul conjoining jamo vowels and final consonants (V/T) join
        // the leading consonant's cluster so NFC can compose the
        // syllable — treating them as separate clusters desyncs the
        // composed/orig char-count mapping.
        | 0x1160..=0x11FF | 0xD7B0..=0xD7FB)
}

/// Ordered fallback font set. Lookup walks in registration order.
#[derive(Default)]
pub struct FontSet {
    fonts: Vec<std::rc::Rc<dyn GlyphSource>>,
}

impl FontSet {
    /// Empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a font; earlier registrations win for shared glyphs.
    pub fn push(&mut self, f: Box<dyn GlyphSource>) {
        self.fonts.push(std::rc::Rc::from(f));
    }

    /// Bold-preferred view of the set: bold faces first, then the
    /// remaining faces for glyph fallback — Android prefers a matching
    /// weight but still falls back across faces. Returns the plain set
    /// when `bold` is false or no bold face is registered (Minikin would
    /// synthesize; without a bold face the regular outline is the
    /// honest render).
    pub fn for_bold(&self, bold: bool) -> FontSet {
        if !bold {
            return FontSet { fonts: self.fonts.clone() };
        }
        let mut b: Vec<std::rc::Rc<dyn GlyphSource>> = Vec::with_capacity(self.fonts.len());
        let mut r: Vec<std::rc::Rc<dyn GlyphSource>> = Vec::new();
        for f in &self.fonts {
            if f.is_bold() {
                b.push(f.clone());
            } else {
                r.push(f.clone());
            }
        }
        if b.is_empty() {
            return FontSet { fonts: self.fonts.clone() };
        }
        b.extend(r);
        FontSet { fonts: b }
    }

    /// Weight-matched view of the set: faces ordered by closeness to
    /// `target` (400 = regular, 500 = medium, 700 = bold) — Minikin's
    /// weight-matching fallback, so a `sans-serif-medium` request picks
    /// Roboto Medium over Regular and a bold request picks Bold. On
    /// ties the heavier face wins (AOSP prefers bolder over lighter
    /// when both are equidistant). Weight 400 with no better match is
    /// exactly the plain set — zero cost for the common case.
    pub fn for_weight(&self, target: u16) -> FontSet {
        if target == 400 {
            return FontSet { fonts: self.fonts.clone() };
        }
        let mut idx: Vec<usize> = (0..self.fonts.len()).collect();
        idx.sort_by_key(|&i| {
            let w = self.fonts[i].weight();
            let d = (w as i32 - target as i32).abs();
            // Tie-break: heavier face first — negate so smaller key wins.
            (d, -(w as i32))
        });
        // A perfectly-ordered set needs no work.
        if idx.iter().enumerate().all(|(a, &b)| a == b) {
            return FontSet { fonts: self.fonts.clone() };
        }
        FontSet {
            fonts: idx.iter().map(|&i| self.fonts[i].clone()).collect(),
        }
    }

    /// Custom-typeface view of the set: the app-provided face first,
    /// then the platform chain for glyph fallback — Minikin's exact
    /// family+fallback semantics. Key 0 (or unparseable bytes) is the
    /// plain set.
    pub fn for_custom(&self, key: u32) -> FontSet {
        match custom_face_cached(key) {
            Some(f) => {
                let mut v: Vec<std::rc::Rc<dyn GlyphSource>> = vec![f];
                v.extend(self.fonts.iter().cloned());
                FontSet { fonts: v }
            }
            None => FontSet { fonts: self.fonts.clone() },
        }
    }

    /// Load one font file, registering every face of a collection.
    /// Missing/unparseable files are skipped like directory entries.
    pub fn load_file(&mut self, path: &str) -> usize {
        let Some(bytes) = shared_file_bytes(std::path::Path::new(path)) else {
            return 0;
        };
        let faces = ttf_parser::fonts_in_collection(bytes.as_slice()).unwrap_or(1).max(1);
        let mut n = 0;
        for i in 0..faces {
            if let Ok(f) = TtfFont::from_arc(bytes.clone(), i) {
                if f.name.starts_with('.') {
                    continue;
                }
                self.fonts.push(std::rc::Rc::new(f));
                n += 1;
            }
        }
        n
    }

    /// Scan directories for `.ttf`/`.otf`/`.ttc` files, registering
    /// parseable fonts — every face of a `.ttc` collection is registered.
    /// On macOS callers pass `/System/Library/Fonts`,
    /// `/System/Library/Fonts/Supplemental`, `/Library/Fonts`. Missing dirs
    /// are skipped; unparsable files are skipped, not fatal.
    pub fn load_dirs(&mut self, dirs: &[&str]) -> usize {
        let mut n = 0;
        for d in dirs {
            let Ok(rd) = std::fs::read_dir(d) else {
                continue;
            };
            for e in rd.flatten() {
                let p = e.path();
                let ok = p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("ttf")
                        || e.eq_ignore_ascii_case("otf")
                        || e.eq_ignore_ascii_case("ttc")
                });
                if !ok {
                    continue;
                }
                let Some(bytes) = shared_file_bytes(&p) else {
                    continue;
                };
                let faces = ttf_parser::fonts_in_collection(bytes.as_slice()).unwrap_or(1).max(1);
                for i in 0..faces {
                    if let Ok(f) = TtfFont::from_arc(bytes.clone(), i) {
                        // ".LastResort" (macOS placeholder font) claims
                        // coverage for every char and draws tofu boxes —
                        // never let it win the fallback race.
                        if f.name.starts_with('.') {
                            continue;
                        }
                        self.fonts.push(std::rc::Rc::new(f));
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// First font covering `c` (fallback order), else `None`.
    pub fn font_for(&self, c: char, size_px: f32) -> Option<&dyn GlyphSource> {
        self.fonts
            .iter()
            .map(|f| f.as_ref())
            .find(|f| f.advance_for(c, size_px).is_some())
    }

    /// Raster `c` via fallback order (first font with coverage wins).
    pub fn raster(&self, c: char, size_px: f32) -> Option<GlyphBmp> {
        self.fonts.iter().find_map(|f| f.raster_for(c, size_px))
    }

    /// NFC-compose one base+marks cluster when the run's font covers
    /// every char of the composed form; otherwise keep it decomposed so
    /// already-covered chars still draw (design: a run composes because
    /// SOME cluster needs it — clusters that don't are left alone).
    fn composed_cluster(&self, cl: &str, i: usize, size_px: f32) -> String {
        let comp = nfc_str(cl);
        if comp != cl
            && comp
                .chars()
                .all(|cc| self.fonts[i].advance_for(cc, size_px).is_some())
        {
            comp
        } else {
            cl.to_string()
        }
    }

    /// Per-cluster composition of a compose-flagged run; also returns
    /// each cluster's composed char count (callers map advances from
    /// composed chars back onto the original chars).
    fn compose_sub(&self, orig: &str, i: usize, size_px: f32) -> (String, Vec<usize>) {
        let mut out = String::with_capacity(orig.len());
        let mut lens = Vec::new();
        let mut byte0 = 0usize;
        let mut olen = 0usize;
        for (b, c) in orig.char_indices() {
            if is_combining(c) && olen > 0 {
                olen += 1;
                continue;
            }
            if olen > 0 {
                let cl = self.composed_cluster(&orig[byte0..b], i, size_px);
                lens.push(cl.chars().count());
                out.push_str(&cl);
            }
            byte0 = b;
            olen = 1;
        }
        if olen > 0 {
            let cl = self.composed_cluster(&orig[byte0..], i, size_px);
            lens.push(cl.chars().count());
            out.push_str(&cl);
        }
        (out, lens)
    }

    /// Shaped, positioned glyph run for `text`, itemized like Minikin:
    /// BiDi `visual_runs` first, then each bidi run split into maximal
    /// consecutive same-font sub-runs and shaped by its own font, so
    /// digits keep their order inside RTL text and each char draws in
    /// the font [`FontSet::advance`] measures it with. Chars no font
    /// covers take a half-em advance and no bitmap (`.notdef` rendering
    /// is a later layer). `None` only when no fonts are registered.
    pub fn shaped_run(&self, text: &str, size_px: f32) -> Option<Vec<ShapedGlyph>> {
        if self.fonts.is_empty() {
            return None;
        }
        let mut out = Vec::new();
        for (range, fi, rtl, compose) in self.itemize(text, size_px) {
            let owned;
            let sub: &str = if compose {
                owned = match fi {
                    Some(i) => self.compose_sub(&text[range], i, size_px).0,
                    None => text[range].to_string(),
                };
                &owned
            } else {
                &text[range]
            };
            self.shape_subrun(sub, fi, rtl, size_px, &mut out);
        }
        Some(out)
    }

    /// Itemize `text` Minikin-style: bidi visual runs, each split into
    /// maximal consecutive same-font sub-runs emitted in visual order
    /// (reversed inside RTL runs). Combining marks stay with their base
    /// char's font run so they keep anchor context. Returns
    /// `(byte range in text, font index, rtl, compose)` per sub-run —
    /// `compose` flags runs whose text must be NFC-composed before
    /// shaping (the run's font covers the precomposed form but not the
    /// bare mark).
    fn itemize(
        &self,
        text: &str,
        size_px: f32,
    ) -> Vec<(std::ops::Range<usize>, Option<usize>, bool, bool)> {
        let mut out = Vec::new();
        for (run, rtl) in bidi_runs(text) {
            let base = run.start;
            let sub = &text[run];
            let mut segs: Vec<(std::ops::Range<usize>, Option<usize>, bool)> = Vec::new();
            let mut start = 0usize;
            let mut cluster_start = 0usize;
            let mut cur: Option<usize> = None;
            let mut started = false;
            let mut compose = false;
            for (b, c) in sub.char_indices() {
                if is_combining(c) && started {
                    // A mark joins the run when the current font covers
                    // it. Otherwise prefer NFC: when composing the run
                    // with the mark yields chars the current font covers
                    // (e.g. a precomposed form), keep it and compose at
                    // shape time so the accent lands on the base glyph
                    // rather than drawing as .notdef or splitting off to
                    // another font without anchor context. Only the tail
                    // cluster (last base char + marks since) can affect
                    // this mark's composition, so compose just that —
                    // re-composing the whole segment is quadratic.
                    let covered_here =
                        cur.is_some_and(|i| self.fonts[i].advance_for(c, size_px).is_some());
                    if covered_here {
                        continue;
                    }
                    if cur.is_some_and(|i| {
                        let mut scratch = String::with_capacity(b - cluster_start + c.len_utf8());
                        scratch.push_str(&sub[cluster_start..b]);
                        scratch.push(c);
                        let comp = nfc_str(&scratch);
                        comp != scratch
                            && comp
                                .chars()
                                .all(|cc| self.fonts[i].advance_for(cc, size_px).is_some())
                    }) {
                        compose = true;
                        continue;
                    }
                    if self.font_index_for(c, size_px).is_none() {
                        // Nothing covers the mark: keep it with the base
                        // char (it draws as .notdef either way).
                        continue;
                    }
                }
                cluster_start = b;
                let fi = self.font_index_for(c, size_px);
                if !started {
                    cur = fi;
                    started = true;
                } else if fi != cur {
                    segs.push((start..b, cur, compose));
                    start = b;
                    cur = fi;
                    compose = false;
                }
            }
            if started {
                segs.push((start..sub.len(), cur, compose));
            }
            if rtl {
                segs.reverse();
            }
            for (r, fi, comp) in segs {
                out.push((base + r.start..base + r.end, fi, rtl, comp));
            }
        }
        out
    }

    /// Index of the first font covering `c`, else `None`.
    fn font_index_for(&self, c: char, size_px: f32) -> Option<usize> {
        self.fonts
            .iter()
            .position(|f| f.advance_for(c, size_px).is_some())
    }

    /// Shape `text` with font `fi` (or draw nothing-covered when `None`),
    /// appending to `out`. `rtl` is the containing bidi run's direction.
    fn shape_subrun(
        &self,
        text: &str,
        fi: Option<usize>,
        rtl: bool,
        size_px: f32,
        out: &mut Vec<ShapedGlyph>,
    ) {
        if let Some(i) = fi {
            if self.fonts[i].can_shape_glyphs() {
                if let Some(gs) = self.fonts[i].shaped_glyphs(text, rtl, size_px) {
                    out.extend(gs);
                    return;
                }
            }
        }
        // Per-char fallback: draw each char's own bitmap at its own
        // advance. Shaped cluster advances are NOT usable here — the
        // per-char bitmaps are not the shaped glyphs, so a ligature's
        // member drawn at the leader's summed width would overlap the
        // next glyph. char_advances measures the same per-char widths.
        for c in text.chars() {
            // Walk the whole fallback chain: the run's font may cover the
            // char but be unable to rasterize (or shape) it.
            let bmp = self.raster(c, size_px).unwrap_or(GlyphBmp {
                xmin: 0,
                ymin: 0,
                w: 0,
                h: 0,
                cov: Vec::new().into(),
            });
            out.push(ShapedGlyph {
                bmp,
                x_adv: self.advance(c, size_px),
                x_off: 0.0,
                y_off: 0.0,
            });
        }
    }

    /// Advance of `c` via fallback ordering; missing glyphs take the last
    /// font's `.notdef`-style estimate (half em) so layout stays total.
    pub fn advance(&self, c: char, size_px: f32) -> f32 {
        self.font_for(c, size_px)
            .and_then(|f| f.advance_for(c, size_px))
            .unwrap_or(size_px * 0.5)
    }

    /// Line metrics from the primary (first) font — maxing across the
    /// whole fallback set lets one font with an oversized ascender
    /// (system emoji/symbol fonts) inflate every line's height.
    pub fn metrics(&self, size_px: f32) -> (f32, f32) {
        self.fonts
            .first()
            .map(|f| (f.ascent(size_px), f.descent(size_px)))
            .unwrap_or((size_px * 0.9, size_px * 0.25))
    }

    /// Primary-face line metrics (ascent positive upward, descent
    /// positive downward) at `size_px` — what `Paint.getFontMetrics`
    /// must report so text layout reserves the same vertical space the
    /// rasterizer actually occupies. Falls back to the proportional
    /// Roboto-ish shape only when no font is registered at all.
    pub fn line_metrics(&self, size_px: f32) -> (f32, f32) {
        match self.fonts.first() {
            Some(f) => (f.ascent(size_px), f.descent(size_px)),
            None => (size_px * 0.8, size_px * 0.25),
        }
    }

    /// Per-char advances for `text`, itemized the same way
    /// [`FontSet::shaped_run`] draws it: each bidi/font sub-run is
    /// NFC-composed and shaped by its own font, cluster advances land
    /// on the cluster's leading original char, other members take 0,
    /// and a font that can't produce shaped glyphs falls back to
    /// per-char advances (what shape_subrun draws) — so measured width
    /// equals drawn width.
    pub fn char_advances(&self, text: &str, size_px: f32) -> Vec<f32> {
        let mut byte_to_ci = vec![usize::MAX; text.len() + 1];
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        for (ci, (b, _)) in chars.iter().enumerate() {
            byte_to_ci[*b] = ci;
        }
        let n = chars.len();
        let mut out: Vec<Option<f32>> = vec![None; n];
        for (range, fi, _rtl, compose) in self.itemize(text, size_px) {
            let orig = &text[range.clone()];
            let owned;
            let sub: &str;
            // Per-cluster composed lengths (one entry per orig cluster)
            // when the run composes — the same calls shape_subrun's
            // text went through.
            let clens: Vec<usize>;
            if compose {
                match fi {
                    Some(i) => {
                        let c = self.compose_sub(orig, i, size_px);
                        owned = c.0;
                        clens = c.1;
                    }
                    None => {
                        owned = orig.to_string();
                        clens = Vec::new();
                    }
                }
                sub = &owned;
            } else {
                sub = orig;
                clens = Vec::new();
            }
            // Advances per composed char first.
            let cchars: Vec<char> = sub.chars().collect();
            let mut comp_adv: Vec<Option<f32>> = vec![None; cchars.len()];
            if let Some(i) = fi {
                // Shape only when the font can also draw the shaped
                // run; shape_subrun's per-char fallback measures
                // advance_for.
                match if self.fonts[i].can_shape_glyphs() {
                    self.fonts[i].shaped_advances(sub, size_px)
                } else {
                    None
                } {
                    Some(glyphs) => {
                        let mut byte_to_cci = vec![usize::MAX; sub.len() + 1];
                        for (cci, (b, _)) in sub.char_indices().enumerate() {
                            byte_to_cci[b] = cci;
                        }
                        let mut leaders: Vec<usize> = Vec::new();
                        let mut sums: std::collections::HashMap<usize, f32> =
                            std::collections::HashMap::new();
                        for (byte, adv) in glyphs {
                            let cci = byte_to_cci.get(byte).copied().unwrap_or(usize::MAX);
                            if cci >= cchars.len() {
                                continue;
                            }
                            if !sums.contains_key(&cci) {
                                leaders.push(cci);
                            }
                            *sums.entry(cci).or_insert(0.0) += adv;
                        }
                        leaders.sort_unstable();
                        for (k, &cci) in leaders.iter().enumerate() {
                            comp_adv[cci] = Some(sums[&cci]);
                            let end = leaders.get(k + 1).copied().unwrap_or(cchars.len());
                            for m in comp_adv.iter_mut().take(end).skip(cci + 1) {
                                // Non-leader chars drew no advance of
                                // their own — the shaper folded them
                                // into the leader's cluster.
                                *m = Some(0.0);
                            }
                        }
                    }
                    None => {
                        for (cci, &c) in cchars.iter().enumerate() {
                            comp_adv[cci] = self.fonts[i].advance_for(c, size_px);
                        }
                    }
                }
            }
            // Expand onto the original chars: split `orig` into
            // base+marks clusters — each maps to a fixed span of
            // composed chars — and land the span's summed advance on
            // the cluster's first original char.
            let mut spans: Vec<(usize, usize, usize, usize)> = Vec::new();
            {
                let mut start_ci = 0usize; // cluster start, orig chars
                let mut olen = 0usize; // orig chars in the cluster
                let mut cs = 0usize; // composed chars consumed
                for (ci, (_b, c)) in orig.char_indices().enumerate() {
                    if is_combining(c) && olen > 0 {
                        olen += 1;
                        continue;
                    }
                    if olen > 0 {
                        let clen = clens.get(spans.len()).copied().unwrap_or(olen);
                        spans.push((start_ci, olen, cs, clen));
                        cs += clen;
                    }
                    start_ci = ci;
                    olen = 1;
                }
                if olen > 0 {
                    let clen = clens.get(spans.len()).copied().unwrap_or(olen);
                    spans.push((start_ci, olen, cs, clen));
                }
            }
            let base_ci = byte_to_ci.get(range.start).copied().unwrap_or(usize::MAX);
            for &(os, ol, cs, cl) in &spans {
                if !((base_ci + os) < n) {
                    continue;
                }
                let g = base_ci + os;
                if cl == ol {
                    // Nothing composed: orig and composed chars map
                    // 1:1 — each member keeps its own advance (an
                    // uncovered char falls through to the chain
                    // fallback, matching what shape_subrun draws).
                    for k in 0..ol {
                        if g + k < n {
                            out[g + k] = comp_adv.get(cs + k).copied().flatten();
                        }
                    }
                } else {
                    // Composed: the cluster's summed width lands on
                    // the first orig char; absorbed members take 0.
                    let mut total = 0f32;
                    let mut any = false;
                    let start = cs.min(comp_adv.len());
                    for v in comp_adv[start..(cs + cl).min(comp_adv.len())]
                        .iter()
                        .flatten()
                    {
                        total += v;
                        any = true;
                    }
                    if any {
                        out[g] = Some(total);
                        for m in 1..ol {
                            if g + m < n {
                                out[g + m] = Some(0.0);
                            }
                        }
                    }
                }
            }
        }
        chars
            .iter()
            .enumerate()
            .map(|(ci, &(_, c))| out[ci].unwrap_or_else(|| self.advance(c, size_px)))
            .collect()
    }

    /// Number of registered fonts.
    pub fn len(&self) -> usize {
        self.fonts.len()
    }
    /// Whether no fonts are registered.
    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaped_and_unshaped_rasters_share_the_glyph_cache() {
        let font = TtfFont::from_bytes(include_bytes!("../tests/geneva.ttf")).expect("font parses");
        let plain = font.raster_for('A', 16.0).expect("glyph raster");
        assert_eq!(font.raster_cache.lock().expect("cache").0.len(), 1);
        let shaped = font
            .shaped_glyphs("A", false, 16.0)
            .expect("shaped glyphs");
        assert_eq!(shaped.len(), 1);
        assert_eq!(shaped[0].bmp.cov, plain.cov);
        assert_eq!(font.raster_cache.lock().expect("cache").0.len(), 1);
    }

    #[test]
    fn load_file_registers_faces_from_disk() {
        let path = std::env::temp_dir().join(format!(
            "ovelo-font-load-{}-{}.ttf",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        std::fs::write(&path, include_bytes!("../tests/geneva.ttf")).expect("write font");
        let mut fonts = FontSet::new();
        assert_eq!(fonts.load_file(path.to_str().expect("utf8 path")), 1);
        assert!(fonts.advance('A', 16.0) > 0.0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn raster_skips_uncovered_chars_for_fallback() {
        let mut fs = FontSet::new();
        fs.push(Box::new(
            TtfFont::from_bytes(include_bytes!("../tests/geneva.ttf")).expect("font parses"),
        ));
        // A PUA char Geneva doesn't cover: raster must return None so a
        // later font in the chain can supply the glyph.
        assert!(fs.raster('\u{E000}', 16.0).is_none());
        assert!(fs.raster('A', 16.0).is_some());
        let run = fs.shaped_run("AB", 16.0).expect("shaped");
        assert_eq!(run.len(), 2);
        assert!(run.iter().all(|g| g.bmp.w > 0));
        // Uncovered char: advance-only empty glyph, not .notdef.
        let run = fs.shaped_run("\u{E000}", 16.0).expect("shaped");
        assert_eq!(run.len(), 1);
        assert_eq!(run[0].bmp.w, 0);
        assert!(run[0].x_adv > 0.0);
        // Width drawn == width measured: summed advances match char_advances.
        let drawn: f32 = run.iter().map(|g| g.x_adv).sum();
        let measured: f32 = fs.char_advances("\u{E000}", 16.0).iter().sum();
        assert!((drawn - measured).abs() < 0.01, "{drawn} vs {measured}");
    }

    /// A font that reports shaped (ligature) advances but cannot
    /// rasterize shaped glyphs must draw each char's own bitmap at its
    /// own advance — applying the ligature's summed width to the leader
    /// parks the member's bitmap on top of the next glyph.
    #[test]
    fn unrasterizable_shaper_falls_back_to_perchar_advances() {
        struct ShapeOnly;
        impl GlyphSource for ShapeOnly {
            fn name(&self) -> &str {
                "shape-only"
            }
            fn advance_for(&self, c: char, _size_px: f32) -> Option<f32> {
                matches!(c, 'f' | 'i').then_some(4.0)
            }
            fn ascent(&self, _s: f32) -> f32 {
                8.0
            }
            fn descent(&self, _s: f32) -> f32 {
                2.0
            }
            fn shaped_advances(&self, _t: &str, _s: f32) -> Option<Vec<(usize, f32)>> {
                // "fi" ligature: whole 7px on the cluster leader.
                Some(vec![(0, 7.0)])
            }
        }
        let mut fs = FontSet::new();
        fs.push(Box::new(ShapeOnly));
        fs.push(Box::new(
            TtfFont::from_bytes(include_bytes!("../tests/geneva.ttf")).expect("font parses"),
        ));
        let run = fs.shaped_run("fi", 16.0).expect("run");
        assert_eq!(run.len(), 2);
        assert_eq!(run[0].x_adv, 4.0);
        assert_eq!(run[1].x_adv, 4.0);
        let drawn: f32 = run.iter().map(|g| g.x_adv).sum();
        let measured: f32 = fs.char_advances("fi", 16.0).iter().sum();
        assert!((drawn - measured).abs() < 0.01, "{drawn} vs {measured}");
    }

    /// A mark the base font doesn't cover must not split off to its own
    /// font when the base font covers the NFC precomposed form — the
    /// run composes before shaping so the accent lands on the glyph.
    #[test]
    fn mark_joins_base_run_via_nfc_composition() {
        struct Fake {
            covered: &'static [char],
        }
        impl GlyphSource for Fake {
            fn name(&self) -> &str {
                "fake"
            }
            fn advance_for(&self, c: char, _s: f32) -> Option<f32> {
                self.covered.contains(&c).then_some(5.0)
            }
            fn ascent(&self, _s: f32) -> f32 {
                8.0
            }
            fn descent(&self, _s: f32) -> f32 {
                2.0
            }
            fn shaped_glyphs(&self, text: &str, _rtl: bool, _s: f32) -> Option<Vec<ShapedGlyph>> {
                Some(
                    text.chars()
                        .map(|_| ShapedGlyph {
                            bmp: GlyphBmp {
                                xmin: 0,
                                ymin: 0,
                                w: 0,
                                h: 0,
                                cov: Vec::new().into(),
                            },
                            x_adv: 5.0,
                            x_off: 0.0,
                            y_off: 0.0,
                        })
                        .collect(),
                )
            }
            fn can_shape_glyphs(&self) -> bool {
                true
            }
            fn shaped_advances(&self, text: &str, _s: f32) -> Option<Vec<(usize, f32)>> {
                Some(text.char_indices().map(|(b, _)| (b, 5.0)).collect())
            }
        }
        // Base font covers 'e' and precomposed 'é' but NOT the mark;
        // second font covers the mark alone.
        let base = Fake {
            covered: &['e', '\u{E9}'],
        };
        let mut fs = FontSet::new();
        fs.push(Box::new(base));
        fs.push(Box::new(Fake {
            covered: &['\u{301}'],
        }));
        let run = fs.shaped_run("e\u{301}", 16.0).expect("run");
        // One composed glyph ("é") from the base font, not e+mark split.
        assert_eq!(run.len(), 1);
        // Measured: the composed width lands on 'e', the mark takes 0.
        assert_eq!(fs.char_advances("e\u{301}", 16.0), vec![5.0, 0.0]);
    }

    /// A mark no font covers and that can't compose keeps its fallback
    /// advance — shape_subrun's per-char path draws it at half em, so
    /// measure must agree rather than zeroing it.
    #[test]
    fn uncovered_uncomposable_mark_keeps_fallback_width() {
        struct Unshaped {
            covered: &'static [char],
        }
        impl GlyphSource for Unshaped {
            fn name(&self) -> &str {
                "unshaped"
            }
            fn advance_for(&self, c: char, _s: f32) -> Option<f32> {
                self.covered.contains(&c).then_some(5.0)
            }
            fn ascent(&self, _s: f32) -> f32 {
                8.0
            }
            fn descent(&self, _s: f32) -> f32 {
                2.0
            }
        }
        let mut fs = FontSet::new();
        fs.push(Box::new(Unshaped { covered: &['a'] }));
        // 'a' + a mark nothing covers: mark keeps the half-em fallback
        // advance that shape_subrun draws (8.0 at 16px).
        assert_eq!(fs.char_advances("a\u{301}", 16.0), vec![5.0, 8.0]);
        let drawn: f32 = fs
            .shaped_run("a\u{301}", 16.0)
            .expect("run")
            .iter()
            .map(|g| g.x_adv)
            .sum();
        assert!((drawn - 13.0).abs() < 0.01);
    }

    /// When the shaper folds an uncovered mark into the base char's
    /// cluster the mark drew zero width — measure must not hand it the
    /// half-em fallback.
    #[test]
    fn shaped_absorbed_mark_measures_zero() {
        struct Absorb;
        impl GlyphSource for Absorb {
            fn name(&self) -> &str {
                "absorb"
            }
            fn advance_for(&self, c: char, _s: f32) -> Option<f32> {
                (c == 'a').then_some(5.0)
            }
            fn ascent(&self, _s: f32) -> f32 {
                8.0
            }
            fn descent(&self, _s: f32) -> f32 {
                2.0
            }
            fn shaped_glyphs(&self, _text: &str, _rtl: bool, _s: f32) -> Option<Vec<ShapedGlyph>> {
                // One glyph for the whole "a + mark" cluster.
                Some(vec![ShapedGlyph {
                    bmp: GlyphBmp {
                        xmin: 0,
                        ymin: 0,
                        w: 0,
                        h: 0,
                        cov: Vec::new().into(),
                    },
                    x_adv: 6.0,
                    x_off: 0.0,
                    y_off: 0.0,
                }])
            }
            fn can_shape_glyphs(&self) -> bool {
                true
            }
            fn shaped_advances(&self, _t: &str, _s: f32) -> Option<Vec<(usize, f32)>> {
                Some(vec![(0, 6.0)])
            }
        }
        let mut fs = FontSet::new();
        fs.push(Box::new(Absorb));
        // The mark is a member of the leader's shaped cluster: 0, not
        // the half-em fallback.
        assert_eq!(fs.char_advances("a\u{301}", 16.0), vec![6.0, 0.0]);
        let drawn: f32 = fs
            .shaped_run("a\u{301}", 16.0)
            .expect("run")
            .iter()
            .map(|g| g.x_adv)
            .sum();
        assert!((drawn - 6.0).abs() < 0.01);
    }

    /// A compose-flagged run must compose per cluster: an earlier
    /// cluster whose NFC result the font doesn't cover stays NFD, so
    /// its covered chars still draw.
    #[test]
    fn compose_run_keeps_uncomposable_cluster_decomposed() {
        struct Fake {
            covered: &'static [char],
        }
        impl GlyphSource for Fake {
            fn name(&self) -> &str {
                "fake"
            }
            fn advance_for(&self, c: char, _s: f32) -> Option<f32> {
                self.covered.contains(&c).then_some(5.0)
            }
            fn ascent(&self, _s: f32) -> f32 {
                8.0
            }
            fn descent(&self, _s: f32) -> f32 {
                2.0
            }
            fn shaped_glyphs(&self, text: &str, _rtl: bool, _s: f32) -> Option<Vec<ShapedGlyph>> {
                Some(
                    text.chars()
                        .map(|_| ShapedGlyph {
                            bmp: GlyphBmp {
                                xmin: 0,
                                ymin: 0,
                                w: 0,
                                h: 0,
                                cov: Vec::new().into(),
                            },
                            x_adv: 5.0,
                            x_off: 0.0,
                            y_off: 0.0,
                        })
                        .collect(),
                )
            }
            fn can_shape_glyphs(&self) -> bool {
                true
            }
            fn shaped_advances(&self, text: &str, _s: f32) -> Option<Vec<(usize, f32)>> {
                Some(text.char_indices().map(|(b, _)| (b, 5.0)).collect())
            }
        }
        let mut fs = FontSet::new();
        // Covers 'n','e','é' — not 'ñ', not the marks.
        fs.push(Box::new(Fake {
            covered: &['n', 'e', '\u{E9}'],
        }));
        // "ñ"-composing cluster then "é"-composing cluster. The run
        // composes for 'é'; the 'n'+tilde cluster stays decomposed, so
        // 'n' and the tilde each get their own advance and 'n' still
        // draws (2 glyphs were emitted, not one swallowed 'ñ').
        let text = "n\u{303}e\u{301}";
        assert_eq!(fs.char_advances(text, 16.0), vec![5.0, 5.0, 5.0, 0.0]);
        assert_eq!(fs.shaped_run(text, 16.0).expect("run").len(), 3);
    }

    /// Decomposed Hangul jamos compose across what plain combining-mark
    /// clustering treats as separate clusters — the composed text is
    /// shorter than the per-cluster NFC lengths suggest. Jamos must
    /// cluster together so the orig→composed mapping stays aligned.
    #[test]
    fn hangul_jamo_clusters_compose_without_panic() {
        struct Fake {
            covered: &'static [char],
        }
        impl GlyphSource for Fake {
            fn name(&self) -> &str {
                "fake"
            }
            fn advance_for(&self, c: char, _s: f32) -> Option<f32> {
                self.covered.contains(&c).then_some(5.0)
            }
            fn ascent(&self, _s: f32) -> f32 {
                8.0
            }
            fn descent(&self, _s: f32) -> f32 {
                2.0
            }
            fn shaped_glyphs(&self, text: &str, _rtl: bool, _s: f32) -> Option<Vec<ShapedGlyph>> {
                Some(
                    text.chars()
                        .map(|_| ShapedGlyph {
                            bmp: GlyphBmp {
                                xmin: 0,
                                ymin: 0,
                                w: 0,
                                h: 0,
                                cov: Vec::new().into(),
                            },
                            x_adv: 5.0,
                            x_off: 0.0,
                            y_off: 0.0,
                        })
                        .collect(),
                )
            }
            fn can_shape_glyphs(&self) -> bool {
                true
            }
            fn shaped_advances(&self, text: &str, _s: f32) -> Option<Vec<(usize, f32)>> {
                Some(text.char_indices().map(|(b, _)| (b, 5.0)).collect())
            }
        }
        let mut fs = FontSet::new();
        // Covers the jamos, the composed syllables, 'e' and 'é' but
        // not the bare mark — so the run composes.
        fs.push(Box::new(Fake {
            covered: &[
                '\u{1100}', '\u{1102}', '\u{1161}', '\u{AC00}', '\u{B098}', 'e', '\u{E9}',
            ],
        }));
        let text = "\u{1100}\u{1161}\u{1102}\u{1161}e\u{301}"; // 가나é decomposed
                                                               // Jamo pairs and e+mark each compose to one covered char;
                                                               // the syllable width lands on each cluster's lead jamo.
        assert_eq!(
            fs.char_advances(text, 16.0),
            vec![5.0, 0.0, 5.0, 0.0, 5.0, 0.0]
        );
        let run = fs.shaped_run(text, 16.0).expect("run");
        assert_eq!(run.len(), 3);
    }
}
#[test]
fn for_weight_prefers_medium_face() {
    let mut fonts = crate::font::FontSet::new();
    let home = std::env::var("HOME").unwrap();
    let mut loaded = 0;
    for w in ["Regular", "Medium", "Bold", "Light"] {
        loaded += fonts.load_file(&format!("{home}/.ovelo/fonts/Roboto-{w}.ttf"));
    }
    if loaded < 2 {
        eprintln!("roboto faces not provisioned; skipping");
        return;
    }
    let medium = fonts.for_weight(500);
    let regular = fonts.for_weight(400);
    let adv = |set: &crate::font::FontSet, c: char| set.advance(c, 20.0);
    // Roboto Medium's advance for 'V' differs measurably from Regular's.
    let (m, r) = (adv(&medium, 'V'), adv(&regular, 'V'));
    assert!(m >= r, "medium {m} should not be narrower than regular {r}");
    assert_ne!(m, r, "weight-500 ordering must reach a different face");
}
