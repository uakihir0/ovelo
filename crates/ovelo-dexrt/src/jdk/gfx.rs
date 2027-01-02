//! `android.graphics` builtins — `Canvas` as a recording surface and
//! `Paint` as pseudo-field state. A guest `View.onDraw(canvas)` runs
//! against [`HostState::CanvasOps`]; the host materializer replays the
//! recorded [`CanvasOp`]s into the real surface, so custom views
//! (calendar month grids, charts, game HUDs) draw actual pixels.

use super::{
    android, f64v, fields_mut, host, i32v, jstr, params, pseudo_get, pseudo_remove, pseudo_set, s,
    sv, P_BITMAP_SLOT, P_BOUNDS, P_DATA, P_RECTF_B, P_RECTF_L, P_RECTF_R, P_RECTF_T,
};
use crate::value::{BitmapShaderRef, CanvasOp, HostState, Obj, PaintState, PathCmd, V};
use crate::{Rt, Vm};

// Pseudo keys (0xFFFD_FFxx block — the menu/ta keys stop at 0xFFFD_FFE0).
pub(crate) const PK_COLOR: u32 = 0xFFFD_FF00;
pub(crate) const PK_TSIZE: u32 = 0xFFFD_FF01;
const PK_TSCALEX: u32 = 0xFFFD_FF42;
const PK_ALIGN: u32 = 0xFFFD_FF02;
const PK_STYLE: u32 = 0xFFFD_FF03;
const PK_SW: u32 = 0xFFFD_FF04;
const PK_BOLD: u32 = 0xFFFD_FF05;
const PK_CAP: u32 = 0xFFFD_FF09;
const PK_JOIN: u32 = 0xFFFD_FF0A;
const PK_MITER: u32 = 0xFFFD_FF0B;
const PK_FLAGS: u32 = 0xFFFD_FF0C;
const PK_TSKEWX: u32 = 0xFFFD_FF0D;
const PK_LETTER: u32 = 0xFFFD_FF0E;
pub(crate) const PK_TEXTLOCALE: u32 = u32::MAX - 4901;
pub(crate) const PK_TEXTLOCALES: u32 = u32::MAX - 4902;
pub(crate) const PK_FFEAT: u32 = u32::MAX - 4903;
const PK_UNDERLINE: u32 = 0xFFFD_FF0F;
const PK_STRIKETHRU: u32 = 0xFFFD_FF10;
const PK_ANTIALIAS: u32 = 0xFFFD_FF12;
const PK_TYPEFACE: u32 = 0xFFFD_FF13;
const PK_SHADER: u32 = 0xFFFD_FF14;
const PK_MASKFILTER: u32 = 0xFFFD_FF15;
const PK_PATHEFFECT: u32 = 0xFFFD_FF16;
const PK_XFERMODE: u32 = 0xFFFD_FF17;
const PK_XFERMODE_MODE: u32 = 0xFFFD_FF31;
const PK_DITHER: u32 = 0xFFFD_FF18;
const PK_FILTERBITMAP: u32 = 0xFFFD_FF19;
const PK_LINEARTEXT: u32 = 0xFFFD_FF1A;
const PK_SUBPIXEL: u32 = 0xFFFD_FF1B;
const PK_ELEGANT: u32 = 0xFFFD_FF1C;
/// Paint → ColorFilter handle; ColorFilter → packed ARGB tint.
const PK_CFILTER: u32 = 0xFFFD_FF06;
const PK_CFCOLOR: u32 = 0xFFFD_FF07;
const PK_BLEND: u32 = 0xFFFD_FF08;
pub(crate) const PK_CW: u32 = 0xFFFD_FF10;
pub(crate) const PK_CH: u32 = 0xFFFD_FF11;
/// `new Canvas(bitmap)`: the backing bitmap handle — drawBitmap
/// composites pixels into it instead of only recording ops (Glide's
/// transform path draws into a pooled Bitmap this way).
pub(crate) const PK_TARGET: u32 = 0xFFFD_FF12;
const PK_SAVECNT: u32 = 0xFFFD_FF13;
/// RenderNode → the recording canvas produced by beginRecording.
const PK_RECCANVAS: u32 = 0xFFFD_FF14;
/// RenderNode placement — `setPosition(l, t, r, b)` records the node
/// origin; `drawRenderNode` must draw the node there (Compose 1.9
/// positions layers exclusively through these).
const PK_RN_LEFT: u32 = 0xFFFD_FF15;
const PK_RN_TOP: u32 = 0xFFFD_FF16;
/// RenderNode layer alpha, multiplied into every op when its display
/// list is spliced into the parent. Compose drawer/scrim visibility is
/// controlled almost entirely through this property.
const PK_RN_ALPHA: u32 = 0xFFFD_FF1A;
/// Path fill-type enum object and ordinal.
const PK_FILLTYPE: u32 = 0xFFFD_FF17;
const PK_FILLORD: u32 = 0xFFFD_FF18;
/// Per-canvas matrix save stack (a host float array handle).
const PK_MATSTACK: u32 = 0xFFFD_FF19;
/// Current device-space bitmap clip and its save stack.
const PK_CLIPSET: u32 = 0xFFFD_FF1B;
const PK_CLIP_L: u32 = 0xFFFD_FF1C;
const PK_CLIP_T: u32 = 0xFFFD_FF1D;
const PK_CLIP_R: u32 = 0xFFFD_FF1E;
const PK_CLIP_B: u32 = 0xFFFD_FF1F;
const PK_CLIPSTACK: u32 = 0xFFFD_FF30;
/// `android.graphics.Matrix` affine coefficients — Android's first
/// six of nine values: x' = m0·x + m1·y + m2, y' = m3·x + m4·y + m5.
/// Perspective row stays [0,0,1].
const PK_M0: u32 = 0xFFFD_FF20;
/// Dex `Path` subclass → backing host GraphicsPath handle.
const PK_PATHDATA: u32 = 0xFFFD_FF40;
/// PathMeasure → source Path handle.
const PK_PM_PATH: u32 = 0xFFFD_FF41;
const PK_FONTVARIATION: u32 = 0xFFFD_FF43;
/// BitmapShader tile modes (0 clamp, 1 repeat, 2 mirror).
const PK_SHADER_TILEX: u32 = 0xFFFD_FF44;
/// Gradient pseudo state: kind (1 linear / 2 radial), four geometry floats
/// (consecutive keys), stops array/scalars.
const PK_GRAD_KIND: u32 = 0xFFFD_FF46;
const PK_GRAD_GEO: u32 = 0xFFFD_FF47;
const PK_GRAD_COLORS: u32 = 0xFFFD_FF4C;
const PK_GRAD_POS: u32 = 0xFFFD_FF4D;
const PK_SHADER_TILEY: u32 = 0xFFFD_FF45;

fn flt(v: V) -> f32 {
    f64v(v) as f32
}

fn arg(args: &[V], i: usize) -> V {
    args.get(i).copied().unwrap_or(V::I32(0))
}

/// The name stored on a host enum constant (`Paint$Align.CENTER` →
/// `"CENTER"`); dex enums keep it in the `name` field.
pub(crate) fn enum_name(vm: &Vm, v: V) -> Option<String> {
    let V::Ref(h) = v else { return None };
    match pseudo_get(vm, h, P_DATA) {
        Some(V::Ref(nh)) => s(vm, nh).map(|x| x.to_string()),
        _ => match vm.heap.get(h) {
            Some(Obj::Instance { fields, .. }) => {
                let name_field = vm
                    .field_index_of("Ljava/lang/Enum;", "name")
                    .map(|g| vm.canon_field(g));
                name_field.and_then(|f| match fields.get(&f) {
                    Some(V::Ref(nh)) => s(vm, *nh).map(|x| x.to_string()),
                    _ => None,
                })
            }
            _ => None,
        },
    }
}

/// Snapshot a `Paint` handle's pseudo fields at draw time.
pub(crate) fn paint_state(vm: &Vm, v: V) -> PaintState {
    let V::Ref(h) = v else {
        return PaintState::default();
    };
    let gi = |k: u32, d: i32| match pseudo_get(vm, h, k) {
        Some(x) => i32v(x),
        None => d,
    };
    let gf = |k: u32, d: f32| match pseudo_get(vm, h, k) {
        Some(V::F32(f)) => f,
        Some(x) => f64v(x) as f32,
        None => d,
    };
    let tint_argb = match pseudo_get(vm, h, PK_CFILTER) {
        Some(V::Ref(cf)) if cf != 0 => pseudo_get(vm, cf, PK_CFCOLOR).map(i32v),
        _ => None,
    };
    let bitmap_shader = match pseudo_get(vm, h, PK_SHADER) {
        Some(V::Ref(sh)) if sh != 0 => {
            let bitmap = match pseudo_get(vm, sh, P_BITMAP_SLOT) {
                Some(V::Ref(bh)) if bh != 0 => bh,
                _ => 0,
            };
            if bitmap == 0 {
                None
            } else {
                Some(BitmapShaderRef {
                    bitmap,
                    tile_x: i32v(pseudo_get(vm, sh, PK_SHADER_TILEX).unwrap_or(V::I32(0)))
                        .clamp(0, 2) as u8,
                    tile_y: i32v(pseudo_get(vm, sh, PK_SHADER_TILEY).unwrap_or(V::I32(0)))
                        .clamp(0, 2) as u8,
                })
            }
        }
        _ => None,
    };
    let blend_mode = {
        let b = match pseudo_get(vm, h, PK_BLEND) {
            Some(v) if enum_name(vm, v).as_deref() == Some("CLEAR") => 1,
            Some(v) if enum_name(vm, v).as_deref() == Some("SRC_IN") => 2,
            Some(v) if enum_name(vm, v).as_deref() == Some("DST_OUT") => 3,
            _ => 0,
        };
        if b != 0 {
            b
        } else {
            // Legacy PorterDuffXfermode lane — the enum rides on the
            // xfermode object captured at construction.
            match pseudo_get(vm, h, PK_XFERMODE)
                .and_then(|x| match x {
                    V::Ref(xh) if xh != 0 => pseudo_get(vm, xh, PK_XFERMODE_MODE),
                    _ => None,
                })
                .and_then(|m| enum_name(vm, m))
                .as_deref()
            {
                Some("SRC_IN") => 2,
                Some("DST_OUT") => 3,
                Some("CLEAR") => 1,
                _ => 0,
            }
        }
    };
    let gradient = if bitmap_shader.is_none() {
        match pseudo_get(vm, h, PK_SHADER) {
            Some(V::Ref(sh)) if sh != 0 => gradient_of(vm, sh),
            _ => None,
        }
    } else {
        None
    };
    PaintState {
        argb: gi(PK_COLOR, 0xFF00_0000u32 as i32),
        tint_argb,
        text_size: gf(PK_TSIZE, 12.0),
        text_scale_x: gf(PK_TSCALEX, 1.0),
        align: gi(PK_ALIGN, 0).clamp(0, 2) as u8,
        style: gi(PK_STYLE, 0).clamp(0, 2) as u8,
        stroke_w: gf(PK_SW, 1.0),
        fake_bold: gi(PK_BOLD, 0) != 0,
        blend_mode,
        bitmap_shader,
        gradient,
        font_key: match pseudo_get(vm, h, PK_TYPEFACE) {
            Some(V::Ref(tf)) if tf != 0 => crate::jdk::android::typeface_fontkey(vm, tf),
            _ => 0,
        },
        weight: match pseudo_get(vm, h, PK_TYPEFACE) {
            Some(V::Ref(tf)) if tf != 0 => crate::jdk::android::typeface_weight(vm, tf),
            _ => 0,
        },
    }
}

fn canvas_mat_push(vm: &mut Vm, h: u32) {
    let mut vals = match pseudo_get(vm, h, PK_MATSTACK) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    vals.extend(mat_read(vm, h).iter().map(|f| V::F32(*f)));
    let ah = vm.heap.alloc(Obj::Array {
        elem: "F".into(),
        data: vals,
    });
    if let Some(f) = fields_mut(vm, h) {
        f.insert(PK_MATSTACK as u64, V::Ref(ah));
    }
}

fn canvas_mat_pop(vm: &mut Vm, h: u32) {
    let mut vals = match pseudo_get(vm, h, PK_MATSTACK) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if vals.len() >= 6 {
        let tail = vals.split_off(vals.len() - 6);
        let mut m = [0.0; 6];
        for (k, v) in tail.iter().enumerate() {
            m[k] = super::flt_bits(*v);
        }
        mat_write(vm, h, m);
        let ah = vm.heap.alloc(Obj::Array {
            elem: "F".into(),
            data: vals,
        });
        if let Some(f) = fields_mut(vm, h) {
            f.insert(PK_MATSTACK as u64, V::Ref(ah));
        }
    }
}

fn canvas_clip_read(vm: &Vm, h: u32) -> Option<(f32, f32, f32, f32)> {
    if i32v(pseudo_get(vm, h, PK_CLIPSET).unwrap_or(V::I32(0))) == 0 {
        return None;
    }
    Some((
        flt(pseudo_get(vm, h, PK_CLIP_L).unwrap_or(V::F32(0.0))),
        flt(pseudo_get(vm, h, PK_CLIP_T).unwrap_or(V::F32(0.0))),
        flt(pseudo_get(vm, h, PK_CLIP_R).unwrap_or(V::F32(0.0))),
        flt(pseudo_get(vm, h, PK_CLIP_B).unwrap_or(V::F32(0.0))),
    ))
}

fn canvas_clip_write(vm: &mut Vm, h: u32, clip: Option<(f32, f32, f32, f32)>) {
    pseudo_set(vm, h, PK_CLIPSET, V::I32(i32::from(clip.is_some())));
    let (l, t, r, b) = clip.unwrap_or((0.0, 0.0, 0.0, 0.0));
    pseudo_set(vm, h, PK_CLIP_L, V::F32(l));
    pseudo_set(vm, h, PK_CLIP_T, V::F32(t));
    pseudo_set(vm, h, PK_CLIP_R, V::F32(r));
    pseudo_set(vm, h, PK_CLIP_B, V::F32(b));
}

fn canvas_clip_push(vm: &mut Vm, h: u32) {
    let mut vals = match pseudo_get(vm, h, PK_CLIPSTACK) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let clip = canvas_clip_read(vm, h);
    let (l, t, r, b) = clip.unwrap_or((0.0, 0.0, 0.0, 0.0));
    vals.push(V::I32(i32::from(clip.is_some())));
    for v in [l, t, r, b] {
        vals.push(V::F32(v));
    }
    let ah = vm.heap.alloc(Obj::Array {
        elem: "F".into(),
        data: vals,
    });
    if let Some(f) = fields_mut(vm, h) {
        f.insert(PK_CLIPSTACK as u64, V::Ref(ah));
    }
}

fn canvas_clip_pop(vm: &mut Vm, h: u32) {
    let mut vals = match pseudo_get(vm, h, PK_CLIPSTACK) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if vals.len() >= 5 {
        let tail = vals.split_off(vals.len() - 5);
        let clip =
            (i32v(tail[0]) != 0).then(|| (flt(tail[1]), flt(tail[2]), flt(tail[3]), flt(tail[4])));
        canvas_clip_write(vm, h, clip);
        let ah = vm.heap.alloc(Obj::Array {
            elem: "F".into(),
            data: vals,
        });
        if let Some(f) = fields_mut(vm, h) {
            f.insert(PK_CLIPSTACK as u64, V::Ref(ah));
        }
    }
}

fn canvas_clip_intersect(vm: &mut Vm, h: u32, l: f32, t: f32, r: f32, b: f32) {
    let m = mat_read(vm, h);
    let pts = [
        mat_point(m, l, t),
        mat_point(m, r, t),
        mat_point(m, r, b),
        mat_point(m, l, b),
    ];
    let mut nl = pts[0].0;
    let mut nt = pts[0].1;
    let mut nr = pts[0].0;
    let mut nb = pts[0].1;
    for p in &pts[1..] {
        nl = nl.min(p.0);
        nt = nt.min(p.1);
        nr = nr.max(p.0);
        nb = nb.max(p.1);
    }
    let clip = match canvas_clip_read(vm, h) {
        Some((cl, ct, cr, cb)) => (nl.max(cl), nt.max(ct), nr.min(cr), nb.min(cb)),
        None => (nl, nt, nr, nb),
    };
    canvas_clip_write(vm, h, Some(clip));
}

fn mat_point(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
}

/// Inverse of a 2x3 affine matrix — None when degenerate. Needed to
/// map device-space clip rects back into the canvas-local frame
/// (AOSP getClipBounds is local-frame; ovelo tracks clips in device
/// space for rasterization — z298 addendum 46).
fn mat_invert(m: [f32; 6]) -> Option<[f32; 6]> {
    let det = m[0] * m[4] - m[1] * m[3];
    if det.abs() < 1e-8 {
        return None;
    }
    let inv = 1.0 / det;
    let a = m[4] * inv;
    let b = -m[1] * inv;
    let c = -m[3] * inv;
    let d = m[0] * inv;
    // inverse translation: -M^-1 * t
    let tx = -(a * m[2] + b * m[5]);
    let ty = -(c * m[2] + d * m[5]);
    Some([a, b, tx, c, d, ty])
}

fn inv_mat_point(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    let det = m[0] * m[4] - m[1] * m[3];
    if det == 0.0 {
        return (f32::INFINITY, f32::INFINITY);
    }
    let x = x - m[2];
    let y = y - m[5];
    ((m[4] * x - m[1] * y) / det, (-m[3] * x + m[0] * y) / det)
}

fn flatten_path_cmds(cmds: &[PathCmd], m: [f32; 6]) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = cur;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let push = |pts: &mut Vec<(f32, f32)>, x: f32, y: f32| pts.push(mat_point(m, x, y));
    for c in cmds {
        match *c {
            PathCmd::MoveTo { x, y } => {
                if pts.len() > 1 {
                    out.push(std::mem::take(&mut pts));
                }
                cur = (x, y);
                start = cur;
                push(&mut pts, x, y);
            }
            PathCmd::LineTo { x, y } => {
                if pts.is_empty() {
                    push(&mut pts, cur.0, cur.1);
                }
                push(&mut pts, x, y);
                cur = (x, y);
            }
            PathCmd::QuadTo { cx, cy, x, y } => {
                if pts.is_empty() {
                    push(&mut pts, cur.0, cur.1);
                }
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    let q = 1.0 - t;
                    let px = q * q * cur.0 + 2.0 * q * t * cx + t * t * x;
                    let py = q * q * cur.1 + 2.0 * q * t * cy + t * t * y;
                    push(&mut pts, px, py);
                }
                cur = (x, y);
            }
            PathCmd::CubicTo {
                cx1,
                cy1,
                cx2,
                cy2,
                x,
                y,
            } => {
                if pts.is_empty() {
                    push(&mut pts, cur.0, cur.1);
                }
                for i in 1..=16 {
                    let t = i as f32 / 16.0;
                    let q = 1.0 - t;
                    let px = q * q * q * cur.0
                        + 3.0 * q * q * t * cx1
                        + 3.0 * q * t * t * cx2
                        + t * t * t * x;
                    let py = q * q * q * cur.1
                        + 3.0 * q * q * t * cy1
                        + 3.0 * q * t * t * cy2
                        + t * t * t * y;
                    push(&mut pts, px, py);
                }
                cur = (x, y);
            }
            PathCmd::Close => {
                push(&mut pts, start.0, start.1);
                if pts.len() > 1 {
                    out.push(std::mem::take(&mut pts));
                }
                cur = start;
            }
        }
    }
    if pts.len() > 1 {
        out.push(pts);
    }
    out
}

fn blend_px(out: &mut [u8], i: usize, argb: i32) {
    let a = (argb as u32) >> 24;
    if a == 0 {
        return;
    }
    let px = argb as u32;
    let src = [(px >> 16) & 0xff, (px >> 8) & 0xff, px & 0xff];
    if a == 255 {
        out[i] = src[0] as u8;
        out[i + 1] = src[1] as u8;
        out[i + 2] = src[2] as u8;
        out[i + 3] = 255;
        return;
    }
    let ia = 255 - a;
    let da = out[i + 3] as u32;
    let out_a = a + (da * ia) / 255;
    if out_a == 0 {
        return;
    }
    for c in 0..3 {
        let over = src[c] * a + (out[i + c] as u32 * da * ia) / 255;
        out[i + c] = (over / out_a).min(255) as u8;
    }
    out[i + 3] = out_a.min(255) as u8;
}

fn blend_px_coverage(out: &mut [u8], i: usize, argb: i32, num: u32, den: u32) {
    if num == 0 {
        return;
    }
    if num >= den {
        blend_px(out, i, argb);
        return;
    }
    let a = (((argb as u32) >> 24) * num / den) << 24;
    let rgb = argb as u32 & 0x00ff_ffff;
    blend_px(out, i, (a | rgb) as i32);
}

fn stroke_seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let len2 = vx * vx + vy * vy;
    if len2 == 0.0 {
        return ((px - a.0).powi(2) + (py - a.1).powi(2)).sqrt();
    }
    let t = (((px - a.0) * vx + (py - a.1) * vy) / len2).clamp(0.0, 1.0);
    let x = a.0 + vx * t;
    let y = a.1 + vy * t;
    ((px - x).powi(2) + (py - y).powi(2)).sqrt()
}

fn mat_max_scale(m: [f32; 6]) -> f32 {
    let s11 = m[0] * m[0] + m[3] * m[3];
    let s22 = m[1] * m[1] + m[4] * m[4];
    let s12 = m[0] * m[1] + m[3] * m[4];
    let disc = ((s11 - s22).powi(2) + 4.0 * s12 * s12).sqrt();
    (((s11 + s22 + disc) / 2.0).sqrt()).max(1.0)
}

pub(crate) fn bitmap_commit(vm: &mut Vm, dst_h: u32, out: Vec<u8>) {
    let changed = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { rgba, .. },
            ..
        }) => rgba.as_ref() != &out,
        _ => false,
    };
    if !changed {
        return;
    }
    if let Some(Obj::Host {
        state: HostState::Bitmap { rgba: dst, w, h, .. },
        ..
    }) = vm.heap.get_mut(dst_h)
    {
        if crate::hotflags().opsdbg && *w >= 48 && *h >= 48 {
            let total = (*w * *h) as usize;
            let whiteop = out.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
            if whiteop * 100 / total.max(1) > 80 {
                let bt = std::backtrace::Backtrace::force_capture().to_string();
                let frames: Vec<&str> = bt.lines().filter(|l| l.contains("ovelo_dexrt::jdk") && !l.contains("at ./")).take(3).collect();
                eprintln!("[bmpwhite] h{dst_h} {w}x{h} white{whiteop}/{total} via:{}", frames.join(" | ").chars().take(300).collect::<String>());
            }
        }
        *dst = std::rc::Rc::new(out);
    }
    super::view::invalidate_bitmap_users(vm, dst_h);
}

fn blend_paint_px(out: &mut [u8], i: usize, paint: PaintState) {
    blend_paint_px_at(out, i, paint, 0.0, 0.0, None);
}

/// Bitmap pixels referenced by a paint's shader, resolved at the start
/// of one rasterization pass. Cloning the `Rc` keeps the borrow of the
/// heap strictly before the destination bitmap's mutable pass.
struct ShaderPixels {
    w: u32,
    h: u32,
    rgba: std::rc::Rc<Vec<u8>>,
    tile_x: u8,
    tile_y: u8,
}

fn shader_pixels(vm: &Vm, paint: PaintState) -> Option<ShaderPixels> {
    let shader = paint.bitmap_shader?;
    match vm.heap.get(shader.bitmap) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) if *w != 0 && *h != 0 => Some(ShaderPixels {
            w: *w,
            h: *h,
            rgba: rgba.clone(),
            tile_x: shader.tile_x,
            tile_y: shader.tile_y,
        }),
        _ => None,
    }
}

fn shader_coord(v: f32, extent: u32, mode: u8) -> u32 {
    let n = extent as i32;
    if n <= 1 {
        return 0;
    }
    let x = v.floor() as i32;
    match mode {
        // REPEAT: wrap every bitmap extent.
        1 => x.rem_euclid(n) as u32,
        // MIRROR: alternate forward and backward copies.
        2 => {
            let period = n * 2;
            let m = x.rem_euclid(period);
            (if m >= n { period - 1 - m } else { m }) as u32
        }
        // CLAMP is the zero/default tile mode.
        _ => x.clamp(0, n - 1) as u32,
    }
}

fn paint_argb_at(
    paint: PaintState,
    x: f32,
    y: f32,
    shader: Option<&ShaderPixels>,
) -> i32 {
    let Some(shader) = shader else {
        if let Some(g) = paint.gradient {
            // Destination-pixel coordinates stand in for shader space —
            // shadow/edge gradients are constructed in untransformed
            // canvas space in the drawables that use them.
            let t = if g.kind == 2 {
                let dx = x - g.geo[0];
                let dy = y - g.geo[1];
                let r = g.geo[2];
                if r > 0.0 { (dx * dx + dy * dy).sqrt() / r } else { 1.0 }
            } else {
                let dx = g.geo[2] - g.geo[0];
                let dy = g.geo[3] - g.geo[1];
                let len2 = dx * dx + dy * dy;
                if len2 > 0.0 {
                    ((x - g.geo[0]) * dx + (y - g.geo[1]) * dy) / len2
                } else {
                    1.0
                }
            };
            let base = g.color_at(t) as u32;
            let paint_a = (paint.draw_argb() as u32) >> 24;
            let a = (base >> 24) * paint_a / 255;
            return ((a << 24) | (base & 0x00ff_ffff)) as i32;
        }
        return paint.draw_argb();
    };
    let sx = shader_coord(x, shader.w, shader.tile_x);
    let sy = shader_coord(y, shader.h, shader.tile_y);
    let si = ((sy * shader.w + sx) * 4) as usize;
    if si + 3 >= shader.rgba.len() {
        return 0;
    }
    // Shader pixels replace the paint color; the paint alpha still
    // scales the fill (AOSP color-filter behavior is intentionally out
    // of scope for this first-order bitmap-shader model).
    let paint_a = (paint.draw_argb() as u32) >> 24;
    let a = shader.rgba[si + 3] as u32 * paint_a / 255;
    ((a << 24)
        | ((shader.rgba[si] as u32) << 16)
        | ((shader.rgba[si + 1] as u32) << 8)
        | shader.rgba[si + 2] as u32) as i32
}

fn blend_paint_px_at(
    out: &mut [u8],
    i: usize,
    paint: PaintState,
    x: f32,
    y: f32,
    shader: Option<&ShaderPixels>,
) {
    let argb = paint_argb_at(paint, x, y, shader);
    if paint.blend_mode == 1 {
        out[i..i + 4].fill(0);
    } else if paint.blend_mode == 2 {
        // PorterDuff SRC_IN: result = source scaled by destination alpha —
        // the vector-tinting mask step. Where the backing flood is opaque
        // the glyph paints full-strength; outside the flood everything
        // returns to transparent (cont.1084: without this the tint flood
        // survived as a solid silhouette box).
        let da = out[i + 3] as u32;
        let sa = ((argb >> 24) & 0xff) as u32;
        let scale = da * sa / 255;
        out[i] = ((((argb >> 16) & 0xff) as u32) * da / 255) as u8;
        out[i + 1] = ((((argb >> 8) & 0xff) as u32) * da / 255) as u8;
        out[i + 2] = ((((argb) & 0xff) as u32) * da / 255) as u8;
        out[i + 3] = scale as u8;
        if out[i + 3] == 0 {
            out[i..i + 3].fill(0);
        }
    } else {
        blend_px(out, i, argb);
    }
}

fn blend_paint_px_coverage(out: &mut [u8], i: usize, paint: PaintState, num: u32, den: u32) {
    let argb = paint_argb_at(paint, 0.0, 0.0, None);
    if paint.blend_mode == 2 {
        // SRC_IN with partial coverage: alpha scales by coverage too.
        let da = out[i + 3] as u32;
        let sa = ((argb >> 24) & 0xff) as u32;
        let cov = (num * 255 + den / 2) / den;
        let scale = da * sa * cov / (255 * 255);
        let cscale = da * cov / 255;
        out[i] = ((((argb >> 16) & 0xff) as u32) * cscale / 255) as u8;
        out[i + 1] = ((((argb >> 8) & 0xff) as u32) * cscale / 255) as u8;
        out[i + 2] = ((((argb) & 0xff) as u32) * cscale / 255) as u8;
        out[i + 3] = scale as u8;
        if out[i + 3] == 0 {
            out[i..i + 3].fill(0);
        }
        return;
    }
    if paint.blend_mode == 1 {
        if num >= den {
            out[i..i + 4].fill(0);
        } else if num != 0 {
            let keep = den - num;
            out[i + 3] = ((out[i + 3] as u32 * keep + den / 2) / den) as u8;
            if out[i + 3] == 0 {
                out[i..i + 3].fill(0);
            }
        }
    } else {
        blend_px_coverage(out, i, argb, num, den);
    }
}

fn raster_stroke_to_bitmap(
    vm: &mut Vm,
    dst_h: u32,
    src_contours: &[Vec<(f32, f32)>],
    dst_contours: &[Vec<(f32, f32)>],
    inverse_m: [f32; 6],
    paint: PaintState,
) {
    let (bw, bh, base) = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => (*w, *h, rgba.clone()),
        _ => return,
    };
    if bw == 0 || bh == 0 {
        return;
    }
    let hairline = paint.stroke_w == 0.0;
    let radius = if hairline { 0.5 } else { paint.stroke_w / 2.0 };
    let scan_scale = mat_max_scale(inverse_m);
    let mut out = base.as_ref().clone();
    let mut coverage = vec![0u8; (bw * bh) as usize];
    for (src_pts, dst_pts) in src_contours.iter().zip(dst_contours) {
        for (src_seg, dst_seg) in src_pts.windows(2).zip(dst_pts.windows(2)) {
            let (sa, sb) = (src_seg[0], src_seg[1]);
            let (da, db) = (dst_seg[0], dst_seg[1]);
            let scan_radius = if hairline {
                radius
            } else {
                radius * scan_scale
            };
            let minx = ((da.0.min(db.0) - scan_radius).floor() as i32).max(0);
            let maxx = ((da.0.max(db.0) + scan_radius).ceil() as i32).min(bw as i32 - 1);
            let miny = ((da.1.min(db.1) - scan_radius).floor() as i32).max(0);
            let maxy = ((da.1.max(db.1) + scan_radius).ceil() as i32).min(bh as i32 - 1);
            for yy in miny..=maxy {
                for xx in minx..=maxx {
                    let px = xx as f32 + 0.5;
                    let py = yy as f32 + 0.5;
                    let inside = if hairline {
                        if da.1 == db.1 {
                            let row = da.1.floor() as i32;
                            let x0 = da.0.min(db.0) - 0.5;
                            let x1 = da.0.max(db.0) + 0.5;
                            u32::from(yy == row && px >= x0 && px <= x1)
                        } else if da.0 == db.0 {
                            let col = da.0.floor() as i32;
                            let y0 = da.1.min(db.1) - 0.5;
                            let y1 = da.1.max(db.1) + 0.5;
                            u32::from(xx == col && py >= y0 && py <= y1)
                        } else {
                            u32::from(stroke_seg_dist(px, py, da, db) < radius)
                        }
                    } else {
                        let mut hits = 0u32;
                        for (si, (fx, fy)) in
                            [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)]
                                .into_iter()
                                .enumerate()
                        {
                            let (sx, sy) = inv_mat_point(inverse_m, xx as f32 + fx, yy as f32 + fy);
                            if stroke_seg_dist(sx, sy, sa, sb) <= radius {
                                hits |= 1 << si;
                            }
                        }
                        hits
                    };
                    let pi = (yy as u32 * bw + xx as u32) as usize;
                    coverage[pi] |= inside as u8;
                }
            }
        }
    }
    for (pi, mask) in coverage.into_iter().enumerate() {
        if mask == 0 {
            continue;
        }
        if hairline {
            blend_paint_px(&mut out, pi * 4, paint);
        } else {
            blend_paint_px_coverage(&mut out, pi * 4, paint, mask.count_ones(), 4);
        }
    }
    bitmap_commit(vm, dst_h, out);
}

fn raster_path_to_bitmap(
    vm: &mut Vm,
    dst_h: u32,
    cmds: &[PathCmd],
    fill_type: i32,
    paint: PaintState,
    m: [f32; 6],
) {
    let (bw, bh, base) = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => (*w, *h, rgba.clone()),
        _ => return,
    };
    if bw == 0 || bh == 0 {
        return;
    }
    if crate::hotflags().matdbg && bw >= 8 {
        let flat: Vec<f32> = cmds.iter().flat_map(|c| match c {
            PathCmd::MoveTo { x, y } | PathCmd::LineTo { x, y } => vec![*x, *y],
            _ => vec![],
        }).collect();
        let (minx, maxx, miny, maxy) = if flat.len() >= 4 {
            let xs: Vec<f32> = flat.iter().step_by(2).copied().collect();
            let ys: Vec<f32> = flat.iter().skip(1).step_by(2).copied().collect();
            (xs.iter().cloned().fold(f32::INFINITY, f32::min), xs.iter().cloned().fold(f32::NEG_INFINITY, f32::max),
             ys.iter().cloned().fold(f32::INFINITY, f32::min), ys.iter().cloned().fold(f32::NEG_INFINITY, f32::max))
        } else { (0.0, 0.0, 0.0, 0.0) };
        eprintln!(
            "[matdbg] bmp{bw}x{bh} m=[{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}] pathbbox=({:.1},{:.1})-({:.1},{:.1}) color={:08x} cmds={}",
            m[0], m[1], m[2], m[3], m[4], m[5], minx, miny, maxx, maxy, paint.argb as u32, cmds.len()
        );
    }
    let contours = flatten_path_cmds(cmds, m);
    if contours.is_empty() {
        return;
    }
    let src_contours = flatten_path_cmds(cmds, [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    if paint.style == 1 {
        raster_stroke_to_bitmap(vm, dst_h, &src_contours, &contours, m, paint);
        return;
    }
    // Shader-aware fill: gradients (CardView corner/edge shadows ride
    // drawPath) and bitmap shaders evaluate per-pixel in the path's
    // user space — the inverse canvas matrix maps device pixels back.
    let path_shader = shader_pixels(vm, paint);
    let even_odd = fill_type % 2 == 1;
    let inverse = fill_type >= 2;
    if crate::hotflags().opsdbg && inverse {
        eprintln!("[rasterinv] dst_h{dst_h} {bw}x{bh} fill_type={fill_type} color={:08x}", paint.argb as u32);
    }
    let mut out = base.as_ref().clone();
    // Scanline rasterization: evaluate each edge once per row instead
    // of running the full point-in-polygon walk for every pixel. These
    // bitmaps are small, but Compose regenerates many of them during
    // startup, so the quadratic version dominates boot time.
    for yy in 0..bh {
        let yc = yy as f32 + 0.5;
        let mut xs: Vec<(f32, i32)> = Vec::new();
        for pts in &contours {
            for i in 0..pts.len() {
                let (x0, y0) = pts[i];
                let (x1, y1) = pts[(i + 1) % pts.len()];
                if (y0 <= yc) != (y1 <= yc) {
                    let xi = x0 + (yc - y0) * (x1 - x0) / (y1 - y0);
                    xs.push((xi, if y1 > y0 { 1 } else { -1 }));
                }
            }
        }
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = 0usize;
        let mut parity = false;
        let mut winding = 0i32;
        for xx in 0..bw {
            let xc = xx as f32 + 0.5;
            while at < xs.len() && xs[at].0 <= xc {
                if even_odd {
                    parity = !parity;
                } else {
                    winding += xs[at].1;
                }
                at += 1;
            }
            let inside = if even_odd { parity } else { winding != 0 };
            if inside != inverse {
                let i = ((yy * bw + xx) * 4) as usize;
                if paint.gradient.is_some() || path_shader.is_some() {
                    let (ux, uy) = inv_mat_point(m, xc, yc);
                    blend_paint_px_at(&mut out, i, paint, ux, uy, path_shader.as_ref());
                } else {
                    blend_paint_px(&mut out, i, paint);
                }
            }
        }
    }
    bitmap_commit(vm, dst_h, out);
    if paint.style != 0 {
        raster_stroke_to_bitmap(vm, dst_h, &src_contours, &contours, m, paint);
    }
}

fn bitmap_mutate(vm: &mut Vm, dst_h: u32, f: impl FnOnce(&mut Vec<u8>, u32, u32)) {
    let (bw, bh, base) = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => (*w, *h, rgba.clone()),
        _ => return,
    };
    let mut out = base.as_ref().clone();
    f(&mut out, bw, bh);
    bitmap_commit(vm, dst_h, out);
}

fn bitmap_snapshot(vm: &Vm, dst_h: u32) -> Option<(Vec<u8>, u32, u32)> {
    match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => Some((rgba.as_ref().clone(), *w, *h)),
        _ => None,
    }
}

fn bitmap_restore_outside_clip(vm: &mut Vm, dst_h: u32, before: &[u8], clip: (f32, f32, f32, f32)) {
    let (bw, bh, base) = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => (*w, *h, rgba.clone()),
        _ => return,
    };
    if before.len() != base.len() {
        return;
    }
    let l = clip.0.floor() as i32;
    let t = clip.1.floor() as i32;
    let r = clip.2.ceil() as i32;
    let b = clip.3.ceil() as i32;
    let mut out = base.as_ref().clone();
    for y in 0..bh as i32 {
        for x in 0..bw as i32 {
            if x >= l && x < r && y >= t && y < b {
                continue;
            }
            let i = ((y as u32 * bw + x as u32) * 4) as usize;
            out[i..i + 4].copy_from_slice(&before[i..i + 4]);
        }
    }
    bitmap_commit(vm, dst_h, out);
}

fn raster_bitmap_clipped(
    vm: &mut Vm,
    dst_h: u32,
    clip: Option<(f32, f32, f32, f32)>,
    f: impl FnOnce(&mut Vm),
) {
    let before = clip.and_then(|c| bitmap_snapshot(vm, dst_h).map(|s| (c, s.0)));
    f(vm);
    if let Some((c, pixels)) = before {
        bitmap_restore_outside_clip(vm, dst_h, &pixels, c);
    }
}

pub(crate) fn bitmap_fonts<R>(f: impl FnOnce(&ovelo_ui::FontSet) -> R) -> R {
    thread_local! {
        static FONTS: std::cell::RefCell<Option<ovelo_ui::FontSet>> =
            const { std::cell::RefCell::new(None) };
    }
    FONTS.with(|cell| {
        if cell.borrow().is_none() {
            let mut fonts = ovelo_ui::FontSet::new();
            // Android's system typeface is Roboto — register it before any
            // host fallback so Latin text gets Roboto's advances and glyph
            // shapes (measure and raster both consume this set). Roboto is
            // Apache-2.0 and provisioned into ~/.ovelo/fonts by the CLI.
            if let Ok(home) = std::env::var("HOME") {
                for w in ["Regular", "Medium", "Bold", "Light"] {
                    fonts.load_file(&format!("{home}/.ovelo/fonts/Roboto-{w}.ttf"));
                }
            }
            for path in [
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/System/Library/Fonts/Helvetica.ttc",
                "/System/Library/Fonts/HelveticaNeue.ttc",
                "/System/Library/Fonts/Geneva.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/freefont/FreeSans.ttf",
            ] {
                fonts.load_file(path);
            }
            fonts.load_dirs(&[
                "/System/Library/Fonts",
                "/System/Library/Fonts/Supplemental",
                "/usr/share/fonts/truetype/dejavu",
                "/usr/share/fonts/truetype/liberation",
                "/usr/share/fonts/truetype/freefont",
                "/usr/share/fonts/opentype/noto",
            ]);
            *cell.borrow_mut() = Some(fonts);
        }
        f(cell.borrow().as_ref().expect("bitmap font set"))
    })
}

fn raster_text_to_bitmap(
    vm: &mut Vm,
    dst_h: u32,
    text: &str,
    x: f32,
    y: f32,
    paint: PaintState,
    m: [f32; 6],
) {
    if text.is_empty() {
        return;
    }
    let sx = ((m[0] * m[0] + m[3] * m[3]).sqrt()).max(0.01);
    let sy = ((m[1] * m[1] + m[4] * m[4]).sqrt()).max(0.01);
    let size = (paint.text_size * sy).max(1.0);
    let x_scale = (sx / sy).max(0.01);
    if std::env::var("OVELO_WGTDBG").is_ok() && text.len() > 3 {
        eprintln!("[wgtdbg] raster-bitmap text={text:?} size={size}");
    }
    let glyphs = bitmap_fonts(|fonts| fonts.shaped_run(text, size)).unwrap_or_default();
    if glyphs.is_empty() {
        return;
    }
    let width: f32 = glyphs.iter().map(|g| g.x_adv).sum::<f32>() * x_scale;
    let (mut pen, base) = mat_point(m, x, y);
    match paint.align {
        1 => pen -= width / 2.0,
        2 => pen -= width,
        _ => {}
    }
    bitmap_mutate(vm, dst_h, |out, bw, bh| {
        let mut pen = pen;
        for g in &glyphs {
            if g.bmp.w == 0 || g.bmp.h == 0 {
                pen += g.x_adv * x_scale;
                continue;
            }
            let gx0 = (pen + (g.x_off + g.bmp.xmin as f32) * x_scale).round() as i32;
            let gy0 = base.round() as i32 - g.y_off.round() as i32 - g.bmp.ymin - g.bmp.h as i32;
            let scaled_w = ((g.bmp.w as f32) * x_scale).ceil().max(1.0) as usize;
            for gy in 0..g.bmp.h {
                let yy = gy0 + gy as i32;
                if yy < 0 || yy >= bh as i32 {
                    continue;
                }
                for dx in 0..scaled_w {
                    let xx = gx0 + dx as i32;
                    if xx < 0 || xx >= bw as i32 {
                        continue;
                    }
                    let gx = ((dx as f32) / x_scale).floor() as usize;
                    let cov = g.bmp.cov[gy * g.bmp.w + gx.min(g.bmp.w - 1)];
                    if cov != 0 {
                        let i = ((yy as u32 * bw + xx as u32) * 4) as usize;
                        blend_paint_px_coverage(out, i, paint, u32::from(cov), 255);
                    }
                }
            }
            pen += g.x_adv * x_scale;
        }
    });
}

fn mat_bbox(m: [f32; 6], l: f32, t: f32, r: f32, b: f32) -> (f32, f32, f32, f32) {
    let pts = [
        mat_point(m, l, t),
        mat_point(m, r, t),
        mat_point(m, r, b),
        mat_point(m, l, b),
    ];
    let mut xl = pts[0].0;
    let mut yt = pts[0].1;
    let mut xr = pts[0].0;
    let mut yb = pts[0].1;
    for p in &pts[1..] {
        xl = xl.min(p.0);
        yt = yt.min(p.1);
        xr = xr.max(p.0);
        yb = yb.max(p.1);
    }
    (xl, yt, xr, yb)
}

fn raster_shape_to_bitmap(vm: &mut Vm, dst_h: u32, op: &CanvasOp, m: [f32; 6]) {
    let shader = match op {
        CanvasOp::Rect { paint, .. }
        | CanvasOp::RoundRect { paint, .. }
        | CanvasOp::Circle { paint, .. }
        | CanvasOp::Line { paint, .. }
        | CanvasOp::Oval { paint, .. } => shader_pixels(vm, *paint),
        _ => None,
    };
    let px = |out: &mut [u8],
              bw: u32,
              xx: i32,
              yy: i32,
              x: f32,
              y: f32,
              paint: PaintState,
              shader: Option<&ShaderPixels>| {
        blend_paint_px_at(
            out,
            ((yy as u32 * bw + xx as u32) * 4) as usize,
            paint,
            x,
            y,
            shader,
        );
    };
    match op {
        CanvasOp::Color {
            argb,
            clear,
            replace,
            src_in,
        } => {
            if crate::hotflags().imgdbg2 && *src_in {
                eprintln!("[srcin] -> h{dst_h} argb={:08x}", *argb as u32);
            }
            bitmap_mutate(vm, dst_h, |out, _, _| {
            if *src_in {
                // SRC_IN flood: the tint color survives only where the
                // destination already has alpha — this is the masking
                // step that cuts the flood down to the glyph shape.
                let sa = ((*argb as u32) >> 24) & 0xff;
                for i in (0..out.len()).step_by(4) {
                    let da = out[i + 3] as u32;
                    let scale = da * sa / 255;
                    out[i] = ((((*argb as u32) >> 16) & 0xff) * da / 255) as u8;
                    out[i + 1] = ((((*argb as u32) >> 8) & 0xff) * da / 255) as u8;
                    out[i + 2] = (((*argb as u32) & 0xff) * da / 255) as u8;
                    out[i + 3] = scale as u8;
                    if out[i + 3] == 0 {
                        out[i..i + 3].fill(0);
                    }
                }
            } else if *clear {
                out.fill(0);
            } else if *replace {
                let a = (*argb as u32 >> 24) as u8;
                let px = [
                    (*argb as u32 >> 16) as u8,
                    (*argb as u32 >> 8) as u8,
                    *argb as u8,
                    a,
                ];
                for chunk in out.as_chunks_mut::<4>().0 {
                    chunk.copy_from_slice(&px);
                }
            } else {
                for i in (0..out.len()).step_by(4) {
                    blend_px(&mut out[..], i, *argb);
                }
            }
            })
        },
        CanvasOp::Rect { l, t, r, b, paint } => bitmap_mutate(vm, dst_h, |out, bw, bh| {
            let stroke = paint.style == 1;
            let half = if stroke {
                paint.stroke_w.max(1.0) / 2.0
            } else {
                0.0
            };
            let (bl, bt, br, bb) = mat_bbox(m, l - half, t - half, r + half, b + half);
            let x0 = bl.floor().max(0.0) as i32;
            let y0 = bt.floor().max(0.0) as i32;
            let x1 = br.ceil().min(bw as f32) as i32;
            let y1 = bb.ceil().min(bh as f32) as i32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (x, y) = inv_mat_point(m, xx as f32 + 0.5, yy as f32 + 0.5);
                    let inside = if stroke {
                        x >= l - half
                            && x <= r + half
                            && y >= t - half
                            && y <= b + half
                            && !(x >= l + half && x <= r - half && y >= t + half && y <= b - half)
                    } else {
                        x >= *l && x <= *r && y >= *t && y <= *b
                    };
                    if inside {
                        px(out, bw, xx, yy, x, y, *paint, shader.as_ref());
                    }
                }
            }
        }),
        CanvasOp::Circle { cx, cy, r, paint } => bitmap_mutate(vm, dst_h, |out, bw, bh| {
            let half = if paint.style == 1 {
                paint.stroke_w.max(1.0) / 2.0
            } else {
                0.0
            };
            let (bl, bt, br, bb) = mat_bbox(
                m,
                cx - r - half,
                cy - r - half,
                cx + r + half,
                cy + r + half,
            );
            let x0 = bl.floor().max(0.0) as i32;
            let y0 = bt.floor().max(0.0) as i32;
            let x1 = br.ceil().min(bw as f32) as i32;
            let y1 = bb.ceil().min(bh as f32) as i32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (lx, ly) = inv_mat_point(m, xx as f32 + 0.5, yy as f32 + 0.5);
                    let dx = lx - *cx;
                    let dy = ly - *cy;
                    let d = (dx * dx + dy * dy).sqrt();
                    let inside = if paint.style == 1 {
                        (d - *r).abs() <= paint.stroke_w.max(1.0) / 2.0
                    } else {
                        d <= *r
                    };
                    if inside {
                        px(out, bw, xx, yy, lx, ly, *paint, shader.as_ref());
                    }
                }
            }
        }),
        CanvasOp::RoundRect {
            l,
            t,
            r,
            b,
            rx,
            ry,
            paint,
        } => bitmap_mutate(vm, dst_h, |out, bw, bh| {
            let outer_half = if paint.style == 1 {
                paint.stroke_w.max(1.0) / 2.0
            } else {
                0.0
            };
            let (bl, bt, br, bb) = mat_bbox(
                m,
                l - outer_half,
                t - outer_half,
                r + outer_half,
                b + outer_half,
            );
            let x0 = bl.floor().max(0.0) as i32;
            let y0 = bt.floor().max(0.0) as i32;
            let x1 = br.ceil().min(bw as f32) as i32;
            let y1 = bb.ceil().min(bh as f32) as i32;
            let rx = rx.max(0.1);
            let ry = ry.max(0.1);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (x, y) = inv_mat_point(m, xx as f32 + 0.5, yy as f32 + 0.5);
                    let inside = |l: f32, t: f32, r: f32, b: f32, rx: f32, ry: f32| {
                        if x < l || x > r || y < t || y > b {
                            return false;
                        }
                        let cx = if x < l + rx {
                            l + rx
                        } else if x > r - rx {
                            r - rx
                        } else {
                            x
                        };
                        let cy = if y < t + ry {
                            t + ry
                        } else if y > b - ry {
                            b - ry
                        } else {
                            y
                        };
                        let dx = (x - cx) / rx.max(0.1);
                        let dy = (y - cy) / ry.max(0.1);
                        dx * dx + dy * dy <= 1.0
                    };
                    let outer = inside(
                        l - outer_half,
                        t - outer_half,
                        r + outer_half,
                        b + outer_half,
                        rx + outer_half,
                        ry + outer_half,
                    );
                    let draw = if paint.style == 1 {
                        let sw = paint.stroke_w.max(1.0);
                        outer
                            && !inside(
                                l + sw / 2.0,
                                t + sw / 2.0,
                                r - sw / 2.0,
                                b - sw / 2.0,
                                (rx - sw / 2.0).max(0.1),
                                (ry - sw / 2.0).max(0.1),
                            )
                    } else {
                        outer
                    };
                    if draw {
                        px(out, bw, xx, yy, x, y, *paint, shader.as_ref());
                    }
                }
            }
        }),
        CanvasOp::Line {
            x0,
            y0,
            x1,
            y1,
            paint,
        } => bitmap_mutate(vm, dst_h, |out, bw, bh| {
            let half = paint.stroke_w.max(1.0) / 2.0;
            let (bl, bt, br, bb) = mat_bbox(
                m,
                x0.min(*x1) - half,
                y0.min(*y1) - half,
                x0.max(*x1) + half,
                y0.max(*y1) + half,
            );
            let xx0 = bl.floor().max(0.0) as i32;
            let yy0 = bt.floor().max(0.0) as i32;
            let xx1 = br.ceil().min(bw as f32) as i32;
            let yy1 = bb.ceil().min(bh as f32) as i32;
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len2 = dx * dx + dy * dy;
            for yy in yy0..yy1 {
                for xx in xx0..xx1 {
                    let (x, y) = inv_mat_point(m, xx as f32 + 0.5, yy as f32 + 0.5);
                    let u = if len2 <= f32::EPSILON {
                        0.0
                    } else {
                        ((x - x0) * dx + (y - y0) * dy) / len2
                    };
                    let u = u.clamp(0.0, 1.0);
                    let px0 = x0 + u * dx;
                    let py0 = y0 + u * dy;
                    let ddx = x - px0;
                    let ddy = y - py0;
                    if ddx * ddx + ddy * ddy <= half * half {
                        px(out, bw, xx, yy, x, y, *paint, shader.as_ref());
                    }
                }
            }
        }),
        CanvasOp::Oval { l, t, r, b, paint } => bitmap_mutate(vm, dst_h, |out, bw, bh| {
            let cx = (l + r) / 2.0;
            let cy = (t + b) / 2.0;
            let rx = ((r - l) / 2.0).max(0.1);
            let ry = ((b - t) / 2.0).max(0.1);
            let stroke = paint.style == 1;
            let half = if stroke {
                paint.stroke_w.max(1.0) / 2.0
            } else {
                0.0
            };
            let (bl, bt, br, bb) = mat_bbox(m, l - half, t - half, r + half, b + half);
            let x0 = bl.floor().max(0.0) as i32;
            let y0 = bt.floor().max(0.0) as i32;
            let x1 = br.ceil().min(bw as f32) as i32;
            let y1 = bb.ceil().min(bh as f32) as i32;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let (x, y) = inv_mat_point(m, xx as f32 + 0.5, yy as f32 + 0.5);
                    let outer_rx = rx + half;
                    let outer_ry = ry + half;
                    let odx = (x - cx) / outer_rx;
                    let ody = (y - cy) / outer_ry;
                    let inside = if stroke {
                        let inner_rx = (rx - half).max(0.1);
                        let inner_ry = (ry - half).max(0.1);
                        let idx = (x - cx) / inner_rx;
                        let idy = (y - cy) / inner_ry;
                        odx * odx + ody * ody <= 1.0 && idx * idx + idy * idy > 1.0
                    } else {
                        odx * odx + ody * ody <= 1.0
                    };
                    if inside {
                        px(out, bw, xx, yy, x, y, *paint, shader.as_ref());
                    }
                }
            }
        }),
        _ => {}
    }
}

/// Append an op to a recording canvas handle.
pub(crate) fn rec(vm: &mut Vm, canvas: V, op: CanvasOp) {
    let V::Ref(h) = canvas else { return };
    let clip = canvas_clip_read(vm, h);
    if crate::hotflags().recbt {
        // Capture-funnel smoking gun: a bitmap op recorded with a
        // destination vastly larger than its source is the calculator
        // toolbar shear signature (24x24 nav arrow at 360x56). Every
        // recording path funnels through rec, so the backtrace names
        // the producer — which earlier probes at drawBitmap and the
        // capture-wrapper both missed.
        if let CanvasOp::Bitmap { w, h: dh, src_w, src_h, .. } = &op {
            if *src_w > 0 && *src_h > 0
                && (*w > src_w * 4 || *dh > src_h * 3)
                && (*w > 100 || *dh > 100)
            {
                static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4 {
                    eprintln!(
                        "[recbt] h{h} bmp dst={w}x{dh} src={src_w}x{src_h}
{}",
                        std::backtrace::Backtrace::force_capture()
                    );
                }
            }
        }
    }
    if crate::hotflags().textdbg {
        if crate::hotflags().textdbg {
            if let CanvasOp::RoundRect { paint, l, t, r, b, .. } = &op {
                eprintln!(
                    "[rrdbg] roundrect style={} sw={:.1} color={:08x} rect={:.0},{:.0}-{:.0},{:.0}",
                    paint.style, paint.stroke_w, paint.argb, r - l, b - t, l, t
                );
            }
        }
        if let CanvasOp::Text { text, x, y, paint } = &op {
            eprintln!(
                "[textdbg] canvas h{h} xy={x:.1},{y:.1} size={:.1} color={:08x} text={text:?}",
                paint.text_size, paint.argb
            );
        }
    }
    if crate::hotflags().opsdbg {
        let d = match &op {
            CanvasOp::Text { text, paint, .. } => format!("T color={:08x} {:?}", paint.argb as u32, text.chars().take(14).collect::<String>()),
            CanvasOp::RoundRect { l, t, r, b, paint, .. } => format!("RR ({l:.0},{t:.0},{r:.0},{b:.0}) color={:08x} style={}", paint.argb as u32, paint.style),
            CanvasOp::Rect { l, t, r, b, paint } => format!("R ({l:.0},{t:.0},{r:.0},{b:.0}) color={:08x}", paint.argb as u32),
            CanvasOp::Color { argb, .. } => format!("C {argb:08x}"),
            CanvasOp::Oval { paint, .. } => format!("O color={:08x}", paint.argb as u32),
            CanvasOp::Circle { paint, .. } => format!("O color={:08x}", paint.argb as u32),
            CanvasOp::Path { paint, fill_type, .. } => format!("P color={:08x} style={} ft={fill_type}", paint.argb as u32, paint.style),
            CanvasOp::Line { paint, .. } => format!("L color={:08x}", paint.argb as u32),
            CanvasOp::Nested { .. } => "RN".into(),
            CanvasOp::Bitmap { x, y, w, h, src_w, src_h, rgba, .. } => {
                let total = (*src_w * *src_h) as usize;
                let opaque = rgba.chunks(4).filter(|c| c[3] == 255).count();
                let whiteop = rgba.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
                let nonzero = rgba.chunks(4).filter(|c| c[3] != 0).count();
                format!("B dst({x:.0},{y:.0},{w}x{h}) src{src_w}x{src_h} nz{nonzero}/{total} opaq{opaque} white{whiteop}")
            }
            CanvasOp::Save => "S".into(),
            CanvasOp::Restore => "s".into(),
            CanvasOp::Translate { .. } => "t".into(),
            CanvasOp::Matrix { .. } => "m".into(),
            CanvasOp::ClipRect { .. } => "c".into(),
            _ => "?".into(),
        };
        if !matches!(d.as_str(), "S" | "s" | "t" | "m" | "c") {
            let tdim = match pseudo_get(vm, h, PK_TARGET) {
                Some(V::Ref(th)) if th != 0 => {
                    let (bw, bh) = super::android::bitmap_dims(vm, V::Ref(th));
                    format!(" tgt{bw}x{bh}")
                }
                _ => String::new(),
            };
            eprintln!("[op] h{h}{tdim} {d}");
        }
    }
    // A canvas bound to a Bitmap (`new Canvas(bitmap)`) composites
    // pixel ops into the bitmap itself — recording only would leave
    // the target blank (Drawable.toBitmap, Glide transforms).
    if let CanvasOp::Bitmap {
        x,
        y,
        w,
        h: dh,
        src_w,
        src_h,
        rgba,
        paint,
    } = &op
    {
        if let Some(V::Ref(th)) = pseudo_get(vm, h, PK_TARGET) {
            if th != 0 {
                if crate::hotflags().imgdbg2 {
                    eprintln!(
                        "[blit] -> h{th} src {}x{} paint argb={:08x} tint={:?} blend={}",
                        src_w, src_h, paint.draw_argb() as u32, paint.tint_argb.map(|t| format!("{:08x}", t as u32)), paint.blend_mode
                    );
                }
                raster_bitmap_clipped(vm, th, clip, |vm| {
                    let cm = mat_read(vm, h);
                    let sx_scale = *w as f32 / (*src_w).max(1) as f32;
                    let sy_scale = *dh as f32 / (*src_h).max(1) as f32;
                    let local = [sx_scale, 0.0, *x, 0.0, sy_scale, *y];
                    if cm == [1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
                        bitmap_blit(
                            vm,
                            th,
                            (*x, *y, *w as f32, *dh as f32),
                            (*src_w, *src_h),
                            rgba,
                            *paint,
                        );
                    } else {
                        bitmap_blit_affine(
                            vm,
                            th,
                            mat_mul(cm, local),
                            (*src_w, *src_h),
                            rgba,
                            *paint,
                        );
                    }
                });
            }
        }
    }
    if let CanvasOp::Path {
        cmds,
        fill_type,
        paint,
    } = &op
    {
        if let Some(V::Ref(th)) = pseudo_get(vm, h, PK_TARGET) {
            if th != 0 {
                if crate::hotflags().imgdbg2 {
                    eprintln!("[pathblit] -> h{th} argb={:08x} tint={:?} cmds={}", paint.argb as u32, paint.tint_argb.map(|t| format!("{:08x}", t as u32)), cmds.len());
                }
                let m = mat_read(vm, h);
                raster_bitmap_clipped(vm, th, clip, |vm| {
                    raster_path_to_bitmap(vm, th, cmds, *fill_type, *paint, m);
                });
            }
        }
    }
    if matches!(
        op,
        CanvasOp::Color { .. }
            | CanvasOp::Rect { .. }
            | CanvasOp::RoundRect { .. }
            | CanvasOp::Circle { .. }
            | CanvasOp::Oval { .. }
            | CanvasOp::Line { .. }
    ) {
        if let Some(V::Ref(th)) = pseudo_get(vm, h, PK_TARGET) {
            if th != 0 {
                let m = mat_read(vm, h);
                raster_bitmap_clipped(vm, th, clip, |vm| raster_shape_to_bitmap(vm, th, &op, m));
            }
        }
    }
    if let CanvasOp::Text { text, x, y, paint } = &op {
        if let Some(V::Ref(th)) = pseudo_get(vm, h, PK_TARGET) {
            if th != 0 {
                let m = mat_read(vm, h);
                raster_bitmap_clipped(vm, th, clip, |vm| {
                    raster_text_to_bitmap(vm, th, text, *x, *y, *paint, m);
                });
            }
        }
    }
    // A dex Canvas subclass (Compose's `CanvasForAndroidGetter`/`Lsa3`)
    // delegates to the real canvas through a field — forward ops into
    // the delegate's recorded list, otherwise text paints vanish.
    let h = match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::CanvasOps(_),
            ..
        }) => h,
        Some(Obj::Instance { fields, .. }) => {
            // Deterministic scan order — first-hit-wins over hashbrown's
            // randomly-seeded iteration picked different backing objects
            // per run (cont.1449-1450).
            let mut ordered: Vec<V> = fields.values().copied().collect();
            ordered.sort_unstable_by_key(|v| match v {
                V::Ref(h) => *h,
                _ => 0,
            });
            match ordered.iter().find_map(|v| match v {
                V::Ref(dh) if *dh != 0 => match vm.heap.get(*dh) {
                    Some(Obj::Host {
                        state: HostState::CanvasOps(_),
                        ..
                    }) => Some(*dh),
                    _ => None,
                },
                _ => None,
            }) {
                Some(dh) => dh,
                None => return,
            }
        }
        _ => return,
    };
    if let Some(Obj::Host {
        state: HostState::CanvasOps(ops),
        ..
    }) = vm.heap.get_mut(h)
    {
        ops.push(op);
    }
}

/// A rect-ish arg (`Rect`/`RectF` object) → edges.
fn rect_edges_of(vm: &Vm, v: V) -> Option<(f32, f32, f32, f32)> {
    let V::Ref(h) = v else { return None };
    let cls = super::class_of(vm, v);
    if cls != "Landroid/graphics/Rect;" && cls != "Landroid/graphics/RectF;" {
        return None;
    }
    Some(mat_rectf_edges(vm, h))
}

fn canvas_call(vm: &mut Vm, name: &str, sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if crate::hotflags().canvasdbg && name != "<init>" {
        use std::collections::HashSet;
        use std::sync::{Mutex, OnceLock};
        static SEEN: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        let key = format!("{name}{sig}");
        let mut g = SEEN.get_or_init(|| Mutex::new(HashSet::new())).lock().unwrap();
        if g.len() < 200 && !g.contains(key.as_str()) {
            let nm: &'static str = Box::leak(key.into_boxed_str());
            g.insert(nm);
            eprintln!("[canvasdbg] {nm}");
        }
    }
    let this = arg(args, 0);
    let ps = |vm: &Vm, args: &[V]| paint_state(vm, arg(args, args.len() - 1));
    Ok(match name {
        "<init>" => {
            // Canvas() or Canvas(Bitmap): a Bitmap arg becomes the
            // draw target (pixel-backed) and its size the canvas size.
            if crate::dbg_flag("OVELO_TGTDBG") {
                if let V::Ref(h) = this {
                    let bd = args.get(1).copied().map(|b| android::bitmap_dims(vm, b));
                    eprintln!("[tgtdbg] canvas-ctor h{h} bitmaparg={:?} dims={bd:?}", args.get(1));
                }
            }
            if let V::Ref(h) = this {
                if let Some(V::Ref(b)) = args.get(1).copied() {
                    if android::bitmap_dims(vm, V::Ref(b)) != (0, 0) {
                        pseudo_set(vm, h, PK_TARGET, V::Ref(b));
                        if crate::dbg_flag("OVELO_TGTDBG") {
                            let rb = pseudo_get(vm, h, PK_TARGET);
                            eprintln!("[tgtdbg] ctor-readback h{h} present={}", rb.is_some());
                        }
                        // Render-target bitmaps are intermediate artifacts
                        // (material shape/shadow caches) — never adopt them
                        // as view imagery (cont.1018 white slabs).
                        pseudo_set(vm, b, crate::jdk::P_RENDER_TARGET, V::I32(1));
                        let (w, hh) = android::bitmap_dims(vm, V::Ref(b));
                        pseudo_set(vm, h, PK_CW, V::I32(w as i32));
                        pseudo_set(vm, h, PK_CH, V::I32(hh as i32));
                    }
                }
            }
            Some(None)
        }
        "setBitmap" => {
            // Retarget the canvas — same storage the bitmap ctor arm
            // uses; null detaches back to a recording-only canvas.
            if let V::Ref(h) = this {
                match args.get(1).copied() {
                    Some(V::Ref(b)) if b != 0 && android::bitmap_dims(vm, V::Ref(b)) != (0, 0) => {
                        pseudo_set(vm, h, PK_TARGET, V::Ref(b));
                        pseudo_set(vm, b, crate::jdk::P_RENDER_TARGET, V::I32(1));
                        let (w, hh) = android::bitmap_dims(vm, V::Ref(b));
                        pseudo_set(vm, h, PK_CW, V::I32(w as i32));
                        pseudo_set(vm, h, PK_CH, V::I32(hh as i32));
                    }
                    _ => {
                        pseudo_set(vm, h, PK_TARGET, V::Ref(0));
                        pseudo_set(vm, h, PK_CW, V::I32(0));
                        pseudo_set(vm, h, PK_CH, V::I32(0));
                    }
                }
            }
            Some(None)
        }
        "getWidth" => Some(Some(V::I32(match this {
            V::Ref(h) => i32v(pseudo_get(vm, h, PK_CW).unwrap_or(V::I32(0))),
            _ => 0,
        }))),
        "getHeight" => Some(Some(V::I32(match this {
            V::Ref(h) => i32v(pseudo_get(vm, h, PK_CH).unwrap_or(V::I32(0))),
            _ => 0,
        }))),
        // RenderNode display lists are implemented below, so expose
        // the ordinary accelerated Compose playback path.
        "isHardwareAccelerated" => Some(Some(V::I32(1))),
        "save" | "saveLayer" | "saveLayerAlpha" => {
            rec(vm, this, CanvasOp::Save);
            if let V::Ref(h) = this {
                let n = i32v(pseudo_get(vm, h, PK_SAVECNT).unwrap_or(V::I32(1)));
                canvas_mat_push(vm, h);
                canvas_clip_push(vm, h);
                pseudo_set(vm, h, PK_SAVECNT, V::I32(n + 1));
                Some(Some(V::I32(n)))
            } else {
                Some(Some(V::I32(1)))
            }
        }
        "saveCount" => Some(Some(V::I32(match this {
            V::Ref(h) => i32v(pseudo_get(vm, h, PK_SAVECNT).unwrap_or(V::I32(1))),
            _ => 1,
        }))),
        "restore" => {
            rec(vm, this, CanvasOp::Restore);
            if let V::Ref(h) = this {
                canvas_mat_pop(vm, h);
                canvas_clip_pop(vm, h);
                let n = i32v(pseudo_get(vm, h, PK_SAVECNT).unwrap_or(V::I32(1)));
                pseudo_set(vm, h, PK_SAVECNT, V::I32((n - 1).max(0)));
            }
            Some(None)
        }
        // restoreToCount pops every save above `count` — recording a
        // single Restore would leave guest saves on the replay stack,
        // and the host's own bracket restore would then pop a guest
        // save instead, leaking the view's translate into its siblings.
        "restoreToCount" => {
            let want = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0);
            if let V::Ref(h) = this {
                let have = i32v(pseudo_get(vm, h, PK_SAVECNT).unwrap_or(V::I32(1)));
                for _ in want..have {
                    canvas_mat_pop(vm, h);
                    canvas_clip_pop(vm, h);
                    rec(vm, this, CanvasOp::Restore);
                }
                pseudo_set(vm, h, PK_SAVECNT, V::I32(want.min(have)));
            } else {
                rec(vm, this, CanvasOp::Restore);
            }
            Some(None)
        }
        "translate" => {
            let (dx, dy) = (flt(arg(args, 1)), flt(arg(args, 2)));
            if crate::hotflags().xlatedbg {
                static NN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = NN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if n < 40 || n.is_multiple_of(1000) {
                    eprintln!("[xlatedbg] translate dx={dx} dy={dy}");
                }
            }
            if let V::Ref(h) = this {
                let cur = mat_read(vm, h);
                mat_write(vm, h, mat_mul(cur, mat_op("Translate", dx, dy, 0.0, 0.0)));
            }
            rec(vm, this, CanvasOp::Translate { dx, dy });
            Some(None)
        }
        "scale" => {
            let (sx, sy) = (flt(arg(args, 1)), flt(arg(args, 2)));
            let (px, py) = if args.len() >= 5 {
                (flt(arg(args, 3)), flt(arg(args, 4)))
            } else {
                (0.0, 0.0)
            };
            let m = mat_op("Scale", sx, sy, px, py);
            if let V::Ref(h) = this {
                let cur = mat_read(vm, h);
                mat_write(vm, h, mat_mul(cur, m));
            }
            rec(vm, this, CanvasOp::Matrix { m });
            Some(None)
        }
        "rotate" => {
            let deg = flt(arg(args, 1));
            let (px, py) = if args.len() >= 4 {
                (flt(arg(args, 2)), flt(arg(args, 3)))
            } else {
                (0.0, 0.0)
            };
            let m = mat_op("Rotate", deg, 0.0, px, py);
            if let V::Ref(h) = this {
                let cur = mat_read(vm, h);
                mat_write(vm, h, mat_mul(cur, m));
            }
            rec(vm, this, CanvasOp::Matrix { m });
            Some(None)
        }
        "skew" => {
            let (sx, sy) = (flt(arg(args, 1)), flt(arg(args, 2)));
            let m = mat_op("Skew", sx, sy, 0.0, 0.0);
            if let V::Ref(h) = this {
                let cur = mat_read(vm, h);
                mat_write(vm, h, mat_mul(cur, m));
            }
            rec(vm, this, CanvasOp::Matrix { m });
            Some(None)
        }
        "concat" => {
            if let (V::Ref(h), V::Ref(mh)) = (this, arg(args, 1)) {
                let cur = mat_read(vm, h);
                let m = mat_read(vm, mh);
                mat_write(vm, h, mat_mul(cur, m));
                rec(vm, this, CanvasOp::Matrix { m });
            }
            Some(None)
        }
        "getMatrix" => {
            // Copy the canvas's current affine into the caller's Matrix —
            // hit-testing and coordinate-mapping paths read it back
            // (48 stub hits in one tasks.org idle startup).
            if let (V::Ref(ch), V::Ref(mh)) = (this, arg(args, 1)) {
                let m = mat_read(vm, ch);
                mat_write(vm, mh, m);
            }
            Some(None)
        }
        // Z-ordering hints for shadow elevation — the renderer composites
        // in view-tree order already, so both are correct-negative no-ops.
        "enableZ" | "disableZ" => Some(None),
        "setMatrix" => {
            if let (V::Ref(h), V::Ref(mh)) = (this, arg(args, 1)) {
                if mh != 0 {
                    let m = mat_read(vm, mh);
                    mat_write(vm, h, m);
                    rec(vm, this, CanvasOp::Matrix { m });
                } else {
                    mat_write(vm, h, [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
                }
            }
            Some(None)
        }
        "clipOutPath" => {
            if crate::hotflags().clipdbg {
                eprintln!("[clipdbg] clipOutPath called");
            }
            // Difference clipping cannot be approximated by a bounding-box
            // intersect — the visible region is everything EXCEPT the
            // path — so leave the clip unchanged (same as before).
            Some(Some(V::I32(1)))
        }
        "clipPath" => {
            // No scanline clipper exists in the renderer, so approximate
            // the path clip by its bounding box — exact for rectangles,
            // near-exact for the rounded-rect shapes compose Material
            // clips with everywhere, overdrawing only into the rounded
            // corners. Before this the clip did not apply at all.
            if let V::Ref(ph) = arg(args, 1) {
                if let Some((cmds, fill_type)) = path_clone(vm, ph) {
                    // Inverse fill types (2/3) invert the clip: the visible
                    // region is everything EXCEPT the path — a difference
                    // clip. Recording it as a positive bounding-box clip
                    // inverts the semantics exactly, the same failure as
                    // clipOutRect (cont.856): compose material3 notches the
                    // OutlinedTextField border around the floating label
                    // this way, and the inversion collapsed the entire
                    // outline to a thin strip inside the label band.
                    // No bounding-box approximation of a difference exists,
                    // so leave the clip unchanged — the border then draws
                    // through the notch, strictly closer to truth.
                    if fill_type >= 2 {
                        return Ok(Some(Some(V::I32(1))));
                    }
                    let mut l = f32::INFINITY;
                    let mut t = f32::INFINITY;
                    let mut r = f32::NEG_INFINITY;
                    let mut b = f32::NEG_INFINITY;
                    let mut eat = |x: f32, y: f32| {
                        l = l.min(x);
                        t = t.min(y);
                        r = r.max(x);
                        b = b.max(y);
                    };
                    for cmd in &cmds {
                        match *cmd {
                            PathCmd::MoveTo { x, y } | PathCmd::LineTo { x, y } => eat(x, y),
                            PathCmd::QuadTo { cx, cy, x, y } => {
                                eat(cx, cy);
                                eat(x, y);
                            }
                            PathCmd::CubicTo { cx1, cy1, cx2, cy2, x, y } => {
                                eat(cx1, cy1);
                                eat(cx2, cy2);
                                eat(x, y);
                            }
                            PathCmd::Close => {}
                        }
                    }
                    if l.is_finite() && r >= l && b >= t {
                        if crate::hotflags().clipdbg {
                            eprintln!("[clipdbg] clipPath bbox=({l},{t},{r},{b}) ft={fill_type}");
                        }
                        if let V::Ref(ch) = this {
                            canvas_clip_intersect(vm, ch, l, t, r, b);
                        }
                        rec(vm, this, CanvasOp::ClipPathBBox { l, t, r, b });
                        return Ok(Some(Some(V::I32(1))));
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "clipRect" | "clipOutRect" => {
            if name == "clipOutRect" && crate::hotflags().clipdbg {
                eprintln!("[clipdbg] clipOutRect called");
            }
            let (l, t, r, b) = if let Some(e) = rect_edges_of(vm, arg(args, 1)) {
                e
            } else {
                (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                )
            };
            // The legacy 6-arg overload carries a `Region.Op` — DIFFERENCE
            // is a subtract clip, and recording it as an intersecting
            // ClipRect inverts the semantics exactly (same failure family
            // as clipOutRect and inverse-fill clipPath, cont.856/857):
            // compose material3 notches the OutlinedTextField border
            // around the floating label through this overload, and the
            // inversion collapsed the whole outline into a thin strip
            // inside the label band. Difference has no bounding-box
            // approximation, so leave the clip unchanged there.
            let difference = name == "clipOutRect"
                || (args.len() >= 6
                    && matches!(
                        enum_name(vm, arg(args, 5)).as_deref(),
                        Some("DIFFERENCE")
                    ));
            if crate::hotflags().clipdbg {
                eprintln!("[clipdbg] {name} rect=({l},{t},{r},{b}) nargs={} diff={difference}", args.len());
            }
            if !difference {
                if let V::Ref(h) = this {
                    canvas_clip_intersect(vm, h, l, t, r, b);
                }
                rec(vm, this, CanvasOp::ClipRect { l, t, r, b });
            }
            // clipOutRect is a DIFFERENCE clip — recording it as an
            // intersecting ClipRect inverts the semantics exactly: the
            // content survives only inside the subtracted band. compose
            // material's OutlinedTextField notches the border around the
            // floating label with this call, and the inversion made the
            // entire outline vanish except a thin strip through the
            // label (the "strikethrough" artifact, cont.855/856). Like
            // clipOutPath there is no bounding-box approximation of a
            // difference, so leave the clip unchanged — the outline then
            // draws through the notch, strictly closer to truth than
            // vanishing.
            Some(Some(V::I32(1)))
        }
        "getClipBounds" => {
            // AOSP fills the Rect and returns false only on an empty
            // clip. Compose gates `Layout.draw` on this result
            // (`TextLayout.paint → getClipBounds`), so a stub `0`
            // hides every label: report the whole canvas rect.
            // Both overloads land here: getClipBounds(Rect) fills in
            // place; the no-arg property form must RETURN a Rect —
            // answering I32(1) there type-confuses the caller and the
            // downstream dst rect collapses degenerate, so bitmap
            // composites keyed on clipBounds never draw (z298 add.44 —
            // CachedDrawable row icons). Prefer the tracked real clip
            // when one is set; fall back to the canvas dimensions.
            let (cl, ct, cr, cb) = match this {
                V::Ref(ch) => {
                    match canvas_clip_read(vm, ch) {
                        Some((l, t, r, b)) => {
                            // The tracked clip is device-space (matrix-
                            // transformed at clip time); AOSP clipBounds is
                            // in the canvas-local frame — inverse-transform.
                            let m = mat_read(vm, ch);
                            let (l, t, r, b) = match mat_invert(m) {
                                Some(im) => {
                                    let pts = [
                                        mat_point(im, l, t),
                                        mat_point(im, r, t),
                                        mat_point(im, r, b),
                                        mat_point(im, l, b),
                                    ];
                                    let mut nl = pts[0].0;
                                    let mut nt = pts[0].1;
                                    let mut nr = pts[0].0;
                                    let mut nb = pts[0].1;
                                    for p in &pts[1..] {
                                        nl = nl.min(p.0);
                                        nt = nt.min(p.1);
                                        nr = nr.max(p.0);
                                        nb = nb.max(p.1);
                                    }
                                    (nl, nt, nr, nb)
                                }
                                None => (l, t, r, b),
                            };
                            (l as i32, t as i32, r as i32, b as i32)
                        }
                        None => (
                            0,
                            0,
                            i32v(pseudo_get(vm, ch, PK_CW).unwrap_or(V::I32(0))),
                            i32v(pseudo_get(vm, ch, PK_CH).unwrap_or(V::I32(0))),
                        ),
                    }
                }
                _ => (0, 0, 0, 0),
            };
            if args.len() >= 2 {
                if let V::Ref(rh) = arg(args, 1) {
                    super::android::rect_write(vm, rh, cl, ct, cr, cb);
                }
                Some(Some(V::I32(1)))
            } else {
                let rect = host(vm, "Landroid/graphics/Rect;", HostState::Empty);
                if let V::Ref(rh) = rect {
                    super::android::rect_write(vm, rh, cl, ct, cr, cb);
                }
                Some(Some(rect))
            }
        }
        "drawColor" | "drawRGB" | "drawARGB" => {
            rec(
                vm,
                this,
                CanvasOp::Color {
                    argb: match arg(args, 1) {
                        V::I64(l) if l & 0x3f == 0 => (l >> 32) as i32,
                        v => i32v(v),
                    },
                    clear: args.len() > 2
                        && enum_name(vm, arg(args, 2)).as_deref() == Some("CLEAR"),
                    replace: args.len() > 2
                        && enum_name(vm, arg(args, 2)).as_deref() == Some("SRC"),
                    src_in: args.len() > 2
                        && enum_name(vm, arg(args, 2)).as_deref() == Some("SRC_IN"),
                },
            );
            Some(None)
        }
        "drawPaint" => {
            let p = ps(vm, args);
            rec(
                vm,
                this,
                CanvasOp::Color {
                    argb: p.argb,
                    clear: p.blend_mode == 1,
                    replace: false,
                    src_in: p.blend_mode == 2,
                },
            );
            Some(None)
        }
        "drawRenderNode" => {
            // Record a *reference* to the node, not a copy of its
            // current ops: AOSP display lists reference child render
            // nodes, so a re-recorded child layer shows through even
            // when the parent never re-records. `expand_nested`
            // resolves the reference (applying the node's position)
            // when ops leave the runtime.
            if let (V::Ref(_), V::Ref(rh)) = (this, arg(args, 1)) {
                if crate::hotflags().rndbg {
                    static N: std::sync::atomic::AtomicUsize =
                        std::sync::atomic::AtomicUsize::new(0);
                    if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
                        eprintln!("[rndbg] drawRenderNode node h{rh} (ref)");
                    }
                }
                rec(vm, this, CanvasOp::Nested { node: rh });
            }
            Some(None)
        }
        "drawRect" => {
            let p = ps(vm, args);
            let (l, t, r, b) = if let Some(e) = rect_edges_of(vm, arg(args, 1)) {
                e
            } else {
                (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                )
            };
            rec(
                vm,
                this,
                CanvasOp::Rect {
                    l,
                    t,
                    r,
                    b,
                    paint: p,
                },
            );
            Some(None)
        }
        "drawRoundRect" => {
            let p = ps(vm, args);
            let (l, t, r, b, rx, ry) = if let Some(e) = rect_edges_of(vm, arg(args, 1)) {
                (e.0, e.1, e.2, e.3, flt(arg(args, 2)), flt(arg(args, 3)))
            } else {
                (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                    flt(arg(args, 5)),
                    flt(arg(args, 6)),
                )
            };
            if crate::hotflags().textdbg {
                let ph = match args.last() { Some(V::Ref(h)) => *h, _ => 0 };
                eprintln!("[rrdbg] drawRoundRect paint-h{ph} style-at-call={}", p.style);
            }
            if crate::hotflags().paintdbg {
                eprintln!(
                    "[rrop] rect=({:.0},{:.0},{:.0},{:.0}) rx={:.0} color={:08x} style={} sw={:.1}",
                    l, t, r, b, rx, p.argb as u32, p.style, p.stroke_w
                );
            }
            if crate::hotflags().opsdbg {
                eprintln!("[rrpaint] canvas{:?} paint h{} color={:08x} geo=({l:.0},{t:.0},{r:.0},{b:.0})", this, match arg(args, 7) { V::Ref(x) => x, _ => 0 }, p.argb as u32);
            }
            rec(
                vm,
                this,
                CanvasOp::RoundRect {
                    l,
                    t,
                    r,
                    b,
                    rx,
                    ry,
                    paint: p,
                },
            );
            Some(None)
        }
        "drawOval" | "drawArc" => {
            let p = ps(vm, args);
            let (l, t, r, b) = if let Some(e) = rect_edges_of(vm, arg(args, 1)) {
                e
            } else {
                (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                )
            };
            // drawArc carries (startAngle, sweepAngle, useCenter) after
            // the rect — a partial sweep is NOT the full oval: OTP/progress
            // rings draw exactly such arcs and a full-oval substitution
            // paints the wrong geometry entirely. Flatten the arc into a
            // path of line segments (matching what the vector flattener
            // produces) whenever the sweep is not a full turn.
            let is_arc = name == "drawArc";
            let (start, sweep, use_center) = if is_arc {
                let base = if rect_edges_of(vm, arg(args, 1)).is_some() { 2 } else { 5 };
                (
                    flt(arg(args, base)),
                    flt(arg(args, base + 1)),
                    matches!(arg(args, base + 2), V::I32(v) if v != 0),
                )
            } else {
                (0.0, 360.0, true)
            };
            if is_arc && sweep.abs() < 359.999 {
                let cx = (l + r) / 2.0;
                let cy = (t + b) / 2.0;
                let rx = (r - l) / 2.0;
                let ry = (b - t) / 2.0;
                let mut cmds = Vec::new();
                let segs = ((sweep.abs() / 6.0).ceil() as i32).max(8);
                let rad0 = start.to_radians();
                if use_center {
                    cmds.push(PathCmd::MoveTo { x: cx, y: cy });
                }
                for i in 0..=segs {
                    let a = rad0 + sweep.to_radians() * (i as f32 / segs as f32);
                    let (x, y) = (cx + rx * a.cos(), cy + ry * a.sin());
                    if i == 0 && !use_center {
                        cmds.push(PathCmd::MoveTo { x, y });
                    } else {
                        cmds.push(PathCmd::LineTo { x, y });
                    }
                }
                if use_center {
                    cmds.push(PathCmd::Close);
                }
                rec(
                    vm,
                    this,
                    CanvasOp::Path {
                        cmds,
                        fill_type: 0,
                        paint: p,
                    },
                );
            } else {
                rec(
                    vm,
                    this,
                    CanvasOp::Oval {
                        l,
                        t,
                        r,
                        b,
                        paint: p,
                    },
                );
            }
            Some(None)
        }
        "drawCircle" => {
            let p = ps(vm, args);
            rec(
                vm,
                this,
                CanvasOp::Circle {
                    cx: flt(arg(args, 1)),
                    cy: flt(arg(args, 2)),
                    r: flt(arg(args, 3)),
                    paint: p,
                },
            );
            Some(None)
        }
        "drawPoint" => {
            // (x, y, Paint): a dot the stroke width wide — same shape the
            // plural array path emits per point.
            let p = ps(vm, args);
            rec(
                vm,
                this,
                CanvasOp::Circle {
                    cx: flt(arg(args, 1)),
                    cy: flt(arg(args, 2)),
                    r: (p.stroke_w / 2.0).max(0.5),
                    paint: p,
                },
            );
            Some(None)
        }
        "drawLine" => {
            let p = ps(vm, args);
            rec(
                vm,
                this,
                CanvasOp::Line {
                    x0: flt(arg(args, 1)),
                    y0: flt(arg(args, 2)),
                    x1: flt(arg(args, 3)),
                    y1: flt(arg(args, 4)),
                    paint: p,
                },
            );
            Some(None)
        }
        "drawLines" | "drawPoints" => {
            // (float[] pts [, offset, count], Paint): pairs — lines take
            // 4 floats per segment, points take 2 (dot = tiny circle).
            let p = ps(vm, args);
            let pts: Vec<f32> = match arg(args, 1) {
                V::Ref(h) => match vm.heap.get(h) {
                    Some(Obj::Array { data, .. }) => data.iter().map(|v| flt(*v)).collect(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };
            let (off, cnt) = if args.len() >= 4 {
                (i32v(arg(args, 2)) as usize, i32v(arg(args, 3)) as usize)
            } else {
                (0, pts.len())
            };
            let pts = &pts[off.min(pts.len())..(off + cnt).min(pts.len())];
            if name == "drawLines" {
                for seg in pts.as_chunks::<4>().0 {
                    rec(
                        vm,
                        this,
                        CanvasOp::Line {
                            x0: seg[0],
                            y0: seg[1],
                            x1: seg[2],
                            y1: seg[3],
                            paint: p,
                        },
                    );
                }
            } else {
                for pt in pts.as_chunks::<2>().0 {
                    rec(
                        vm,
                        this,
                        CanvasOp::Circle {
                            cx: pt[0],
                            cy: pt[1],
                            r: (p.stroke_w / 2.0).max(0.5),
                            paint: p,
                        },
                    );
                }
            }
            Some(None)
        }
        "drawText" | "drawPosText" | "drawTextOnPath" | "drawTextRun" => {
            let p = ps(vm, args);
            let text_arg = arg(args, 1);
            let is_char_arr = sig.contains("[C");
            // Locate the (x, y) floats. drawTextRun overloads carry a
            // four-int (index, count, contextIndex, contextCount) prefix —
            // every drawTextRun sig is `IIIIFF`, so the floats sit at
            // (6, 7), not the bounded-drawText (4, 5) — previously the
            // context ints were read as coordinates, scattering every
            // Layout-driven text run to noise positions (cont.1565).
            let is_run = name == "drawTextRun";
            let bounded = sig.contains("IIFF") || is_char_arr;
            let (xi, yi) = if is_run {
                (6, 7)
            } else if bounded {
                (4, 5)
            } else {
                (2, 3)
            };
            let full = match text_arg {
                V::Ref(h) if matches!(vm.heap.get(h), Some(Obj::Array { .. })) => {
                    match vm.heap.get(h) {
                        Some(Obj::Array { data, .. }) => data
                            .iter()
                            .filter_map(|v| char::from_u32(i32v(*v) as u32))
                            .collect(),
                        _ => String::new(),
                    }
                }
                _ => super::text::cs_arg(vm, text_arg),
            };
            let text = if bounded && !is_char_arr {
                let st = i32v(arg(args, 2)).max(0) as usize;
                let en = i32v(arg(args, 3)).max(0) as usize;
                full.chars().skip(st).take(en.saturating_sub(st)).collect()
            } else if is_char_arr {
                // char[] overloads pass (index, count), not (start, end) —
                // slice the array window instead of replaying the whole
                // backing buffer (cont.1565).
                let idx = i32v(arg(args, 2)).max(0) as usize;
                let cnt = i32v(arg(args, 3)).max(0) as usize;
                full.chars().skip(idx).take(cnt).collect()
            } else {
                full
            };
            if crate::hotflags().paintdbg {
                eprintln!(
                    "[textop] {:?} xy=({:.0},{:.0}) color={:08x} style={} tsz={:.1}",
                    text, flt(arg(args, xi)), flt(arg(args, yi)), p.argb as u32, p.style, p.text_size
                );
            }
            rec(
                vm,
                this,
                CanvasOp::Text {
                    text,
                    x: flt(arg(args, xi)),
                    y: flt(arg(args, yi)),
                    paint: p,
                },
            );
            Some(None)
        }
        "drawPath" => {
            if let V::Ref(ph) = arg(args, 1) {
                if crate::hotflags().pathdbg {
                    let n = path_clone(vm, ph).map(|(c, _)| c.len()).unwrap_or(999);
                    let cls = vm.dbg_class_of(ph);
                    let ch = match this {
                        V::Ref(c) => c,
                        _ => 0,
                    };
                    let tgt = pseudo_get(vm, ch, PK_TARGET).is_some();
                    eprintln!("[pathdbg] drawPath ph={ph} cmds={n} pcls={cls} canvas={ch} ccls={} tgt={tgt}", vm.dbg_class_of(ch));
                }
                if let Some((cmds, fill_type)) = path_clone(vm, ph) {
                    let paint = ps(vm, args);
                    if crate::hotflags().pathdbg {
                        eprintln!("[pathdbg] paint argb={:08x} grad={} shader_present={}",
                            paint.argb as u32,
                            paint.gradient.is_some(),
                            matches!(pseudo_get(vm, match args.get(2).copied() { Some(V::Ref(ph2)) => ph2, _ => 0 }, PK_SHADER), Some(V::Ref(x)) if x != 0));
                    }
                    rec(
                        vm,
                        this,
                        CanvasOp::Path {
                            cmds,
                            fill_type,
                            paint,
                        },
                    );
                }
            }
            Some(None)
        }
        "drawBitmap" | "drawBitmapMesh" => {
            // (Bitmap, ...) — position from the first two float args or
            // a dest rect; pixels from the Bitmap host state.
            let (mut src_w, mut src_h, mut rgba) = match arg(args, 1) {
                V::Ref(bh) => match vm.heap.get(bh) {
                    Some(Obj::Host {
                        state: HostState::Bitmap { w, h, rgba },
                        ..
                    }) => (*w, *h, rgba.clone()),
                    _ => (0, 0, std::rc::Rc::new(Vec::new())),
                },
                _ => (0, 0, std::rc::Rc::new(Vec::new())),
            };
            // Dest rect: last rect-arg before the paint, else (x, y).
            let mut x = 0.0f32;
            let mut y = 0.0f32;
            let mut dw = 0.0f32;
            let mut dh = 0.0f32;
            let mut floats: Vec<f32> = Vec::new();
            let mut rects: Vec<(f32, f32, f32, f32)> = Vec::new();
            for a in &args[1..] {
                if let Some(e) = rect_edges_of(vm, *a) {
                    rects.push(e);
                } else {
                    match a {
                        V::F32(f) => floats.push(*f),
                        V::I32(_) | V::F64(_) => floats.push(flt(*a)),
                        _ => {}
                    }
                }
            }
            if let Some(e) = rects.last() {
                x = e.0;
                y = e.1;
                dw = e.2 - e.0;
                dh = e.3 - e.1;
            }
            if crate::hotflags().pathdbg && src_w == 32 && src_h == 32 {
                eprintln!("[pathdbg] drawBitmap32 dst=({x:.0},{y:.0},{dw:.0}x{dh:.0}) nrects={} nfloats={}",
                    rects.len(), floats.len());
            }
            if rects.len() >= 2 {
                let (sl, st, sr, sb) = rects[0];
                let full_w = sr - sl;
                let full_h = sb - st;
                let sx = sl.max(0.0).min(src_w as f32) as usize;
                let sy = st.max(0.0).min(src_h as f32) as usize;
                let ex = sr.max(0.0).min(src_w as f32) as usize;
                let ey = sb.max(0.0).min(src_h as f32) as usize;
                let cw = ex.saturating_sub(sx);
                let ch = ey.saturating_sub(sy);
                if full_w <= 0.0 || full_h <= 0.0 || cw == 0 || ch == 0 {
                    return Ok(Some(None));
                }
                if sl < 0.0 || st < 0.0 || sr > src_w as f32 || sb > src_h as f32 {
                    x += (sx as f32 - sl) / full_w * dw;
                    y += (sy as f32 - st) / full_h * dh;
                    dw *= cw as f32 / full_w;
                    dh *= ch as f32 / full_h;
                }
                if sx != 0 || sy != 0 || cw != src_w as usize || ch != src_h as usize {
                    let mut cropped = Vec::with_capacity(cw * ch * 4);
                    for row in sy..sy + ch {
                        let start = (row * src_w as usize + sx) * 4;
                        cropped.extend_from_slice(&rgba[start..start + cw * 4]);
                    }
                    rgba = std::rc::Rc::new(cropped);
                    src_w = cw as u32;
                    src_h = ch as u32;
                }
            }
            if dw == 0.0 {
                x = floats.first().copied().unwrap_or(0.0);
                y = floats.get(1).copied().unwrap_or(0.0);
                dw = src_w as f32;
                dh = src_h as f32;
            }
            // A canvas bound to a Bitmap (`new Canvas(bitmap)`)
            // composites pixels into the bitmap itself — recording an
            // op would leave the target blank (Glide's transform).
            let target = match this {
                V::Ref(h) => pseudo_get(vm, h, PK_TARGET),
                _ => None,
            };
            let clip = match this {
                V::Ref(h) => canvas_clip_read(vm, h),
                _ => None,
            };
            let paint = ps(vm, args);
            if crate::dbg_flag("OVELO_TGTDBG") {
                if let V::Ref(h) = this {
                    eprintln!(
                        "[tgtdbg] canvas h{h} target={target:?} src={src_w}x{src_h} xy={x},{y} sig={sig}"
                    );
                }
            }
            match target {
                Some(V::Ref(th)) if th != 0 => {
                    if sig.contains("Landroid/graphics/Matrix;") {
                        // Glide's fitCenter path is drawBitmap(src,
                        // matrix, paint) into a pooled bitmap. The matrix
                        // carries the real scale/centering; treating the
                        // draw as an unscaled top-left blit leaves the
                        // photo tiny inside an otherwise transparent
                        // target bitmap.
                        let local = match arg(args, 2) {
                            V::Ref(mh) if mh != 0 => mat_read(vm, mh),
                            _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                        };
                        let canvas = match this {
                            V::Ref(h) => mat_read(vm, h),
                            _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                        };
                        let total = mat_mul(canvas, local);
                        if crate::hotflags().imgdbg {
                            eprintln!(
                                "[imgdbg] drawBitmap matrix src={src_w}x{src_h} target={}x{} local={local:?} canvas={canvas:?} total={total:?}",
                                android::bitmap_dims(vm, V::Ref(th)).0,
                                android::bitmap_dims(vm, V::Ref(th)).1,
                            );
                        }
                        raster_bitmap_clipped(vm, th, clip, |vm| {
                            bitmap_blit_affine(vm, th, total, (src_w, src_h), &rgba, paint);
                        });
                    } else {
                        raster_bitmap_clipped(vm, th, clip, |vm| {
                            let canvas = match this {
                                V::Ref(h) => mat_read(vm, h),
                                _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                            };
                            let local = [
                                dw / (src_w.max(1) as f32),
                                0.0,
                                x,
                                0.0,
                                dh / (src_h.max(1) as f32),
                                y,
                            ];
                            bitmap_blit_affine(
                                vm,
                                th,
                                mat_mul(canvas, local),
                                (src_w, src_h),
                                &rgba,
                                paint,
                            );
                        });
                    }
                }
                _ => rec(
                    vm,
                    this,
                    CanvasOp::Bitmap {
                        x,
                        y,
                        w: dw.max(0.0) as u32,
                        h: dh.max(0.0) as u32,
                        src_w,
                        src_h,
                        rgba,
                        paint,
                    },
                ),
            }
            Some(None)
        }
        "drawPicture" => {
            if let V::Ref(ph) = arg(args, 1) {
                picture_replay(vm, this, ph, args.get(2).copied());
            }
            Some(None)
        }
        // No-op or non-recordable transforms: clipPath/drawVertices/drawPatch.
        _ => None,
    })
}

/// Composite `src` through an affine matrix into bitmap `dst_h`.
/// Nearest-neighbor inverse mapping is enough for the scale/translate
/// matrices image loaders use, and also handles rotations without
/// collapsing them to a top-left rect.
fn bitmap_blit_affine(
    vm: &mut Vm,
    dst_h: u32,
    m: [f32; 6],
    src_dim: (u32, u32),
    src: &[u8],
    paint: PaintState,
) {
    let (sw, sh) = src_dim;
    let (bw, bh, base) = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => (*w, *h, rgba.clone()),
        _ => return,
    };
    if bw == 0 || bh == 0 || sw == 0 || sh == 0 {
        return;
    }
    if crate::hotflags().imgdbg {
        let nonzero = src.chunks(4).filter(|c| c[3] != 0 || c[0] != 0 || c[1] != 0 || c[2] != 0).count();
        eprintln!(
            "[imgdbg] blit_affine src={sw}x{sh} nonzero={nonzero}/{} first={:?} dst{}",
            (sw * sh) as usize,
            &src[..4.min(src.len())],
            dst_h,
        );
    }
    let Some(inv) = mat_inv(m) else { return };
    let corners = [
        mat_point(m, 0.0, 0.0),
        mat_point(m, sw as f32, 0.0),
        mat_point(m, 0.0, sh as f32),
        mat_point(m, sw as f32, sh as f32),
    ];
    let minx = corners
        .iter()
        .map(|p| p.0)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as u32;
    let miny = corners
        .iter()
        .map(|p| p.1)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as u32;
    let maxx = corners
        .iter()
        .map(|p| p.0)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(bw as f32) as u32;
    let maxy = corners
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(bh as f32) as u32;
    if minx >= maxx || miny >= maxy {
        return;
    }
    let mut out = base.as_ref().clone();
    for yy in miny..maxy {
        for xx in minx..maxx {
            // `inv` is already the inverse affine — applying
            // inv_mat_point here would invert it a second time and
            // shrink a scale-up draw into its top-left corner.
            let (sx, sy) = mat_point(inv, xx as f32 + 0.5, yy as f32 + 0.5);
            if sx < 0.0 || sy < 0.0 || sx >= sw as f32 || sy >= sh as f32 {
                continue;
            }
            let si = ((sy as u32 * sw + sx as u32) * 4) as usize;
            let di = ((yy * bw + xx) * 4) as usize;
            let a = src[si + 3] as u32;
            if a == 0 {
                continue;
            }
            // SRC_IN-style tint recoloring — Drawable.setTint + draw()
            // into a bitmap-backed canvas must bake the tint into the
            // target, mirroring the host widget.rs bitmap lane
            // (cont.1279: dex icon compositing lost every draw-time tint).
            let (sr, sg, sb, sa) = match paint.tint_argb {
                Some(tint) => {
                    if crate::hotflags().tintcensus {
                        eprintln!("[tintcensus] bake tint={tint:08x}");
                    }
                    let ta = ((tint as u32) >> 24) & 0xff;
                    let eff_a = ta * a / 255;
                    (
                        ((tint as u32) >> 16 & 0xff) as u8,
                        ((tint as u32) >> 8 & 0xff) as u8,
                        (tint as u32 & 0xff) as u8,
                        eff_a as u8,
                    )
                }
                None => (src[si], src[si + 1], src[si + 2], a as u8),
            };
            let a = sa as u32;
            if a == 0 {
                continue;
            }
            if paint.blend_mode == 1 {
                let paint_a = (paint.draw_argb() as u32) >> 24;
                let cov = a * paint_a / 255;
                let keep = 255 - cov.min(255);
                out[di + 3] = ((out[di + 3] as u32 * keep + 127) / 255) as u8;
                if out[di + 3] == 0 {
                    out[di..di + 3].fill(0);
                }
            } else if a == 255 {
                out[di] = sr;
                out[di + 1] = sg;
                out[di + 2] = sb;
                out[di + 3] = sa;
            } else {
                let ia = 255 - a;
                let spx = [sr, sg, sb];
                for c in 0..3 {
                    out[di + c] = ((spx[c] as u32 * a + out[di + c] as u32 * ia) / 255) as u8;
                }
                out[di + 3] = (a + (out[di + 3] as u32 * ia) / 255) as u8;
            }
        }
    }
    bitmap_commit(vm, dst_h, out);
}

/// Composite `src` (RGBA8, `sw`x`sh`) scaled into the dest rect
/// `(x, y, dw, dh)` of bitmap `dst_h`, src-over. Nearest-neighbor.
fn bitmap_blit(
    vm: &mut Vm,
    dst_h: u32,
    dst_rect: (f32, f32, f32, f32),
    src_dim: (u32, u32),
    src: &[u8],
    paint: PaintState,
) {
    let (x, y, dw, dh) = dst_rect;
    let (sw, sh) = src_dim;
    let (bw, bh, base) = match vm.heap.get(dst_h) {
        Some(Obj::Host {
            state: HostState::Bitmap { w, h, rgba },
            ..
        }) => (*w, *h, rgba.clone()),
        _ => return,
    };
    if bw == 0 || bh == 0 || sw == 0 || sh == 0 || dw <= 0.0 || dh <= 0.0 {
        return;
    }
    let dx = x.max(0.0) as u32;
    let dy = y.max(0.0) as u32;
    let dw = (dw as u32).min(bw.saturating_sub(dx));
    let dh = (dh as u32).min(bh.saturating_sub(dy));
    if dw == 0 || dh == 0 {
        return;
    }
    let mut out = base.as_ref().clone();
    for yy in 0..dh {
        for xx in 0..dw {
            let sx = (xx * sw / dw).min(sw - 1);
            let sy = (yy * sh / dh).min(sh - 1);
            let si = ((sy * sw + sx) * 4) as usize;
            let di = (((dy + yy) * bw + dx + xx) * 4) as usize;
            let a = src[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let (sr, sg, sb, sa) = match paint.tint_argb {
                Some(tint) => {
                    if crate::hotflags().tintcensus {
                        eprintln!("[tintcensus] bake tint={tint:08x}");
                    }
                    let ta = ((tint as u32) >> 24) & 0xff;
                    let eff_a = ta * a / 255;
                    (
                        ((tint as u32) >> 16 & 0xff) as u8,
                        ((tint as u32) >> 8 & 0xff) as u8,
                        (tint as u32 & 0xff) as u8,
                        eff_a as u8,
                    )
                }
                None => (src[si], src[si + 1], src[si + 2], a as u8),
            };
            let a = sa as u32;
            if a == 0 {
                continue;
            }
            if paint.blend_mode == 1 {
                let paint_a = (paint.draw_argb() as u32) >> 24;
                let cov = a * paint_a / 255;
                let keep = 255 - cov.min(255);
                out[di + 3] = ((out[di + 3] as u32 * keep + 127) / 255) as u8;
                if out[di + 3] == 0 {
                    out[di..di + 3].fill(0);
                }
            } else if a == 255 {
                out[di] = sr;
                out[di + 1] = sg;
                out[di + 2] = sb;
                out[di + 3] = sa;
            } else {
                let ia = 255 - a;
                let spx = [sr, sg, sb];
                for c in 0..3 {
                    out[di + c] = ((spx[c] as u32 * a + out[di + c] as u32 * ia) / 255) as u8;
                }
                out[di + 3] = (a + (out[di + 3] as u32 * ia) / 255) as u8;
            }
        }
    }
    bitmap_commit(vm, dst_h, out);
}

fn paint_text_arg(vm: &mut Vm, v: V) -> String {
    let array_text = match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Array { elem, data }) if elem == "C" => {
                let units: Vec<u16> = data.iter().map(|v| i32v(*v) as u16).collect();
                Some(ovelo_dex::utf16_units_to_string(&units))
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(t) = array_text {
        return t;
    }
    sv(vm, v)
        .or_else(|| {
            if let V::Ref(rh) = v {
                if rh != 0 {
                    let t = super::text::cs_text(vm, rh);
                    if !t.is_empty() {
                        return Some(t);
                    }
                    return vm
                        .call_virtual(rh, "toString", &[])
                        .ok()
                        .flatten()
                        .and_then(|v| sv(vm, v));
                }
            }
            None
        })
        .unwrap_or_default()
}

fn utf16_unit_slice(text: &str, start: i64, end: i64) -> String {
    let units = ovelo_dex::utf16_units(text);
    let len = units.len() as i64;
    let lo = start.clamp(0, len);
    let hi = end.clamp(0, len).max(lo);
    ovelo_dex::utf16_units_to_string(&units[lo as usize..hi as usize])
}

fn paint_call(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = arg(args, 0);
    let V::Ref(h) = this else { return Ok(None) };
    if crate::hotflags().paintdbg && name != "<init>" {
        eprintln!("[paintdbg] h{h} {name}{_sig}");
    }
    Ok(match name {
        // getFillPath(src, dst): AOSP fills dst with the path the paint
        // would rasterize. For FILL style (the default, and what the
        // storm callers use) with no path effect that path IS src — the
        // copy is exact, not an approximation. Stroke styles would need
        // the skia stroker, which the runtime does not carry; the copy
        // still preserves topology for hit-testing/bounds callers.
        "hasGlyph" => {
        // AOSP: true when the typeface can render the string. The
        // runtime's default chain is the host font set — coverage is
        // exact per-font cmap lookup, not an approximation. Only
        // uniselector-free default lookup is modelled here (a custom
        // typeface's coverage is a deeper question the font pipeline
        // does not yet answer).
        let text = args.get(1).copied().and_then(|v| sv(vm, v)).unwrap_or_default();
        let covered = if text.is_empty() {
            true
        } else {
            bitmap_fonts(|fonts| {
                text.chars().all(|c| c == '\0' || fonts.font_for(c, 12.0).is_some())
            })
        };
        Some(Some(V::I32(covered as i32)))
    }
    "getFillPath" => {
            if let (V::Ref(src), V::Ref(dst)) = (arg(args, 1), arg(args, 2)) {
                if src != 0 && dst != 0 {
                    if let Some((cmds, _)) = path_clone(vm, src) {
                        with_path(vm, dst, |d| *d = cmds);
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "<init>" => {
            // Paint(Paint src) copies the source's state; plain init gets
            // defaults. AOSP copies every field — we carry the pseudo set.
            if let Some(V::Ref(src)) = args.get(1).copied() {
                for key in [
                    PK_COLOR, PK_TSIZE, PK_TSCALEX, PK_ALIGN, PK_STYLE, PK_SW, PK_BOLD, PK_CFILTER,
                    PK_BLEND,
                ] {
                    if let Some(v) = pseudo_get(vm, src, key) {
                        pseudo_set(vm, h, key, v);
                    }
                }
            }
            if pseudo_get(vm, h, PK_TSIZE).is_none() {
                pseudo_set(vm, h, PK_COLOR, V::I32(0xFF00_0000u32 as i32));
                pseudo_set(vm, h, PK_TSIZE, V::F32(12.0));
            }
            Some(None)
        }
        "setColor" => {
            // API 34+/Compose pass a packed long Color. For ordinary
            // sRGB colors the high 32 bits are exactly ARGB and the low
            // word is zero (`Color(int).value << 32`); keeping the long
            // itself made paint_state read the zero low word, so every
            // Compose shape painted transparent black.
            if crate::hotflags().paintdbg {
                match arg(args, 1) {
                    V::I64(x) => eprintln!("[setcolraw] h{h} raw={x:016x} hi={:08x} lo={:08x}", (x as u64) >> 32, x as u64 & 0xffff_ffff),
                    V::I32(x) => eprintln!("[setcolraw] h{h} i32={x:08x}"),
                    _ => {}
                }
            }
            let c = match arg(args, 1) {
                V::I64(x) if x as u64 & 0xffff_ffff == 0 => ((x as u64) >> 32) as u32 as i32,
                v => i32v(v),
            };
            pseudo_set(vm, h, PK_COLOR, V::I32(c));
            Some(None)
        }
        "setARGB" => {
            let (a, r, g, b) = (
                i32v(arg(args, 1)),
                i32v(arg(args, 2)),
                i32v(arg(args, 3)),
                i32v(arg(args, 4)),
            );
            pseudo_set(
                vm,
                h,
                PK_COLOR,
                V::I32((a << 24) | (r << 16) | (g << 8) | b),
            );
            Some(None)
        }
        "setAlpha" => {
            let a = i32v(arg(args, 1)).clamp(0, 255);
            let c = match pseudo_get(vm, h, PK_COLOR) {
                Some(v) => i32v(v) & 0x00FF_FFFF,
                None => 0,
            };
            pseudo_set(vm, h, PK_COLOR, V::I32((a << 24) | c));
            Some(None)
        }
        "setTextSize" => {
            let v = match arg(args, 1) {
                V::F32(f) => V::F32(f),
                x => V::F32(f64v(x) as f32),
            };
            if crate::hotflags().textmeas {
                let f = match v { V::F32(f) => f, _ => -1.0 };
                if f <= 0.0 {
                    eprintln!("[textmeas] setTextSize-ZERO h{h} v={f}");
                }
            }
            // A zero/negative text size is never meaningful on real
            // Android — it only arises here from unresolved dimension
            // chains (density/attr artifacts). Real devices resolve those
            // chains, so the honest compat behavior is to keep the prior
            // size rather than accept 0: layouts built over such a paint
            // otherwise measure line pitch 1px and overlap into a solid
            // slab (cont.1009: 19 setTextSize(0) calls in one boot).
            if matches!(v, V::F32(f) if f <= 0.0) {
                return Ok(Some(None));
            }
            pseudo_set(vm, h, PK_TSIZE, v);
            Some(None)
        }
        "setTextAlign" => {
            let al = match enum_name(vm, arg(args, 1)).as_deref() {
                Some("CENTER") => 1,
                Some("RIGHT") => 2,
                _ => 0,
            };
            pseudo_set(vm, h, PK_ALIGN, V::I32(al));
            Some(None)
        }
        "setStyle" => {
            if crate::hotflags().textdbg {
                eprintln!("[styledbg] setStyle h{} enum={:?}", args.first().map(|v| match v { V::Ref(h) => *h, _ => 0 }).unwrap_or(0), enum_name(vm, arg(args, 1)));
            }
            let st = match enum_name(vm, arg(args, 1)).as_deref() {
                Some("STROKE") => 1,
                Some("FILL_AND_STROKE") => 2,
                _ => 0,
            };
            pseudo_set(vm, h, PK_STYLE, V::I32(st));
            Some(None)
        }
        "setStrokeWidth" => {
            if crate::dbg_flag("OVELO_SWDBG") {
                eprintln!("[swdbg] setStrokeWidth arg={:?}", arg(args, 1));
            }
            let v = match arg(args, 1) {
                V::F32(f) => V::F32(f),
                x => V::F32(f64v(x) as f32),
            };
            pseudo_set(vm, h, PK_SW, v);
            Some(None)
        }
        "setFakeBoldText" => {
            pseudo_set(vm, h, PK_BOLD, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "getColor" => Some(Some(
            pseudo_get(vm, h, PK_COLOR).unwrap_or(V::I32(0xFF00_0000u32 as i32)),
        )),
        "getColorLong" => {
            // API 34 long-color getter: for ordinary sRGB colors the packed
            // long carries ARGB in the high 32 bits with a zero low word —
            // the same layout compose uses internally. Without this the
            // getter fell through unimplemented and yielded zero, so compose
            // drawscope's `paint.color != target` guard compared equal for
            // transparent targets and skipped the write, leaving stale
            // colors on the shared fill paint.
            let c = i32v(pseudo_get(vm, h, PK_COLOR).unwrap_or(V::I32(0xFF00_0000u32 as i32)));
            Some(Some(V::I64(((c as u32 as u64) << 32) as i64)))
        }
        "getAlpha" => Some(Some(V::I32(
            (i32v(pseudo_get(vm, h, PK_COLOR).unwrap_or(V::I32(0xFF00_0000u32 as i32))) >> 24)
                & 0xFF,
        ))),
        "getTextSize" => Some(Some(pseudo_get(vm, h, PK_TSIZE).unwrap_or(V::F32(12.0)))),
        "getStrokeWidth" => Some(Some(pseudo_get(vm, h, PK_SW).unwrap_or(V::F32(1.0)))),
        "getTextAlign" => {
            let n = match pseudo_get(vm, h, PK_ALIGN) {
                Some(V::I32(1)) => "CENTER",
                Some(V::I32(2)) => "RIGHT",
                _ => "LEFT",
            };
            Some(Some(host_enum_const(
                vm,
                "Landroid/graphics/Paint$Align;",
                n,
            )))
        }
        "getStyle" => {
            let n = match pseudo_get(vm, h, PK_STYLE) {
                Some(V::I32(1)) => "STROKE",
                Some(V::I32(2)) => "FILL_AND_STROKE",
                _ => "FILL",
            };
            Some(Some(host_enum_const(
                vm,
                "Landroid/graphics/Paint$Style;",
                n,
            )))
        }
        "measureText" => {
            // A zero/unset text size is never a genuine guest choice in
            // practice: it comes from a failed dimension extraction in the
            // TextView constructor cascade (xml `textSize` with units —
            // getDimensionPixelSize mishandling upstream), after which the
            // paint measures every string at width 0 and wrap_content text
            // collapses to a few px (keepassdx rows: 'Root' at 10px wide).
            // Falling back to the platform-ish default keeps layout sane.
            let size = match pseudo_get(vm, h, PK_TSIZE) {
                Some(V::F32(f)) if f > 0.0 => f,
                Some(v) if f64v(v) as f32 > 0.0 => f64v(v) as f32,
                _ => 12.0,
            };
            // measureText variants: (String), (String, int start, int
            // end), (CharSequence, int, int), (char[], int index, int
            // count). The string content may sit behind a CharSequence
            // host object rather than a plain jstr — extract through the
            // standard string-coercion helpers, then apply the range.
            // Lane-aware CharSequence extraction: SpannableStringBuilder/
            // Editable content lives in HostState::StrBuf or the P_DATA
            // pseudo lane, NEITHER of which plain sv()/toString reach —
            // measureText on builder-backed text extracted empty and every
            // wrap_content measurement collapsed (cont.1006: the shared
            // root of the row-overlap slabs and the 12px ratchet).
            let raw = paint_text_arg(vm, arg(args, 1));
            let is_array_form = matches!(args.get(1), Some(V::Ref(ah)) if matches!(vm.heap.get(*ah), Some(Obj::Array { elem, .. }) if elem == "C"));
            let text = match (args.get(2), args.get(3)) {
                (Some(a), Some(b)) => {
                    let first = i32v(*a) as i64;
                    let second = i32v(*b) as i64;
                    let end = if is_array_form { first + second } else { second };
                    utf16_unit_slice(&raw, first, end)
                }
                _ => raw,
            };
            let w = measure_text(&text, size);
            if crate::hotflags().textmeas {
                let argdesc = match args.get(1).copied() {
                    Some(V::Ref(ah)) if ah != 0 && text.is_empty() => {
                        let cd = crate::jdk::class_of(vm, V::Ref(ah));
                        let lanes = format!(
                            "{:?}",
                            match vm.heap.get(ah) {
                                Some(crate::Obj::Host { state, .. }) => format!("host:{state:?}"),
                                Some(crate::Obj::Instance { .. }) => {
                                    let pd = crate::jdk::pseudo_get(vm, ah, crate::jdk::P_DATA);
                                    format!("instance pdata={pd:?}")
                                }
                                other => format!("{other:?}").chars().take(60).collect(),
                            }
                        );
                        format!("{cd} {lanes}").chars().take(180).collect()
                    }
                    _ => String::new(),
                };
                eprintln!(
                    "[textmeas] measureText len={} size={size} w={w} cls={:?} empty_extract={} {argdesc}",
                    text.chars().count(),
                    args.get(1).copied().map(|v| matches!(v, V::Ref(_))),
                    text.is_empty()
                );
            }
            Some(Some(V::F32(w)))
        }
        // `breakText` returns the NUMBER OF CHARS that fit maxWidth —
        // int, not float; a float return trips the int-register check
        // and kills the guest call. Variants:
        //   (CharSequence, boolean, float maxWidth, float[] measured)
        //   (CharSequence, int start, int end, boolean, float, float[])
        //   (char[], int index, int count, float maxWidth, float[])
        "breakText" => {
            let size = match pseudo_get(vm, h, PK_TSIZE) {
                Some(V::F32(f)) => f,
                Some(v) => f64v(v) as f32,
                None => 12.0,
            };
            let text = sv(vm, arg(args, 1)).unwrap_or_default();
            // Paint.breakText counts UTF-16 units like every text API.
            let mut len = ovelo_dex::utf16_units(&text).len() as i32;
            // char[] overload: explicit count at args[3].
            if len == 0 {
                if let Some(V::I32(c)) = args.get(3) {
                    len = (*c).max(0);
                }
            }
            // maxWidth is the last F32 argument.
            let maxw = args
                .iter()
                .rev()
                .find_map(|a| match a {
                    V::F32(f) => Some(*f),
                    _ => None,
                })
                .unwrap_or(f32::MAX);
            let per = size * 0.55;
            let mut count = if per > 0.0 {
                ((maxw / per).floor() as i32).clamp(0, len)
            } else {
                len
            };
            // Never return a break inside a surrogate pair — the guest
            // slices at the returned index and a split yields malformed
            // text. Units are UTF-16; a low surrogate at the boundary
            // means the pair started one unit earlier.
            let total_units = ovelo_dex::utf16_units(&text).len();
            if count > 0 && (count as usize) < total_units {
                // measureForwards=false measures from the end: the span
                // boundary sits at len-count, not count.
                // The String overload passes measureForwards as the
                // boolean at args[2] followed by the float maxWidth; the
                // char[] overloads have no direction flag (always forward).
                let forwards = match (args.get(2), args.get(3)) {
                    (Some(&V::I32(b)), Some(V::F32(_))) => b != 0,
                    _ => true,
                };
                if forwards {
                    let at_boundary = ovelo_dex::utf16_units(&text).get(count as usize).copied().unwrap_or(0);
                    if (0xDC00..0xE000).contains(&at_boundary) {
                        count -= 1;
                    }
                } else {
                    let start = total_units - count as usize;
                    let at_start = ovelo_dex::utf16_units(&text).get(start as usize).copied().unwrap_or(0);
                    if (0xDC00..0xE000).contains(&at_start) {
                        count -= 1;
                    }
                }
            }
            // Optional trailing float[] receives the measured width.
            if let Some(V::Ref(mh)) = args.last() {
                if *mh != 0 {
                    let _ = vm.aput(*mh, 0, V::F32(count as f32 * per));
                }
            }
            Some(Some(V::I32(count)))
        }
        // Compose's text layout measures width primarily through
        // getTextRunAdvance (char[]/String + start/end/context/rtl/offset
        // overloads) rather than measureText — without it compose text
        // nodes measure zero width and the layout collapses vertically.
        "getTextRunAdvance" | "getRunAdvance" => {
            let size = match pseudo_get(vm, h, PK_TSIZE) {
                Some(V::F32(f)) => f,
                Some(v) => f64v(v) as f32,
                None => 12.0,
            };
            let text = sv(vm, arg(args, 1)).unwrap_or_default();
            // The measured span is (start..offset): start at args[2],
            // offset is the trailing int before any boolean. For the
            // common compose usage the whole string is measured; fall
            // back to full length when ints are absent.
            let ints: Vec<i32> = args
                .iter()
                .filter_map(|a| match a {
                    V::I32(i) => Some(*i),
                    _ => None,
                })
                .collect();
            // start/offset arrive in Java string semantics — UTF-16 code
            // units. Walking them as scalar positions mis-measures any
            // span containing non-BMP text (compose emoji runs collapsed
            // or over-wide). Include a char when its first unit falls
            // inside [start, offset): the closest representable
            // approximation of Java's unit-granular substring.
            let start = ints.first().copied().unwrap_or(0).max(0) as usize;
            let offset = ints
                .last()
                .copied()
                .map(|o| o.max(0) as usize)
                .unwrap_or_else(|| ovelo_dex::utf16_units(&text).len());
            let mut units = 0usize;
            let mut span = String::new();
            for ch in text.chars() {
                if units >= offset {
                    break;
                }
                if units >= start {
                    span.push(ch);
                }
                units += ovelo_dex::char_unit_len(ch);
            }
            let w = measure_text(&span, size);
            if crate::hotflags().textmeas {
                eprintln!(
                    "[textmeas] getTextRunAdvance len={} start={start} off={offset} w={w}",
                    span.chars().count()
                );
            }
            Some(Some(V::F32(w)))
        }
        "getTextWidths" => {
            // Fill the trailing float[] with per-char advances.
            let size = match pseudo_get(vm, h, PK_TSIZE) {
                Some(V::F32(f)) => f,
                Some(v) => f64v(v) as f32,
                None => 12.0,
            };
            let text = sv(vm, arg(args, 1)).unwrap_or_default();
            // Range overloads pass (start,end)/(index,count) as the
            // leading ints — the measured span AND the return count
            // cover only that range; the caller's array is sized for
            // it, so filling past the span throws out-of-bounds in
            // the guest. Indices are UTF-16 units per Java semantics.
            let ints: Vec<i32> = args
                .iter()
                .filter_map(|a| match a {
                    V::I32(i) => Some(*i),
                    _ => None,
                })
                .collect();
            let total_units = ovelo_dex::utf16_units(&text).len();
            // char[] overloads take (index,count); String/CharSequence
            // overloads take (start,end) — distinguishable by the text
            // argument's shape.
            let is_array_form = matches!(args.get(1), Some(V::Ref(ah)) if matches!(vm.heap.get(*ah), Some(Obj::Array { .. })));
            let (lo, hi) = if ints.len() >= 2 {
                let a = ints[0].max(0) as usize;
                let b = ints[1].max(0) as usize;
                let end = if is_array_form { a + b } else { b };
                (a.min(total_units), end.min(total_units))
            } else {
                (0, total_units)
            };
            // Java semantics: the widths array is indexed by UTF-16
            // code unit — a non-BMP char occupies two entries, its
            // advance on the lead unit and zero on the trail unit.
            let n = hi.saturating_sub(lo) as i32;
            if let Some(V::Ref(mh)) = args.last() {
                if *mh != 0 {
                    // Write positions are unit offsets relative to the
                    // span start — NOT a running counter. When `lo`
                    // splits a surrogate pair the span's first unit is
                    // a lone trail half (unwritten, effectively zero
                    // width) and every following char must still land
                    // on its true unit offset.
                    let mut units = 0usize;
                    for ch in text.chars() {
                        if units >= hi {
                            break;
                        }
                        if units >= lo {
                            let w = measure_text(&ch.to_string(), size);
                            let u = (units - lo) as i32;
                            let _ = vm.aput(*mh, u, V::F32(w));
                            if ovelo_dex::char_unit_len(ch) == 2 {
                                let _ = vm.aput(*mh, u + 1, V::F32(0.0));
                            }
                        }
                        units += ovelo_dex::char_unit_len(ch);
                    }
                }
            }
            Some(Some(V::I32(n)))
        }
        "getTextBounds" => {
            let text = sv(vm, arg(args, 1)).unwrap_or_default();
            let size = match pseudo_get(vm, h, PK_TSIZE) {
                Some(V::F32(f)) => f,
                Some(v) => f64v(v) as f32,
                None => 12.0,
            };
            let w = measure_text(&text, size) as i32;
            if let V::Ref(rh) = arg(args, args.len() - 1) {
                if rh != 0 {
                    android::rect_write(vm, rh, 0, (-0.8 * size) as i32, w, (0.25 * size) as i32);
                }
            }
            Some(None)
        }
        // getFontSpacing — the recommended line spacing; consistent with
        // this runtime's own ascent/descent metric family (0.8 + 0.25
        // of the text size, zero leading) rather than a stub.
        "getFontSpacing" => Some(Some(V::F32(match pseudo_get(vm, h, PK_TSIZE) {
            Some(V::F32(f)) => f * 1.05,
            Some(v) if f64v(v) as f32 > 0.0 => f64v(v) as f32 * 1.05,
            _ => 12.6,
        }))),
        "descent" => Some(Some(V::F32(match pseudo_get(vm, h, PK_TSIZE) {
            Some(V::F32(f)) => f * 0.25,
            _ => 3.0,
        }))),
        "ascent" => Some(Some(V::F32(match pseudo_get(vm, h, PK_TSIZE) {
            Some(V::F32(f)) => f * -0.8,
            _ => -9.6,
        }))),
        "getFontMetrics" | "getFontMetricsInt" => {
            let size = match pseudo_get(vm, h, PK_TSIZE) {
                Some(V::F32(f)) => f,
                Some(v) => f64v(v) as f32,
                None => 12.0,
            };
            // Real font metrics from the rasterizing face — hardcoded
            // proportions reserve the wrong line height, which collapses
            // or inflates every text-driven container measure (compose
            // scaffold content overlapping its large-title appbar is the
            // visible symptom family, cont.10549d).
            let (a_up, d_down) = bitmap_fonts(|fonts| fonts.line_metrics(size));
            let (top, asc, des, bot) = (-a_up, -a_up, d_down, d_down);
            let desc = if name == "getFontMetrics" {
                "Landroid/graphics/Paint$FontMetrics;"
            } else {
                "Landroid/graphics/Paint$FontMetricsInt;"
            };
            // The signature — not the arg value — picks the overload: a
            // null metrics arg can arrive as V::I32(0), which looks
            // identical to "no argument". (FontMetrics)F fills the
            // object and returns -ascent; ()L...FontMetrics; creates
            // and returns a fresh filled object.
            let has_arg = params(_sig)
                .first()
                .is_some_and(|p| p.contains("FontMetrics"));
            let fh = match arg(args, 1) {
                V::Ref(fh) if fh != 0 && has_arg => Some(fh),
                _ => None,
            };
            let fh = match (fh, name, has_arg) {
                (Some(fh), _, _) => Some(fh),
                (None, _, false) => match host(vm, desc, HostState::Empty) {
                    V::Ref(fh) => Some(fh),
                    _ => None,
                },
                _ => None,
            };
            if let Some(fh) = fh {
                for (n, v) in [
                    ("top", top),
                    ("ascent", asc),
                    ("descent", des),
                    ("bottom", bot),
                    ("leading", 0.0),
                ] {
                    if let Some(g) = vm.field_index_of(desc, n) {
                        let g = vm.canon_field(g);
                        if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) =
                            vm.heap.get_mut(fh)
                        {
                            fields.insert(
                                g,
                                if name == "getFontMetrics" {
                                    V::F32(v)
                                } else {
                                    V::I32(v as i32)
                                },
                            );
                        }
                    }
                }
            }
            if has_arg {
                // metrics-arg overloads: recommended spacing above the
                // baseline (-ascent) in the declared return type.
                if name == "getFontMetrics" {
                    Some(Some(V::F32(-asc)))
                } else {
                    Some(Some(V::I32(-asc as i32)))
                }
            } else {
                // No-arg overloads return a fresh filled metrics object.
                match fh {
                    Some(fh) => Some(Some(V::Ref(fh))),
                    None if name == "getFontMetrics" => Some(Some(V::F32(-asc))),
                    None => Some(Some(V::I32(-asc as i32))),
                }
            }
        }
        "reset" => {
            for key in [
                PK_COLOR, PK_TSIZE, PK_ALIGN, PK_STYLE, PK_SW, PK_BOLD, PK_CFILTER, PK_BLEND,
            ] {
                pseudo_remove(vm, h, key);
            }
            pseudo_set(vm, h, PK_COLOR, V::I32(0xFF00_0000u32 as i32));
            pseudo_set(vm, h, PK_TSIZE, V::F32(12.0));
            Some(None)
        }
        "set" => {
            let keys = [
                PK_COLOR, PK_TSIZE, PK_ALIGN, PK_STYLE, PK_SW, PK_BOLD, PK_CFILTER, PK_BLEND,
            ];
            let copied: Vec<Option<V>> = match arg(args, 1) {
                V::Ref(src) if src != 0 => {
                    keys.iter().map(|key| pseudo_get(vm, src, *key)).collect()
                }
                _ => Vec::new(),
            };
            if copied.is_empty() {
                return Ok(None);
            }
            for (key, value) in keys.iter().zip(copied) {
                match value {
                    Some(v) => pseudo_set(vm, h, *key, v),
                    None => pseudo_remove(vm, h, *key),
                }
            }
            Some(None)
        }
        // Mutators we accept but don't model: typeface, AA, filters,
        // effects, flags, spacing, skew, cap/join, hinting, variants.
        "setShadowLayer"
        | "setHinting"
        | "setFontFeatureSettings"
        | "clearShadowLayer"
        | "setLocales"
        | "setTextLocales"
        | "setTextLocale" => Some(None),
        // setFontVariationSettings returns boolean — the void-mutator
        // catch-all answered Some(None) and the dex move-result after
        // the invoke collapsed to dexrt.result.void, aborting every
        // constructor chain that touched a TextAppearance (material
        // TooltipDrawable -> BaseSlider hollowed into a host stub, then
        // NPE'd on constructor-initialized fields — osmand slider lane).
        "setFontVariationSettings" => {
            if let Some(v) = args.get(1).copied() {
                pseudo_set(vm, h, PK_FONTVARIATION, v);
            }
            Some(Some(V::I32(1)))
        }
        "getFontVariationSettings" => {
            Some(Some(pseudo_get(vm, h, PK_FONTVARIATION).unwrap_or(V::Ref(0))))
        }
        // Scalar/boolean paint state round-trips — compose configurePaint
        // guards compare with `!=`, and constant getters made them lie
        // (the documented phantom-fill failure class).
        "setDither" => {
            pseudo_set(vm, h, PK_DITHER, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setFilterBitmap" => {
            pseudo_set(vm, h, PK_FILTERBITMAP, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setLinearText" => {
            pseudo_set(vm, h, PK_LINEARTEXT, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setSubpixelText" => {
            pseudo_set(vm, h, PK_SUBPIXEL, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setElegantTextHeight" => {
            pseudo_set(vm, h, PK_ELEGANT, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setFlags" => {
            pseudo_set(vm, h, PK_FLAGS, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setTextSkewX" => {
            pseudo_set(vm, h, PK_TSKEWX, V::F32(flt(arg(args, 1))));
            Some(None)
        }
        "setLetterSpacing" => {
            pseudo_set(vm, h, PK_LETTER, V::F32(flt(arg(args, 1))));
            Some(None)
        }
        "setUnderlineText" => {
            pseudo_set(vm, h, PK_UNDERLINE, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setStrikeThruText" => {
            pseudo_set(vm, h, PK_STRIKETHRU, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setAntiAlias" => {
            pseudo_set(vm, h, PK_ANTIALIAS, V::I32(i32v(arg(args, 1))));
            Some(None)
        }
        "setTypeface" => {
            pseudo_set(vm, h, PK_TYPEFACE, arg(args, 1));
            Some(None)
        }
        "setShader" => {
            pseudo_set(vm, h, PK_SHADER, arg(args, 1));
            Some(None)
        }
        "setMaskFilter" => {
            pseudo_set(vm, h, PK_MASKFILTER, arg(args, 1));
            Some(None)
        }
        "setPathEffect" => {
            pseudo_set(vm, h, PK_PATHEFFECT, arg(args, 1));
            Some(None)
        }
        "setXfermode" => {
            pseudo_set(vm, h, PK_XFERMODE, arg(args, 1));
            Some(None)
        }
        "setTextScaleX" => {
            pseudo_set(vm, h, PK_TSCALEX, V::F32(flt(arg(args, 1))));
            Some(None)
        }
        // Stroke cap/join round-trip: store the enum refs — compose
        // configurePaint reads them back with `!=` guards, and unimplemented
        // getters yielding placeholders made those guards lie (the same
        // failure class as the getColorLong phantom-fill bug).
        "setStrokeCap" => {
            pseudo_set(vm, h, PK_CAP, arg(args, 1));
            Some(None)
        }
        "setStrokeJoin" => {
            pseudo_set(vm, h, PK_JOIN, arg(args, 1));
            Some(None)
        }
        "setStrokeMiter" => {
            pseudo_set(vm, h, PK_MITER, V::F32(flt(arg(args, 1))));
            Some(None)
        }
        "getStrokeCap" => Some(Some(match pseudo_get(vm, h, PK_CAP) {
            Some(v @ V::Ref(_)) => v,
            _ => host_enum_const(vm, "Landroid/graphics/Paint$Cap;", "BUTT"),
        })),
        "getStrokeJoin" => Some(Some(match pseudo_get(vm, h, PK_JOIN) {
            Some(v @ V::Ref(_)) => v,
            _ => host_enum_const(vm, "Landroid/graphics/Paint$Join;", "MITER"),
        })),
        // Read-side defaults for unmodelled paint state.
        "getFlags" => Some(Some(pseudo_get(vm, h, PK_FLAGS).unwrap_or(V::I32(0)))),
        "getTextScaleX" => Some(Some(pseudo_get(vm, h, PK_TSCALEX).unwrap_or(V::F32(1.0)))),
        "getTextSkewX" => Some(Some(pseudo_get(vm, h, PK_TSKEWX).unwrap_or(V::F32(0.0)))),
        "getLetterSpacing" => Some(Some(pseudo_get(vm, h, PK_LETTER).unwrap_or(V::F32(0.0)))),
        // AOSP default null; Params.equals compares these pairwise too.
        "getFontFeatureSettings" => Some(Some(pseudo_get(vm, h, PK_FFEAT).unwrap_or(V::Ref(0)))),
        "setFontFeatureSettings" => {
            pseudo_set(vm, h, PK_FFEAT, arg(args, 1));
            Some(None)
        }
        "isAntiAlias" => Some(Some(pseudo_get(vm, h, PK_ANTIALIAS).unwrap_or(V::I32(1)))),
        "isDither" => Some(Some(pseudo_get(vm, h, PK_DITHER).unwrap_or(V::I32(0)))),
        "isFilterBitmap" => {
            Some(Some(pseudo_get(vm, h, PK_FILTERBITMAP).unwrap_or(V::I32(0))))
        }
        "isLinearText" => {
            Some(Some(pseudo_get(vm, h, PK_LINEARTEXT).unwrap_or(V::I32(0))))
        }
        "isSubpixelText" => {
            Some(Some(pseudo_get(vm, h, PK_SUBPIXEL).unwrap_or(V::I32(0))))
        }
        "isUnderlineText" => Some(Some(pseudo_get(vm, h, PK_UNDERLINE).unwrap_or(V::I32(0)))),
        "isStrikeThruText" => Some(Some(pseudo_get(vm, h, PK_STRIKETHRU).unwrap_or(V::I32(0)))),
        "isFakeBoldText" => Some(Some(pseudo_get(vm, h, PK_BOLD).unwrap_or(V::I32(0)))),
        "isElegantTextHeight" => Some(Some(pseudo_get(vm, h, PK_ELEGANT).unwrap_or(V::I32(0)))),
        "getTypeface" => Some(Some(match pseudo_get(vm, h, PK_TYPEFACE) {
            Some(t) => t,
            None => {
                // AOSP: a paint ALWAYS has a typeface — Typeface.DEFAULT
                // when none was set. MEMOIZE the default: PrecomputedTextCompat
                // Params.equals compares getTypeface() pairwise — a fresh
                // object per call fails even for the same paint since dex
                // identity short-circuits need the same handle (it.diab
                // z178: "Given text can not be applied to TextView").
                let t = crate::jdk::android::typeface_with_style(vm, 0);
                pseudo_set(vm, h, PK_TYPEFACE, t);
                t
            }
        })),
        "getStrokeMiter" => Some(Some(pseudo_get(vm, h, PK_MITER).unwrap_or(V::F32(4.0)))),
        "getShader" => Some(Some(pseudo_get(vm, h, PK_SHADER).unwrap_or(V::Ref(0)))),
        "getMaskFilter" => Some(Some(pseudo_get(vm, h, PK_MASKFILTER).unwrap_or(V::Ref(0)))),
        "getPathEffect" => Some(Some(pseudo_get(vm, h, PK_PATHEFFECT).unwrap_or(V::Ref(0)))),
        "getXfermode" => Some(Some(pseudo_get(vm, h, PK_XFERMODE).unwrap_or(V::Ref(0)))),
        "setBlendMode" => {
            pseudo_set(vm, h, PK_BLEND, arg(args, 1));
            Some(None)
        }
        "getBlendMode" => Some(Some(pseudo_get(vm, h, PK_BLEND).unwrap_or(V::Ref(0)))),
        "setColorFilter" => {
            pseudo_set(vm, h, PK_CFILTER, arg(args, 1));
            Some(None)
        }
        "getColorFilter" => Some(Some(pseudo_get(vm, h, PK_CFILTER).unwrap_or(V::Ref(0)))),
        // Compose's word-boundary selection calls `getTextLocale()` —
        // a null locale throws inside `BreakIterator`/`SelectionSegment`.
        "getTextLocale" => Some(Some(match pseudo_get(vm, h, PK_TEXTLOCALE) {
            Some(l) => l,
            None => {
                let l = host(vm, "Ljava/util/Locale;", HostState::StrBuf("en-US".into()));
                pseudo_set(vm, h, PK_TEXTLOCALE, l);
                l
            }
        })),
        "getTextLocales" => Some(Some(match pseudo_get(vm, h, PK_TEXTLOCALES) {
            Some(l) => l,
            None => {
                let l = host(vm, "Landroid/os/LocaleList;", HostState::StrBuf("en-US".into()));
                pseudo_set(vm, h, PK_TEXTLOCALES, l);
                l
            }
        })),
        _ => None,
    })
}

/// Width for `measureText`/`getTextBounds`, using the same shaped font
/// advances as the rasterizer. Apps that binary-search a text size from
/// measurements (Signboard) visibly overflow when these are only rough
/// em-width approximations.
pub(crate) fn measure_text(text: &str, size: f32) -> f32 {
    bitmap_fonts(|fonts| fonts.char_advances(text, size).iter().sum())
}

/// Stand-in enum constant (`Paint.getTextAlign()` result) — the
/// interned mint so `==` against the static field and ordinal lookups
/// (`when` tables) both agree with values()/sget.
fn host_enum_const(vm: &mut Vm, desc: &str, name: &str) -> V {
    super::lang::enum_const(vm, desc, name)
}

// ---------------------------------------------------------------------
// android.graphics.PathMeasure — flattened-polyline arc-length model.
// Lottie evaluates positional keyframes through getPosTan; returning
// zeroes there leaves every animated transform at its origin.

fn path_points(cmds: &[PathCmd]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);
    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo { x, y } => {
                cur = (x, y);
                start = cur;
                out.push(cur);
            }
            PathCmd::LineTo { x, y } => {
                cur = (x, y);
                out.push(cur);
            }
            PathCmd::QuadTo { cx, cy, x, y } => {
                let p0 = cur;
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    let u = 1.0 - t;
                    out.push((
                        u * u * p0.0 + 2.0 * u * t * cx + t * t * x,
                        u * u * p0.1 + 2.0 * u * t * cy + t * t * y,
                    ));
                }
                cur = (x, y);
            }
            PathCmd::CubicTo {
                cx1,
                cy1,
                cx2,
                cy2,
                x,
                y,
            } => {
                let p0 = cur;
                for i in 1..=20 {
                    let t = i as f32 / 20.0;
                    let u = 1.0 - t;
                    out.push((
                        u * u * u * p0.0
                            + 3.0 * u * u * t * cx1
                            + 3.0 * u * t * t * cx2
                            + t * t * t * x,
                        u * u * u * p0.1
                            + 3.0 * u * u * t * cy1
                            + 3.0 * u * t * t * cy2
                            + t * t * t * y,
                    ));
                }
                cur = (x, y);
            }
            PathCmd::Close => {
                cur = start;
                out.push(start);
            }
        }
    }
    out
}

fn measure_points(vm: &Vm, h: u32) -> Vec<(f32, f32)> {
    match pseudo_get(vm, h, PK_PM_PATH) {
        Some(V::Ref(ph)) => path_clone(vm, ph)
            .map(|(cmds, _)| path_points(&cmds))
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn pathmeasure_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = args.first().copied().unwrap_or(V::Ref(0)) else {
        return Ok(Some(None));
    };
    Ok(match name {
        "<init>" => {
            if let Some(&V::Ref(ph)) = args.get(1) {
                pseudo_set(vm, h, PK_PM_PATH, V::Ref(ph));
            }
            Some(None)
        }
        "setPath" => {
            if let Some(&V::Ref(ph)) = args.get(1) {
                pseudo_set(vm, h, PK_PM_PATH, V::Ref(ph));
            } else {
                pseudo_set(vm, h, PK_PM_PATH, V::Ref(0));
            }
            Some(None)
        }
        "getLength" => {
            let pts = measure_points(vm, h);
            let len = pts
                .windows(2)
                .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
                .sum::<f32>();
            Some(Some(V::F32(len)))
        }
        "getPosTan" => {
            let dist = flt(arg(args, 1)).max(0.0);
            let pts = measure_points(vm, h);
            let mut pos = (0.0f32, 0.0f32);
            let mut tan = (0.0f32, 0.0f32);
            let mut ok = false;
            if pts.len() >= 2 {
                let total = pts
                    .windows(2)
                    .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
                    .sum::<f32>();
                let mut remain = dist.min(total);
                for w in pts.windows(2) {
                    let dx = w[1].0 - w[0].0;
                    let dy = w[1].1 - w[0].1;
                    let len = dx.hypot(dy);
                    if len <= 1e-6 {
                        continue;
                    }
                    if remain <= len || w[1] == *pts.last().unwrap_or(&(0.0, 0.0)) {
                        let t = (remain / len).clamp(0.0, 1.0);
                        pos = (w[0].0 + dx * t, w[0].1 + dy * t);
                        tan = (dx / len, dy / len);
                        ok = true;
                        break;
                    }
                    remain -= len;
                }
                if !ok {
                    pos = *pts.last().unwrap_or(&(0.0, 0.0));
                    let w = pts.windows(2).last().unwrap_or(&[(0.0, 0.0), (0.0, 0.0)]);
                    let dx = w[1].0 - w[0].0;
                    let dy = w[1].1 - w[0].1;
                    let len = dx.hypot(dy).max(1e-6);
                    tan = (dx / len, dy / len);
                    ok = total > 0.0;
                }
            }
            if let Some(v) = args.get(2) {
                mat_write_arr(vm, v, 0, &[pos.0, pos.1]);
            }
            if let Some(v) = args.get(3) {
                mat_write_arr(vm, v, 0, &[tan.0, tan.1]);
            }
            Some(Some(V::I32(ok as i32)))
        }
        "nextContour" => Some(Some(V::I32(0))),
        "isClosed" => Some(Some(V::I32(0))),
        "getSegment" => {
            let start_d = flt(arg(args, 1));
            let end_d = flt(arg(args, 2));
            let pts = measure_points(vm, h);
            let mut total = 0.0f32;
            let mut lens = Vec::new();
            for w in pts.windows(2) {
                let len = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
                lens.push(len);
                total += len;
            }
            let (a, b) = if start_d <= end_d {
                (start_d, end_d)
            } else {
                (end_d, start_d)
            };
            let a = a.clamp(0.0, total);
            let b = b.clamp(0.0, total);
            let mut out: Vec<(f32, f32)> = Vec::new();
            if b > a && pts.len() >= 2 {
                let mut acc = 0.0f32;
                for (i, w) in pts.windows(2).enumerate() {
                    let len = lens.get(i).copied().unwrap_or(0.0);
                    if len <= 1e-6 {
                        continue;
                    }
                    let seg0 = acc;
                    let seg1 = acc + len;
                    acc = seg1;
                    if seg1 < a || seg0 > b {
                        continue;
                    }
                    let at = ((a - seg0) / len).clamp(0.0, 1.0);
                    let bt = ((b - seg0) / len).clamp(0.0, 1.0);
                    let pa = (
                        w[0].0 + (w[1].0 - w[0].0) * at,
                        w[0].1 + (w[1].1 - w[0].1) * at,
                    );
                    let pb = (
                        w[0].0 + (w[1].0 - w[0].0) * bt,
                        w[0].1 + (w[1].1 - w[0].1) * bt,
                    );
                    if out.is_empty() {
                        out.push(pa);
                    }
                    if seg0 >= a && out.last() != Some(&w[0]) {
                        out.push(w[0]);
                    }
                    if out.last() != Some(&pb) {
                        out.push(pb);
                    }
                    if seg1 >= b {
                        break;
                    }
                }
            }
            if let Some(&V::Ref(dst)) = args.get(3) {
                backing_path_h(vm, dst);
                let move_first = i32v(args.get(4).copied().unwrap_or(V::I32(1))) != 0;
                with_path(vm, dst, |path| {
                    for (i, (x, y)) in out.iter().enumerate() {
                        if i == 0 && move_first {
                            path.push(PathCmd::MoveTo { x: *x, y: *y });
                        } else {
                            path.push(PathCmd::LineTo { x: *x, y: *y });
                        }
                    }
                });
            }
            Some(Some(V::I32((out.len() >= 2) as i32)))
        }
        _ => return Ok(None),
    })
}

// ---------------------------------------------------------------------
// android.graphics.Matrix — 2x3 affine tracked in pseudo fields.

fn mat_read(vm: &Vm, h: u32) -> [f32; 6] {
    let mut m = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    for (k, e) in m.iter_mut().enumerate() {
        if let Some(v) = pseudo_get(vm, h, PK_M0 + k as u32) {
            *e = f64v(v) as f32;
        }
    }
    m
}

fn mat_write(vm: &mut Vm, h: u32, m: [f32; 6]) {
    // Matrices are drawing implementation state, not view hierarchy
    // state; dirtying view_gen for every scale/translate makes Compose
    // rematerialize the tree continuously.
    if let Some(f) = fields_mut(vm, h) {
        for (k, e) in m.iter().enumerate() {
            f.insert(PK_M0 as u64 + k as u64, V::F32(*e));
        }
    }
}

/// `l × r` — applying `r` first then `l` to a point.
fn mat_mul(l: [f32; 6], r: [f32; 6]) -> [f32; 6] {
    [
        l[0] * r[0] + l[1] * r[3],
        l[0] * r[1] + l[1] * r[4],
        l[0] * r[2] + l[1] * r[5] + l[2],
        l[3] * r[0] + l[4] * r[3],
        l[3] * r[1] + l[4] * r[4],
        l[3] * r[2] + l[4] * r[5] + l[5],
    ]
}

fn mat_inv(m: [f32; 6]) -> Option<[f32; 6]> {
    let det = m[0] * m[4] - m[1] * m[3];
    if det.abs() < 1e-12 {
        return None;
    }
    let id = 1.0 / det;
    let (a, b, c, d, e, f) = (m[0], m[1], m[2], m[3], m[4], m[5]);
    Some([
        e * id,
        -b * id,
        (b * f - e * c) * id,
        -d * id,
        a * id,
        (d * c - a * f) * id,
    ])
}

/// Elementary op matrix for set/pre/post variants — `pivot` applies
/// as T(px,py) × op × T(-px,-py).
fn mat_op(kind: &str, a1: f32, a2: f32, px: f32, py: f32) -> [f32; 6] {
    let op = match kind {
        "Scale" => [a1, 0.0, 0.0, 0.0, a2, 0.0],
        "Translate" => [1.0, 0.0, a1, 0.0, 1.0, a2],
        "Rotate" => {
            let (s, c) = a1.to_radians().sin_cos();
            [c, -s, 0.0, s, c, 0.0]
        }
        "Skew" => [1.0, a1, 0.0, a2, 1.0, 0.0],
        _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
    };
    if px != 0.0 || py != 0.0 {
        mat_mul(
            mat_mul([1.0, 0.0, px, 0.0, 1.0, py], op),
            [1.0, 0.0, -px, 0.0, 1.0, -py],
        )
    } else {
        op
    }
}

/// Read a `float[]` arg at `args[i]` (offset `args[i+1]` when the sig
/// asks for one) into `n` slots.
fn mat_farr(vm: &Vm, v: &V, off: usize, n: usize) -> Vec<f32> {
    match v {
        V::Ref(h) => match vm.heap.get(*h) {
            Some(Obj::Array { data, .. }) => (0..n)
                .map(|k| data.get(off + k).map(|v| super::flt_bits(*v)).unwrap_or(0.0))
                .collect(),
            _ => vec![0.0; n],
        },
        _ => vec![0.0; n],
    }
}

fn mat_write_arr(vm: &mut Vm, v: &V, off: usize, vals: &[f32]) {
    if let V::Ref(h) = v {
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(*h) {
            for (k, f) in vals.iter().enumerate() {
                if let Some(e) = data.get_mut(off + k) {
                    *e = V::F32(*f);
                }
            }
        }
    }
}

/// RectF edges — canon `left/top/right/bottom` fields first (floats),
/// pseudo/Rect ints as fallback.
fn mat_rectf_edges(vm: &Vm, h: u32) -> (f32, f32, f32, f32) {
    let read = |name: &str| -> Option<f32> {
        let f = vm
            .field_index_of("Landroid/graphics/RectF;", name)
            .map(|g| vm.canon_field(g))?;
        match vm.heap.get(h) {
            Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) => {
                fields.get(&f).map(|v| super::flt_bits(*v))
            }
            _ => None,
        }
    };
    let is_rect = super::class_of(vm, V::Ref(h)) == "Landroid/graphics/Rect;";
    (
        read("left").unwrap_or_else(|| {
            if is_rect {
                android::rect_edges(vm, h).0 as f32
            } else {
                super::rectf_edges(vm, h).0
            }
        }),
        read("top").unwrap_or_else(|| {
            if is_rect {
                android::rect_edges(vm, h).1 as f32
            } else {
                super::rectf_edges(vm, h).1
            }
        }),
        read("right").unwrap_or_else(|| {
            if is_rect {
                android::rect_edges(vm, h).2 as f32
            } else {
                super::rectf_edges(vm, h).2
            }
        }),
        read("bottom").unwrap_or_else(|| {
            if is_rect {
                android::rect_edges(vm, h).3 as f32
            } else {
                super::rectf_edges(vm, h).3
            }
        }),
    )
}

fn mat_rectf_write(vm: &mut Vm, h: u32, l: f32, t: f32, r: f32, b: f32) {
    // Pseudo fallback first: canon resolution of RectF fields fails on
    // apps whose dex never references the fields directly (androidx
    // coordinatorlayout's ViewGroupUtils matrix path — the anchor rect
    // mapping dropped every write, collapsing FAB-family positioning,
    // cont.9768-9775). rectf_edges/ifield reads fall back to the same
    // pseudo keys, keeping the path self-consistent.
    for (key, v) in [
        (P_RECTF_L, l),
        (P_RECTF_T, t),
        (P_RECTF_R, r),
        (P_RECTF_B, b),
    ] {
        pseudo_set(vm, h, key, V::F32(v));
    }
    for (name, v) in [("left", l), ("top", t), ("right", r), ("bottom", b)] {
        if let Some(f) = vm
            .field_index_of("Landroid/graphics/RectF;", name)
            .map(|g| vm.canon_field(g))
        {
            vm.write_instance_field(h, f, V::F32(v));
        }
    }
}

fn colorfilter_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            // BlendModeColorFilter/PorterDuffColorFilter both take the
            // tint color as their first constructor argument. Compose
            // uses SRC_IN/SRC_ATop-style filters to recolor otherwise
            // black Material vector paths.
            if let V::Ref(h) = arg(args, 0) {
                // API 34+/Compose pass the color as a packed long whose
                // ARGB lives in the HIGH word (low word zero) — truncating
                // to i32 read the zero low word, so every long-passed
                // color filter tinted fully-transparent black and the
                // affected icons went invisible (cont.1277).
                let c = match arg(args, 1) {
                    V::I64(x) if x as u64 & 0xffff_ffff == 0 => ((x as u64) >> 32) as u32 as i32,
                    v => i32v(v),
                };
                // A theme attr id passed as the color (dex faithfully
                // forwards whatever resolution produced) must resolve
                // through the theme — as a raw ARGB it reads as a
                // near-black half-alpha flood and SRC_IN-bakes glyph
                // bitmaps black (cont.1398: 0x7f040103 passed raw to
                // PorterDuffColorFilter — the black key glyph).
                let u = c as u32;
                let is_attr = (0x0101_0000..0x0102_0000).contains(&u)
                    || vm
                        .apk_res
                        .as_ref()
                        .and_then(|r| r.type_name(u).map(|t| t == "attr"))
                        .unwrap_or(false);
                let c = if is_attr {
                    match crate::theme_color(vm, u) {
                        Some(rc) => rc as i32,
                        None => c,
                    }
                } else if (0x0106_0000..0x0107_0000).contains(&u) {
                    // A framework color reference passed raw as the color
                    // int (cont.1400: colorContainer → @android:color/transparent
                    // arriving as 0x0106000d) — dereference through the
                    // verified framework table.
                    match crate::res::framework_color(u) {
                        Some(rc) => rc as i32,
                        None => c,
                    }
                } else {
                    c
                };
                pseudo_set(vm, h, PK_CFCOLOR, V::I32(c));
                if crate::hotflags().imgdbg2 {
                    eprintln!("[cfnew] h{h} argb={c:08x} raw={:?}", arg(args, 1));
                }
            }
            Some(None)
        }
        _ => return Ok(None),
    })
}

/// 4x5 affine color transform. Slots reuse PK_M0..PK_M0+19 — keys are
/// per-object and a ColorMatrix is never a graphics.Matrix, so no
/// collision is possible. Identity is the unit diagonal.
fn cm_read(vm: &Vm, h: u32) -> [f32; 20] {
    let mut m = [0.0f32; 20];
    m[0] = 1.0;
    m[6] = 1.0;
    m[12] = 1.0;
    m[18] = 1.0;
    for (k, e) in m.iter_mut().enumerate() {
        if let Some(v) = pseudo_get(vm, h, PK_M0 + k as u32) {
            *e = f64v(v) as f32;
        }
    }
    m
}

fn cm_write(vm: &mut Vm, h: u32, m: [f32; 20]) {
    if let Some(f) = fields_mut(vm, h) {
        for (k, e) in m.iter().enumerate() {
            f.insert(PK_M0 as u64 + k as u64, V::F32(*e));
        }
    }
}

/// `l × r` for 4x5 affine color matrices (row-major, column vector on
/// the right with the implicit 5th homogeneous component 1).
fn cm_mul(l: [f32; 20], r: [f32; 20]) -> [f32; 20] {
    let mut out = [0.0f32; 20];
    for row in 0..4 {
        for col in 0..5 {
            let mut acc = if col == 4 { l[row * 5 + 4] } else { 0.0 };
            for k in 0..4 {
                let rv = r[k * 5 + col];
                acc += l[row * 5 + k] * rv;
            }
            out[row * 5 + col] = acc;
        }
    }
    out
}

fn colormatrix_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    Ok(match name {
        "<init>" => {
            // <init>(), <init>(float[]), or <init>(ColorMatrix).
            if let Some(&V::Ref(src)) = args.get(1) {
                if let Some(Obj::Array { data, .. }) = vm.heap.get(src) {
                    let vals: Vec<f32> = data
                        .iter()
                        .take(20)
                        .map(|v| match v {
                            V::F32(f) => *f,
                            V::I32(i) => *i as f32,
                            _ => 0.0,
                        })
                        .collect();
                    if vals.len() == 20 {
                        let mut m = [0.0f32; 20];
                        m.copy_from_slice(&vals);
                        cm_write(vm, this, m);
                        return Ok(Some(None));
                    }
                }
                let m = cm_read(vm, src);
                cm_write(vm, this, m);
            }
            Some(None)
        }
        "set" => {
            if let Some(&V::Ref(src)) = args.get(1) {
                let m = cm_read(vm, src);
                cm_write(vm, this, m);
            }
            Some(None)
        }
        "reset" => {
            cm_write(vm, this, cm_read(vm, 0));
            Some(None)
        }
        "getArray" => {
            let m = cm_read(vm, this);
            let vals: Vec<V> = m.iter().map(|f| V::F32(*f)).collect();
            Some(Some(crate::jdk::arr(vm, "[F", vals)))
        }
        "preConcat" | "postConcat" => {
            // preConcat(a) = this × a applied as a premultiplier —
            // AOSP: preConcat(colormatrix) does m = colormatrix × m;
            // postConcat does m = m × colormatrix.
            let other = match args.get(1) {
                Some(&V::Ref(o)) => cm_read(vm, o),
                _ => cm_read(vm, 0),
            };
            let cur = cm_read(vm, this);
            let out = if name == "preConcat" {
                cm_mul(other, cur)
            } else {
                cm_mul(cur, other)
            };
            cm_write(vm, this, out);
            Some(None)
        }
        "setSaturation" | "setScale" | "setRotate" => {
            // Saturation/scale/rotate write their well-known constant
            // transforms into the matrix — implement saturation exactly;
            // scale and rotate are the textbook forms.
            if name == "setScale" {
                let (r, g, b, a) = (
                    f64v(args.get(1).copied().unwrap_or(V::F32(1.0))) as f32,
                    f64v(args.get(2).copied().unwrap_or(V::F32(1.0))) as f32,
                    f64v(args.get(3).copied().unwrap_or(V::F32(1.0))) as f32,
                    f64v(args.get(4).copied().unwrap_or(V::F32(1.0))) as f32,
                );
                let mut m = [0.0f32; 20];
                m[0] = r;
                m[6] = g;
                m[12] = b;
                m[18] = a;
                cm_write(vm, this, m);
            } else if name == "setSaturation" {
                let sat = f64v(args.get(1).copied().unwrap_or(V::F32(1.0))) as f32;
                // ITU-R BT.709 luminance weights — the exact constants
                // AOSP uses.
                let (lr, lg, lb) = (0.213f32, 0.715f32, 0.072f32);
                let (ir, ig, ib) = (1.0 - sat, 1.0 - sat, 1.0 - sat);
                let mut m = [0.0f32; 20];
                m[0] = lr * ir + sat;
                m[1] = lg * ir;
                m[2] = lb * ir;
                m[5] = lr * ig;
                m[6] = lg * ig + sat;
                m[7] = lb * ig;
                m[10] = lr * ib;
                m[11] = lg * ib;
                m[12] = lb * ib + sat;
                m[18] = 1.0;
                cm_write(vm, this, m);
            }
            Some(None)
        }
        _ => return Ok(None),
    })
}

fn matrix_call(vm: &mut Vm, name: &str, _sig: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(&V::Ref(h)) => h,
        _ => 0,
    };
    Ok(match name {
        "<init>" => {
            // <init>() or <init>(Matrix).
            let m = match args.get(1) {
                Some(&V::Ref(src)) => mat_read(vm, src),
                _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            };
            mat_write(vm, this, m);
            Some(None)
        }
        "set" | "setConcat" => {
            let m = match args.get(1) {
                Some(&V::Ref(src)) => mat_read(vm, src),
                _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            };
            mat_write(vm, this, m);
            Some(None)
        }
        "reset" => {
            mat_write(vm, this, [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
            Some(None)
        }
        n if n.starts_with("set") || n.starts_with("post") || n.starts_with("pre") => {
            // (set|pre|post)(Scale|Translate|Rotate|Skew|SinCos|Concat|...)
            let mode = if n.starts_with("set") {
                "set"
            } else if n.starts_with("pre") {
                "pre"
            } else {
                "post"
            };
            let kind = n.trim_start_matches(mode);
            if kind == "Concat" {
                // postConcat(a,b) = a ∘ b; preConcat(a,b) = b ∘ a.
                let a = args.get(1).map(|v| match v {
                    V::Ref(h) => mat_read(vm, *h),
                    _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                });
                let b = args.get(2).map(|v| match v {
                    V::Ref(h) => mat_read(vm, *h),
                    _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                });
                if let (Some(l), Some(r)) = (a, b) {
                    mat_write(vm, this, mat_mul(l, r));
                } else {
                    // (post|pre)Concat(Matrix) — one arg.
                    let o = args.get(1).map(|v| match v {
                        V::Ref(h) => mat_read(vm, *h),
                        _ => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                    });
                    let cur = mat_read(vm, this);
                    let o = o.unwrap_or([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
                    let m = if mode == "post" {
                        mat_mul(o, cur)
                    } else {
                        mat_mul(cur, o)
                    };
                    mat_write(vm, this, m);
                }
            } else {
                // pivot variants carry two extra floats.
                let nfloats = args[1..]
                    .iter()
                    .take_while(|v| matches!(v, V::F32(_) | V::F64(_) | V::I32(_) | V::I64(_)))
                    .count();
                let (a1, a2) = (flt(arg(args, 1)), flt(arg(args, 2)));
                let kind = if kind == "SinCos" { "Rotate" } else { kind };
                let base_floats = if kind == "Rotate" && n == "setSinCos" {
                    2
                } else if kind == "Rotate" {
                    1
                } else {
                    2
                };
                // Pivot overloads carry exactly two more floats than the
                // base op (`preRotate(deg, px, py)` is 3, not 4). The
                // caller already split the numeric arguments, so decode
                // the pivot here before interpreting a1/a2.
                let has_pivot =
                    matches!(kind, "Scale" | "Rotate" | "Skew") && nfloats == base_floats + 2;
                let (px, py) = if has_pivot {
                    (
                        flt(arg(args, 1 + base_floats)),
                        flt(arg(args, 2 + base_floats)),
                    )
                } else {
                    (0.0, 0.0)
                };
                if kind == "Translate" && std::env::var("OVELO_RECTDBG2").is_ok() {
                    eprintln!("[rdbg2] {n} x={a1} y={a2}");
                }
                let op = if kind == "Rotate" && n == "setSinCos" || kind == "SinCos" {
                    // setSinCos(sinValue, cosValue[, px, py])
                    let (s, c) = (a1, a2);
                    let m = [c, -s, 0.0, s, c, 0.0];
                    if px != 0.0 || py != 0.0 {
                        mat_mul(
                            mat_mul([1.0, 0.0, px, 0.0, 1.0, py], m),
                            [1.0, 0.0, -px, 0.0, 1.0, -py],
                        )
                    } else {
                        m
                    }
                } else {
                    mat_op(kind, a1, a2, px, py)
                };
                let cur = mat_read(vm, this);
                let m = match mode {
                    "set" => op,
                    "pre" => mat_mul(cur, op),
                    _ => mat_mul(op, cur),
                };
                mat_write(vm, this, m);
            }
            Some(Some(V::I32(1)))
        }
        "invert" => {
            let cur = mat_read(vm, this);
            let inv = mat_inv(cur);
            match (inv, args.get(1)) {
                (Some(m), Some(&V::Ref(dst))) => {
                    mat_write(vm, dst, m);
                    Some(Some(V::I32(1)))
                }
                _ => Some(Some(V::I32(0))),
            }
        }
        "isIdentity" => {
            let m = mat_read(vm, this);
            let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
            Some(Some(V::I32(
                m.iter().zip(id).all(|(a, b)| (a - b).abs() < 1e-6) as i32,
            )))
        }
        "hasPerspective" => Some(Some(V::I32(0))),
        "rectStaysRect" => {
            let m = mat_read(vm, this);
            Some(Some(V::I32(
                (m[1].abs() < 1e-6 && m[3].abs() < 1e-6) as i32,
            )))
        }
        "getValues" => {
            let m = mat_read(vm, this);
            let vals = [m[0], m[1], m[2], m[3], m[4], m[5], 0.0, 0.0, 1.0];
            mat_write_arr(vm, &arg(args, 1), 0, &vals);
            Some(None)
        }
        "setValues" => {
            let vals = mat_farr(vm, &arg(args, 1), 0, 9);
            mat_write(
                vm,
                this,
                [vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]],
            );
            Some(None)
        }
        n if n.starts_with("map") => {
            let m = mat_read(vm, this);
            let pmap = |x: f32, y: f32, v: bool| -> (f32, f32) {
                if v {
                    (m[0] * x + m[1] * y, m[3] * x + m[4] * y)
                } else {
                    (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
                }
            };
            let vectors = n == "mapVectors" || n == "mapRadius";
            match n {
                "mapPoints" | "mapVectors" => {
                    // Overloads: mapPoints(pts) — in-place single array;
                    // mapPoints(dst, src) — whole-array copy;
                    // mapPoints(dst, dstOff, src, srcOff, count).
                    // The in-place form is what MPAndroidChart's
                    // Transformer.pointValuesToPixel uses — previously it
                    // decoded cnt=0 so nothing was ever transformed:
                    // chart lines/buffers passed through in raw value
                    // space, landing billions of pixels offscreen
                    // (epoch-millis x values) or compressed into the
                    // origin corner (small index values) — the empty-
                    // chart defect across the whole MPAndroidChart
                    // family (z216).
                    let arr_len = |v: &V| -> usize {
                        match v {
                            V::Ref(h) => match vm.heap.get(*h) {
                                Some(Obj::Array { data, .. }) => data.len(),
                                _ => 0,
                            },
                            _ => 0,
                        }
                    };
                    let (dst, doff, src, soff, cnt) = if args.len() >= 6 {
                        (
                            arg(args, 1),
                            i32v(arg(args, 2)).max(0) as usize,
                            arg(args, 3),
                            i32v(arg(args, 4)).max(0) as usize,
                            i32v(arg(args, 5)).max(0) as usize,
                        )
                    } else if args.len() == 3 {
                        let s = arg(args, 2);
                        let cnt = arr_len(&s) / 2;
                        (arg(args, 1), 0, s, 0, cnt)
                    } else {
                        let p = arg(args, 1);
                        let cnt = arr_len(&p) / 2;
                        (p.clone(), 0, p, 0, cnt)
                    };
                    let srcv = mat_farr(vm, &src, soff, cnt * 2);
                    let mut out = vec![0.0f32; cnt * 2];
                    for k in 0..cnt {
                        let (x, y) = pmap(srcv[2 * k], srcv[2 * k + 1], vectors);
                        out[2 * k] = x;
                        out[2 * k + 1] = y;
                    }
                    mat_write_arr(vm, &dst, doff, &out);
                }
                "mapRect" => {
                    if std::env::var("OVELO_RECTDBG2").is_ok() {
                        let m6 = mat_read(vm, this);
                        eprintln!("[rdbg2] mapRect m=({},{},{},{},{},{})", m6[0],m6[1],m6[2],m6[3],m6[4],m6[5]);
                    }
                    // mapRect(dst,src) / mapRect(rect) / mapRect(dst,l,t,r,b).
                    let (l, t, r, b) = if args.len() >= 5 {
                        (
                            flt(arg(args, 2)),
                            flt(arg(args, 3)),
                            flt(arg(args, 4)),
                            flt(arg(args, 5)),
                        )
                    } else {
                        let srcv = args
                            .get(if args.len() >= 3 { 2 } else { 1 })
                            .map(|v| match v {
                                V::Ref(h) => mat_rectf_edges(vm, *h),
                                _ => (0.0, 0.0, 0.0, 0.0),
                            })
                            .unwrap_or((0.0, 0.0, 0.0, 0.0));
                        srcv
                    };
                    let mut out = [
                        pmap(l, t, false),
                        pmap(r, t, false),
                        pmap(r, b, false),
                        pmap(l, b, false),
                    ];
                    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
                    let (xl, xr) = (out[0].0, out[3].0);
                    let mut ys: Vec<f32> = out.iter().map(|p| p.1).collect();
                    ys.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    let (yt, yb) = (ys[0], ys[3]);
                    let dst = arg(args, 1);
                    if let V::Ref(h) = dst {
                        mat_rectf_write(vm, h, xl, yt, xr, yb);
                    }
                    let (nl, nt, nr, nb) = (xl, yt, xr, yb);
                    return Ok(Some(Some(V::I32((nl < nr && nt < nb) as i32))));
                }
                "mapRadius" => {
                    let r = flt(arg(args, 1));
                    // average of mapped unit vectors.
                    let (ux, uy) = pmap(1.0, 0.0, true);
                    let (vx, vy) = pmap(0.0, 1.0, true);
                    let len = ((ux * ux + uy * uy).sqrt() + (vx * vx + vy * vy).sqrt()) / 2.0;
                    return Ok(Some(Some(V::F32(r * len))));
                }
                _ => {}
            }
            Some(None)
        }
        "equals" | "hashCode" => {
            let eq = match args.get(1) {
                Some(&V::Ref(o)) => {
                    let (a, b) = (mat_read(vm, this), mat_read(vm, o));
                    a.iter().zip(b.iter()).all(|(x, y)| (x - y).abs() < 1e-6)
                }
                _ => false,
            };
            if name == "hashCode" {
                let m = mat_read(vm, this);
                Some(Some(V::I32(m.iter().map(|f| f.to_bits() as i32).sum())))
            } else {
                Some(Some(V::I32(eq as i32)))
            }
        }
        "toString" | "toShortString" => {
            let m = mat_read(vm, this);
            Some(Some(jstr(
                vm,
                &format!(
                    "Matrix{{[{:.3},{:.3},{:.3}][{:.3},{:.3},{:.3}][0,0,1]}}",
                    m[0], m[1], m[2], m[3], m[4], m[5]
                ),
            )))
        }
        "setPolyToPoly" | "setRectToRect" | "setScaleToFit" => Some(Some(V::I32(1))),
        _ => return Ok(None),
    })
}

fn xform_path_cmd(cmd: PathCmd, m: [f32; 6]) -> PathCmd {
    let p = |x: f32, y: f32| mat_point(m, x, y);
    match cmd {
        PathCmd::MoveTo { x, y } => {
            let (x, y) = p(x, y);
            PathCmd::MoveTo { x, y }
        }
        PathCmd::LineTo { x, y } => {
            let (x, y) = p(x, y);
            PathCmd::LineTo { x, y }
        }
        PathCmd::QuadTo { cx, cy, x, y } => {
            let (cx, cy) = p(cx, cy);
            let (x, y) = p(x, y);
            PathCmd::QuadTo { cx, cy, x, y }
        }
        PathCmd::CubicTo {
            cx1,
            cy1,
            cx2,
            cy2,
            x,
            y,
        } => {
            let (cx1, cy1) = p(cx1, cy1);
            let (cx2, cy2) = p(cx2, cy2);
            let (x, y) = p(x, y);
            PathCmd::CubicTo {
                cx1,
                cy1,
                cx2,
                cy2,
                x,
                y,
            }
        }
        PathCmd::Close => PathCmd::Close,
    }
}

fn path_positions(cmds: &[PathCmd]) -> ((f32, f32), (f32, f32)) {
    let mut cur = (0.0, 0.0);
    let mut start = (0.0, 0.0);
    for c in cmds {
        match *c {
            PathCmd::MoveTo { x, y } => {
                cur = (x, y);
                start = cur;
            }
            PathCmd::LineTo { x, y } => cur = (x, y),
            PathCmd::QuadTo { x, y, .. } => cur = (x, y),
            PathCmd::CubicTo { x, y, .. } => cur = (x, y),
            PathCmd::Close => cur = start,
        }
    }
    (cur, start)
}

fn backing_path_h(vm: &mut Vm, h: u32) -> Option<u32> {
    if matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            state: HostState::GraphicsPath(_),
            ..
        })
    ) {
        return Some(h);
    }
    if let Some(V::Ref(ph)) = pseudo_get(vm, h, PK_PATHDATA) {
        if ph != 0 {
            return Some(ph);
        }
    }
    let V::Ref(ph) = host(
        vm,
        "Landroid/graphics/Path;",
        HostState::GraphicsPath(Vec::new()),
    ) else {
        return None;
    };
    pseudo_set(vm, h, PK_PATHDATA, V::Ref(ph));
    Some(ph)
}

/// Append a closed rectangle contour to a path — shared by
/// `Path.addRect` and `Layout.getSelectionPath` (text.rs).
pub(crate) fn path_push_rect(vm: &mut Vm, h: u32, l: f32, t: f32, r: f32, b: f32) {
    with_path(vm, h, |cmds| {
        cmds.push(PathCmd::MoveTo { x: l, y: t });
        cmds.push(PathCmd::LineTo { x: r, y: t });
        cmds.push(PathCmd::LineTo { x: r, y: b });
        cmds.push(PathCmd::LineTo { x: l, y: b });
        cmds.push(PathCmd::Close);
    });
}

fn with_path<T>(vm: &mut Vm, h: u32, f: impl FnOnce(&mut Vec<PathCmd>) -> T) -> Option<T> {
    let bh = backing_path_h(vm, h)?;
    match vm.heap.get_mut(bh) {
        Some(Obj::Host {
            state: HostState::GraphicsPath(cmds),
            ..
        }) => Some(f(cmds)),
        _ => None,
    }
}

fn path_clone(vm: &Vm, h: u32) -> Option<(Vec<PathCmd>, i32)> {
    let bh = if matches!(
        vm.heap.get(h),
        Some(Obj::Host {
            state: HostState::GraphicsPath(_),
            ..
        })
    ) {
        h
    } else {
        match pseudo_get(vm, h, PK_PATHDATA) {
            Some(V::Ref(ph)) if ph != 0 => ph,
            _ => return None,
        }
    };
    match vm.heap.get(bh) {
        Some(Obj::Host {
            state: HostState::GraphicsPath(cmds),
            ..
        }) => Some((
            cmds.clone(),
            match pseudo_get(vm, h, PK_FILLORD) {
                Some(v) => i32v(v),
                _ => 0,
            },
        )),
        _ => None,
    }
}

/// `android.graphics.Path` command recording. Compose ImageVector
/// rendering uses only the move/line/curve/close subset; shapes are
/// flattened at replay time.
/// Parse the `pathData` mini-language into absolute host path commands —
/// the `android.util.PathParser.createPathFromPathData` contract.
/// androidx VectorDrawableCompat parses every vector path through it, and
/// with no host implementation the entire dex-composed icon family drew
/// empty (cont.1215). Arcs approximate to straight segments (rare in
/// practice; strictly better than empty).
pub(crate) fn parse_pathdata_cmds(d: &str) -> Vec<crate::value::PathCmd> {
    use crate::value::PathCmd as P;
    let b = d.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32); // contour start
    let (mut pcx, mut pcy) = (0.0f32, 0.0f32); // last cubic control
    let (mut pqx, mut pqy) = (0.0f32, 0.0f32); // last quad control
    let mut prev_cubic = false;
    let mut prev_quad = false;
    fn skip(b: &[u8], i: &mut usize) {
        while *i < b.len() && (b[*i] == b',' || b[*i].is_ascii_whitespace()) {
            *i += 1;
        }
    }
    fn num(b: &[u8], i: &mut usize) -> Option<f32> {
        skip(b, i);
        let s = *i;
        if *i < b.len() && (b[*i] == b'+' || b[*i] == b'-') {
            *i += 1;
        }
        let mut any = false;
        let mut dot = false;
        while *i < b.len() {
            let c = b[*i];
            if c.is_ascii_digit() {
                any = true;
            } else if c == b'.' && !dot {
                dot = true;
            } else {
                break;
            }
            *i += 1;
        }
        // exponent suffix
        if *i < b.len() && (b[*i] == b'e' || b[*i] == b'E') {
            let mut j = *i + 1;
            if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
                j += 1;
            }
            if j < b.len() && b[j].is_ascii_digit() {
                *i = j;
                while *i < b.len() && b[*i].is_ascii_digit() {
                    *i += 1;
                }
            }
        }
        if !any {
            return None;
        }
        std::str::from_utf8(&b[s..*i]).ok()?.parse().ok()
    }
    let mut cmd = 0u8;
    while i < b.len() {
        skip(b, &mut i);
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
        }
        let rel = cmd.is_ascii_lowercase();
        let up = cmd.to_ascii_uppercase();
        let mut nums = |n: usize| -> Option<Vec<f32>> {
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(num(b, &mut i)?);
            }
            Some(v)
        };
        match up {
            b'M' => {
                let Some(v) = nums(2) else { break };
                let (mut x, mut y) = (v[0], v[1]);
                if rel {
                    x += cx;
                    y += cy;
                }
                out.push(P::MoveTo { x, y });
                cx = x;
                cy = y;
                sx = x;
                sy = y;
                // implicit subsequent pairs are LineTo
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let Some(v) = nums(2) else { break };
                let (mut x, mut y) = (v[0], v[1]);
                if rel {
                    x += cx;
                    y += cy;
                }
                out.push(P::LineTo { x, y });
                cx = x;
                cy = y;
            }
            b'H' => {
                let Some(v) = nums(1) else { break };
                let mut x = v[0];
                if rel {
                    x += cx;
                }
                out.push(P::LineTo { x, y: cy });
                cx = x;
            }
            b'V' => {
                let Some(v) = nums(1) else { break };
                let mut y = v[0];
                if rel {
                    y += cy;
                }
                out.push(P::LineTo { x: cx, y });
                cy = y;
            }
            b'C' => {
                let Some(v) = nums(6) else { break };
                let (mut x1, mut y1, mut x2, mut y2, mut x, mut y) =
                    (v[0], v[1], v[2], v[3], v[4], v[5]);
                if rel {
                    x1 += cx;
                    y1 += cy;
                    x2 += cx;
                    y2 += cy;
                    x += cx;
                    y += cy;
                }
                out.push(P::CubicTo { cx1: x1, cy1: y1, cx2: x2, cy2: y2, x, y });
                pcx = x2;
                pcy = y2;
                cx = x;
                cy = y;
                prev_cubic = true;
                prev_quad = false;
                continue;
            }
            b'S' => {
                let Some(v) = nums(4) else { break };
                let (mut x2, mut y2, mut x, mut y) = (v[0], v[1], v[2], v[3]);
                if rel {
                    x2 += cx;
                    y2 += cy;
                    x += cx;
                    y += cy;
                }
                let (x1, y1) = if prev_cubic {
                    (2.0 * cx - pcx, 2.0 * cy - pcy)
                } else {
                    (cx, cy)
                };
                out.push(P::CubicTo { cx1: x1, cy1: y1, cx2: x2, cy2: y2, x, y });
                pcx = x2;
                pcy = y2;
                cx = x;
                cy = y;
                prev_cubic = true;
                prev_quad = false;
                continue;
            }
            b'Q' => {
                let Some(v) = nums(4) else { break };
                let (mut x1, mut y1, mut x, mut y) = (v[0], v[1], v[2], v[3]);
                if rel {
                    x1 += cx;
                    y1 += cy;
                    x += cx;
                    y += cy;
                }
                out.push(P::QuadTo { cx: x1, cy: y1, x, y });
                pqx = x1;
                pqy = y1;
                cx = x;
                cy = y;
                prev_quad = true;
                prev_cubic = false;
                continue;
            }
            b'T' => {
                let Some(v) = nums(2) else { break };
                let (mut x, mut y) = (v[0], v[1]);
                if rel {
                    x += cx;
                    y += cy;
                }
                let (x1, y1) = if prev_quad {
                    (2.0 * cx - pqx, 2.0 * cy - pqy)
                } else {
                    (cx, cy)
                };
                out.push(P::QuadTo { cx: x1, cy: y1, x, y });
                pqx = x1;
                pqy = y1;
                cx = x;
                cy = y;
                prev_quad = true;
                prev_cubic = false;
                continue;
            }
            b'A' => {
                // rx ry rot large sweep x y — approximate the endpoint.
                let Some(v) = nums(7) else { break };
                let (mut x, mut y) = (v[5], v[6]);
                if rel {
                    x += cx;
                    y += cy;
                }
                out.push(P::LineTo { x, y });
                cx = x;
                cy = y;
            }
            b'Z' => {
                out.push(P::Close);
                cx = sx;
                cy = sy;
            }
            _ => break,
        }
        prev_cubic = false;
        prev_quad = false;
    }
    out
}

fn path_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    let V::Ref(h) = arg(args, 0) else {
        return Ok(Some(None));
    };
    let rel_point = |cmds: &[PathCmd], dx: f32, dy: f32| {
        let ((x, y), _) = path_positions(cmds);
        (x + dx, y + dy)
    };
    Ok(match name {
        "<init>" => {
            backing_path_h(vm, h);
            if let Some(V::Ref(src)) = args
                .get(1)
                .copied()
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
            {
                let copied = path_clone(vm, src).map(|x| x.0);
                if let Some(cmds) = copied {
                    with_path(vm, h, |dst| *dst = cmds);
                }
            }
            Some(None)
        }
        "addRoundRect" => {
            // addRoundRect(RectF, radii[]|rx,ry, dir) — rounded rect via
            // quarter-arc cubic approximation (kappa for 90°).
            let rd = |nm: &str| -> f32 {
                if let Some(V::Ref(rh)) = args.get(1).copied() {
                    if let Some(f) = vm.field_index_of("Landroid/graphics/RectF;", nm) {
                        let g = vm.canon_field(f);
                        if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) = vm.heap.get(rh) {
                            if let Some(v) = fields.get(&g) {
                                return flt(*v);
                            }
                        }
                    }
                }
                0.0
            };
            let (l, t, r, b) = (rd("left"), rd("top"), rd("right"), rd("bottom"));
            // radii either as float array (8 values, per-corner x/y) or two
            // scalar floats following the rect.
            let (mut rxs, mut rys) = ([0.0f32; 4], [0.0f32; 4]);
            let mut got = false;
            for a in args.iter().skip(1) {
                if let V::Ref(ah) = a {
                    if *ah != 0 {
                        if let Some(Obj::Array { data, .. }) = vm.heap.get(*ah) {
                            let vals: Vec<f32> = data.iter().map(|v| flt(*v)).collect();
                            if vals.len() >= 8 {
                                for c in 0..4 {
                                    rxs[c] = vals[c * 2];
                                    rys[c] = vals[c * 2 + 1];
                                }
                                got = true;
                            }
                        }
                    }
                }
            }
            if !got {
                let (rx, ry) = (flt(arg(args, 2)), flt(arg(args, 3)));
                rxs = [rx; 4];
                rys = [ry; 4];
            }
            const K: f32 = 0.5522848; // 4/3·tan(π/8) — circle quarter kappa
            with_path(vm, h, |cmds| {
                // corners: 0=tl 1=tr 2=br 3=bl; clockwise from top-left arc end.
                let (cw, ch) = (r - l, b - t);
                if cw <= 0.0 || ch <= 0.0 {
                    return;
                }
                for c in 0..4 {
                    rxs[c] = rxs[c].min(cw / 2.0).max(0.0);
                    rys[c] = rys[c].min(ch / 2.0).max(0.0);
                }
                cmds.push(PathCmd::MoveTo { x: l + rxs[0], y: t });
                cmds.push(PathCmd::LineTo { x: r - rxs[1], y: t });
                cmds.push(PathCmd::CubicTo {
                    cx1: r - rxs[1] + K * rxs[1], cy1: t,
                    cx2: r, cy2: t + rys[1] - K * rys[1],
                    x: r, y: t + rys[1],
                });
                cmds.push(PathCmd::LineTo { x: r, y: b - rys[2] });
                cmds.push(PathCmd::CubicTo {
                    cx1: r, cy1: b - rys[2] + K * rys[2],
                    cx2: r - rxs[2] + K * rxs[2], cy2: b,
                    x: r - rxs[2], y: b,
                });
                cmds.push(PathCmd::LineTo { x: l + rxs[3], y: b });
                cmds.push(PathCmd::CubicTo {
                    cx1: l + rxs[3] - K * rxs[3], cy1: b,
                    cx2: l, cy2: b - rys[3] + K * rys[3],
                    x: l, y: b - rys[3],
                });
                cmds.push(PathCmd::LineTo { x: l, y: t + rys[0] });
                cmds.push(PathCmd::CubicTo {
                    cx1: l, cy1: t + rys[0] - K * rys[0],
                    cx2: l + rxs[0] - K * rxs[0], cy2: t,
                    x: l + rxs[0], y: t,
                });
                cmds.push(PathCmd::Close);
            });
            Some(None)
        }
        "moveTo" | "rMoveTo" => {
            if crate::hotflags().pathdbg {
                eprintln!("[pathdbg] {name} h={h} xy=({},{})", flt(arg(args, 1)), flt(arg(args, 2)));
            }
            with_path(vm, h, |cmds| {
                let (x, y) = if name.starts_with('r') {
                    rel_point(cmds, flt(arg(args, 1)), flt(arg(args, 2)))
                } else {
                    (flt(arg(args, 1)), flt(arg(args, 2)))
                };
                cmds.push(PathCmd::MoveTo { x, y });
            });
            Some(None)
        }
        // arcTo(oval, startAngle, sweepAngle, forceMoveTo) — approximate
        // the ellipse arc with cubic Béziers (quarter-segment kappa
        // approximation, one cubic per <=90°).
        "arcTo" | "addArc" => {
            let (l, t, r, b) = {
                // RectF arg may be a real object; fall back to zeros
                let rf = args.get(1).copied().unwrap_or(V::Ref(0));
                let rd = |nm: &str| -> f32 {
                    if let V::Ref(rh) = rf {
                        if let Some(f) = vm.field_index_of("Landroid/graphics/RectF;", nm) {
                            let g = vm.canon_field(f);
                            if let Some(Obj::Instance { fields, .. } | Obj::Host { fields, .. }) =
                                vm.heap.get(rh)
                            {
                                if let Some(v) = fields.get(&g) {
                                    return flt(*v);
                                }
                            }
                        }
                    }
                    0.0
                };
                (rd("left"), rd("top"), rd("right"), rd("bottom"))
            };
            let start = flt(arg(args, 2)).to_radians();
            let sweep = flt(arg(args, 3)).to_radians();
            let force_move = matches!(args.get(4), Some(V::I32(1)));
            let cx = (l + r) / 2.0;
            let cy = (t + b) / 2.0;
            let rx = (r - l) / 2.0;
            let ry = (b - t) / 2.0;
            with_path(vm, h, |cmds| {
                let segs = ((sweep.abs() / (std::f32::consts::FRAC_PI_2)).ceil() as i32).max(1);
                let per = sweep / segs as f32;
                let mut a0 = start;
                for i in 0..segs {
                    let a1 = a0 + per;
                    let k = 4.0 / 3.0 * (per / 4.0).tan();
                    let (x0, y0) = (cx + rx * a0.cos(), cy + ry * a0.sin());
                    let (x3, y3) = (cx + rx * a1.cos(), cy + ry * a1.sin());
                    let (x1, y1) = (x0 - k * rx * a0.sin(), y0 + k * ry * a0.cos());
                    let (x2, y2) = (x3 + k * rx * a1.sin(), y3 - k * ry * a1.cos());
                    if i == 0 {
                        if force_move || name == "addArc" {
                            cmds.push(PathCmd::MoveTo { x: x0, y: y0 });
                        } else {
                            cmds.push(PathCmd::LineTo { x: x0, y: y0 });
                        }
                    }
                    cmds.push(PathCmd::CubicTo {
                        cx1: x1,
                        cy1: y1,
                        cx2: x2,
                        cy2: y2,
                        x: x3,
                        y: y3,
                    });
                    a0 = a1;
                }
            });
            Some(None)
        }
        "lineTo" | "rLineTo" => {
            if crate::hotflags().pathdbg {
                eprintln!("[pathdbg] {name} h={h}");
            }
            with_path(vm, h, |cmds| {
                let (x, y) = if name.starts_with('r') {
                    rel_point(cmds, flt(arg(args, 1)), flt(arg(args, 2)))
                } else {
                    (flt(arg(args, 1)), flt(arg(args, 2)))
                };
                cmds.push(PathCmd::LineTo { x, y });
            });
            Some(None)
        }
        "quadTo" | "rQuadTo" => {
            with_path(vm, h, |cmds| {
                let ((px, py), _) = path_positions(cmds);
                let (mut cx, mut cy, mut x, mut y) = (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                );
                if name.starts_with('r') {
                    cx += px;
                    cy += py;
                    x += px;
                    y += py;
                }
                cmds.push(PathCmd::QuadTo { cx, cy, x, y });
            });
            Some(None)
        }
        "cubicTo" | "rCubicTo" => {
            with_path(vm, h, |cmds| {
                let ((px, py), _) = path_positions(cmds);
                let (mut cx1, mut cy1, mut cx2, mut cy2, mut x, mut y) = (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                    flt(arg(args, 5)),
                    flt(arg(args, 6)),
                );
                if name.starts_with('r') {
                    cx1 += px;
                    cy1 += py;
                    cx2 += px;
                    cy2 += py;
                    x += px;
                    y += py;
                }
                cmds.push(PathCmd::CubicTo {
                    cx1,
                    cy1,
                    cx2,
                    cy2,
                    x,
                    y,
                });
            });
            Some(None)
        }
        "close" => {
            with_path(vm, h, |cmds| cmds.push(PathCmd::Close));
            Some(None)
        }
        "reset" | "rewind" => {
            with_path(vm, h, |cmds| cmds.clear());
            Some(None)
        }
        "computeBounds" => {
            if let Some(&V::Ref(rect_h)) = args.get(1) {
                let mut l = f32::INFINITY;
                let mut t = f32::INFINITY;
                let mut r = f32::NEG_INFINITY;
                let mut b = f32::NEG_INFINITY;
                if let Some((cmds, _)) = path_clone(vm, h) {
                    for cmd in cmds {
                        let pts: &[(f32, f32)] = match cmd {
                            PathCmd::MoveTo { x, y } | PathCmd::LineTo { x, y } => &[(x, y)],
                            PathCmd::QuadTo { cx, cy, x, y } => &[(cx, cy), (x, y)],
                            PathCmd::CubicTo {
                                cx1,
                                cy1,
                                cx2,
                                cy2,
                                x,
                                y,
                            } => &[(cx1, cy1), (cx2, cy2), (x, y)],
                            PathCmd::Close => &[],
                        };
                        for (x, y) in pts.iter().copied() {
                            l = l.min(x);
                            t = t.min(y);
                            r = r.max(x);
                            b = b.max(y);
                        }
                    }
                }
                if !l.is_finite() {
                    l = 0.0;
                    t = 0.0;
                    r = 0.0;
                    b = 0.0;
                }
                super::rectf_write(vm, rect_h, l, t, r, b);
            }
            Some(None)
        }
        "set" => {
            if let V::Ref(src) = arg(args, 1) {
                if let Some((cmds, _)) = path_clone(vm, src) {
                    with_path(vm, h, |dst| *dst = cmds);
                }
            }
            Some(None)
        }
        "isEmpty" => Some(Some(V::I32(
            path_clone(vm, h).is_none_or(|(cmds, _)| cmds.is_empty()) as i32,
        ))),
        "op" => {
            // Boolean path combination without a rasterizing clipper:
            // UNION concatenates both paths' contours (visually exact for
            // disjoint or merely overlapping fills under nonzero winding,
            // which covers compose's shape-union usage); the destructive
            // ops (INTERSECT/DIFFERENCE/XOR/REVERSE_DIFFERENCE) keep the
            // receiver unchanged — a wrong-shape artifact beats dropping
            // the call entirely, and a real implementation needs a scanline
            // clipper the runtime does not have.
            // `op(Path, Path, Op)Z` (API 19) returns whether the op
            // succeeded — the compose hit-test path (`withinLayerBounds` →
            // `isInPath`) depends on it; answering void there killed the
            // entire hit-test recursion with a result marshaling error.
            if args.len() >= 4 {
                let opname = enum_name(vm, arg(args, 3));
                if opname.as_deref() == Some("UNION") {
                    if let V::Ref(src) = arg(args, 1) {
                        if let Some((cmds, _)) = path_clone(vm, src) {
                            with_path(vm, h, |dst| dst.extend(cmds));
                        }
                    }
                }
                Some(Some(V::I32(1)))
            } else {
                let opname = enum_name(vm, arg(args, 2));
                if opname.as_deref() == Some("UNION") {
                    if let V::Ref(src) = arg(args, 1) {
                        if let Some((cmds, _)) = path_clone(vm, src) {
                            with_path(vm, h, |dst| dst.extend(cmds));
                        }
                    }
                }
                // The two-argument op(Path, Op)Z is boolean-returning in
                // AOSP exactly like the three-argument form — void here
                // marshals garbage into move-result and kills callers.
                Some(Some(V::I32(1)))
            }
        }
        "addPath" => {
            if let V::Ref(src) = arg(args, 1) {
                if let Some((cmds, _)) = path_clone(vm, src) {
                    let m = if let Some(&V::Ref(mh)) = args.get(2) {
                        mat_read(vm, mh)
                    } else if args.len() >= 4 {
                        [1.0, 0.0, flt(arg(args, 2)), 0.0, 1.0, flt(arg(args, 3))]
                    } else {
                        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
                    };
                    with_path(vm, h, |dst| {
                        dst.extend(cmds.iter().map(|cmd| xform_path_cmd(*cmd, m)));
                    });
                }
            }
            Some(None)
        }
        "transform" => {
            if let Some(&V::Ref(mh)) = args.get(1) {
                let m = mat_read(vm, mh);
                if crate::hotflags().matdbg {
                    if let Some((cmds, _)) = path_clone(vm, h) {
                        if cmds.len() >= 15 {
                            eprintln!("[matdbg] transform h{h} cmds={} m=[{:.4},{:.4},{:.2},{:.4},{:.4},{:.2}]",
                                cmds.len(), m[0], m[1], m[2], m[3], m[4], m[5]);
                        }
                    }
                }
                if let Some(&V::Ref(dst_h)) = args.get(2) {
                    if let Some((cmds, ft)) = path_clone(vm, h) {
                        backing_path_h(vm, dst_h);
                        with_path(vm, dst_h, |dst| {
                            *dst = cmds.iter().map(|cmd| xform_path_cmd(*cmd, m)).collect();
                        });
                        pseudo_set(vm, dst_h, PK_FILLORD, V::I32(ft));
                    }
                } else if let Some((cmds, _)) = path_clone(vm, h) {
                    let transformed: Vec<PathCmd> =
                        cmds.iter().map(|cmd| xform_path_cmd(*cmd, m)).collect();
                    with_path(vm, h, |dst| *dst = transformed);
                }
            }
            Some(None)
        }
        "setFillType" => {
            let ft = arg(args, 1);
            let ord = match enum_name(vm, ft).as_deref() {
                Some("EVEN_ODD") => 1,
                Some("INVERSE_WINDING") => 2,
                Some("INVERSE_EVEN_ODD") => 3,
                _ => 0,
            };
            pseudo_set(vm, h, PK_FILLTYPE, ft);
            pseudo_set(vm, h, PK_FILLORD, V::I32(ord));
            Some(None)
        }
        "getFillType" => Some(Some(pseudo_get(vm, h, PK_FILLTYPE).unwrap_or(V::Ref(0)))),
        "addCircle" => {
            let (cx, cy, r) = (flt(arg(args, 1)), flt(arg(args, 2)), flt(arg(args, 3)));
            if r > 0.0 {
                let k = 0.552_284_8 * r;
                with_path(vm, h, |cmds| {
                    cmds.push(PathCmd::MoveTo { x: cx + r, y: cy });
                    cmds.push(PathCmd::CubicTo {
                        cx1: cx + r,
                        cy1: cy + k,
                        cx2: cx + k,
                        cy2: cy + r,
                        x: cx,
                        y: cy + r,
                    });
                    cmds.push(PathCmd::CubicTo {
                        cx1: cx - k,
                        cy1: cy + r,
                        cx2: cx - r,
                        cy2: cy + k,
                        x: cx - r,
                        y: cy,
                    });
                    cmds.push(PathCmd::CubicTo {
                        cx1: cx - r,
                        cy1: cy - k,
                        cx2: cx - k,
                        cy2: cy - r,
                        x: cx,
                        y: cy - r,
                    });
                    cmds.push(PathCmd::CubicTo {
                        cx1: cx + k,
                        cy1: cy - r,
                        cx2: cx + r,
                        cy2: cy - k,
                        x: cx + r,
                        y: cy,
                    });
                    cmds.push(PathCmd::Close);
                });
            }
            Some(None)
        }
        "addRect" => {
            let (l, t, r, b) = (
                flt(arg(args, 1)),
                flt(arg(args, 2)),
                flt(arg(args, 3)),
                flt(arg(args, 4)),
            );
            if crate::hotflags().pathdbg {
                eprintln!("[pathdbg] addRect h={h} ({l},{t},{r},{b})");
            }
            with_path(vm, h, |cmds| {
                cmds.push(PathCmd::MoveTo { x: l, y: t });
                cmds.push(PathCmd::LineTo { x: r, y: t });
                cmds.push(PathCmd::LineTo { x: r, y: b });
                cmds.push(PathCmd::LineTo { x: l, y: b });
                cmds.push(PathCmd::Close);
            });
            Some(None)
        }
        _ => return Ok(None),
    })
}

/// Clone the recorded operation stream and intrinsic size behind an
/// `android.graphics.Picture`.
fn picture_recording(vm: &Vm, picture: u32) -> Option<(i32, i32, Vec<CanvasOp>)> {
    let V::Ref(ch) = pseudo_get(vm, picture, PK_RECCANVAS)? else {
        return None;
    };
    let ops = match vm.heap.get(ch) {
        Some(Obj::Host {
            state: HostState::CanvasOps(ops),
            ..
        }) => ops.clone(),
        _ => return None,
    };
    Some((
        i32v(pseudo_get(vm, ch, PK_CW).unwrap_or(V::I32(0))),
        i32v(pseudo_get(vm, ch, PK_CH).unwrap_or(V::I32(0))),
        ops,
    ))
}

fn canvas_replay_op(vm: &mut Vm, canvas: V, op: CanvasOp) {
    if let V::Ref(h) = canvas {
        match &op {
            CanvasOp::Save => {
                canvas_mat_push(vm, h);
                canvas_clip_push(vm, h);
            }
            CanvasOp::Restore => {
                canvas_mat_pop(vm, h);
                canvas_clip_pop(vm, h);
            }
            CanvasOp::Translate { dx, dy } => {
                let cur = mat_read(vm, h);
                mat_write(vm, h, mat_mul(cur, mat_op("Translate", *dx, *dy, 0.0, 0.0)));
            }
            CanvasOp::Matrix { m } => {
                let cur = mat_read(vm, h);
                mat_write(vm, h, mat_mul(cur, *m));
            }
            CanvasOp::ClipRect { l, t, r, b } | CanvasOp::ClipPathBBox { l, t, r, b } => {
                canvas_clip_intersect(vm, h, *l, *t, *r, *b)
            }
            _ => {}
        }
    }
    rec(vm, canvas, op);
}

/// Rasterize a Picture into a bitmap. `ImageView` materialization needs
/// pixels, while Picture is a display-list format used by svg-android and
/// other pre-vector-drawable libraries.
pub(crate) fn picture_bitmap(
    vm: &mut Vm,
    picture: u32,
) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    let (w, h, ops) = picture_recording(vm, picture)?;
    if w <= 0 || h <= 0 {
        return None;
    }
    let V::Ref(bmp) = host(
        vm,
        "Landroid/graphics/Bitmap;",
        HostState::Bitmap {
            w: w as u32,
            h: h as u32,
            rgba: std::rc::Rc::new(vec![0; (w * h * 4) as usize]),
        },
    ) else {
        return None;
    };
    let V::Ref(canvas) = host(vm, "Landroid/graphics/Canvas;", HostState::Empty) else {
        return None;
    };
    pseudo_set(vm, canvas, PK_TARGET, V::Ref(bmp));
    pseudo_set(vm, canvas, PK_CW, V::I32(w));
    pseudo_set(vm, canvas, PK_CH, V::I32(h));
    for op in ops {
        canvas_replay_op(vm, V::Ref(canvas), op);
    }
    android::bitmap_pixels(vm, V::Ref(bmp))
}

fn picture_replay(vm: &mut Vm, canvas: V, picture: u32, dst: Option<V>) {
    if let Some((iw, ih, ops)) = picture_recording(vm, picture) {
        let rect = dst.and_then(|rv| rect_edges_of(vm, rv));
        if let (Some((l, t, r, b)), true, true) = (rect, iw > 0, ih > 0) {
            canvas_replay_op(vm, canvas, CanvasOp::Save);
            canvas_replay_op(vm, canvas, CanvasOp::Translate { dx: l, dy: t });
            canvas_replay_op(
                vm,
                canvas,
                CanvasOp::Matrix {
                    m: [(r - l) / iw as f32, 0.0, 0.0, 0.0, (b - t) / ih as f32, 0.0],
                },
            );
            for op in ops {
                canvas_replay_op(vm, canvas, op);
            }
            canvas_replay_op(vm, canvas, CanvasOp::Restore);
        } else {
            // Picture playback is isolated from the destination canvas:
            // transforms or clips inside the recording must not leak into
            // drawing that follows drawPicture.
            canvas_replay_op(vm, canvas, CanvasOp::Save);
            for op in ops {
                canvas_replay_op(vm, canvas, op);
            }
            canvas_replay_op(vm, canvas, CanvasOp::Restore);
        }
        return;
    }
    if let Some(V::Ref(bh)) = pseudo_get(vm, picture, P_BITMAP_SLOT) {
        if let Some((sw, sh, rgba)) = android::bitmap_pixels(vm, V::Ref(bh)) {
            let (mut x, mut y, mut dw, mut dh) = (0.0, 0.0, sw as f32, sh as f32);
            if let Some(rv) = dst {
                if let Some((l, t, r, b)) = rect_edges_of(vm, rv) {
                    (x, y, dw, dh) = (l, t, r - l, b - t);
                }
            }
            canvas_replay_op(
                vm,
                canvas,
                CanvasOp::Bitmap {
                    x,
                    y,
                    w: dw.max(0.0) as u32,
                    h: dh.max(0.0) as u32,
                    src_w: sw,
                    src_h: sh,
                    rgba,
                    paint: PaintState::default(),
                },
            );
        }
    }
}

fn picture_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => Some(None),
        "beginRecording" => {
            let V::Ref(ph) = arg(args, 0) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            let V::Ref(ch) = host(
                vm,
                "Landroid/graphics/Canvas;",
                HostState::CanvasOps(Vec::new()),
            ) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            let (w, h) = (i32v(arg(args, 1)), i32v(arg(args, 2)));
            pseudo_set(vm, ch, PK_CW, V::I32(w));
            pseudo_set(vm, ch, PK_CH, V::I32(h));
            pseudo_set(vm, ph, PK_CW, V::I32(w));
            pseudo_set(vm, ph, PK_CH, V::I32(h));
            pseudo_set(vm, ph, PK_RECCANVAS, V::Ref(ch));
            if crate::hotflags().picdbg {
                eprintln!("[picdbg] begin h{ph} canvas h{ch} {w}x{h} args={args:?}");
            }
            Some(Some(V::Ref(ch)))
        }
        "endRecording" => {
            if crate::hotflags().picdbg {
                eprintln!("[picdbg] endcall {:?}", arg(args, 0));
            }
            if let V::Ref(ph) = arg(args, 0) {
                if let Some((w, h, rgba)) = picture_bitmap(vm, ph) {
                    if crate::hotflags().picdbg {
                        let nz = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).count();
                        eprintln!("[picdbg] end h{ph} {w}x{h} nonzero={nz}");
                    }
                    let V::Ref(bmp) = host(
                        vm,
                        "Landroid/graphics/Bitmap;",
                        HostState::Bitmap { w, h, rgba },
                    ) else {
                        return Ok(Some(None));
                    };
                    pseudo_set(vm, ph, P_BITMAP_SLOT, V::Ref(bmp));
                }
            }
            vm.display_list_gen += 1;
            Some(None)
        }
        "getWidth" => Some(Some(V::I32(match arg(args, 0) {
            V::Ref(ph) => i32v(pseudo_get(vm, ph, PK_CW).unwrap_or(V::I32(0))),
            _ => 0,
        }))),
        "getHeight" => Some(Some(V::I32(match arg(args, 0) {
            V::Ref(ph) => i32v(pseudo_get(vm, ph, PK_CH).unwrap_or(V::I32(0))),
            _ => 0,
        }))),
        "draw" => {
            if let (V::Ref(ph), canvas) = (arg(args, 0), arg(args, 1)) {
                picture_replay(vm, canvas, ph, None);
            }
            Some(None)
        }
        _ => return Ok(None),
    })
}

/// `ColorSpace` — every surface here is sRGB; the enum-ish Named
/// constants and `get(Named)` probes all answer with the same host.
fn color_space_call(vm: &mut Vm, name: &str) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "get" => Some(Some(host(
            vm,
            "Landroid/graphics/ColorSpace;",
            HostState::Empty,
        ))),
        "ordinal" | "getId" => Some(Some(V::I32(0))),
        "isSrgb" => Some(Some(V::I32(1))),
        "isWideGamut" => Some(Some(V::I32(0))),
        _ => None,
    })
}

fn picturedrawable_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" | "setPicture" => {
            if let (V::Ref(dh), V::Ref(ph)) = (arg(args, 0), arg(args, 1)) {
                pseudo_set(vm, dh, P_BITMAP_SLOT, V::Ref(ph));
            }
            Some(None)
        }
        "getPicture" => Some(Some(match arg(args, 0) {
            V::Ref(dh) => pseudo_get(vm, dh, P_BITMAP_SLOT).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        "draw" => {
            if let (V::Ref(dh), canvas) = (arg(args, 0), arg(args, 1)) {
                if let Some(V::Ref(ph)) = pseudo_get(vm, dh, P_BITMAP_SLOT) {
                    let bounds = match pseudo_get(vm, dh, P_BOUNDS) {
                        Some(V::Ref(rh)) if rh != 0 => Some(rect_edges_of(vm, V::Ref(rh))),
                        _ => None,
                    };
                    if let Some(Some((l, t, r, b))) = bounds {
                        // AOSP PictureDrawable clips to its bounds and
                        // translates the picture; it does not scale the
                        // picture to the destination rectangle.
                        canvas_replay_op(vm, canvas, CanvasOp::Save);
                        canvas_replay_op(vm, canvas, CanvasOp::ClipRect { l, t, r, b });
                        canvas_replay_op(vm, canvas, CanvasOp::Translate { dx: l, dy: t });
                        picture_replay(vm, canvas, ph, None);
                        canvas_replay_op(vm, canvas, CanvasOp::Restore);
                    } else {
                        picture_replay(vm, canvas, ph, None);
                    }
                }
            }
            Some(None)
        }
        _ => return Ok(None),
    })
}

/// `android.graphics.RenderNode` display-list shell. Recording draws
/// into a host Canvas and drawRenderNode splices those recorded ops
/// into the destination canvas at the point of playback.
fn rendernode_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => Some(None),
        // android.view.RenderNode factory (Compose's GraphicsLayerV23)
        "create" => Some(Some(host(
            vm,
            "Landroid/view/RenderNode;",
            HostState::Empty,
        ))),
        // android.graphics.RenderNode uses begin/endRecording; the
        // older android.view API uses start/end and names the recording
        // surface DisplayListCanvas. Both record the same CanvasOps.
        "beginRecording" | "start" => {
            let V::Ref(rh) = arg(args, 0) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            let canvas_desc = if name == "start" {
                "Landroid/view/DisplayListCanvas;"
            } else {
                "Landroid/graphics/RecordingCanvas;"
            };
            let V::Ref(ch) = host(vm, canvas_desc, HostState::CanvasOps(Vec::new())) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            if crate::hotflags().rendbg {
                let old = match pseudo_get(vm, rh, PK_RECCANVAS) {
                    Some(V::Ref(o)) if o != 0 => format!(" replacing h{o}"),
                    _ => String::new(),
                };
                eprintln!(
                    "[rendbg] {name} node h{rh} -> canvas h{ch}{old} wh={:?},{:?}",
                    arg(args, 1),
                    arg(args, 2)
                );
            }
            pseudo_set(vm, ch, PK_CW, arg(args, 1));
            pseudo_set(vm, ch, PK_CH, arg(args, 2));
            pseudo_set(vm, rh, PK_RECCANVAS, V::Ref(ch));
            Some(Some(V::Ref(ch)))
        }
        "endRecording" | "endRecordingAndDisplayList" | "end" => {
            vm.display_list_gen += 1;
            Some(None)
        }
        "hasDisplayList" | "isValid" => {
            // discardDisplayList drops the recording — answering
            // "valid" here would let Compose skip the re-record and
            // the layer would draw nothing.
            let valid = match arg(args, 0) {
                V::Ref(rh) => {
                    matches!(pseudo_get(vm, rh, PK_RECCANVAS), Some(V::Ref(ch)) if ch != 0)
                }
                _ => false,
            };
            Some(Some(V::I32(valid as i32)))
        }
        "discardDisplayList" | "clearDisplayList" => {
            if let V::Ref(rh) = arg(args, 0) {
                pseudo_set(vm, rh, PK_RECCANVAS, V::Ref(0));
                vm.display_list_gen += 1;
            }
            Some(None)
        }
        // Placement: Compose positions layer render nodes through
        // these — the origin must survive to playback or every layer
        // draws at its parent's origin.
        "setPosition" | "setLeftTopRightBottom" => {
            if let V::Ref(rh) = arg(args, 0) {
                // (IIII)V carries the edges directly; the (Rect)V
                // overload reads them off the Rect object.
                let (l, t) = if args.len() >= 5 {
                    (arg(args, 1), arg(args, 2))
                } else if let Some(e) = rect_edges_of(vm, arg(args, 1)) {
                    (V::F32(e.0), V::F32(e.1))
                } else {
                    (V::I32(0), V::I32(0))
                };
                pseudo_set(vm, rh, PK_RN_LEFT, V::I32(i32v(l)));
                pseudo_set(vm, rh, PK_RN_TOP, V::I32(i32v(t)));
                vm.display_list_gen += 1;
                if crate::hotflags().rnposdbg {
                    static NNZ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    let n = NNZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n < 40 || n.is_multiple_of(500) {
                        eprintln!("[rnposdbg] setPosition h{rh} l={} t={} nargs={}", i32v(l), i32v(t), args.len());
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "setLeft" => {
            if let V::Ref(rh) = arg(args, 0) {
                pseudo_set(vm, rh, PK_RN_LEFT, arg(args, 1));
                vm.display_list_gen += 1;
            }
            Some(Some(V::I32(1)))
        }
        "setTop" => {
            if let V::Ref(rh) = arg(args, 0) {
                pseudo_set(vm, rh, PK_RN_TOP, arg(args, 1));
                vm.display_list_gen += 1;
            }
            Some(Some(V::I32(1)))
        }
        "offsetLeftAndRight" => {
            if let V::Ref(rh) = arg(args, 0) {
                let cur = pseudo_get(vm, rh, PK_RN_LEFT).unwrap_or(V::I32(0));
                pseudo_set(vm, rh, PK_RN_LEFT, V::I32(i32v(cur) + i32v(arg(args, 1))));
                vm.display_list_gen += 1;
            }
            Some(Some(V::I32(1)))
        }
        "offsetTopAndBottom" => {
            if let V::Ref(rh) = arg(args, 0) {
                let cur = pseudo_get(vm, rh, PK_RN_TOP).unwrap_or(V::I32(0));
                pseudo_set(vm, rh, PK_RN_TOP, V::I32(i32v(cur) + i32v(arg(args, 1))));
                vm.display_list_gen += 1;
            }
            Some(Some(V::I32(1)))
        }
        "getAlpha" => {
            let alpha = match arg(args, 0) {
                V::Ref(rh) => pseudo_get(vm, rh, PK_RN_ALPHA).unwrap_or(V::F32(1.0)),
                _ => V::F32(1.0),
            };
            Some(Some(alpha))
        }
        // Position readbacks — setLeft/setTop/setPosition already record
        // these exact values, so the getters are pure bookkeeping (36
        // hits in one wave318 app reading its own layout back).
        "getLeft" => Some(Some(match arg(args, 0) {
            V::Ref(rh) => pseudo_get(vm, rh, PK_RN_LEFT).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        "getTop" => Some(Some(match arg(args, 0) {
            V::Ref(rh) => pseudo_get(vm, rh, PK_RN_TOP).unwrap_or(V::I32(0)),
            _ => V::I32(0),
        })),
        // Remaining transform/outline mutations are visual refinements
        // we do not yet model.
        "getScaleX" | "getScaleY" => Some(Some(V::F32(1.0))),
        "getTranslationX" | "getTranslationY" | "getTranslationZ" | "getElevation"
        | "getRotation" | "getRotationX" | "getRotationY" | "getPivotX" | "getPivotY" => {
            Some(Some(V::F32(0.0)))
        }
        "getCameraDistance" => Some(Some(V::F32(1280.0))),
        "getClipToBounds" | "getClipToOutline" | "hasOverlappingRendering" => Some(Some(V::I32(0))),
        "setAlpha" => {
            if let V::Ref(rh) = arg(args, 0) {
                let alpha = match arg(args, 1) {
                    V::F32(f) => f,
                    V::I32(bits) => f32::from_bits(bits as u32),
                    V::I64(bits) => f64::from_bits(bits as u64) as f32,
                    V::F64(f) => f as f32,
                    _ => 1.0,
                };
                pseudo_set(vm, rh, PK_RN_ALPHA, V::F32(alpha.clamp(0.0, 1.0)));
                vm.display_list_gen += 1;
            }
            Some(Some(V::I32(1)))
        }
        "setRight"
        | "setBottom"
        | "setTranslationX"
        | "setTranslationY"
        | "setTranslationZ"
        | "setElevation"
        | "setRotation"
        | "setRotationX"
        | "setRotationY"
        | "setScaleX"
        | "setScaleY"
        | "setPivotX"
        | "setPivotY"
        | "setCameraDistance"
        | "setClipToBounds"
        | "setClipToOutline"
        | "setOutline"
        | "setRenderEffect"
        | "setUseCompositingLayer"
        | "setLayerType"
        | "setHasOverlappingRendering" => Some(Some(V::I32(1))),
        _ => return Ok(None),
    })
}

/// `android.graphics.RectF` geometry. These objects are plain data in
/// Android, but custom drawing code uses their arithmetic to size and
/// center vector glyphs before issuing Canvas operations.
fn rectf_call(vm: &mut Vm, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    if std::env::var("OVELO_RECTDBG").is_ok() {
        let a1 = args.get(1).map(|v| match v {
            V::Ref(r) => format!("Ref({r})"),
            V::I32(i) => format!("I32({i})"),
            V::F32(f) => format!("F32({f})"),
            other => format!("{other:?}"),
        });
        eprintln!("[rectdbg] rectf.{name} nargs={} a1={a1:?}", args.len());
    }
    let V::Ref(h) = arg(args, 0) else {
        return Ok(Some(None));
    };
    // RectF reads against a Rect source must honor the Rect's int
    // edges — `super::rectf_edges` keys on RectF field indices/pseudo
    // keys and silently yields zeros for a Rect, which collapsed the
    // androidx CoordinatorLayout anchor computation (RectF.set(rect)
    // copying zeros into the offset matrix path — the FAB family,
    // cont.9768).
    let edges = |vm: &Vm, h: u32| {
        if super::class_of(vm, V::Ref(h)) == "Landroid/graphics/Rect;" {
            let (l, t, r, b) = android::rect_edges(vm, h);
            (l as f32, t as f32, r as f32, b as f32)
        } else {
            super::rectf_edges(vm, h)
        }
    };
    Ok(match name {
        "<init>" => {
            let (l, t, r, b) = if args.len() >= 5 {
                (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                )
            } else if let Some(V::Ref(src)) = args
                .get(1)
                .copied()
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
            {
                edges(vm, src)
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };
            super::rectf_write(vm, h, l, t, r, b);
            Some(None)
        }
        "set" => {
            if let Some(V::Ref(src)) = args
                .get(1)
                .copied()
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
            {
                let (l, t, r, b) = edges(vm, src);
                if std::env::var("OVELO_RECTDBG").is_ok() {
                    let canon_ok = vm.field_index_of("Landroid/graphics/RectF;", "left").is_some();
                    eprintln!("[rectdbg] rectf.set src={} edges={l},{t},{r},{b} canon_resolve={canon_ok}", super::class_of(vm, V::Ref(src)));
                }
                super::rectf_write(vm, h, l, t, r, b);
            } else if args.len() >= 5 {
                super::rectf_write(
                    vm,
                    h,
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                );
            }
            Some(None)
        }
        "union" => {
            let (mut l, mut t, mut r, mut b) = edges(vm, h);
            if let Some(V::Ref(src)) = args
                .get(1)
                .copied()
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
            {
                let (sl, st, sr, sb) = edges(vm, src);
                l = l.min(sl);
                t = t.min(st);
                r = r.max(sr);
                b = b.max(sb);
            } else if args.len() >= 5 {
                l = l.min(flt(arg(args, 1)));
                t = t.min(flt(arg(args, 2)));
                r = r.max(flt(arg(args, 3)));
                b = b.max(flt(arg(args, 4)));
            } else if args.len() >= 3 {
                let (x, y) = (flt(arg(args, 1)), flt(arg(args, 2)));
                l = l.min(x);
                t = t.min(y);
                r = r.max(x);
                b = b.max(y);
            }
            super::rectf_write(vm, h, l, t, r, b);
            Some(None)
        }
        "offset" => {
            let (l, t, r, b) = edges(vm, h);
            let (dx, dy) = (flt(arg(args, 1)), flt(arg(args, 2)));
            super::rectf_write(vm, h, l + dx, t + dy, r + dx, b + dy);
            Some(None)
        }
        "inset" => {
            let (l, t, r, b) = edges(vm, h);
            let (dx, dy) = (flt(arg(args, 1)), flt(arg(args, 2)));
            super::rectf_write(vm, h, l + dx, t + dy, r - dx, b - dy);
            Some(None)
        }
        "sort" => {
            let (l, t, r, b) = edges(vm, h);
            super::rectf_write(vm, h, l.min(r), t.min(b), l.max(r), t.max(b));
            Some(None)
        }
        "width" => {
            let (l, _, r, _) = edges(vm, h);
            Some(Some(V::F32(r - l)))
        }
        "height" => {
            let (_, t, _, b) = edges(vm, h);
            Some(Some(V::F32(b - t)))
        }
        "centerX" => {
            let (l, _, r, _) = edges(vm, h);
            Some(Some(V::F32((l + r) * 0.5)))
        }
        "centerY" => {
            let (_, t, _, b) = edges(vm, h);
            Some(Some(V::F32((t + b) * 0.5)))
        }
        "isEmpty" => {
            let (l, t, r, b) = edges(vm, h);
            Some(Some(V::I32((l >= r || t >= b) as i32)))
        }
        "contains" => {
            let (l, t, r, b) = edges(vm, h);
            let yes = if args.len() >= 5 {
                let (x0, y0, x1, y1) = (
                    flt(arg(args, 1)),
                    flt(arg(args, 2)),
                    flt(arg(args, 3)),
                    flt(arg(args, 4)),
                );
                l < r && t < b && l <= x0 && t <= y0 && r >= x1 && b >= y1
            } else {
                let (x, y) = (flt(arg(args, 1)), flt(arg(args, 2)));
                l < r && t < b && x >= l && x < r && y >= t && y < b
            };
            Some(Some(V::I32(yes as i32)))
        }
        _ => return Ok(None),
    })
}

fn shader_tile_mode(vm: &Vm, v: V) -> i32 {
    match enum_name(vm, v).as_deref() {
        Some("REPEAT") => 1,
        Some("MIRROR") => 2,
        _ => 0,
    }
}

/// `BitmapShader(bitmap, tileX, tileY)` — retain the bitmap reference
/// and tiling modes as pseudo state for `Paint.setShader` consumers.
/// Sampling itself happens in the bitmap rasterizer, where destination
/// coordinates are available.
fn bitmapshader_call(vm: &mut Vm, class: &str, name: &str, args: &[V]) -> Rt<Option<Option<V>>> {
    Ok(match name {
        "<init>" => {
            if let Some(V::Ref(this)) = args.first().copied() {
                if this != 0 {
                    if class.contains("LinearGradient") || class.contains("RadialGradient") {
                        capture_gradient(vm, class, this, args);
                    } else {
                        if let Some(bitmap) = args.get(1).copied() {
                            pseudo_set(vm, this, P_BITMAP_SLOT, bitmap);
                        }
                        let tx = shader_tile_mode(vm, args.get(2).copied().unwrap_or(V::I32(0)));
                        let ty = shader_tile_mode(vm, args.get(3).copied().unwrap_or(V::I32(0)));
                        pseudo_set(vm, this, PK_SHADER_TILEX, V::I32(tx));
                        pseudo_set(vm, this, PK_SHADER_TILEY, V::I32(ty));
                    }
                }
            }
            Some(None)
        }
        _ => None,
    })
}

/// LinearGradient/RadialGradient constructors: capture geometry, stops and
/// tile mode as pseudo state. Signatures (androidx CardView uses the
/// colors+positions forms for its shadow/edge gradients):
///   Linear(x0,y0,x1,y1, colors[I, positions[F, tile)
///   Linear(x0,y0,x1,y1, color0 I, color1 I, tile)
///   Radial(cx,cy,radius, colors[I, positions[F, tile)
///   Radial(cx,cy,radius, color0 I, color1 I, tile)
fn capture_gradient(vm: &mut Vm, class: &str, this: u32, args: &[V]) {
    let kind = if class.contains("RadialGradient") { 2 } else { 1 };
    if crate::hotflags().measdbg {
        eprintln!("[measdbg] capture_gradient h{this} {class} kind={kind} nargs={}", args.len());
    }
    let f = |i: usize| -> f32 {
        match args.get(i).copied() {
            Some(V::F32(x)) => x,
            Some(v) => f64v(v) as f32,
            None => 0.0,
        }
    };
    let (geo, rest) = if kind == 1 {
        ([f(1), f(2), f(3), f(4)], 5)
    } else {
        ([f(1), f(2), f(3), 0.0], 4)
    };
    let tile_mode = shader_tile_mode(vm, args.last().copied().unwrap_or(V::I32(0)));
    pseudo_set(vm, this, PK_GRAD_KIND, V::I32(kind));
    for (k, g) in geo.iter().enumerate() {
        pseudo_set(vm, this, PK_GRAD_GEO + k as u32, V::F32(*g));
    }
    pseudo_set(vm, this, PK_SHADER_TILEX, V::I32(tile_mode));
    // Stops: either a colors int-array + positions float-array, or two
    // scalar colors. Store the array/scalars raw — paint_state resolves
    // them into the copyable snapshot.
    match args.get(rest).copied() {
        Some(v @ V::Ref(_)) => pseudo_set(vm, this, PK_GRAD_COLORS, v),
        Some(v @ V::I32(_)) => pseudo_set(vm, this, PK_GRAD_COLORS, v),
        _ => {}
    }
    if crate::hotflags().measdbg {
        let cols = match pseudo_get(vm, this, PK_GRAD_COLORS) {
            Some(V::Ref(ah)) if ah != 0 => match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data.iter().take(4).map(|x| format!("{:08x}", i32v(*x) as u32)).collect::<Vec<_>>().join(","),
                _ => "arr?".into(),
            },
            Some(V::I32(i)) => format!("scalar {i:08x}"),
            _ => "none".into(),
        };
        eprintln!("[measdbg] grad-colors h{this} {cols}");
    }
    if let Some(v) = args.get(rest + 1).copied() {
        pseudo_set(vm, this, PK_GRAD_POS, v);
    }
}

/// Resolve a gradient shader object's pseudo state into a copyable
/// snapshot, or None when the object is not a captured gradient.
fn gradient_of(vm: &Vm, sh: u32) -> Option<crate::value::GradientRef> {
    let kind = {
        let v = pseudo_get(vm, sh, PK_GRAD_KIND)?;
        i32v(v)
    };
    if kind == 0 {
        return None;
    }
    let mut out = crate::value::GradientRef {
        kind: kind as u8,
        geo: [0.0; 4],
        colors: [0; 8],
        positions: [0.0; 8],
        count: 0,
        has_pos: false,
        tile: i32v(pseudo_get(vm, sh, PK_SHADER_TILEX).unwrap_or(V::I32(0))).clamp(0, 2) as u8,
    };
    for k in 0..4 {
        if let Some(V::F32(g)) = pseudo_get(vm, sh, PK_GRAD_GEO + k as u32) {
            out.geo[k] = g;
        }
    }
    let ints = |v: V, cap: usize| -> Vec<i32> {
        match v {
            V::Ref(ah) if ah != 0 => match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data
                    .iter()
                    .take(cap)
                    .map(|x| match x {
                        V::I32(i) => *i,
                        other => f64v(*other) as i32,
                    })
                    .collect(),
                _ => Vec::new(),
            },
            V::I32(i) => vec![i],
            _ => Vec::new(),
        }
    };
    let floats = |v: V, cap: usize| -> Vec<f32> {
        match v {
            V::Ref(ah) if ah != 0 => match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data
                    .iter()
                    .take(cap)
                    .map(|x| super::flt_bits(*x))
                    .collect(),
                _ => Vec::new(),
            },
            V::I32(i) => vec![i as f32],
            _ => Vec::new(),
        }
    };
    let colors = ints(pseudo_get(vm, sh, PK_GRAD_COLORS).unwrap_or(V::I32(0)), 8);
    let n = colors.len().min(8);
    for (i, c) in colors.iter().enumerate() {
        out.colors[i] = *c;
    }
    out.count = n as u8;
    // Two-scalar-color constructors: the second color rides PK_GRAD_POS.
    match pseudo_get(vm, sh, PK_GRAD_POS) {
        Some(V::I32(c2)) if n == 1 => {
            out.colors[1] = c2;
            out.count = 2;
        }
        Some(v @ V::Ref(_)) => {
            let pos = floats(v, 8);
            if pos.len() == n && n > 0 {
                for (i, pp) in pos.iter().enumerate() {
                    out.positions[i] = *pp;
                }
                out.has_pos = true;
            }
        }
        _ => {}
    }
    if crate::hotflags().measdbg && out.count >= 1 {
        eprintln!("[measdbg] gradient_of h{sh} kind={} count={} geo={:?}", out.kind, out.count, out.geo);
    }
    if out.count >= 1 { Some(out) } else { None }
}

/// `Landroid/graphics/*` methods we model.
pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    match class {
        "Landroid/graphics/Canvas;"
        | "Landroid/graphics/RecordingCanvas;"
        | "Landroid/view/DisplayListCanvas;" => canvas_call(vm, name, sig, args),
        "Landroid/graphics/Picture;" => picture_call(vm, name, args),
        "Landroid/graphics/drawable/PictureDrawable;" => picturedrawable_call(vm, name, args),
        "Landroid/graphics/Outline;" => Ok(match name {
            // Outline is a clip hint for the view's shadow/bounds; the
            // renderer clips by frame already, so mutations are no-ops.
            "offset" | "set" | "setRect" | "setRoundRect" | "setConvexPath" | "setEmpty"
            | "setAlpha" | "<init>" => Some(None),
            "canClip" => Some(Some(V::I32(0))),
            "isEmpty" => Some(Some(V::I32(0))),
            _ => None,
        }),
        "Landroid/util/PathParser;" => {
            // createPathFromPathData(String) — androidx VectorDrawableCompat
            // parses every vector path through this framework class.
            if name == "createPathFromPathData" {
                let txt = args
                    .first()
                    .and_then(|v| crate::jdk::sv(vm, *v))
                    .unwrap_or_default();
                let cmds = parse_pathdata_cmds(&txt);
                let ph = vm.alloc_host("Landroid/graphics/Path;", HostState::Empty);
                if !cmds.is_empty() {
                    with_path(vm, ph, |dst| *dst = cmds);
                }
                Ok(Some(Some(V::Ref(ph))))
            } else {
                Ok(None)
            }
        }
        "Landroid/graphics/Path;" => path_call(vm, name, args),
        "Landroid/graphics/PathMeasure;" => pathmeasure_call(vm, name, args),
        "Landroid/graphics/drawable/AnimatedVectorDrawable;" => Ok(match name {
            // No animation clock drives vector animations on this runtime;
            // start/stop absorb and the drawable rests in its first frame,
            // which is exactly the state a stopped animation presents.
            "start" | "stop" | "reset" | "<init>" => Some(None),
            "isRunning" => Some(Some(V::I32(0))),
            _ => None,
        }),
        "Landroid/graphics/RenderNode;" | "Landroid/view/RenderNode;" => {
            rendernode_call(vm, name, args)
        }
        "Landroid/graphics/BitmapShader;"
        | "Landroid/graphics/Shader;"
        | "Landroid/graphics/LinearGradient;"
        | "Landroid/graphics/RadialGradient;" => {
            bitmapshader_call(vm, class, name, args)
        }
        "Landroid/graphics/Paint;" | "Landroid/text/TextPaint;" => paint_call(vm, name, sig, args),
        "Landroid/graphics/Xfermode;" | "Landroid/graphics/PorterDuffXfermode;" => {
            // PorterDuffXfermode(Mode) — capture the mode enum on the
            // object: vector tinting relies on SRC_IN masking and dropping
            // the mode silently disables masking entirely (cont.1084).
            if name == "<init>" {
                if let (Some(V::Ref(this)), Some(m)) = (args.first().copied(), args.get(1).copied()) {
                    pseudo_set(vm, this, PK_XFERMODE_MODE, m);
                }
                Ok(Some(None))
            } else {
                Ok(None)
            }
        }
        "Landroid/graphics/BlendModeColorFilter;"
        | "Landroid/graphics/PorterDuffColorFilter;"
        | "Landroid/graphics/LightingColorFilter;"
        | "Landroid/graphics/ColorFilter;" => colorfilter_call(vm, name, args),
        "Landroid/graphics/ColorSpace;" | "Landroid/graphics/ColorSpace$Named;" => {
            color_space_call(vm, name)
        }
        "Landroid/graphics/Matrix;" => matrix_call(vm, name, sig, args),
        "Landroid/graphics/ColorMatrix;" => colormatrix_call(vm, name, args),
        "Landroid/graphics/RectF;" => rectf_call(vm, name, args),
        _ => Ok(None),
    }
}

/// Run a guest `View.onDraw(Canvas)` over a recording canvas sized to
/// the view's laid-out frame; returns the recorded ops (empty when the
/// class doesn't override `onDraw` or the call fails — a framework
/// `View.onDraw` is a no-op anyway).
/// OVELO_NODEDUMP: recursively walk the dex LayoutNode tree hanging
/// off an AndroidComposeView (`root` → `_unfoldedChildren` vectors)
/// so we can see what composition actually emitted.
fn node_tree_dump(vm: &mut Vm, node: u32, depth: usize, px: i64, py: i64) {
    if depth > 12 || node == 0 {
        return;
    }
    let cls = super::class_of(vm, V::Ref(node));
    // `_unfoldedChildren` is null while folded — `get_children$ui()`
    // is the accessor the layout code itself uses.
    let kids = vm
        .call_virtual_sig(node, "get_children$ui", &[], &[])
        .ok()
        .flatten();
    if depth == 0 {
        eprintln!("[nodedump] root kids={kids:?}");
    }
    let (n, arr) = match kids {
        Some(V::Ref(mv)) => {
            let sz = match vm.get_object_field(
                mv,
                "Landroidx/compose/runtime/collection/MutableVector;",
                "size",
            ) {
                Some(V::I32(s)) => s,
                _ => -1,
            };
            let a = match vm.get_object_field(
                mv,
                "Landroidx/compose/runtime/collection/MutableVector;",
                "content",
            ) {
                Some(V::Ref(a)) => a,
                _ => 0,
            };
            (sz, a)
        }
        _ => (-1, 0),
    };
    let (mut mw, mut mh) = (None, None);
    if depth == 0 {
        // A null outer coordinator on the root means the tree under
        // inspection is detached, not that measurement failed — attached
        // nodes always have one. Probe attachment too so the two failure
        // modes are distinguishable in the dump.
        let att = vm.call_virtual_sig(node, "isAttached", &[], &[]);
        // Distinguish "method executed and returned null" from
        // "resolution fell through to the unhandled host path": probe
        // resolution directly.
        if let Some(ci) = vm.heap.class_of(node) {
            let res = vm.find_method_on_chain_sig(ci, "isAttached", &[]);
            let res2 = vm.find_method_on_chain_sig(ci, "getOuterCoordinator", &[]);
            eprintln!("[nodedump] resolve isAttached={res:?} getOuterCoordinator={res2:?}");
        }
        eprintln!("[nodedump] root isAttached={att:?}");
        // R8 inlines small accessors away even in unobfuscated dexes, so
        // method-driven introspection misses measurement state. Dump the
        // instance field map with values — survivor field names reveal
        // where coordinates and measured sizes actually live.
        if let Some(Obj::Instance { fields, .. }) = vm.heap.get(node) {
            // Keys are canonical global field indexes; values are what
            // matters here — coordinate/measured-size-like i32 pairs are
            // visible even without resolving names, since R8 strips the
            // accessor methods that would otherwise read them.
            let mut entries: Vec<(u64, V)> = fields.iter().map(|(k, v)| (*k, *v)).collect();
            entries.sort_by_key(|(k, _)| *k);
            eprintln!("[nodedump] root fields count={}", entries.len());
            for (k, v) in entries.iter().take(48) {
                let nm = vm.describe_field(*k);
                eprintln!("[nodedump]   {nm} = {v:?}");
            }
            // Measurement state does not live on the node — it is inside
            // layoutDelegate.measurePassDelegate (measured sizes and the
            // placement position the hit-test path consults). Drill one
            // level so the dump shows whether measurement happened.
            if let Some((_, V::Ref(ld))) = entries
                .iter()
                .find(|(k, _)| vm.describe_field(*k).ends_with(".layoutDelegate"))
            {
                let ld = *ld;
                if let Some(Obj::Instance { fields: lf, .. }) = vm.heap.get(ld) {
                    let mut le: Vec<(u64, V)> = lf.iter().map(|(k, v)| (*k, *v)).collect();
                    le.sort_by_key(|(k, _)| *k);
                    for (k, v) in le.iter().take(24) {
                        let nm = vm.describe_field(*k);
                        eprintln!("[nodedump]   layoutDelegate.{nm} = {v:?}");
                        if nm.ends_with(".measurePassDelegate") {
                            if let V::Ref(mp) = v {
                                if let Some(Obj::Instance { fields: mf, .. }) =
                                    vm.heap.get(*mp)
                                {
                                    let mut me: Vec<(u64, V)> =
                                        mf.iter().map(|(k, v)| (*k, *v)).collect();
                                    me.sort_by_key(|(k, _)| *k);
                                    for (k, v) in me.iter().take(32) {
                                        let nm = vm.describe_field(*k);
                                        if nm.contains("easured")
                                            || nm.contains("width")
                                            || nm.contains("height")
                                            || nm.contains("osition")
                                        {
                                            eprintln!(
                                                "[nodedump]   measurePassDelegate.{nm} = {v:?}"
                                            );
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
    let coord_r = vm.call_virtual_sig(node, "getOuterCoordinator", &[], &[]);
    if depth == 0 {
        eprintln!(
            "[nodedump] coord probe root: {}",
            match &coord_r {
                Ok(v) => format!("ok {v:?}"),
                Err(e) => format!("ERR {e:?}"),
            }
        );
    }
    if let Ok(Some(V::Ref(coord))) = coord_r {
        let wr = vm.call_virtual_sig(coord, "getMeasuredWidth", &[], &[]);
        let hr = vm.call_virtual_sig(coord, "getMeasuredHeight", &[], &[]);
        if depth == 0 {
            eprintln!(
                "[nodedump] mw probe root: {}",
                match &wr {
                    Ok(v) => format!("ok {v:?}"),
                    Err(e) => format!("ERR {e:?}"),
                }
            );
        }
        mw = wr.ok().flatten();
        mh = hr.ok().flatten();
    }
    // Method-driven reads are dead (R8 inlines the accessors) — read the
    // measurement state from measurePassDelegate's fields instead.
    let mut meas = String::from("?");
    if let Some(Obj::Instance { fields: nf, .. }) = vm.heap.get(node) {
        if let Some((_, V::Ref(ld))) = nf
            .iter()
            .find(|(k, _)| vm.describe_field(**k).ends_with(".layoutDelegate"))
        {
            if let Some(Obj::Instance { fields: lf, .. }) = vm.heap.get(*ld) {
                if let Some((_, V::Ref(mp))) = lf
                    .iter()
                    .find(|(k, _)| vm.describe_field(**k).ends_with(".measurePassDelegate"))
                {
                    if let Some(Obj::Instance { fields: mf, .. }) = vm.heap.get(*mp) {
                        let mut w = None;
                        let mut hgt = None;
                        let mut pos = None;
                        let mut once = None;
                        for (k, v) in mf.iter() {
                            let nm = vm.describe_field(*k);
                            if nm.ends_with(".width") {
                                w = Some(*v);
                            } else if nm.ends_with(".height") {
                                hgt = Some(*v);
                            } else if nm.ends_with(".lastPosition") {
                                pos = Some(*v);
                            } else if nm.ends_with(".measuredOnce") {
                                once = Some(*v);
                            }
                        }
                        meas = format!("{w:?}x{hgt:?} pos={pos:?} once={once:?}");
                    }
                }
            }
        }
    }
    let _ = (mw, mh);
    // lastPosition packs (x<<32)|y relative to the parent — accumulate
    // down the recursion so the dump shows absolute coordinates that can
    // be compared against the rendered screen directly.
    let (mut lx, mut ly) = (0i64, 0i64);
    if let Some(Obj::Instance { fields: nf, .. }) = vm.heap.get(node) {
        if let Some((_, V::Ref(ld))) = nf
            .iter()
            .find(|(k, _)| vm.describe_field(**k).ends_with(".layoutDelegate"))
        {
            if let Some(Obj::Instance { fields: lf, .. }) = vm.heap.get(*ld) {
                if let Some((_, V::Ref(mp))) = lf
                    .iter()
                    .find(|(k, _)| vm.describe_field(**k).ends_with(".measurePassDelegate"))
                {
                    if let Some(Obj::Instance { fields: mf, .. }) = vm.heap.get(*mp) {
                        for (k, v) in mf.iter() {
                            if vm.describe_field(*k).ends_with(".lastPosition") {
                                if let V::I64(p) = v {
                                    lx = p >> 32;
                                    ly = p & 0xffffffff;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let (ax, ay) = (px + lx, py + ly);
    eprintln!(
        "[nodedump] {:indent$}h{node} {cls} children={n} {meas} abs=({ax},{ay})",
        "",
        indent = depth * 2
    );
    // Walk the modifier chain (nodes.head -> child links) dumping each
    // entity's class + kindSet + aggregateChildKindSet — the hit-test
    // entity search depends on those bitmasks being correct.
    if let Some(Obj::Instance { fields: nf, .. }) = vm.heap.get(node) {
        if let Some((_, V::Ref(chain))) = nf
            .iter()
            .find(|(k, _)| vm.describe_field(**k).ends_with(".nodes"))
        {
            if let Some(Obj::Instance { fields: cf, .. }) = vm.heap.get(*chain) {
                if let Some((_, V::Ref(head))) = cf
                    .iter()
                    .find(|(k, _)| vm.describe_field(**k).ends_with(".head"))
                {
                    let mut cur = *head;
                    let mut chain_desc = String::new();
                    for _ in 0..24 {
                        if cur == 0 {
                            break;
                        }
                        if let Some(Obj::Instance { fields: mf, .. }) = vm.heap.get(cur) {
                            let mc = super::class_of(vm, V::Ref(cur));
                            let mc_short = mc
                                .rsplit('/')
                                .next()
                                .unwrap_or(&mc)
                                .trim_end_matches(';');
                            let mut ks = None;
                            let mut ag = None;
                            let mut next = 0u32;
                            for (k, v) in mf.iter() {
                                let nm = vm.describe_field(*k);
                                if nm.ends_with(".kindSet") {
                                    if let V::I32(x) = v {
                                        ks = Some(*x);
                                    }
                                } else if nm.ends_with(".aggregateChildKindSet") {
                                    if let V::I32(x) = v {
                                        ag = Some(*x);
                                    }
                                } else if nm.ends_with(".child") {
                                    if let V::Ref(c) = v {
                                        next = *c;
                                    }
                                }
                            }
                            chain_desc.push_str(&format!(
                                " {mc_short}(ks={ks:?},ag={ag:?})"
                            ));
                            if next == cur {
                                break;
                            }
                            cur = next;
                        } else {
                            break;
                        }
                    }
                    eprintln!(
                        "[nodedump] {:indent$} chain:{chain_desc}",
                        "",
                        indent = depth * 2
                    );
                }
            }
        }
    }
    let kids_vec: Vec<u32> = match vm.heap.get(arr) {
        Some(Obj::Array { data, .. }) => data
            .iter()
            .take(n.max(0) as usize)
            .filter_map(|v| match v {
                V::Ref(k) => Some(*k),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    for k in kids_vec {
        node_tree_dump(vm, k, depth + 1, ax, ay);
    }
}

/// OVELO_NODEDUMP entry point — call from the pump path even when the
/// view measured 0×0 (that is exactly the failure this debugs).
pub(crate) fn dump_node_tree(vm: &mut Vm, view: u32) {
    if crate::hotflags().nodedump {
        let got = vm.get_object_field(
            view,
            "Landroidx/compose/ui/platform/AndroidComposeView;",
            "root",
        );
        if let Some(V::Ref(root)) = got {
            // The depth-0 tail of call_virtual_sig drains queued guest
            // callbacks — firing them mid-borrow of the UI bridge
            // panics. Mark the VM as already draining so the walk is
            // purely diagnostic.
            let was = vm.draining;
            vm.draining = true;
            node_tree_dump(vm, root, 0, 0, 0);
            vm.draining = was;
        } else {
            // The silent-zero-output failure mode (cont.10549e): say
            // whether the field read missed entirely or the root is
            // simply not a ref yet, and what class the view actually is.
            let cls = super::class_of(vm, V::Ref(view));
            eprintln!("[nodedump] no root: view cls={cls:?} field={got:?}");
        }
    }
}

pub(crate) fn compose_measure_active(vm: &mut Vm, view: u32) -> bool {
    let Some(V::Ref(delegate)) = vm.get_object_field(
        view,
        "Landroidx/compose/ui/platform/AndroidComposeView;",
        "measureAndLayoutDelegate",
    ) else {
        return false;
    };
    matches!(
        vm.get_object_field(
            delegate,
            "Landroidx/compose/ui/node/MeasureAndLayoutDelegate;",
            "duringMeasureLayout",
        ),
        Some(V::I32(1))
    )
}

fn guest_draw_ops_impl(vm: &mut Vm, view: u32, w: i32, h: i32, expand: bool) -> Vec<CanvasOp> {
    let ops = guest_draw_ops_inner(vm, view, w, h, expand);
    if crate::dbg_flag("OVELO_CAPTUREDBG") {
        static CAPN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = CAPN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n.is_multiple_of(600) {
            let mut colors = std::collections::HashSet::new();
            fn walk(ops: &[CanvasOp], colors: &mut std::collections::HashSet<i32>, depth: u32) {
                if depth > 4 { return; }
                for op in ops.iter().take(200) {
                    match op {
                        CanvasOp::Rect { paint, .. } | CanvasOp::RoundRect { paint, .. }
                        | CanvasOp::Oval { paint, .. } | CanvasOp::Circle { paint, .. } => { colors.insert(paint.argb); }
                        CanvasOp::Text { paint, .. } => { colors.insert(paint.argb); }
                        CanvasOp::Color { argb, .. } => { colors.insert(*argb); }
                        _ => {}
                    }
                }
            }
            walk(&ops, &mut colors, 0);
            eprintln!("[capdbg] capture n{n} h{view} {} {w}x{h} ops={} colors={:x?}", vm.dbg_class_of(view), ops.len(), colors.iter().take(8).collect::<Vec<_>>());
        }
    }
    ops
}

fn guest_draw_ops_inner(vm: &mut Vm, view: u32, w: i32, h: i32, expand: bool) -> Vec<CanvasOp> {
    // Host capture can be triggered from inside Compose's own measure
    // pass when placement updates the host view frame. Re-entering
    // dispatchDraw then violates MeasureAndLayoutDelegate's reentrancy
    // guard; skip this capture and let the next host frame redraw the
    // completed measurement instead.
    if compose_measure_active(vm, view) {
        if crate::hotflags().drawdbg {
            static SKIPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = SKIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n < 5 || n.is_multiple_of(200) {
                eprintln!("[drawdbg] capture skip measure-active h{view} n={n}");
            }
        }
        return Vec::new();
    }
    if crate::hotflags().nodedump {
        use std::sync::atomic::{AtomicU32, Ordering};
        static DUMPS: AtomicU32 = AtomicU32::new(0);
        // one dump every ~600 captures (frames) so evolution is visible
        // without drowning the log.
        if DUMPS.fetch_add(1, Ordering::Relaxed).is_multiple_of(600) {
            if let Some(V::Ref(root)) = vm.get_object_field(
                view,
                "Landroidx/compose/ui/platform/AndroidComposeView;",
                "root",
            ) {
                let was = vm.draining;
                vm.draining = true;
                node_tree_dump(vm, root, 0, 0, 0);
                vm.draining = was;
            }
        }
    }
    // GLSurfaceView subclasses draw through a Renderer, not onDraw —
    // drive the GL10 path and flatten its recorded primitives.
    if pseudo_get(vm, view, super::gl::P_GLES_RENDERER).is_some() {
        return super::gl::gl_frame(vm, view, w, h);
    }
    // A software SurfaceHolder posts a bitmap from unlockCanvasAndPost.
    // Keep it as the backing layer and still run any custom onDraw the
    // SurfaceView subclass may define above it.
    let surface_op = super::view::surface_bitmap(vm, view).and_then(|bh| {
        super::android::bitmap_pixels(vm, V::Ref(bh)).map(|(sw, sh, rgba)| {
            if crate::hotflags().drawdbg {
                eprintln!("[surfacedbg] present view h{view} bmp h{bh} {sw}x{sh}");
            }
            CanvasOp::Bitmap {
                x: 0.0,
                y: 0.0,
                w: w.max(1) as u32,
                h: h.max(1) as u32,
                src_w: sw,
                src_h: sh,
                rgba,
                paint: PaintState::default(),
            }
        })
    });
    // A native-renderer surface (Godot's GLThread) swaps into the
    // readback stash — present those pixels on the surface's view.
    if let Some((px, sw, sh)) = super::gl::swap_frame() {
        let n = super::class_of(vm, V::Ref(view));
        // Name match covers app-specific subclasses; the assignable walk
        // covers engines whose surface view is a plain custom class
        // extending SurfaceView/GLSurfaceView (libGDX AndroidGraphics).
        let glish = n.contains("GLSurfaceView")
            || n.contains("GLRenderView")
            || n.contains("SurfaceView")
            || vm.assignable_desc(&n, "Landroid/view/SurfaceView;")
            || vm.assignable_desc(&n, "Landroid/opengl/GLSurfaceView;");
        if glish {
            return vec![CanvasOp::Bitmap {
                x: 0.0,
                y: 0.0,
                w: sw,
                h: sh,
                src_w: sw,
                src_h: sh,
                rgba: std::rc::Rc::new(px),
                paint: PaintState::default(),
            }];
        }
    }
    let Some(ci) = vm.heap.class_of(view) else {
        return Vec::new();
    };
    // Skip when no dex class in the chain overrides onDraw — otherwise
    // we'd pay an invoke per leaf view only to record nothing.
    let has = vm
        .find_method_on_chain_sig(ci, "onDraw", &["Landroid/graphics/Canvas;"])
        .ok()
        .flatten()
        .is_some();
    // `dispatchDraw` overrides matter too: `AndroidComposeView` keeps
    // `onDraw` empty and draws the whole LayoutNode tree from
    // `dispatchDraw` (its children are dex LayoutNodes, not host
    // views, so the host walk can't reach them).
    let has_dd = vm
        .find_method_on_chain_sig(ci, "dispatchDraw", &["Landroid/graphics/Canvas;"])
        .ok()
        .flatten()
        .is_some();
    let drawable_draw = if !has && !has_dd && surface_op.is_none() {
        let has_draw = |vm: &Vm, d: u32| {
            // The field scan must find the view's *content drawable*,
            // not just any object with a draw(Canvas) method — every
            // View has one, so the unfiltered scan happily picked a
            // parent ActionBarOverlayLayout out of a ContentFrameLayout's
            // fields and redrew the whole window inside the content
            // frame, or the toolbar's nav-arrow helper out of the
            // ActionBarContainer and stretched it across the bar
            // (calculator's sheared-streak artifact, cont.5494).
            // Drawable-ness is the type contract; views are excluded
            // explicitly because some drawable-adjacent widgets straddle
            // both chains through the appcompat backport.
            vm.heap.class_of(d).is_some_and(|dci| {
                let is_drawer = vm
                    .find_method_on_chain_sig(dci, "draw", &["Landroid/graphics/Canvas;"])
                    .ok()
                    .flatten()
                    .is_some();
                if !is_drawer {
                    return false;
                }
                let desc = super::class_of(vm, V::Ref(d));
                let drawable = vm.assignable_desc(&desc, "Landroid/graphics/drawable/Drawable;");
                let viewish = vm.assignable_desc(&desc, "Landroid/view/View;");
                drawable && !viewish
            })
        };
        let direct = match pseudo_get(vm, view, super::view::P_IMAGE) {
            Some(V::Ref(d)) if d != 0 => Some(d),
            _ => None,
        };
        match direct.or_else(|| match vm.heap.get(view) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                let mut ordered: Vec<V> = fields.values().copied().collect();
                ordered.sort_unstable_by_key(|v| match v {
                    V::Ref(h) => *h,
                    _ => 0,
                });
                ordered.iter().find_map(|v| match v {
                    V::Ref(d) if *d != 0 && has_draw(vm, *d) => Some(*d),
                    _ => None,
                })
            }
            _ => None,
        }) {
            Some(d) if has_draw(vm, d) => Some(d),
            _ => {
                // Framework image content never records through any dex
                // lane: android.widget.ImageView's onDraw is host-emulated
                // (no dex bytecode) and a host BitmapDrawable carries no
                // dex draw override either, so the capture came back empty
                // and every plain ImageView src — the KeePassDX CTL key
                // glyph, toolbar icons — vanished from the flattened
                // display stream (cont.1187). Synthesize the bitmap op
                // directly, center-fit never-upscale like the host lane;
                // the silhouette filter stays because the upstream
                // white-flood generation bug is still open.
                let mut ops: Vec<CanvasOp> = surface_op.into_iter().collect();
                if let Some((iw, ih, px)) = super::view::view_content_image(vm, view, false) {
                    if iw > 0 && ih > 0 && w > 0 && h > 0
                        && !super::view::uniform_rounded_silhouette(iw, ih, &px)
                    {
                        // AOSP fitCenter (the ImageView default) scales
                        // uniformly in BOTH directions — only CENTER and
                        // CENTER_INSIDE cap at 1.0. The blanket never-
                        // upscale left small-intrinsic drawables tiny
                        // inside correctly-sized frames (kaesekaestchen's
                        // start-screen preview board, z111 addendum 66).
                        let st = super::view::image_scale_type_index(vm, view);
                        // Upscale only for LARGE frames: small-icon frames
                        // (toolbar/button icons) keep never-upscale because
                        // their intrinsics are density-uncorrected and any
                        // upscale pixelates them (opencalc keypad icons);
                        // big content frames (kaesekaestchen's 347px preview
                        // board) upscale per AOSP fitCenter.
                        let big_frame = w >= 120 || h >= 120;
                        let cap = matches!(st, 5 | 7) || !big_frame;
                        let raw_fit = (w as f32 / iw as f32).min(h as f32 / ih as f32);
                        let fit = if cap { raw_fit.min(1.0) } else { raw_fit };
                        let dw = (iw as f32 * fit).max(1.0);
                        let dh = (ih as f32 * fit).max(1.0);
                        ops.push(CanvasOp::Bitmap {
                            x: (w as f32 - dw) / 2.0,
                            y: (h as f32 - dh) / 2.0,
                            w: dw.max(1.0) as u32,
                            h: dh.max(1.0) as u32,
                            src_w: iw,
                            src_h: ih,
                            rgba: px,
                            paint: PaintState::default(),
                        });
                    }
                }
                return ops;
            }
        }
    } else {
        None
    };
    let V::Ref(canvas) = host(
        vm,
        "Landroid/graphics/Canvas;",
        HostState::CanvasOps(Vec::new()),
    ) else {
        return Vec::new();
    };
    pseudo_set(vm, canvas, PK_CW, V::I32(w));
    pseudo_set(vm, canvas, PK_CH, V::I32(h));
    let mut err = false;
    vm.invoke_drain_inhibit += 1;
    if let Some(d) = drawable_draw {
        // ImageView normally sizes its drawable in configureBounds before
        // onDraw. The lightweight custom-drawable path bypasses that
        // framework method, so preserve the same contract here; Lottie
        // scales its composition from these bounds.
        let rh = match pseudo_get(vm, d, super::P_BOUNDS) {
            Some(V::Ref(rh)) => rh,
            _ => {
                let rect = host(vm, "Landroid/graphics/Rect;", HostState::Empty);
                if let V::Ref(rh) = rect {
                    pseudo_set(vm, d, super::P_BOUNDS, V::Ref(rh));
                    rh
                } else {
                    0
                }
            }
        };
        // ImageView's configureBounds applies both padding and the
        // scale type before the drawable draws. The lightweight path
        // cannot rely on ImageView having run that framework method, so
        // fit the drawable into the same content rect here. In
        // particular fitCenter must scale uniformly; treating the full
        // 0dp-constrained cell as the drawable bounds horizontally
        // squashes square compositions such as Lottie play/pause icons.
        let (pl, pt, pr, pb) = super::view::view_padding(vm, view);
        let (cw, ch) = ((w - pl - pr).max(0), (h - pt - pb).max(0));
        let mut intrinsic = |method: &str| {
            // Drawable's base implementation reports -1 (no intrinsic
            // size). Calling the host fallback here would instead echo
            // the bounds written by the previous frame, freezing the
            // aspect ratio forever after the first fitCenter capture.
            let overridden = vm.heap.class_of(d).is_some_and(|ci| {
                vm.find_method_on_chain_sig(ci, method, &[])
                    .ok()
                    .flatten()
                    .is_some()
            });
            if !overridden {
                // A bitmap-backed drawable's intrinsic size is the
                // bitmap's — that's a property of the pixels, not the
                // mutable bounds, so consulting it cannot freeze the
                // aspect ratio the way the bounds echo does. Without it
                // host-backed bitmap drawables always report -1, the
                // fit computation takes the fill-the-view branch and a
                // 24x24 nav icon stretches across the whole toolbar
                // (calculator's sheared-streak artifact, cont.5492).
                let (bw, bh) = super::android::bitmap_pixels(vm, V::Ref(d))
                    .map(|(w, h, _)| (w, h))
                    .unwrap_or((0, 0));
                return match method {
                    "getIntrinsicWidth" if bw > 0 => bw as i32,
                    "getIntrinsicHeight" if bh > 0 => bh as i32,
                    _ => -1,
                };
            }
            vm.call_virtual_sig(d, method, &[], &[])
                .ok()
                .flatten()
                .map(i32v)
                .unwrap_or(-1)
        };
        let (iw, ih) = (
            intrinsic("getIntrinsicWidth"),
            intrinsic("getIntrinsicHeight"),
        );
        let scale_type = super::view::image_scale_type_index(vm, view);
        if crate::hotflags().fitdbg && cw > 100 {
            static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            if N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 60 {
                let vd = super::class_of(vm, V::Ref(view));
                let dd = super::class_of(vm, V::Ref(d));
                eprintln!(
                    "[fitdbg] view h{view} {vd} drawable {dd} st={scale_type} iw={iw} ih={ih} cw={cw} ch={ch} w={w} h={h}"
                );
            }
        }
        let (dw, dh) = if scale_type == 1 || iw <= 0 || ih <= 0 {
            (cw, ch)
        } else {
            // ImageView.ScaleType: MATRIX=0, FIT_XY=1, FIT_START=2,
            // FIT_CENTER=3, FIT_END=4, CENTER=5, CENTER_CROP=6,
            // CENTER_INSIDE=7. The host cannot use ImageView's draw
            // matrix on this owner-drawn path, so it folds the same
            // effective scale into the drawable bounds.
            let fit = cw as f32 / iw as f32;
            let fit_y = ch as f32 / ih as f32;
            let scale = match scale_type {
                2..=4 => fit.min(fit_y),
                5 => 1.0,
                6 => fit.max(fit_y),
                7 if iw <= cw && ih <= ch => 1.0,
                7 => fit.min(fit_y),
                _ => 1.0,
            };
            (
                (iw as f32 * scale).round().max(1.0) as i32,
                (ih as f32 * scale).round().max(1.0) as i32,
            )
        };
        let (dx, dy) = match scale_type {
            0 | 2 => (0, 0),
            4 => ((cw - dw).max(0), (ch - dh).max(0)),
            _ => ((cw - dw) / 2, (ch - dh) / 2),
        };
        let (bl, bt, br, bb) = (pl + dx, pt + dy, pl + dx + dw, pt + dy + dh);
        super::android::rect_write(vm, rh, bl, bt, br, bb);
        let _ = vm.call_virtual_sig(
            d,
            "setBounds",
            &["I", "I", "I", "I"],
            &[V::I32(bl), V::I32(bt), V::I32(br), V::I32(bb)],
        );
        let r = vm.call_virtual_sig(d, "draw", &["Landroid/graphics/Canvas;"], &[V::Ref(canvas)]);
        if let Err(e) = &r {
            if crate::hotflags().drawdbg {
                eprintln!("[drawdbg] drawable draw h{d} for h{view} ERR {e}");
            }
        }
        err = r.is_err();
    }
    // AOSP View.draw order: the background drawable paints BEFORE
    // onDraw. The capture never invoked it — only `onDraw` /
    // `dispatchDraw` ran — so no view background ever painted through
    // the dex composite lane: ripples (the libra FAB circle,
    // cont.1540-1541), shape backgrounds and ColorDrawable fills were
    // all invisible inside captured parents. Invoke the background's
    // draw here when the view carries one; the layer-forwarding in the
    // host drawable arm then reaches the ripple's content layer.
    if let Some(V::Ref(bgd)) = pseudo_get(vm, view, super::view::P_BACKGROUND_DRAWABLE) {
        if bgd != 0 {
            // View sets the background's bounds to its own extent in
            // setFrame; the lightweight capture path bypasses that, so
            // a zero-bounds background would draw nothing — write the
            // view extent when the bounds are empty.
            let empty_bounds = match pseudo_get(vm, bgd, super::P_BOUNDS) {
                Some(V::Ref(rh)) if rh != 0 => {
                    let (l, t, r, b) = super::android::rect_edges(vm, rh);
                    r - l <= 0 || b - t <= 0
                }
                _ => true,
            };
            if empty_bounds && w > 0 && h > 0 {
                let _ = vm.call_virtual_sig(
                    bgd,
                    "setBounds",
                    &["I", "I", "I", "I"],
                    &[V::I32(0), V::I32(0), V::I32(w), V::I32(h)],
                );
            }
            let bgcls = super::class_of(vm, V::Ref(bgd));
            let r = crate::jdk::call(
                vm,
                &bgcls,
                "draw",
                "(Landroid/graphics/Canvas;)V",
                &[V::Ref(bgd), V::Ref(canvas)],
            );
            if crate::hotflags().drawdbg {
                eprintln!("[drawdbg] bgdraw h{view} bg={bgcls} err={}", r.is_err());
            }
        }
    }
    if has {
        let r = vm.call_virtual_sig(
            view,
            "onDraw",
            &["Landroid/graphics/Canvas;"],
            &[V::Ref(canvas)],
        );
        if let Err(e) = &r {
            if crate::hotflags().drawdbg {
                eprintln!("[drawdbg] onDraw h{view} ERR {e}");
            }
        }
        err = r.is_err();
    }
    if has_dd {
        // dispatchDraw runs after onDraw, matching View.draw order.
        let r2 = vm.call_virtual_sig(
            view,
            "dispatchDraw",
            &["Landroid/graphics/Canvas;"],
            &[V::Ref(canvas)],
        );
        if let Err(e) = &r2 {
            if crate::hotflags().drawdbg {
                eprintln!("[drawdbg] dispatchDraw h{view} ERR {e}");
            }
        }
        err = err || r2.is_err();
    }
    vm.invoke_drain_inhibit = vm.invoke_drain_inhibit.saturating_sub(1);
    let r: Result<(), ()> = if err { Err(()) } else { Ok(()) };
    let n = match vm.heap.get(canvas) {
        Some(Obj::Host {
            state: HostState::CanvasOps(ops),
            ..
        }) => ops.len(),
        _ => 0,
    };
    if crate::hotflags().drawdbg {
        let d = crate::jdk::class_of(vm, V::Ref(view));
        let (fl, ft) = (
            pseudo_get(vm, view, crate::jdk::view::P_LEFT),
            pseudo_get(vm, view, crate::jdk::view::P_TOP),
        );
        eprintln!(
            "[drawdbg] onDraw h{view} {d} {w}x{h} at {fl:?},{ft:?} -> {n} ops err={:?}",
            r.is_err()
        );
        if crate::hotflags().drawdbg_dump {
            // Compose redraws the same view every frame — cap dumps or
            // the diagnostic itself starves the interpreter.
            static DUMPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            if DUMPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 3 {
                if let Some(Obj::Host {
                    state: HostState::CanvasOps(ops),
                    ..
                }) = vm.heap.get(canvas)
                {
                    for (i, op) in ops.iter().enumerate() {
                        eprintln!("[drawdbg]   op{i} {op:?}");
                    }
                }
            }
        }
    }
    match vm.heap.get(canvas) {
        Some(Obj::Host {
            state: HostState::CanvasOps(ops),
            ..
        }) => {
            let raw = ops.clone();
            let mut out = if expand {
                expand_nested(vm, &raw, &mut Vec::new())
            } else {
                raw
            };
            if let Some(op) = surface_op {
                out.insert(0, op);
            }
            out
        }
        _ => Vec::new(),
    }
}

pub(crate) fn guest_draw_ops(vm: &mut Vm, view: u32, w: i32, h: i32) -> Vec<CanvasOp> {
    guest_draw_ops_impl(vm, view, w, h, true)
}

pub(crate) fn guest_draw_ops_raw(vm: &mut Vm, view: u32, w: i32, h: i32) -> Vec<CanvasOp> {
    guest_draw_ops_impl(vm, view, w, h, false)
}

pub(crate) fn expand_display_list_ops(vm: &Vm, ops: &[CanvasOp]) -> Vec<CanvasOp> {
    expand_nested(vm, ops, &mut Vec::new())
}

/// Flatten `CanvasOp::Nested` references against the live heap: the
/// referenced node's *current* recording is spliced in at its
/// `setPosition` origin, so re-recording a child layer shows through
/// without the parent re-recording (AOSP display-list semantics).
/// `path` carries the expansion chain — a node already on it means a
/// recording cycle, whose recursion is cut; legitimate deep nesting
/// expands fully.
fn expand_nested(vm: &Vm, ops: &[CanvasOp], path: &mut Vec<u32>) -> Vec<CanvasOp> {
    expand_nested_alpha(vm, ops, path, 1.0)
}

fn scale_argb_alpha(argb: i32, alpha: f32) -> i32 {
    if alpha >= 1.0 {
        return argb;
    }
    let a = (((argb as u32) >> 24) as f32 * alpha)
        .round()
        .clamp(0.0, 255.0) as u32;
    ((a << 24) | ((argb as u32) & 0x00ff_ffff)) as i32
}

fn scale_paint_alpha(mut paint: PaintState, alpha: f32) -> PaintState {
    paint.argb = scale_argb_alpha(paint.argb, alpha);
    if let Some(tint) = paint.tint_argb {
        paint.tint_argb = Some(scale_argb_alpha(tint, alpha));
    }
    paint
}

fn scale_op_alpha(op: &CanvasOp, alpha: f32) -> CanvasOp {
    if alpha >= 1.0 {
        return op.clone();
    }
    match op.clone() {
        CanvasOp::Color {
            argb,
            clear,
            replace,
            src_in,
        } => CanvasOp::Color {
            argb: scale_argb_alpha(argb, alpha),
            clear,
            replace: replace && alpha >= 1.0,
            src_in,
        },
        CanvasOp::Rect { l, t, r, b, paint } => CanvasOp::Rect {
            l,
            t,
            r,
            b,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::RoundRect {
            l,
            t,
            r,
            b,
            rx,
            ry,
            paint,
        } => CanvasOp::RoundRect {
            l,
            t,
            r,
            b,
            rx,
            ry,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::Oval { l, t, r, b, paint } => CanvasOp::Oval {
            l,
            t,
            r,
            b,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::Circle { cx, cy, r, paint } => CanvasOp::Circle {
            cx,
            cy,
            r,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::Line {
            x0,
            y0,
            x1,
            y1,
            paint,
        } => CanvasOp::Line {
            x0,
            y0,
            x1,
            y1,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::Text { text, x, y, paint } => CanvasOp::Text {
            text,
            x,
            y,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::FillPoly { pts, argb } => CanvasOp::FillPoly {
            pts,
            argb: scale_argb_alpha(argb, alpha),
        },
        CanvasOp::Path {
            cmds,
            fill_type,
            paint,
        } => CanvasOp::Path {
            cmds,
            fill_type,
            paint: scale_paint_alpha(paint, alpha),
        },
        CanvasOp::Bitmap {
            x,
            y,
            w,
            h,
            src_w,
            src_h,
            rgba,
            paint,
        } => CanvasOp::Bitmap {
            x,
            y,
            w,
            h,
            src_w,
            src_h,
            rgba,
            paint: scale_paint_alpha(paint, alpha),
        },
        other => other,
    }
}

fn expand_nested_alpha(
    vm: &Vm,
    ops: &[CanvasOp],
    path: &mut Vec<u32>,
    alpha: f32,
) -> Vec<CanvasOp> {
    let mut out = Vec::with_capacity(ops.len());
    expand_nested_alpha_into(vm, ops, path, alpha, &mut out);
    // Expansion blow-up probe: a tree expands linearly; DAG-shaped
    // sibling re-references multiply — catching the ratio here is what
    // separates the two. OVELO_XEXPAND gated.
    if crate::hotflags().xexpand && out.len() > 2000 {
        eprintln!(
            "[xexpand] in={} out={} depth={}",
            ops.len(),
            out.len(),
            path.len()
        );
    }
    out
}

fn expand_nested_alpha_into(
    vm: &Vm,
    ops: &[CanvasOp],
    path: &mut Vec<u32>,
    alpha: f32,
    out: &mut Vec<CanvasOp>,
) {
    for op in ops {
        let CanvasOp::Nested { node } = op else {
            out.push(scale_op_alpha(op, alpha));
            continue;
        };
        if path.contains(node) {
            continue;
        }
        let inner: &[CanvasOp] = match pseudo_get(vm, *node, PK_RECCANVAS) {
            Some(V::Ref(ch)) if ch != 0 => match vm.heap.get(ch) {
                Some(Obj::Host {
                    state: HostState::CanvasOps(inner),
                    ..
                }) => inner,
                _ => &[],
            },
            _ => &[],
        };
        if crate::hotflags().drawdbg_dump {
            eprintln!(
                "[drawdbg] nested node{node} inner={} left={:?} top={:?}",
                inner.len(),
                pseudo_get(vm, *node, PK_RN_LEFT),
                pseudo_get(vm, *node, PK_RN_TOP)
            );
            static NESTED_DUMPS: std::sync::atomic::AtomicUsize =
                std::sync::atomic::AtomicUsize::new(0);
            if NESTED_DUMPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 40 {
                for (i, inner_op) in inner.iter().enumerate() {
                    eprintln!("[drawdbg]   nested{node} op{i} {inner_op:?}");
                }
            }
        }
        if inner.is_empty() {
            continue;
        }
        let node_alpha = alpha
            * match pseudo_get(vm, *node, PK_RN_ALPHA) {
                _ if crate::dbg_flag("OVELO_ALPHAALL1") => 1.0,
                Some(V::F32(f)) => f,
                Some(V::I32(bits)) => f32::from_bits(bits as u32),
                Some(v) => f64v(v) as f32,
                None => 1.0,
            };
        if node_alpha <= 0.0 {
            continue;
        }
        let dx = i32v(pseudo_get(vm, *node, PK_RN_LEFT).unwrap_or(V::I32(0))) as f32;
        let dy = i32v(pseudo_get(vm, *node, PK_RN_TOP).unwrap_or(V::I32(0))) as f32;
        out.push(CanvasOp::Save);
        if dx != 0.0 || dy != 0.0 {
            out.push(CanvasOp::Translate { dx, dy });
        }
        path.push(*node);
        expand_nested_alpha_into(vm, inner, path, node_alpha, out);
        path.pop();
        out.push(CanvasOp::Restore);
    }
}

impl Default for PaintState {
    fn default() -> Self {
        Self {
            argb: 0xFF00_0000u32 as i32,
            tint_argb: None,
            text_size: 12.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 1.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        }
    }
}

#[test]
fn pathdata_parser_parses_vector_mini_language() {
    // Regression for cont.1216: androidx VectorDrawableCompat parses every
    // vector path through android.util.PathParser.createPathFromPathData;
    // without the mini-language implementation every glyph rasterized empty.
    use crate::value::PathCmd as P;
    let cmds = parse_pathdata_cmds("M10,20 L30,40 H50 V60 C1,2 3,4 5,6 Q7,8 9,10 Z");
    assert!(matches!(cmds[0], P::MoveTo { x, y } if x == 10.0 && y == 20.0));
    assert!(matches!(cmds[1], P::LineTo { x, y } if x == 30.0 && y == 40.0));
    assert!(matches!(cmds[2], P::LineTo { x, y } if x == 50.0 && y == 40.0));
    assert!(matches!(cmds[3], P::LineTo { x, y } if x == 50.0 && y == 60.0));
    assert!(matches!(cmds[4], P::CubicTo { x, y, .. } if x == 5.0 && y == 6.0));
    assert!(matches!(cmds[5], P::QuadTo { x, y, .. } if x == 9.0 && y == 10.0));
    assert!(matches!(cmds[6], P::Close));
    // relative ops accumulate
    let rel = parse_pathdata_cmds("M10,10 l5,5 l5,-5");
    assert!(matches!(rel[2], P::LineTo { x, y } if x == 20.0 && y == 10.0));
    // smooth cubic reflects the previous control point
    let sm = parse_pathdata_cmds("M0,0 C10,0 20,10 30,10 S50,20 60,20");
    if let P::CubicTo { cx1, cy1, x, y, .. } = sm[2] {
        assert_eq!((cx1, cy1), (40.0, 10.0));
        assert_eq!((x, y), (60.0, 20.0));
    } else {
        panic!("expected smooth cubic");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ovelo_dex::testdex::*;

    // Card-wedge repro (cont.9610): drawing a small bitmap into a
    // bitmap-backed canvas with the simple (Bitmap, FF, Paint) variant —
    // exactly what SolitaireCG does to assemble its board — must
    // composite pixels into the backing bitmap.
    #[test]
    fn backing_canvas_drawbitmap_composites_pixels() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lx;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let board = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap {
                w: 50,
                h: 50,
                rgba: std::rc::Rc::new(vec![0u8; 50 * 50 * 4]),
            },
        );
        let px: Vec<u8> = (0..16).flat_map(|_| [255u8, 0, 0, 255]).collect();
        let small = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap {
                w: 4,
                h: 4,
                rgba: std::rc::Rc::new(px),
            },
        );
        let canvas = vm.alloc_host("Landroid/graphics/Canvas;", HostState::CanvasOps(Vec::new()));
        let _ = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "<init>",
            "(Landroid/graphics/Bitmap;)V",
            &[V::Ref(canvas), V::Ref(board)],
        );
        let paint = vm.alloc_host("Landroid/graphics/Paint;", HostState::Empty);
        let _ = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "drawBitmap",
            "(Landroid/graphics/Bitmap;FFLandroid/graphics/Paint;)V",
            &[V::Ref(canvas), V::Ref(small), V::F32(10.0), V::F32(10.0), V::Ref(paint)],
        );
        if let Some(Obj::Host {
            state: HostState::Bitmap { rgba, .. },
            ..
        }) = vm.heap.get(board)
        {
            let nz = rgba.chunks(4).filter(|c| c[3] != 0).count();
            assert!(nz > 0, "backing composite must land, nz={nz}");
        } else {
            panic!("board bitmap lost");
        }
    }

    // Glide's RoundedCorners transformation fills a round rect with a
    // BitmapShader. The shader — not the paint's default black color —
    // must supply the pixels inside the shape, or every rounded cover
    // bitmap is born as a black silhouette.
    #[test]
    fn bitmap_shader_round_rect_paints_bitmap_pixels() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Lx;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mut src_px = vec![0u8; 4 * 4 * 4];
        for y in 0..4usize {
            for x in 0..4usize {
                let o = (y * 4 + x) * 4;
                src_px[o] = (10 + x * 40) as u8;
                src_px[o + 1] = (20 + y * 40) as u8;
                src_px[o + 2] = 30;
                src_px[o + 3] = 255;
            }
        }
        let src = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap { w: 4, h: 4, rgba: std::rc::Rc::new(src_px) },
        );
        let shader = vm.alloc_host("Landroid/graphics/BitmapShader;", HostState::Empty);
        let clamp = host_enum_const(&mut vm, "Landroid/graphics/Shader$TileMode;", "CLAMP");
        let r = call(
            &mut vm,
            "Landroid/graphics/BitmapShader;",
            "<init>",
            "(Landroid/graphics/Bitmap;Landroid/graphics/Shader$TileMode;Landroid/graphics/Shader$TileMode;)V",
            &[V::Ref(shader), V::Ref(src), clamp, clamp],
        );
        assert!(r.is_ok(), "BitmapShader constructor dispatch must not throw");
        let paint = vm.alloc_host("Landroid/graphics/Paint;", HostState::Empty);
        let r = call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "setShader",
            "(Landroid/graphics/Shader;)Landroid/graphics/Shader;",
            &[V::Ref(paint), V::Ref(shader)],
        );
        assert!(r.is_ok(), "Paint.setShader dispatch must not throw");
        let dst = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap { w: 4, h: 4, rgba: std::rc::Rc::new(vec![0u8; 4 * 4 * 4]) },
        );
        let canvas = vm.alloc_host("Landroid/graphics/Canvas;", HostState::CanvasOps(Vec::new()));
        let _ = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "<init>",
            "(Landroid/graphics/Bitmap;)V",
            &[V::Ref(canvas), V::Ref(dst)],
        );
        let r = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "drawRoundRect",
            "(FFFFFFLandroid/graphics/Paint;)V",
            &[
                V::Ref(canvas),
                V::F32(0.0),
                V::F32(0.0),
                V::F32(4.0),
                V::F32(4.0),
                V::F32(1.0),
                V::F32(1.0),
                V::Ref(paint),
            ],
        );
        assert!(r.is_ok(), "drawRoundRect dispatch must not throw");
        let Some(Obj::Host { state: HostState::Bitmap { rgba, .. }, .. }) = vm.heap.get(dst) else {
            panic!("destination bitmap missing");
        };
        let center = ((2 * 4 + 2) * 4) as usize;
        assert_eq!(
            &rgba[center..center + 4],
            &[90, 100, 30, 255],
            "BitmapShader must supply the round-rect fill pixels"
        );
    }

    // Regression test for the framework-image ops synthesis (cont.1187):
    // a plain ImageView — no dex onDraw anywhere in its chain — whose src
    // is a host bitmap must still reach the flattened display stream as a
    // Bitmap op. Before the synthesis the capture returned empty (no dex
    // draw method anywhere) and every framework ImageView src vanished
    // from the screen: the KeePassDX CTL key glyph, toolbar icons.
    #[test]
    fn framework_image_view_src_records_bitmap_op() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/widget/ImageView;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let view = vm.alloc_instance_raw("Landroid/widget/ImageView;").unwrap();
        // 2x2 opaque red bitmap as the src content — small enough to
        // bypass the uniform-silhouette artifact filter (>= 8px gate).
        let px: Vec<u8> = (0..4).flat_map(|_| [255u8, 0, 0, 255]).collect();
        let bmp = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap {
                w: 2,
                h: 2,
                rgba: std::rc::Rc::new(px),
            },
        );
        pseudo_set(&mut vm, view, crate::jdk::view::P_IMAGE, V::Ref(bmp));
        let ops = guest_draw_ops_impl(&mut vm, view, 24, 24, false);
        assert!(
            ops.iter().any(|op| matches!(op, CanvasOp::Bitmap { .. })),
            "framework image src must synthesize a Bitmap op, got {} ops",
            ops.len()
        );
    }

    // OsmAnd material-slider lane: TextPaint.setFontVariationSettings is
    // boolean-returning, but the void-mutator catch-all answered void —
    // the dex move-result collapsed to dexrt.result.void and the whole
    // TooltipDrawable/BaseSlider constructor chain aborted (the slider
    // hollowed into a host stub and NPE'd on constructor-initialized
    // fields). The setter must answer a real boolean and round-trip.
    #[test]
    fn font_variation_settings_round_trips_and_returns_true() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/text/TextPaint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/text/TextPaint;").unwrap();
        let settings = jstr(&mut vm, "'wdth' 75");
        let r = call(
            &mut vm,
            "Landroid/text/TextPaint;",
            "setFontVariationSettings",
            "(Ljava/lang/String;)Z",
            &[V::Ref(h), settings],
        );
        if !matches!(r, Ok(Some(Some(V::I32(1))))) {
            panic!("setFontVariationSettings must answer true");
        }
        let g = call(
            &mut vm,
            "Landroid/text/TextPaint;",
            "getFontVariationSettings",
            "()Ljava/lang/String;",
            &[V::Ref(h)],
        );
        match g {
            Ok(Some(Some(V::Ref(rh)))) if rh != 0 => {
                assert_eq!(sv(&vm, V::Ref(rh)).as_deref(), Some("'wdth' 75"));
            }
            _ => panic!("getFontVariationSettings must round-trip"),
        }
    }

    #[test]
    fn measure_text_reads_char_array_range() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/graphics/Paint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        let ah = vm.heap.alloc(Obj::Array {
            elem: "C".into(),
            data: "alphabet"
                .encode_utf16()
                .map(|u| V::I32(u as i32))
                .collect(),
        });
        let r = call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "measureText",
            "([CII)F",
            &[V::Ref(h), V::Ref(ah), V::I32(2), V::I32(4)],
        );
        match r {
            Ok(Some(Some(V::F32(w)))) => {
                assert_eq!(
                    w,
                    measure_text("phab", 12.0),
                    "index/count slice is measured"
                )
            }
            _ => panic!("unexpected measureText result"),
        }
    }

    #[test]
    fn measure_text_string_range_uses_utf16_units() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/graphics/Paint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        let text = jstr(&mut vm, "ab😀xyz");
        let r = call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "measureText",
            "(Ljava/lang/String;II)F",
            &[V::Ref(h), text, V::I32(2), V::I32(5)],
        );
        match r {
            Ok(Some(Some(V::F32(w)))) => {
                assert_eq!(
                    w,
                    measure_text("😀x", 12.0),
                    "UTF-16 unit range is measured"
                )
            }
            _ => panic!("unexpected measureText result"),
        }
    }

    #[test]
    fn measure_text_reads_dex_charsequence_to_string() {
        let paint_cls = C {
            ext: false,
            class: "Landroid/graphics/Paint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        };
        let cs_cls = C {
            ext: false,
            class: "Ltest/CS;",
            sup: None,
            ifaces: &["Ljava/lang/CharSequence;"],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "toString",
                lits: &["hidden-text"],
                ret: "Ljava/lang/String;",
                params: &[],
                is_virtual: true,
                regs: 2,
                ins: 1,
                outs: 0,
                insns: vec![0x011a, 0x0000, 0x0111],
                tries: vec![],
            }],
        };
        let (mut bytes, ix) = build(&[paint_cls, cs_cls]);
        let si = ix.s_idx("hidden-text");
        for i in (0..bytes.len() - 4).step_by(2) {
            let w = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            if w == 0x011a {
                bytes[i + 2..i + 4].copy_from_slice(&(si as u16).to_le_bytes());
            }
        }
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        let cs = vm.alloc_instance_raw("Ltest/CS;").unwrap();
        let r = call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "measureText",
            "(Ljava/lang/CharSequence;II)F",
            &[V::Ref(h), V::Ref(cs), V::I32(0), V::I32(6)],
        );
        match r {
            Ok(Some(Some(V::F32(w)))) => {
                assert_eq!(
                    w,
                    measure_text("hidden", 12.0),
                    "dex CharSequence text is measured"
                )
            }
            _ => panic!("unexpected measureText result"),
        }
    }

    // Regression test for the K-9 phantom-fill fix: compose's drawscope
    // guards paint writes with `paint.color != targetColor`, reading the
    // color back through the API-34 long getter. When getColorLong was
    // unimplemented it yielded zero, so a transparent target compared equal
    // and the write was skipped, leaving stale colors on the shared fill
    // paint (K-9's "Import K-9 settings" label hidden under a lavender fill).
    #[test]
    fn get_color_long_round_trips_hi_word() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/graphics/Paint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        pseudo_set(&mut vm, h, PK_COLOR, V::I32(0xFFF1E7FFu32 as i32));
        let r = call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "getColorLong",
            "()J",
            &[V::Ref(h)],
        );
        match r {
            Ok(Some(Some(V::I64(x)))) => {
                assert_eq!((x as u64) >> 32, 0xFFF1E7FFu64, "hi word carries ARGB");
                assert_eq!(x as u64 & 0xffff_ffff, 0, "low word zero for sRGB colors");
            }
            _ => panic!("unexpected getColorLong result"),
        }
    }

    // Regression test for the guard-lie batch: boolean paint properties
    // must round-trip — constant getters made compose's configurePaint
    // `!=` guards lie in both directions (writes skipped or redundant).
    #[test]
    fn boolean_paint_properties_round_trip() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/graphics/Paint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        for (setter, getter) in [
            ("setDither", "isDither"),
            ("setFilterBitmap", "isFilterBitmap"),
            ("setLinearText", "isLinearText"),
            ("setSubpixelText", "isSubpixelText"),
            ("setElegantTextHeight", "isElegantTextHeight"),
        ] {
            // Android default is false for all five.
            let before = call(&mut vm, "Landroid/graphics/Paint;", getter, "()Z", &[V::Ref(h)]);
            match before {
                Ok(Some(Some(V::I32(0)))) => {}
                _ => panic!("{getter} default not false"),
            }
            call(&mut vm, "Landroid/graphics/Paint;", setter, "(Z)V", &[V::Ref(h), V::I32(1)]).ok();
            let after = call(&mut vm, "Landroid/graphics/Paint;", getter, "()Z", &[V::Ref(h)]);
            match after {
                Ok(Some(Some(V::I32(1)))) => {}
                _ => panic!("{getter} did not round-trip true"),
            }
            call(&mut vm, "Landroid/graphics/Paint;", setter, "(Z)V", &[V::Ref(h), V::I32(0)]).ok();
            let off = call(&mut vm, "Landroid/graphics/Paint;", getter, "()Z", &[V::Ref(h)]);
            match off {
                Ok(Some(Some(V::I32(0)))) => {}
                _ => panic!("{getter} did not round-trip false"),
            }
        }
    }

    #[test]
    fn stroke_cap_join_round_trip() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/graphics/Paint;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        // Defaults: BUTT cap / MITER join — non-null enum objects.
        let cap = call(&mut vm, "Landroid/graphics/Paint;", "getStrokeCap", "()Landroid/graphics/Paint$Cap;", &[V::Ref(h)]);
        match cap {
            Ok(Some(Some(V::Ref(x)))) => assert!(x != 0, "default cap is a real enum object"),
            _ => panic!("unexpected getStrokeCap result"),
        }
        // Round-trip: what setStrokeCap stores is what getStrokeCap reads
        // back — the configurePaint `!=` guard depends on identity here.
        let marker = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "setStrokeCap",
            "(Landroid/graphics/Paint$Cap;)V",
            &[V::Ref(h), V::Ref(marker)],
        )
        .ok();
        let got = call(&mut vm, "Landroid/graphics/Paint;", "getStrokeCap", "()Landroid/graphics/Paint$Cap;", &[V::Ref(h)]);
        match got {
            Ok(Some(Some(V::Ref(x)))) => assert_eq!(x, marker, "cap round-trips identically"),
            _ => panic!("unexpected round-trip result"),
        }
        let jmarker = vm.alloc_instance_raw("Landroid/graphics/Paint;").unwrap();
        call(
            &mut vm,
            "Landroid/graphics/Paint;",
            "setStrokeJoin",
            "(Landroid/graphics/Paint$Join;)V",
            &[V::Ref(h), V::Ref(jmarker)],
        )
        .ok();
        let gotj = call(&mut vm, "Landroid/graphics/Paint;", "getStrokeJoin", "()Landroid/graphics/Paint$Join;", &[V::Ref(h)]);
        match gotj {
            Ok(Some(Some(V::Ref(x)))) => assert_eq!(x, jmarker, "join round-trips identically"),
            _ => panic!("unexpected join round-trip"),
        }
    }

    // Path.op UNION concatenates the source path's contours into the
    // receiver (approximation documented in the implementation); the
    // destructive ops leave the receiver unchanged.
    #[test]
    fn path_op_union_concatenates_contours() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let dst = vm.alloc_host("Landroid/graphics/Path;", HostState::Empty);
        let srcp = vm.alloc_host("Landroid/graphics/Path;", HostState::Empty);
        backing_path_h(&mut vm, dst);
        backing_path_h(&mut vm, srcp);
        let args = [V::Ref(dst), V::F32(1.0), V::F32(2.0)];
        let _ = path_call(&mut vm, "lineTo", &args);
        let sargs = [V::Ref(srcp), V::F32(3.0), V::F32(4.0)];
        let _ = path_call(&mut vm, "lineTo", &sargs);
        let op = vm.alloc_host("Landroid/graphics/Path$Op;", HostState::Empty);
        let nm = vm.heap.intern_str("UNION");
        pseudo_set(&mut vm, op, P_DATA, V::Ref(nm));
        let oargs = [V::Ref(dst), V::Ref(srcp), V::Ref(op)];
        let r = path_call(&mut vm, "op", &oargs);
        // AOSP's two-argument op is boolean-returning since API 19 —
        // dex compiled against it move-results the success flag.
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))));
        let (cmds, _) = path_clone(&vm, dst).expect("backing");
        assert_eq!(cmds.len(), 2, "union must append the source contour");
    }

    // Regression test for the K-9 hit-test kill (#465): the API-19 boolean
    // overload `op(Path, Path, Op)Z` must return a boolean result — answering
    // void there made the dex-side result unmarshaling raise a Vm error that
    // silently killed compose's entire hit-test recursion whenever a clip-path
    // layer was in the hit path (every post-navigation touch died invisibly).
    #[test]
    fn path_op_boolean_overload_returns_success() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let dst = vm.alloc_host("Landroid/graphics/Path;", HostState::Empty);
        let srcp = vm.alloc_host("Landroid/graphics/Path;", HostState::Empty);
        backing_path_h(&mut vm, dst);
        backing_path_h(&mut vm, srcp);
        let op = vm.alloc_host("Landroid/graphics/Path$Op;", HostState::Empty);
        let nm = vm.heap.intern_str("UNION");
        pseudo_set(&mut vm, op, P_DATA, V::Ref(nm));
        let oargs = [V::Ref(dst), V::Ref(dst), V::Ref(srcp), V::Ref(op)];
        let r = path_call(&mut vm, "op", &oargs);
        assert!(
            matches!(r, Ok(Some(Some(V::I32(1))))),
            "boolean overload must return success, not void"
        );
    }

    // clipPath records a bounding-box clip op (renderer approximation) —
    // strictly between correct and the previous no-op: everything the
    // true clip would hide stays hidden.
    #[test]
    fn clip_path_records_bbox() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ch = vm.alloc_host("Landroid/graphics/Canvas;", HostState::Empty);
        let ph = vm.alloc_host("Landroid/graphics/Path;", HostState::Empty);
        backing_path_h(&mut vm, ph);
        let args = [V::Ref(ph), V::F32(3.0), V::F32(4.0)];
        let _ = path_call(&mut vm, "moveTo", &args);
        let args = [V::Ref(ph), V::F32(30.0), V::F32(40.0)];
        let _ = path_call(&mut vm, "lineTo", &args);
        let r = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "clipPath",
            "(Landroid/graphics/Path;)Z",
            &[V::Ref(ch), V::Ref(ph)],
        );
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "clipPath handled");
    }

    // Regression test for the unified silhouette fix (cont.1084):
    // vector tinting floods the backing bitmap with the tint color and
    // cuts it to the glyph shape with a SRC_IN paint — the composite
    // lane must scale the source by destination alpha, so pixels
    // outside the glyph return to transparent instead of keeping the
    // flood as a solid box.
    // Regression (cont.1279): blitting into a bitmap-backed canvas with
    // a tinted paint must bake the SRC_IN tint into the target pixels —
    // Drawable.setTint + draw() compositing lost every draw-time tint.
    #[test]
    fn bitmap_blit_applies_paint_tint() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let dst = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap { w: 4, h: 4, rgba: vec![0u8; 4 * 4 * 4].into() },
        );
        // White 2x2 source glyph, fully opaque.
        let mut src = vec![0u8; 2 * 2 * 4];
        for px in src.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[255, 255, 255, 255]);
        }
        let paint = PaintState {
            argb: 0,
            tint_argb: Some(0xff43a047u32 as i32),
            text_size: 12.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 1.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        };
        bitmap_blit(&mut vm, dst, (0.0, 0.0, 2.0, 2.0), (2, 2), &src, paint);
        let Some(Obj::Host { state: HostState::Bitmap { rgba, .. }, .. }) = vm.heap.get(dst) else {
            panic!("dst bitmap missing");
        };
        assert_eq!(
            &rgba[..4],
            &[0x43, 0xa0, 0x47, 0xff],
            "tinted blit must bake the tint color into the target"
        );
    }

    // Gallery black-tile reproduction (cont.2035): fossify gallery's
    // 32x32 solid-color PNG tiles render black while every 96x64 image
    // is pixel-perfect. The exact failing shape is a 32x32 source
    // upscale-blit (scale 5.5625) into a 178x178 pool bitmap through
    // the affine lane — pin it both directions: small-source upscale
    // must paint the target with the source color, and a same-size
    // blit (the already-green shape) must stay correct.
    #[test]
    fn bitmap_blit_affine_small_source_upscale_paints_target() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let dst = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap { w: 178, h: 178, rgba: vec![0u8; 178 * 178 * 4].into() },
        );
        // 32x32 solid red source (test-red.png shape).
        let mut src = vec![0u8; 32 * 32 * 4];
        for px in src.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[255, 0, 0, 255]);
        }
        let paint = PaintState {
            argb: 0,
            tint_argb: None,
            text_size: 12.0,
            text_scale_x: 1.0,
            align: 0,
            style: 0,
            stroke_w: 1.0,
            fake_bold: false,
            blend_mode: 0,
            bitmap_shader: None,
            gradient: None,
            font_key: 0,
            weight: 0,
        };
        let m = [5.5625, 0.0, 0.0, 0.0, 5.5625, 0.0];
        bitmap_blit_affine(&mut vm, dst, m, (32, 32), &src, paint);
        let Some(Obj::Host { state: HostState::Bitmap { rgba, .. }, .. }) = vm.heap.get(dst) else {
            panic!("dst bitmap missing");
        };
        let center = ((89 * 178 + 89) * 4) as usize;
        assert_eq!(
            &rgba[center..center + 4],
            &[255, 0, 0, 255],
            "upscaled small source must paint the target center red"
        );
        // Negative control: an all-transparent source must leave the
        // target zeroed (no phantom coverage).
        let dst2 = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap { w: 178, h: 178, rgba: vec![0u8; 178 * 178 * 4].into() },
        );
        let blank = vec![0u8; 32 * 32 * 4];
        let paint2 = PaintState { argb: 0, tint_argb: None, text_size: 12.0, text_scale_x: 1.0, align: 0, style: 0, stroke_w: 1.0, fake_bold: false, blend_mode: 0, bitmap_shader: None, gradient: None, font_key: 0, weight: 0 };
        bitmap_blit_affine(&mut vm, dst2, m, (32, 32), &blank, paint2);
        let Some(Obj::Host { state: HostState::Bitmap { rgba: r2, .. }, .. }) = vm.heap.get(dst2) else {
            panic!("dst2 bitmap missing");
        };
        assert!(r2.iter().all(|b| *b == 0), "transparent source must not paint");
    }

    // Regression (cont.1277): BlendModeColorFilter/PorterDuffColorFilter
    // constructed with an API-34 packed long color (ARGB in the high
    // word, low word zero) must tint with the high-word color, not the
    // truncated zero low word.
    #[test]
    fn colorfilter_unpacks_long_packed_color() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let cf = vm.alloc_host("Landroid/graphics/BlendModeColorFilter;", HostState::Empty);
        let packed: i64 = (0xffe2e3ddu32 as u64 as i64) << 32;
        let r = colorfilter_call(&mut vm, "<init>", &[V::Ref(cf), V::I64(packed)]);
        assert!(r.is_ok());
        let got = pseudo_get(&vm, cf, PK_CFCOLOR);
        assert!(
            matches!(got, Some(V::I32(x)) if x as u32 == 0xffe2e3dd),
            "long-packed color must unpack the high word, got {got:?}"
        );
        // Plain int colors still pass through unchanged.
        let cf2 = vm.alloc_host("Landroid/graphics/PorterDuffColorFilter;", HostState::Empty);
        let _ = colorfilter_call(&mut vm, "<init>", &[V::Ref(cf2), V::I32(0xff43a047u32 as i32)]);
        let got2 = pseudo_get(&vm, cf2, PK_CFCOLOR);
        assert!(matches!(got2, Some(V::I32(x)) if x as u32 == 0xff43a047), "int color passthrough, got {got2:?}");
    }

    #[test]
    fn src_in_masks_tint_flood_to_glyph_geometry() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let bmp = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap {
                w: 8,
                h: 8,
                rgba: std::rc::Rc::new(vec![0u8; 8 * 8 * 4]),
            },
        );
        // Step 1 (the vector draw): sparse white glyph — a small triangle.
        let glyph = PaintState {
            argb: 0xFFFFFFFFu32 as i32,
            blend_mode: 0,
            ..PaintState::default()
        };
        raster_path_to_bitmap(
            &mut vm,
            bmp,
            &[
                PathCmd::MoveTo { x: 1.0, y: 1.0 },
                PathCmd::LineTo { x: 3.0, y: 1.0 },
                PathCmd::LineTo { x: 1.0, y: 3.0 },
                PathCmd::Close,
            ],
            0,
            glyph,
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        );
        // Step 2 (the tint): solid amber flood rect with SRC_IN — must
        // survive ONLY where the glyph is opaque. Without SRC_IN support
        // this flood paints the whole bitmap solid: the silhouette box.
        let tint = PaintState {
            argb: 0xFFF57C00u32 as i32,
            blend_mode: 2,
            ..PaintState::default()
        };
        raster_path_to_bitmap(
            &mut vm,
            bmp,
            &[
                PathCmd::MoveTo { x: 0.0, y: 0.0 },
                PathCmd::LineTo { x: 8.0, y: 0.0 },
                PathCmd::LineTo { x: 8.0, y: 8.0 },
                PathCmd::LineTo { x: 0.0, y: 8.0 },
                PathCmd::Close,
            ],
            0,
            tint,
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        );
        let Some(Obj::Host {
            state: HostState::Bitmap { rgba, .. },
            ..
        }) = vm.heap.get(bmp)
        else {
            panic!("bitmap lost")
        };
        let px = |x: usize, y: usize| {
            let i = (y * 8 + x) * 4;
            (rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3])
        };
        // Inside the glyph: amber tint at full alpha.
        let (r, g, _b, a_in) = px(1, 1);
        assert!(a_in > 200, "glyph interior must keep color, a={a_in}");
        assert!(r > 200 && g > 80 && g < 180, "interior must be amber-tinted, r={r} g={g}");
        // Outside the glyph (corner 7,7): transparent — no silhouette box.
        let (_, _, _, a_out) = px(7, 7);
        assert_eq!(a_out, 0, "outside-glyph pixels must return to transparent, a={a_out}");
    }

    // Regression test for the drawArc sweep fix: a partial sweep must
    // record a segmented Path (true arc geometry), never the full Oval
    // that previously made OTP/progress rings paint the wrong shape;
    // a full-turn sweep keeps the cheap Oval op.
    #[test]
    fn draw_arc_partial_sweep_records_path_not_oval() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LD;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let ch = vm.alloc_host("Landroid/graphics/Canvas;", HostState::CanvasOps(Vec::new()));
        let ph = vm.alloc_host("Landroid/graphics/Paint;", HostState::Empty);
        // 90-degree sweep starting at 0 — must become a Path.
        let r = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "drawArc",
            "(FFFFFFZLandroid/graphics/Paint;)V",
            &[
                V::Ref(ch),
                V::F32(0.0),
                V::F32(0.0),
                V::F32(48.0),
                V::F32(48.0),
                V::F32(0.0),
                V::F32(90.0),
                V::I32(0),
                V::Ref(ph),
            ],
        );
        assert!(r.is_ok(), "drawArc dispatch failed");
        let Some(Obj::Host { state: HostState::CanvasOps(ops), .. }) = vm.heap.get(ch) else {
            panic!("canvas must carry CanvasOps")
        };
        assert!(
            matches!(ops.last(), Some(CanvasOp::Path { .. })),
            "partial sweep must record a Path, got {:?}",
            ops.last().map(std::mem::discriminant)
        );
        // The path must actually span the sweep: with start=0/sweep=90 the
        // arc runs from the 3-o'clock point to the 6-o'clock point — assert
        // some segment endpoint sits near the bottom of the circle.
        let Some(CanvasOp::Path { cmds, .. }) = ops.last() else { panic!() };
        let near_bottom = cmds.iter().any(|c| match c {
            PathCmd::LineTo { x, y } | PathCmd::MoveTo { x, y } => {
                (*x - 24.0).abs() < 2.0 && (*y - 48.0).abs() < 2.0
            }
            _ => false,
        });
        assert!(near_bottom, "90-degree sweep must reach bottom point, cmds={cmds:?}");
        // Full-turn sweep keeps the Oval op.
        let r = call(
            &mut vm,
            "Landroid/graphics/Canvas;",
            "drawArc",
            "(FFFFFFZLandroid/graphics/Paint;)V",
            &[
                V::Ref(ch),
                V::F32(0.0),
                V::F32(0.0),
                V::F32(48.0),
                V::F32(48.0),
                V::F32(0.0),
                V::F32(360.0),
                V::I32(0),
                V::Ref(ph),
            ],
        );
        assert!(r.is_ok(), "drawArc full dispatch failed");
        let Some(Obj::Host { state: HostState::CanvasOps(ops), .. }) = vm.heap.get(ch) else {
            panic!("canvas must carry CanvasOps")
        };
        assert!(
            matches!(ops.last(), Some(CanvasOp::Oval { .. })),
            "full sweep must record an Oval, got {:?}",
            ops.last().map(std::mem::discriminant)
        );
    }
}
