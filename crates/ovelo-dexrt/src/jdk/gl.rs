//! Minimal `javax.microedition.khronos.opengles.GL10` for
//! `GLSurfaceView`-driven guest renderers: records `glDraw*` output
//! under the current matrices and flattens it to `CanvasOp`s so the
//! host 2D pipeline presents real GL content (line/fan meshes — the
//! Vector Pinball table — without a GPU or EGL context).

use hashbrown::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use super::{host, i32v, pseudo_get, pseudo_set};
use crate::value::{CanvasOp, HostState, Obj, PaintState, V};
use crate::{Rt, Vm};

/// pseudo key on the GLSurfaceView: its `GLSurfaceView.Renderer` handle.
pub(crate) const P_GLES_RENDERER: u64 = 0xFFFD_FF36;
/// pseudo key on the GLSurfaceView: the shared GL10 object handle.
const P_GLES_GL: u64 = 0xFFFD_FE11;
/// Pseudo-field: the GLES client version a context was created with
/// (EGL_CONTEXT_CLIENT_VERSION), answered by eglQueryContext.
const P_EGL_CLIENT_VER: u64 = 0xFFFD_FF37;
/// pseudo keys on the GL object pinning the current vertex/color
/// buffers — GC only traces `Obj` fields, so `GlState`'s raw handles
/// would not keep the buffers alive across collections.
const P_GL_VBUF: u64 = 0xFFFD_FE12;
const P_GL_CBUF: u64 = 0xFFFD_FE13;

const GL_LINES: i32 = 1;
const GL_LINE_LOOP: i32 = 2;
const GL_LINE_STRIP: i32 = 3;
const GL_TRIANGLES: i32 = 4;
const GL_TRIANGLE_STRIP: i32 = 5;
const GL_TRIANGLE_FAN: i32 = 6;

const GL_MODELVIEW: i32 = 0x1700;
const GL_PROJECTION: i32 = 0x1701;

const GL_COLOR_ARRAY: i32 = 0x8076;

// ----- native-renderer swap path (Godot) -----
/// Surface size learned at `eglCreateWindowSurface` (from the
/// holder's owning view frame, else a phone-sized default).
static EGL_SURF: Mutex<(i32, i32)> = Mutex::new((0, 0));
static EGL_CLIENT_VER: Mutex<i32> = Mutex::new(2);
/// Pixels read back at `eglSwapBuffers` — picked up by
/// `guest_draw_ops` on the surface's view each present frame.
static SWAP_FRAME: Mutex<Option<(Vec<u8>, u32, u32)>> = Mutex::new(None);

/// Latest swapped frame `(rgba, w, h)`.
pub(crate) fn swap_frame() -> Option<(Vec<u8>, u32, u32)> {
    if let some @ Some(_) = SWAP_FRAME.lock().unwrap().clone() {
        return some;
    }
    // Pure-native renderers (Flutter, native-activity games) swap through
    // the JNI egl shim instead of the dex GLSurfaceView lane — their
    // frames land in NATIVE_GL_FRAME, which otherwise had no consumer.
    #[cfg(target_os = "macos")]
    {
        let f = crate::native::NATIVE_GL_FRAME.lock().unwrap().clone();
        if let Some((px, w, h)) = f {
            return Some((px, w as u32, h as u32));
        }
    }
    None
}

#[derive(Clone, Default)]
struct Arr {
    /// Host buffer object handle (FloatBuffer/ByteBuffer).
    buf: u32,
    /// Components per entry (2/3/4).
    size: i32,
    /// `GL_FLOAT`/`GL_UNSIGNED_BYTE`/…
    ty: i32,
    /// Bytes between entries (0 = packed).
    stride: i32,
}

struct Prim {
    /// `GL_*` primitive mode, or -1 = clear the viewport.
    mode: i32,
    /// Screen-space px vertices (already transformed).
    verts: Vec<(f32, f32)>,
    /// Per-vertex packed ARGB.
    colors: Vec<u32>,
    /// Texture ids + UVs per emitted vertex, parallel to `verts` —
    /// present when the draw's shader samples bound textures.
    tex: Option<TexVerts>,
}

/// Per-vertex sampled texture (shared snapshot at draw-record time)
/// plus UV coords.
type TexVerts = (Vec<Option<Arc<TexImg>>>, Vec<(f32, f32)>);

/// A decoded `glTexImage2D` texture: straight RGBA8 rows in upload
/// order (row 0 = GL v = 0, matching the guest's UV convention).
#[derive(Clone)]
struct TexImg {
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

/// A `glVertexAttribPointer` binding (VBO or direct-buffer form).
#[derive(Clone, Default)]
struct Attrib {
    /// Location name from `glGetAttribLocation` — identifies semantics
    /// ("position", "inColor", "inCenter", …).
    name: String,
    size: i32,
    ty: i32,
    normalized: bool,
    stride: i32,
    /// Byte offset in the bound VBO, or 0 when `buf` is set.
    off: usize,
    /// Direct `Buffer` handle (non-VBO form) when positive; negative
    /// = the negated id of the VBO bound at pointer time; 0 = none.
    buf: i32,
    /// `glVertexAttribDivisor`: 0 advances per vertex, 1 per instance.
    divisor: i32,
    enabled: bool,
}

struct GlState {
    mode: i32,
    proj: [f32; 16],
    model: [f32; 16],
    proj_stack: Vec<[f32; 16]>,
    model_stack: Vec<[f32; 16]>,
    vp: (i32, i32, i32, i32),
    clear: u32,
    color: u32,
    line_w: f32,
    vptr: Option<Arr>,
    cptr: Option<Arr>,
    created: bool,
    /// Last size `onSurfaceChanged` reported; (0,0) = not yet called.
    size: (i32, i32),
    prims: Vec<Prim>,
    // ----- GLES20 program-pipeline state -----
    attribs: HashMap<i32, Attrib>,
    /// Vertex-array-object state. GLES30 keeps attribute bindings and
    /// the element-array binding inside the VAO; apps that configure
    /// several meshes once and then only bind a VAO otherwise look as
    /// if every draw reused the last mesh.
    vao_attribs: HashMap<i32, HashMap<i32, Attrib>>,
    vao_idxbuf: HashMap<i32, i32>,
    current_vao: i32,
    attrib_names: HashMap<i32, String>,
    vbos: HashMap<i32, Vec<u8>>,
    /// Detected byte order per vbo — guest buffer writes can land
    /// either endianness when a dex wrapper keeps a non-native-ordered
    /// view (Korge's `Lb8` keeps a LE dup beside a native-ordered one).
    vbo_le: HashMap<i32, bool>,
    vbo_arr: i32,
    vbo_idx: i32,
    next_id: i32,
    /// Uniform locations -> uploaded values (matrix uniforms are
    /// 16-float; `uni_names` holds the shader names).
    uniforms: HashMap<i32, Vec<f32>>,
    /// Uniform location -> program that owned the upload. Uniforms in
    /// GLES are program state; reusing a location across programs must
    /// not leak one shader's matrices into another.
    uniform_prog: HashMap<i32, i32>,
    uniform_lookup: HashMap<(i32, String), i32>,
    attrib_lookup: HashMap<(i32, String), i32>,
    shader_srcs: HashMap<i32, String>,
    program_shaders: HashMap<i32, Vec<i32>>,
    /// Program -> in-shader layout location -> attribute name. GLES3
    /// programs reuse small location numbers for unrelated attributes,
    /// so a global location->name map cannot represent them.
    prog_attrib_names: HashMap<i32, HashMap<i32, String>>,
    /// Program selected by `glUseProgram` for subsequent uniform uploads.
    current_program: i32,
    uni_names: HashMap<i32, String>,
    /// `GL_BLEND` enable — when off, source alpha is ignored
    /// (framebuffer write is opaque), so recorded colors force a=1.
    blend: bool,
    /// Active texture unit (`glActiveTexture`).
    tex_unit: i32,
    /// Texture unit -> bound texture id (`glBindTexture`).
    tex_bound: HashMap<i32, i32>,
    /// Texture id -> decoded pixels (`glTexImage2D`/`glTexSubImage2D`).
    /// Shared with the prims that sampled it so mid-frame updates and
    /// deletes cannot rewrite already-recorded draws.
    textures: HashMap<i32, Arc<TexImg>>,
    /// GL_UNPACK_ALIGNMENT (default 4).
    unpack_align: i32,
}

impl GlState {
    fn new() -> Self {
        Self {
            mode: GL_MODELVIEW,
            proj: ident(),
            model: ident(),
            proj_stack: Vec::new(),
            model_stack: Vec::new(),
            vp: (0, 0, 0, 0),
            clear: 0xFF00_0000,
            color: 0xFFFF_FFFF,
            line_w: 1.0,
            vptr: None,
            cptr: None,
            created: false,
            size: (0, 0),
            prims: Vec::new(),
            attribs: HashMap::new(),
            vao_attribs: HashMap::new(),
            vao_idxbuf: HashMap::new(),
            current_vao: 0,
            attrib_names: HashMap::new(),
            vbos: HashMap::new(),
            vbo_le: HashMap::new(),
            vbo_arr: 0,
            vbo_idx: 0,
            next_id: 1,
            uniforms: HashMap::new(),
            uniform_prog: HashMap::new(),
            uniform_lookup: HashMap::new(),
            attrib_lookup: HashMap::new(),
            shader_srcs: HashMap::new(),
            program_shaders: HashMap::new(),
            prog_attrib_names: HashMap::new(),
            current_program: 0,
            uni_names: HashMap::new(),
            blend: false,
            tex_unit: 0,
            tex_bound: HashMap::new(),
            textures: HashMap::new(),
            unpack_align: 4,
        }
    }
}

static STATES: Mutex<Option<HashMap<u32, GlState>>> = Mutex::new(None);

fn ident() -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ]
}

/// Column-major GL matrix product `a * b`.
fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut o = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

fn apply(m: &[f32; 16], v: [f32; 4]) -> [f32; 4] {
    let mut o = [0.0f32; 4];
    for r in 0..4 {
        o[r] = (0..4).map(|c| m[c * 4 + r] * v[c]).sum();
    }
    o
}

fn argb(f: &[f32; 4]) -> u32 {
    let c = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u32;
    (c(f[3]) << 24) | (c(f[0]) << 16) | (c(f[1]) << 8) | c(f[2])
}

fn state<R>(gl: u32, f: impl FnOnce(&mut GlState) -> R) -> R {
    let mut g = STATES.lock().unwrap();
    let st = g
        .get_or_insert_with(HashMap::new)
        .entry(gl)
        .or_insert_with(GlState::new);
    f(st)
}

/// Guest heap handles GL state references but GC cannot see —
/// `glVertexAttribPointer` direct buffers stay alive for later draws.
pub(crate) fn live_handles() -> Vec<u32> {
    let g = STATES.lock().unwrap();
    g.as_ref()
        .map(|m| {
            m.values()
                .flat_map(|s| s.attribs.values().map(|a| a.buf))
                .filter(|&b| b > 0)
                .map(|b| b as u32)
                .collect()
        })
        .unwrap_or_default()
}

fn has_state(gl: u32) -> bool {
    STATES
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|m| m.contains_key(&gl))
}

fn f32v(v: &V) -> f32 {
    match v {
        V::F32(f) => *f,
        V::F64(d) => *d as f32,
        V::I32(i) => f32::from_bits(*i as u32),
        V::I64(l) => *l as f32,
        _ => 0.0,
    }
}

/// Byte at `off` for byte-addressable buffer contents — either a
/// `Bytes` host blob or a `byte[]` behind `HostState::Slot`
/// (`ByteBuffer.allocate`/`allocateDirect`).
fn byte_at(vm: &Vm, buf: u32, off: usize) -> u8 {
    match vm.heap.get(buf) {
        Some(Obj::Host {
            state: HostState::Bytes(d, _),
            ..
        }) => d.get(off).copied().unwrap_or(0),
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) => match vm.heap.get(*b) {
            Some(Obj::Array { data, .. }) => data.get(off).map(|v| i32v(*v) as u8).unwrap_or(0),
            _ => 0,
        },
        _ => 0,
    }
}

/// The backing array handle when `buf` is a typed-array view
/// (FloatBuffer etc. held as `Slot` over a non-`byte[]` array):
/// components live one per array element, positions in elements.
fn elem_arr(vm: &Vm, buf: u32) -> Option<u32> {
    match vm.heap.get(buf) {
        Some(Obj::Host {
            state: HostState::Slot(V::Ref(b)),
            ..
        }) => match vm.heap.get(*b) {
            Some(Obj::Array { elem, .. }) if elem != "B" => Some(*b),
            _ => None,
        },
        _ => None,
    }
}

fn elem_at(vm: &Vm, arr: u32, off: usize) -> V {
    match vm.heap.get(arr) {
        Some(Obj::Array { data, .. }) => data.get(off).copied().unwrap_or(V::I32(0)),
        _ => V::I32(0),
    }
}

fn bbuf_pos(vm: &Vm, buf: u32) -> usize {
    // Typed views store element-indexed positions — GL paths read raw
    // bytes, so convert via the element width; a view's content starts
    // at P_BBUF_BASE (the parent position when the view was made).
    let esz =
        i32v(pseudo_get(vm, buf, super::P_BBUF_ESZ).unwrap_or(V::I32(1))).clamp(1, 8) as usize;
    let base = i32v(pseudo_get(vm, buf, super::P_BBUF_BASE).unwrap_or(V::I32(0))).max(0) as usize;
    base + i32v(pseudo_get(vm, buf, super::P_BBUF_POS).unwrap_or(V::I32(0))).max(0) as usize * esz
}

fn bbuf_le(vm: &Vm, buf: u32) -> bool {
    i32v(pseudo_get(vm, buf, super::P_BBUF_ORD).unwrap_or(V::I32(0))) != 0
}

/// Byte order of data uploaded through a `glBufferData`/`SubData`
/// source: a ByteBuffer or typed view uses its declared order
/// (matching how `buf_bytes` serialized it), a raw byte[] is native.
fn upload_le(vm: &Vm, buf: &V) -> bool {
    let V::Ref(h) = buf else { return true };
    if elem_arr(vm, *h).is_some() {
        return bbuf_le(vm, *h);
    }
    if pseudo_get(vm, *h, super::P_BBUF_ORD).is_some() {
        return bbuf_le(vm, *h);
    }
    // A Buffer pseudo that never declared an order is big-endian —
    // Java's ByteBuffer default governs bytes laid down by typed
    // `put*` (a `ShortBuffer` view on a default-ordered parent writes
    // BE). The exception is `wrap(byte[])`: its bytes came in whole
    // from a foreign source, so they sit in that source's order —
    // native little-endian — like a bare byte[].
    match vm.heap.get(*h) {
        Some(Obj::Host { .. }) => pseudo_get(vm, *h, super::P_BBUF_RAW).is_some(),
        _ => true,
    }
}

/// Bytes per component for a GL array type.
fn elem_w(ty: i32) -> usize {
    match ty {
        0x1404 | 0x1405 | 0x1406 | 0x140C => 4,
        0x1402 | 0x1403 => 2,
        _ => 1,
    }
}

/// Read a component from a vertex/color buffer in element space. `idx`
/// is the entry index (vertex number); returns the component values
/// packed into a `[f32; 4]` (unused lanes 0).
fn read_arr(vm: &Vm, a: &Arr, idx: i32) -> [f32; 4] {
    // GL default for missing components is (0, 0, 0, 1).
    let mut o = [0.0f32, 0.0, 0.0, 1.0];
    let pos = bbuf_pos(vm, a.buf);
    if let Some(arr) = elem_arr(vm, a.buf) {
        // Typed view (FloatBuffer/IntBuffer): one element per
        // component; `stride` arrives in bytes.
        let stride = if a.stride > 0 {
            (a.stride as usize) / 4
        } else {
            a.size.max(1) as usize
        };
        let base = pos + idx.max(0) as usize * stride;
        for (k, o) in o.iter_mut().enumerate().take(a.size.clamp(0, 4) as usize) {
            let v = elem_at(vm, arr, base + k);
            *o = match a.ty {
                0x1401 => i32v(v) as f32 / 255.0, // GL_UNSIGNED_BYTE normalizes
                0x140C => i32v(v) as f32 / 65536.0,
                _ => f32v(&v),
            };
        }
        return o;
    }
    let little = bbuf_le(vm, a.buf);
    let w = elem_w(a.ty);
    let stride = if a.stride > 0 {
        a.stride as usize
    } else {
        a.size.max(1) as usize * w
    };
    // `Bytes` blobs keep an element-space position (typed buffers);
    // `byte[]` views are already byte-addressed.
    let pos_bytes = match vm.heap.get(a.buf) {
        Some(Obj::Host {
            state: HostState::Bytes(..),
            ..
        }) => pos * w,
        _ => pos,
    };
    let base = pos_bytes + idx.max(0) as usize * stride;
    let rd = |at: usize, n: usize| -> u64 {
        let mut v = 0u64;
        for k in 0..n {
            let b = byte_at(vm, a.buf, if little { at + k } else { at + n - 1 - k });
            v |= (b as u64) << (8 * k);
        }
        v
    };
    for (k, o) in o.iter_mut().enumerate().take(a.size.clamp(0, 4) as usize) {
        let at = base + k * w;
        *o = match a.ty {
            0x1406 => f32::from_bits(rd(at, 4) as u32),
            0x140C => rd(at, 4) as u32 as i32 as f32 / 65536.0,
            0x1401 => rd(at, 1) as f32 / 255.0,
            0x1402 => rd(at, 2) as u16 as i16 as f32,
            _ => 0.0,
        };
    }
    o
}

/// Raw element index for `glDrawElements`
/// (`GL_UNSIGNED_BYTE`/`_SHORT`/`_INT`) — never normalized.
fn read_idx(vm: &Vm, buf: u32, ty: i32, i: usize) -> i32 {
    let pos = bbuf_pos(vm, buf);
    if let Some(arr) = elem_arr(vm, buf) {
        return i32v(elem_at(vm, arr, pos + i));
    }
    let w = elem_w(ty);
    let little = bbuf_le(vm, buf);
    let at = pos + i * w;
    let mut v = 0u64;
    for k in 0..w {
        let b = byte_at(vm, buf, if little { at + k } else { at + w - 1 - k });
        v |= (b as u64) << (8 * k);
    }
    v as i32
}

/// Current projection*modelview transform → NDC → viewport px
/// (GL's bottom-left origin flips Y for our top-left surface).
fn xform(st: &GlState, v: [f32; 4]) -> (f32, f32) {
    let mvp = mul(&st.proj, &st.model);
    let o = apply(&mvp, v);
    let w = if o[3] != 0.0 { o[3] } else { 1.0 };
    let nx = o[0] / w;
    let ny = o[1] / w;
    let (vx, vy, vw, vh) = st.vp;
    (
        vx as f32 + (nx + 1.0) * vw as f32 / 2.0,
        vy as f32 + vh as f32 - (ny + 1.0) * vh as f32 / 2.0,
    )
}

fn record(vm: &Vm, gl: u32, mode: i32, first: i32, count: i32) {
    state(gl, |st| {
        let Some(a) = st.vptr.clone() else { return };
        let mut verts = Vec::with_capacity(count.max(0) as usize);
        let mut colors = Vec::with_capacity(count.max(0) as usize);
        for i in 0..count.max(0) {
            let c = read_arr(vm, &a, first + i);
            verts.push(xform(st, [c[0], c[1], c[2], 1.0]));
            colors.push(match &st.cptr {
                Some(ca) => {
                    let cc = read_arr(vm, ca, first + i);
                    argb(&cc)
                }
                None => st.color,
            });
        }
        st.prims.push(Prim {
            mode,
            verts,
            colors,
            tex: None,
        });
    });
}

/// `glDrawElements` — index buffer (`GL_UNSIGNED_BYTE`/`_SHORT`).
fn record_el(vm: &Vm, gl: u32, mode: i32, count: i32, ty: i32, buf: u32) {
    state(gl, |st| {
        let Some(a) = st.vptr.clone() else { return };
        let mut verts = Vec::with_capacity(count.max(0) as usize);
        let mut colors = Vec::with_capacity(count.max(0) as usize);
        for i in 0..count.max(0) {
            let ii = read_idx(vm, buf, ty, i as usize).max(0);
            let c = read_arr(vm, &a, ii);
            verts.push(xform(st, [c[0], c[1], c[2], 1.0]));
            colors.push(match &st.cptr {
                Some(ca) => argb(&read_arr(vm, ca, ii)),
                None => st.color,
            });
        }
        st.prims.push(Prim {
            mode,
            verts,
            colors,
            tex: None,
        });
    });
}

/// Try the six emitted vertices starting at `i` as one textured quad:
/// two triangles over exactly four axis-aligned corners, all sampling
/// the same texture. Extracts the UV rect from the texture and emits
/// a tinted `CanvasOp::Bitmap`; returns None to fall back to fills.
fn tex_quad_op(_st: &GlState, p: &Prim, i: usize) -> Option<CanvasOp> {
    let (tex_ids, uvs) = p.tex.as_ref()?;
    if i + 5 >= p.verts.len() {
        return None;
    }
    let tex = tex_ids[i].clone()?;
    if tex_ids[i..i + 6]
        .iter()
        .any(|t| !matches!(t.as_ref(), Some(r) if Arc::ptr_eq(r, &tex)))
    {
        return None;
    }
    let vs = &p.verts[i..i + 6];
    // 4 unique corners, 2 distinct xs, 2 distinct ys = a screen rect.
    let mut xs: Vec<u32> = vs.iter().map(|v| v.0.to_bits()).collect();
    let mut ys: Vec<u32> = vs.iter().map(|v| v.1.to_bits()).collect();
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    if xs.len() != 2 || ys.len() != 2 {
        return None;
    }
    let t = &*tex;
    if t.w == 0 || t.h == 0 || t.rgba.is_empty() {
        return None;
    }
    let (mut u0, mut v0, mut u1, mut v1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(u, v) in &uvs[i..i + 6] {
        u0 = u0.min(u);
        u1 = u1.max(u);
        v0 = v0.min(v);
        v1 = v1.max(v);
    }
    let (sx0, sy0) = (
        (u0 * t.w as f32).floor().max(0.0) as usize,
        (v0 * t.h as f32).floor().max(0.0) as usize,
    );
    let (sx1, sy1) = (
        ((u1 * t.w as f32).ceil() as usize).min(t.w),
        ((v1 * t.h as f32).ceil() as usize).min(t.h),
    );
    if sx1 <= sx0 || sy1 <= sy0 {
        return None;
    }
    // Extract the src rect and multiply through the vertex tint
    // (Korge colors glyphs/sprites via a_Col*; white = cheap path).
    let tint = *p.colors.get(i).or(p.colors.last()).unwrap_or(&0xFFFF_FFFF);
    let (ta, tr, tg, tb) = (
        (tint >> 24) & 0xFF,
        (tint >> 16) & 0xFF,
        (tint >> 8) & 0xFF,
        tint & 0xFF,
    );
    let mut rgba = Vec::with_capacity((sx1 - sx0) * (sy1 - sy0) * 4);
    for y in sy0..sy1 {
        for x in sx0..sx1 {
            let s = (y * t.w + x) * 4;
            let px = &t.rgba[s..s + 4];
            if tint == 0xFFFF_FFFF {
                rgba.extend_from_slice(px);
            } else {
                rgba.extend_from_slice(&[
                    (px[0] as u32 * tr / 255) as u8,
                    (px[1] as u32 * tg / 255) as u8,
                    (px[2] as u32 * tb / 255) as u8,
                    (px[3] as u32 * ta / 255) as u8,
                ]);
            }
        }
    }
    let x0 = f32::from_bits(xs[0]);
    let y0 = f32::from_bits(ys[0]);
    Some(CanvasOp::Bitmap {
        x: x0,
        y: y0,
        w: (f32::from_bits(xs[1]) - x0).max(0.0) as u32,
        h: (f32::from_bits(ys[1]) - y0).max(0.0) as u32,
        src_w: (sx1 - sx0) as u32,
        src_h: (sy1 - sy0) as u32,
        rgba: std::rc::Rc::new(rgba),
        paint: PaintState::default(),
    })
}

/// Flatten recorded prims into CanvasOps (post-`onDrawFrame`).
fn to_ops(st: &GlState) -> Vec<CanvasOp> {
    let mut ops = Vec::with_capacity(st.prims.len() * 2);
    for p in &st.prims {
        if p.mode == -1 {
            ops.push(CanvasOp::Color {
                argb: p.colors.first().copied().unwrap_or(0xFF00_0000) as i32,
                clear: false,
                replace: true,
                src_in: false,
            });
            continue;
        }
        let col = |i: usize| *p.colors.get(i).or(p.colors.last()).unwrap_or(&0) as i32;
        let paint = |i: usize| PaintState {
            argb: col(i),
            tint_argb: None,
            text_size: 0.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: st.line_w,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        };
        let line = |ops: &mut Vec<CanvasOp>, a: usize, b: usize| {
            ops.push(CanvasOp::Line {
                x0: p.verts[a].0,
                y0: p.verts[a].1,
                x1: p.verts[b].0,
                y1: p.verts[b].1,
                paint: paint(a),
            });
        };
        let fill = |ops: &mut Vec<CanvasOp>, idxs: &[usize]| {
            let mut pts = Vec::with_capacity(idxs.len() * 2);
            for &i in idxs {
                pts.push(p.verts[i].0);
                pts.push(p.verts[i].1);
            }
            ops.push(CanvasOp::FillPoly {
                pts,
                argb: col(idxs[0]),
            });
        };
        let n = p.verts.len();
        match p.mode {
            GL_LINES => {
                for i in (0..n.saturating_sub(1)).step_by(2) {
                    line(&mut ops, i, i + 1);
                }
            }
            GL_LINE_STRIP => {
                for i in 0..n.saturating_sub(1) {
                    line(&mut ops, i, i + 1);
                }
            }
            GL_LINE_LOOP => {
                for i in 0..n.saturating_sub(1) {
                    line(&mut ops, i, i + 1);
                }
                if n > 2 {
                    line(&mut ops, n - 1, 0);
                }
            }
            GL_TRIANGLES => {
                // Textured batches are quads — two tris sharing an
                // axis-aligned rect (idxs like [a,b,c, d,a,c]). Emit
                // one Bitmap op per quad; non-quad tris fall back to
                // vertex-color fills.
                let mut i = 0;
                while i + 2 < n {
                    if let Some(op) = tex_quad_op(st, p, i) {
                        ops.push(op);
                        i += 6;
                    } else {
                        fill(&mut ops, &[i, i + 1, i + 2]);
                        i += 3;
                    }
                }
            }
            GL_TRIANGLE_STRIP => {
                for i in 0..n.saturating_sub(2) {
                    fill(&mut ops, &[i, i + 1, i + 2]);
                }
            }
            GL_TRIANGLE_FAN => {
                if n >= 3 {
                    // Convex fan → one polygon fill.
                    fill(&mut ops, &(0..n).collect::<Vec<_>>());
                }
            }
            0 => {
                // GL_POINTS — 3px dots.
                for (i, &(x, y)) in p.verts.iter().enumerate().take(n) {
                    ops.push(CanvasOp::Rect {
                        l: x - 1.5,
                        t: y - 1.5,
                        r: x + 1.5,
                        b: y + 1.5,
                        paint: paint(i),
                    });
                }
            }
            -2 => {
                // Reconstructed circle — verts form a closed fan.
                fill(&mut ops, &(0..n).collect::<Vec<_>>());
            }
            _ => {}
        }
    }
    ops
}

/// Create (once) the shared GL10 object for a GLSurfaceView and drive
/// one frame: `onSurfaceCreated`/`onSurfaceChanged` once each, then
/// `onDrawFrame`; returns the recorded drawing as CanvasOps.
pub(crate) fn gl_frame(vm: &mut Vm, view: u32, w: i32, h: i32) -> Vec<CanvasOp> {
    let Some(V::Ref(renderer)) = pseudo_get(vm, view, P_GLES_RENDERER) else {
        return Vec::new();
    };
    let gl = match pseudo_get(vm, view, P_GLES_GL) {
        Some(V::Ref(h)) => h,
        _ => {
            let V::Ref(h) = host(
                vm,
                "Ljavax/microedition/khronos/opengles/GL10;",
                HostState::Empty,
            ) else {
                return Vec::new();
            };
            state(h, |_| ());
            pseudo_set(vm, view, P_GLES_GL, V::Ref(h));
            h
        }
    };
    let (created, size) = state(gl, |s| (s.created, s.size));
    if !created {
        let cfg = host(
            vm,
            "Ljavax/microedition/khronos/egl/EGLConfig;",
            HostState::Empty,
        );
        let r = vm.call_virtual_sig(
            renderer,
            "onSurfaceCreated",
            &[
                "Ljavax/microedition/khronos/opengles/GL10;",
                "Ljavax/microedition/khronos/egl/EGLConfig;",
            ],
            &[V::Ref(gl), cfg],
        );
        if crate::hotflags().drawdbg {
            eprintln!("[gldbg] onSurfaceCreated err={:?}", r.is_err());
        }
        state(gl, |s| s.created = true);
    }
    if size != (w, h) {
        let r = vm.call_virtual_sig(
            renderer,
            "onSurfaceChanged",
            &["Ljavax/microedition/khronos/opengles/GL10;", "I", "I"],
            &[V::Ref(gl), V::I32(w), V::I32(h)],
        );
        if crate::hotflags().drawdbg {
            eprintln!("[gldbg] onSurfaceChanged {w}x{h} err={:?}", r.is_err());
        }
        state(gl, |s| {
            s.size = (w, h);
            if s.vp.2 == 0 {
                s.vp = (0, 0, w, h);
            }
        });
    }
    state(gl, |s| s.prims.clear());
    // GLES20 draws record onto the shared state (key 0) — clear it too.
    if gl != GL20 {
        state(GL20, |s| s.prims.clear());
    }
    // Native renderers (Godot) draw through real host GL during
    // onDrawFrame: make the CGL context + screen FBO current first so
    // their `glBindFramebuffer(0)` lands in the readable buffer.
    #[cfg(target_os = "macos")]
    crate::native::glctx::make_current(w, h);
    let r = vm.call_virtual_sig(
        renderer,
        "onDrawFrame",
        &["Ljavax/microedition/khronos/opengles/GL10;"],
        &[V::Ref(gl)],
    );
    let mut ops = state(gl, |s| to_ops(s));
    #[cfg(target_os = "macos")]
    if let Some((px, rw, rh)) = crate::native::glctx::read_rgba() {
        // Only composite when a native renderer (JNI/Godot path)
        // actually drew into the host context — a zeroed readback
        // would overlay the recorded prims as a blank bitmap.
        if px.iter().any(|&b| b != 0) {
            // The host GL readback is the renderer's background/clear
            // layer. GLES20 shim primitives are flattened after it, so
            // an opaque black clear must not cover them.
            ops.insert(
                0,
                CanvasOp::Bitmap {
                    x: 0.0,
                    y: 0.0,
                    w: rw as u32,
                    h: rh as u32,
                    src_w: rw as u32,
                    src_h: rh as u32,
                    rgba: std::rc::Rc::new(px),
                    paint: PaintState::default(),
                },
            );
        }
    }
    if gl != GL20 {
        ops.extend(state(GL20, |s| to_ops(s)));
    }
    if crate::hotflags().drawdbg {
        eprintln!(
            "[gldbg] onDrawFrame {w}x{h} -> {} ops err={:?} first={:?}",
            ops.len(),
            r.as_ref().err().map(|e| format!("{e}")),
            ops.iter().take(3).collect::<Vec<_>>()
        );
    }
    ops
}

/// GL10 builtins — dispatched by method name on handles we created.
pub(crate) fn call(
    vm: &mut Vm,
    _class: &str,
    name: &str,
    _sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    // ----- javax.microedition.khronos.egl (EGL10) -----
    // Godot's EglHelper runs the full EGL bring-up; hand out pseudo
    // handles and success codes so its GLThread proceeds to the draw
    // loop instead of restarting on EglConfigException forever.
    if name == "getEGL" {
        return Ok(Some(Some(host(
            vm,
            "Ljavax/microedition/khronos/egl/EGL10;",
            HostState::Empty,
        ))));
    }
    if name.starts_with("egl") {
        {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let k = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if k < 40 || (k & 0x3ff) == 0 {
                eprintln!("[egl] {name} #{k}");
            }
        }
        let put_ints = |vm: &mut Vm, i: usize, vals: &[i32]| {
            if let Some(V::Ref(ah)) = args.get(i).copied() {
                if ah != 0 {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                        for (d, v) in data.iter_mut().zip(vals.iter()) {
                            *d = V::I32(*v);
                        }
                    }
                }
            }
        };
        let obj = |vm: &mut Vm, d: &str| Some(host(vm, d, HostState::Empty));
        return Ok(Some(match name {
            "eglGetDisplay" => obj(vm, "Ljavax/microedition/khronos/egl/EGLDisplay;"),
            "eglInitialize" => {
                put_ints(vm, 2, &[1, 4]);
                Some(V::I32(1))
            }
            "eglGetConfigs" | "eglChooseConfig" => {
                // eglGetConfigs(disp, configs, size, num) / eglChooseConfig
                // (disp, attrs, configs, size, num) — args[0] is `this`.
                let (cfg_at, num_at) = if name == "eglGetConfigs" {
                    (2usize, 4usize)
                } else {
                    (3usize, 5usize)
                };
                let cfg = host(
                    vm,
                    "Ljavax/microedition/khronos/egl/EGLConfig;",
                    HostState::Empty,
                );
                if let V::Ref(cfg) = cfg {
                    if let Some(V::Ref(ah)) = args.get(cfg_at).copied() {
                        if ah != 0 {
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                                if let Some(d) = data.first_mut() {
                                    *d = V::Ref(cfg);
                                }
                            }
                        }
                    }
                }
                put_ints(vm, num_at, &[1]);
                Some(V::I32(1))
            }
            "eglCreateContext" => {
                // Remember the requested client version (attrib
                // EGL_CONTEXT_CLIENT_VERSION=0x3098) so eglQueryContext
                // can answer truthfully — KorGE probes the context for
                // its GLES version and rendered garbage when the query
                // fell through unimplemented (read as version 0).
                // Two calling shapes: EGL10 interface (this, dpy, cfg,
                // share, attribs[]) vs EGL14 static (dpy, cfg, share,
                // attribs[], offset) — the trailing I32 offset slot
                // discriminates, same as eglQueryContext.
                let (arr_at, off_at) = if args.len() >= 5
                    && matches!(args.get(4), Some(V::I32(_)))
                {
                    (3usize, Some(4usize))
                } else {
                    (4usize, None)
                };
                let mut ver = 1;
                if let Some(V::Ref(ah)) = args.get(arr_at).copied() {
                    if ah != 0 {
                        let base = off_at
                            .and_then(|o| args.get(o))
                            .map(|v| i32v(*v))
                            .unwrap_or(0)
                            .max(0) as usize;
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(ah) {
                            let mut k = base;
                            while k + 1 < data.len() {
                                let attr = i32v(data[k]);
                                if attr == 0x3038 {
                                    break; // EGL_NONE terminator
                                }
                                if attr == 0x3098 {
                                    ver = i32v(data[k + 1]);
                                    break;
                                }
                                k += 2;
                            }
                        }
                    }
                }
                let ctx = obj(vm, "Ljavax/microedition/khronos/egl/EGLContext;");
                // Per-context version: mixed-version apps must not see
                // one context's version when querying another.
                if let Some(V::Ref(ch)) = ctx {
                    pseudo_set(vm, ch, P_EGL_CLIENT_VER, V::I32(ver));
                }
                ctx
            }
            "eglQueryContext" => {
                // Two calling shapes reach here: the EGL10 interface
                // (this, dpy, ctx, attribute, value[]) and EGL14's static
                // (dpy, ctx, attribute, value[], offset) — discriminate
                // on the trailing offset slot, answer the client version
                // recorded at eglCreateContext time (0x3098).
                let (attr_at, val_at, off_at) = if args.len() >= 5
                    && matches!(args.get(4), Some(V::I32(_)))
                {
                    (2usize, 3usize, Some(4usize))
                } else {
                    (3usize, 4usize, None)
                };
                let attr = args.get(attr_at).map(|v| i32v(*v)).unwrap_or(0);
                if attr == 0x3098 {
                    let ctx_h = match args.get(if off_at.is_some() { 1 } else { 2 }) {
                        Some(V::Ref(ch)) => Some(*ch),
                        _ => None,
                    };
                    let ver = ctx_h
                        .and_then(|ch| pseudo_get(vm, ch, P_EGL_CLIENT_VER))
                        .map(i32v)
                        .unwrap_or_else(|| *EGL_CLIENT_VER.lock().unwrap());
                    if let Some(V::Ref(ah)) = args.get(val_at).copied() {
                        if ah != 0 {
                            let off = off_at
                                .and_then(|o| args.get(o))
                                .map(|v| i32v(*v))
                                .unwrap_or(0)
                                .max(0) as usize;
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(ah) {
                                if let Some(slot) = data.get_mut(off) {
                                    *slot = V::I32(ver);
                                }
                            }
                        }
                    }
                }
                Some(V::I32(1))
            }
            "eglCreateWindowSurface" | "eglCreatePbufferSurface" | "eglCreatePixmapSurface" => {
                // Window surfaces bind a SurfaceHolder — back-trace it
                // to the owning view for the surface size, and tag the
                // returned EGLSurface so eglQuerySurface resolves the
                // same view later.
                if name == "eglCreateWindowSurface" {
                    let s = obj(vm, "Ljavax/microedition/khronos/egl/EGLSurface;");
                    if let (Some(V::Ref(sh)), Some(V::Ref(hh))) = (s, args.get(3).copied()) {
                        if let Some(V::Ref(vh)) = pseudo_get(vm, hh, crate::jdk::P_TARGET) {
                            pseudo_set(vm, sh, crate::jdk::P_TARGET, V::Ref(vh));
                            if let Some((l, t, r, b)) = vm.dex_view(vh).and_then(|i| i.frame) {
                                *EGL_SURF.lock().unwrap() = (r - l, b - t);
                            }
                        }
                    }
                    s
                } else {
                    obj(vm, "Ljavax/microedition/khronos/egl/EGLSurface;")
                }
            }
            "eglMakeCurrent" => {
                #[cfg(target_os = "macos")]
                {
                    let (w, h) = *EGL_SURF.lock().unwrap();
                    crate::native::glctx::make_current(
                        if w > 0 { w } else { 720 },
                        if h > 0 { h } else { 1280 },
                    );
                }
                Some(V::I32(1))
            }
            "eglSwapBuffers" => {
                #[cfg(target_os = "macos")]
                if let Some((px, w, h)) = crate::native::glctx::read_rgba() {
                    *SWAP_FRAME.lock().unwrap() = Some((px, w as u32, h as u32));
                }
                Some(V::I32(1))
            }
            "eglGetCurrentContext" => obj(vm, "Ljavax/microedition/khronos/egl/EGLContext;"),
            "eglGetCurrentDisplay" => obj(vm, "Ljavax/microedition/khronos/egl/EGLDisplay;"),
            "eglGetCurrentSurface" => obj(vm, "Ljavax/microedition/khronos/egl/EGLSurface;"),
            "eglGetConfigAttrib" => {
                // eglGetConfigAttrib(disp, cfg, attrib, value[]) — write a
                // sane value so the chooser's RGBA/depth checks pass.
                let attrib = args.get(3).map(|v| i32v(*v)).unwrap_or(0);
                let val = match attrib {
                    0x3020 => 32,     // EGL_BUFFER_SIZE
                    0x3021 => 8,      // EGL_ALPHA_SIZE
                    0x3022 => 8,      // EGL_BLUE_SIZE
                    0x3023 => 8,      // EGL_GREEN_SIZE
                    0x3024 => 8,      // EGL_RED_SIZE
                    0x3025 => 24,     // EGL_DEPTH_SIZE
                    0x3026 => 8,      // EGL_STENCIL_SIZE
                    0x3027 => 0x3038, // EGL_CONFIG_CAVEAT -> EGL_NONE
                    0x3029 => 0,      // EGL_LEVEL
                    0x302d => 1,      // EGL_NATIVE_RENDERABLE
                    0x3031 => 0,      // EGL_SAMPLES
                    0x3032 => 0,      // EGL_SAMPLE_BUFFERS
                    0x3033 => 0x5,    // EGL_SURFACE_TYPE: WINDOW|PBUFFER
                    0x303b => 0,      // EGL_MIN_SWAP_INTERVAL
                    0x303c => 1,      // EGL_MAX_SWAP_INTERVAL
                    0x303d => 0,      // EGL_LUMINANCE_SIZE
                    0x303e => 0,      // EGL_ALPHA_MASK_SIZE
                    0x303f => 0x308e, // EGL_COLOR_BUFFER_TYPE -> RGB_BUFFER
                    0x3040 => 4,      // EGL_RENDERABLE_TYPE -> OPENGL_ES2
                    0x3042 => 4,      // EGL_CONFORMANT
                    _ => 8,
                };
                put_ints(vm, 4, &[val]);
                Some(V::I32(1))
            }
            "eglGetError" => Some(V::I32(0x3000)), // EGL_SUCCESS
            "eglGetProcAddress" => Some(V::I32(0)),
            "eglQuerySurface" | "eglQueryDisplay" => {
                // EGL_WIDTH/HEIGHT — guests reshape their projection
                // from these; reporting 0 divides a matrix by zero and
                // NaNs every vertex (Korgw `setSize(0,0)` -> ortho).
                // Resolve the queried surface's owning view (tagged at
                // eglCreateWindowSurface), then the tracked surface
                // size, then the window default.
                let (w, hgt) = args
                    .get(2)
                    .copied()
                    .and_then(|s| match s {
                        V::Ref(sh) => pseudo_get(vm, sh, crate::jdk::P_TARGET),
                        _ => None,
                    })
                    .and_then(|t| match t {
                        V::Ref(vh) => vm
                            .dex_view(vh)
                            .and_then(|i| i.frame.map(|(l, t, r, b)| (r - l, b - t))),
                        _ => None,
                    })
                    .filter(|(w, h)| *w > 0 && *h > 0)
                    .or_else(|| {
                        let s = *EGL_SURF.lock().unwrap();
                        (s.0 > 0 && s.1 > 0).then_some(s)
                    })
                    .unwrap_or(vm.window_size);
                let val = match args.get(3).map(|v| i32v(*v)).unwrap_or(0) {
                    0x3057 => w.max(1),   // EGL_WIDTH
                    0x3056 => hgt.max(1), // EGL_HEIGHT
                    _ => 0,
                };
                put_ints(vm, 4, &[val]);
                Some(V::I32(1))
            }
            _ => Some(V::I32(1)),
        }));
    }
    if !name.starts_with("gl") {
        return Ok(None);
    }
    let Some(V::Ref(h)) = args.first().copied() else {
        return Ok(None);
    };
    if h == 0 || !has_state(h) {
        return Ok(None);
    }
    if crate::hotflags().drawdbg {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 60 {
            eprintln!("[gldbg] call {name}");
        }
    }
    let i = |n: usize| args.get(n).map(|v| i32v(*v)).unwrap_or(0);
    let f = |n: usize| args.get(n).map(f32v).unwrap_or(0.0);
    // `gl*x` variants pass GL_FIXED 16.16 integers, not floats.
    let xf = name.ends_with('x');
    let fv = |n: usize| {
        if xf {
            i(n) as f32 / 65536.0
        } else {
            f(n)
        }
    };
    Ok(Some(match name {
        "glClearColor" => {
            let a = argb(&[f(1), f(2), f(3), f(4)]);
            state(h, |s| s.clear = a);
            None
        }
        "glClear" => {
            // Only a color-bit clear paints; depth/stencil-only clears
            // must not wipe the recorded geometry.
            if i(1) & 0x4000 != 0 {
                state(h, |s| {
                    s.prims.push(Prim {
                        mode: -1,
                        verts: Vec::new(),
                        colors: vec![s.clear],
                        tex: None,
                    });
                });
            }
            None
        }
        "glGetString" => {
            // Interface mirror of the static arm — GL10 objects answer
            // capability probes through this path (KorGE parses the
            // GL version here; a missing arm read as version 0 and broke
            // its renderer setup).
            let s = match i(1) {
                0x1F00 => "ovelo",
                0x1F01 => "ovelo GLES 2.0",
                0x1F02 => "OpenGL ES 2.0 ovelo",
                0x8B8C => "OpenGL ES GLSL ES 1.00",
                0x1F03 => "GL_OES_vertex_buffer_object GL_OES_framebuffer_object GL_OES_texture_npot GL_EXT_texture_format_BGRA8888",
                _ => "",
            };
            Some(V::Ref(vm.intern_str(s)))
        }
        "glViewport" => {
            state(h, |s| s.vp = (i(1), i(2), i(3), i(4)));
            None
        }
        "glMatrixMode" => {
            state(h, |s| s.mode = i(1));
            None
        }
        "glLoadIdentity" => {
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = ident(),
                _ => s.model = ident(),
            });
            None
        }
        "glPushMatrix" => {
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj_stack.push(s.proj),
                _ => s.model_stack.push(s.model),
            });
            None
        }
        "glPopMatrix" => {
            state(h, |s| match s.mode {
                GL_PROJECTION => {
                    if let Some(m) = s.proj_stack.pop() {
                        s.proj = m;
                    }
                }
                _ => {
                    if let Some(m) = s.model_stack.pop() {
                        s.model = m;
                    }
                }
            });
            None
        }
        "glLoadMatrixf" | "glLoadMatrixx" => {
            let m = read_mat(vm, args.get(1), args.get(2), xf);
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = m,
                _ => s.model = m,
            });
            None
        }
        "glMultMatrixf" | "glMultMatrixx" => {
            let m = read_mat(vm, args.get(1), args.get(2), xf);
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = mul(&s.proj, &m),
                _ => s.model = mul(&s.model, &m),
            });
            None
        }
        "glOrthof" | "glOrthox" => {
            let (l, r, b, t, n, fa) = (fv(1), fv(2), fv(3), fv(4), fv(5), fv(6));
            let m = [
                2.0 / (r - l),
                0.0,
                0.0,
                0.0,
                0.0,
                2.0 / (t - b),
                0.0,
                0.0,
                0.0,
                0.0,
                -2.0 / (fa - n),
                0.0,
                -(r + l) / (r - l),
                -(t + b) / (t - b),
                -(fa + n) / (fa - n),
                1.0,
            ];
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = mul(&s.proj, &m),
                _ => s.model = mul(&s.model, &m),
            });
            None
        }
        "glTranslatef" | "glTranslatex" => {
            let m = [
                1.0,
                0.0,
                0.0,
                0.0, //
                0.0,
                1.0,
                0.0,
                0.0, //
                0.0,
                0.0,
                1.0,
                0.0, //
                fv(1),
                fv(2),
                fv(3),
                1.0,
            ];
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = mul(&s.proj, &m),
                _ => s.model = mul(&s.model, &m),
            });
            None
        }
        "glScalef" | "glScalex" => {
            let m = [
                fv(1),
                0.0,
                0.0,
                0.0,
                0.0,
                fv(2),
                0.0,
                0.0,
                0.0,
                0.0,
                fv(3),
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
            ];
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = mul(&s.proj, &m),
                _ => s.model = mul(&s.model, &m),
            });
            None
        }
        "glRotatef" | "glRotatex" => {
            let (ang, x, y, z) = (fv(1).to_radians(), fv(2), fv(3), fv(4));
            let (s, c) = (ang.sin(), ang.cos());
            let m = if z != 0.0 {
                [
                    c + x * x * (1.0 - c),
                    x * y * (1.0 - c) + z * s,
                    0.0,
                    0.0,
                    x * y * (1.0 - c) - z * s,
                    c + y * y * (1.0 - c),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ]
            } else {
                ident()
            };
            state(h, |s| match s.mode {
                GL_PROJECTION => s.proj = mul(&s.proj, &m),
                _ => s.model = mul(&s.model, &m),
            });
            None
        }
        "glColor4f" | "glColor4x" => {
            let a = argb(&[fv(1), fv(2), fv(3), fv(4)]);
            state(h, |s| s.color = a);
            None
        }
        "glVertexPointer" => {
            let arr = args.get(4).and_then(|v| match v {
                V::Ref(b) if *b != 0 => Some(Arr {
                    buf: *b,
                    size: i(1),
                    ty: i(2),
                    stride: i(3),
                }),
                _ => None,
            });
            // Pin the buffer on the GL object so the GC can't reclaim
            // it while the pointer is bound.
            pseudo_set(vm, h, P_GL_VBUF, args.get(4).copied().unwrap_or(V::I32(0)));
            state(h, |s| s.vptr = arr);
            None
        }
        "glColorPointer" => {
            let arr = args.get(4).and_then(|v| match v {
                V::Ref(b) if *b != 0 => Some(Arr {
                    buf: *b,
                    size: i(1),
                    ty: i(2),
                    stride: i(3),
                }),
                _ => None,
            });
            pseudo_set(vm, h, P_GL_CBUF, args.get(4).copied().unwrap_or(V::I32(0)));
            state(h, |s| s.cptr = arr);
            None
        }
        "glEnableClientState" | "glDisableClientState" => {
            let on = name.starts_with("glEnable");
            if i(1) == GL_COLOR_ARRAY && !on {
                pseudo_set(vm, h, P_GL_CBUF, V::I32(0));
                state(h, |s| s.cptr = None);
            }
            None
        }
        "glLineWidth" | "glLineWidthx" => {
            state(h, |s| s.line_w = fv(1).max(0.5));
            None
        }
        "glDrawArrays" => {
            record(vm, h, i(1), i(2), i(3));
            None
        }
        "glDrawElements" => {
            if let Some(V::Ref(b)) = args.get(4).copied() {
                record_el(vm, h, i(1), i(2), i(3), b);
            }
            None
        }
        "glGetError" => Some(V::I32(0)),
        _ => None, // every other gl* call is a harmless no-op here
    }))
}

/// Read a 4x4 matrix arg — `float[16]`/`int[16]` guest array or a
/// FloatBuffer/IntBuffer. `fixed` divides by 65536 (`gl*Matrixx`).
fn read_mat(vm: &Vm, v: Option<&V>, off: Option<&V>, fixed: bool) -> [f32; 16] {
    let mut m = ident();
    let scale = if fixed { 65536.0 } else { 1.0 };
    if let Some(V::Ref(h)) = v {
        match vm.heap.get(*h) {
            Some(Obj::Array { data, .. }) => {
                let o = off.map(|v| i32v(*v)).unwrap_or(0).max(0) as usize;
                for (k, e) in m.iter_mut().enumerate() {
                    if let Some(v) = data.get(o + k) {
                        *e = f32v(v) / scale;
                    }
                }
            }
            Some(Obj::Host {
                state: HostState::Bytes(..) | HostState::Slot(_),
                ..
            }) => {
                let a = Arr {
                    buf: *h,
                    size: 4,
                    ty: if fixed { 0x140C } else { 0x1406 },
                    stride: 0,
                };
                for k in 0..4 {
                    let c = read_arr(vm, &a, k as i32);
                    m[k * 4..k * 4 + 4].copy_from_slice(&c);
                }
            }
            _ => {}
        }
    }
    m
}

// ---------------------------------------------------------------------
// GLES20 program-pipeline statics + android.opengl.Matrix. Programs and
// shaders are opaque ids; vertex data arrives via VBO uploads or direct
// buffers, the MVP via `glUniformMatrix4fv`. All GLES20 state hangs off
// the single shared GL object (STATES key 0).
//
// Static methods have no receiver — params start at args[0].

const GL20: u32 = 0;

/// Guest string arg → String.
fn gstr(vm: &Vm, v: &V) -> String {
    match v {
        V::Ref(h) => match vm.heap.get(*h) {
            Some(Obj::Str(s)) => s.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// `float[]` arg → Vec<f32> (`v` is the array, `off` its offset arg).
/// Also accepts a `FloatBuffer`/`ByteBuffer` host object.
fn farr(vm: &Vm, v: &V, off: &V, n: usize) -> Vec<f32> {
    let o = i32v(*off).max(0) as usize;
    match v {
        V::Ref(h) => match vm.heap.get(*h) {
            Some(Obj::Array { data, .. }) => (0..n)
                .map(|k| data.get(o + k).map(f32v).unwrap_or(0.0))
                .collect(),
            Some(Obj::Host {
                state: HostState::Slot(_) | HostState::Bytes(..),
                ..
            }) => {
                let pos = bbuf_pos(vm, *h);
                // The declared order flag can lie when data was written
                // through a differently-ordered view — probe both ways
                // and decode with the one yielding sane floats.
                let le = {
                    let sane = |le: bool| -> i64 {
                        (0..n.min(8))
                            .map(|k| {
                                let b: Vec<u8> = (0..4)
                                    .map(|j| byte_at(vm, *h, pos + o * 4 + k * 4 + j))
                                    .collect();
                                let a: [u8; 4] = b.try_into().unwrap_or([0; 4]);
                                let v = if le {
                                    f32::from_le_bytes(a)
                                } else {
                                    f32::from_be_bytes(a)
                                };
                                if !v.is_finite() {
                                    -3
                                } else if v != 0.0 && v.abs() < 1e-30 {
                                    -2
                                } else if v.abs() > 1e8 {
                                    -1
                                } else {
                                    1
                                }
                            })
                            .sum()
                    };
                    let decl = bbuf_le(vm, *h);
                    let (dl, db) = (sane(true), sane(false));
                    if dl == db {
                        decl
                    } else {
                        dl > db
                    }
                };
                (0..n)
                    .map(|k| {
                        let b: Vec<u8> = (0..4)
                            .map(|j| byte_at(vm, *h, pos + o * 4 + k * 4 + j))
                            .collect();
                        let a: [u8; 4] = b.try_into().unwrap_or([0; 4]);
                        if le {
                            f32::from_le_bytes(a)
                        } else {
                            f32::from_be_bytes(a)
                        }
                    })
                    .collect()
            }
            _ => vec![0.0; n],
        },
        _ => vec![0.0; n],
    }
}

/// Copy `size` bytes out of a guest `Buffer` into a VBO byte store.
fn buf_bytes(vm: &Vm, buf: &V, size: usize) -> Vec<u8> {
    let V::Ref(h) = buf else { return vec![0; size] };
    if let Some(arr) = elem_arr(vm, *h) {
        // Typed view (IntBuffer/FloatBuffer/ShortBuffer): elements are
        // stored as values, serialized at the view's element width and
        // declared order.
        if let Some(Obj::Array { data, .. }) = vm.heap.get(arr) {
            let pos = bbuf_pos(vm, *h);
            let esz = i32v(pseudo_get(vm, *h, super::P_BBUF_ESZ).unwrap_or(V::I32(4))).clamp(1, 8)
                as usize;
            let le = bbuf_le(vm, *h);
            let mut out = Vec::with_capacity(size);
            for i in 0..size / esz {
                let v = i32v(data.get(pos + i).copied().unwrap_or(V::I32(0)));
                let b = if le { v.to_le_bytes() } else { v.to_be_bytes() };
                out.extend_from_slice(&b[4 - esz..]);
            }
            out.resize(size, 0);
            return out;
        }
    }
    let pos = bbuf_pos(vm, *h);
    (0..size).map(|i| byte_at(vm, *h, pos + i)).collect()
}

/// Decode `glTexImage2D`/`glTexSubImage2D` source pixels to straight
/// RGBA8. Null `pixels` yields a zeroed buffer (sized-only alloc).
fn tex_pixels(vm: &Vm, src: &V, w: usize, h: usize, fmt: i32, ty: i32, align: i32) -> Vec<u8> {
    let npix = w.saturating_mul(h);
    if npix == 0 {
        return Vec::new();
    }
    let align = align.clamp(1, 8) as usize;
    let ch = match fmt {
        0x1908 => 4,          // GL_RGBA
        0x80E1 => 4,          // GL_BGRA (EXT_texture_format_BGRA8888)
        0x1907 => 3,          // GL_RGB
        0x190A => 2,          // GL_LUMINANCE_ALPHA
        0x1906 | 0x1909 => 1, // GL_ALPHA | GL_LUMINANCE
        _ => 4,
    };
    // Rows are padded up to GL_UNPACK_ALIGNMENT bytes in the source.
    let row_bytes = |bpp: usize| w * bpp;
    let stride = |bpp: usize| {
        let rb = row_bytes(bpp);
        rb + (align - rb % align) % align
    };
    let expand = |r: u32, g: u32, b: u32, a: u32, o: &mut Vec<u8>| {
        o.extend_from_slice(&[r as u8, g as u8, b as u8, a as u8]);
    };
    let mut o = Vec::with_capacity(npix * 4);
    match ty {
        0x1401 => {
            // GL_UNSIGNED_BYTE
            let st = stride(ch);
            let b = buf_bytes(vm, src, st * h);
            for p in 0..npix {
                let (y, x) = (p / w.max(1), p % w.max(1));
                let s = y * st + x * ch;
                if s + ch > b.len() {
                    break;
                }
                let px = &b[s..s + ch];
                match fmt {
                    0x80E1 => expand(px[2] as u32, px[1] as u32, px[0] as u32, px[3] as u32, &mut o),
                    0x1907 => expand(px[0] as u32, px[1] as u32, px[2] as u32, 255, &mut o),
                    0x190A => expand(
                        px[0] as u32,
                        px[0] as u32,
                        px[0] as u32,
                        px[1] as u32,
                        &mut o,
                    ),
                    0x1906 => expand(255, 255, 255, px[0] as u32, &mut o),
                    0x1909 => expand(px[0] as u32, px[0] as u32, px[0] as u32, 255, &mut o),
                    _ => o.extend_from_slice(px),
                }
            }
        }
        // Packed u16 formats — byte order follows the buffer order.
        0x8363 | 0x8033 | 0x8034 => {
            let le = upload_le(vm, src);
            let st = stride(2);
            let b = buf_bytes(vm, src, st * h);
            for p in 0..npix {
                let (y, x) = (p / w.max(1), p % w.max(1));
                let s = y * st + x * 2;
                if s + 2 > b.len() {
                    break;
                }
                let v = if le {
                    u16::from_le_bytes([b[s], b[s + 1]])
                } else {
                    u16::from_be_bytes([b[s], b[s + 1]])
                };
                match ty {
                    0x8363 => {
                        // RGB_565
                        let r = ((v >> 11) & 0x1F) as u32 * 255 / 31;
                        let g = ((v >> 5) & 0x3F) as u32 * 255 / 63;
                        let bl = (v & 0x1F) as u32 * 255 / 31;
                        expand(r, g, bl, 255, &mut o);
                    }
                    0x8033 => {
                        // RGBA_4444
                        let r = ((v >> 12) & 0xF) as u32 * 17;
                        let g = ((v >> 8) & 0xF) as u32 * 17;
                        let bl = ((v >> 4) & 0xF) as u32 * 17;
                        let a = (v & 0xF) as u32 * 17;
                        expand(r, g, bl, a, &mut o);
                    }
                    _ => {
                        // RGB5_A1
                        let r = ((v >> 11) & 0x1F) as u32 * 255 / 31;
                        let g = ((v >> 6) & 0x1F) as u32 * 255 / 31;
                        let bl = ((v >> 1) & 0x1F) as u32 * 255 / 31;
                        let a = if v & 1 == 1 { 255 } else { 0 };
                        expand(r, g, bl, a, &mut o);
                    }
                }
            }
        }
        _ => o.resize(npix * 4, 0),
    }
    o.resize(npix * 4, 0);
    o
}

/// Resolve the texture id vertex `i` samples: the `*TexIndex*` attrib
/// picks the sampler (`u_Tex{n}` name suffix, single-sampler draw →
/// index 0), the sampler's uniform holds the bound unit, the unit
/// holds the texture id. 0 = untextured.
fn tex_id_at(
    vm: &Vm,
    st: &GlState,
    uv_ok: bool,
    tidx_a: &Option<Attrib>,
    samplers: &[(i32, String)],
    i: usize,
    inst: usize,
) -> Option<Arc<TexImg>> {
    if !uv_ok || samplers.is_empty() {
        return None;
    }
    let ti = tidx_a
        .as_ref()
        .map(|a| attr_inst(vm, st, a, i, inst)[0] as i32)
        .unwrap_or(0);
    let loc = samplers
        .iter()
        .find(|(_, n)| n.ends_with(&ti.to_string()))
        .map(|(l, _)| *l)
        .or(if samplers.len() == 1 {
            Some(samplers[0].0)
        } else {
            None
        });
    let loc = loc?;
    let unit = st
        .uniforms
        .get(&loc)
        .and_then(|v| v.first())
        .copied()
        .unwrap_or(0.0) as i32;
    st.tex_bound
        .get(&unit)
        .and_then(|id| st.textures.get(id))
        .cloned()
}

fn attr_at(vm: &Vm, st: &GlState, a: &Attrib, i: usize) -> [f32; 4] {
    if a.buf > 0 {
        // Direct buffer/array path — same decoding as glVertexPointer.
        let arr = Arr {
            buf: a.buf as u32,
            size: a.size,
            ty: a.ty,
            stride: a.stride,
        };
        let mut c = read_arr(vm, &arr, i as i32);
        if a.ty == 0x1401 && !a.normalized {
            for v in &mut c {
                *v /= 255.0;
            }
        }
        return c;
    }
    // VBO path: `buf` is the negated bound buffer id, `off` the byte
    // offset into it.
    let Some(data) = st.vbos.get(&(-a.buf)) else {
        return [0.0; 4];
    };
    let le = st.vbo_le.get(&(-a.buf)).copied().unwrap_or(true);
    // GL default for missing components is (0, 0, 0, 1).
    let mut o = [0.0f32, 0.0, 0.0, 1.0];
    let w = elem_w(a.ty);
    let stride = if a.stride > 0 {
        a.stride as usize
    } else {
        a.size.max(1) as usize * w
    };
    let base = a.off + i * stride;
    for (k, o) in o.iter_mut().enumerate().take(a.size.clamp(0, 4) as usize) {
        let at = base + k * w;
        *o = match a.ty {
            0x1406 => data
                .get(at..at + 4)
                .map(|b| {
                    let b = [b[0], b[1], b[2], b[3]];
                    if le {
                        f32::from_le_bytes(b)
                    } else {
                        f32::from_be_bytes(b)
                    }
                })
                .unwrap_or(0.0),
            0x1401 => {
                let b = data.get(at).copied().unwrap_or(0) as f32;
                if a.normalized {
                    b / 255.0
                } else {
                    b
                }
            }
            _ => 0.0,
        };
    }
    o
}

fn attr_inst(vm: &Vm, st: &GlState, a: &Attrib, vertex: usize, inst: usize) -> [f32; 4] {
    attr_at(vm, st, a, if a.divisor == 0 { vertex } else { inst })
}

fn parse_shader_attribs(src: &str) -> HashMap<i32, String> {
    let mut out = HashMap::new();
    // Shader sources are often concatenated into one Java string line.
    // Split at semicolons rather than newlines so in-source layout
    // declarations are found in either form.
    for stmt in src.split(';') {
        let line = stmt.trim();
        if !(line.contains("layout") && line.contains("location") && line.contains(" in ")) {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        let num: String = line[eq + 1..]
            .chars()
            .take_while(|c| c.is_ascii_whitespace() || c.is_ascii_digit())
            .filter(|c| c.is_ascii_digit())
            .collect();
        let Ok(loc) = num.parse::<i32>() else {
            continue;
        };
        let Some(ins) = line.rfind(" in ") else {
            continue;
        };
        let rest = line[ins + 4..].trim_start();
        let name = rest
            .split_whitespace()
            .nth(1)
            .unwrap_or("")
            .trim_end_matches(';');
        if !name.is_empty() {
            out.insert(loc, name.to_string());
        }
    }
    out
}

fn attrib_name(st: &GlState, loc: i32, fallback: &str) -> String {
    st.prog_attrib_names
        .get(&st.current_program)
        .and_then(|m| m.get(&loc))
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

fn put_uniform(st: &mut GlState, loc: i32, vals: Vec<f32>) {
    st.uniform_prog.insert(loc, st.current_program);
    st.uniforms.insert(loc, vals);
}

fn uniform_scalar(st: &GlState, wanted: &str) -> f32 {
    st.uni_names
        .iter()
        .find(|(loc, name)| {
            name.eq_ignore_ascii_case(wanted)
                && st.uniform_prog.get(*loc).copied().unwrap_or(0) == st.current_program
        })
        .and_then(|(loc, _)| st.uniforms.get(loc))
        .and_then(|v| v.first())
        .copied()
        .unwrap_or(0.0)
}

fn uniform_vec(st: &GlState, wanted: &str) -> Option<Vec<f32>> {
    st.uni_names
        .iter()
        .find(|(loc, name)| {
            name.eq_ignore_ascii_case(wanted)
                && st.uniform_prog.get(*loc).copied().unwrap_or(0) == st.current_program
        })
        .and_then(|(loc, _)| st.uniforms.get(loc))
        .cloned()
}

/// Approximate the constant output of simple fragment shaders. GLES
/// programs often have no vertex-color attribute: their color is a
/// uniform (`uColor`) or, for full-screen gradient shaders, endpoints
/// such as `uTop`/`uBottom`. Falling back to GL's fixed-function white
/// makes those programs cover the entire scene with opaque white.
fn fragment_color(st: &GlState) -> u32 {
    if let Some(v) = uniform_vec(st, "uColor") {
        if v.len() >= 3 {
            return argb(&[v[0], v[1], v[2], v.get(3).copied().unwrap_or(1.0)]);
        }
    }
    if let (Some(top), Some(bottom)) = (uniform_vec(st, "uTop"), uniform_vec(st, "uBottom")) {
        if top.len() >= 3 && bottom.len() >= 3 {
            return argb(&[
                (top[0] + bottom[0]) * 0.5,
                (top[1] + bottom[1]) * 0.5,
                (top[2] + bottom[2]) * 0.5,
                1.0,
            ]);
        }
    }
    st.color
}

/// The composite transform guests upload via `glUniformMatrix4fv`.
/// Some apps ship one "mvp" uniform; engines like Korge upload
/// `u_ProjMat`/`u_ViewMat`/`u_ModelMat` separately — compose those in
/// projection→view→model order (outermost first, as a column-vector
/// `M*v` product).
fn mvp_uniform(st: &GlState) -> Option<[f32; 16]> {
    let mat_at = |pred: &dyn Fn(&str) -> bool| -> Option<[f32; 16]> {
        let mut out = None;
        for (&loc, name) in &st.uni_names {
            if pred(&name.to_lowercase())
                && st.uniform_prog.get(&loc).copied().unwrap_or(0) == st.current_program
            {
                if let Some(v) = st.uniforms.get(&loc) {
                    if v.len() >= 16 {
                        let mut m = [0.0f32; 16];
                        m.copy_from_slice(&v[..16]);
                        out = Some(m);
                    }
                }
            }
        }
        out
    };
    if let Some(m) = mat_at(&|n| n.contains("mvp")) {
        return Some(m);
    }
    let proj = mat_at(&|n| n.contains("proj") || n.contains("persp"));
    let view = mat_at(&|n| {
        !n.contains("proj") && (n.contains("view") || n.contains("lookat") || n.contains("cam"))
    });
    let model = mat_at(&|n| n.contains("model") || n.contains("world"));
    let mut m: Option<[f32; 16]> = None;
    for part in [proj, view, model].into_iter().flatten() {
        m = Some(match m {
            None => part,
            Some(acc) => mul(&acc, &part),
        });
    }
    m
}

/// Probe a float VBO's byte order: sample a few f32 lanes both ways
/// and pick the order producing sane magnitudes (finite, not
/// denormal-tiny — a wrong-order read of `43 82 80 00` yields
/// ~1e-38, an unmistakable tell).
fn detect_f32_le(data: &[u8], off: usize, stride: usize, samples: usize) -> bool {
    let score = |le: bool| -> i64 {
        let mut s = 0i64;
        for i in 0..samples.max(1) {
            let at = off + i * stride;
            let Some(b) = data.get(at..at + 4) else { break };
            let v = if le {
                f32::from_le_bytes([b[0], b[1], b[2], b[3]])
            } else {
                f32::from_be_bytes([b[0], b[1], b[2], b[3]])
            };
            if !v.is_finite() {
                s -= 3;
            } else if v != 0.0 && v.abs() < 1e-30 {
                s -= 2;
            } else if v.abs() > 1e8 {
                s -= 1;
            } else {
                s += 1;
            }
        }
        s
    };
    score(true) >= score(false)
}

/// Index-buffer byte order: pick the interpretation whose max index
/// is smaller — byte-swapped shorts read ~256x too large.
fn detect_idx_le(data: &[u8], off: usize, w: usize, n: usize) -> bool {
    let maxv = |le: bool| -> u64 {
        (0..n)
            .map(|k| {
                let at = off + k * w;
                (0..w)
                    .map(|j| {
                        let b = if le { at + j } else { at + w - 1 - j };
                        (data.get(b).copied().unwrap_or(0) as u64) << (8 * j)
                    })
                    .sum::<u64>()
            })
            .max()
            .unwrap_or(0)
    };
    maxv(true) <= maxv(false)
}

/// GLES20 draw: resolve position/color/circle attribs per vertex and
/// record a Prim exactly like the fixed-function path. `idxs` are the
/// vertex indices to emit (glDrawArrays: a range; glDrawElements: the
/// decoded index list).
fn record20(vm: &Vm, st: &mut GlState, mode: i32, idxs: &[i32]) {
    record20_one(vm, st, mode, idxs, 0)
}

fn record20_one(vm: &Vm, st: &mut GlState, mode: i32, idxs: &[i32], inst: usize) {
    let find = |n: &str| -> Option<Attrib> {
        st.attribs
            .values()
            .find(|a| a.enabled && a.name == n)
            .cloned()
    };
    if crate::hotflags().drawdbg {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 {
            for (k, a) in &st.attribs {
                eprintln!(
                    "[gldbg] attr {k} name={} sz={} ty={:#x} nrm={} str={} off={} buf={} en={}",
                    a.name, a.size, a.ty, a.normalized, a.stride, a.off, a.buf, a.enabled
                );
            }
            eprintln!(
                "[gldbg] vbos={:?} unames={:?}",
                st.vbos
                    .keys()
                    .map(|k| (*k, st.vbos[k].len()))
                    .collect::<Vec<_>>(),
                st.uni_names
            );
            if let Some(pa) = st
                .attribs
                .values()
                .filter(|a| a.enabled && a.ty == 0x1406 && a.size >= 2)
                .min_by_key(|a| a.off)
                .cloned()
            {
                for i in 0..4usize {
                    eprintln!(
                        "[gldbg] v{i} pos={:?} col={:?}",
                        attr_at(vm, st, &pa, i),
                        st.attribs
                            .values()
                            .find(|a| a.enabled && a.name.contains("olor"))
                            .cloned()
                            .map(|a| attr_at(vm, st, &a, i))
                    );
                }
                eprintln!(
                    "[gldbg] idxs0={:?} mvp={:?}",
                    &idxs[..idxs.len().min(8)],
                    mvp_uniform(st).map(|m| m[..4].to_vec())
                );
                if let Some(d) = st.vbos.get(&(-pa.buf)) {
                    eprintln!("[gldbg] vbuf[{}] {:02x?}", -pa.buf, &d[..d.len().min(48)]);
                }
                if let Some(d) = st.vbos.get(&st.vbo_idx) {
                    eprintln!(
                        "[gldbg] ibuf[{}] {:02x?}",
                        st.vbo_idx,
                        &d[..d.len().min(16)]
                    );
                }
            }
        }
    }
    // Position: the attribute literally named "position" when bound
    // by name — otherwise the first float vec2+ attribute at the
    // lowest byte offset (Korge binds `a_Pos` at off 0 of a packed
    // interleaved vertex).
    let pos_a = find("position").or_else(|| {
        st.attribs
            .values()
            .filter(|a| a.enabled && a.ty == 0x1406 && a.size >= 2)
            .min_by_key(|a| a.off)
            .cloned()
    });
    let Some(pos_a) = pos_a else { return };
    // Tag the position VBO's byte order once per draw — uploads that
    // came through a non-native-ordered guest view need BE decoding.
    if pos_a.buf < 0 {
        if let Some(d) = st.vbos.get(&(-pos_a.buf)) {
            let stride = if pos_a.stride > 0 {
                pos_a.stride as usize
            } else {
                pos_a.size.max(1) as usize * elem_w(pos_a.ty)
            };
            let le = detect_f32_le(d, pos_a.off, stride, 8);
            st.vbo_le.insert(-pos_a.buf, le);
        }
    }
    let col_a = st
        .attribs
        .iter()
        .find(|(loc, a)| a.enabled && attrib_name(st, **loc, &a.name).contains("olor"))
        .map(|(_, a)| a)
        .cloned()
        .or_else(|| {
            // Normalized ubyte vectors at size 3-4 are virtually always
            // packed RGBA vertex colors (Korge: `a_ColMul`/`a_ColAdd`).
            st.attribs
                .values()
                .filter(|a| {
                    a.enabled && a.ty == 0x1401 && a.normalized && (3..=4).contains(&a.size)
                })
                .min_by_key(|a| a.off)
                .cloned()
        });
    let ctr_a = find("inCenter");
    let rad_a = find("inRadiusSquared");
    let attr_named = |wanted: &str| {
        st.attribs
            .iter()
            .find(|(loc, a)| {
                a.enabled && attrib_name(st, **loc, &a.name).eq_ignore_ascii_case(wanted)
            })
            .map(|(_, a)| a)
            .cloned()
    };
    let center_a = attr_named("aCenter");
    let normal_a = attr_named("aNormal");
    let tangent_a = attr_named("aTangent");
    let mut quad_a = attr_named("aQuad");
    if quad_a.is_none() && center_a.is_some() && tangent_a.is_some() {
        // In-source attribute locations are global in this approximation;
        // a later shader can overwrite location 0's name. For the
        // center+normal+tangent sticker vertex format, the vec2 at the
        // lowest offset is the quad coordinate.
        quad_a = st
            .attribs
            .values()
            .filter(|a| a.enabled && a.ty == 0x1406 && a.size == 2)
            .min_by_key(|a| a.off)
            .cloned();
    }
    let lift = uniform_scalar(st, "uLift");
    // Texturing: an enabled float vec2 attrib named *tex*/*uv* is the
    // UV source; an optional index attrib (*TexIndex*) selects which
    // sampler uniform the vertex feeds (Korge's a_Tex/a_TexIndex).
    let uv_a = st
        .attribs
        .values()
        .find(|a| {
            a.enabled && a.ty == 0x1406 && a.size == 2 && {
                let n = a.name.to_lowercase();
                n.contains("tex") || n.contains("uv")
            }
        })
        .cloned();
    let tidx_a = st
        .attribs
        .values()
        .find(|a| {
            a.enabled && {
                let n = a.name.to_lowercase();
                n.contains("tex") && n.contains("index")
            }
        })
        .cloned();
    // Sampler uniforms: names mentioning tex/sampler; value = unit.
    let samplers: Vec<(i32, String)> = st
        .uni_names
        .iter()
        .filter(|(_, n)| {
            let n = n.to_lowercase();
            n.contains("tex") || n.contains("sampler")
        })
        .map(|(l, n)| (*l, n.clone()))
        .collect();
    let mvp = mvp_uniform(st);
    let (vx, vy, vw, vh) = st.vp;
    let to_px = |v: [f32; 4]| -> (f32, f32) {
        let o = match &mvp {
            Some(m) => apply(m, v),
            None => v,
        };
        let w = if o[3] != 0.0 { o[3] } else { 1.0 };
        (
            vx as f32 + (o[0] / w + 1.0) * vw as f32 / 2.0,
            vy as f32 + vh as f32 - (o[1] / w + 1.0) * vh as f32 / 2.0,
        )
    };
    let mut verts = Vec::with_capacity(idxs.len());
    let mut colors = Vec::with_capacity(idxs.len());
    let mut uvs = Vec::new();
    let mut tex_ids = Vec::new();
    // Circle quads repeat one circle's center/radius per vertex —
    // dedupe consecutive repeats into a single fan (mode -2).
    let mut last_c: Option<(f32, f32, f32)> = None;
    for &i in idxs {
        let i = i.max(0) as usize;
        let p0 = attr_inst(vm, st, &pos_a, i, inst);
        let p = if let (Some(qa), Some(ca), Some(na), Some(ta)) =
            (&quad_a, &center_a, &normal_a, &tangent_a)
        {
            // Twist Cubee's sticker vertex shader:
            // center + normal*lift + tangent*q.x + cross(normal,tangent)*q.y.
            let q = attr_inst(vm, st, qa, i, inst);
            let c = attr_inst(vm, st, ca, i, inst);
            let n = attr_inst(vm, st, na, i, inst);
            let t = attr_inst(vm, st, ta, i, inst);
            let cross = [
                n[1] * t[2] - n[2] * t[1],
                n[2] * t[0] - n[0] * t[2],
                n[0] * t[1] - n[1] * t[0],
            ];
            [
                c[0] + n[0] * lift + t[0] * q[0] + cross[0] * q[1],
                c[1] + n[1] * lift + t[1] * q[0] + cross[1] * q[1],
                c[2] + n[2] * lift + t[2] * q[0] + cross[2] * q[1],
                1.0,
            ]
        } else if st
            .attribs
            .iter()
            .find(|(_, a)| std::ptr::eq(*a, &pos_a))
            .map(|(loc, a)| attrib_name(st, *loc, &a.name))
            .unwrap_or_else(|| pos_a.name.clone())
            .eq_ignore_ascii_case("aPos")
        {
            if let Some(ca) = &center_a {
                let c = attr_inst(vm, st, ca, i, inst);
                [p0[0] + c[0], p0[1] + c[1], p0[2] + c[2], 1.0]
            } else {
                p0
            }
        } else {
            p0
        };
        let mut col = match &col_a {
            Some(a) => argb(&attr_inst(vm, st, a, i, inst)),
            None => fragment_color(st),
        };
        if !st.blend {
            col |= 0xFF00_0000;
        }
        if let (Some(ca), Some(ra)) = (&ctr_a, &rad_a) {
            let c = attr_inst(vm, st, ca, i, inst);
            let r = attr_at(vm, st, ra, i);
            // inCenter/inRadiusSquared are already pixel-space (the
            // renderer world->px-transforms them on the guest side).
            let cir = (c[0], c[1], r[0].max(0.0).sqrt());
            if last_c != Some(cir) {
                last_c = Some(cir);
                let mut v = Vec::with_capacity(25);
                for k in 0..=24 {
                    let a = k as f32 * std::f32::consts::TAU / 24.0;
                    v.push((cir.0 + a.cos() * cir.2, cir.1 - a.sin() * cir.2));
                }
                st.prims.push(Prim {
                    mode: -2,
                    verts: v,
                    colors: vec![col],
                    tex: None,
                });
            }
        }
        verts.push(to_px([p[0], p[1], p[2], 1.0]));
        colors.push(col);
        if let Some(a) = &uv_a {
            let u = attr_inst(vm, st, a, i, inst);
            uvs.push((u[0], u[1]));
            tex_ids.push(tex_id_at(vm, st, true, &tidx_a, &samplers, i, inst));
        }
    }
    if mode >= 0 {
        st.prims.push(Prim {
            mode,
            verts,
            colors,
            tex: if uvs.is_empty() {
                None
            } else {
                Some((tex_ids, uvs))
            },
        });
    }
}

/// GLES20 statics — handled names return, the rest falls through to
/// dex execution (real Java for the Matrix helpers we don't intercept).
pub(crate) fn call_static(
    vm: &mut Vm,
    class: &str,
    name: &str,
    _sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    if class == "Landroid/opengl/Matrix;" {
        return Ok(matrix_call(vm, name, args));
    }
    // GLES10/GLES11 are static mirrors of the GL10/GL11 interfaces —
    // ES1 games (KorGE's compatibility path among them) call through
    // these classes, and dropping them made glGetString return void, so
    // guests parsed the GL version as 0 and broke their render setup.
    if !matches!(
        class,
        "Landroid/opengl/GLES10;"
            | "Landroid/opengl/GLES11;"
            | "Landroid/opengl/GLES20;"
            | "Landroid/opengl/GLES30;"
            | "Landroid/opengl/GLES11Ext;"
    ) {
        return Ok(None);
    }
    if crate::hotflags().drawdbg {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 200 {
            eprintln!("[gldbg] gles20 {name} args={args:?}");
        }
    }
    let i = |n: usize| args.get(n).map(|v| i32v(*v)).unwrap_or(0);
    let f = |n: usize| args.get(n).map(f32v).unwrap_or(0.0);
    Ok(Some(match name {
        "glGetString" => {
            // Apps parse GL_EXTENSIONS for capability checks — a null
            // or void result NPEs their probe (`Lv.d()` in 2048).
            let s = match i(0) {
                0x1F00 => "ovelo",               // GL_VENDOR
                0x1F01 => "ovelo GLES 2.0",      // GL_RENDERER
                0x1F02 => "OpenGL ES 2.0 ovelo", // GL_VERSION
                0x8B8C => "OpenGL ES GLSL ES 1.00", // GL_SHADING_LANGUAGE_VERSION
                // GL_EXTENSIONS (0x1F03): advertise the fixed-pipeline
                // and VBO surface ovelo actually implements — guests gate
                // capability probes on substrings of this list.
                0x1F03 => "GL_OES_vertex_buffer_object GL_OES_framebuffer_object GL_OES_texture_npot GL_EXT_texture_format_BGRA8888",
                _ => "",
            };
            Some(V::Ref(vm.intern_str(s)))
        }
        "glAttachShader" => {
            state(GL20, |s| {
                s.program_shaders.entry(i(0)).or_default().push(i(1));
            });
            None
        }
        "glLinkProgram" => {
            state(GL20, |s| {
                let mut names = HashMap::new();
                if let Some(shaders) = s.program_shaders.get(&i(0)) {
                    for sh in shaders {
                        if let Some(src) = s.shader_srcs.get(sh) {
                            for (loc, name) in parse_shader_attribs(src) {
                                names.insert(loc, name);
                            }
                        }
                    }
                }
                s.prog_attrib_names.insert(i(0), names);
            });
            None
        }
        "glCreateShader" | "glCreateProgram" | "glGetAttribLocation" | "glGetUniformLocation" => {
            Some(V::I32(state(GL20, |s| {
                if name.starts_with("glGet") {
                    let program = i(0);
                    let key = gstr(vm, args.get(1).unwrap_or(&V::I32(0)));
                    let uniform = name.contains("Uniform");
                    let lookup = if uniform {
                        &mut s.uniform_lookup
                    } else {
                        &mut s.attrib_lookup
                    };
                    if let Some(&loc) = lookup.get(&(program, key.clone())) {
                        return loc;
                    }
                    let loc = s.next_id;
                    s.next_id += 1;
                    lookup.insert((program, key.clone()), loc);
                    if uniform {
                        s.uni_names.insert(loc, key);
                    } else {
                        s.attrib_names.insert(loc, key);
                    }
                    loc
                } else {
                    let id = s.next_id;
                    s.next_id += 1;
                    id
                }
            })))
        }
        "glGenVertexArrays" => {
            let n = i(0).max(0);
            if let V::Ref(h) = args.get(1).copied().unwrap_or(V::I32(0)) {
                let ids: Vec<i32> = state(GL20, |s| {
                    (0..n)
                        .map(|_| {
                            let id = s.next_id;
                            s.next_id += 1;
                            id
                        })
                        .collect()
                });
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(h) {
                    let off = i(2).max(0) as usize;
                    for (k, id) in ids.iter().enumerate() {
                        if let Some(slot) = data.get_mut(off + k) {
                            *slot = V::I32(*id);
                        }
                    }
                }
            }
            None
        }
        "glBindVertexArray" => {
            let next = i(0);
            state(GL20, |s| {
                if s.current_vao != next {
                    s.vao_attribs.insert(s.current_vao, s.attribs.clone());
                    s.vao_idxbuf.insert(s.current_vao, s.vbo_idx);
                    s.attribs = s.vao_attribs.get(&next).cloned().unwrap_or_default();
                    s.vbo_idx = s.vao_idxbuf.get(&next).copied().unwrap_or(0);
                    s.current_vao = next;
                }
            });
            None
        }
        "glGenBuffers" | "glGenTextures" | "glGenFramebuffers" | "glGenRenderbuffers" => {
            let n = i(0).max(0);
            if let V::Ref(h) = args.get(1).copied().unwrap_or(V::I32(0)) {
                let ids: Vec<i32> = state(GL20, |s| {
                    (0..n)
                        .map(|_| {
                            let id = s.next_id;
                            s.next_id += 1;
                            id
                        })
                        .collect()
                });
                match vm.heap.get(h) {
                    Some(Obj::Array { .. }) => {
                        let off = i(2).max(0) as usize;
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(h) {
                            for (k, id) in ids.iter().enumerate() {
                                if let Some(slot) = data.get_mut(off + k) {
                                    *slot = V::I32(*id);
                                }
                            }
                        }
                    }
                    // `IntBuffer` overload — a typed view over a byte[]
                    // backing; write each id at the view's position in
                    // the view's byte order. Without this the guest
                    // binds id 0 for every buffer and uploads collide
                    // (Korge's vertex and index buffers landed in the
                    // same slot).
                    Some(Obj::Host {
                        state: HostState::Slot(V::Ref(b)),
                        ..
                    }) if matches!(vm.heap.get(*b), Some(Obj::Array { .. })) => {
                        let arr = *b;
                        let pos = bbuf_pos(vm, h);
                        let le = bbuf_le(vm, h);
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                            for (k, id) in ids.iter().enumerate() {
                                let bs = if le {
                                    id.to_le_bytes()
                                } else {
                                    id.to_be_bytes()
                                };
                                for (j, byte) in bs.iter().enumerate() {
                                    if let Some(slot) = data.get_mut(pos + k * 4 + j) {
                                        *slot = V::I32(*byte as i8 as i32);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        "glBindBuffer" => {
            let (t, id) = (i(0), i(1));
            state(GL20, |s| {
                if t == 0x8892 {
                    s.vbo_arr = id;
                } else if t == 0x8893 {
                    s.vbo_idx = id;
                }
                if id > 0 {
                    s.vbos.entry(id).or_default();
                }
            });
            None
        }
        "glBufferData" => {
            let (t, size) = (i(0), i(1).max(0) as usize);
            if crate::hotflags().drawdbg {
                if let V::Ref(h) = args.get(2).copied().unwrap_or(V::I32(0)) {
                    eprintln!(
                        "[gldbg] bufferData size={size} obj={:?} pos={} le={}",
                        vm.heap.get(h).map(|o| match o {
                            Obj::Host { desc, state, .. } => format!("Host {desc} {state:?}"),
                            Obj::Instance { .. } => "Instance".into(),
                            Obj::Array { elem, .. } => format!("Array[{elem}]"),
                            _ => "other".into(),
                        }),
                        bbuf_pos(vm, h),
                        bbuf_le(vm, h),
                    );
                }
            }
            let src = args.get(2).copied().unwrap_or(V::I32(0));
            let data = buf_bytes(vm, &src, size);
            state(GL20, |s| {
                let id = if t == 0x8893 { s.vbo_idx } else { s.vbo_arr };
                s.vbos.insert(id, data);
                s.vbo_le.insert(id, upload_le(vm, &src));
            });
            None
        }
        "glBufferSubData" => {
            let (t, off, size) = (i(0), i(1).max(0) as usize, i(2).max(0) as usize);
            let src = args.get(3).copied().unwrap_or(V::I32(0));
            let data = buf_bytes(vm, &src, size);
            state(GL20, |s| {
                let id = if t == 0x8893 { s.vbo_idx } else { s.vbo_arr };
                let v = s.vbos.entry(id).or_default();
                // A partial write can't change the order of bytes it
                // doesn't touch — keep the recorded flag unless this
                // write covers the whole buffer.
                let whole = off == 0 && size >= v.len();
                if v.len() < off + size {
                    v.resize(off + size, 0);
                }
                v[off..off + size].copy_from_slice(&data);
                if whole {
                    s.vbo_le.insert(id, upload_le(vm, &src));
                }
            });
            None
        }
        "glBindAttribLocation" => {
            // Programs bind attrib indices before link — Korge uses
            // this exclusively (never calls glGetAttribLocation), so
            // this is where `attrib_names` actually fills.
            let an = gstr(vm, args.get(2).unwrap_or(&V::I32(0)));
            state(GL20, |s| {
                s.attrib_names.insert(i(1), an);
            });
            None
        }
        "glVertexAttribPointer" => {
            // (indx, size, type, normalized, stride, Buffer | vbo offset)
            let idx = i(0);
            state(GL20, |s| {
                let (buf, off) = match args.get(5).copied().unwrap_or(V::I32(0)) {
                    V::Ref(h) => (h as i32, 0),
                    o => (-s.vbo_arr, i32v(o).max(0) as usize),
                };
                s.attribs.insert(
                    idx,
                    Attrib {
                        name: s.attrib_names.get(&idx).cloned().unwrap_or_default(),
                        size: i(1),
                        ty: i(2),
                        normalized: i(3) != 0,
                        stride: i(4),
                        off,
                        buf,
                        divisor: 0,
                        enabled: true,
                    },
                );
            });
            None
        }
        "glVertexAttribDivisor" => {
            state(GL20, |s| {
                if let Some(a) = s.attribs.get_mut(&i(0)) {
                    a.divisor = i(1);
                }
            });
            None
        }
        "glEnableVertexAttribArray" | "glDisableVertexAttribArray" => {
            let idx = i(0);
            state(GL20, |s| {
                if let Some(a) = s.attribs.get_mut(&idx) {
                    a.enabled = name.starts_with("glEnable");
                }
            });
            None
        }
        "glEnable" | "glDisable" => {
            let cap = i(0);
            if cap == 0x0BE2 {
                // GL_BLEND
                state(GL20, |s| s.blend = name.starts_with("glEnable"));
            }
            None
        }
        "glUniformMatrix4fv" => {
            let (loc, n) = (i(0), (i(1) * 16).max(0) as usize);
            let vals = farr(
                vm,
                args.get(3).unwrap_or(&V::I32(0)),
                args.get(4).unwrap_or(&V::I32(0)),
                n,
            );
            if crate::hotflags().drawdbg {
                static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 12 {
                    let buf = args.get(3).copied().unwrap_or(V::I32(0));
                    let (pos, ord, kind) = match buf {
                        V::Ref(h) => (
                            bbuf_pos(vm, h),
                            bbuf_le(vm, h),
                            vm.heap
                                .get(h)
                                .map(|o| format!("{o:?}"))
                                .unwrap_or_default()
                                .chars()
                                .take(60)
                                .collect::<String>(),
                        ),
                        _ => (0, false, format!("{buf:?}")),
                    };
                    let dump: Vec<u8> = match buf {
                        V::Ref(h) => (0..96).map(|j| byte_at(vm, h, j)).collect(),
                        _ => Vec::new(),
                    };
                    eprintln!(
                        "[gldbg] uniform4 loc={loc} pos={pos} le={ord} kind={kind} v={:?}\n  raw={:02x?}",
                        &vals[..vals.len().min(4)],
                        dump
                    );
                }
            }
            state(GL20, |s| put_uniform(s, loc, vals));
            None
        }
        "glDrawArrays" => {
            let (mode, first, count) = (i(0), i(1), i(2).max(0));
            let idxs: Vec<i32> = (first..first + count).collect();
            state(GL20, |s| record20(vm, s, mode, &idxs));
            None
        }
        "glDrawArraysInstanced" => {
            let (mode, first, count, instances) = (i(0), i(1), i(2).max(0), i(3).max(0));
            let idxs: Vec<i32> = (first..first + count).collect();
            state(GL20, |s| {
                for inst in 0..instances as usize {
                    record20_one(vm, s, mode, &idxs, inst);
                }
            });
            None
        }
        "glDrawElements" => {
            let (mode, count, ty) = (i(0), i(1).max(0), i(2));
            match args.get(3) {
                Some(V::Ref(b)) if *b != 0 => {
                    let idxs: Vec<i32> = (0..count as usize)
                        .map(|k| read_idx(vm, *b, ty, k))
                        .collect();
                    state(GL20, |s| record20(vm, s, mode, &idxs));
                }
                _ => {
                    let off = i(3).max(0) as usize;
                    let idxs: Vec<i32> = state(GL20, |s| {
                        let w = elem_w(ty);
                        match s.vbos.get(&s.vbo_idx) {
                            Some(d) => {
                                // Prefer the order recorded at upload;
                                // small draws defeat the max-index heuristic.
                                let le = s.vbo_le.get(&s.vbo_idx).copied().unwrap_or_else(|| {
                                    detect_idx_le(d, off, w, (count as usize).min(8))
                                });
                                (0..count as usize)
                                    .map(|k| {
                                        let at = off + k * w;
                                        let mut v = 0u64;
                                        for j in 0..w {
                                            let b = if le { at + j } else { at + w - 1 - j };
                                            v |= (d.get(b).copied().unwrap_or(0) as u64) << (8 * j);
                                        }
                                        v as i32
                                    })
                                    .collect()
                            }
                            None => Vec::new(),
                        }
                    });
                    state(GL20, |s| record20(vm, s, mode, &idxs));
                }
            }
            let _ = mode;
            None
        }
        "glDrawElementsInstanced" => {
            let (mode, count, ty, instances) = (i(0), i(1).max(0), i(2), i(4).max(0));
            let idxs: Vec<i32> = match args.get(3) {
                Some(V::Ref(b)) if *b != 0 => (0..count as usize)
                    .map(|k| read_idx(vm, *b, ty, k))
                    .collect(),
                _ => {
                    let off = i(3).max(0) as usize;
                    state(GL20, |s| {
                        let w = elem_w(ty);
                        match s.vbos.get(&s.vbo_idx) {
                            Some(d) => {
                                let le = s.vbo_le.get(&s.vbo_idx).copied().unwrap_or(true);
                                (0..count as usize)
                                    .map(|k| {
                                        let at = off + k * w;
                                        let mut v = 0u64;
                                        for j in 0..w {
                                            let b = if le { at + j } else { at + w - 1 - j };
                                            v |= (d.get(b).copied().unwrap_or(0) as u64) << (8 * j);
                                        }
                                        v as i32
                                    })
                                    .collect()
                            }
                            None => Vec::new(),
                        }
                    })
                }
            };
            state(GL20, |s| {
                for inst in 0..instances as usize {
                    record20_one(vm, s, mode, &idxs, inst);
                }
            });
            None
        }
        "glClear" => {
            if i(0) & 0x4000 != 0 {
                state(GL20, |s| {
                    s.prims.push(Prim {
                        mode: -1,
                        verts: Vec::new(),
                        colors: vec![s.clear],
                        tex: None,
                    });
                });
            }
            None
        }
        "glClearColor" => {
            let a = argb(&[f(0), f(1), f(2), f(3)]);
            state(GL20, |s| s.clear = a);
            None
        }
        "glViewport" => {
            state(GL20, |s| s.vp = (i(0), i(1), i(2), i(3)));
            None
        }
        "glLineWidth" => {
            state(GL20, |s| s.line_w = f(0).max(0.5));
            None
        }
        "glGetError" => Some(V::I32(0)),
        // Apps poll compile/link status and bail on 0 — always report
        // success so they never enter the info-log path. Both the
        // `int[]` and `IntBuffer` overloads land here.
        "glGetShaderiv" | "glGetProgramiv" => {
            if let V::Ref(h) = args.get(2).copied().unwrap_or(V::I32(0)) {
                match vm.heap.get(h) {
                    Some(Obj::Array { .. }) => {
                        let off = i(3).max(0) as usize;
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(h) {
                            if let Some(slot) = data.get_mut(off) {
                                *slot = V::I32(1);
                            }
                        }
                    }
                    Some(Obj::Host {
                        state: HostState::Slot(V::Ref(b)),
                        ..
                    }) if matches!(vm.heap.get(*b), Some(Obj::Array { .. })) => {
                        // Typed view over a byte[] backing — write one
                        // element at the view's position.
                        if crate::hotflags().drawdbg {
                            eprintln!("[gldbg] {name} write status into view h{h}");
                        }
                        let arr = *b;
                        let pos = bbuf_pos(vm, h);
                        let little = bbuf_le(vm, h);
                        let bytes = if little {
                            1i32.to_le_bytes()
                        } else {
                            1i32.to_be_bytes()
                        };
                        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                            for (k, b) in bytes.iter().enumerate() {
                                if let Some(slot) = data.get_mut(pos + k) {
                                    *slot = V::I32(*b as i8 as i32);
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some(arr) = elem_arr(vm, h) {
                            let pos = bbuf_pos(vm, h);
                            if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                                if let Some(slot) = data.get_mut(pos) {
                                    *slot = V::I32(1);
                                }
                            }
                        } else {
                            if crate::hotflags().drawdbg {
                                eprintln!(
                                    "[gldbg] {name} arg h{h} kind={:?}",
                                    vm.heap.get(h).map(std::mem::discriminant)
                                );
                            }
                            // Dex IntBuffer wrappers (Korge's `Lb8`) —
                            // an Instance holding a ByteBuffer field
                            // plus int byte-offset fields. Field names
                            // are obfuscated, so write the status at
                            // every int field's offset — a stray write
                            // lands inside the status buffer anyway.
                            let mut bb = None;
                            let mut offs = Vec::new();
                            if let Some(Obj::Instance { fields, .. }) = vm.heap.get(h) {
                                for v in fields.values() {
                                    match *v {
                                        V::Ref(bh)
                                            if matches!(
                                                vm.heap.get(bh),
                                                Some(Obj::Host {
                                                    state: HostState::Slot(V::Ref(b)),
                                                    ..
                                                }) if matches!(
                                                    vm.heap.get(*b),
                                                    Some(Obj::Array { .. })
                                                )
                                            ) =>
                                        {
                                            bb = Some(bh);
                                        }
                                        V::I32(n) => offs.push(n.max(0) as usize),
                                        _ => {}
                                    }
                                }
                            }
                            if offs.is_empty() {
                                offs.push(0);
                            }
                            if let Some(bh) = bb {
                                let base = bbuf_pos(vm, bh);
                                let little = bbuf_le(vm, bh);
                                let arr = match vm.heap.get(bh) {
                                    Some(Obj::Host {
                                        state: HostState::Slot(V::Ref(b)),
                                        ..
                                    }) => Some(*b),
                                    _ => None,
                                };
                                if let Some(arr) = arr {
                                    let bytes = if little {
                                        1i32.to_le_bytes()
                                    } else {
                                        1i32.to_be_bytes()
                                    };
                                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                                        for off in offs {
                                            for (k, b) in bytes.iter().enumerate() {
                                                if let Some(slot) = data.get_mut(base + off + k) {
                                                    *slot = V::I32(*b as i8 as i32);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            None
        }
        "glActiveTexture" => {
            state(GL20, |s| s.tex_unit = i(0).saturating_sub(0x84C0));
            None
        }
        "glPixelStorei" => {
            // GL_UNPACK_ALIGNMENT
            if i(0) == 0x0CF5 {
                state(GL20, |s| s.unpack_align = i(1).clamp(1, 8));
            }
            None
        }
        "glBindTexture" => {
            let id = i(1);
            state(GL20, |s| {
                s.tex_bound.insert(s.tex_unit, id);
                if id > 0 {
                    s.textures.entry(id).or_insert_with(|| {
                        Arc::new(TexImg {
                            w: 0,
                            h: 0,
                            rgba: Vec::new(),
                        })
                    });
                }
            });
            None
        }
        "glDeleteTextures" => {
            // (n, ids array | IntBuffer, off)
            let n = i(0).max(0) as usize;
            let ids: Vec<i32> = match args.get(1).copied().unwrap_or(V::I32(0)) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .skip(i(2).max(0) as usize)
                        .take(n)
                        .map(|v| i32v(*v))
                        .collect(),
                    _ => (0..n)
                        .map(|k| i32v(elem_at(vm, h, bbuf_pos(vm, h) / 4 + k)))
                        .collect(),
                },
                _ => Vec::new(),
            };
            state(GL20, |s| {
                for id in ids {
                    s.textures.remove(&id);
                    s.tex_bound.retain(|_, v| *v != id);
                }
            });
            None
        }
        "glTexImage2D" => {
            // (target, level, internalformat, w, h, border, format,
            //  type, pixels)
            let (w, h) = (i(3).max(0) as usize, i(4).max(0) as usize);
            let src = args.get(8).copied().unwrap_or(V::I32(0));
            let align = state(GL20, |s| s.unpack_align);
            let rgba = tex_pixels(vm, &src, w, h, i(6), i(7), align);
            if crate::hotflags().gldbg {
                let desc = match &src {
                    V::Ref(h) => match vm.heap.get(*h) {
                        Some(Obj::Host { desc, state, .. }) => {
                            let mut s = format!("{state:?}");
                            s.truncate(60);
                            let inner = if let HostState::Slot(V::Ref(b)) = state {
                                match vm.heap.get(*b) {
                                    Some(Obj::Host {
                                        desc: d2,
                                        state: s2,
                                        ..
                                    }) => {
                                        let mut t = format!("{s2:?}");
                                        t.truncate(60);
                                        format!(" -> Host({d2},{t})")
                                    }
                                    Some(Obj::Instance {
                                        class_idx: c2,
                                        fields,
                                        ..
                                    }) => {
                                        format!(" -> Instance({c2}, nfields={})", fields.len())
                                    }
                                    other => format!(" -> {other:?}"),
                                }
                            } else {
                                String::new()
                            };
                            format!("Host({desc},{s}){inner}")
                        }
                        Some(Obj::Array { elem, data }) => {
                            format!("Array(elem={elem}, len={})", data.len())
                        }
                        Some(Obj::Instance { class_idx, .. }) => {
                            format!("Instance(class_idx={class_idx})")
                        }
                        other => format!("{other:?}"),
                    },
                    other => format!("{other:?}"),
                };
                eprintln!(
                    "[gldbg] glTexImage2D {w}x{h} fmt={} ty={} src={desc} -> {} nonzero bytes",
                    i(6),
                    i(7),
                    rgba.iter().filter(|b| **b != 0).count()
                );
            }
            state(GL20, |s| {
                let id = s.tex_bound.get(&s.tex_unit).copied().unwrap_or(0);
                if id > 0 {
                    s.textures.insert(id, Arc::new(TexImg { w, h, rgba }));
                }
            });
            None
        }
        "glTexSubImage2D" => {
            // (target, level, xoff, yoff, w, h, format, type, pixels)
            let (xo, yo) = (i(2).max(0) as usize, i(3).max(0) as usize);
            let (w, h) = (i(4).max(0) as usize, i(5).max(0) as usize);
            let src = args.get(8).copied().unwrap_or(V::I32(0));
            let align = state(GL20, |s| s.unpack_align);
            let rgba = tex_pixels(vm, &src, w, h, i(6), i(7), align);
            state(GL20, |s| {
                let id = s.tex_bound.get(&s.tex_unit).copied().unwrap_or(0);
                if let Some(t) = s.textures.get_mut(&id).map(Arc::make_mut) {
                    for y in 0..h.min(t.h.saturating_sub(yo)) {
                        for x in 0..w.min(t.w.saturating_sub(xo)) {
                            let d = ((yo + y) * t.w + (xo + x)) * 4;
                            let sp = (y * w + x) * 4;
                            if d + 4 <= t.rgba.len() && sp + 4 <= rgba.len() {
                                t.rgba[d..d + 4].copy_from_slice(&rgba[sp..sp + 4]);
                            }
                        }
                    }
                }
            });
            None
        }
        "glShaderSource" => {
            let src = gstr(vm, args.get(1).unwrap_or(&V::I32(0)));
            state(GL20, |s| {
                s.shader_srcs.insert(i(0), src);
            });
            None
        }
        "glUseProgram" => {
            state(GL20, |s| s.current_program = i(0));
            None
        }
        "glUniform1i" => {
            let (loc, v) = (i(0), f(1));
            state(GL20, |s| put_uniform(s, loc, vec![v]));
            None
        }
        "glUniform1f" | "glUniform2f" | "glUniform3f" | "glUniform4f" | "glUniform2i"
        | "glUniform3i" | "glUniform4i" => {
            let loc = i(0);
            let vals: Vec<f32> = args[1..].iter().map(f32v).collect();
            state(GL20, |s| put_uniform(s, loc, vals));
            None
        }
        "glUniform1fv" | "glUniform2fv" | "glUniform3fv" | "glUniform4fv" => {
            let dim = name.as_bytes()[8] - b'0';
            let (loc, n) = (i(0), (i(1) * dim as i32).max(0) as usize);
            let vals = farr(
                vm,
                args.get(2).unwrap_or(&V::I32(0)),
                args.get(3).unwrap_or(&V::I32(0)),
                n,
            );
            state(GL20, |s| put_uniform(s, loc, vals));
            None
        }
        "glGetShaderInfoLog" | "glGetProgramInfoLog" => Some(V::Ref(vm.intern_str(""))),
        "glGetIntegerv" => {
            if let V::Ref(h) = args.get(1).copied().unwrap_or(V::I32(0)) {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(h) {
                    for e in data.iter_mut() {
                        *e = V::I32(0);
                    }
                }
            }
            None
        }
        // Shader source/compile/link, blending, depth — harmless no-ops
        // for a recorded-pipeline renderer.
        _ => None,
    }))
}

/// `android.opengl.Matrix` — column-major 4x4 helpers.
/// `Some(None)` = handled void; `None` = let dex run the real method.
fn matrix_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    if crate::hotflags().drawdbg {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 30 {
            eprintln!("[gldbg] matrix {name} args={args:?}");
        }
    }
    match name {
        "setIdentityM" => {
            farr_write(vm, args.first()?, args.get(1)?, &ident());
        }
        "orthoM" => {
            let (l, r, b, t, n, fa) = (
                f32v(args.get(2)?),
                f32v(args.get(3)?),
                f32v(args.get(4)?),
                f32v(args.get(5)?),
                f32v(args.get(6)?),
                f32v(args.get(7)?),
            );
            farr_write(
                vm,
                args.first()?,
                args.get(1)?,
                &[
                    2.0 / (r - l),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    2.0 / (t - b),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    -2.0 / (fa - n),
                    0.0,
                    -(r + l) / (r - l),
                    -(t + b) / (t - b),
                    -(fa + n) / (fa - n),
                    1.0,
                ],
            );
        }
        "frustumM" => {
            let (l, r, b, t, n, fa) = (
                f32v(args.get(2)?),
                f32v(args.get(3)?),
                f32v(args.get(4)?),
                f32v(args.get(5)?),
                f32v(args.get(6)?),
                f32v(args.get(7)?),
            );
            let mut m = [0.0f32; 16];
            m[0] = 2.0 * n / (r - l);
            m[5] = 2.0 * n / (t - b);
            m[8] = (r + l) / (r - l);
            m[9] = (t + b) / (t - b);
            m[10] = -(fa + n) / (fa - n);
            m[11] = -1.0;
            m[14] = -2.0 * fa * n / (fa - n);
            farr_write(vm, args.first()?, args.get(1)?, &m);
        }
        "perspectiveM" => {
            let (fovy, aspect, near, far) = (
                f32v(args.get(2)?),
                f32v(args.get(3)?),
                f32v(args.get(4)?),
                f32v(args.get(5)?),
            );
            let f = 1.0 / (fovy.to_radians() / 2.0).tan();
            let mut m = [0.0f32; 16];
            m[0] = f / aspect;
            m[5] = f;
            m[10] = (far + near) / (near - far);
            m[11] = -1.0;
            m[14] = 2.0 * far * near / (near - far);
            farr_write(vm, args.first()?, args.get(1)?, &m);
        }
        "setLookAtM" => {
            let (ex, ey, ez) = (f32v(args.get(2)?), f32v(args.get(3)?), f32v(args.get(4)?));
            let (cx, cy, cz) = (f32v(args.get(5)?), f32v(args.get(6)?), f32v(args.get(7)?));
            let (ux, uy, uz) = (f32v(args.get(8)?), f32v(args.get(9)?), f32v(args.get(10)?));
            let mut f = [cx - ex, cy - ey, cz - ez];
            let fl = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
            if fl > 0.0 {
                f = [f[0] / fl, f[1] / fl, f[2] / fl];
            }
            // s = f × up
            let mut s = [
                f[1] * uz - f[2] * uy,
                f[2] * ux - f[0] * uz,
                f[0] * uy - f[1] * ux,
            ];
            let sl = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
            if sl > 0.0 {
                s = [s[0] / sl, s[1] / sl, s[2] / sl];
            }
            // u = s × f
            let u = [
                s[1] * f[2] - s[2] * f[1],
                s[2] * f[0] - s[0] * f[2],
                s[0] * f[1] - s[1] * f[0],
            ];
            let m = [
                s[0],
                u[0],
                -f[0],
                0.0,
                s[1],
                u[1],
                -f[1],
                0.0,
                s[2],
                u[2],
                -f[2],
                0.0,
                -(s[0] * ex + s[1] * ey + s[2] * ez),
                -(u[0] * ex + u[1] * ey + u[2] * ez),
                f[0] * ex + f[1] * ey + f[2] * ez,
                1.0,
            ];
            farr_write(vm, args.first()?, args.get(1)?, &m);
        }
        "setRotateM" | "rotateM" => {
            let (deg, x, y, z) = (
                f32v(args.get(2)?),
                f32v(args.get(3)?),
                f32v(args.get(4)?),
                f32v(args.get(5)?),
            );
            let mut m = ident();
            if x != 0.0 || y != 0.0 || z != 0.0 {
                let len = (x * x + y * y + z * z).sqrt();
                let (x, y, z) = (x / len, y / len, z / len);
                let (c, s) = (deg.to_radians().cos(), deg.to_radians().sin());
                let nc = 1.0 - c;
                m[0] = x * x * nc + c;
                m[4] = x * y * nc - z * s;
                m[8] = x * z * nc + y * s;
                m[1] = y * x * nc + z * s;
                m[5] = y * y * nc + c;
                m[9] = y * z * nc - x * s;
                m[2] = x * z * nc - y * s;
                m[6] = y * z * nc + x * s;
                m[10] = z * z * nc + c;
            }
            if name == "rotateM" {
                let base = mat16(vm, args.first()?, args.get(1)?);
                m = mul(&base, &m);
            }
            farr_write(vm, args.first()?, args.get(1)?, &m);
        }
        "setRotateEulerM" => {
            // Exact AOSP Euler ZYX composition (angles in degrees):
            // the documented constant matrix, column-major like the rest
            // of android.opengl.Matrix.
            let (x, y, z) = (
                f32v(args.get(2)?).to_radians(),
                f32v(args.get(3)?).to_radians(),
                f32v(args.get(4)?).to_radians(),
            );
            let (cx, sx) = (x.cos(), x.sin());
            let (cy, sy) = (y.cos(), y.sin());
            let (cz, sz) = (z.cos(), z.sin());
            let (cxsy, sxsy) = (cx * sy, sx * sy);
            let mut m = ident();
            m[0] = cy * cz;
            m[1] = -cy * sz;
            m[2] = sy;
            m[4] = cxsy * cz + cx * sz;
            m[5] = -cxsy * sz + cx * cz;
            m[6] = -sx * cy;
            m[8] = -sxsy * cz + sx * sz;
            m[9] = sxsy * sz + sx * cz;
            m[10] = cx * cy;
            farr_write(vm, args.first()?, args.get(1)?, &m);
        }
        "multiplyMM" => {
            let a = mat16(vm, args.get(2)?, args.get(3)?);
            let b = mat16(vm, args.get(4)?, args.get(5)?);
            farr_write(vm, args.first()?, args.get(1)?, &mul(&a, &b));
        }
        "multiplyMV" => {
            let m = mat16(vm, args.get(2)?, args.get(3)?);
            let vin = farr(vm, args.get(4)?, args.get(5)?, 4);
            farr_write(
                vm,
                args.first()?,
                args.get(1)?,
                &apply(&m, [vin[0], vin[1], vin[2], vin[3]]),
            );
        }
        "transposeM" => {
            let m = mat16(vm, args.get(2)?, args.get(3)?);
            let mut t = [0.0f32; 16];
            for i in 0..4 {
                for j in 0..4 {
                    // Column-major storage: transposing swaps the
                    // (row, col) index arithmetic exactly as AOSP does.
                    t[i + j * 4] = m[j + i * 4];
                }
            }
            farr_write(vm, args.first()?, args.get(1)?, &t);
        }
        "invertM" => {
            let m = mat16(vm, args.get(2)?, args.get(3)?);
            // AOSP Matrix.invertM — cofactor expansion over the first
            // column, in column-major order; returns false when the
            // determinant is zero (singular) instead of writing garbage.
            let src = |r: usize, c: usize| m[r + c * 4];
            let sub = |r0: usize, c0: usize| -> [[f32; 3]; 3] {
                let mut out = [[0.0f32; 3]; 3];
                let mut ri = 0;
                for r in 0..4 {
                    if r == r0 { continue; }
                    let mut ci = 0;
                    for c in 0..4 {
                        if c == c0 { continue; }
                        out[ri][ci] = src(r, c);
                        ci += 1;
                    }
                    ri += 1;
                }
                out
            };
            let det3 = |m3: [[f32; 3]; 3]| -> f32 {
                m3[0][0] * (m3[1][1] * m3[2][2] - m3[1][2] * m3[2][1])
                    - m3[0][1] * (m3[1][0] * m3[2][2] - m3[1][2] * m3[2][0])
                    + m3[0][2] * (m3[1][0] * m3[2][1] - m3[1][1] * m3[2][0])
            };
            let mut cof = [[0.0f32; 4]; 4];
            for (r, row) in cof.iter_mut().enumerate() {
                for (c, cell) in row.iter_mut().enumerate() {
                    let sign = if (r + c) % 2 == 0 { 1.0 } else { -1.0 };
                    *cell = sign * det3(sub(r, c));
                }
            }
            let det = (0..4).fold(0.0f32, |acc, r| acc + src(r, 0) * cof[r][0]);
            if det.abs() < 1e-12 {
                return Some(Some(V::I32(0)));
            }
            let inv_det = 1.0 / det;
            // inverse = adjugate / det; adjugate is the transpose of the
            // cofactor matrix — write directly in column-major order.
            let mut out = [0.0f32; 16];
            for r in 0..4 {
                for c in 0..4 {
                    out[r + c * 4] = cof[c][r] * inv_det;
                }
            }
            farr_write(vm, args.first()?, args.get(1)?, &out);
            return Some(Some(V::I32(1)));
        }
        "translateM" | "scaleM" => {
            let m = mat16(vm, args.first()?, args.get(1)?);
            let (x, y, z) = (f32v(args.get(2)?), f32v(args.get(3)?), f32v(args.get(4)?));
            let t = if name == "translateM" {
                [
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0,
                ]
            } else {
                [
                    x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0,
                ]
            };
            farr_write(vm, args.first()?, args.get(1)?, &mul(&m, &t));
        }
        _ => return None,
    }
    Some(None)
}

/// Read a guest `float[]` into a column-major 4x4.
fn mat16(vm: &Vm, v: &V, off: &V) -> [f32; 16] {
    let v = farr(vm, v, off, 16);
    let mut m = [0.0; 16];
    m.copy_from_slice(&v);
    m
}

/// Write `m` into a guest `float[]` at `off`.
fn farr_write(vm: &mut Vm, v: &V, off: &V, m: &[f32]) {
    if let V::Ref(h) = v {
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(*h) {
            let o = i32v(*off).max(0) as usize;
            for (k, e) in m.iter().enumerate() {
                if let Some(slot) = data.get_mut(o + k) {
                    *slot = V::F32(*e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{V, Vm};
    /// GL matrix pin (cont.7342): column-major multiply correctness —
    /// a transposed mul silently mirrors every rendered frame.
    /// identity is neutral, and a translation matrix must move points
    /// by its offset.
    #[test]
    fn matrix_mul_identity_and_translation() {
        use super::{apply, ident, mul};
        let id = ident();
        // translation by (2,3,4) in column-major: offsets in column 3
        let mut t = ident();
        t[12] = 2.0;
        t[13] = 3.0;
        t[14] = 4.0;
        assert_eq!(mul(&id, &t), t, "identity is neutral");
        assert_eq!(mul(&t, &id), t, "identity neutral both orders");
        let got = apply(&t, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(got, [3.0, 4.0, 5.0, 1.0], "translation moves points");
        // translation composition: t1*t2 offsets add
        let mut t2 = ident();
        t2[12] = 10.0;
        let comp = mul(&t, &t2);
        let got2 = apply(&comp, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(got2[0], 12.0, "composed translations add");
    }

    /// argb conversion pin: channel ordering (alpha high), clamping,
    /// and rounding — color channels swapped here tint every draw.
    #[test]
    fn argb_packs_channels_correctly() {
        use super::argb;
        assert_eq!(argb(&[1.0, 0.0, 0.0, 1.0]), 0xFFFF0000, "red");
        assert_eq!(argb(&[0.0, 1.0, 0.0, 1.0]), 0xFF00FF00, "green");
        assert_eq!(argb(&[0.0, 0.0, 1.0, 0.0]), 0x000000FF, "blue zero alpha");
        assert_eq!(argb(&[2.0, -1.0, 0.5, 1.0]), 0xFFFF0080, "clamped + rounded");
    }


    /// Matrix oracle pins (cont.7364) through the real matrix_call
    /// dispatch: orthoM center-mapping, rotateM z-rotation, multiplyMM
    /// composition — libGDX/game rendering depends on exact
    /// column-major conventions here.
    fn mvmem() -> Vm {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn fmats(vm: &mut Vm) -> (u32, u32, u32) {
        let mk = |vm: &mut Vm| {
            vm.heap.alloc(crate::value::Obj::Array {
                elem: "F".to_string(),
                data: vec![V::F32(0.0); 16],
            })
        };
        (mk(vm), mk(vm), mk(vm))
    }

    fn mread(vm: &Vm, h: u32) -> [f32; 16] {
        match vm.heap.get(h) {
            Some(crate::value::Obj::Array { data, .. }) => {
                let mut out = [0.0f32; 16];
                for (i, v) in data.iter().take(16).enumerate() {
                    out[i] = super::f32v(v);
                }
                out
            }
            other => panic!("not array: {other:?}"),
        }
    }

    #[test]
    fn orthom_maps_center_to_origin() {
        let mut vm = mvmem();
        let (m, _, _) = fmats(&mut vm);
        // orthoM(m, 0, 0,2, 0,2, 0,2) — center of the volume is
        // (1, 1, -1) in eye space (GL looks down -z) and must map to
        // the clip-space origin.
        super::matrix_call(
            &mut vm,
            "orthoM",
            &[
                V::Ref(m),
                V::I32(0),
                V::F32(0.0),
                V::F32(2.0),
                V::F32(0.0),
                V::F32(2.0),
                V::F32(0.0),
                V::F32(2.0),
            ],
        );
        let mm = mread(&vm, m);
        // column-major apply: clip = M * v
        let v = [1.0f32, 1.0, -1.0, 1.0];
        let mut c = [0.0f32; 4];
        for row in 0..4 {
            c[row] = mm[row] * v[0] + mm[4 + row] * v[1] + mm[8 + row] * v[2] + mm[12 + row] * v[3];
        }
        assert!(c[0].abs() < 1e-6 && c[1].abs() < 1e-6 && c[2].abs() < 1e-6, "center -> origin: {c:?}");
        assert!((c[3] - 1.0).abs() < 1e-6, "w preserved: {c:?}");
    }

    #[test]
    fn setrotatem_z90_rotates_x_to_y() {
        let mut vm = mvmem();
        let (m, _, _) = fmats(&mut vm);
        // setRotateM(m, 0, 90deg, 0,0,1) — rotating (1,0,0) about z
        // by 90 degrees counterclockwise yields (0,1,0).
        super::matrix_call(
            &mut vm,
            "setRotateM",
            &[V::Ref(m), V::I32(0), V::F32(90.0), V::F32(0.0), V::F32(0.0), V::F32(1.0)],
        );
        let mm = mread(&vm, m);
        let v = [1.0f32, 0.0, 0.0, 1.0];
        let mut c = [0.0f32; 4];
        for row in 0..4 {
            c[row] = mm[row] * v[0] + mm[4 + row] * v[1] + mm[8 + row] * v[2] + mm[12 + row] * v[3];
        }
        assert!(c[0].abs() < 1e-5, "x vanishes: {c:?}");
        assert!((c[1] - 1.0).abs() < 1e-5, "y becomes 1: {c:?}");
        assert!(c[2].abs() < 1e-5, "z stays 0: {c:?}");
    }

    #[test]
    fn multiplymm_composes_translations() {
        let mut vm = mvmem();
        let (a, b, r) = fmats(&mut vm);
        // identity both, then translateM(a, x+2) and translateM(b, x+3)
        super::matrix_call(&mut vm, "setIdentityM", &[V::Ref(a), V::I32(0)]);
        super::matrix_call(&mut vm, "setIdentityM", &[V::Ref(b), V::I32(0)]);
        // translateM(m, offset, x, y, z) post-multiplies the translation
        super::matrix_call(&mut vm, "translateM", &[V::Ref(a), V::I32(0), V::F32(2.0), V::F32(0.0), V::F32(0.0)]);
        super::matrix_call(&mut vm, "translateM", &[V::Ref(b), V::I32(0), V::F32(3.0), V::F32(0.0), V::F32(0.0)]);
        // r = a * b — offsets add to x+5 at column 3
        super::matrix_call(&mut vm, "multiplyMM", &[V::Ref(r), V::I32(0), V::Ref(a), V::I32(0), V::Ref(b), V::I32(0)]);
        let mm = mread(&vm, r);
        assert!((mm[12] - 5.0).abs() < 1e-5, "composed x-offset 5: {}", mm[12]);
        assert!((mm[0] - 1.0).abs() < 1e-6 && (mm[5] - 1.0).abs() < 1e-6, "unit axes");
    }


    #[test]
    fn invertm_roundtrip_yields_identity() {
        // invertM pin (cont.7365): invert(M) * M = identity for an
        // ortho matrix — a transposed or wrongly-adjointed inverse
        // breaks every unprojection (touch-picking in games).
        let mut vm = mvmem();
        let (m, inv, r) = fmats(&mut vm);
        super::matrix_call(
            &mut vm,
            "orthoM",
            &[
                V::Ref(m),
                V::I32(0),
                V::F32(-2.0),
                V::F32(4.0),
                V::F32(-1.0),
                V::F32(3.0),
                V::F32(0.5),
                V::F32(8.0),
            ],
        );
        let handled = super::matrix_call(&mut vm, "invertM", &[V::Ref(inv), V::I32(0), V::Ref(m), V::I32(0)]);
        assert!(handled.is_some(), "invertM handled");
        super::matrix_call(
            &mut vm,
            "multiplyMM",
            &[V::Ref(r), V::I32(0), V::Ref(inv), V::I32(0), V::Ref(m), V::I32(0)],
        );
        let mm = mread(&vm, r);
        let id = super::ident();
        for i in 0..16 {
            assert!((mm[i] - id[i]).abs() < 1e-4, "invert(M)*M[{i}] = {} want {}", mm[i], id[i]);
        }
    }

    #[test]
    fn perspectivem_shape_and_transposm() {
        // perspectiveM pin: f/aspect at [0], f at [5], -1 at [11]
        // (projective w) — and transposeM swaps indices exactly.
        let mut vm = mvmem();
        let (m, _, _) = fmats(&mut vm);
        super::matrix_call(
            &mut vm,
            "perspectiveM",
            &[V::Ref(m), V::I32(0), V::F32(90.0), V::F32(2.0), V::F32(1.0), V::F32(10.0)],
        );
        let mm = mread(&vm, m);
        let f = 1.0f32 / (45.0f32.to_radians()).tan();
        assert!((mm[0] - f / 2.0).abs() < 1e-5, "f/aspect: {}", mm[0]);
        assert!((mm[5] - f).abs() < 1e-5, "f: {}", mm[5]);
        assert!((mm[11] + 1.0).abs() < 1e-6, "-1 w-projection: {}", mm[11]);
        assert_eq!(mm[1], 0.0, "shear-free");
        // transposeM of a matrix with distinct entries swaps exactly
        let (a, tr, _) = fmats(&mut vm);
        if let Some(crate::value::Obj::Array { data, .. }) = vm.heap.get_mut(a) {
            for (i, v) in data.iter_mut().take(16).enumerate() {
                *v = V::F32(i as f32);
            }
        }
        super::matrix_call(&mut vm, "transposeM", &[V::Ref(tr), V::I32(0), V::Ref(a), V::I32(0)]);
        let tm = mread(&vm, tr);
        assert!((tm[1] - 4.0).abs() < 1e-6, "t[1] = m[4]: {}", tm[1]);
        assert!((tm[4] - 1.0).abs() < 1e-6, "t[4] = m[1]: {}", tm[4]);
        assert!((tm[15] - 15.0).abs() < 1e-6, "diagonal fixed");
    }

    #[test]
    fn setlookat_identity_view_at_origin() {
        // setLookAtM pin: eye at origin looking down -z with up +y
        // must yield the IDENTITY view matrix — the canonical camera.
        let mut vm = mvmem();
        let (m, _, _) = fmats(&mut vm);
        super::matrix_call(
            &mut vm,
            "setLookAtM",
            &[
                V::Ref(m),
                V::I32(0),
                V::F32(0.0), V::F32(0.0), V::F32(0.0), // eye
                V::F32(0.0), V::F32(0.0), V::F32(-1.0), // center
                V::F32(0.0), V::F32(1.0), V::F32(0.0), // up
            ],
        );
        let mm = mread(&vm, m);
        let id = super::ident();
        for i in 0..16 {
            assert!((mm[i] - id[i]).abs() < 1e-5, "lookat origin -z = identity [{i}]: {} vs {}", mm[i], id[i]);
        }
    }
}
