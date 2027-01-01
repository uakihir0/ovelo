//! Minimal `<vector>` drawable rasterizer.
//!
//! Real APKs ship most icons as `<vector>` drawables in binary AXML.
//! `BitmapFactory.decodeResource` and `Resources.getDrawable` need actual
//! pixels so `ImageView`/`BitmapDrawable`/`setImage*` paths see a bitmap:
//! we parse `viewportWidth`/`viewportHeight`, the `<path>` `pathData`
//! mini-language and fill/stroke colors, then rasterize into RGBA8 with
//! scanline coverage (nonzero winding) at 4x supersampling.

use std::rc::Rc;

use ovelo_apk::manifest::{Element, Value};

use crate::res::ApkResources;
use crate::value::{HostState, V};
use crate::Vm;

use super::{arr, host, pseudo_get, pseudo_set, P_BITMAP_SLOT, P_DRAW_COLOR, P_INTRINSIC_H, P_INTRINSIC_W, P_LAYERS};

/// Marks a drawable object whose pixels the host rasterized ahead of
/// time (vector/bitmap shells). Virtual tint/state calls on these are
/// preempted to the host lanes because the dex implementation's
/// bookkeeping never reaches the host-rendered raster.
pub(crate) const P_RASTER_SHELL: u32 = u32::MAX - 5170;

/// Resources + theme the decode/color helpers consume — a `Vm` is not
/// needed, so foreign APK resources (installed-app icons) go through
/// the same path.
#[derive(Clone, Copy)]
pub(crate) struct RCtx<'a> {
    pub res: &'a ApkResources,
    pub theme: u32,
    /// Activity theme-overlay layer stack (base → leaf). AOSP resolves
    /// theme attributes against the WHOLE overlay chain — leaf-first —
    /// not just the leaf the runtime happens to track as `theme_id`.
    /// Rasterizing with only the leaf misses every attribute the base
    /// theme binds when an activity applies an overlay: vector fill
    /// colors decode transparent and the drawable paints nothing
    /// (randomix roulette wheel, z152).
    pub layers: &'a [u32],
    /// Drawable-graph recursion depth — a drawable reference cycle
    /// (an adaptive-icon layer pointing back at itself) must not
    /// recurse unboundedly: the launcher decodes foreign APK drawables,
    /// so a malformed icon would otherwise stack-overflow the host.
    pub depth: u8,
}

/// `RCtx` over the Vm's own bound resources, if any.
pub(crate) fn rctx(vm: &Vm) -> Option<RCtx<'_>> {
    Some(RCtx {
        res: vm.apk_res.as_ref()?,
        theme: vm.theme_id,
        layers: &vm.theme_layers,
        depth: 0,
    })
}

/// `RCtx` over the resources of a specific installed package — the
/// same drawable lookup means different tables per package because
/// every APK reuses the `0x7f` app namespace. `None` (or the guest
/// package itself) resolves exactly like [`rctx`].
pub(crate) fn rctx_pkg<'a>(vm: &'a mut Vm, pkg: Option<&str>) -> Option<RCtx<'a>> {
    let theme = vm.theme_id;
    let res = match pkg {
        Some(p) if !p.is_empty() => super::android::resources_for_package(vm, p)?,
        _ => vm.apk_res.as_deref()?,
    };
    // Foreign-package rasterization resolves against that package's own
    // tables; the host activity's overlay layers are not meaningful for
    // it, and the mutable borrow needed for the package lookup cannot
    // coexist with an immutable layers borrow. In-guest fills resolve
    // through `rctx` (layer-aware) — this lane is document/identity
    // inspection and foreign-icon decode.
    Some(RCtx { res, theme, layers: &[], depth: 0 })
}

/// Cached rasterization result: (w, h, rgba) or None when not drawable.
type CachedDrawable = Option<(u32, u32, Rc<Vec<u8>>)>;

/// Nine-patch stretchable-region divs: (horizontal segments, vertical segments).
type NinepatchDivs = (Vec<(i32, i32)>, Vec<(i32, i32)>);

thread_local! {
    /// (res_id, theme_id, package, exif-orientation) → rendered pixels (None = not an
    /// image we can make). Colors resolve through the current theme and
    /// res-ids repeat across packages, so both must be in the key.
    static NP_DIVS: std::cell::RefCell<std::collections::HashMap<u32, NinepatchDivs>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static DRAW_CACHE: std::cell::RefCell<
        hashbrown::HashMap<(u32, u32, String, bool), CachedDrawable>,
    > = std::cell::RefCell::new(hashbrown::HashMap::new());
}

/// Decode PNG/JPEG/WebP bytes to straight RGBA8 without metadata transforms.
pub(crate) fn decode_image_rgba8(bytes: &[u8]) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    decode_image_rgba8_impl(bytes, false)
}

/// Decode image bytes with JPEG EXIF orientation applied, matching
/// ImageDecoder rather than BitmapFactory.
pub(crate) fn decode_image_rgba8_oriented(bytes: &[u8]) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    decode_image_rgba8_impl(bytes, true)
}

fn decode_image_rgba8_impl(
    bytes: &[u8],
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    use image::ImageDecoder as _;
    let mut img = image::load_from_memory(bytes).ok()?;
    if exif_orientation && bytes.starts_with(&[0xff, 0xd8]) {
        if let Ok(mut dec) = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(bytes)) {
            if let Ok(orientation) = dec.orientation() {
                img.apply_orientation(orientation);
            }
        }
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, Rc::new(rgba.into_raw())))
}

/// Pixels for a `res/drawable` id: `<vector>` rasterized,
/// `<adaptive-icon>` composited, or PNG/JPEG/WebP decoded. `None` for
/// non-image resources.
/// Test/probe constructor: an RCtx over bare resources + a theme id.
#[cfg(test)]
pub(crate) fn rctx_standalone<'a>(res: &'a ApkResources, theme: u32) -> RCtx<'a> {
    RCtx { res, theme, layers: &[], depth: 0 }
}

/// Stretch-region divs of a nine-patch resource in file pixels, when
/// the resource is a `.9.png` decoded through the bitmap lane.
/// Consumed by the 9-slice fill lane; until that lands the accessor
/// is part of the verified decode contract.
#[allow(dead_code)]
pub(crate) fn ninepatch_divs(res_id: u32) -> Option<NinepatchDivs> {
    NP_DIVS.with(|c| c.borrow().get(&res_id).cloned())
}

pub(crate) fn drawable_bitmap(rv: RCtx<'_>, res_id: u32) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    drawable_bitmap_impl(rv, res_id, false)
}

/// Drawable pixels with EXIF orientation applied. This is ImageDecoder's
/// resource contract; ordinary BitmapFactory/resource loads intentionally
/// use the untransformed wrapper above.
pub(crate) fn drawable_bitmap_oriented(
    rv: RCtx<'_>,
    res_id: u32,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    drawable_bitmap_impl(rv, res_id, true)
}

fn drawable_bitmap_impl(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    if rv.depth >= 16 {
        return None;
    }
    let key = (
        res_id,
        rv.theme,
        rv.res.package_name().unwrap_or_default().to_owned(),
        exif_orientation,
    );
    if let Some(hit) = DRAW_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return hit;
    }
    let rdb = crate::dbg_flag("OVELO_RASTERDBG");
    if rdb {
        eprintln!("[rasterdbg] rasterize res={res_id:#x} theme={:#x}", rv.theme);
    }
    let out = render_shape(rv, res_id)
        .or_else(|| render_vector(rv, res_id))
        .or_else(|| render_animated_vector(rv, res_id, exif_orientation))
        .or_else(|| render_adaptive(rv, res_id, exif_orientation))
        .or_else(|| render_layer_list(rv, res_id, exif_orientation))
        .or_else(|| render_ripple(rv, res_id, exif_orientation))
        .or_else(|| render_selector(rv, res_id, exif_orientation))
        .or_else(|| render_rotate(rv, res_id, exif_orientation))
        .or_else(|| render_bitmap_xml(rv, res_id, exif_orientation))
        .or_else(|| {
            let path = rv.res.file_path(res_id)?;
            let bytes = rv.res.read(path)?;
            let (mut w, mut h, pixels_rc) = if exif_orientation {
                decode_image_rgba8_oriented(&bytes)?
            } else {
                decode_image_rgba8(&bytes)?
            };
            let mut pixels = (*pixels_rc).clone();
            // Nine-patch frame strip: aapt leaves the 1px marker border
            // in the PNG payload, but the markers are compile-time
            // metadata — AOSP's decoded bitmap never contains them, and
            // the intrinsic extent is the content box (w-2, h-2). Without
            // the strip every scaled fill renders the marker lines as
            // visible artifact borders (the legacy-game double-border
            // inset look, cont.10495). The stretch divs ride a side
            // cache keyed by res id for the 9-slice fill lane.
            if path.ends_with(".9.png") && w > 2 && h > 2 {
                if let Some(np) = ovelo_apk::ninepatch::ninepatch_full(&bytes) {
                    NP_DIVS.with(|c| {
                        c.borrow_mut().insert(res_id, (np.x_divs.clone(), np.y_divs.clone()))
                    });
                }
                let (cw, ch) = (w - 2, h - 2);
                let mut cropped = Vec::with_capacity((cw * ch * 4) as usize);
                for row in 1..(h - 1) {
                    let start = ((row * w + 1) * 4) as usize;
                    cropped.extend_from_slice(&pixels[start..start + (cw * 4) as usize]);
                }
                w = cw;
                h = ch;
                pixels = cropped;
            }
            // The runtime reports mdpi (density=1). APK resource buckets
            // are authored for higher screen densities, so their pixel
            // dimensions must be normalized before being used as logical
            // view sizes; otherwise an xxhdpi launcher icon occupies 3x
            // its Android width in dp-oriented layouts.
            let bucket_dpi = path.split('/').find_map(|part| {
                let rest = part
                    .strip_prefix("drawable-")
                    .or_else(|| part.strip_prefix("mipmap-"))?;
                rest.split('-').find_map(|piece| {
                    piece.strip_suffix("dpi").and_then(|n| match n {
                        "xxxh" => Some(640u32),
                        "xxh" => Some(480),
                        "xh" => Some(320),
                        "h" => Some(240),
                        "t" => Some(213),
                        "m" => Some(160),
                        "l" => Some(120),
                        _ => None,
                    })
                })
            });
            if let Some(dpi) = bucket_dpi.filter(|dpi| *dpi > 160) {
                let scale = 160.0 / dpi as f32;
                let nw = ((w as f32 * scale).round().max(1.0)) as u32;
                let nh = ((h as f32 * scale).round().max(1.0)) as u32;
                if nw != w || nh != h {
                    let rgba = image::RgbaImage::from_raw(w, h, pixels)?;
                    let resized = image::imageops::resize(
                        &rgba,
                        nw,
                        nh,
                        image::imageops::FilterType::Triangle,
                    );
                    w = nw;
                    h = nh;
                    pixels = resized.into_raw();
                }
            }
            Some((w, h, Rc::new(pixels)))
        });
    if rdb {
        match &out {
            Some((w,h,px)) => {
                let op = px.chunks(4).filter(|c| c[3] > 0).count();
                eprintln!("[rasterdbg] result res={res_id:#x} {w}x{h} opaque={op}/{}", px.len()/4);
            }
            None => eprintln!("[rasterdbg] result res={res_id:#x} FAILED"),
        }
    }
    if crate::dbg_flag("OVELO_OPSDBG") {
        if let Some((w, h, rgba)) = &out {
            if *w >= 48 && *h >= 48 {
                let total = (*w * *h) as usize;
                let whiteop = rgba.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
                let nm = rv.res.entry_name(res_id).unwrap_or("?");
                eprintln!("[bmpdraw] {res_id:#x} {nm} {w}x{h} white{whiteop}/{total}");
            }
        }
    }
    DRAW_CACHE.with(|c| c.borrow_mut().insert(key, out.clone()));
    out
}

/// Flat composite of an `<adaptive-icon>` doc: background stretched
/// over the canvas, foreground centered at the spec's inner size.
/// Returns `None` when the doc isn't an adaptive icon.
fn render_adaptive(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let els = rv.res.document(res_id)?;
    els.iter().find(|e| e.name == "adaptive-icon")?;
    const SZ: usize = 96;
    let mut canvas = vec![0u8; SZ * SZ * 4];
    for layer in ["background", "foreground"] {
        let el = els.iter().find(|e| e.name == layer)?;
        let Some(Value::Reference(r)) = el.android("drawable") else {
            continue;
        };
        let (w, h, px) = drawable_bitmap_impl(
            RCtx {
                depth: rv.depth + 1,
                ..rv
            },
            *r,
            exif_orientation,
        )
        .or_else(|| {
            // `<color>` resource → solid tile.
            resolve_ref_color(rv, *r).map(|argb| {
                let p = argb.to_be_bytes();
                let mut v = Vec::with_capacity(4);
                v.extend_from_slice(&p);
                (1u32, 1u32, Rc::new(v))
            })
        })?;
        let (tw, th, ox, oy) = if layer == "foreground" {
            // Adaptive spec: 108dp canvas, inner icon ≈72dp centered.
            let t = (SZ as f32 * 72.0 / 108.0).round() as usize;
            (t, t, (SZ - t) / 2, (SZ - t) / 2)
        } else {
            (SZ, SZ, 0, 0)
        };
        blit_scaled(&mut canvas, SZ, &px, w as usize, h as usize, ox, oy, tw, th);
    }
    Some((SZ as u32, SZ as u32, Rc::new(canvas)))
}

/// Resolve the resting-state item of a `<selector>` drawable. XML order
/// matters: Android picks the first item whose state constraints match,
/// so `state_pressed=true` is skipped while explicit negative states such
/// as `state_pressed=false` and the unqualified default item match.
/// `<animated-vector>` frame-0 fallback: the root either references a
/// base vector via `android:drawable` or nests it inline. Animations
/// are a state-transition concern — the resting appearance IS the base
/// vector, so rasterizing it is correct for every static use. Material3
/// checkboxes, switches and most animated toolbar icons take this shape;
/// without the fallback they materialize as nothing at all.
fn render_animated_vector(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    if rv.depth >= 16 {
        return None;
    }
    let els = rv.res.document(res_id)?;
    let root = els
        .iter()
        .find(|e| e.depth == 0 && e.name == "animated-vector")?;
    if let Some(Value::Reference(child)) = root.android("drawable") {
        return drawable_bitmap_impl(
            RCtx {
                depth: rv.depth + 1,
                ..rv
            },
            *child,
            exif_orientation,
        );
    }
    // Inline base vector: no resource id of its own — rasterize the
    // elements by re-walking the document as if the vector child were
    // the root. Cheap correct-first implementation: synthesize through
    // the shared path renderer is invasive; instead treat the document
    // as a vector document directly when exactly one vector child exists.
    if els.iter().any(|e| e.depth == 1 && e.name == "vector") {
        // Rebase the inline vector subtree to depth 0 so it reads as a
        // standalone vector document.
        let rebased: Vec<ovelo_apk::manifest::Element> = els
            .iter()
            .filter(|e| e.depth >= 1)
            .map(|e| {
                let mut c = e.clone();
                c.depth -= 1;
                c
            })
            .collect();
        return render_vector_els(rv, &rebased);
    }
    None
}

/// Rasterize a `<ripple>` at rest: the content item (everything except
/// the `@android:id/mask` item) is exactly what the drawable shows when
/// nothing is pressed — the ripple flash itself is transient feedback
/// and contributes nothing at rest. Without this lane every ripple-wrapped
/// icon background fell through to the placeholder lane and the fill
/// mining invented wrong colors (cont.1100-1103: the CTL green circle).
fn render_ripple(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    if rv.depth >= 15 {
        return None;
    }
    let els = rv.res.document(res_id)?;
    els.iter().find(|e| e.depth == 0 && e.name == "ripple")?;
    for (i, el) in els.iter().enumerate() {
        if el.depth != 1 || el.name != "item" {
            continue;
        }
        let is_mask = el.attrs.iter().any(|a| {
            // Only @android:id/mask (0x0102002e) is the alpha mask —
            // content items legitimately carry their own layer ids
            // (calculatorYou's tonal-button ripple ids every item), and
            // treating any id'd item as the mask skipped the visible
            // fill too.
            a.name == "id"
                && matches!(&a.value, Value::Reference(r) if *r == 0x0102_002e)
                || a.name == "id"
                    && matches!(&a.value, Value::Other { data, .. } if *data == 0x0102_002e)
        });
        if is_mask {
            continue;
        }
        if let Some(Value::Reference(child)) = el.android("drawable") {
            return drawable_bitmap_impl(
                RCtx {
                    depth: rv.depth + 1,
                    ..rv
                },
                *child,
                exif_orientation,
            );
        }
        // Inline shape child: rasterize through the layer-list shape
        // painter by treating the item as a single-item layer list —
        // the shape elements are flat in the document under this item.
        let end = els[i + 1..]
            .iter()
            .position(|e| e.depth <= 1)
            .map(|p| i + 1 + p)
            .unwrap_or(els.len());
        if let Some(shape) = els[i + 1..end].iter().find(|e| e.name == "shape") {
            let oval = matches!(shape.android("shape"), Some(Value::Int(1)));
            let solid = els[i + 1..end]
                .iter()
                .find(|e| e.name == "solid")
                .and_then(|e| color_attr(rv, e, "color"));
            if let Some(argb) = solid {
                let dim = 96usize;
                let mut canvas = vec![0u8; dim * dim * 4];
                for y in 0..dim {
                    for x in 0..dim {
                        let inside = !oval || {
                            let nx = x as f32 + 0.5 - dim as f32 / 2.0;
                            let ny = y as f32 + 0.5 - dim as f32 / 2.0;
                            let r = dim as f32 / 2.0;
                            (nx * nx + ny * ny) <= r * r
                        };
                        if inside {
                            blend_px(&mut canvas, x, y, dim, argb);
                        }
                    }
                }
                return Some((dim as u32, dim as u32, Rc::new(canvas)));
            }
        }
    }
    // A ripple with no content item (the selectableItemBackground family
    // — pure press feedback) renders NOTHING at rest: the flash only
    // exists transiently during the touch animation. Falling through to
    // the placeholder lane here let the fill mining invent a solid color,
    // which painted every appcompat action-bar item and borderless icon
    // button as a solid accent/gray block (cont.1924: the orange-square
    // key icon and gray button blobs in the KeePassDX edit form).
    Some((1, 1, Rc::new(vec![0u8; 4])))
}

fn render_selector(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let els = rv.res.document(res_id)?;
    // `<animated-selector>` carries the same resting-state item structure
    // as `<selector>` plus transition references — the static raster is
    // the resting item either way (m3_password_eye/mtrl_switch_thumb
    // family, cont.1208).
    els.iter()
        .find(|e| e.depth == 0 && (e.name == "selector" || e.name == "animated-selector"))?;
    let item = els
        .iter()
        .filter(|e| e.depth == 1 && e.name == "item")
        .find(|el| {
            el.attrs.iter().all(|a| {
                if !a.name.starts_with("state_") {
                    return true;
                }
                match a.value {
                    // Enabled is true in the normal resting state; every
                    // other positive state constraint is not.
                    Value::Bool(true) | Value::Int(1) => a.name == "state_enabled",
                    // Negative state constraints match the resting state.
                    Value::Bool(false) | Value::Int(0) => true,
                    _ => false,
                }
            })
        })?;
    let Some(Value::Reference(child)) = item.android("drawable") else {
        return None;
    };
    drawable_bitmap_impl(
        RCtx {
            depth: rv.depth + 1,
            ..rv
        },
        *child,
        exif_orientation,
    )
}

/// Resolve a `<rotate android:drawable="..."/>` wrapper: rasterize the
/// inner drawable, then rotate the pixels for right-angle cases (the
/// dominant static-rotation usage, e.g. a flipped upload icon). Other
/// angles fall back to the unrotated raster — a slight cosmetic lie
/// strictly better than no icon at all.
fn render_rotate(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let els = rv.res.document(res_id)?;
    let root = els.iter().find(|e| e.depth == 0 && e.name == "rotate")?;
    let Some(Value::Reference(child)) = root.android("drawable") else {
        return None;
    };
    let degrees = match root.android("fromDegrees") {
        Some(Value::Float(f)) => *f as i64,
        Some(Value::Int(i)) => *i,
        Some(Value::Other { data, .. }) => *data as i64,
        _ => 0,
    } as i32;
    let (w, h, px) = drawable_bitmap_impl(
        RCtx {
            depth: rv.depth + 1,
            ..rv
        },
        *child,
        exif_orientation,
    )?;
    let quarter = ((degrees % 360) + 360) % 360 / 90;
    if quarter == 0 || (degrees % 90) != 0 {
        return Some((w, h, px));
    }
    let (w, h) = (w as usize, h as usize);
    let src = &*px;
    let (nw, nh) = if quarter % 2 == 1 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = match quarter {
                1 => (h - 1 - y, x),       // 90° clockwise
                2 => (w - 1 - x, h - 1 - y), // 180°
                _ => (y, w - 1 - x),       // 270° clockwise
            };
            let s = (y * w + x) * 4;
            let d = (dy * nw + dx) * 4;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    Some((nw as u32, nh as u32, Rc::new(out)))
}

/// Resolve a `<bitmap android:src="..."/>` wrapper to its image pixels.
fn render_bitmap_xml(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let els = rv.res.document(res_id)?;
    let root = els.iter().find(|e| e.name == "bitmap")?;
    let Some(Value::Reference(src)) = root.android("src") else {
        return None;
    };
    drawable_bitmap_impl(
        RCtx {
            depth: rv.depth + 1,
            ..rv
        },
        *src,
        exif_orientation,
    )
}

/// Nearest-neighbor blit of `src` into `canvas` at (ox,oy) scaled to tw×th.
#[allow(clippy::too_many_arguments)]
fn blit_scaled(
    canvas: &mut [u8],
    cw: usize,
    src: &[u8],
    sw: usize,
    sh: usize,
    ox: usize,
    oy: usize,
    tw: usize,
    th: usize,
) {
    if sw == 0 || sh == 0 || tw == 0 || th == 0 {
        return;
    }
    for dy in 0..th {
        for dx in 0..tw {
            let sx = dx * sw / tw;
            let sy = dy * sh / th;
            let si = (sy * sw + sx) * 4;
            let a = src[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let dx_ = ox + dx;
            let dy_ = oy + dy;
            let di = (dy_ * cw + dx_) * 4;
            // src-over.
            let inv = 255 - a;
            for k in 0..4 {
                canvas[di + k] =
                    ((src[si + k] as u32 * a + canvas[di + k] as u32 * inv) / 255) as u8;
            }
        }
    }
}

/// Launcher icon of another installed package — `loadIcon` /
/// `getApplicationIcon` back it with this so home screens draw the
/// real icon instead of a placeholder.
fn icon_cache_key(path: &std::path::Path) -> Option<String> {
    let md = std::fs::metadata(path).ok()?;
    let mt = md
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hh = DefaultHasher::new();
    path.hash(&mut hh);
    md.len().hash(&mut hh);
    mt.hash(&mut hh);
    Some(format!("{:x}", hh.finish()))
}

fn icon_cache_dir() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(std::path::PathBuf::from(home).join(".ovelo/store/iconcache"))
}

/// Read a cached decoded icon: 8-byte LE header (w,h) + rgba bytes.
fn icon_cache_read(key: &str) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    let path = icon_cache_dir()?.join(format!("{key}.rgba"));
    let data = std::fs::read(path).ok()?;
    if data.len() < 8 {
        return None;
    }
    let w = u32::from_le_bytes(data[0..4].try_into().ok()?);
    let h = u32::from_le_bytes(data[4..8].try_into().ok()?);
    if data.len() != 8 + (w * h * 4) as usize {
        return None;
    }
    Some((w, h, std::rc::Rc::new(data[8..].to_vec())))
}

fn icon_cache_write(key: &str, w: u32, h: u32, rgba: &[u8]) {
    let Some(dir) = icon_cache_dir() else { return };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut out = Vec::with_capacity(8 + rgba.len());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(rgba);
    let _ = std::fs::write(dir.join(format!("{key}.rgba")), out);
}

pub(crate) fn package_icon_drawable(vm: &mut Vm, pkg: &str) -> Option<V> {
    let idbg = crate::dbg_flag("OVELO_ICONDBG");
    // AOSP ApplicationInfo.loadIcon is specified NON-NULL for any
    // installed package — unresolvable or iconless apps fall back to
    // the system default activity icon. Apps hold exactly that
    // contract (kotlin `!!` in batchuninstaller's adapter), so a
    // null here is a contract violation crash, not honest absence.
    let apk_path = vm.installed_apk_paths.get(pkg).cloned().unwrap_or_default();
    if idbg {
        eprintln!("[icondbg] enter pkg={pkg} path={apk_path:?}");
    }
    let key = icon_cache_key(std::path::Path::new(&apk_path));
    let decoded = key
        .as_deref()
        .and_then(icon_cache_read)
        .or_else(|| {
            let bytes = std::fs::read(&apk_path).ok()?;
            let d = crate::package_icon_rgba(&bytes)?;
            if let Some(k) = &key {
                icon_cache_write(k, d.0, d.1, &d.2);
            }
            Some(d)
        });
    if idbg {
        eprintln!("[icondbg] decoded={}", decoded.is_some());
    }
    let (w, h, rgba) = decoded.unwrap_or_else(|| {
        // system default-icon stand-in: a neutral mid-grey block.
        let mut px = Vec::with_capacity(48 * 48 * 4);
        for _ in 0..(48 * 48) {
            px.extend_from_slice(&[0x9E, 0x9E, 0x9E, 0xFF]);
        }
        (48u32, 48u32, std::rc::Rc::new(px))
    });
    let d = host(
        vm,
        "Landroid/graphics/drawable/BitmapDrawable;",
        HostState::Empty,
    );
    if let V::Ref(dh) = d {
        let bmp = vm.alloc_host(
            "Landroid/graphics/Bitmap;",
            HostState::Bitmap { w, h, rgba },
        );
        pseudo_set(vm, dh, P_BITMAP_SLOT, V::Ref(bmp));
    }
    Some(d)
}


/// `<layer-list>` items carry `android:id` so guest code can look them
/// up with `findDrawableByLayerId` and mutate them (level/alpha/filters).
/// The visual model composites all layers into one bitmap, so per-item
/// objects are placeholders carrying identity — mutations are absorbed,
/// but the lookup no longer answers null (flashlight apps crash on the
/// honest null because real Android always finds their layers).
fn record_layer_items(vm: &mut Vm, dh: u32, res_id: u32, pkg: Option<&str>) {
    let els = match rctx_pkg(vm, pkg).and_then(|rv| rv.res.document(res_id)) {
        Some(d) => d,
        None => return,
    };
    // Item entries with their inline child drawables resolved: each layer is
    // typed by its content so consumer casts succeed — fossify's breadcrumb
    // unwraps `(GradientDrawable) ripple.getDrawable(0)` to restyle the shape;
    // a bare placeholder fails the cast and kills the whole list-adapter
    // attach path with it.
    struct ItemSpec {
        id: i32,
        drawable_ref: Option<u32>,
        inline_child: Option<String>,
    }
    let mut specs: Vec<ItemSpec> = Vec::new();
    for (i, e) in els.iter().enumerate() {
        if e.depth != 1 || e.name != "item" {
            continue;
        }
        let id = match e.android("id") {
            Some(Value::Reference(r)) => *r as i32,
            Some(Value::Int(v)) => *v as i32,
            _ => 0,
        };
        let drawable_ref = match e.android("drawable") {
            Some(Value::Reference(r)) => Some(*r),
            _ => None,
        };
        let end = els[i + 1..]
            .iter()
            .position(|x| x.depth <= 1)
            .map(|pp| i + 1 + pp)
            .unwrap_or(els.len());
        let inline_child = els[i + 1..end]
            .iter()
            .find(|x| x.depth == 2)
            .map(|x| x.name.clone());
        specs.push(ItemSpec {
            id,
            drawable_ref,
            inline_child,
        });
    }
    let ids: Vec<i32> = specs.iter().map(|sp| sp.id).collect();
    if crate::dbg_flag("OVELO_LAYERDBG") {
        eprintln!("[layerdbg] record_layer_items res={res_id:#x} nitems={} dh=h{dh}", ids.len());
    }
    let mut layer_vs: Vec<V> = Vec::new();
    for sp in &specs {
        let ld = if let Some(dr) = sp.drawable_ref {
            drawable_for_res_pkg(vm, dr, pkg)
        } else {
            let desc = match sp.inline_child.as_deref() {
                Some("shape") => "Landroid/graphics/drawable/GradientDrawable;",
                Some("bitmap") | Some("nine-patch") => "Landroid/graphics/drawable/BitmapDrawable;",
                Some("color") => "Landroid/graphics/drawable/ColorDrawable;",
                Some("vector") => "Landroid/graphics/drawable/VectorDrawable;",
                Some("ripple") => "Landroid/graphics/drawable/RippleDrawable;",
                Some("selector") => "Landroid/graphics/drawable/StateListDrawable;",
                Some("inset") => "Landroid/graphics/drawable/InsetDrawable;",
                _ => "Landroid/graphics/drawable/Drawable;",
            };
            host(vm, desc, HostState::Empty)
        };
        if !matches!(ld, V::Ref(0)) {
            if let V::Ref(lh) = ld {
                if sp.id != 0 {
                    pseudo_set(vm, lh, crate::jdk::view::P_VIEW_ID, V::I32(sp.id));
                }
            }
        }
        layer_vs.push(ld);
    }
    let arr_v = arr(vm, "Landroid/graphics/drawable/Drawable;", layer_vs);
    pseudo_set(vm, dh, P_LAYERS, arr_v);
}

/// `Resources/appcompat getDrawable(resId)` backing: a `BitmapDrawable`
/// host carrying the rasterized bitmap when the resource is an image,
/// else a bare `Drawable` placeholder so callers keep flowing.
/// Compute the XML-declared intrinsic extent of a layer-list/shape
/// drawable: honor `<size width height>` on inline shapes plus item
/// insets. Returns None when nothing declares a size — the caller then
/// falls back to the raster extent.
pub(crate) fn xml_intrinsic_size(rv: RCtx<'_>, res_id: u32) -> Option<(u32, u32)> {
    if rv.depth >= 16 {
        return None;
    }
    let els = match rv.res.document(res_id) {
        Some(els) => els,
        None => {
            // Raster image resources (PNG/JPEG/WebP files) carry no XML
            // document; their intrinsic extent is the pixel grid itself.
            // A `<selector>` whose items reference raw bitmaps otherwise
            // resolves to nothing and the compound-button measure omits
            // the button width entirely (weatherusa radio overlap family,
            // cont.10546h).
            let path = rv.res.file_path(res_id)?;
            let bytes = rv.res.read(path)?;
            let (w, h, _) = decode_image_rgba8(&bytes)?;
            return Some((w, h));
        }
    };
    // A bare <vector> declares its intrinsic physical size in
    // android:width/height (viewport units when absent) — never the
    // raster extent: render_vector supersizes the pixel grid for
    // crispness, and feeding that back as the intrinsic size measured
    // every wrap-content icon button at 2-4x width (kp854: toolbar nav
    // and overflow buttons stuck at 96px wide in the 360px window).
    if let Some(root) = els.iter().find(|e| e.depth == 0 && e.name == "vector") {
        let vw = f32_attr(rv, root, "viewportWidth").unwrap_or(24.0);
        let vh = f32_attr(rv, root, "viewportHeight").unwrap_or(24.0);
        let w = xml_dimen_attr(rv, root, "width").unwrap_or(vw);
        let h = xml_dimen_attr(rv, root, "height").unwrap_or(vh);
        if w > 0.0 && h > 0.0 {
            return Some((w.round().max(1.0) as u32, h.round().max(1.0) as u32));
        }
    }
    let mut out: Option<(u32, u32)> = None;
    for (i, item) in els.iter().enumerate() {
        if item.depth != 1 || item.name != "item" {
            continue;
        }
        let end = els[i + 1..]
            .iter()
            .position(|e| e.depth <= 1)
            .map(|p| i + 1 + p)
            .unwrap_or(els.len());
        let l = xml_dimen_attr(rv, item, "left").unwrap_or(0.0).round().max(0.0) as u32;
        let t = xml_dimen_attr(rv, item, "top").unwrap_or(0.0).round().max(0.0) as u32;
        let r = xml_dimen_attr(rv, item, "right").unwrap_or(0.0).round().max(0.0) as u32;
        let b = xml_dimen_attr(rv, item, "bottom").unwrap_or(0.0).round().max(0.0) as u32;
        if let Some(size) = els[i + 1..end].iter().find(|e| e.name == "size") {
            let sw = xml_dimen_attr(rv, size, "width").map(|v| v.round().max(0.0) as u32);
            let sh = xml_dimen_attr(rv, size, "height").map(|v| v.round().max(0.0) as u32);
            if sw.is_some() || sh.is_some() {
                let w = sw.map(|v| v + l + r).unwrap_or(0);
                let h = sh.map(|v| v + t + b).unwrap_or(0);
                out = Some(match out {
                    Some((ow, oh)) => (ow.max(w), oh.max(h)),
                    None => (w, h),
                });
            }
        }
        if let Some(Value::Reference(child)) = item.android("drawable") {
            if let Some((cw, chh)) = xml_intrinsic_size(RCtx { depth: rv.depth + 1, ..rv }, *child) {
                let w = cw + l + r;
                let h = chh + t + b;
                out = Some(match out {
                    Some((ow, oh)) => (ow.max(w), oh.max(h)),
                    None => (w, h),
                });
            }
        }
    }
    // A bare <shape> document (depth-0 shape) also honors its own <size>.
    if out.is_none() && els.iter().any(|e| e.depth == 0 && e.name == "shape") {
        if let Some(size) = els.iter().find(|e| e.name == "size") {
            let sw = xml_dimen_attr(rv, size, "width").map(|v| v.round().max(0.0) as u32);
            let sh = xml_dimen_attr(rv, size, "height").map(|v| v.round().max(0.0) as u32);
            if sw.is_some() || sh.is_some() {
                out = Some((sw.unwrap_or(0), sh.unwrap_or(0)));
            }
        }
    }
    out
}

/// Optical content padding of a resource used as a view background, in
/// mdpi-scaled px, following the AOSP `View.resolvePadding` semantics:
/// aapt compiles the content-inset box of every `.9.png` into the npTc
/// chunk, and when a view declares no explicit padding the background's
/// padding becomes the view's own (the dominant legacy-button measure
/// input — cont.10486). Selector/animated-selector resources resolve to
/// their resting-state item exactly like the raster lane; `<bitmap>` and
/// `<nine-patch>` XML wrappers forward through `android:src`.
pub(crate) fn ninepatch_padding_for_resid(vm: &Vm, res_id: u32, depth: u32) -> Option<(i32, i32, i32, i32)> {
    if depth > 4 || res_id == 0 {
        return None;
    }
    let res = vm.apk_res.as_ref()?;
    if let Some(path) = res.file_path(res_id) {
        if path.ends_with(".9.png") {
            if let Some(bytes) = res.read(path) {
                if let Some(np) = ovelo_apk::ninepatch::ninepatch_padding(&bytes) {
                    let bucket_dpi = path.split('/').find_map(|part| {
                        let rest = part
                            .strip_prefix("drawable-")
                            .or_else(|| part.strip_prefix("mipmap-"))?;
                        rest.split('-').find_map(|piece| {
                            piece.strip_suffix("dpi").and_then(|n| match n {
                                "xxxh" => Some(640u32),
                                "xxh" => Some(480),
                                "xh" => Some(320),
                                "h" => Some(240),
                                "m" => Some(160),
                                "l" => Some(120),
                                _ => None,
                            })
                        })
                    });
                    let scale = match bucket_dpi.filter(|dpi| *dpi > 160) {
                        Some(dpi) => 160.0 / dpi as f32,
                        None => 1.0,
                    };
                    return Some((
                        (np.0 as f32 * scale).round() as i32,
                        (np.1 as f32 * scale).round() as i32,
                        (np.2 as f32 * scale).round() as i32,
                        (np.3 as f32 * scale).round() as i32,
                    ));
                }
            }
        }
    }
    let els = res.document(res_id)?;
    for e in els.iter() {
        if e.depth <= 1 && (e.name == "item" || e.name == "bitmap" || e.name == "nine-patch") {
            let matches_resting = e.name != "item"
                || e.attrs.iter().all(|a| {
                    if !a.name.starts_with("state_") {
                        return true;
                    }
                    match a.value {
                        Value::Bool(true) | Value::Int(1) => a.name == "state_enabled",
                        Value::Bool(false) | Value::Int(0) => true,
                        _ => false,
                    }
                });
            if matches_resting {
                for aname in ["drawable", "src"] {
                    if let Some(&Value::Reference(child)) = e.android(aname) {
                        if let Some(p) = ninepatch_padding_for_resid(vm, child, depth + 1) {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    None
}

pub(crate) fn drawable_for_res(vm: &mut Vm, res_id: u32) -> V {
    drawable_for_res_pkg(vm, res_id, None)
}

/// [`drawable_for_res`] resolving through a specific package's table —
/// cross-package icon/typeface lookups must not read the guest's own
/// resources when the caller carries a different package identity.
pub(crate) fn drawable_for_res_pkg(vm: &mut Vm, res_id: u32, pkg: Option<&str>) -> V {
    let d = drawable_for_res_pkg_inner(vm, res_id, pkg);
    // Record the source res-id on every instance: menu/action icons are
    // re-inflated through constant states and clones, so the tint lanes
    // keyed by res-id (menu_icon_tints) cannot otherwise chase a live
    // drawable back to its source (cont.1046 — ActionMenuItemView white).
    if let V::Ref(dh) = d {
        if dh != 0 {
            crate::jdk::pseudo_set(vm, dh, crate::jdk::P_DRAWABLE_RESID, V::I32(res_id as i32));
        }
    }
    d
}

fn drawable_for_res_pkg_inner(vm: &mut Vm, res_id: u32, pkg: Option<&str>) -> V {
    // ovelo-internal handle for android's internal ic_menu_moreoverflow_material
    // (the ⋮ overflow glyph) — no apk carries it, the content below is the
    // exact AOSP vector geometry (three radius-2 dots at x=12, y=6/12/18 in a
    // 24-unit viewport, white fill — tint lanes apply colorControlNormal
    // downstream just as they do for the platform tint attribute).
    if res_id == 0x0108_0f01 {
        let (w, h) = (96u32, 96u32); // 24dp viewport × SS=4, matching vector rasters
        let scale = 4.0f32;
        let mut px = vec![0u8; (w * h * 4) as usize];
        for cy in [6.0f32, 12.0, 18.0] {
            let (cx, r) = (12.0f32, 2.0f32);
            let (pcx, pcy, pr) = (cx * scale, cy * scale, r * scale);
            let x0 = (pcx - pr - 1.0).max(0.0) as u32;
            let x1 = ((pcx + pr + 1.0) as u32).min(w - 1);
            let y0 = (pcy - pr - 1.0).max(0.0) as u32;
            let y1 = ((pcy + pr + 1.0) as u32).min(h - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let dx = x as f32 + 0.5 - pcx;
                    let dy = y as f32 + 0.5 - pcy;
                    let d = (dx * dx + dy * dy).sqrt();
                    let cov = (pr + 0.5 - d).clamp(0.0, 1.0);
                    if cov <= 0.0 {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    let a = (cov * 255.0) as u8;
                    if a > px[i + 3] {
                        px[i] = 0xff;
                        px[i + 1] = 0xff;
                        px[i + 2] = 0xff;
                        px[i + 3] = a;
                    }
                }
            }
        }
        let d = host(
            vm,
            "Landroid/graphics/drawable/BitmapDrawable;",
            HostState::Empty,
        );
        if let V::Ref(dh) = d {
            let bmp = vm.alloc_host(
                "Landroid/graphics/Bitmap;",
                HostState::Bitmap {
                    w,
                    h,
                    rgba: std::rc::Rc::new(px),
                },
            );
            pseudo_set(vm, dh, P_BITMAP_SLOT, V::Ref(bmp));
            pseudo_set(vm, dh, crate::jdk::P_DRAWABLE_RESID, V::I32(res_id as i32));
            // The raster is SS4-supersized like every vector raster; the
            // intrinsic extent is the 24dp viewport — without these the
            // wrap-content measure inflates the overflow button to 96px.
            pseudo_set(vm, dh, crate::jdk::P_INTRINSIC_W, V::I32(24));
            pseudo_set(vm, dh, crate::jdk::P_INTRINSIC_H, V::I32(24));
        }
        return d;
    }
    // `?attr/x` backgrounds (selectableItemBackground family) arrive here
    // as raw attr ids when the inflation lane passes the reference through
    // unresolved — without the theme rewrite the lookup falls to the
    // placeholder lane and the fill mining then invents a wrong color
    // (cont.1100: the CTL amber box is exactly this — 0x010103xx /
    // 0x7f04xxxx attr ids hitting drawable_for_res 18 times in one run).
    let res_id = {
        let is_attr = match vm.apk_res.as_ref().and_then(|r| r.type_name(res_id)) {
            Some("attr") => true,
            _ => (0x0101_0000..0x0102_0000).contains(&res_id),
        };
        if is_attr {
            match super::view::resolve_ta_id(vm, res_id) {
                Some((rid, ev)) if rid != res_id && (ev.data_type == 0x01 || rid >> 24 == 0x7f) => {
                    if crate::dbg_flag("OVELO_DRAWDBG") {
                        eprintln!("[drawdbg] attr #{res_id:08x} resolved -> #{rid:08x}");
                    }
                    rid
                }
                _ => res_id,
            }
        } else {
            res_id
        }
    };
    if crate::dbg_flag("OVELO_VECDBG") {
        let tn = vm
            .apk_res
            .as_ref()
            .and_then(|r| r.type_name(res_id))
            .unwrap_or_default();
        eprintln!("[vecdbg-req] getDrawable res #{res_id:08x} ({tn}) pkg={pkg:?}");
    }
    // All `&vm.apk_res` reads finish before any `&mut vm` host alloc.
    let (bitmap, color, is_vector, is_layer) = match rctx_pkg(vm, pkg) {
        Some(rv) => (
            drawable_bitmap(rv, res_id),
            // Not gated on type "color": a `drawable-night` bucket may
            // swap the image for a `@color/x` reference — resolve_ref_color
            // walks the winning value's reference chain and only yields
            // a color when the chain actually ends at one.
            resolve_ref_color(rv, res_id),
            root_is(rv, res_id, "vector"),
            root_is(rv, res_id, "layer-list"),
        ),
        None => (None, None, false, false),
    };
    let intrinsic = match rctx_pkg(vm, pkg) {
        Some(rv) => xml_intrinsic_size(rv, res_id),
        None => None,
    };
    match bitmap {
        Some((w, h, rgba)) => {
            let d = if is_layer {
                host(
                    vm,
                    "Landroid/graphics/drawable/LayerDrawable;",
                    HostState::Empty,
                )
            } else if is_vector {
                if crate::dbg_flag("OVELO_VECFORCEHOST") {
                    host(
                        vm,
                        "Landroid/graphics/drawable/VectorDrawable;",
                        HostState::Empty,
                    )
                } else {
                [
                    "Landroidx/vectordrawable/graphics/drawable/VectorDrawableCompat;".to_string(),
                    "Landroid/support/graphics/drawable/VectorDrawableCompat;".to_string(),
                ]
                .into_iter()
                .find_map(|c| match vm.instantiate(&c) {
                    Ok(v) => {
                        if crate::dbg_flag("OVELO_VECDBG") {
                            eprintln!("[vecdbg] res #{res_id:08x} instantiated {c}");
                        }
                        Some(V::Ref(v))
                    }
                    Err(e) => {
                        if crate::dbg_flag("OVELO_VECDBG") {
                            eprintln!("[vecdbg] res #{res_id:08x} instantiate {c} FAILED: {e}");
                        }
                        None
                    }
                })
                // R8-obfuscated apps have no exact-name compat class, and
                // the structural scan can false-positive on a sibling
                // drawable (countforme: scan hit Lj/s1 while the instanceof
                // gate wanted Lr0/a — BOTH checks fail and appcompat kills
                // the activity with "incorrect configuration"). A wrong
                // compat type is strictly worse than the platform type:
                // androidx's self-test explicitly accepts a drawable whose
                // class name is android.graphics.drawable.VectorDrawable,
                // which is exactly what a real API 21+ device returns here.
                .or_else(|| {
                    if crate::dbg_flag("OVELO_VECDBG") {
                        eprintln!("[vecdbg] res #{res_id:08x} platform VectorDrawable fallback");
                    }
                    Some(host(
                        vm,
                        "Landroid/graphics/drawable/VectorDrawable;",
                        HostState::Empty,
                    ))
                })
                .unwrap_or_else(|| {
                    host(
                        vm,
                        "Landroid/graphics/drawable/BitmapDrawable;",
                        HostState::Empty,
                    )
                })
                }
            } else {
                host(
                    vm,
                    "Landroid/graphics/drawable/BitmapDrawable;",
                    HostState::Empty,
                )
            };
            if let V::Ref(dh) = d {
                let bmp = vm.alloc_host(
                    "Landroid/graphics/Bitmap;",
                    HostState::Bitmap { w, h, rgba },
                );
                if crate::dbg_flag("OVELO_IMGDBG2") {
                    let rn = vm
                        .apk_res
                        .as_ref()
                        .and_then(|r| r.resource_name(res_id))
                        .unwrap_or_else(|| "?".into());
                    eprintln!("[vecraster] res {res_id:#x} {rn} -> drawable h{dh} bmp h{bmp} {w}x{h}");
                }
                pseudo_set(vm, dh, P_BITMAP_SLOT, V::Ref(bmp));
                pseudo_set(vm, dh, P_RASTER_SHELL, V::I32(1));
                if let Some((iw, ih)) = intrinsic {
                    if iw > 0 {
                        pseudo_set(vm, dh, P_INTRINSIC_W, V::I32(iw as i32));
                    }
                    if ih > 0 {
                        pseudo_set(vm, dh, P_INTRINSIC_H, V::I32(ih as i32));
                    }
                }
                // VectorDrawableCompat.newDrawable() shares the guest
                // ConstantState object rather than copying our host pseudo
                // field. Seed that nested state too or menu duplication
                // produces a blank icon.
                let nested: Vec<u32> = match vm.heap.get(dh) {
                    Some(crate::value::Obj::Instance { fields, .. })
                    | Some(crate::value::Obj::Host { fields, .. }) => fields
                        .values()
                        .filter_map(|v| match v {
                            V::Ref(h) if *h != 0 && *h != dh => Some(*h),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                for hnd in nested {
                    pseudo_set(vm, hnd, P_BITMAP_SLOT, V::Ref(bmp));
                    pseudo_set(vm, hnd, P_RASTER_SHELL, V::I32(1));
                }
                if is_layer {
                    record_layer_items(vm, dh, res_id, pkg);
                }
            }
            d
        }
        None => {
            if crate::dbg_flag("OVELO_IMGDBG2") {
                let rn = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.resource_name(res_id))
                    .unwrap_or_else(|| "?".into());
                eprintln!("[vecplaceholder] res {res_id:#x} {rn} is_vector={is_vector} color={color:?} pkg={pkg:?}");
            }
            // A `res/color` id handed to getDrawable becomes a
            // ColorDrawable: carry the resolved ARGB so `draw` can
            // emit a fill for it.
            if is_layer {
                let d = host(
                    vm,
                    "Landroid/graphics/drawable/LayerDrawable;",
                    HostState::Empty,
                );
                if let V::Ref(dh) = d {
                    record_layer_items(vm, dh, res_id, pkg);
                }
                return d;
            }
            if let Some(argb) = color {
                let d = host(
                    vm,
                    "Landroid/graphics/drawable/ColorDrawable;",
                    HostState::Empty,
                );
                if let V::Ref(dh) = d {
                    pseudo_set(vm, dh, P_DRAW_COLOR, V::I32(argb as i32));
                }
                return d;
            }
            // Type the placeholder by the XML root element so typed
            // consumers (`(RippleDrawable) getDrawable(...)`, stateful
            // selector logic, shape mutation) check-cast successfully —
            // a bare `Drawable` host fails every one of those casts even
            // though the pixels are not rasterized yet.
            // Unrasterizable vectors keep the VectorDrawableCompat
            // identity — AppCompat's ResourceManagerInternal instanceof
            // gate depends on it even when the pixels are absent.
            if rctx_pkg(vm, pkg).is_some_and(|rv| root_is(rv, res_id, "vector")) {
                return [
                    "Landroidx/vectordrawable/graphics/drawable/VectorDrawableCompat;".to_string(),
                    "Landroid/support/graphics/drawable/VectorDrawableCompat;".to_string(),
                ]
                .into_iter()
                .find_map(|c| vm.instantiate(&c).ok().map(V::Ref))
                // Same R8 false-positive hazard as the rasterized path —
                // a wrong scan hit fails androidx's instanceof AND the
                // class-name fallback, while the platform type passes the
                // name check by design.
                .unwrap_or_else(|| {
                    host(
                        vm,
                        "Landroid/graphics/drawable/VectorDrawable;",
                        HostState::Empty,
                    )
                });
            }
            let root_desc = rctx_pkg(vm, pkg).and_then(|rv| {
                let els = rv.res.document(res_id)?;
                let root = els.iter().find(|e| e.depth == 0)?;
                Some(match root.name.as_str() {
                    "ripple" => "Landroid/graphics/drawable/RippleDrawable;",
                    "selector" => "Landroid/graphics/drawable/StateListDrawable;",
                    "shape" => "Landroid/graphics/drawable/GradientDrawable;",
                    "inset" => "Landroid/graphics/drawable/InsetDrawable;",
                    "animation-list" => "Landroid/graphics/drawable/AnimationDrawable;",
                    "transition" => "Landroid/graphics/drawable/TransitionDrawable;",
                    "level-list" => "Landroid/graphics/drawable/LevelListDrawable;",
                    "bitmap" | "nine-patch" => "Landroid/graphics/drawable/BitmapDrawable;",
                    "color" => "Landroid/graphics/drawable/ColorDrawable;",
                    "clip" => "Landroid/graphics/drawable/ClipDrawable;",
                    "scale" => "Landroid/graphics/drawable/ScaleDrawable;",
                    "rotate" => "Landroid/graphics/drawable/RotateDrawable;",
                    _ => "Landroid/graphics/drawable/Drawable;",
                })
            });
            if let Some(desc) = root_desc {
                if desc != "Landroid/graphics/drawable/Drawable;" {
                    let d = host(vm, desc, HostState::Empty);
                    // Stamp the XML-declared intrinsic extent on the
                    // placeholder: dex measure code (CompoundButton.
                    // onMeasure & co) asks getIntrinsicWidth before any
                    // rasterization happens, and without it the answer
                    // was the stale/zero bounds — the button width vanish
                    // measured radio/checkbox rows too narrow and their
                    // labels wrapped into the next row at draw time
                    // (weatherusa overlap family, cont.10546h).
                    if let V::Ref(dh) = d {
                        if let Some(rv) = rctx_pkg(vm, pkg) {
                            if let Some((iw, ih)) = xml_intrinsic_size(rv, res_id) {
                                if iw > 0 {
                                    pseudo_set(vm, dh, P_INTRINSIC_W, V::I32(iw as i32));
                                }
                                if ih > 0 {
                                    pseudo_set(vm, dh, P_INTRINSIC_H, V::I32(ih as i32));
                                }
                            }
                        }
                    }
                    // Ripple/layer-list placeholders still carry their item
                    // ids — keyboard preview backgrounds reach through
                    // findDrawableByLayerId on the unrasterized ripple.
                    let layered = rctx_pkg(vm, pkg).is_some_and(|rv| {
                        root_is(rv, res_id, "ripple") || root_is(rv, res_id, "layer-list")
                    });
                    if layered {
                        if let V::Ref(dh) = d {
                            record_layer_items(vm, dh, res_id, pkg);
                        }
                    }
                    // `<inset>`/wrapper roots: record the wrapped child so
                    // fill mining can descend into it — the wrapper itself
                    // never carries a fill (fossify material dialog window
                    // surfaces: the colorSurface fill lives in the wrapped
                    // shape, cont.5585). Both the `android:drawable`
                    // reference form and the single inline child form.
                    if desc == "Landroid/graphics/drawable/InsetDrawable;"
                        || desc == "Landroid/graphics/drawable/DrawableWrapper;"
                        || desc == "Landroid/graphics/drawable/ScaleDrawable;"
                        || desc == "Landroid/graphics/drawable/ClipDrawable;"
                        || desc == "Landroid/graphics/drawable/RotateDrawable;"
                    {
                        if let V::Ref(dh) = d {
                            // `<inset>` margins ride the drawable object —
                            // the host background lane shrinks its paint
                            // box by exactly these (cont.10541l). Packed
                            // 16-bit lanes into one pseudo key.
                            if desc == "Landroid/graphics/drawable/InsetDrawable;" {
                                if let Some(rv) = rctx_pkg(vm, pkg) {
                                    if let Some((il, it, ir, ib)) = drawable_insets(rv, res_id) {
                                        let packed = ((il as i64 & 0xffff) << 48)
                                            | ((it as i64 & 0xffff) << 32)
                                            | ((ir as i64 & 0xffff) << 16)
                                            | (ib as i64 & 0xffff);
                                        pseudo_set(vm, dh, P_INSET_PACKED, V::I64(packed));
                                    }
                                }
                            }
                            let child_ref: Option<u32> = rctx_pkg(vm, pkg).and_then(|rv| {
                                let els = rv.res.document(res_id)?;
                                let root = els.iter().find(|e| e.depth == 0)?;
                                match root.android("drawable") {
                                    Some(Value::Reference(r)) => Some(*r),
                                    _ => None,
                                }
                            });
                            if let Some(cr) = child_ref {
                                let inner = drawable_for_res_pkg(vm, cr, pkg);
                                pseudo_set(vm, dh, super::P_WRAPPED_DRAWABLE, inner);
                            }
                        }
                    }
                    return d;
                }
            }
            if crate::dbg_flag("OVELO_DRAWDBG") {
                let tn = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.type_name(res_id))
                    .unwrap_or_default();
                eprintln!("[drawdbg] drawable_for_res #{res_id:08x} ({tn}) -> placeholder");
            }
            host(vm, "Landroid/graphics/drawable/Drawable;", HostState::Empty)
        }
    }
}

/// Platform `Resources/Context.getDrawable` representation for a vector.
/// Appcompat paths intentionally receive VectorDrawableCompat, but core
/// framework accessors on API 24+ expose android.graphics.drawable
/// .VectorDrawable. Keep the rasterized bitmap payload identical so the
/// existing host bitmap drawing path applies to either wrapper.
/// Package-aware platform drawable representation — see
/// [`drawable_for_res_pkg`]; every caller resolves through the
/// receiver's package table, so there is intentionally no package-less
/// variant to misuse.
pub(crate) fn framework_drawable_for_res_pkg(vm: &mut Vm, res_id: u32, pkg: Option<&str>) -> V {
    let compat = drawable_for_res_pkg(vm, res_id, pkg);
    let is_vector = rctx_pkg(vm, pkg).is_some_and(|rv| root_is(rv, res_id, "vector"));
    if !is_vector {
        return compat;
    }
    let bitmap = match compat {
        V::Ref(h) => pseudo_get(vm, h, P_BITMAP_SLOT),
        _ => None,
    };
    let d = host(
        vm,
        "Landroid/graphics/drawable/VectorDrawable;",
        HostState::Empty,
    );
    if let (V::Ref(dh), Some(bmp)) = (d, bitmap) {
        if crate::dbg_flag("OVELO_IMGDBG2") {
            let rn = vm
                .apk_res
                .as_ref()
                .and_then(|r| r.resource_name(res_id))
                .unwrap_or_else(|| "?".into());
            eprintln!("[fwvec] res {res_id:#x} {rn} -> h{dh} slot={bmp:?}");
        }
        pseudo_set(vm, dh, P_BITMAP_SLOT, bmp);
    }
    // Propagate the source res-id — the platform wrapper is what view
    // imagery resolution actually sees, and dropping the id severs every
    // res-keyed diagnostic/tint lane downstream (cont.1207).
    if let V::Ref(dh) = d {
        pseudo_set(vm, dh, crate::jdk::P_DRAWABLE_RESID, V::I32(res_id as i32));
    }
    d
}

/// Output pixels per viewport unit — a 24-unit icon renders at 96px.
/// Supersample factor inside the output raster (AA).
const SS: u32 = 4;

fn theme_dimen(res: &ApkResources, theme: u32, attr: u32, depth: u8) -> Option<f32> {
    theme_dimen_layers(res, &[], theme, attr, depth)
}

fn theme_dimen_layers(
    res: &ApkResources,
    layers: &[u32],
    theme: u32,
    attr: u32,
    depth: u8,
) -> Option<f32> {
    if depth >= 8 {
        return None;
    }
    let ev = layers
        .iter()
        .rev()
        .find_map(|t| res.style_item(*t, attr))
        .or_else(|| res.style_item(theme, attr))?;
    match ev.data_type {
        // TYPE_ATTRIBUTE in a theme points at another theme attribute;
        // TYPE_REFERENCE may point either at a concrete dimen or at a
        // theme-provided indirection.
        0x02 => theme_dimen_layers(res, layers, theme, ev.data, depth + 1),
        0x01 => res
            .dimen(ev.data)
            .or_else(|| theme_dimen_layers(res, layers, theme, ev.data, depth + 1)),
        _ => Some(crate::res::typed_px(ev)),
    }
}

fn xml_dimen(rv: RCtx<'_>, v: &Value) -> Option<f32> {
    match v {
        Value::Reference(id) => rv
            .res
            .dimen(*id)
            .or_else(|| theme_dimen_layers(rv.res, rv.layers, rv.theme, *id, 0)),
        Value::Float(f) => Some(*f),
        Value::Int(i) => Some(*i as f32),
        Value::Other { data_type, data } if *data_type == 0x02 => {
            theme_dimen_layers(rv.res, rv.layers, rv.theme, *data, 0)
        }
        Value::Other { data_type, data } => {
            Some(crate::res::typed_px(&ovelo_apk::arsc::EntryValue {
                data_type: *data_type,
                data: *data,
                string: None,
            }))
        }
        _ => None,
    }
}

fn xml_dimen_attr(rv: RCtx<'_>, el: &Element, name: &str) -> Option<f32> {
    xml_dimen(rv, el.android(name)?)
}

fn blend_px(dst: &mut [u8], x: usize, y: usize, w: usize, argb: u32) {
    if x >= w {
        return;
    }
    let idx = (y * w + x) * 4;
    if idx + 3 >= dst.len() {
        return;
    }
    let [sa, sr, sg, sb] = argb.to_be_bytes();
    let (sa, sr, sg, sb) = (sa as u32, sr as u32, sg as u32, sb as u32);
    let da = dst[idx + 3] as u32;
    let inv = 255 - sa;
    let out_a = sa + da * inv / 255;
    if out_a == 0 {
        return;
    }
    // Non-premultiplied src-over. On a transparent destination this
    // preserves the source alpha instead of squaring it.
    for (k, sc) in [sr, sg, sb].into_iter().enumerate() {
        let dc = dst[idx + k] as u32;
        dst[idx + k] = ((sc * sa + dc * da * inv / 255) / out_a).min(255) as u8;
    }
    dst[idx + 3] = out_a as u8;
}

/// Render a `<layer-list>` into a small composite bitmap. The runtime
/// uses this both for visual fidelity and because guest code may cast
/// these resources to `android.graphics.drawable.LayerDrawable`.
fn render_layer_list(
    rv: RCtx<'_>,
    res_id: u32,
    exif_orientation: bool,
) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    if rv.depth >= 16 {
        return None;
    }
    let els = rv.res.document(res_id)?;
    if !els.iter().any(|e| e.depth == 0 && e.name == "layer-list") {
        return None;
    }
    // A layer-list's intrinsic extent is the largest child extent plus
    // that item's insets. A fixed 96px canvas discarded layers whose
    // theme-resolved margins alone reached 96px even though the child
    // remained visible in a correctly sized drawable.
    let (mut cw, mut ch) = (96usize, 96usize);
    for item in els.iter().filter(|e| e.depth == 1 && e.name == "item") {
        let l = xml_dimen_attr(rv, item, "left")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        let t = xml_dimen_attr(rv, item, "top")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        let r = xml_dimen_attr(rv, item, "right")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        let b = xml_dimen_attr(rv, item, "bottom")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        if let Some(Value::Reference(child)) = item.android("drawable") {
            if let Some((w, h, _)) = drawable_bitmap_impl(
                RCtx {
                    depth: rv.depth + 1,
                    ..rv
                },
                *child,
                exif_orientation,
            ) {
                cw = cw.max(l + w as usize + r).min(1024);
                ch = ch.max(t + h as usize + b).min(1024);
            }
        }
    }
    let mut canvas = vec![0u8; cw * ch * 4];
    let mut any = false;
    for (i, item) in els.iter().enumerate() {
        if item.depth != 1 || item.name != "item" {
            continue;
        }
        let end = els[i + 1..]
            .iter()
            .position(|e| e.depth <= 1)
            .map(|p| i + 1 + p)
            .unwrap_or(els.len());
        let l = xml_dimen_attr(rv, item, "left")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        let t = xml_dimen_attr(rv, item, "top")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        let r = xml_dimen_attr(rv, item, "right")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        let b = xml_dimen_attr(rv, item, "bottom")
            .unwrap_or(0.0)
            .round()
            .max(0.0) as usize;
        if l >= cw || t >= ch || l + r >= cw || t + b >= ch {
            continue;
        }
        let (x0, y0, tw, th) = (l, t, cw - l - r, ch - t - b);
        if let Some(Value::Reference(child)) = item.android("drawable") {
            if let Some((w, h, px)) = drawable_bitmap_impl(
                RCtx {
                    depth: rv.depth + 1,
                    ..rv
                },
                *child,
                exif_orientation,
            ) {
                blit_scaled(&mut canvas, cw, &px, w as usize, h as usize, x0, y0, tw, th);
                any = true;
            } else if let Some(argb) = resolve_ref_color(rv, *child) {
                for y in y0..y0 + th {
                    for x in x0..x0 + tw {
                        blend_px(&mut canvas, x, y, cw, argb);
                    }
                }
                any = true;
            }
            continue;
        }
        let Some(shape) = els[i + 1..end].iter().find(|e| e.name == "shape") else {
            continue;
        };
        let oval = matches!(shape.android("shape"), Some(Value::Int(1)));
        let solid = els[i + 1..end]
            .iter()
            .find(|e| e.name == "solid")
            .and_then(|e| color_attr(rv, e, "color"));
        let Some(argb) = solid else { continue };
        for y in y0..y0 + th {
            for x in x0..x0 + tw {
                let inside = !oval || {
                    let nx = (x - x0) as f32 + 0.5 - tw as f32 / 2.0;
                    let ny = (y - y0) as f32 + 0.5 - th as f32 / 2.0;
                    let rx = tw as f32 / 2.0;
                    let ry = th as f32 / 2.0;
                    rx > 0.0 && ry > 0.0 && (nx * nx) / (rx * rx) + (ny * ny) / (ry * ry) <= 1.0
                };
                if inside {
                    blend_px(&mut canvas, x, y, cw, argb);
                }
            }
        }
        any = true;
    }
    any.then_some((cw as u32, ch as u32, Rc::new(canvas)))
}

/// Standalone xml `<shape>` drawables (GradientDrawable): solid fill,
/// linear gradient, oval/rectangle masking and uniform corner radius.
/// These are ubiquitous background drawables — Anki's intro hero area
/// is a gradient shape — and without a renderer every gradient/shape
/// background paints nothing.
fn render_shape(rv: RCtx<'_>, res_id: u32) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let els = rv.res.document(res_id)?;
    let root = els.iter().find(|e| e.depth == 0 && e.name == "shape")?;
    let span = |name: &str| els.iter().find(|e| e.name == name);
    let oval = matches!(root.android("shape"), Some(Value::Int(1)));
    let ring = matches!(root.android("shape"), Some(Value::Int(3)));
    // useLevel rings are level-dependent (progress arcs) — a static
    // rasterization would freeze whatever level happened to be current,
    // and level 0 draws nothing in real Android. Decline them here; the
    // host ProgressBar lane renders them live (cont.10229).
    if ring && matches!(root.android("useLevel"), Some(Value::Bool(true)) | Some(Value::Int(1))) {
        return None;
    }
    let size_el = span("size");
    let w = size_el
        .and_then(|e| xml_dimen_attr(rv, e, "width"))
        .unwrap_or(96.0)
        .round()
        .clamp(1.0, 1024.0) as usize;
    let h = size_el
        .and_then(|e| xml_dimen_attr(rv, e, "height"))
        .unwrap_or(96.0)
        .round()
        .clamp(1.0, 1024.0) as usize;
    let solid = span("solid").and_then(|e| color_attr(rv, e, "color"));
    let grad = span("gradient");
    let (gc_start, gc_end, gc_center, gangle) = match grad {
        Some(g) => (
            color_attr(rv, g, "startColor"),
            color_attr(rv, g, "endColor"),
            color_attr(rv, g, "centerColor"),
            match g.android("angle") {
                Some(Value::Float(f)) => *f,
                Some(Value::Int(i)) => *i as f32,
                _ => 0.0,
            },
        ),
        None => (None, None, None, 0.0),
    };
    if solid.is_none() && gc_start.is_none() && gc_end.is_none() {
        return None;
    }
    let radius = span("corners")
        .and_then(|e| xml_dimen_attr(rv, e, "radius"))
        .unwrap_or(0.0)
        .max(0.0);
    let mut px = vec![0u8; w * h * 4];
    let rad = (gangle.to_radians()).sin_cos();
    let (sn, cs) = rad;
    // Project onto the gradient axis: android angle 0 = left-to-right,
    // positive angles rotate counter-clockwise in degrees.
    let color_at = |nx: f32, ny: f32| -> u32 {
        if let (Some(sc), Some(ec)) = (gc_start, gc_end) {
            // axis direction (cos, -sin); normalize projection to 0..1
            let proj = nx * cs - ny * sn;
            let lo = -0.5f32 * (cs.abs() + sn.abs());
            let hi = 0.5f32 * (cs.abs() + sn.abs());
            let mut t = if hi > lo { (proj - lo) / (hi - lo) } else { 0.0 };
            t = t.clamp(0.0, 1.0);
            let lerp = |a: u32, b: u32, t: f32| -> u32 {
                let ca = a.to_be_bytes();
                let cb = b.to_be_bytes();
                let mut out = [0u8; 4];
                for i in 0..4 {
                    out[i] = (ca[i] as f32 + (cb[i] as f32 - ca[i] as f32) * t) as u8;
                }
                u32::from_be_bytes(out)
            };
            if let Some(cc) = gc_center {
                if t < 0.5 {
                    lerp(sc, cc, t * 2.0)
                } else {
                    lerp(cc, ec, (t - 0.5) * 2.0)
                }
            } else {
                lerp(sc, ec, t)
            }
        } else {
            solid.unwrap_or(0)
        }
    };
    let (wf, hf) = (w as f32, h as f32);
    let ring_band = if ring {
        ring_shape_params(rv, res_id).map(|p| ring_band_from(&p, wf.min(hf)))
    } else {
        None
    };
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let inside = if let Some((inner_r, outer_r)) = ring_band {
                let nx = fx - wf / 2.0;
                let ny = fy - hf / 2.0;
                let r = (nx * nx + ny * ny).sqrt();
                r >= inner_r && r <= outer_r
            } else if oval {
                let nx = fx - wf / 2.0;
                let ny = fy - hf / 2.0;
                let rx = wf / 2.0;
                let ry = hf / 2.0;
                rx > 0.0 && ry > 0.0 && (nx * nx) / (rx * rx) + (ny * ny) / (ry * ry) <= 1.0
            } else if radius > 0.0 {
                // Rounded-rect signed distance: inside when the
                // straight skeleton or the corner circle contains us.
                let qx = (fx - wf / 2.0).abs() - (wf / 2.0 - radius).max(0.0);
                let qy = (fy - hf / 2.0).abs() - (hf / 2.0 - radius).max(0.0);
                let ax = qx.max(0.0);
                let ay = qy.max(0.0);
                let corner_d = (ax * ax + ay * ay).sqrt();
                (qx < 0.0 || qy < 0.0) || corner_d <= radius
            } else {
                true
            };
            if inside {
                let argb = color_at(fx / wf - 0.5, fy / hf - 0.5);
                blend_px(&mut px, x, y, w, argb);
            }
        }
    }
    Some((w as u32, h as u32, Rc::new(px)))
}

/// Ring band radii `(inner, outer)` inside `size` px (min dimension).
/// AOSP GradientDrawable: innerRadius is the explicit dimension or
/// size/innerRadiusRatio (default ratio 3); thickness likewise (default
/// ratio 9); the band runs outward from the inner radius and never
/// exceeds the bounds.
pub(crate) fn ring_band_from(params: &RingShape, size: f32) -> (f32, f32) {
    let inner = params
        .inner_px
        .or_else(|| {
            params
                .inner_ratio
                .map(|r| if r > 0.0 { size / r } else { size / 3.0 })
        })
        .unwrap_or(size / 3.0);
    let thickness = params
        .thickness_px
        .or_else(|| {
            params
                .thickness_ratio
                .map(|r| if r > 0.0 { size / r } else { size / 9.0 })
        })
        .unwrap_or(size / 9.0);
    let outer = (inner + thickness).min(size / 2.0);
    (inner.max(0.0), outer.max(0.0))
}

/// Parsed `<shape ring>` parameters — shared by the static rasterizer
/// (full rings) and the live host ProgressBar lane (level sweeps).
pub(crate) struct RingShape {
    pub color: u32,
    pub inner_ratio: Option<f32>,
    pub inner_px: Option<f32>,
    pub thickness_ratio: Option<f32>,
    pub thickness_px: Option<f32>,
    pub use_level: bool,
}

/// Parse `res_id` as a `<shape ring>` drawable, resolving the solid
/// color through the theme. `None` for any other drawable kind.
pub(crate) fn ring_shape_params(rv: RCtx<'_>, res_id: u32) -> Option<RingShape> {
    let els = rv.res.document(res_id)?;
    let root = els.iter().find(|e| e.depth == 0 && e.name == "shape")?;
    if !matches!(root.android("shape"), Some(Value::Int(3))) {
        return None;
    }
    let span = |name: &str| els.iter().find(|e| e.name == name);
    let color = span("solid").and_then(|e| color_attr(rv, e, "color"))?;
    let use_level = matches!(
        root.android("useLevel"),
        Some(Value::Bool(true)) | Some(Value::Int(1))
    );
    Some(RingShape {
        color,
        inner_ratio: f32_attr(rv, root, "innerRadiusRatio"),
        inner_px: xml_dimen_attr(rv, root, "innerRadius"),
        thickness_ratio: f32_attr(rv, root, "thicknessRatio"),
        thickness_px: xml_dimen_attr(rv, root, "thickness"),
        use_level,
    })
}

fn root_is(rv: RCtx<'_>, res_id: u32, name: &str) -> bool {
    rv.res
        .document(res_id)
        .is_some_and(|els| els.iter().any(|e| e.depth == 0 && e.name == name))
}

/// Render `res_id` when its XML document is a `<vector>` drawable.
/// Returns `(w, h, rgba8)` or `None` when it is not a vector.
pub(crate) fn render_vector(rv: RCtx<'_>, res_id: u32) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let res = rv.res;
    let els = res.document(res_id)?;
    render_vector_els(rv, &els)
}

/// Vector rasterization over an already-decoded element list — shared
/// by the plain vector path and the animated-vector inline-base
/// fallback (which rebases the nested vector's depths before calling).
fn render_vector_els(rv: RCtx<'_>, els: &[ovelo_apk::manifest::Element]) -> Option<(u32, u32, Rc<Vec<u8>>)> {
    let root = els.iter().find(|e| e.depth == 0 && e.name == "vector")?;
    let vw = f32_attr(rv, root, "viewportWidth").unwrap_or(24.0);
    let vh = f32_attr(rv, root, "viewportHeight").unwrap_or(24.0);
    if vw <= 0.0 || vh <= 0.0 || !vw.is_finite() || !vh.is_finite() {
        return None;
    }
    // `android:width`/`height` are the drawable's intrinsic physical
    // size (dp converted through resources). The bitmap's pixel extent
    // IS the logical unit every consumer measures in — supersizing
    // beyond it (even as a fallback for dimension-less XML) leaks
    // raster pixels into wrap-content measurement: icon buttons whose
    // XML omits dims measured vw*4=96px wide in the 360px window
    // (kp860). Internal SS anti-aliasing already covers crispness;
    // viewport units are the logical fallback, never scaled.
    let out_w = xml_dimen_attr(rv, root, "width")
        .unwrap_or(vw)
        .round()
        .clamp(1.0, 1024.0) as u32;
    let out_h = xml_dimen_attr(rv, root, "height")
        .unwrap_or(vh)
        .round()
        .clamp(1.0, 1024.0) as u32;
    let rw = (out_w * SS) as usize;
    let rh = (out_h * SS) as usize;
    // viewport → raster, preserving a non-square aspect ratio.
    let kx = out_w as f32 / vw * SS as f32;
    let ky = out_h as f32 / vh * SS as f32;
    let mut any = false;

    // Composite buffer at raster res; each `<path>` paints stroke over fill
    // over the previous content (document order).
    let mut hi = vec![0u8; rw * rh * 4];
    // Affine stack, one entry per `<group>` depth.
    let mut xf: Vec<(usize, Mat)> = Vec::new();
    for el in els.iter().filter(|e| e.depth > 0) {
        while xf.last().is_some_and(|(d, _)| *d >= el.depth) {
            xf.pop();
        }
        match el.name.as_str() {
            "group" => {
                let m = group_mat(rv, el);
                // Store the LOCAL matrix: both composition sites fold the
                // whole stack, so entries must be per-group locals. Storing
                // the cumulative matrix here double-composed every ancestor
                // (G1·G1G2·G1G2G3…) and flung nested-group geometry
                // offscreen — SVG-converted icons rasterized fully
                // transparent (cont.1168).
                xf.push((el.depth, m));
            }
            "path" => {
                let m = xf.iter().fold(Mat::IDENT, |acc, (_, m)| acc.then(m));
                let Some(data) = path_attr_res(rv, el).or_else(|| path_attr(el)) else { continue };
                let tr = Mat::scale(kx, ky).then(&m);
                let subs = parse_path(&data);
                let polys: Vec<Vec<(f32, f32)>> = subs
                    .iter()
                    .map(|s| s.pts.iter().map(|&(x, y)| tr.apply(x, y)).collect())
                    .filter(|p: &Vec<(f32, f32)>| p.len() >= 2)
                    .collect();
                if polys.is_empty() {
                    continue;
                }
                let fill = color_attr(rv, el, "fillColor");
                let stroke = color_attr(rv, el, "strokeColor");
                // No fill attr + stroke → transparent fill; no fill and no
                // stroke → the vector spec fills black.
                // No fill attr → transparent, NOT black: appcompat's
                // abc_ic_* family carries an attribute-less
                // full-viewport rect path that must stay invisible
                // (cont.1013 — the black default painted it opaque
                // over the whole icon, the white/black square slabs
                // on toolbar buttons).
                let fill_argb = fill.map(|c| mul_alpha(c, f32_attr(rv, el, "fillAlpha").unwrap_or(1.0)));
                if let Some(argb) = fill_argb {
                    // android:fillType — enum 1 / the string form — selects
                    // the even-odd winding rule for this path's fill.
                    let evenodd = match el.android("fillType") {
                        Some(Value::Int(1)) => true,
                        Some(Value::Str(s)) => s == "evenOdd",
                        _ => false,
                    };
                    let mut cov = vec![0u8; rw * rh];
                    accumulate_rule(&mut cov, &polys, rw, rh, evenodd);
                    paint(&mut hi, &cov, argb);
                    any = true;
                }
                if let Some(c) = stroke {
                    let argb = mul_alpha(c, f32_attr(rv, el, "strokeAlpha").unwrap_or(1.0));
                    let sw = f32_attr(rv, el, "strokeWidth").unwrap_or(1.0) * (kx + ky) * 0.5;
                    let polys: Vec<Vec<(f32, f32)>> = subs
                        .iter()
                        .flat_map(|s| {
                            let pts: Vec<(f32, f32)> =
                                s.pts.iter().map(|&(x, y)| tr.apply(x, y)).collect();
                            stroke_quads(&pts, s.closed, sw)
                        })
                        .collect();
                    let mut cov = vec![0u8; rw * rh];
                    accumulate(&mut cov, &polys, rw, rh);
                    paint(&mut hi, &cov, argb);
                    any = true;
                }
            }
            _ => {}
        }
    }
    if !any {
        return None;
    }
    let mut out = vec![0u8; (out_w * out_h * 4) as usize];
    let s = SS as usize;
    for y in 0..out_h as usize {
        for x in 0..out_w as usize {
            let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
            for dy in 0..s {
                for dx in 0..s {
                    let p = ((y * s + dy) * rw + (x * s + dx)) * 4;
                    r += hi[p] as u32;
                    g += hi[p + 1] as u32;
                    b += hi[p + 2] as u32;
                    a += hi[p + 3] as u32;
                }
            }
            let n = (s * s) as u32;
            let d = (y * out_w as usize + x) * 4;
            // Alpha-weighted rgb: a half-covered white edge subpixel mix
            // is white at partial alpha, never grey — averaging raw rgb
            // against the transparent black of empty subpixels darkens
            // every antialiased edge and defeats uniformity detection
            // downstream (the tinted-glyph composite lane, z141).
            // rgb averages over the COVERED subpixels only: the hi
            // buffer stores non-premultiplied colors, so antialiased
            // edge subpixels already carry full rgb at partial alpha —
            // dividing by the whole box count drags transparent black
            // into every edge (grey-fringed glyphs defeating the tint
            // composite's uniformity gate, z141). Alpha alone averages
            // over the full box, which is what carries coverage.
            // paint() blends PREMULTIPLIED (rgb scaled by coverage
            // alpha), so the box sums un-premultiply: rgb = sum*255/asum.
            // Interior pixels yield the exact fill color and antialiased
            // edges keep that color at partial alpha — never the grey
            // fringe that raw averaging produced (z141).
            if a > 0 {
                out[d] = ((r * 255) / a).min(255) as u8;
                out[d + 1] = ((g * 255) / a).min(255) as u8;
                out[d + 2] = ((b * 255) / a).min(255) as u8;
            } else {
                out[d] = 0;
                out[d + 1] = 0;
                out[d + 2] = 0;
            }
            out[d + 3] = (a / n) as u8;
        }
    }
    // `android:tint` on the vector root applies SRC_IN over the whole
    // drawable: every non-transparent pixel takes the tint color, alpha
    // modulated by the tint alpha. Stock icons ship white fills precisely
    // so the tint recolors them — without this, bottom-nav icons render
    // white-on-white (invisible) on light themes.
    if crate::dbg_flag("OVELO_TRACE_MENU") {
        eprintln!("[vector_tint] res tint_raw={:?} resolved={:?}", root.android("tint").map(|v| format!("{v:?}")), color_attr(rv, root, "tint").map(|c| format!("{c:#x}")));
    }
    if let Some(tint) = color_attr(rv, root, "tint") {
        let ta = (tint >> 24) & 0xff;
        let tr = (tint >> 16) & 0xff;
        let tg = (tint >> 8) & 0xff;
        let tb = tint & 0xff;
        for px in out.as_chunks_mut::<4>().0 {
            if px[3] != 0 {
                px[0] = tr as u8;
                px[1] = tg as u8;
                px[2] = tb as u8;
                px[3] = ((px[3] as u32 * ta) / 255) as u8;
            }
        }
    }
    if crate::dbg_flag("OVELO_OPSDBG") && out_w >= 48 && out_h >= 48 {
        let total = (out_w * out_h) as usize;
        let whiteop = out.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
        if whiteop * 100 / total.max(1) > 80 {
            eprintln!("[vecwhite] {out_w}x{out_h} white{whiteop}/{total}");
        }
    }
    Some((out_w, out_h, Rc::new(out)))
}

/// 2D affine: x' = a*x + c*y + e, y' = b*x + d*y + f.
#[derive(Clone, Copy)]
struct Mat {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Mat {
    const IDENT: Mat = Mat {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };
    fn scale(sx: f32, sy: f32) -> Mat {
        Mat {
            a: sx,
            d: sy,
            ..Mat::IDENT
        }
    }
    fn translate(tx: f32, ty: f32) -> Mat {
        Mat {
            e: tx,
            f: ty,
            ..Mat::IDENT
        }
    }
    fn rotate(deg: f32) -> Mat {
        let (s, c) = deg.to_radians().sin_cos();
        Mat {
            a: c,
            b: s,
            c: -s,
            d: c,
            ..Mat::IDENT
        }
    }
    /// self ∘ other — apply `other` first, then `self`.
    fn then(&self, o: &Mat) -> Mat {
        Mat {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            e: self.a * o.e + self.c * o.f + self.e,
            f: self.b * o.e + self.d * o.f + self.f,
        }
    }
    fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

/// `<group>` transform: T(pivot)·R(rot)·S(sx,sy)·T(translate)·T(-pivot).
fn group_mat(rv: RCtx<'_>, el: &Element) -> Mat {
    let px = f32_attr(rv, el, "pivotX").unwrap_or(0.0);
    let py = f32_attr(rv, el, "pivotY").unwrap_or(0.0);
    let rot = f32_attr(rv, el, "rotation").unwrap_or(0.0);
    let sx = f32_attr(rv, el, "scaleX").unwrap_or(1.0);
    let sy = f32_attr(rv, el, "scaleY").unwrap_or(1.0);
    let tx = f32_attr(rv, el, "translateX").unwrap_or(0.0);
    let ty = f32_attr(rv, el, "translateY").unwrap_or(0.0);
    // AOSP order: M = T(tx,ty) · T(px,py) · R · S · T(-px,-py) — the
    // group translation applies AFTER the pivot-relative scale/rotate.
    // The previous chain applied translate BEFORE scaling, so the
    // translation itself got scaled (1.78× a -205px offset flings the
    // glyph hundreds of px offscreen — nested-group SVG-converted icons
    // rasterized fully transparent, cont.1168).
    Mat::translate(tx, ty)
        .then(&Mat::translate(px, py))
        .then(&Mat::rotate(rot))
        .then(&Mat::scale(sx, sy))
        .then(&Mat::translate(-px, -py))
}

fn f32_attr(rv: RCtx<'_>, el: &Element, name: &str) -> Option<f32> {
    match el.android(name) {
        Some(Value::Float(f)) => Some(*f),
        Some(Value::Int(i)) => Some(*i as f32),
        Some(Value::Str(s)) => s.trim().parse().ok(),
        Some(Value::Other { data_type, data }) => match data_type {
            0x02 => theme_dimen(rv.res, rv.theme, *data, 0),
            0x04 => Some(f32::from_bits(*data)),
            0x05 | 0x06 => Some(crate::res::typed_px(&ovelo_apk::arsc::EntryValue {
                data_type: *data_type,
                data: *data,
                string: None,
            })),
            _ => None,
        },
        _ => None,
    }
}

fn path_attr(el: &Element) -> Option<String> {
    match el.android("pathData") {
        Some(Value::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

/// `pathData` resolving through the string table: aapt compiles long
/// path-data strings into TYPE_REFERENCE indirections in some builds
/// (design_ic_visibility — cont.1209), and reading only the inline
/// string form silently rasterized those vectors to nothing.
fn path_attr_res(rv: RCtx<'_>, el: &Element) -> Option<String> {
    match el.android("pathData") {
        Some(Value::Str(s)) => Some(s.clone()),
        Some(Value::Reference(r)) => rv.res.string_of(*r).map(|s| s.to_string()),
        Some(Value::Other { data_type: 0x03, data }) => rv.res.string_of(*data).map(|s| s.to_string()),
        _ => None,
    }
}

fn mul_alpha(argb: u32, alpha: f32) -> u32 {
    let a = ((argb >> 24) as f32 * alpha.clamp(0.0, 1.0)) as u32;
    (a << 24) | (argb & 0x00ff_ffff)
}

fn color_attr(rv: RCtx<'_>, el: &Element, name: &str) -> Option<u32> {
    color_of(rv, el.android(name)?)
}

fn color_of(rv: RCtx<'_>, v: &Value) -> Option<u32> {
    match v {
        Value::Str(s) => parse_color(s),
        Value::Int(i) => Some(*i as u32),
        Value::Other { data_type, data } if (0x1c..=0x1f).contains(data_type) => Some(*data),
        Value::Other {
            data_type: 0x02,
            data,
        } => resolve_ref_color(rv, *data),
        Value::Reference(r) => resolve_ref_color(rv, *r),
        _ => None,
    }
}

/// `@color/x` → the entry; `?attr/x` → theme chain (with `?attr` chases).
pub(crate) fn resolve_ref_color(rv: RCtx<'_>, id: u32) -> Option<u32> {
    let res = rv.res;
    if let Some(ev) = res.entry_value(id) {
        if let Some(c) = entry_color_depth(res, ev, 0, Some(rv.theme)) {
            return Some(c);
        }
    }
    if let Some(c) = csl_resting_color_depth(res, id, 0, Some(rv.theme)) {
        return Some(c);
    }
    if let Some(c) = crate::res::framework_color(id) {
        return Some(c);
    }
    let mut cur = id;
    for _ in 0..8 {
        let layer_hit = rv
            .layers
            .iter()
            .rev()
            .find_map(|t| res.style_item(*t, cur));
        let Some(ev) = layer_hit.or_else(|| res.style_item(rv.theme, cur)) else {
            // The reference chain can end at a FRAMEWORK attr
            // (0x0101xxxx — e.g. appcompat's colorControlNormal ->
            // android:textColorSecondary): framework attrs are never in
            // the app arsc, so the theme walk misses — resolve against
            // the AOSP default-theme values instead of dead-ending the
            // whole chain (white toolbar menu icons, cont.1046).
            return crate::res::framework_attr_color_themed(rv.res, rv.theme, cur);
        };
        match entry_color_depth(res, ev, 0, Some(rv.theme)) {
            Some(c) => return Some(c),
            None if ev.data_type == 0x02 => cur = ev.data,
            None => return None,
        }
    }
    crate::res::framework_attr_color_themed(rv.res, rv.theme, cur)
}

fn entry_color_depth(
    res: &crate::res::ApkResources,
    ev: &ovelo_apk::arsc::EntryValue,
    depth: u32,
    theme: Option<u32>,
) -> Option<u32> {
    // Selector item colors chain back through reference hops; a cyclic
    // color resource must not recurse without bound.
    if depth > 6 {
        return None;
    }
    // TYPE_REFERENCE chains are walked iteratively — a cyclic or
    // self-referencing color resource must not recurse without bound.
    let mut ev = ev;
    for _ in 0..8 {
        match ev.data_type {
            0x1c..=0x1f | 0x10 | 0x11 => return Some(ev.data),
            // `android.R.color` ids live outside the app table.
            0x01 => {
                // `Resources.getColor` on an XML color state list yields its
                // resting-state (enabled, unpressed) item color — M3 widget
                // styles route backgroundTint through such selectors.
                if let Some(c) = csl_resting_color_depth(res, ev.data, depth + 1, theme) {
                    return Some(c);
                }
                match res.entry_value(ev.data) {
                    Some(next) => ev = next,
                    None => return crate::res::framework_color(ev.data),
                }
            }
            0x03 => {
                return ev.string.as_deref().and_then(parse_color);
            }
            _ => return None,
        }
    }
    None
}

/// Resting-state color of an XML `<selector>` color state list: positive
/// state constraints other than `state_enabled` never match the resting
/// state, negative constraints and the unqualified default item do. The
/// item colors themselves may chain further references.
pub(crate) fn csl_resting_color_depth(
    res: &crate::res::ApkResources,
    res_id: u32,
    depth: u32,
    theme: Option<u32>,
) -> Option<u32> {
    if depth > 6 {
        return None;
    }
    // Only color-typed XML files can be color state lists — without this
    // gate every reference chase parses the whole drawable/layout corpus.
    // AndResGuard-obfuscated packages flatten `res/color/foo.xml` into
    // `res/x1.xml`, so the type string (which survives obfuscation in the
    // arsc) is authoritative; the path prefix is the fast path.
    let path = res.file_path(res_id)?;
    if !path.ends_with(".xml") {
        return None;
    }
    if !path.starts_with("res/color") && res.type_name(res_id) != Some("color") {
        return None;
    }
    let els = res.document(res_id)?;
    els.iter().find(|e| e.depth == 0 && e.name == "selector")?;
    // First matching item in document order wins, exactly as Android's
    // ColorStateList state matching does.
    let mut found: Option<&ovelo_apk::manifest::Element> = None;
    for item in els.iter().filter(|e| e.depth == 1 && e.name == "item") {
        let mut matches = true;
        for a in &item.attrs {
            if !a.name.starts_with("state_") {
                continue;
            }
            let positive =
                matches!(a.value, ovelo_apk::manifest::Value::Bool(true) | ovelo_apk::manifest::Value::Int(1));
            if positive && a.name != "state_enabled" {
                // Positive constraints on states absent at rest never match.
                matches = false;
                break;
            }
            if !positive && a.name == "state_enabled" {
                // `state_enabled=false` rows are the disabled presentation —
                // the resting state IS enabled, so they never match it.
                matches = false;
                break;
            }
        }
        if matches {
            found = Some(item);
            break;
        }
    }
    let item = found?;
    if std::env::var_os("OVELO_CSLX").is_some() {
        eprintln!("[cslx] {res_id:#x} item-found alpha={:?} color={:?}", item.android("alpha"), item.android("color"));
    }
    // `<item android:alpha>` scales the row's color alpha — the material
    // stroke selectors (mtrl_btn_stroke_color_selector: colorOnSurface at
    // alpha 0.12 for the unchecked row) render faint gray outlines on
    // device; ignoring the alpha painted full-strength dark boxes
    // (sensors2 outlined buttons, cont.10523).
    let row_alpha = match item.android("alpha") {
        Some(ovelo_apk::manifest::Value::Float(f)) => *f,
        Some(ovelo_apk::manifest::Value::Int(i)) => *i as f32,
        Some(ovelo_apk::manifest::Value::Other { data_type: 0x04, data }) => f32::from_bits(*data),
        _ => 1.0,
    };
    let apply_alpha = move |c: u32| -> u32 {
        if row_alpha >= 1.0 {
            return c;
        }
        let a = ((c >> 24) as f32 * row_alpha).round() as u32;
        (a.min(255) << 24) | (c & 0x00ff_ffff)
    };
    // Typed attribute values surface as `Other` — color state list items
    // carry attr hops (`?attr/colorPrimary`, data_type 0x02) and resource
    // references (0x01) in that form rather than as Value::Reference.
    let color_val = item.android("color").map(|v| match v {
        ovelo_apk::manifest::Value::Other { data_type: 0x01, data } => {
            ovelo_apk::manifest::Value::Reference(*data)
        }
        ovelo_apk::manifest::Value::Other { data_type, data }
            if (0x1c..=0x20).contains(data_type) || *data_type == 0x10 || *data_type == 0x11 =>
        {
            ovelo_apk::manifest::Value::Int(*data as i64)
        }
        other => other.clone(),
    });
    // Attr hops (0x02) resolve through the bound theme before the literal chase.
    if let Some(ovelo_apk::manifest::Value::Other { data_type: 0x02, data }) = item.android("color") {
        if let Some(t) = theme {
            let mut cur = *data;
            for _ in 0..4 {
                match res.style_item(t, cur).cloned() {
                    Some(ev) if (0x1c..=0x20).contains(&ev.data_type)
                        || ev.data_type == 0x10
                        || ev.data_type == 0x11 =>
                    {
                        return Some(apply_alpha(ev.data));
                    }
                    Some(ev) if ev.data_type == 0x02 => cur = ev.data,
                    Some(ev) if ev.data_type == 0x01 => {
                        if let Some(c) = entry_color_depth(res, &ev, depth + 1, theme) {
                            return Some(apply_alpha(c));
                        }
                        return None;
                    }
                    _ => return None,
                }
            }
        }
        return None;
    }
    match color_val.as_ref().or(item.android("color")) {
        Some(ovelo_apk::manifest::Value::Reference(id)) => {
            // Flat literal chase only: selector item colors in practice are
            // direct colors or one reference hop to one. Routing back through
            // the full entry_color recursion multiplies document parses
            // exponentially (depth × breadth) and wedges the first frame.
            let mut cur = *id;
            let mut out = None;
            for _ in 0..4 {
                let next = res.entry_value(cur).cloned();
                match next {
                    Some(ev) if (0x1c..=0x20).contains(&ev.data_type) || ev.data_type == 0x10 || ev.data_type == 0x11 => {
                        out = Some(apply_alpha(ev.data));
                        break;
                    }
                    Some(ev) if ev.data_type == 0x01 => cur = ev.data,
                    Some(ev) if ev.data_type == 0x02 => {
                        // `?attr/colorPrimary` hops are the common M3 case:
                        // resolve the attr through the bound theme and keep
                        // chasing the literal it lands on.
                        match theme.and_then(|t| res.style_item(t, ev.data)).cloned() {
                            Some(tv) if (0x1c..=0x20).contains(&tv.data_type)
                                || tv.data_type == 0x10
                                || tv.data_type == 0x11 =>
                            {
                                out = Some(apply_alpha(tv.data));
                            }
                            Some(tv) if tv.data_type == 0x01 => {
                                // One more reference hop through the literal chase.
                                if let Some(c) = entry_color_depth(res, &tv, depth + 1, theme) {
                                    out = Some(c);
                                }
                            }
                            _ => {}
                        }
                        break;
                    }
                    _ => break,
                }
            }
            out
        }
        Some(ovelo_apk::manifest::Value::Int(c)) => Some(apply_alpha(*c as u32)),
        Some(ovelo_apk::manifest::Value::Str(s)) => parse_color(s).map(apply_alpha),
        _ => None,
    }
}

/// Stroke `(argb, width_px)` for a `<shape>` drawable, following an
/// unqualified `<selector>` item when needed. Shape fills are already
/// approximated as flat backgrounds; the stroke is spatial and cannot be
/// represented by that fill color.
pub(crate) fn drawable_shape_stroke(rv: RCtx<'_>, res_id: u32) -> Option<(u32, i32, i32)> {
    if rv.depth >= 16 {
        return None;
    }
    let els = rv.res.document(res_id)?;
    if els.iter().any(|e| e.depth == 0 && e.name == "shape") {
        let stroke = els.iter().find(|e| e.name == "stroke")?;
        let color = color_attr(rv, stroke, "color")?;
        let width = xml_dimen_attr(rv, stroke, "width")
            .unwrap_or(1.0)
            .round()
            .max(1.0) as i32;
        // `<corners>` rides the same shape element as the fill — a
        // rounded outline (material text fields, outlined buttons)
        // loses every corner when the stroke lane drops it.
        let radius = els
            .iter()
            .find(|e| e.name == "corners")
            .and_then(|e| xml_dimen_attr(rv, e, "radius"))
            .unwrap_or(0.0)
            .round() as i32;
        return Some((color, width, radius));
    }
    if els.iter().any(|e| e.depth == 0 && e.name == "selector") {
        for el in els.iter().filter(|e| e.depth == 1 && e.name == "item") {
            let stated = el.attrs.iter().any(|a| {
                a.name.starts_with("state_")
                    && !(a.name == "state_enabled"
                        && matches!(a.value, Value::Bool(true) | Value::Int(1)))
            });
            if stated {
                continue;
            }
            if let Some(Value::Reference(child)) = el.android("drawable") {
                return drawable_shape_stroke(
                    RCtx {
                        depth: rv.depth + 1,
                        ..rv
                    },
                    *child,
                );
            }
        }
    }
    None
}

/// The shape kind (`shape` attr: 0=rectangle, 1=oval) of a drawable's
/// first shape element — descending into a ripple's content item, since
/// ripples wrap their visible shape as a child item. Used to render
/// oval backgrounds as circles instead of boxes (cont.1052).
pub(crate) fn drawable_shape_kind(rv: RCtx<'_>, res_id: u32) -> Option<i32> {
    if rv.depth >= 16 {
        return None;
    }
    let res = rv.res;
    let els = res.document(res_id)?;
    for el in els.iter() {
        match el.name.as_str() {
            "shape" => {
                for a in &el.attrs {
                    if a.name == "shape" {
                        if let Value::Int(k) = a.value {
                            return Some(k as i32);
                        }
                    }
                }
                return Some(0); // shape element present, kind default rect
            }
            "item" => {
                // ripple/selector content item: skip mask items, recurse
                // into referenced drawables; inline children are flat
                // siblings scanned by the outer loop naturally.
                let is_mask = el.attrs.iter().any(|a| {
            // Only @android:id/mask (0x0102002e) is the alpha mask —
            // content items legitimately carry their own layer ids
            // (calculatorYou's tonal-button ripple ids every item), and
            // treating any id'd item as the mask skipped the visible
            // fill too.
            a.name == "id"
                && matches!(&a.value, Value::Reference(r) if *r == 0x0102_002e)
                || a.name == "id"
                    && matches!(&a.value, Value::Other { data, .. } if *data == 0x0102_002e)
        });
                if is_mask {
                    continue;
                }
                if let Some(Value::Reference(r)) = el.android("drawable") {
                    if let Some(k) = drawable_shape_kind(
                        RCtx {
                            depth: rv.depth + 1,
                            ..rv
                        },
                        *r,
                    ) {
                        return Some(k);
                    }
                }
            }
            _ => {}
        }
    }
    None
}

/// Uniform corner radius (px) of a `<shape>` drawable, following
/// ripple/selector/indirection the same way [`drawable_shape_kind`]
/// does. Only the uniform `android:radius` is mined — per-corner
/// overrides are rare enough that the max of them would still be a
/// guess. Returns None when no shape anywhere in the chain declares
/// one, so callers can tell "no corners" apart from "not a shape".
/// `<inset>` drawable margins `(left, top, right, bottom)` in px —
/// compile-time static mining mirroring [`drawable_shape_corners`].
/// appcompat's abc_btn_default_mtrl_shape (the legacy material button
/// background on every pre-material3 app) insets its rounded-rect by
/// 4dp/6dp for the elevation-shadow margin; drawing the shape into the
/// full view bounds overpaints exactly that margin (cont.10541l).
/// Packed `<inset>` margins on inflated InsetDrawable objects:
/// 16 bits each of left/top/right/bottom in one I64 pseudo lane.
pub(crate) const P_INSET_PACKED: u32 = u32::MAX - 1004;

pub(crate) fn drawable_insets(rv: RCtx<'_>, res_id: u32) -> Option<(i32, i32, i32, i32)> {
    if rv.depth >= 16 {
        return None;
    }
    let els = rv.res.document(res_id)?;
    let root = els.iter().find(|e| e.depth == 0)?;
    if root.name == "inset" {
        let l = xml_dimen_attr(rv, root, "insetLeft").unwrap_or(0.0);
        let t = xml_dimen_attr(rv, root, "insetTop").unwrap_or(0.0);
        let r = xml_dimen_attr(rv, root, "insetRight").unwrap_or(0.0);
        let b = xml_dimen_attr(rv, root, "insetBottom").unwrap_or(0.0);
        return Some((l.round() as i32, t.round() as i32, r.round() as i32, b.round() as i32));
    }
    // Ripple/selector indirection: recurse into the non-mask default
    // item's referenced drawable, mirroring the corners scan.
    for el in els.iter() {
        if el.name != "item" {
            continue;
        }
        let is_mask = el.attrs.iter().any(|a| {
            a.name == "id"
                && matches!(&a.value, Value::Reference(r) if *r == 0x0102_002e)
                || a.name == "id"
                    && matches!(&a.value, Value::Other { data, .. } if *data == 0x0102_002e)
        });
        if is_mask {
            continue;
        }
        let stated = el.attrs.iter().any(|a| {
            a.name.starts_with("state_")
                && !(a.name == "state_enabled"
                    && matches!(a.value, Value::Bool(true) | Value::Int(1)))
        });
        if stated {
            continue;
        }
        if let Some(Value::Reference(child)) = el.android("drawable") {
            if let Some(ins) = drawable_insets(
                RCtx {
                    depth: rv.depth + 1,
                    ..rv
                },
                *child,
            ) {
                return Some(ins);
            }
        }
    }
    None
}

pub(crate) fn drawable_shape_corners(rv: RCtx<'_>, res_id: u32) -> Option<i32> {
    if rv.depth >= 16 {
        return None;
    }
    let els = rv.res.document(res_id)?;
    // The shape may be the root element OR inline inside a ripple /
    // selector / layer-list item at any depth (calculatorYou's key
    // tiles nest `<shape>` inside `<ripple><item android:id=
    // "@android:id/background">`) — scan every depth and take the
    // first shape's corners child.
    if let Some(shape) = els.iter().find(|e| e.name == "shape") {
        let corners = els
            .iter()
            .find(|e| e.name == "corners" && e.depth == shape.depth + 1)?;
        return xml_dimen_attr(rv, corners, "radius").map(|f| f.round() as i32);
    }
    // Ripple/selector/layer-list indirection: recurse into the
    // non-mask item's referenced drawable, mirroring the kind scan.
    for el in els.iter() {
        if el.name != "item" {
            continue;
        }
        let is_mask = el.attrs.iter().any(|a| {
            a.name == "id"
                && matches!(&a.value, Value::Reference(r) if *r == 0x0102_002e)
                || a.name == "id"
                    && matches!(&a.value, Value::Other { data, .. } if *data == 0x0102_002e)
        });
        if is_mask {
            continue;
        }
        let stated = el.attrs.iter().any(|a| {
            a.name.starts_with("state_")
                && !(a.name == "state_enabled"
                    && matches!(a.value, Value::Bool(true) | Value::Int(1)))
        });
        if stated {
            continue;
        }
        if let Some(Value::Reference(child)) = el.android("drawable") {
            if let Some(r) = drawable_shape_corners(
                RCtx {
                    depth: rv.depth + 1,
                    ..rv
                },
                *child,
            ) {
                return Some(r);
            }
        }
    }
    None
}

/// A drawable resource's representative fill color — used when a view
/// `background`/`foreground` resolves to an XML drawable we can't fully
/// rasterize: `<shape><solid>`, `<color>`, `<ripple>`'s color, a
/// `<selector>`/`<layer-list>` default item, `<inset>`'s content. Stated
/// items that carry explicit state (`state_pressed`…) are skipped so
/// the resting-state color wins.
pub(crate) fn drawable_flat_color(rv: RCtx<'_>, res_id: u32) -> Option<u32> {
    if crate::dbg_flag("OVELO_BGDBG") && res_id == 0x7f08007b {
        eprintln!("[bgdbg] flatcolor 0x7f08007b theme={:#x} depth={}", rv.theme, rv.depth);
    }
    if rv.depth >= 16 {
        return None;
    }
    let res = rv.res;
    let els = res.document(res_id)?;
    // A ripple is a touch-feedback overlay: borderless ripples contribute
    // nothing at rest. But a ripple WITH a content item shows that item at
    // rest exactly like any other drawable — the oval/solid green circle
    // behind KeePassDX's CTL entry icon never painted because the blanket
    // refusal swallowed the content item too (cont.1051). Mine the content
    // item's own fill; skip only the mask item.
    if els.first().map(|e| e.name.as_str()) == Some("ripple") {
        for el in els.iter() {
            if el.name != "item" {
                continue;
            }
            // The mask item carries android:id="@android:id/mask"; it is
            // alpha-channel business, never a visible fill.
            let is_mask = el.attrs.iter().any(|a| {
            // Only @android:id/mask (0x0102002e) is the alpha mask —
            // content items legitimately carry their own layer ids
            // (calculatorYou's tonal-button ripple ids every item), and
            // treating any id'd item as the mask skipped the visible
            // fill too.
            a.name == "id"
                && matches!(&a.value, Value::Reference(r) if *r == 0x0102_002e)
                || a.name == "id"
                    && matches!(&a.value, Value::Other { data, .. } if *data == 0x0102_002e)
        });
            if is_mask {
                continue;
            }
            if let Some(c) = color_attr(rv, el, "color") {
                return Some(c);
            }
            // Content item wrapping a shape/vector child: descend into the
            // inline child elements of this item (the shape's own solid).
            // The shape's elements are flat in the document — scan the
            // siblings after this item for solid/color at deeper depth.
            let item_depth = el.depth;
            let idx = els.iter().position(|e| std::ptr::eq(e, el)).unwrap_or(0);
            // State-aware descent: when the content item nests a
            // <selector>, only items matching the REST state count —
            // an item gated on state_selected=true must not contribute
            // its fill for an unselected view (the KeePassDX tab bar
            // painting solid amber, cont.1138). Rest-state match rule:
            // state_enabled=true matches (rest is enabled); every other
            // positive state assertion does not; negative constraints
            // match except state_enabled=false.
            let mut item_match: std::collections::HashMap<usize, bool> =
                std::collections::HashMap::new();
            for inner in els.iter().skip(idx + 1) {
                if inner.depth <= item_depth {
                    break;
                }
                if inner.name == "item" {
                    let m = inner
                        .attrs
                        .iter()
                        .filter(|a| a.name.starts_with("state_"))
                        .all(|a| {
                            let truthy = matches!(&a.value, Value::Bool(true) | Value::Int(1));
                            if a.name == "state_enabled" {
                                truthy
                            } else {
                                !truthy
                            }
                        });
                    item_match.insert(inner.depth, m);
                    continue;
                }
                if inner.name == "solid" || inner.name == "color" {
                    let blocked = item_match
                        .iter()
                        .any(|(d, m)| *d < inner.depth && *d > item_depth && !*m);
                    if blocked {
                        continue;
                    }
                    if let Some(c) = color_attr(rv, inner, "color") {
                        return Some(c);
                    }
                }
            }
            if let Some(Value::Reference(r)) = el.android("drawable") {
                return resolve_ref_color(rv, *r).or_else(|| {
                    drawable_flat_color(
                        RCtx {
                            depth: rv.depth + 1,
                            ..rv
                        },
                        *r,
                    )
                });
            }
        }
        return None;
    }
    let mut fallback: Option<u32> = None;
    for el in els.iter() {
        match el.name.as_str() {
            "shape" => {
                // handled by its <solid> child below
            }
            "solid" | "color" => {
                if let Some(c) = color_attr(rv, el, "color") {
                    return Some(c);
                }
            }
            "item" => {
                // Skip items bound to a state set; an unqualified item
                // is the drawable's default.
                let has_state = el.attrs.iter().any(|a| {
                    if !a.name.starts_with("state_") {
                        return false;
                    }
                    // state_enabled=true is the normal resting state and
                    // commonly accompanies otherwise default items;
                    // state_enabled=false is a real disabled-state rule.
                    if a.name == "state_enabled" {
                        matches!(&a.value, Value::Bool(false) | Value::Int(0))
                    } else {
                        true
                    }
                });
                if has_state {
                    continue;
                }
                if let Some(c) = color_attr(rv, el, "color") {
                    return Some(c);
                }
                if let Some(Value::Reference(r)) = el.android("drawable") {
                    if fallback.is_none() {
                        fallback = resolve_ref_color(rv, *r).or_else(|| {
                            drawable_flat_color(
                                RCtx {
                                    depth: rv.depth + 1,
                                    ..rv
                                },
                                *r,
                            )
                        });
                    }
                }
            }
            _ => {}
        }
    }
    fallback
}

pub(crate) fn parse_color(s: &str) -> Option<u32> {
    let s = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(match s.len() {
        3 => {
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            0xff00_0000 | ((r * 0x11) << 16) | ((g * 0x11) << 8) | (b * 0x11)
        }
        4 => {
            let (a, r, g, b) = ((v >> 12) & 0xf, (v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            ((a * 0x11) << 24) | ((r * 0x11) << 16) | ((g * 0x11) << 8) | (b * 0x11)
        }
        6 => 0xff00_0000 | v,
        8 => v,
        _ => return None,
    })
}

/// src-over composite `argb` through coverage into the raster buffer.
fn paint(hi: &mut [u8], cov: &[u8], argb: u32) {
    let (sa, sr, sg, sb) = (
        argb >> 24,
        (argb >> 16) & 0xff,
        (argb >> 8) & 0xff,
        argb & 0xff,
    );
    for (i, &c) in cov.iter().enumerate() {
        let a = sa * c as u32 / 255;
        if a == 0 {
            continue;
        }
        let p = i * 4;
        let inv = 255 - a;
        hi[p] = ((sr * a + hi[p] as u32 * inv) / 255) as u8;
        hi[p + 1] = ((sg * a + hi[p + 1] as u32 * inv) / 255) as u8;
        hi[p + 2] = ((sb * a + hi[p + 2] as u32 * inv) / 255) as u8;
        hi[p + 3] = (a + hi[p + 3] as u32 * inv / 255).min(255) as u8;
    }
}

/// One subpath after flattening.
struct Sub {
    pts: Vec<(f32, f32)>,
    closed: bool,
}

/// Parse the `pathData` mini-language (M L H V C S Q T A Z, rel variants).
fn parse_path(d: &str) -> Vec<Sub> {
    fn skip(b: &[u8], i: &mut usize) {
        while *i < b.len() && (b[*i] == b',' || b[*i].is_ascii_whitespace()) {
            *i += 1;
        }
    }
    fn num(b: &[u8], i: &mut usize) -> Option<f32> {
        skip(b, i);
        let s = *i;
        let mut j = s;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let mut digits = false;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
            digits = true;
        }
        if j < b.len() && b[j] == b'.' {
            j += 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
                digits = true;
            }
        }
        if !digits {
            *i = s;
            return None;
        }
        // The decimal point belongs to at most one number. Likewise an
        // exponent only joins the token when at least one exponent digit
        // follows; otherwise the `e` remains input and the path correctly
        // stops as malformed. This is what lets compressed coordinates
        // like `.5.5` and `1-2` lex as two numbers.
        let mut end = j;
        if j < b.len() && matches!(b[j], b'e' | b'E') {
            let mut k = j + 1;
            if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
                k += 1;
            }
            let exp_digits = k;
            while k < b.len() && b[k].is_ascii_digit() {
                k += 1;
            }
            if k > exp_digits {
                end = k;
            }
        }
        *i = end;
        std::str::from_utf8(&b[s..end]).ok()?.parse().ok()
    }
    fn num_at(b: &[u8], start: usize) -> Option<(f32, usize)> {
        let mut i = start;
        num(b, &mut i).map(|v| (v, i))
    }
    fn compact_flag_at(b: &[u8], start: usize) -> Option<(bool, usize)> {
        let mut i = start;
        skip(b, &mut i);
        let out = match b.get(i) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return None,
        };
        Some((out, i + 1))
    }
    fn numeric_flag_at(b: &[u8], start: usize) -> Option<(bool, usize)> {
        num_at(b, start).map(|(v, end)| (v != 0.0, end))
    }
    #[derive(Clone, Copy)]
    struct ArcArgs {
        rx: f32,
        ry: f32,
        rot: f32,
        large_arc: bool,
        sweep: bool,
        x: f32,
        y: f32,
        end: usize,
    }
    /// Parse one complete elliptical-arc argument group. Compact SVG flags
    /// are fixed-width single digits, but Android also accepts float
    /// spellings such as `0.0`. Trying the compact lane first resolves
    /// ambiguous input correctly (`11.5` is flags 1,1 then x=.5); only
    /// when that cannot produce the complete group do numeric flags win.
    fn arc_args(b: &[u8], start: usize, compact_flags: bool) -> Option<ArcArgs> {
        let (rx, pos) = num_at(b, start)?;
        let (ry, pos) = num_at(b, pos)?;
        let (rot, pos) = num_at(b, pos)?;
        let flag_at = if compact_flags { compact_flag_at } else { numeric_flag_at };
        let (large_arc, pos) = flag_at(b, pos)?;
        let (sweep, pos) = flag_at(b, pos)?;
        let (x, pos) = num_at(b, pos)?;
        let (y, end) = num_at(b, pos)?;
        Some(ArcArgs {
            rx,
            ry,
            rot,
            large_arc,
            sweep,
            x,
            y,
            end,
        })
    }
    fn command_end(b: &[u8], start: usize) -> usize {
        let mut end = start;
        while end < b.len() {
            // `e`/`E` are exponent letters, never path commands.
            if b[end].is_ascii_alphabetic() && !matches!(b[end], b'e' | b'E') {
                break;
            }
            end += 1;
        }
        end
    }
    fn uniform_arc_sequence(
        b: &[u8],
        start: usize,
        end: usize,
        compact: bool,
    ) -> Option<Vec<ArcArgs>> {
        let mut pos = start;
        let mut out = Vec::new();
        loop {
            let mut next = pos;
            skip(b, &mut next);
            if next >= end {
                pos = next;
                break;
            }
            let a = arc_args(b, next, compact)?;
            pos = a.end;
            out.push(a);
        }
        let mut tail = pos;
        skip(b, &mut tail);
        (!out.is_empty() && tail == end).then_some(out)
    }
    fn arc_sequence(b: &[u8], start: usize, end: usize) -> Option<Vec<ArcArgs>> {
        // Uniform readings win over mixed ones: when the whole segment
        // parses with one flag style, that style is what the author
        // wrote — treating the flags as mixed restyles coordinates the
        // numeric reading already nailed down.
        if let Some(groups) = uniform_arc_sequence(b, start, end, true) {
            return Some(groups);
        }
        if let Some(groups) = uniform_arc_sequence(b, start, end, false) {
            return Some(groups);
        }
        // Neither uniform style parses, so the segment genuinely mixes
        // compact and numeric flag groups. Explore forward from the
        // segment start: a state is a group boundary, each boundary has
        // at most two successors (compact/numeric), and every position
        // is expanded at most once — the scan stays linear in the
        // input length no matter how adversarial the repetition, with
        // no recursion for deep paths to overflow. Compact lanes are
        // explored first so ambiguous groups prefer the SVG spelling.
        use std::collections::{HashMap, HashSet};
        let normalized = |mut p: usize| {
            skip(b, &mut p);
            p
        };
        let start_pos = normalized(start);
        let mut parent: HashMap<usize, (usize, ArcArgs)> = HashMap::new();
        let mut visited: HashSet<usize> = HashSet::new();
        let mut worklist = vec![start_pos];
        let mut terminal = None;
        while let Some(p) = worklist.pop() {
            if p >= end {
                terminal = Some(p);
                break;
            }
            if !visited.insert(p) {
                continue;
            }
            // LIFO: push the numeric successor first so the compact
            // successor is explored first — compact-first preference.
            for compact in [false, true] {
                if let Some(a) = arc_args(b, p, compact) {
                    let q = normalized(a.end);
                    if q <= end && !visited.contains(&q) && !parent.contains_key(&q) {
                        parent.insert(q, (p, a));
                        worklist.push(q);
                    }
                }
            }
        }
        let mut cursor = terminal?;
        let mut out = Vec::new();
        while cursor != start_pos {
            let &(prev, a) = parent.get(&cursor)?;
            out.push(a);
            cursor = prev;
        }
        out.reverse();
        (!out.is_empty()).then_some(out)
    }
    fn out_done(mut out: Vec<Sub>, cur: Vec<(f32, f32)>, closed: bool) -> Vec<Sub> {
        if !cur.is_empty() {
            out.push(Sub { pts: cur, closed });
        }
        out
    }
    let b = d.as_bytes();
    let mut i = 0usize;
    let mut cmd = b' ';
    let mut out: Vec<Sub> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let (mut x, mut y) = (0f32, 0f32);
    let (mut sx, mut sy) = (0f32, 0f32);
    let (mut cx, mut cy) = (0f32, 0f32);
    let (mut qx, mut qy) = (0f32, 0f32);
    let (mut pc, mut pq) = (false, false);
    // Defined after the locals it touches (macro definition-site scoping).
    macro_rules! n {
        () => {
            match num(b, &mut i) {
                Some(v) => v,
                None => return out_done(out, cur, false),
            }
        };
    }
    loop {
        skip(b, &mut i);
        if i >= b.len() {
            return out_done(out, cur, false);
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if i >= b.len() && !matches!(cmd, b'Z' | b'z') {
                return out_done(out, cur, false);
            }
        }
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (nx, ny) = (n!(), n!());
                if !cur.is_empty() {
                    out.push(Sub {
                        pts: std::mem::take(&mut cur),
                        closed: false,
                    });
                }
                (x, y) = if rel { (x + nx, y + ny) } else { (nx, ny) };
                (sx, sy) = (x, y);
                cur.push((x, y));
                cmd = if rel { b'l' } else { b'L' };
                pc = false;
                pq = false;
            }
            b'Z' => {
                if !cur.is_empty() {
                    if *cur.last().unwrap() != (sx, sy) {
                        cur.push((sx, sy));
                    }
                    out.push(Sub {
                        pts: std::mem::take(&mut cur),
                        closed: true,
                    });
                }
                (x, y) = (sx, sy);
                // A `Z` takes no operands — leaving `cmd` at Z makes the
                // implicit-repeat path re-execute it forever on stray
                // input like `Z0`. A number after Z is malformed; end.
                cmd = b' ';
                pc = false;
                pq = false;
            }
            b'L' => {
                let (nx, ny) = (n!(), n!());
                (x, y) = if rel { (x + nx, y + ny) } else { (nx, ny) };
                cur.push((x, y));
                pc = false;
                pq = false;
            }
            b'H' => {
                let nx = n!();
                x = if rel { x + nx } else { nx };
                cur.push((x, y));
                pc = false;
                pq = false;
            }
            b'V' => {
                let ny = n!();
                y = if rel { y + ny } else { ny };
                cur.push((x, y));
                pc = false;
                pq = false;
            }
            b'C' => {
                let (a, b1) = (n!(), n!());
                let (c, d1) = (n!(), n!());
                let (e, f) = (n!(), n!());
                let (p1, p2, p3) = if rel {
                    ((x + a, y + b1), (x + c, y + d1), (x + e, y + f))
                } else {
                    ((a, b1), (c, d1), (e, f))
                };
                flatten_cubic(&mut cur, (x, y), p1, p2, p3);
                (cx, cy) = p2;
                (x, y) = p3;
                pc = true;
                pq = false;
            }
            b'S' => {
                let (c, d1) = (n!(), n!());
                let (e, f) = (n!(), n!());
                let p1 = if pc {
                    (2.0 * x - cx, 2.0 * y - cy)
                } else {
                    (x, y)
                };
                let (p2, p3) = if rel {
                    ((x + c, y + d1), (x + e, y + f))
                } else {
                    ((c, d1), (e, f))
                };
                flatten_cubic(&mut cur, (x, y), p1, p2, p3);
                (cx, cy) = p2;
                (x, y) = p3;
                pc = true;
                pq = false;
            }
            b'Q' => {
                let (a, b1) = (n!(), n!());
                let (c, d1) = (n!(), n!());
                let (p1, p2) = if rel {
                    ((x + a, y + b1), (x + c, y + d1))
                } else {
                    ((a, b1), (c, d1))
                };
                flatten_quad(&mut cur, (x, y), p1, p2);
                (qx, qy) = p1;
                (x, y) = p2;
                pq = true;
                pc = false;
            }
            b'T' => {
                let (c, d1) = (n!(), n!());
                let p1 = if pq {
                    (2.0 * x - qx, 2.0 * y - qy)
                } else {
                    (x, y)
                };
                let p2 = if rel { (x + c, y + d1) } else { (c, d1) };
                flatten_quad(&mut cur, (x, y), p1, p2);
                (qx, qy) = p1;
                (x, y) = p2;
                pq = true;
                pc = false;
            }
            b'A' => {
                // Arc flags cannot be classified locally: `0.5` may be a
                // numeric sweep flag or the compact flag 0 followed by x=.5,
                // and implicit repetitions may even mix the two styles.
                // Only the complete operand segment up to the next command
                // disambiguates those readings, so each group is classified
                // with backtracking over the remainder.
                let end = command_end(b, i);
                let Some(args) = arc_sequence(b, i, end) else {
                    return out_done(out, cur, false);
                };
                i = end;
                for a in args {
                    let (laf, sf) = (a.large_arc, a.sweep);
                    let (nx, ny) = (a.x, a.y);
                    let p = if rel { (x + nx, y + ny) } else { (nx, ny) };
                    flatten_arc(
                        &mut cur,
                        (x, y),
                        a.rx.abs(),
                        a.ry.abs(),
                        a.rot,
                        laf,
                        sf,
                        p,
                    );
                    (x, y) = p;
                }
                pc = false;
                pq = false;
            }
            _ => return out_done(out, cur, false),
        }
    }
}

fn flatten_cubic(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    p3: (f32, f32),
) {
    const N: u32 = 16;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        let x =
            u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let y =
            u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        out.push((x, y));
    }
}

fn flatten_quad(out: &mut Vec<(f32, f32)>, p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)) {
    const N: u32 = 12;
    for i in 1..=N {
        let t = i as f32 / N as f32;
        let u = 1.0 - t;
        out.push((
            u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
            u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
        ));
    }
}

/// Endpoint-parametrized elliptical arc → polyline (SVG spec F.6.5).
#[allow(clippy::too_many_arguments)]
fn flatten_arc(
    out: &mut Vec<(f32, f32)>,
    p0: (f32, f32),
    rx: f32,
    ry: f32,
    rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    p1: (f32, f32),
) {
    if rx <= 0.0 || ry <= 0.0 || p0 == p1 {
        out.push(p1);
        return;
    }
    let phi = rot_deg.to_radians();
    let (sp, cp) = phi.sin_cos();
    let dx = (p0.0 - p1.0) / 2.0;
    let dy = (p0.1 - p1.1) / 2.0;
    let x1p = cp * dx + sp * dy;
    let y1p = -sp * dx + cp * dy;
    let mut rx = rx;
    let mut ry = ry;
    let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lam > 1.0 {
        let s = lam.sqrt();
        rx *= s;
        ry *= s;
    }
    let sign = if large_arc == sweep { -1.0f32 } else { 1.0 };
    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
    let co = sign * (num.max(0.0) / den.max(1e-9)).sqrt();
    let cxp = co * rx * y1p / ry;
    let cyp = -co * ry * x1p / rx;
    let cx = cp * cxp - sp * cyp + (p0.0 + p1.0) / 2.0;
    let cy = sp * cxp + cp * cyp + (p0.1 + p1.1) / 2.0;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let n = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let mut a = ((ux * vx + uy * vy) / n.max(1e-9)).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 {
            a = -a;
        }
        a
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let th1 = angle(1.0, 0.0, ux, uy);
    let mut dth = angle(ux, uy, vx, vy);
    if !sweep && dth > 0.0 {
        dth -= std::f32::consts::TAU;
    }
    if sweep && dth < 0.0 {
        dth += std::f32::consts::TAU;
    }
    let n = ((dth.abs() / (std::f32::consts::FRAC_PI_8)).ceil() as u32).max(1);
    for i in 1..=n {
        let t = th1 + dth * (i as f32 / n as f32);
        let (st, ct) = t.sin_cos();
        out.push((
            cx + rx * ct * cp - ry * st * sp,
            cy + rx * ct * sp + ry * st * cp,
        ));
    }
}

/// Expand an open/closed polyline into quadrilaterals of `w` raster px.
fn stroke_quads(pts: &[(f32, f32)], closed: bool, w: f32) -> Vec<Vec<(f32, f32)>> {
    let hw = w / 2.0;
    let mut polys = Vec::new();
    let n = pts.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    for i in 0..segs {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-6 {
            continue;
        }
        let (nx, ny) = (-dy / len * hw, dx / len * hw);
        polys.push(vec![
            (p.0 + nx, p.1 + ny),
            (q.0 + nx, q.1 + ny),
            (q.0 - nx, q.1 - ny),
            (p.0 - nx, p.1 - ny),
        ]);
        // Square joint at the shared vertex to cover gaps between segments.
        if i + 1 < segs || closed {
            let j = (i + 1) % n;
            polys.push(vec![
                (pts[j].0 - hw, pts[j].1 - hw),
                (pts[j].0 + hw, pts[j].1 - hw),
                (pts[j].0 + hw, pts[j].1 + hw),
                (pts[j].0 - hw, pts[j].1 + hw),
            ]);
        }
    }
    polys
}

/// Nonzero-winding scanline coverage into `cov` (0..255 per pixel).
fn accumulate(cov: &mut [u8], polys: &[Vec<(f32, f32)>], w: usize, h: usize) {
    accumulate_rule(cov, polys, w, h, false)
}

/// Scanline coverage with a selectable winding rule. The vector spec's
/// `fillType` is per-path: nonzero (default) fills where the winding
/// number is nonzero; evenOdd fills where the crossing count is odd —
/// the mechanism ring/hollow shapes use when both subpaths wind the
/// same direction. Without it ring vectors rasterize solid
/// (cont.1558).
fn accumulate_rule(cov: &mut [u8], polys: &[Vec<(f32, f32)>], w: usize, h: usize, evenodd: bool) {
    for y in 0..h {
        let yc = y as f32 + 0.5;
        let mut xs: Vec<(f32, i32)> = Vec::new();
        for poly in polys {
            let n = poly.len();
            for i in 0..n {
                let (x0, y0) = poly[i];
                let (x1, y1) = poly[(i + 1) % n];
                if (y0 <= yc) == (y1 <= yc) {
                    continue;
                }
                let x = x0 + (yc - y0) * (x1 - x0) / (y1 - y0);
                xs.push((x, if y1 > y0 { 1 } else { -1 }));
            }
        }
        if xs.is_empty() {
            continue;
        }
        xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut wind = 0i32;
        let mut px = 0f32;
        for (x, dir) in xs {
            let inside = if evenodd { wind % 2 != 0 } else { wind != 0 };
            if inside {
                let (l, r) = (px.max(0.0), x.min(w as f32));
                if r > l {
                    let li = l.floor() as usize;
                    let ri = r.ceil() as usize;
                    for xi in li..ri.min(w) {
                        let xl = (xi as f32).max(l);
                        let xr = (xi as f32 + 1.0).min(r);
                        let c = ((xr - xl) * 255.0) as u32;
                        let idx = y * w + xi;
                        cov[idx] = cov[idx].saturating_add(c.min(255) as u8);
                    }
                }
            }
            wind += if evenodd { 1 } else { dir };
            px = x;
        }
    }
}


#[cfg(test)]
mod intrinsic_tests {
    #[test]
    fn sensors2_stroke_selector_alpha_probe() {
        let blob = std::fs::read("/Users/devin/.ovelo/store/apks/b013ea21b280ec6d18c6f7adb7a1a23b6f56a5de48dbfd77649db2bd9384327a").unwrap();
        let res = crate::res::ApkResources::open(blob).unwrap();
        // no-theme first: does the resting row even resolve without a theme?
        let c = super::csl_resting_color_depth(&res, 0x7f0602ef, 0, None);
        println!("stroke resting no-theme = {c:#x?}");
        {
            let t = 0x7f11041bu32;
            let c2 = super::csl_resting_color_depth(&res, 0x7f0602ef, 0, Some(t));
            println!("stroke resting theme={t:#x} = {c2:#x?}");
        }
    }
    #[test]
    fn compact_decimal_numbers_split_at_the_second_decimal_point() {
        // Path-data compression may omit every separator that the grammar
        // makes redundant: `.5.5` is two coordinates, and `1-2` is x=1,
        // y=-2. Greedy decimal scanning otherwise makes the first number
        // unparsable and truncates the path.
        let subs = super::parse_path("M.5.5L1-2");
        assert_eq!(subs.len(), 1);
        assert_eq!(subs[0].pts, vec![(0.5, 0.5), (1.0, -2.0)]);
    }

    #[test]
    fn numeric_arc_flags_do_not_capture_following_commands() {
        // Numeric sweep flags are ambiguous with compact flags until the
        // whole command segment is considered: `0.5` is the sweep flag
        // here, while `.5` is not the x coordinate. Accepting the compact
        // read leaves `2` behind and truncates the following line command.
        let subs = super::parse_path("M2,2 A10,10 0 0 0.5 18,2 L20,5 Z");
        assert_eq!(subs.len(), 1, "numeric-flag arc must keep its subpath");
        let arc_hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 18.0).abs() < 0.01 && (*y - 2.0).abs() < 0.01
        });
        let line_hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 20.0).abs() < 0.01 && (*y - 5.0).abs() < 0.01
        });
        assert!(
            arc_hit && line_hit,
            "arc must reach (18,2) and the following line (20,5): {:?}",
            subs[0].pts
        );
    }

    #[test]
    fn compact_arc_flags_do_not_swallow_a_leading_decimal_endpoint() {
        // Backtracking matters in the ambiguous compact form: `11.5,25`
        // is flags 1,1 followed by x=.5, not a numeric second flag 1.5
        // followed by x=25 with no y operand.
        let subs = super::parse_path("M2,2 A10,10 0 11.5,25 Z");
        assert_eq!(subs.len(), 1, "ambiguous compact arc must keep its subpath");
        let hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 0.5).abs() < 0.01 && (*y - 25.0).abs() < 0.01
        });
        assert!(
            hit,
            "compact arc must reach endpoint (.5,25): {:?}",
            subs[0].pts
        );
    }

    #[test]
    fn decimal_arc_flags_parse_as_nonzero_numbers() {
        // Android's native PathParser reads all seven arc operands as
        // floats and later checks the flags with `!= 0`; asset authors can
        // therefore write the flags as `0.0`/`1.0`. The fixed-width SVG
        // compact form must not regress that accepted Android form.
        let subs = super::parse_path("M2,2 A10,10 0 0.0 1.0 18,2 Z");
        assert_eq!(subs.len(), 1, "decimal-flag arc must keep its subpath");
        let hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 18.0).abs() < 0.01 && (*y - 2.0).abs() < 0.01
        });
        assert!(
            hit,
            "decimal-flag arc must reach endpoint (18,2): {:?}",
            subs[0].pts
        );
    }

    #[test]
    fn uniform_numeric_arcs_win_over_mixed_readings() {
        // 49 numeric tokens = seven uniform float-flag groups advancing
        // (1,1) each. A compact-first misclassification instead reads
        // sweep flag `1` + x `.0` per group and drifts to (1,8).
        let mut d = String::from("M0,0 a");
        for _ in 0..7 {
            d.push_str("1 1 1 1 1.0 1 ");
        }
        d.push_str("1 1 1 0.0 1.0 1 1 z");
        let subs = super::parse_path(&d);
        assert_eq!(subs.len(), 1);
        let hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 7.0).abs() < 0.01 && (*y - 7.0).abs() < 0.01
        });
        assert!(hit, "uniform numeric arcs must reach (7,7): {:?}", subs[0].pts);
    }

    #[test]
    fn deeply_repeated_arcs_do_not_overflow_the_stack() {
        // Repetition count is attacker-controlled input: the operand
        // scan must be iterative end-to-end. Alternating compact-only
        // and numeric-only groups defeats both uniform readings, so the
        // mixed backtracking scan is what must stay stack-safe here.
        let mut d = String::from("M0,0 a");
        for _ in 0..2000 {
            d.push_str("1,1 0 111,1 1,1 0 0.0 1.0 1,1 ");
        }
        d.push('z');
        let subs = super::parse_path(&d);
        assert_eq!(subs.len(), 1, "deep mixed repetition must still parse");
        let hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 4000.0).abs() < 0.5 && (*y - 4000.0).abs() < 0.5
        });
        assert!(hit, "4000 mixed groups must advance to (4000,4000)");
    }

    #[test]
    fn mixed_arc_flag_styles_parse_group_by_group() {
        // Implicit repetition does not force a uniform flag style: the
        // first group compacts its flags (`0118` = 0,1 then x=18) while
        // the second writes them as decimal numbers. Each group must be
        // classified with the whole remainder in mind.
        let subs = super::parse_path("M2,2 A10,10 0 0118,2 10,10 0 0.0 1.0 20,5 L22,6 Z");
        assert_eq!(subs.len(), 1, "mixed-style arcs must keep their subpath");
        for (ex, ey) in [(18.0, 2.0), (20.0, 5.0), (22.0, 6.0)] {
            let hit = subs[0]
                .pts
                .iter()
                .any(|(x, y)| (*x - ex).abs() < 0.01 && (*y - ey).abs() < 0.01);
            assert!(hit, "missing point ({ex},{ey}): {:?}", subs[0].pts);
        }
    }

    #[test]
    fn chevron_implicit_lineto_parses_all_vertices() {
        // contactevents next-page chevron (cont.10541): implicit lineto
        // continuation after an explicit L must not drop vertices.
        let subs = super::parse_path("M10,6L8.59,7.41 13.17,12l-4.58,4.59L10,18l6,-6z");
        assert_eq!(subs.len(), 1, "single closed subpath");
        let pts = &subs[0].pts;
        for (ex, ey) in [(10.0, 6.0), (8.59, 7.41), (13.17, 12.0), (8.59, 16.59), (10.0, 18.0), (16.0, 12.0)] {
            let hit = pts.iter().any(|(x, y)| (*x - ex).abs() < 0.02 && (*y - ey).abs() < 0.02);
            assert!(hit, "vertex ({ex},{ey}) missing");
        }
        assert!(subs[0].closed, "z closes the subpath");
    }

    #[test]
    fn repeated_compact_arc_groups_keep_implicit_repetition() {
        // Segment-level parsing must preserve SVG's implicit repetition:
        // one `a` command can carry several complete seven-operand groups.
        let subs = super::parse_path("M0,0 a1,1 0 002,2 1,1 0 002,2 z");
        assert_eq!(subs.len(), 1);
        let hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 4.0).abs() < 0.01 && (*y - 4.0).abs() < 0.01
        });
        assert!(
            hit,
            "second relative arc must reach endpoint (4,4): {:?}",
            subs[0].pts
        );
    }

    #[test]
    fn compact_arc_flags_parse_as_single_digits() {
        // SVG/VectorDrawable arc flags are fixed-width tokens: in the W3C
        // compact form `0 1125,25` after the rotation is large=1, sweep=1,
        // x=25 — not large=11. Greedy number parsing otherwise discards the
        // whole arc as malformed.
        let subs = super::parse_path("M200,120 h-25 a25,25 0 1125,25 z");
        assert_eq!(subs.len(), 1, "compact arc must keep its subpath");
        let hit = subs[0].pts.iter().any(|(x, y)| {
            (*x - 200.0).abs() < 0.01 && (*y - 145.0).abs() < 0.01
        });
        assert!(
            hit,
            "relative compact arc must reach endpoint (200,145): {:?}",
            subs[0].pts
        );
    }

    #[test]
    fn evenodd_winding_carves_holes_nonzero_fills_solid() {
        // fillType regression pin (cont.1558): two concentric squares wound
        // in the SAME direction — the ring-authoring pattern evenOdd exists
        // for. nonzero winding must fill the whole outer square; evenOdd
        // must carve the inner hole. The scanline accumulate_rule is the
        // only fill-rule-aware point in the vector pipeline.
        // Outer 2,2..18,18 clockwise-ish; inner 6,6..14,14 same direction.
        let outer: Vec<(f32, f32)> = vec![
            (2.0, 2.0),
            (18.0, 2.0),
            (18.0, 18.0),
            (2.0, 18.0),
        ];
        let inner: Vec<(f32, f32)> = vec![
            (6.0, 6.0),
            (14.0, 6.0),
            (14.0, 14.0),
            (6.0, 14.0),
        ];
        let polys = vec![outer, inner];
        let (w, h) = (20usize, 20usize);

        let mut cov_nz = vec![0u8; w * h];
        super::accumulate_rule(&mut cov_nz, &polys, w, h, false);
        let mut cov_eo = vec![0u8; w * h];
        super::accumulate_rule(&mut cov_eo, &polys, w, h, true);

        // Center pixel (10,10) is inside the inner square: nonzero covers
        // it, evenOdd must not.
        let center = 10 * w + 10;
        assert!(
            cov_nz[center] > 200,
            "nonzero must cover the nested interior: {}",
            cov_nz[center]
        );
        assert!(
            cov_eo[center] == 0,
            "evenOdd must carve the nested interior: {}",
            cov_eo[center]
        );
        // Ring pixel (4,4) is inside the outer but outside the inner:
        // both rules cover it.
        let ring = 4 * w + 4;
        assert!(
            cov_nz[ring] > 200 && cov_eo[ring] > 200,
            "ring region covered under both rules: nz={} eo={}",
            cov_nz[ring],
            cov_eo[ring]
        );
    }

    #[test]
    fn layer_list_size_honored_in_intrinsic_extent() {
        // Regression (m3 tab indicator white pillars): the indicator XML is a
        // layer-list whose inline shape declares `<size height>` of a few dp,
        // but the raster canvas is 96x96. getIntrinsicHeight must resolve the
        // XML-declared size (small) not the raster extent, or the SlidingTabIndicator
        // stretches the drawable into a full-height white pillar.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let size = super::xml_intrinsic_size(rv, 0x7f080165)
            .expect("m3_tabs_rounded_line_indicator must declare an intrinsic size");
        assert!(
            size.1 > 0 && size.1 < 32,
            "intrinsic height must be the few-dp line, not the 96px raster: {:?}",
            size
        );
    }

    #[test]
    fn keepass_control_normal_probe() {
        // Diagnostic: what does the app theme actually define for the
        // copy-icon tint attrs? Production tints them amber; the runtime
        // resolves e2e3dd. Probe 0x7f040117 (the XML tint attr reference)
        // and framework colorControlNormal 0x1010098 across the theme.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for attr in [0x7f040117u32, 0x1010098u32] {
            let name = res.resource_name(attr).unwrap_or_else(|| "?".into());
            {
                let theme = 0x7f120146u32;
                match res.style_item(theme, attr) {
                    Some(ev) => eprintln!("[tnorm] attr={attr:#x} {name} theme={theme:#x} type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string),
                    None => eprintln!("[tnorm] attr={attr:#x} {name} theme={theme:#x} ABSENT"),
                }
            }
        }
        // Also: what attr NAME is 0x7f040117, and trace one hop if it is a reference.
        if let Some(ev) = res.style_item(0x7f120146, 0x7f040117) {
            if ev.data_type == 0x02 || ev.data_type == 0x01 {
                let n2 = res.resource_name(ev.data).unwrap_or_else(|| "?".into());
                eprintln!("[tnorm] 0x7f040117 hops to {:#x} {n2}", ev.data);
                if let Some(ev2) = res.style_item(0x7f120146, ev.data) {
                    eprintln!("[tnorm]   hop2 type={:#x} data={:#x} str={:?}", ev2.data_type, ev2.data, ev2.string);
                } else {
                    eprintln!("[tnorm]   hop2 ABSENT in app theme");
                }
            }
        }
    }

    #[test]
    fn white_key_dominant_color_probe() {
        // Diagnostic: dominant color census of the rendered key glyph.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        for id in [0x7f080139u32, 0x7f080167] {
            let name = res.resource_name(id).unwrap_or_default();
            if let Some((w, h, px)) = super::render_vector(rv, id) {
                use std::collections::HashMap;
                let mut colors: HashMap<(u8, u8, u8), usize> = HashMap::new();
                for c in px.chunks(4) {
                    if c[3] > 200 {
                        *colors.entry((c[0], c[1], c[2])).or_default() += 1;
                    }
                }
                let mut top: Vec<_> = colors.into_iter().collect();
                top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                eprintln!("[cprobe] {id:#x} {name} {w}x{h} top-opaque-colors: {:?}", top.iter().take(3).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn nested_group_vector_renders_nonzero_alpha() {
        // Regression (cont.1168): nested <group> transforms double-composed
        // — each stack entry stored the CUMULATIVE matrix and the path-time
        // fold composed the cumulative entries again, so nested-group
        // vectors (SVG-converted icons: ic_password_white_24dp, the whole
        // material_XX_32dp family) landed offscreen and rasterized fully
        // transparent. The white key glyph missing inside the amber circle.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let (w, h, px) = super::render_vector(rv, 0x7f080139).expect("ic_password_white_24dp must render");
        let total = (w * h) as usize;
        let nz = px.chunks(4).filter(|c| c[3] != 0).count();
        assert!(
            nz * 100 / total > 5,
            "nested-group vector must paint visible coverage, got {nz}/{total}"
        );
    }

    #[test]
    fn white_key_vector_lane_probe() {
        // Focused diagnostic: ic_password_white_24dp rasterizes fully
        // transparent in the census — print the per-path fill/stroke
        // resolution and path-parse results to identify the drop lane.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        for id in [0x7f080139u32, 0x7f080167] {
            let name = res.resource_name(id).unwrap_or_default();
            let Some(els) = res.document(id) else {
                eprintln!("[wprobe] {id:#x} {name}: no document (not xml?)");
                continue;
            };
            for el in els.iter().filter(|e| e.name == "path") {
                let data = super::path_attr(el).map(|d| d.chars().take(40).collect::<String>());
                let fill_raw = el.android("fillColor").map(|v| format!("{v:?}"));
                let fill = super::color_attr(rv, el, "fillColor").map(|c| format!("{c:#010x}"));
                let stroke = super::color_attr(rv, el, "strokeColor").map(|c| format!("{c:#010x}"));
                let full = super::path_attr(el).unwrap_or_default();
                let parsed = super::parse_path(&full);
                let pts: Vec<usize> = parsed.iter().map(|sp| sp.pts.len()).collect();
                let first = parsed.first().and_then(|sp| sp.pts.first().copied());
                eprintln!("[wprobe] {id:#x} {name} path: data={data:?} fill_raw={fill_raw:?} fill={fill:?} stroke={stroke:?} nsub={} pts={pts:?} first={first:?} fulllen={}", parsed.len(), full.len());
            }
            let root = els.iter().find(|e| e.depth == 0);
            if let Some(r) = root {
                eprintln!("[wprobe] {id:#x} {name} root={} tint={:?} w={:?} h={:?}", r.name, r.android("tint").map(|v| format!("{v:?}")), r.android("width").map(|v| format!("{v:?}")), r.android("height").map(|v| format!("{v:?}")));
            }
            if let Some(r) = els.iter().find(|e| e.depth == 0) {
                eprintln!("[wprobe] {id:#x} viewportW={:?} viewportH={:?}", r.android("viewportWidth").map(|v| format!("{v:?}")), r.android("viewportHeight").map(|v| format!("{v:?}")));
                eprintln!("[wprobe] {id:#x} f32viewportW={:?} f32viewportH={:?}", super::f32_attr(rv, r, "viewportWidth"), super::f32_attr(rv, r, "viewportHeight"));
                eprintln!("[wprobe] {id:#x} width_dimen={:?}", super::xml_dimen_attr(rv, r, "width"));
            }
            for el in els.iter().filter(|e| e.name == "group") {
                eprintln!("[wprobe] {id:#x} group: scaleX={:?} scaleY={:?} transX={:?} transY={:?} rot={:?}",
                    el.android("scaleX").map(|v| format!("{v:?}")), el.android("scaleY").map(|v| format!("{v:?}")),
                    el.android("translateX").map(|v| format!("{v:?}")), el.android("translateY").map(|v| format!("{v:?}")),
                    el.android("rotation").map(|v| format!("{v:?}")));
            }
            if let Some((w, h, px)) = super::render_vector(rv, id) {
                let total = (w * h) as usize;
                let nz = px.chunks(4).filter(|c| c[3] != 0).count();
                let wh = px.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
                eprintln!("[wprobe] {id:#x} {name} render_vector direct: {w}x{h} nz{}/{} white{}", nz, total, wh);
            } else {
                eprintln!("[wprobe] {id:#x} {name} render_vector direct: None");
            }
            if let Some((w, h, px)) = super::drawable_bitmap(rv, id) {
                let total = (w * h) as usize;
                let nz = px.chunks(4).filter(|c| c[3] != 0).count();
                eprintln!("[wprobe] {id:#x} {name} drawable_bitmap: {w}x{h} nz{}/{}", nz, total);
            }
        }
    }

    /// Regression (cont.1209): aapt-compiled path-data string references
    /// and animated-selector roots must rasterize — the toolbar-icon
    /// primary-resolution family. Pre-fix all three returned None.
    #[test]
    fn animated_selector_and_pathdata_ref_rasterize() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        for (id, name) in [
            (0x7f0800d5u32, "design_ic_visibility (pathData string ref)"),
            (0x7f08015f, "m3_password_eye (animated-selector)"),
            (0x7f0801ce, "mtrl_switch_thumb (animated-selector)"),
        ] {
            let (w, h, px) = super::drawable_bitmap(rv, id)
                .unwrap_or_else(|| panic!("{name} rasterizes"));
            assert!(w > 0 && h > 0, "{name} nonzero dims");
            let nz = px.chunks(4).filter(|c| c[3] != 0).count();
            assert!(nz > 100, "{name} has glyph content (nz={nz})");
        }
    }

    #[test]
    fn keepass_menu_doc_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for mid in [0x7f0e000fu32, 0x7f0e0000, 2131231044, 2131230992, 0x7f0800de] {
            eprintln!("[menudoc] {mid:#x} name={:?}", res.resource_name(mid));
            if let Some(els) = res.document(mid) {
                eprintln!("[menudoc] {mid:#x} elements={}", els.len());
                for e in els.iter() {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("[menudoc]   d{} {} {}", e.depth, e.name, attrs.join(" ").chars().take(200).collect::<String>());
                }
            } else {
                eprintln!("[menudoc] {mid:#x} NO DOCUMENT");
            }
        }
    }

    #[allow(dead_code)]
    fn keepass_named_res_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for probe in ["abc_ic_ab_back_material", "abc_ic_arrow_drop_right_material", "ic_arrow_back_24px"] {
            eprintln!("[named] probe {probe} -> {:#x?}", res.typed_id_named(probe, "drawable"));
        }
        for cid in [0x7f0800d5u32, 0x7f0800d6] {
            eprintln!("[named] child {cid:#x} -> {:?}", res.resource_name(cid));
            if let Some(els) = res.document(cid) {
                for e in els.iter().take(4) {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("[named]   d{} {} {}", e.depth, e.name, attrs.join(" ").chars().take(220).collect::<String>());
                }
            }
        }
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        // cont.1248: decisive check — does the back-arrow raster itself
        // carry two glyphs? print the alpha x-projection clusters.
        if let Some(abid) = res.typed_id_named("abc_ic_ab_back_material", "drawable") {
            if let Some((w, h, px)) = super::drawable_bitmap(rv, abid) {
                let mut cols: Vec<usize> = Vec::new();
                for x in 0..w as usize {
                    let mut n = 0usize;
                    for y in 0..h as usize {
                        if px[(y * w as usize + x) * 4 + 3] > 40 { n += 1; }
                    }
                    if n > 0 { cols.push(x); }
                }
                let mut clusters: Vec<(usize, usize)> = Vec::new();
                for &x in &cols {
                    if let Some(last) = clusters.last_mut() {
                        if x <= last.1 + 1 { last.1 = x; continue; }
                    }
                    clusters.push((x, x));
                }
                eprintln!("[abarrow] {abid:#x} raster {w}x{h} alpha-x-clusters {clusters:?}");
            } else {
                eprintln!("[abarrow] {abid:#x} raster NONE");
            }
        }
        // cont.1274: fill-resolution decisive probe — print every path's
        // raw fillColor attr plus its resolved color for the white-key and
        // the never-born mystery resource 0x7f0800ed.
        eprintln!("[named] 0x7f0800ed name -> {:?}", res.resource_name(0x7f0800ed));
        // cont.1281: tint-value resolution probe — what do the key theme
        // attrs resolve to in the KeePassDX night theme (and the actionbar
        // theme if different): colorControlNormal should be light, not
        // the dark surface 1d2f1f.
        {
            // guess-ish ids printed below
            let (attr, theme) = (0x7f04009fu32, 0x7f120153u32);
            let _ = (attr, theme);
        }
        {
            let tname = 0x7f120153u32;
            eprintln!("[tprobe] theme {tname:#x} -> {:?}", res.resource_name(tname));
        }
        // cont.1281 followup: which attrs in the night theme resolve to
        // the dark 1d2f1f — the wrong icon-tint suspect.
        let items = res.style_attrs(0x7f120153); if !items.is_empty() {
            for (aid, ev) in items.iter() {
                let c = super::entry_color_depth(&res, ev, 0, Some(0x7f120153)).or_else(|| {
                    if ev.data_type == 0x02 || ev.data_type == 0x01 {
                        super::resolve_ref_color(super::RCtx { res: &res, theme: 0x7f120153, layers: &[], depth: 0 }, ev.data)
                    } else { None }
                });
                if let Some(c) = c {
                    if c == 0xff1d2f1f || c == 0xffe2e3dd || c == 0xffcac4d0 {
                        eprintln!("[tprobe] theme-item {aid:#x} {:?} -> {c:#010x}", res.resource_name(*aid));
                    }
                }
            }
        }
        // find attr ids by name
        for an in ["colorControlNormal", "colorSurface", "colorAccent", "textColorPrimary", "android:colorControlNormal"] {
            let id = res.typed_id_named(an, "attr");
            eprintln!("[tprobe] attr {an} -> {id:#x?}");
            if let Some(aid) = id {
                {
                    let theme = 0x7f120153u32;
                    let v = res.style_item(theme, aid);
                    eprintln!("[tprobe]   theme {theme:#x} item -> {v:?}");
                    if let Some(ev) = v {
                        let c = super::entry_color_depth(&res, ev, 0, Some(theme)).or_else(|| {
                            if ev.data_type == 0x02 || ev.data_type == 0x01 {
                                super::resolve_ref_color(super::RCtx { res: &res, theme, layers: &[], depth: 0 }, ev.data)
                            } else { None }
                        });
                        eprintln!("[tprobe]   resolved color -> {:?}", c.map(|x| format!("{x:#010x}")));
                    }
                }
            }
        }
        for probe in ["ic_key_white_24dp", "ic_key_24dp", "ic_vpn_key", "ic_vpn_key_24dp", "ic_key_black_24dp", "ic_baseline_vpn_key", "ic_arrow_back_white_24dp"] {
            if let Some(id) = res.typed_id_named(probe, "drawable") {
                eprintln!("[fillprobe] {probe} id {id:#x}");
                if let Some(els) = res.document(id) {
                    for e in els.iter() {
                        if e.name != "path" { continue }
                        let raw = e.android("fillColor").map(|v| format!("{v:?}"));
                        let rcol = super::color_attr(rv, e, "fillColor").map(|c| format!("{c:#010x}"));
                        eprintln!("[fillprobe]   path fill raw={raw:?} resolved={rcol:?}");
                    }
                }
            }
        }
        for id in [0x7f0800d5u32, 0x7f0800d6, 0x7f08007f, 0x7f08015f, 0x7f0801ce] {
            let r = super::drawable_bitmap(rv, id);
            eprintln!("[named] raster {id:#x} -> {}", r.map(|(w,h,px)| format!("{w}x{h} nz{}", px.chunks(4).filter(|c| c[3]!=0).count())).unwrap_or("NONE".into()));
            eprintln!("[named] {id:#x} -> {:?}", res.resource_name(id));
            if let Some(els) = res.document(id) {
                for e in els.iter().take(6) {
                    eprintln!("[named]   d{} {} {:?}", e.depth, e.name, e.android("drawable"));
                }
            }
        }
    }

    #[test]
    fn shape_gradient_renders_nonuniform_pixels() {
        // Anki's intro hero is a standalone xml shape with a linear
        // gradient (intro_gradient 0x7f080237 in the anki apk). Before
        // the shape renderer the resource lane produced nothing and
        // every gradient/shape background painted invisible.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/c7056f611c66fc91a8e290e18268a0d708e813704f51c66e4af1534d468f6790");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("anki apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let (w, h, px) = super::drawable_bitmap(rv, 0x7f080237)
            .expect("intro_gradient must rasterize");
        assert!(w > 0 && h > 0, "nonzero raster extent");
        let nzalpha = px.chunks(4).filter(|c| c[3] != 0).count();
        assert!(nzalpha > 0, "gradient must produce opaque pixels");
        // A gradient is not a uniform fill: at least two distinct
        // colors must appear.
        let mut colors = std::collections::HashSet::new();
        for c in px.chunks(4).take(4000) {
            if c[3] != 0 {
                colors.insert((c[0], c[1], c[2]));
            }
        }
        assert!(colors.len() >= 2, "gradient must vary in color, got {:?}", colors.len());
    }

    #[test]
    fn keepass_drawable_census_probe() {
        // Diagnostic (cont.1167): enumerate KeePassDX drawable resources,
        // rasterize each through the resource lane, and report any whose
        // output is fully transparent or >80% white-opaque — the two
        // failure shapes observed in the entry-icon bitmaps. Not an
        // assertion test: a census printout for lane identification.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let mut hits = 0usize;
        for id in 0x7f080001u32..0x7f080400 {
            if res.type_name(id) != Some("drawable") {
                continue;
            }
            let name = res.resource_name(id).unwrap_or_default();
            let Some((w, h, px)) = super::drawable_bitmap(rv, id) else {
                if name.contains("arrow") || name.contains("nav") || name.contains("menu") || name.contains("close") || name.contains("back") {
                    eprintln!("[census-none] {id:#x} {name} raster NONE");
                }
                continue;
            };
            let total = (w * h) as usize;
            if total == 0 {
                continue;
            }
            let nzalpha = px.chunks(4).filter(|c| c[3] != 0).count();
            let whiteop = px.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
            if nzalpha == 0 || whiteop * 100 / total > 80 {
                hits += 1;
                eprintln!(
                    "[census] {id:#x} {name} {w}x{h} nzalpha{}% white{}%",
                    nzalpha * 100 / total,
                    whiteop * 100 / total
                );
            }
        }
        eprintln!("[census] done, {hits} suspicious drawables");
    }
    #[test]
    fn appinfo_theme_chain_probe() {
        // Diagnostic (cont.1492): resolve the style parent chain of the
        // applicationsinfo AppTheme 0x7f090000 — decides whether the light
        // toolbar bg or the dark button bgs are the mis-resolution.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/614a23ba2e234b4d29a453c5306ab5b8cf93c73b2c9ef771e1d2e9a762e79bcc");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("[chain] apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let mut cur = 0x7f090000u32;
        for _ in 0..8 {
            let name = res.resource_name(cur).unwrap_or_else(|| "?".into());
            let parent = res.style_parent(cur);
            eprintln!("[chain] style {cur:#x} {name} parent={:?}", parent.map(|p| format!("{p:#x} {:?}", res.resource_name(p))));
            match parent {
                Some(p) if p != 0 && p != cur => cur = p,
                _ => break,
            }
        }
        // what do windowBackground/actionBarStyle-ish attrs resolve to?
        for attr in [0x01010054u32, 0x0101021au32, 0x01010031u32] {
            let an = res.resource_name(attr).unwrap_or_else(|| "?".into());
            if let Some(ev) = res.style_item(0x7f090000, attr) {
                eprintln!("[chain] attr {attr:#x} {an} type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            } else {
                eprintln!("[chain] attr {attr:#x} {an} ABSENT in AppTheme");
            }
        }
    }

    #[test]
    fn visibility_eye_hole_punches_through() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let (w, h, px) = super::drawable_bitmap(rv, 0x7f0800d5).expect("visibility rasterizes");
        let total = (w * h) as usize;
        let nz = px.chunks(4).filter(|c| c[3] != 0).count();
        let cov = nz as f64 / total as f64;
        eprintln!("[viscov] {w}x{h} coverage={cov:.3} nz={nz}/{total}");
        // An eye outline with a punched hole covers roughly half the
        // bounding box; a solid block is ~all of it. Center ring pixels
        // (the hole annulus between pupil radius 3 and hole radius 5 of
        // a 24-unit viewport) must be TRANSPARENT.
        let cx = (w / 2) as usize;
        let cy = (h / 2) as usize;
        // ring at r=4/24 of width, sample 8 points around center
        let r = (w as f64 * 4.0 / 24.0) as isize;
        let mut ring_opaque = 0;
        for k in 0..8 {
            let a = k as f64 * std::f64::consts::TAU / 8.0;
            let x = (cx as isize + (a.cos() * r as f64) as isize) as usize;
            let y = (cy as isize + (a.sin() * r as f64) as isize) as usize;
            if x < w as usize && y < h as usize {
                let alpha = px[(y * w as usize + x) * 4 + 3];
                if alpha > 40 { ring_opaque += 1; }
            }
        }
        eprintln!("[viscov] ring_opaque={ring_opaque}/8");
        assert!(cov < 0.85, "eye must not be a solid block (cov={cov:.3})");
        // r=4/24 units samples the annulus boundary at this tiny raster —
        // AA fringe coverage legitimately crosses low alpha thresholds
        // there, so pin the strong-transparency majority (the winding-
        // punched hole) rather than a hard zero.
        assert!(ring_opaque <= 3, "hole ring must be mostly transparent (ring_opaque={ring_opaque})");
    }


    #[test]
    fn contentless_ripple_renders_transparent_not_mined_fill() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // Find a ripple whose items are all masked or reference-only
        // color — i.e. no content drawable. At rest Android renders
        // NOTHING for these (the ripple flash is transient); a solid
        // mined fill is the orange-square/gray-blob defect.
        let mut found = 0;
        for id in 0x7f080000u32..0x7f080300 {
            let Some(els) = res.document(id) else { continue };
            if !els.iter().any(|e| e.depth == 0 && e.name == "ripple") { continue }
            let mut has_content = false;
            for (i, it) in els.iter().enumerate() {
                if it.depth != 1 || it.name != "item" { continue }
                let masked = it.attrs.iter().any(|a| a.name == "id");
                if masked { continue }
                if it.android("drawable").is_some() { has_content = true; break }
                // inline shape/vector/selector children count as content
                let end = els[i + 1..].iter().position(|e| e.depth <= 1).map(|p| i + 1 + p).unwrap_or(els.len());
                if els[i + 1..end].iter().any(|e| matches!(e.name.as_str(), "shape" | "vector" | "selector" | "bitmap" | "layer-list")) {
                    has_content = true; break
                }
            }
            if has_content { continue }
            found += 1;
            let rv = super::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
            let rendered = super::render_ripple(rv, id, false);
            eprintln!("[rippletest] {id:#x} {} rendered={}",
                res.resource_name(id).unwrap_or_default(), rendered.is_some());
            let Some((w, h, px)) = rendered else {
                panic!("content-less ripple {id:#x} must render (transparently), not fall through to the fill-mining lane");
            };
            let max_alpha = px.chunks(4).map(|c| c[3]).max().unwrap_or(0);
            eprintln!("[rippletest]   {w}x{h} max_alpha={max_alpha}");
            assert!(max_alpha == 0,
                "content-less ripple {id:#x} must be fully transparent at rest (max_alpha={max_alpha})");
            if found >= 2 { break }
        }
        assert!(found > 0, "probe must exercise at least one content-less ripple");
    }

}
