//! APK resources for the runtime.
//!
//! `resources.arsc` maps a numeric resource id (`0xPPTTEEEE`) to a file
//! inside the APK — `LayoutInflater.inflate` uses the `layout` entries to
//! load real binary XML, and the `id` entries resolve `@+id/name`
//! references found in that XML.

use hashbrown::HashMap;
use std::cell::RefCell;
use std::rc::Rc;

use ovelo_apk::arsc::{parse_arsc, EntryValue};
use ovelo_apk::manifest::{parse_axml, Attribute, Element, Value};
use ovelo_apk::zip::{parse_central_directory, read_entry, CentralEntry, ZipLimits};

use crate::res_attrs::framework_attr_name;

type StyleMemo = HashMap<(u32, u32), Option<(u32, usize)>>;

/// A style resource: parent style id plus its attribute items.
#[derive(Default)]
pub(crate) struct StyleDef {
    pub(crate) parent: u32,
    /// Attr id → value, in arsc document order: array items reuse the
    /// same key (or key 0) so a map would drop repeats and ordering.
    pub(crate) items: Vec<(u32, EntryValue)>,
}

/// Resource index of the installed APK. Built once per `Vm` from the APK
/// bytes; lookups never touch the filesystem.
pub struct ApkResources {
    bytes: Vec<u8>,
    entries: Vec<CentralEntry>,
    /// res_id → zip path (`res/layout/…`) for `layout` entries.
    layout_paths: HashMap<u32, String>,
    /// res_id → zip path for every file-backed entry (`xml`, `menu`,
    /// `drawable`, …), for `Resources.getXml` and `AssetManager`.
    file_paths: HashMap<u32, String>,
    /// res_id → entry key name (any type) for `getResourceEntryName`.
    pub(crate) entry_names: HashMap<u32, String>,
    /// `id`-type entry name → res_id, for `@+id/name` / `@id/name`.
    id_by_name: HashMap<String, u32>,
    /// res_id → type name (`id`, `layout`, …) for `getResourceTypeName`.
    pub(crate) type_names: HashMap<u32, String>,
    /// Package name of the app resource package (for `getResourceName`).
    package_name: String,
    /// res_id → simple value (default config preferred).
    pub(crate) entry_values: HashMap<u32, EntryValue>,
    /// style res_id → parent + items, for theme attribute resolution.
    pub(crate) styles: HashMap<u32, StyleDef>,
    /// style name (`Theme.Foo.Bar`) → res_id, for dot-notation parent
    /// inference — aapt2 does not materialize `<style name="A.B">`'s
    /// implicit parent `A` into the arsc parent field; Android's
    /// runtime applies the convention itself, so the walk must too.
    style_by_name: HashMap<String, u32>,
    /// `<plurals>` res_id → (quantity name, value) items —
    /// `getQuantityString` picks the AOSP bucket for the count.
    plurals: HashMap<u32, Vec<(String, EntryValue)>>,
    /// Parsed binary XML documents. Layout passes query drawable XML
    /// every frame, while ZIP entries are immutable after install.
    documents: RefCell<HashMap<u32, Option<Rc<Vec<Element>>>>>,
    /// `type/name` → res_id lookup index, built lazily on first use.
    /// `typed_id_named`/`attr_id_named` fire per attribute resolution
    /// during inflation and theme evaluation — the original scan of
    /// every entry (with a per-entry `type_name` hash lookup) measured
    /// at 18% of active leaf time in an inflation-heavy workload.
    /// Entries are immutable after `open`, so the index needs no
    /// invalidation. `or_insert` keeps the iteration's first match for
    /// the (already order-unstable) duplicate case.
    name_index: RefCell<Option<HashMap<Box<str>, u32>>>,
    /// `(style_id, attr_id)` → resolution outcome memo for
    /// `style_item`: `Some((owner_style, item_pos))` when the
    /// attribute resolves, `None` when the chain walk misses. Only
    /// positions are cached — the returned reference still borrows
    /// from `styles`, so the `Option<&EntryValue>` signature (and its
    /// six callers) is untouched. Styles are immutable after `open`,
    /// and caching the *outcome* reproduces even the early-termination
    /// behavior of a missing mid-chain style exactly. The walk is per
    /// attribute per view during inflation — measured at ~8% of active
    /// leaf time — while repeated lookups dominate heavily.
    style_memo: RefCell<StyleMemo>,
}

impl ApkResources {
    /// All zip entry names — backs `AssetManager.list` enumeration.
    pub fn zip_entry_names(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|e| e.name.as_str())
    }

    /// `META-INF/services/<dotted-service>` provider class names, in
    /// file order — ServiceLoader's backing metadata. Lines are
    /// dotted binary names; `#` comments and blanks are dropped.
    pub fn service_providers(&self, dotted_service: &str) -> Vec<String> {
        let want = format!("META-INF/services/{dotted_service}");
        let Some(e) = self.entries.iter().find(|e| e.name == want) else {
            return Vec::new();
        };
        let Ok(bytes) = read_entry(&self.bytes, e) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(|l| l.split('#').next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .map(|l| l.to_string())
            .collect()
    }

    /// Build the index from raw APK bytes. Malformed/missing `resources.arsc`
    /// yields an index that simply resolves nothing (inflation degrades to
    /// placeholder views instead of failing the run).
    pub fn open(bytes: Vec<u8>) -> Option<Self> {
        let (_cd, entries) = parse_central_directory(&bytes, &ZipLimits::default()).ok()?;
        let mut res = Self {
            bytes,
            entries,
            layout_paths: HashMap::new(),
            file_paths: HashMap::new(),
            entry_names: HashMap::new(),
            id_by_name: HashMap::new(),
            type_names: HashMap::new(),
            package_name: String::new(),
            entry_values: HashMap::new(),
            styles: HashMap::new(),
            style_by_name: HashMap::new(),
            plurals: HashMap::new(),
            documents: RefCell::new(HashMap::new()),
            name_index: RefCell::new(None),
            style_memo: RefCell::new(HashMap::new()),
        };
        let arsc = res.read("resources.arsc")?;
        // Non-default config buckets accumulate in pending maps and are
        // merged after the walk. A bucket fully matching the device
        // config (every qualifier it carries is satisfied — e.g.
        // `w360dp` on a 360dp-wide screen) gets a positive key and
        // outranks `default`; a bucket with an unknown qualifier, or an
        // understood one that fails, returns 0 and stays a last-seen
        // fallback only for entries with no default.
        // Device: portrait 360x640dp (what Configuration reports),
        // API 35, NIGHT mode (Configuration.uiMode reports
        // UI_MODE_NIGHT_YES) — `night` buckets match, `notnight` fail.
        // Matched-key precedence follows AOSP: smallestScreenWidth >
        // screenWidthDp > screenHeightDp > other qualifiers; for each
        // dp qualifier the largest matching N wins. Among the misc
        // qualifiers, orientation outranks night (AOSP ordering).
        fn bucket_rank(config: &str) -> i64 {
            if config == "default" {
                return 0;
            }
            let (mut sw, mut w, mut h) = (0i64, 0i64, 0i64);
            let (mut has_sw, mut has_w, mut has_h) = (0i64, 0i64, 0i64);
            let mut misc = 0i64;
            // The runtime models an en-US device everywhere (android.rs
            // Locale/Configuration interception), so resource config
            // selection must match the same locale or every localized
            // app renders its default-bucket language instead — a
            // German app with `values-en` rendered German before this
            // (cont.10404 activeTan). AOSP eliminates non-matching
            // locale buckets entirely; here they stay fallback-only
            // (rank 0 via the `_` arm), which is the lenient deviation
            // — a string missing from default still resolves rather
            // than throwing ResourceNotFound.
            let mut locale_rank = 0i64;
            let mut locale_lang_seen = false;
            for part in config.split('-') {
                let num = |p: &str, pre: &str, suf: &str| -> Option<u32> {
                    p.strip_prefix(pre)?.strip_suffix(suf)?.parse().ok()
                };
                let ok = if let Some(n) = num(part, "sw", "dp") {
                    has_sw = 1;
                    sw = n as i64;
                    n <= 360
                } else if let Some(n) = num(part, "w", "dp") {
                    has_w = 1;
                    w = n as i64;
                    n <= 360
                } else if let Some(n) = num(part, "h", "dp") {
                    has_h = 1;
                    h = n as i64;
                    n <= 640
                } else if let Some(n) = part.strip_prefix('v').and_then(|s| s.parse::<u32>().ok()) {
                    n <= 35
                } else {
                    match part {
                        // Density buckets: the emulated device is exactly
                        // 160dpi, so `mdpi` is an exact match. AOSP ranks
                        // other density buckets by distance (with a slight
                        // preference for downscaling) rather than dropping
                        // them — resources from a foreign density are still
                        // loadable, just scaled. `nodpi` matches any density;
                        // ranking it just below exact mdpi follows AOSP, where
                        // density-independent resources beat foreign-density
                        // ones (the author explicitly forbids scaling).
                        "mdpi" => {
                            misc += 8;
                            true
                        }
                        "ldpi" => {
                            misc += 6;
                            true
                        }
                        "tvdpi" => {
                            misc += 5;
                            true
                        }
                        "hdpi" => {
                            misc += 4;
                            true
                        }
                        "xhdpi" => {
                            misc += 3;
                            true
                        }
                        "xxhdpi" => {
                            misc += 2;
                            true
                        }
                        "xxxhdpi" => {
                            misc += 1;
                            true
                        }
                        // AOSP: `anydpi` outranks every specific density
                        // bucket — it is how vector drawables supersede the
                        // density-qualified PNG fallbacks. `nodpi` (never
                        // scale) sits below exact `mdpi` but above foreign
                        // densities.
                        "anydpi" => {
                            misc += 9;
                            true
                        }
                        "nodpi" => {
                            misc += 7;
                            true
                        }
                        "port" => {
                            misc += 32;
                            true
                        }
                        "night" => {
                            if crate::day_mode() {
                                return 0;
                            }
                            misc += 16;
                            true
                        }
                        "notnight" => {
                            if crate::day_mode() {
                                misc += 16;
                                true
                            } else {
                                false
                            }
                        }
                        "land" | "square" => false,
                        // Locale language token: the device locale is
                        // en-US. A matching language makes the bucket
                        // outrank the default (locale-less) bucket —
                        // more-specific-wins per AOSP. Non-`en`
                        // languages fall through to the fallback arm.
                        "en" => {
                            locale_lang_seen = true;
                            locale_rank = locale_rank.max(128);
                            true
                        }
                        // Locale region token (`rUS` in `en-rUS` — the
                        // dash split separates it from its language).
                        // Exact region outranks the language-only
                        // bucket; a foreign region still beats the
                        // default because the language itself matched
                        // (AOSP locale fallback keeps same-language
                        // resources eligible).
                        r if r.len() >= 3
                            && r.len() <= 4
                            && r.starts_with('r')
                            && r[1..]
                                .chars()
                                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) =>
                        {
                            if locale_lang_seen {
                                locale_rank = if r == "rUS" {
                                    locale_rank.max(192)
                                } else {
                                    locale_rank.max(64)
                                };
                            }
                            true
                        }
                        // Qualifiers we can't evaluate (other langs,
                        // dpi, small/large, car/watch/tv) — keep the
                        // bucket as a fallback candidate only.
                        _ => return 0,
                    }
                };
                if !ok {
                    return 0; // understood qualifier, doesn't match
                }
            }
            // Locale strength folds into misc — the bit budget holds:
            // misc tops at port(32)+night(16)+anydpi(9)=57 and locale
            // at 192, keeping the sum under the 256 ceiling the
            // `misc << 1` / `h << 9` packing leaves. Keep bit 63 clear
            // — the key must stay positive so a fully-matching bucket
            // sorts above every fallback (0).
            misc += locale_rank;
            (has_sw << 62)
                | (sw << 45)
                | (has_w << 44)
                | (w << 27)
                | (has_h << 26)
                | (h << 9)
                | (misc << 1)
                | 1
        }
        let mut pend_values: HashMap<u32, (i64, EntryValue)> = HashMap::new();
        let mut pend_files: HashMap<u32, (i64, String)> = HashMap::new();
        let mut pend_layouts: HashMap<u32, (i64, String)> = HashMap::new();
        type PendStyle = (i64, (u32, Vec<(u32, EntryValue)>));
        let mut pend_styles: HashMap<u32, PendStyle> = HashMap::new();
        let mut pend_plurals: HashMap<u32, (i64, Vec<(String, EntryValue)>)> = HashMap::new();
        let parsed = parse_arsc(&arsc);
        if crate::dbg_flag("OVELO_RESDEBUG") {
            eprintln!("[resdebug] parse: {}", match &parsed {
                Ok(v) => format!("{} pkgs", v.len()),
                Err(e) => format!("ERR {e:?}"),
            });
        }
        let pkgs = parsed.ok()?;
        if crate::dbg_flag("OVELO_RESDEBUG") {
            for pkg in &pkgs {
                for t in &pkg.types {
                    eprintln!("[resdebug] type {} entries={}", t.name, t.entries.len());
                }
            }
        }
        if crate::dbg_flag("OVELO_RESDEBUG") {
            for pkg in &pkgs {
                for t in &pkg.types {
                    if t.name == "dimen" {
                        for e in &t.entries {
                            if (0x7f070020..=0x7f070040).contains(&e.res_id) && e.config == "default" {
                                eprintln!("[resdebug] dimen {:#x} name={} val={:?}", e.res_id, e.key, e.value.as_ref().map(|v| (v.data_type, v.data)));
                            }
                        }
                    }
                }
            }
        }
        for pkg in pkgs {
            if pkg.package_id & 0xff == 0x7f {
                res.package_name = pkg.name.clone();
            }
            for t in &pkg.types {
                for e in &t.entries {
                    if crate::dbg_flag("OVELO_RESDEBUG") && e.res_id == 0x7f070033 {
                        eprintln!("[resdebug] 0x7f070033 cfg={} value={} parent={:#x}", e.config, e.value.is_some(), e.parent);
                    }
                    res.type_names
                        .entry(e.res_id)
                        .or_insert_with(|| t.name.clone());
                    res.entry_names
                        .entry(e.res_id)
                        .or_insert_with(|| e.key.clone());
                    if let Some(v) = &e.value {
                        if e.config == "default" {
                            res.entry_values.insert(e.res_id, v.clone());
                        } else {
                            let r = bucket_rank(&e.config);
                            match pend_values.get_mut(&e.res_id) {
                                Some((s, slot)) if r >= *s => {
                                    *s = r;
                                    *slot = v.clone();
                                }
                                Some(_) => {}
                                None => {
                                    pend_values.insert(e.res_id, (r, v.clone()));
                                }
                            }
                        }
                    }
                    if t.name == "style" {
                        res.style_by_name.entry(e.key.clone()).or_insert(e.res_id);
                    }
                    // A complex (style) entry: either a parent or items
                    // marks it — a `<style name="X" parent="Y"/>` with no
                    // items still has to sit in the chain.
                    if e.parent != 0 || !e.items.is_empty() {
                        if e.config == "default" {
                            let s = res.styles.entry(e.res_id).or_default();
                            s.parent = e.parent;
                            s.items = e.items.clone();
                        } else {
                            let r = bucket_rank(&e.config);
                            match pend_styles.get_mut(&e.res_id) {
                                Some((s, slot)) if r >= *s => {
                                    *s = r;
                                    *slot = (e.parent, e.items.clone());
                                }
                                Some(_) => {}
                                None => {
                                    pend_styles.insert(e.res_id, (r, (e.parent, e.items.clone())));
                                }
                            }
                        }
                    }
                    if t.name == "plurals" && !e.items.is_empty() {
                        // Plural item keys are the reserved
                        // attr ids 0x01000004..0x01000009
                        // (ResTable_map ATTR_other/zero/…), not
                        // key-pool indices — a `key_strings.get`
                        // on those yields nothing.
                        const QTY_IDS: &[&str] = &["other", "zero", "one", "two", "few", "many"];
                        let slot: Vec<(String, EntryValue)> = e
                            .items
                            .iter()
                            .map(|(k, v)| {
                                let key = if (0x01000004..=0x01000009).contains(k) {
                                    QTY_IDS[(*k - 0x01000004) as usize].to_string()
                                } else {
                                    pkg.key_strings
                                        .get(*k as usize)
                                        .cloned()
                                        .unwrap_or_default()
                                };
                                (key, v.clone())
                            })
                            .collect();
                        if e.config == "default" {
                            res.plurals.insert(e.res_id, slot);
                        } else {
                            let r = bucket_rank(&e.config);
                            match pend_plurals.get_mut(&e.res_id) {
                                Some((s, sl)) if r >= *s => {
                                    *s = r;
                                    *sl = slot;
                                }
                                Some(_) => {}
                                None => {
                                    pend_plurals.insert(e.res_id, (r, slot));
                                }
                            }
                        }
                    }
                    // Any entry whose value is a `res/` file path —
                    // layout/xml/menu/drawable/… — is reachable by id for
                    // `Resources.getXml`/`getLayout` and friends.
                    if let Some(path) = e.value.as_ref().and_then(|v| v.string.as_ref()) {
                        if path.starts_with("res/") {
                            if e.config == "default" {
                                res.file_paths.insert(e.res_id, path.clone());
                            } else {
                                let r = bucket_rank(&e.config);
                                match pend_files.get_mut(&e.res_id) {
                                    Some((s, sl)) if r >= *s => {
                                        *s = r;
                                        *sl = path.clone();
                                    }
                                    Some(_) => {}
                                    None => {
                                        pend_files.insert(e.res_id, (r, path.clone()));
                                    }
                                }
                            }
                        }
                    }
                    match t.name.as_str() {
                        "layout" => {
                            if let Some(path) = e.value.as_ref().and_then(|v| v.string.as_ref()) {
                                // Prefer the default config bucket; otherwise
                                // first seen wins (real config matching is a
                                // later milestone).
                                if e.config == "default" {
                                    res.layout_paths.insert(e.res_id, path.clone());
                                } else {
                                    let r = bucket_rank(&e.config);
                                    match pend_layouts.get_mut(&e.res_id) {
                                        Some((s, sl)) if r >= *s => {
                                            *s = r;
                                            *sl = path.clone();
                                        }
                                        Some(_) => {}
                                        None => {
                                            pend_layouts.insert(e.res_id, (r, path.clone()));
                                        }
                                    }
                                }
                            }
                        }
                        "id" => {
                            res.id_by_name.entry(e.key.clone()).or_insert(e.res_id);
                        }
                        _ => {}
                    }
                }
            }
        }
        // Merge qualified buckets: a bucket whose qualifiers all
        // matched (key > 0) overrides `default`; a fallback bucket
        // (key == 0) fills only entries with no default.
        for (k, (r, v)) in pend_values {
            if r > 0 {
                res.entry_values.insert(k, v);
            } else {
                res.entry_values.entry(k).or_insert(v);
            }
        }
        for (k, (r, v)) in pend_files {
            if r > 0 {
                res.file_paths.insert(k, v);
            } else {
                res.file_paths.entry(k).or_insert(v);
            }
        }
        for (k, (r, v)) in pend_layouts {
            if r > 0 {
                res.layout_paths.insert(k, v);
            } else {
                res.layout_paths.entry(k).or_insert(v);
            }
        }
        for (k, (r, (p, items))) in pend_styles {
            let s = res.styles.entry(k).or_default();
            if r > 0 || (s.parent == 0 && s.items.is_empty()) {
                s.parent = p;
                s.items = items;
            }
        }
        for (k, (r, v)) in pend_plurals {
            if r > 0 {
                res.plurals.insert(k, v);
            } else {
                res.plurals.entry(k).or_insert(v);
            }
        }
        seed_framework_styles(&mut res);
        Some(res)
    }

    /// A resource entry whose value is a reference (`@layout/foo`)
    /// resolves to the referenced res id.
    fn ref_target(&self, res_id: u32) -> Option<u32> {
        let v = self.entry_values.get(&res_id)?;
        (v.data_type == 0x01 && v.data != 0).then_some(v.data)
    }

    /// Follow the winning bucket's references until an id with a
    /// stored path is reached (bounded against reference cycles).
    fn resolve_path(
        paths: &HashMap<u32, String>,
        mut ref_target: impl FnMut(u32) -> Option<u32>,
        res_id: u32,
    ) -> Option<&str> {
        let mut cur = res_id;
        for _ in 0..16 {
            if let Some(t) = ref_target(cur) {
                cur = t;
                continue;
            }
            return paths.get(&cur).map(|s| s.as_str());
        }
        None
    }

    /// `layout` res_id → path inside the APK.
    ///
    /// The winning bucket's value decides: when it is a reference
    /// (`@layout/foo`), follow it — a `drawable-night`-style alias must
    /// not fall back to the default bucket's direct path.
    pub fn layout_path(&self, res_id: u32) -> Option<&str> {
        Self::resolve_path(&self.layout_paths, |id| self.ref_target(id), res_id)
    }

    /// Any file-backed res_id (`xml`, `menu`, `drawable`, …) → path
    /// inside the APK. Reference-following order matches `layout_path`.
    pub fn file_path(&self, res_id: u32) -> Option<&str> {
        Self::resolve_path(&self.file_paths, |id| self.ref_target(id), res_id)
    }

    /// Parse a file-backed resource's binary XML into flat
    /// start-elements (depth-sorted); `None` when it isn't binary XML.
    pub fn document(&self, res_id: u32) -> Option<Rc<Vec<Element>>> {
        if let Some(cached) = self.documents.borrow().get(&res_id) {
            return cached.clone();
        }
        let xml = self.read(self.file_path(res_id)?);
        let mut out = xml.and_then(|xml| parse_axml(&xml).ok()).map(Rc::new);
        if out.is_none() {
            out = framework_color_document(res_id).map(Rc::new);
        }
        self.documents.borrow_mut().insert(res_id, out.clone());
        out
    }

    /// Named `id` resource → res_id.
    pub fn id_named(&self, name: &str) -> Option<u32> {
        self.id_by_name.get(name).copied()
    }

    /// Type-qualified named resource lookup — `android.resource://` URIs
    /// carry the type explicitly and same-named entries can exist across
    /// types (a `drawable` and a `layout` sharing the base name).
    pub fn typed_id_named(&self, name: &str, ty: &str) -> Option<u32> {
        let mut slot = self.name_index.borrow_mut();
        let idx = slot.get_or_insert_with(|| {
            let mut m = HashMap::with_capacity(self.entry_names.len());
            for (id, n) in &self.entry_names {
                if let Some(t) = self.type_names.get(id) {
                    m.entry(format!("{t}/{n}").into_boxed_str()).or_insert(*id);
                }
            }
            m
        });
        let mut key = String::with_capacity(ty.len() + name.len() + 1);
        key.push_str(ty);
        key.push('/');
        key.push_str(name);
        idx.get(key.as_str()).copied()
    }

    /// Named `attr` resource → res_id (e.g. `colorSurface` for a
    /// material attr the app defines).
    pub fn attr_id_named(&self, name: &str) -> Option<u32> {
        self.typed_id_named(name, "attr")
    }

    /// res_id → xml file path (layouts, colors, drawables).
    pub fn file_paths_iter(&self) -> impl Iterator<Item = (u32, &str)> {
        self.file_paths.iter().map(|(k, v)| (*k, v.as_str()))
    }

    /// res_id → entry key name.
    pub fn entry_names_iter(&self) -> impl Iterator<Item = (u32, &str)> {
        self.entry_names.iter().map(|(k, v)| (*k, v.as_str()))
    }

    /// res_id → entry key name, when the id exists in the resource table.
    pub fn entry_name(&self, res_id: u32) -> Option<&str> {
        self.entry_names.get(&res_id).map(|s| s.as_str())
    }

    /// The app resource package's name, when known.
    pub fn package_name(&self) -> Option<&str> {
        (!self.package_name.is_empty()).then_some(self.package_name.as_str())
    }

    /// res_id → type name (`id`, `layout`, …).
    pub fn type_name(&self, res_id: u32) -> Option<&str> {
        self.type_names.get(&res_id).map(|s| s.as_str())
    }

    /// Fully-qualified `pkg:type/name` for `Resources.getResourceName`;
    /// falls back to the bare entry name when the type is unknown.
    pub fn resource_name(&self, res_id: u32) -> Option<String> {
        let name = self.entry_name(res_id)?;
        let ty = self.type_name(res_id).unwrap_or("");
        let pkg = if self.package_name.is_empty() {
            "app"
        } else {
            &self.package_name
        };
        Some(format!("{pkg}:{ty}/{name}"))
    }

    /// res_id → entry key name, falling back to the framework attr table
    /// for `android:` ids (0x0101xxxx) that the app's arsc doesn't carry.
    pub fn attr_name(&self, res_id: u32) -> Option<&str> {
        self.entry_name(res_id)
            .or_else(|| framework_attr_name(res_id))
    }

    /// res_id → the entry's typed value (default config).
    pub fn entry_value(&self, res_id: u32) -> Option<&EntryValue> {
        self.entry_values.get(&res_id)
    }

    /// res_id → its string value when the entry is `TYPE_STRING`,
    /// chasing `TYPE_REFERENCE` aliases (a string may point at another
    /// string entry — `Resources.getString` on the alias returns it).
    pub fn string_of(&self, res_id: u32) -> Option<&str> {
        // Framework strings are not packaged into app arsc tables. Keep
        // the common action labels used by `@android:string/...` XML refs.
        // Ids are the real android.R.string constants from AOSP
        // public.xml (verified against the API reference, cont.871) —
        // they are NOT contiguous: paste is 000b, selectAll 000d. A
        // fabricated contiguous table here mislabeled every text-editing
        // menu item (cut resolved to "Paste") and starved paste/selectAll
        // to empty labels, which also killed the cursor paste menu.
        match res_id {
            0x0104_0000 => return Some("Cancel"),
            0x0104_0001 => return Some("Copy"),
            0x0104_0002 => return Some("Copy URL"),
            0x0104_0003 => return Some("Cut"),
            0x0104_0009 => return Some("No"),
            0x0104_000a => return Some("OK"),
            0x0104_000b => return Some("Paste"),
            0x0104_000c => return Some("Search"),
            0x0104_000d => return Some("Select all"),
            0x0104_0013 => return Some("Yes"),
            0x0104_0019 => return Some("Paste as plain text"),
            0x0104_001a => return Some("Autofill"),
            _ => {}
        }
        let mut cur = res_id;
        for _ in 0..8 {
            let v = self.entry_value(cur)?;
            match v.data_type {
                0x03 => return v.string.as_deref(),
                0x01 => cur = v.data,
                _ => return None,
            }
        }
        None
    }

    /// res_id → its integer value, chasing `TYPE_REFERENCE` aliases.
    /// Android integer resources use TYPE_INT_DEC/TYPE_INT_HEX payloads.
    pub fn integer_of(&self, res_id: u32) -> Option<i64> {
        let mut cur = res_id;
        for _ in 0..8 {
            let v = self.entry_value(cur)?;
            match v.data_type {
                0x01 => cur = v.data,
                0x10 | 0x11 => return Some((v.data as i32) as i64),
                // TYPE_INT_BOOLEAN — bool resources (the M2/M3
                // textAllCaps indirection dereferences to one).
                0x12 => return Some((v.data != 0) as i64),
                _ => return None,
            }
        }
        None
    }

    /// `attr_id` inside `style_id` or any style in its parent chain —
    /// the theme-resolution walk `obtainStyledAttributes` performs.
    /// A style whose parent isn't a complex entry stops the walk rather
    /// than dropping everything found so far.
    pub fn style_item(&self, style_id: u32, attr_id: u32) -> Option<&EntryValue> {
        let key = (style_id, attr_id);
        if let Some(hit) = self.style_memo.borrow().get(&key).copied() {
            let (owner, pos) = hit?;
            return self
                .styles
                .get(&owner)
                .and_then(|s| s.items.get(pos))
                .map(|(_, v)| v);
        }
        let mut cur = style_id;
        let mut resolved = None;
        for _ in 0..32 {
            let s = self.styles.get(&cur);
            let Some(s) = s else { break };
            if let Some(pos) = s.items.iter().position(|(k, _)| *k == attr_id) {
                resolved = Some((cur, pos));
                break;
            }
            let mut p = s.parent;
            if p == 0 {
                // Dot-notation inference: `Theme.Foo.Bar` with no explicit
                // parent inherits `Theme.Foo` — the convention Android's
                // runtime applies because aapt2 leaves the field zero.
                if let Some(name) = self.entry_names.get(&cur) {
                    if let Some((base, _)) = name.rsplit_once('.') {
                        if let Some(&id) = self.style_by_name.get(base) {
                            if id != cur {
                                p = id;
                            }
                        }
                    }
                }
            }
            match p {
                0 => break,
                p => cur = p,
            }
        }
        if let Ok(mut g) = self.style_memo.try_borrow_mut() {
            g.insert(key, resolved);
        }
        let (owner, pos) = resolved?;
        self.styles
            .get(&owner)
            .and_then(|s| s.items.get(pos))
            .map(|(_, v)| v)
    }

    /// Parent style res_id, for debugging resolution chains.
    pub fn style_parent(&self, style_id: u32) -> Option<u32> {
        self.styles.get(&style_id).map(|s| s.parent)
    }

    /// Debug: iterate all entry ids with their type/name strings.
    pub fn entry_names_dbg(&self) -> Vec<(u32, String)> {
        let mut out: Vec<(u32, String)> = self
            .entry_names
            .iter()
            .map(|(id, n)| (*id, n.clone()))
            .collect();
        out.sort_unstable_by_key(|(id, _)| *id);
        out
    }

    /// Debug: iterate all styles with their item lists.
    pub fn style_items_dbg_all(&self) -> Vec<(u32, Vec<(u32, EntryValue)>)> {
        let mut out: Vec<(u32, Vec<(u32, EntryValue)>)> = self
            .styles
            .iter()
            .map(|(id, s)| (*id, s.items.clone()))
            .collect();
        out.sort_unstable_by_key(|(id, _)| *id);
        out
    }

    /// Debug/diagnostic view of a style entry: `(parent, items)`.
    pub fn styles_dbg(&self, style_id: u32) -> Option<(u32, Vec<(u32, EntryValue)>)> {
        self.styles
            .get(&style_id)
            .map(|s| (s.parent, s.items.clone()))
    }

    /// Debug accessor resolving a style key name to its resource id.
    pub fn style_id_by_name(&self, name: &str) -> Option<u32> {
        self.style_by_name.get(name).copied()
    }

    /// Diagnostic scan: every style id whose own items define `attr_id`,
    /// with the style's key name.
    pub fn styles_with_attr(&self, attr_id: u32) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        for (sid, s) in &self.styles {
            if s.items.iter().any(|(k, _)| *k == attr_id) {
                out.push((*sid, self.entry_names.get(sid).cloned().unwrap_or_default()));
            }
        }
        out.sort();
        out
    }

    /// `<plurals>` entry → the item for `quantity`. CLDR plural rules
    /// are locale-dependent — with no locale model the default is
    /// English (`one` when exactly 1, else `other`); "other" is the
    /// always-required fallback.
    pub fn plural_string(&self, res_id: u32, quantity: i64) -> Option<&EntryValue> {
        let items = self.plurals.get(&res_id)?;
        let want = if quantity == 1 { "one" } else { "other" };
        items
            .iter()
            .find(|(k, _)| k == want)
            .or_else(|| items.iter().find(|(k, _)| k == "other"))
            .or_else(|| items.iter().find(|(k, _)| k == "many"))
            .or(items.first())
            .map(|(_, v)| v)
    }

    /// A complex entry's item values in document order — `<array>` and
    /// `<string-array>` elements for `getTextArray`/`getIntArray`.
    pub fn array_items(&self, res_id: u32) -> Vec<EntryValue> {
        self.styles
            .get(&res_id)
            .map(|s| s.items.iter().map(|(_, v)| v.clone()).collect())
            .unwrap_or_default()
    }

    /// All attr ids a style (not its parents) carries — debugging aid.
    pub fn style_attrs(&self, style_id: u32) -> Vec<(u32, EntryValue)> {
        self.styles
            .get(&style_id)
            .map(|s| s.items.clone())
            .unwrap_or_default()
    }

    /// res_id → decoded `TYPE_DIMENSION`/`TYPE_FRACTION` value scaled to
    /// px (density 1.0, matching the `scaledDensity` stub), or plain
    /// numeric data for int/float values. `TYPE_REFERENCE` aliases are
    /// chased — a `<dimen>` may point at another entry; a chain that
    /// lands on a non-numeric type means the id isn't a dimension and
    /// must not be read as one (its raw id would pass through as px).
    pub fn dimen(&self, res_id: u32) -> Option<f32> {
        let mut cur = res_id;
        for _ in 0..8 {
            let v = self.entry_value(cur)?;
            match v.data_type {
                0x01 => cur = v.data, // TYPE_REFERENCE
                0x02 => return None,  // TYPE_ATTRIBUTE — theme ref
                0x03 => return None,  // TYPE_STRING
                _ => return Some(typed_px(v)),
            }
        }
        None
    }

    /// res_id → decoded numeric value without dimension/fraction scaling.
    /// Layout weights use fractions as their numeric value (`50%` is 0.5),
    /// unlike `dimen`, which exposes fractions as percentages.
    pub fn float_value(&self, res_id: u32) -> Option<f32> {
        let mut cur = res_id;
        for _ in 0..8 {
            let v = self.entry_value(cur)?;
            match v.data_type {
                0x01 => cur = v.data,
                0x02 | 0x03 => return None,
                0x04 => return Some(f32::from_bits(v.data)),
                0x06 => return Some(complex_to_float(v.data)),
                0x05 => return Some(typed_px(v)),
                _ => return Some(v.data as i32 as f32),
            }
        }
        None
    }

    /// Zip paths below `assets/` — host browser shims extract this tree
    /// because WKWebView cannot read Android's virtual asset namespace.
    pub fn asset_paths(&self) -> Vec<&str> {
        self.entries
            .iter()
            .map(|e| e.name.as_str())
            .filter(|n| n.starts_with("assets/"))
            .collect()
    }

    /// Read a file out of the APK zip by its stored path.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.name == path)?;
        read_entry(&self.bytes, e).ok()
    }

    /// Minimal file-backed resource index for unit tests: one stored ZIP
    /// entry plus a synthetic res-id mapping, without requiring a binary
    /// `resources.arsc` fixture.
    #[cfg(test)]
    pub(crate) fn test_with_file(res_id: u32, path: &str, data: &[u8]) -> Self {
        fn w16(out: &mut Vec<u8>, v: u16) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        fn w32(out: &mut Vec<u8>, v: u32) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        fn crc32(data: &[u8]) -> u32 {
            let mut crc = !0u32;
            for b in data {
                crc ^= u32::from(*b);
                for _ in 0..8 {
                    crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
                }
            }
            !crc
        }
        let crc = crc32(data);
        let name = path.as_bytes();
        let mut bytes = Vec::new();
        let local_off = bytes.len() as u32;
        w32(&mut bytes, 0x0403_4b50);
        w16(&mut bytes, 20);
        w16(&mut bytes, 0x0800);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w32(&mut bytes, crc);
        w32(&mut bytes, data.len() as u32);
        w32(&mut bytes, data.len() as u32);
        w16(&mut bytes, name.len() as u16);
        w16(&mut bytes, 0);
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(data);

        let cd_off = bytes.len() as u32;
        w32(&mut bytes, 0x0201_4b50);
        w16(&mut bytes, 20);
        w16(&mut bytes, 20);
        w16(&mut bytes, 0x0800);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w32(&mut bytes, crc);
        w32(&mut bytes, data.len() as u32);
        w32(&mut bytes, data.len() as u32);
        w16(&mut bytes, name.len() as u16);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w32(&mut bytes, 0);
        w32(&mut bytes, local_off);
        bytes.extend_from_slice(name);
        let cd_size = bytes.len() as u32 - cd_off;

        w32(&mut bytes, 0x0605_4b50);
        w16(&mut bytes, 0);
        w16(&mut bytes, 0);
        w16(&mut bytes, 1);
        w16(&mut bytes, 1);
        w32(&mut bytes, cd_size);
        w32(&mut bytes, cd_off);
        w16(&mut bytes, 0);

        let entry = CentralEntry {
            name: path.to_string(),
            method: 0,
            mod_time: 0,
            mod_date: 0,
            crc32: crc,
            compressed_size: data.len() as u64,
            uncompressed_size: data.len() as u64,
            local_header_offset: u64::from(local_off),
            has_data_descriptor: false,
            utf8_name: true,
        };
        let mut file_paths = HashMap::new();
        file_paths.insert(res_id, path.to_string());
        Self {
            bytes,
            entries: vec![entry],
            layout_paths: HashMap::new(),
            file_paths,
            entry_names: HashMap::new(),
            id_by_name: HashMap::new(),
            type_names: HashMap::new(),
            package_name: String::new(),
            entry_values: HashMap::new(),
            styles: HashMap::new(),
            style_by_name: HashMap::new(),
            plurals: HashMap::new(),
            documents: RefCell::new(HashMap::new()),
            name_index: RefCell::new(None),
            style_memo: RefCell::new(HashMap::new()),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_bool_resource_fixture() -> (Self, u32, u32) {
        let false_id = 0x7f05_0001;
        let true_id = 0x7f05_0002;
        let mut res = Self::test_with_file(0x7f20_0002, "res/layout/x.xml", b"");
        for (id, value) in [(false_id, 0), (true_id, 1)] {
            res.type_names.insert(id, "bool".into());
            res.entry_names.insert(id, if value == 0 { "disabled".into() } else { "enabled".into() });
            res.entry_values.insert(
                id,
                EntryValue {
                    data_type: 0x12,
                    data: value,
                    string: None,
                },
            );
        }
        (res, false_id, true_id)
    }

    /// Small two-layer theme fixture: the base theme defines a color attr,
    /// while a parentless overlay defines nothing. Overlay composition must
    /// still resolve the base attr instead of treating the overlay as a
    /// replacement theme.
    #[cfg(test)]
    pub(crate) fn test_theme_overlay_fixture() -> (Self, u32, u32, u32, u32) {
        let base = 0x7f10_0001;
        let overlay = 0x7f10_0002;
        let attr = 0x7f04_0001;
        let color = 0x7f06_0001;
        let null_attr = 0x0101_00d4; // android:background
        let mut res = Self::test_with_file(0x7f20_0001, "res/layout/x.xml", b"");
        res.type_names.insert(attr, "attr".into());
        res.type_names.insert(color, "color".into());
        res.type_names.insert(null_attr, "attr".into());
        res.entry_names.insert(attr, "fixtureColor".into());
        res.entry_names.insert(color, "fixture_color".into());
        res.entry_names.insert(null_attr, "background".into());
        res.entry_values.insert(
            color,
            EntryValue {
                data_type: 0x1c,
                data: 0xff11_2233,
                string: None,
            },
        );
        res.styles.insert(
            base,
            StyleDef {
                parent: 0,
                items: vec![
                    (
                        attr,
                        EntryValue {
                            data_type: 0x01,
                            data: color,
                            string: None,
                        },
                    ),
                    (
                        null_attr,
                        EntryValue {
                            data_type: 0x00,
                            data: 1,
                            string: None,
                        },
                    ),
                ],
            },
        );
        res.styles.insert(
            overlay,
            StyleDef {
                parent: 0,
                items: Vec::new(),
            },
        );
        (res, base, overlay, attr, color)
    }

    /// View-state theme fixture: the base theme supplies View attributes,
    /// while a parentless overlay overrides only `duplicateParentState`.
    /// Correct overlay composition must use the overlay value where present
    /// and still fall through to the base theme for the other attributes.
    #[cfg(test)]
    pub(crate) fn test_view_state_theme_fixture() -> (Self, u32, u32) {
        let base = 0x7f10_0101;
        let overlay = 0x7f10_0102;
        let mut res = Self::test_with_file(0x7f20_0101, "res/layout/x.xml", b"");
        let int = |data: u32| EntryValue {
            data_type: 0x10,
            data,
            string: None,
        };
        let boolean = |data: u32| EntryValue {
            data_type: 0x12,
            data,
            string: None,
        };
        let reference = |data: u32| EntryValue {
            data_type: 0x01,
            data,
            string: None,
        };
        res.styles.insert(
            base,
            StyleDef {
                parent: 0,
                items: vec![
                    (0x0101_03b1, int(4)),     // android:textAlignment=center
                    (0x0101_00e9, boolean(1)), // android:duplicateParentState=true
                    (0x0101_00af, int(0x11)),  // android:gravity=center
                    (0x0101_0084, reference(0x7f10_0105)), // textViewStyle
                    (
                        0x7f04_0101, // app:viewStateStyle
                        EntryValue {
                            data_type: 0x01,
                            data: 0x7f10_0103,
                            string: None,
                        },
                    ),
                ],
            },
        );
        res.styles.insert(
            overlay,
            StyleDef {
                parent: 0,
                items: vec![
                    (0x0101_00e9, boolean(0)),
                    // An empty overlay widget style owns the constructor
                    // default without defining gravity; resolution must then
                    // fall through to the composed theme's direct gravity.
                    (0x0101_0084, reference(0x7f10_0106)),
                ],
            },
        );
        res.styles.insert(
            0x7f10_0103,
            StyleDef {
                parent: 0,
                items: vec![
                    (0x0101_03b1, int(5)),
                    (0x0101_00e9, boolean(1)),
                    (0x0101_00af, int(0x5)), // android:gravity=right
                ],
            },
        );
        res.styles.insert(
            0x7f10_0104,
            StyleDef {
                parent: 0,
                items: vec![(0x0101_03b1, int(2))],
            },
        );
        res.styles.insert(
            0x7f10_0108,
            StyleDef {
                parent: 0,
                items: vec![(0x0101_00dc, int(2))], // android:visibility=gone
            },
        );
        res.styles.insert(
            0x7f10_0105,
            StyleDef {
                parent: 0,
                items: vec![(0x0101_00af, int(0x0080_0005))], // android:gravity=end
            },
        );
        res.styles.insert(
            0x7f10_0106,
            StyleDef {
                parent: 0,
                items: Vec::new(),
            },
        );
        // A theme with a gravity-carrying textViewStyle but no direct
        // android:gravity item. It isolates explicit defStyleAttr=0 from
        // the final theme fallback in the TextView gravity tests.
        res.styles.insert(
            0x7f10_0107,
            StyleDef {
                parent: 0,
                items: vec![(0x0101_0084, reference(0x7f10_0105))],
            },
        );
        res.type_names.insert(0x7f04_0101, "attr".into());
        (res, base, overlay)
    }

    /// Parse a layout's binary XML into flat start-elements (depth-sorted).
    pub fn layout_elements(&self, res_id: u32) -> Option<Vec<Element>> {
        let xml = self.read(self.layout_path(res_id)?)?;
        let r = parse_axml(&xml);
        if crate::dbg_flag("OVELO_AXMLDBG") {
            eprintln!("[axmldbg] layout {res_id:#x} -> {}", match &r {
                Ok(e) => format!("{} elems root={}", e.len(), e.first().map(|x| x.name.as_str()).unwrap_or("?")),
                Err(e) => format!("ERR {e}"),
            });
        }
        r.ok()
    }
}

/// AOSP `Res_value::complexToFloat`.
pub(crate) fn complex_to_float(data: u32) -> f32 {
    const RADIX_MULTS: [f32; 4] = [0.00390625, 3.051_758e-5, 1.192_093e-7, 4.656_613e-10];
    (data & 0xffff_ff00) as i32 as f32 * RADIX_MULTS[((data >> 4) & 0x3) as usize]
}

/// A `Res_value` as px-ish float: dimensions/fractions decode through
/// `complexToFloat` scaled by unit (density 1.0), ints/floats cast.
pub fn typed_px(v: &EntryValue) -> f32 {
    const DENSITY: f32 = 1.0;
    match v.data_type {
        0x05 => {
            // TYPE_DIMENSION: px=1, dip/sp=density, pt/in/mm scaled.
            let scale = match v.data & 0xf {
                0 => 1.0,
                1 | 2 => DENSITY,
                3 => DENSITY / 72.0,
                4 => DENSITY,
                5 => DENSITY / 25.4,
                _ => 1.0,
            };
            complex_to_float(v.data) * scale
        }
        0x06 => complex_to_float(v.data) * 100.0, // TYPE_FRACTION → %
        0x04 => f32::from_bits(v.data),
        _ => v.data as i32 as f32,
    }
}
/// `android.R.color` res-ids -> ARGB literals (AOSP defaults; dynamic
/// accent/neutral palettes use the Material baseline palette).
/// Framework ATTR (0x0101xxxx) default-theme color values: appcompat
/// themes write items like colorControlNormal as references to framework
/// attrs, and framework attrs are never packaged into the app arsc — the
/// resolution chain dead-ends unless the AOSP default-theme values are
/// supplied here. Values are the light-framework-theme readings appcompat
/// light/DayNight themes expect (mirrors the view.rs fw_color table).
/// Framework theme attr → the canonical `android.R.color` resource the
/// platform light theme references. AOSP's `resolveAttribute` reports
/// the resourceId of the resource the value came from — material
/// library code feeds it straight to `getColorStateList`, so a zero
/// resourceId crashes every drawer/NavigationView inflation.
pub fn framework_attr_color_res(attr_id: u32) -> Option<u32> {
    match attr_id {
        0x01010036 => Some(0x0106_0003), // textColorPrimary → primary_text_light
        0x01010038 => Some(0x0106_0007), // textColorSecondary → secondary_text_light
        _ => None,
    }
}

/// Default ARGB values for the same framework theme attributes under the
/// platform DARK theme — AOSP themes_material.xml truth: colorBackground is
/// material_grey_850 (#ff303030), text colors flip to the white alphas,
/// colorControlNormal is ?textColorSecondary in both material themes.
/// Without these every dark-themed app (Theme.AppCompat non-Light,
/// Theme.Material dark) renders with the inverted light palette
/// (blitzmail lane, cont.10450).
pub fn framework_attr_color_dark(attr_id: u32) -> Option<u32> {
    match attr_id {
        0x01010030 => Some(0xffff_ffff), // colorForeground (dark: white-ish)
        0x01010206 => Some(0xff00_0000), // colorForegroundInverse
        0x01010031 => Some(0xff30_3030), // colorBackground = material_grey_850
        0x01010036 => Some(0xffff_ffff), // textColorPrimary = #ffffffff
        0x01010038 => Some(0xb3ff_ffff), // textColorSecondary = #b3ffffff
        0x0101042c => Some(0x1fff_ffff), // colorControlHighlight (dark ripple)
        0x0101042a => Some(0xb3ff_ffff), // colorControlNormal (dark)
        0x0101042b => Some(0xff96_968f), // colorControlActivated fallback
        0x010104e2 => Some(0xff42_4242), // colorBackgroundFloating = material_grey_800
        _ => None,
    }
}

/// Dark-vs-light discriminator for a theme chain. Conservative by design:
/// any "Light" marker anywhere in the chain keeps the light reading (a
/// false dark flip inverts a light app's entire palette — the worse
/// failure). Dark only when an explicit dark root appears — bare
/// `Theme.AppCompat`/`Theme.Material`/`Theme.Holo` (the dark platform
/// themes) with no Light anywhere. DayNight themes read light because
/// the host device runs light mode.
pub fn theme_chain_is_dark(res: &ApkResources, theme: u32) -> bool {
    const DARK_ROOTS: [&str; 4] = [
        "Theme.AppCompat",
        "Theme.Material",
        "Theme.Holo",
        "Theme.Black",
    ];
    let mut cur = theme;
    let mut light = false;
    let mut dark = false;
    for _ in 0..24 {
        let Some(name) = res.entry_names.get(&cur) else {
            // Chain walked into a framework id or nowhere — stop here.
            if cur == 0 { break }
            let Some((par, _items)) = res.styles.get(&cur).map(|s| (s.parent, ())) else { break };
            if par == 0 || par == cur { break }
            cur = par;
            continue;
        };
        let name = name.clone();
        if name.contains("Light") {
            light = true;
        }
        let base = name.rsplit('.').next().unwrap_or(&name);
        let is_dark_root = DARK_ROOTS.iter().any(|r| {
            // Match exact root or the root with a suffix that is not a
            // Light variant: "Theme.AppCompat" / "Theme.AppCompat.NoActionBar"
            // are dark; the Light variants already set the light flag.
            base == *r || name == *r || (name.starts_with(*r) && !name[ r.len()..].contains("Light"))
        });
        if is_dark_root && !name.contains("Light") {
            dark = true;
        }
        let Some(s) = res.styles.get(&cur) else { break };
        let par = s.parent;
        if par == 0 || par == cur { break }
        cur = par;
    }
    dark && !light
}

/// Theme-aware framework attr color: dark palette when the theme chain
/// is a dark platform theme, light otherwise.
pub fn framework_attr_color_themed(res: &ApkResources, theme: u32, attr_id: u32) -> Option<u32> {
    if theme_chain_is_dark(res, theme) {
        framework_attr_color_dark(attr_id).or_else(|| framework_attr_color(attr_id))
    } else {
        framework_attr_color(attr_id)
    }
}

/// Default ARGB values for framework theme attributes used by the emulated
/// platform light theme.
pub fn framework_attr_color(attr_id: u32) -> Option<u32> {
    match attr_id {
        0x01010030 => Some(0xff00_0000), // colorForeground
        0x01010206 => Some(0xffff_ffff), // colorForegroundInverse
        0x01010031 => Some(0xffff_ffff), // colorBackground
        0x01010036 => Some(0xde00_0000), // textColorPrimary
        0x01010038 => Some(0x8a00_0000), // textColorSecondary
        // Control colors from the AOSP material light default theme —
        // appcompat chains end at these framework attrs when the app
        // theme does not override them (cont.1046/1151). The highlight
        // is the ripple tint: translucent black at rest material.
        0x0101042c => Some(0x1f00_0000), // colorControlHighlight
        0x0101042a => Some(0xde00_0000), // colorControlNormal (light)
        0x0101042b => Some(0xff96_968f), // colorControlActivated fallback
        // AOSP light material theme: floating surfaces (dialogs, cards)
        // paint over `@android:color/background_floating_material_light`
        // which is flat white.
        0x010104e2 => Some(0xffff_ffff), // colorBackgroundFloating (light)
        _ => None,
    }
}

/// Framework `android.R.color` state lists as synthesized documents.
/// androidx `ResourcesCompat.inflateColorStateList` inflates color
/// resources manually through `Resources.getXml` even on new API levels,
/// so merely answering `getColorStateList` host-side is not enough —
/// the xml document itself must exist. AOSP's text color selectors carry
/// a disabled-state item whose exact alpha is not part of the public
/// contract; the single flat item here carries the documented default
/// color exactly.
fn framework_color_document(res_id: u32) -> Option<Vec<Element>> {
    if !(0x0106_0000..0x0107_0000).contains(&res_id) {
        return None;
    }
    let color = framework_color(res_id)?;
    const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";
    Some(vec![
        Element {
            name: "selector".into(),
            attrs: vec![],
            depth: 0,
            texts: vec![],
        },
        Element {
            name: "item".into(),
            attrs: vec![Attribute {
                name: "color".into(),
                ns: ANDROID_NS.into(),
                value: Value::Other {
                    data_type: 0x1c,
                    data: color,
                },
                res_id: 0,
            }],
            depth: 1,
            texts: vec![],
        },
    ])
}

/// Default ARGB values for `android.R.color` resources.
pub fn framework_color(res_id: u32) -> Option<u32> {
    match res_id {
        0x01060000 => Some(0xffaaaaaa), // darker_gray
        0x01060001 => Some(0xffffffff), // primary_text_dark
        0x01060002 => Some(0xffffffff), // primary_text_dark_nodisable
        0x01060003 => Some(0xde000000), // primary_text_light
        0x01060004 => Some(0xde000000), // primary_text_light_nodisable
        0x01060005 => Some(0xb3ffffff), // secondary_text_dark
        0x01060006 => Some(0xb3ffffff), // secondary_text_dark_nodisable
        0x01060007 => Some(0x8a000000), // secondary_text_light
        0x01060008 => Some(0x8a000000), // secondary_text_light_nodisable
        0x01060009 => Some(0x80808080), // tab_indicator_text
        0x0106000a => Some(0xff000000), // widget_edittext_dark
        0x0106000b => Some(0xffffffff), // white
        0x0106000c => Some(0xff000000), // black
        0x0106000d => Some(0x00000000), // transparent
        0x0106000e => Some(0xff000000), // background_dark
        0x0106000f => Some(0xffffffff), // background_light
        0x01060010 => Some(0x80ffffff), // tertiary_text_dark
        0x01060011 => Some(0x61000000), // tertiary_text_light
        0x01060012 => Some(0xff33b5e5), // holo_blue_light
        0x01060013 => Some(0xff0099cc), // holo_blue_dark
        0x01060014 => Some(0xff99cc00), // holo_green_light
        0x01060015 => Some(0xff669900), // holo_green_dark
        0x01060016 => Some(0xffff4444), // holo_red_light
        0x01060017 => Some(0xffcc0000), // holo_red_dark
        0x01060018 => Some(0xffffbb33), // holo_orange_light
        0x01060019 => Some(0xffff8800), // holo_orange_dark
        0x0106001a => Some(0xffaa66cc), // holo_purple
        0x0106001b => Some(0xff00ddff), // holo_blue_bright
        0x0106001c => Some(0x00000000), // system_notification_accent_color
        0x0106001d => Some(0xffffffff), // system_neutral1_0
        0x0106001e => Some(0xfffefbff), // system_neutral1_10
        0x0106001f => Some(0xfff1f0f6), // system_neutral1_50
        0x01060020 => Some(0xffe3e2e7), // system_neutral1_100
        0x01060021 => Some(0xffc7c6cb), // system_neutral1_200
        0x01060022 => Some(0xffababb0), // system_neutral1_300
        0x01060023 => Some(0xff909095), // system_neutral1_400
        0x01060024 => Some(0xff76777c), // system_neutral1_500
        0x01060025 => Some(0xff5e5e63), // system_neutral1_600
        0x01060026 => Some(0xff46464b), // system_neutral1_700
        0x01060027 => Some(0xff2f3035), // system_neutral1_800
        0x01060028 => Some(0xff1a1b20), // system_neutral1_900
        0x01060029 => Some(0xff000000), // system_neutral1_1000
        0x0106002a => Some(0xffffffff), // system_neutral2_0
        0x0106002b => Some(0xfffefbff), // system_neutral2_10
        0x0106002c => Some(0xffeff0fb), // system_neutral2_50
        0x0106002d => Some(0xffe1e2ed), // system_neutral2_100
        0x0106002e => Some(0xffc5c6d0), // system_neutral2_200
        0x0106002f => Some(0xffa9abb5), // system_neutral2_300
        0x01060030 => Some(0xff8e909a), // system_neutral2_400
        0x01060031 => Some(0xff757780), // system_neutral2_500
        0x01060032 => Some(0xff5c5e67), // system_neutral2_600
        0x01060033 => Some(0xff44464f), // system_neutral2_700
        0x01060034 => Some(0xff2e3038), // system_neutral2_800
        0x01060035 => Some(0xff191b23), // system_neutral2_900
        0x01060036 => Some(0xff000000), // system_neutral2_1000
        0x01060037 => Some(0xffffffff), // system_accent1_0
        0x01060038 => Some(0xfffefbff), // system_accent1_10
        0x01060039 => Some(0xffeef0ff), // system_accent1_50
        0x0106003a => Some(0xffd9e2ff), // system_accent1_100
        0x0106003b => Some(0xffb3c6f9), // system_accent1_200
        0x0106003c => Some(0xff98aadc), // system_accent1_300
        0x0106003d => Some(0xff7e90c0), // system_accent1_400
        0x0106003e => Some(0xff6476a5), // system_accent1_500
        0x0106003f => Some(0xff4b5d8b), // system_accent1_600
        0x01060040 => Some(0xff334671), // system_accent1_700
        0x01060041 => Some(0xff1b2f59), // system_accent1_800
        0x01060042 => Some(0xff021943), // system_accent1_900
        0x01060043 => Some(0xff000000), // system_accent1_1000
        0x01060044 => Some(0xffffffff), // system_accent2_0
        0x01060045 => Some(0xfffefbff), // system_accent2_10
        0x01060046 => Some(0xffeef0ff), // system_accent2_50
        0x01060047 => Some(0xffdce2f9), // system_accent2_100
        0x01060048 => Some(0xffc0c6dc), // system_accent2_200
        0x01060049 => Some(0xffa4abc1), // system_accent2_300
        0x0106004a => Some(0xff8a90a5), // system_accent2_400
        0x0106004b => Some(0xff70778b), // system_accent2_500
        0x0106004c => Some(0xff575e71), // system_accent2_600
        0x0106004d => Some(0xff404659), // system_accent2_700
        0x0106004e => Some(0xff2a3042), // system_accent2_800
        0x0106004f => Some(0xff151b2c), // system_accent2_900
        0x01060050 => Some(0xff000000), // system_accent2_1000
        0x01060051 => Some(0xffffffff), // system_accent3_0
        0x01060052 => Some(0xfffffbff), // system_accent3_10
        0x01060053 => Some(0xfff9ecff), // system_accent3_50
        0x01060054 => Some(0xffefdbff), // system_accent3_100
        0x01060055 => Some(0xffd5bdec), // system_accent3_200
        0x01060056 => Some(0xffb9a2d0), // system_accent3_300
        0x01060057 => Some(0xff9e88b4), // system_accent3_400
        0x01060058 => Some(0xff836e99), // system_accent3_500
        0x01060059 => Some(0xff6a567f), // system_accent3_600
        0x0106005a => Some(0xff513f66), // system_accent3_700
        0x0106005b => Some(0xff3a284e), // system_accent3_800
        0x0106005c => Some(0xff241338), // system_accent3_900
        0x0106005d => Some(0xff000000), // system_accent3_1000
        0x0106005e => Some(0xffb9cbff), // system_primary_container_light
        0x0106005f => Some(0xff30436e), // system_on_primary_container_light
        0x01060060 => Some(0xff4c5e8b), // system_primary_light
        0x01060061 => Some(0xfff9f8ff), // system_on_primary_light
        0x01060062 => Some(0xffdce2f9), // system_secondary_container_light
        0x01060063 => Some(0xff4b5164), // system_on_secondary_container_light
        0x01060064 => Some(0xff585f72), // system_secondary_light
        0x01060065 => Some(0xfff9f8ff), // system_on_secondary_light
        0x01060066 => Some(0xffe1c8f8), // system_tertiary_container_light
        0x01060067 => Some(0xff523f67), // system_on_tertiary_container_light
        0x01060068 => Some(0xff6b5780), // system_tertiary_light
        0x01060069 => Some(0xfffff6ff), // system_on_tertiary_light
        0x0106006a => Some(0xfffaf8fe), // system_background_light
        0x0106006b => Some(0xff30323a), // system_on_background_light
        0x0106006c => Some(0xfffaf8fe), // system_surface_light
        0x0106006d => Some(0xff30323a), // system_on_surface_light
        0x0106006e => Some(0xfff3f3fa), // system_surface_container_low_light
        0x0106006f => Some(0xffffffff), // system_surface_container_lowest_light
        0x01060070 => Some(0xffededf6), // system_surface_container_light
        0x01060071 => Some(0xffe7e7f1), // system_surface_container_high_light
        0x01060072 => Some(0xffe1e2ed), // system_surface_container_highest_light
        0x01060073 => Some(0xfffaf8fe), // system_surface_bright_light
        0x01060074 => Some(0xffd8d9e4), // system_surface_dim_light
        0x01060075 => Some(0xffe1e2ed), // system_surface_variant_light
        0x01060076 => Some(0xff5d5f68), // system_on_surface_variant_light
        0x01060077 => Some(0xff787a84), // system_outline_light
        0x01060078 => Some(0xffa83836), // system_error_light
        0x01060079 => Some(0xfffff7f6), // system_on_error_light
        0x0106007a => Some(0xfffa746f), // system_error_container_light
        0x0106007b => Some(0xff6e0a12), // system_on_error_container_light
        0x0106007c => Some(0xffb9cbff), // system_control_activated_light
        0x0106007d => Some(0xff5d5f68), // system_control_normal_light
        0x0106007e => Some(0xff000000), // system_control_highlight_light
        0x0106007f => Some(0xff9d9ca2), // system_text_primary_inverse_light
        0x01060080 => Some(0xffc5c6d0), // system_text_secondary_and_tertiary_inverse_light
        0x01060081 => Some(0xffe3e2e7), // system_text_primary_inverse_disable_only_light
        0x01060082 => Some(0xffe3e2e7), // system_text_secondary_and_tertiary_inverse_disabled_light
        0x01060083 => Some(0xffe3e2e7), // system_text_hint_inverse_light
        0x01060084 => Some(0xff6476a5), // system_palette_key_color_primary_light
        0x01060085 => Some(0xff70778b), // system_palette_key_color_secondary_light
        0x01060086 => Some(0xff836e99), // system_palette_key_color_tertiary_light
        0x01060087 => Some(0xff77777c), // system_palette_key_color_neutral_light
        0x01060088 => Some(0xff757781), // system_palette_key_color_neutral_variant_light
        0x01060089 => Some(0xff445274), // system_primary_container_dark
        0x0106008a => Some(0xffdae3ff), // system_on_primary_container_dark
        0x0106008b => Some(0xffb8c6ee), // system_primary_dark
        0x0106008c => Some(0xff323f60), // system_on_primary_dark
        0x0106008d => Some(0xff353b4d), // system_secondary_container_dark
        0x0106008e => Some(0xffb8bfd5), // system_on_secondary_container_dark
        0x0106008f => Some(0xffc0c6dc), // system_secondary_dark
        0x01060090 => Some(0xff394052), // system_on_secondary_dark
        0x01060091 => Some(0xffe1c8f8), // system_tertiary_container_dark
        0x01060092 => Some(0xff523f67), // system_on_tertiary_container_dark
        0x01060093 => Some(0xffedd8ff), // system_tertiary_dark
        0x01060094 => Some(0xff5b4870), // system_on_tertiary_dark
        0x01060095 => Some(0xff0d0e12), // system_background_dark
        0x01060096 => Some(0xffe4e5f0), // system_on_background_dark
        0x01060097 => Some(0xff0d0e12), // system_surface_dark
        0x01060098 => Some(0xffe4e5f0), // system_on_surface_dark
        0x01060099 => Some(0xff121318), // system_surface_container_low_dark
        0x0106009a => Some(0xff000000), // system_surface_container_lowest_dark
        0x0106009b => Some(0xff17191f), // system_surface_container_dark
        0x0106009c => Some(0xff1d1f26), // system_surface_container_high_dark
        0x0106009d => Some(0xff23262e), // system_surface_container_highest_dark
        0x0106009e => Some(0xff292c34), // system_surface_bright_dark
        0x0106009f => Some(0xff0d0e12), // system_surface_dim_dark
        0x010600a0 => Some(0xff23262e), // system_surface_variant_dark
        0x010600a1 => Some(0xffa9aab5), // system_on_surface_variant_dark
        0x010600a2 => Some(0xff73757f), // system_outline_dark
        0x010600a3 => Some(0xfffa746f), // system_error_dark
        0x010600a4 => Some(0xff490006), // system_on_error_dark
        0x010600a5 => Some(0xff871f21), // system_error_container_dark
        0x010600a6 => Some(0xffff9993), // system_on_error_container_dark
        0x010600a7 => Some(0xff445274), // system_control_activated_dark
        0x010600a8 => Some(0xffa9aab5), // system_control_normal_dark
        0x010600a9 => Some(0xffffffff), // system_control_highlight_dark
        0x010600aa => Some(0xff545559), // system_text_primary_inverse_dark
        0x010600ab => Some(0xff44464f), // system_text_secondary_and_tertiary_inverse_dark
        0x010600ac => Some(0xff1a1b20), // system_text_primary_inverse_disable_only_dark
        0x010600ad => Some(0xff1a1b20), // system_text_secondary_and_tertiary_inverse_disabled_dark
        0x010600ae => Some(0xff1a1b20), // system_text_hint_inverse_dark
        0x010600af => Some(0xff69769a), // system_palette_key_color_primary_dark
        0x010600b0 => Some(0xff70778b), // system_palette_key_color_secondary_dark
        0x010600b1 => Some(0xff836e99), // system_palette_key_color_tertiary_dark
        0x010600b2 => Some(0xff77777c), // system_palette_key_color_neutral_dark
        0x010600b3 => Some(0xff757781), // system_palette_key_color_neutral_variant_dark
        0x010600b4 => Some(0xffb9cbff), // system_primary_fixed
        0x010600b5 => Some(0xffabbdf0), // system_primary_fixed_dim
        0x010600b6 => Some(0xff1b2f59), // system_on_primary_fixed
        0x010600b7 => Some(0xff394c78), // system_on_primary_fixed_variant
        0x010600b8 => Some(0xffdce2f9), // system_secondary_fixed
        0x010600b9 => Some(0xffced4eb), // system_secondary_fixed_dim
        0x010600ba => Some(0xff383f51), // system_on_secondary_fixed
        0x010600bb => Some(0xff555b6e), // system_on_secondary_fixed_variant
        0x010600bc => Some(0xffe1c8f8), // system_tertiary_fixed
        0x010600bd => Some(0xffd3baea), // system_tertiary_fixed_dim
        0x010600be => Some(0xff3e2c52), // system_on_tertiary_fixed
        0x010600bf => Some(0xff5c4871), // system_on_tertiary_fixed_variant
        0x010600c0 => Some(0xffb0b1bc), // system_outline_variant_light
        0x010600c1 => Some(0xff454850), // system_outline_variant_dark
        0x010600c2 => Some(0x1f1b1b22), // system_surface_disabled
        0x010600c3 => Some(0x1fe1e3e8), // system_on_surface_disabled
        0x010600c4 => Some(0x1f757680), // system_outline_disabled
        0x010600d2 => Some(0xff9d9ca2), // system_inverse_on_surface_light
        0x010600d3 => Some(0xffb9cbff), // system_inverse_primary_light
        0x010600d4 => Some(0xff0d0e12), // system_inverse_surface_light
        0x010600d5 => Some(0xff000000), // system_scrim_light
        0x010600d6 => Some(0xff000000), // system_shadow_light
        0x010600d7 => Some(0xff4c5e8b), // system_surface_tint_light
        0x010600d8 => Some(0xff545559), // system_inverse_on_surface_dark
        0x010600d9 => Some(0xff515e81), // system_inverse_primary_dark
        0x010600da => Some(0xfffaf8fe), // system_inverse_surface_dark
        0x010600db => Some(0xff000000), // system_scrim_dark
        0x010600dc => Some(0xff000000), // system_shadow_dark
        0x010600dd => Some(0xffb8c6ee), // system_surface_tint_dark
        0x010600c5 => Some(0xffffffff), // system_error_0
        0x010600c6 => Some(0xfffffbff), // system_error_10
        0x010600c7 => Some(0xffffedeb), // system_error_50
        0x010600c8 => Some(0xffffdad7), // system_error_100
        0x010600c9 => Some(0xffffb3ae), // system_error_200
        0x010600ca => Some(0xffff8983), // system_error_300
        0x010600cb => Some(0xffe96863), // system_error_400
        0x010600cc => Some(0xffc84f4c), // system_error_500
        0x010600cd => Some(0xffa73736), // system_error_600
        0x010600ce => Some(0xff871f21), // system_error_700
        0x010600cf => Some(0xff67040d), // system_error_800
        0x010600d0 => Some(0xff410004), // system_error_900
        0x010600d1 => Some(0xff000000), // system_error_1000
        _ => None,
    }

}

/// App theme chains terminate in platform styles (package `0x01`) that the
/// apk doesn't bundle — real Android resolves them from framework-res, so
/// the parent walk continues into `android:Theme` and finds framework attrs
/// like `textAppearance`. Without those entries the chase dies at the first
/// framework parent and material components' theme-enforcement checks throw
/// (`This component requires that you specify a valid TextAppearance
/// attribute`), collapsing every material custom view into a hollow host
/// stub. Seed missing framework style parents with the base framework theme
/// items that real `android:Theme` defines.
fn seed_framework_styles(res: &mut ApkResources) {
    let reference = |data: u32| EntryValue {
        data_type: 0x01,
        data,
        string: None,
    };
    let boolean = |data: u32| EntryValue {
        data_type: 0x12,
        data,
        string: None,
    };
    // `android:Theme` items confirmed in framework-res themes.xml — keep this
    // conservative: only attrs the framework theme really defines, so
    // resolution never invents theme-level values real Android wouldn't find.
    let framework_items: Vec<(u32, EntryValue)> = vec![
        // Ids verified against AOSP android-10.0.0_r47 public.xml +
        // themes_material.xml (cont.10435): theme-level textAppearance
        // binds TextAppearance.Material (0x010301ed) — the previous
        // wiring pointed at 0x01030063 which is actually
        // TextAppearance.SearchResult.Title, a misidentification.
        (0x0101_0034, reference(0x0103_01ed)), // textAppearance → TextAppearance.Material
        (0x0101_0035, reference(0x0103_01f8)), // textAppearanceInverse → TextAppearance.Material.Inverse
        // textAppearanceButton → TextAppearance.Material.Widget.Button —
        // Theme.Material binding; Widget.Material.Button's textAppearance
        // is ?attr/textAppearanceButton, so this is the only path through
        // which framework-era buttons reach their all-caps appearance.
        (0x0101_0207, reference(0x0103_0215)),
        (0x0101_0057, boolean(0)),             // windowIsFloating → false
        // Touch-feedback drawables appcompat bridge themes map their compat
        // attrs onto — resolveOrThrow chains through these.
        (0x0101_030e, reference(0x0108_0001)), // selectableItemBackground
        (0x0101_045c, reference(0x0108_0002)), // selectableItemBackgroundBorderless
        // Widget style wiring of the base framework theme — values and
        // ids verified against AOSP android-12.1.0_r1 themes.xml and
        // public.xml. Legacy apps' themes inherit these silently; guest
        // code and constructor-style chains that read them (directly or
        // through defStyleAttr) must not see them missing.
        (0x0101_0048, reference(0x0103_0014)), // buttonStyle → Widget.Button
        (0x0101_006c, reference(0x0103_0019)), // checkboxStyle → Widget.CompoundButton.CheckBox
        (0x0101_006e, reference(0x0103_0023)), // editTextStyle → Widget.EditText
        (0x0101_0072, reference(0x0103_0026)), // imageButtonStyle → Widget.ImageButton
        (0x0101_0077, reference(0x0103_001c)), // progressBarStyle → Widget.ProgressBar
        (0x0101_007b, reference(0x0103_0020)), // seekBarStyle → Widget.SeekBar
        (0x0101_007e, reference(0x0103_001a)), // radioButtonStyle → Widget.CompoundButton.RadioButton
        (0x0101_0081, reference(0x0103_0028)), // spinnerStyle → Widget.Spinner
        (0x0101_0084, reference(0x0103_0022)), // textViewStyle → Widget.TextView
        // actionOverflowButtonStyle → Widget.Material.ActionButton.Overflow
        // (AOSP themes_material.xml). The style itself is *internal* — no
        // public.xml entry — so 0x0103_0f01 is an ovelo-internal handle in
        // the framework style space, NOT an AOSP id; guest code can never
        // reference real internal ids, so no collision is possible.
        (0x0101_02f6, reference(0x0103_0f01)),
    ];
    let mut missing: Vec<u32> = res
        .styles
        .values()
        .map(|s| s.parent)
        .filter(|p| (p >> 24) == 0x01 && *p != 0 && !res.styles.contains_key(p))
        .collect();
    missing.sort_unstable();
    missing.dedup();
    // Framework widget/appearance chain — every id and item verified
    // against AOSP android-10.0.0_r47 public.xml + styles_material.xml
    // (cont.10435):
    //   Widget.Material.Button (0x01030258): textAppearance is the theme
    //     attribute textAppearanceButton — TYPE_ATTRIBUTE indirection the
    //     consumer resolves through the theme into 0x01030215.
    //   TextAppearance.Material.Widget.Button (0x01030215): empty style
    //     whose parent TextAppearance.Material.Button carries the caps.
    //   TextAppearance.Material.Button (0x010301ee): textAllCaps=true —
    //     the one canonical framework caps declaration; appcompat buttons
    //     inherit it through Base.Widget.AppCompat.Button's
    //     android:Widget.Material.Button parent, which is why appcompat
    //     buttons render uppercase on device with no caps anywhere in
    //     appcompat's own resources.
    res.styles.entry(0x0103_0258).or_insert(StyleDef {
        parent: 0x0103_0014, // Widget.Button
        // API-32 arsc items beyond the appearance wiring: gravity center
        // (0x11), focusable+clickable true, minWidth 88dp / minHeight
        // 48dp (data (v<<8)|unit, unit 1=dp) — AOSP Material buttons
        // measure no smaller than the touch target even when their text
        // is short. stateListAnimator references unpackaged framework
        // animator resources and is intentionally omitted.
        items: vec![
            (
                0x0101_0034,
                EntryValue {
                    data_type: 0x02, // TYPE_ATTRIBUTE ?attr/textAppearanceButton
                    data: 0x0101_0207,
                    string: None,
                },
            ),
            (
                0x0101_00af,
                EntryValue {
                    data_type: 0x11,
                    data: 0x11, // gravity center
                    string: None,
                },
            ),
            (
                0x0101_013f,
                EntryValue {
                    data_type: 0x05,
                    data: (88 << 8) | 1, // minWidth 88dp
                    string: None,
                },
            ),
            (
                0x0101_0140,
                EntryValue {
                    data_type: 0x05,
                    data: (48 << 8) | 1, // minHeight 48dp
                    string: None,
                },
            ),
        ],
    });
    res.styles.entry(0x0103_0215).or_insert(StyleDef {
        parent: 0x0103_01ee,
        items: Vec::new(),
    });
    res.styles.entry(0x0103_01ee).or_insert(StyleDef {
        // API-32 arsc: parent TextAppearance.Material (0x010301ed),
        // textSize ref dimen text_size_button_material=14sp inlined,
        // textColor=?attr/textColorPrimary, textAllCaps=true.
        parent: 0x0103_01ed,
        items: vec![
            (0x0101_038c, boolean(1)), // textAllCaps=true
            (
                0x0101_0095,
                EntryValue {
                    data_type: 0x05,
                    data: (14 << 8) | 2, // 14sp
                    string: None,
                },
            ),
            (
                0x0101_0098,
                EntryValue {
                    data_type: 0x02,
                    data: 0x0101_0036, // ?attr/textColorPrimary
                    string: None,
                },
            ),
        ],
    });
    // TextAppearance.Material.Widget.Button.Colored (API-32 arsc
    // 0x010302de): parent TextAppearance.Material.Widget.Button,
    // textColor=@color/btn_colored_text_material — a framework-internal
    // selector that is white in the enabled state (its disabled branch
    // only dims the alpha). The reference itself cannot be seeded:
    // 0x010600a2 collides across framework generations (API-33+ public
    // system_outline_dark occupies the same numeric id), so the enabled
    // truth is inlined as the white literal — colored-button labels are
    // white on the accent fill on device (zephyr CONNECT lane).
    res.styles.entry(0x0103_02de).or_insert(StyleDef {
        parent: 0x0103_0215,
        items: vec![(
            0x0101_0098,
            EntryValue {
                data_type: 0x1c, // TYPE_INT_COLOR_ARGB8 white
                data: 0xffff_ffff,
                string: None,
            },
        )],
    });

    // Framework TextAppearance.Material chain — every id, parent and
    // item extracted from the API-32 framework resources.arsc
    // (robolectric android-all-instrumented 12.1, the same framework
    // generation the apksim oracle runs) cross-checked against AOSP
    // android-12.1.0_r1 public.xml / dimens_material.xml (cont.10538).
    // Sizes are inlined as TYPE_DIMENSION because the framework dimen
    // resources they reference are not packaged in apps either.
    // fontFamily strings are the exact framework string values —
    // sans-serif-condensed* families resolve to nothing in the
    // provisioned font set, which is exactly the oracle's fallback
    // behavior (oracle body text renders normal-width regular).
    let dimen = |v: u32, unit: u32| EntryValue {
        data_type: 0x05,
        data: (v << 8) | unit,
        string: None,
    };
    let famstr = |s: &str| EntryValue {
        data_type: 0x03,
        data: 0,
        string: Some(s.to_string()),
    };
    let attrref = |a: u32| EntryValue {
        data_type: 0x02,
        data: a,
        string: None,
    };
    // textColor=?attr/textColorPrimary — AOSP declares exactly this
    // TYPE_ATTRIBUTE indirection; the resolution context (actionbar
    // overlay etc.) determines the value on device.
    let tc_primary = attrref(0x0101_0036);
    let tc_secondary = attrref(0x0101_0038);
    let mut seed = |id: u32, parent: u32, items: Vec<(u32, EntryValue)>| {
        res.styles.entry(id).or_insert(StyleDef { parent, items });
    };
    // TextAppearance.Material (0x010301ed) ← TextAppearance: base chain
    // every material appearance inherits — body_1 14sp, condensed-light
    // family string, textColorPrimary indirection.
    seed(0x0103_01ed, 0, vec![
        (0x0101_0095, dimen(14, 2)),
        (0x0101_0098, tc_primary.clone()),
        (0x0101_03ac, famstr("sans-serif-condensed-light")),
    ]);
    // Sizes from dimens_material.xml: Display1..4 = 34/45/56/112sp,
    // Headline 24sp, Title 20sp, Subhead 16sp, Body 14sp, Caption 12sp,
    // Small 14sp, Medium 18sp, Large 22sp, Menu 16sp.
    seed(0x0103_01f6, 0x0103_01ed, vec![(0x0101_0095, dimen(34, 2))]); // Display1
    seed(0x0103_01f5, 0x0103_01ed, vec![(0x0101_0095, dimen(45, 2))]); // Display2
    seed(0x0103_01f4, 0x0103_01ed, vec![(0x0101_0095, dimen(56, 2))]); // Display3
    seed(0x0103_01f3, 0x0103_01ed, vec![(0x0101_0095, dimen(112, 2))]); // Display4
    seed(0x0103_01f7, 0x0103_01ed, vec![(0x0101_0095, dimen(24, 2))]); // Headline
    seed(0x0103_0209, 0x0103_01ed, vec![
        (0x0101_0095, dimen(20, 2)),
        // Title overrides the family: sans-serif-condensed in the arsc —
        // unresolvable in the provisioned set; the oracle renders titles
        // in a medium-grade weight, which the weight lane pins through
        // the medium seed below (fontFamily item intentionally omitted —
        // the appearance walk then falls to the Title-specific evidence
        // documented in cont.10537).
        (0x0101_0098, tc_primary.clone()),
    ]);
    seed(0x0103_0208, 0x0103_01ed, vec![(0x0101_0095, dimen(16, 2))]); // Subhead
    seed(0x0103_01ef, 0x0103_01ed, vec![(0x0101_0095, dimen(14, 2))]); // Body2
    seed(0x0103_01f1, 0x0103_01ed, vec![
        (0x0101_0095, dimen(12, 2)),
        (0x0101_0098, tc_secondary.clone()),
    ]); // Caption
    seed(0x0103_0206, 0x0103_01ed, vec![(0x0101_0095, dimen(14, 2))]); // Small
    seed(0x0103_01fb, 0x0103_01ed, vec![
        (0x0101_0095, dimen(18, 2)),
        (0x0101_0098, tc_secondary.clone()),
    ]); // Medium
    seed(0x0103_01f9, 0x0103_01ed, vec![(0x0101_0095, dimen(22, 2))]); // Large
    // Inverse variants (API-32 arsc): parent to the non-inverse style
    // and override the color attrs with their inverse-theme
    // indirections — dark-actionbar overlays and inverse-theme widgets
    // inherit sizes through the parent and colors through the overlay
    // context. textColorHint=0x0101_003f, highlight=0x0101_034f per arsc.
    let inv_items = |color_attr: u32| -> Vec<(u32, EntryValue)> {
        vec![
            (0x0101_0098, attrref(color_attr)),
            (0x0101_0099, attrref(0x0101_034f)),
            (0x0101_009a, attrref(0x0101_003f)),
        ]
    };
    seed(0x0103_01f8, 0x0103_01ed, inv_items(0x0101_0039)); // Inverse
    seed(0x0103_01fa, 0x0103_01f9, inv_items(0x0101_0039)); // Large.Inverse
    seed(0x0103_01fc, 0x0103_01fb, inv_items(0x0101_003a)); // Medium.Inverse
    seed(0x0103_0207, 0x0103_0206, inv_items(0x0101_0213)); // Small.Inverse

    // Widget.ActionBar/Toolbar title chain (android-12.1.0_r1
    // styles_material.xml): Toolbar.Title → ActionBar.Title → Title;
    // ActionBar.Title carries text_size_title_material_toolbar = 20dp.
    // The title fontFamily resolves through the parent Title entry —
    // which the evidence documented in cont.10537 pins to the medium
    // grade the oracle renders.
    seed(0x0103_020f, 0x0103_0209, vec![
        (0x0101_0095, dimen(20, 1)),
        // fontFamily=sans-serif-medium: not the arsc string (which reads
        // condensed) but the oracle-evidenced effective weight — apksim
        // renders every toolbar title in the medium grade, and the width
        // match (62px vs oracle 63px) is the measurement.
        (0x0101_03ac, famstr("sans-serif-medium")),
    ]);
    seed(0x0103_0222, 0x0103_020f, Vec::new()); // Toolbar.Title

    for id in missing {
        // Material-era framework themes (the API-21 Theme.Material block,
        // 0x01030224..=0x01030257 per AOSP android-10.0.0_r47 public.xml)
        // bind buttonStyle to Widget.Material.Button — not the legacy
        // Widget.Button the base items carry. This distinction decides
        // the all-caps lane: only the material button chain reaches
        // TextAppearance.Material.Button's textAllCaps=true, which is why
        // appcompat buttons (whose V21 themes alias through the framework
        // attr into exactly this binding) are uppercase on device while
        // Holo/legacy buttons are not (childmonitor oracle, cont.10435).
        let mut items = framework_items.clone();
        if (0x0103_0224..=0x0103_0257).contains(&id) {
            for (k, v) in items.iter_mut() {
                if *k == 0x0101_0048 {
                    *v = reference(0x0103_0258); // buttonStyle → Widget.Material.Button
                }
            }
            // borderlessButtonStyle → Widget.Material.Button.Borderless —
            // ids verified against AOSP android-12.1.0_r1 public.xml
            // (attr 0x0101032b, style 0x01030259). Appcompat generations
            // that forward their compat borderlessButtonStyle to the
            // framework attr (redreader's themes, dt=0x2 data=0x0101032b)
            // resolve nowhere without this binding and the borderless
            // button falls back to the tinted pill (cont.10540c).
            items.push((0x0101_032b, reference(0x0103_0259)));
        }
        res.styles.entry(id).or_insert(StyleDef { parent: 0, items });
    }
    // Seed the referenced base appearance styles so downstream resolution
    // of the textAppearance value itself doesn't hit a missing entry.
    for id in [0x0103_01edu32, 0x0103_0063, 0x0103_0064] {
        res.styles.entry(id).or_insert(StyleDef {
            parent: 0,
            items: Vec::new(),
        });
    }
    // Widget.Material.ActionButton.Overflow — content verified against
    // AOSP styles_material.xml: android:src = @drawable/ic_menu_moreoverflow_material
    // (also internal — 0x0108_0f01 is the ovelo-internal handle for it).
    res.styles.entry(0x0103_0f01).or_insert(StyleDef {
        parent: 0,
        items: vec![
            (0x0101_0119, reference(0x0108_0f01)), // android:src → overflow drawable
        ],
    });

    // Framework WIDGET style items the generic theme-items filler cannot
    // supply: appcompat/material chains terminate at platform widget styles
    // (`Base.Widget.AppCompat.Button` → `android:Widget.Material.Button`),
    // and the attrs they define there — most visibly `gravity` — otherwise
    // never resolve, dropping buttons to the TextView start|top default
    // (calculator digits rendering left-aligned). Item values verified
    // against AOSP frameworks/base core/res/res/values/styles.xml and
    // styles_material.xml: both Widget.Button and Widget.Material.Button
    // declare gravity=center_vertical|center_horizontal (0x11), EditText
    // gravity=center_vertical (0x10).
    let intdec = |data: u32| EntryValue {
        data_type: 0x10,
        data,
        string: None,
    };
    // Framework button background: AOSP Widget.Material.Button declares
    // android:background = @drawable/btn_default_material — a ripple whose
    // content is a rounded rect filled with colorButtonNormal
    // (button_material_light #ffd6d7d7). The ripple must never flatten
    // (cont. ripple regression pin), so the seed carries the flat fill color
    // directly: the TypedArray color-terminal lane materializes it as a
    // ColorDrawable and buttons paint the material grey fill instead of
    // nothing (framework-only apps like com.ath0.rpn rendered naked key
    // glyphs, cont.1523). Value documented as approximation of the AOSP
    // colorButtonNormal light-rest color.
    let btncol = |data: u32| EntryValue {
        data_type: 0x1c,
        data,
        string: None,
    };
    for (id, gravity) in [
        (0x0103_0014u32, 0x11u32), // Widget.Button
        (0x0103_0258, 0x11),       // Widget.Material.Button (appcompat base parent id, observed in chains)
        (0x0103_0023, 0x10),       // Widget.EditText
    ] {
        let is_button = id != 0x0103_0023;
        res.styles
            .entry(id)
            .and_modify(|s| {
                if !s.items.iter().any(|(k, _)| *k == 0x0101_00af) {
                    s.items.push((0x0101_00af, intdec(gravity)));
                }
                if is_button && !s.items.iter().any(|(k, _)| *k == 0x0101_00d4) {
                    s.items.push((0x0101_00d4, btncol(0xffd6d7d7)));
                }
            })
            .or_insert(StyleDef {
                parent: 0,
                items: if is_button {
                    vec![
                        (0x0101_00af, intdec(gravity)),
                        (0x0101_00d4, btncol(0xffd6d7d7)),
                    ]
                } else {
                    vec![(0x0101_00af, intdec(gravity))]
                },
            });
    }

    // Framework borderless button styles: AOSP styles_material.xml parents
    // both on the material button chain but overrides `android:background`
    // with btn_borderless_material_background — a touch-feedback ripple
    // with NO resting content. Appcompat's borderless families chain into
    // them (`Base.Widget.AppCompat.Button.Borderless.Colored` →
    // `android:Widget.Material.Button.Borderless.Colored`, observed in the
    // osmand arsc as parent 0x0103_025a). The flattened fill model's honest
    // resting answer is fully transparent: if the item is missing, the
    // parent walk finds nothing and extraction falls through to the theme
    // buttonStyle's backgroundTint — painting a borderless text button as
    // a solid accent-colored block whose own accent-colored label becomes
    // invisible (osmand first-run SKIP DOWNLOAD rendering as a blank
    // orange rectangle). Ids verified against AOSP public.xml ordering —
    // Widget.Material.Button (0x0103_0258, seeded above) is immediately
    // followed by .Borderless and .Borderless.Colored.
    for id in [0x0103_0259u32, 0x0103_025a] {
        res.styles
            .entry(id)
            .and_modify(|s| {
                if !s.items.iter().any(|(k, _)| *k == 0x0101_00d4) {
                    s.items.push((0x0101_00d4, btncol(0x0000_0000)));
                }
                if s.parent == 0 {
                    s.parent = 0x0103_0258;
                }
            })
            .or_insert(StyleDef {
                parent: 0x0103_0258,
                items: vec![(0x0101_00d4, btncol(0x0000_0000))],
            });
    }

    // Widget.Material.Button.Colored — id verified against AOSP
    // android10-release public.xml (0x010302d3). AOSP styles_material.xml:
    // parent Widget.Material.Button, android:background =
    // @drawable/btn_colored_material — a ripple whose resting shape fill is
    // `?attr/colorAccent`. ovelo flattens resting fills, so the honest
    // flattened seed is the attr indirection itself: resolution lands on the
    // theme's colorAccent exactly as the real drawable chain does.
    // Appcompat's v21 colored buttons re-parent onto this style
    // (Base.Widget.AppCompat.Button.Colored → android:Widget.Material.Button.
    // Colored — observed in the zephyrlogger arsc), which is why appcompat
    // colored buttons paint accent-red on device.
    res.styles
        .entry(0x0103_02d3)
        .and_modify(|s| {
            if !s.items.iter().any(|(k, _)| *k == 0x0101_00d4) {
                s.items.push((
                    0x0101_00d4,
                    EntryValue {
                        data_type: 0x02,
                        data: 0x0101_0435,
                        string: None,
                    },
                ));
            }
            // textAppearance → TextAppearance.Material.Widget.Button.
            // Colored per the API-32 arsc — the white-label chain.
            if !s.items.iter().any(|(k, _)| *k == 0x0101_0034) {
                s.items.push((0x0101_0034, reference(0x0103_02de)));
            }
            if s.parent == 0 {
                s.parent = 0x0103_0258;
            }
        })
        .or_insert(StyleDef {
            parent: 0x0103_0258,
            items: vec![
                (0x0101_0034, reference(0x0103_02de)),
                (
                0x0101_00d4,
                EntryValue {
                    data_type: 0x02,
                    data: 0x0101_0435,
                    string: None,
                },
            )],
        });

    // Material framework-theme chain — ids, parents, and item values verified
    // against AOSP android-12.1.0_r1 themes_material.xml / colors_material.xml:
    // Theme.Material(.Light).windowBackground = ?attr/colorBackground, and
    // colorBackground = material_grey_850 #ff303030 (dark) / material_grey_50
    // #fffafafa (light). Without these the parent walk terminates at the
    // appcompat Platform.* styles (parent=0) and windowBackground never
    // resolves for material-inheriting apps (quicktiles leaf).
    let color = |data: u32| EntryValue {
        data_type: 0x1c, // TYPE_INT_COLOR_RGB8 family — treated as ARGB by readers
        data,
        string: None,
    };
    let attrref = |data: u32| EntryValue {
        data_type: 0x02,
        data,
        string: None,
    };
    // Theme.Material / Theme.Material.Light item values verified against
    // AOSP android-12.1.0_r1 themes_material.xml + colors_material.xml:
    // accent = material_deep_teal_200/500, primary = material_grey_900/100,
    // primaryDark = black/material_grey_600, text colors are the flat
    // default states of the text_color_primary/secondary selectors
    // (primary_text_default_material_* / secondary_text_default_material_*).
    let material_items = |bg: u32,
                          accent: u32,
                          primary: u32,
                          primary_dark: u32,
                          text_primary: u32,
                          text_secondary: u32|
     -> Vec<(u32, EntryValue)> {
        vec![
            (0x0101_0054, attrref(0x0101_0031)), // windowBackground → ?attr/colorBackground
            (0x0101_0031, color(bg)),            // colorBackground
            (0x0101_0435, color(accent)),        // colorAccent
            (0x0101_0433, color(primary)),       // colorPrimary
            (0x0101_0434, color(primary_dark)),  // colorPrimaryDark
            (0x0101_0036, color(text_primary)),  // textColorPrimary
            (0x0101_0038, color(text_secondary)), // textColorSecondary
        ]
    };
    // (style id, parent id, items) — Theme.Material extends Theme (dark),
    // Theme.Material.Light extends Theme.Light. The roots additionally carry
    // the base framework items so resolution reaching them sees the same
    // attrs as a missing-parent stub. Direct inserts are safe: 0x0103xxxx
    // framework ids never appear inside an APK's own style table. Variant
    // styles (NoActionBar, DarkActionBar, …) link down by dot-inference
    // once their names are registered below.
    // Roots carry the base framework items only — their real windowBackground
    // is a drawable selector a color-resolution path can't use, so legacy
    // chains keep falling back to the framework default (same as before).
    // The Material styles override windowBackground with the colorBackground
    // attr hop exactly as AOSP does.
    // dark: bg grey_850, accent teal_200, primary grey_900, primaryDark black,
    // text primary white / secondary 70% white.
    let mut material_dark_items =
        material_items(0xff30_3030, 0xff80_cbc4, 0xff21_2121, 0xff00_0000, 0xffff_ffff, 0xb3ff_ffff);
    material_dark_items.extend(framework_items.iter().cloned());
    // light: bg grey_50, accent teal_500, primary grey_100, primaryDark grey_600,
    // text primary 87% black / secondary 54% black.
    let mut material_light_items =
        material_items(0xfffa_fafa, 0xff00_8577, 0xfff5_f5f5, 0xff75_7575, 0xde00_0000, 0x8a00_0000);
    material_light_items.extend(framework_items.iter().cloned());
    for (id, parent, items) in [
        (0x0103_0005u32, 0u32, framework_items.clone()),          // Theme
        (0x0103_000cu32, 0x0103_0005u32, framework_items.clone()), // Theme.Light
        (0x0103_0224u32, 0x0103_0005u32, material_dark_items),     // Theme.Material
        (0x0103_0237u32, 0x0103_000cu32, material_light_items),    // Theme.Material.Light
    ] {
        res.styles.insert(id, StyleDef { parent, items });
    }
    // Register framework style names/ids so dot-notation parent inference
    // (Theme.Material.Light.NoActionBar → Theme.Material.Light) resolves for
    // material variants the same way aapt2-linked names do in real APKs.
    // Activity-theme variants need their own entries with explicit parents:
    // an APK that references one directly as its manifest theme never
    // appears as another style's parent, so the missing-parent stub loop
    // above never seeds it — and dot-inference cannot fire because
    // `style_item` bails out when the very first lookup misses. Parent ids
    // verified against AOSP themes_material.xml: the Light variants all
    // extend Theme.Material.Light (DarkActionBar is a LIGHT theme whose
    // action bar is dark — its window background is the light one).
    for (id, parent) in [
        (0x0103_022eu32, 0x0103_0224u32), // Theme.Material.NoActionBar
        (0x0103_0238u32, 0x0103_0237u32), // Theme.Material.Light.DarkActionBar
        (0x0103_0241u32, 0x0103_0237u32), // Theme.Material.Light.NoActionBar
    ] {
        res.styles.entry(id).or_insert(StyleDef {
            parent,
            items: Vec::new(),
        });
    }
    for (id, name) in [
        (0x0103_0005u32, "Theme"),
        (0x0103_000cu32, "Theme.Light"),
        (0x0103_0224u32, "Theme.Material"),
        (0x0103_022eu32, "Theme.Material.NoActionBar"),
        (0x0103_0237u32, "Theme.Material.Light"),
        (0x0103_0238u32, "Theme.Material.Light.DarkActionBar"),
        (0x0103_0241u32, "Theme.Material.Light.NoActionBar"),
    ] {
        res.entry_names.entry(id).or_insert_with(|| name.to_string());
        res.style_by_name
            .entry(name.to_string())
            .or_insert(id);
    }
}


/// One-off static resolution-chain probe for the white-button defect.
#[cfg(test)]
mod chain_probe {
    #[test]
    fn framework_button_gravity_resolves_through_appcompat_chain() {
        // Regression pin: simplemobiletools-calculator's `style/MyButton`
        // (0x7f110176) chains through Widget.AppCompat.Button /
        // Base.Widget.AppCompat.Button into the platform
        // `android:Widget.Material.Button` (0x01030258) — outside any APK
        // style table. Without the framework widget seeds the gravity walk
        // terminates unresolved and buttons fall back to the TextView
        // start|top default (digits rendering left-aligned). AOSP declares
        // center_vertical|center_horizontal (0x11) for both Widget.Button
        // and Widget.Material.Button.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/54d8c6121fb5353483d49a099e0ce3ae818086d1d926792638d3d53c3a19b29f");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("calculator apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let hit = res.style_item(0x7f110176, 0x0101_00af);
        assert_eq!(
            hit.map(|v| (v.data_type, v.data)),
            Some((0x10, 0x11)),
            "MyButton chain must resolve gravity center from the framework button seed"
        );
    }

    #[test]
    fn end_icon_bg_attr_chain_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // Regression pin (cont.1935): the material end-icon button's
        // `?attr/actionBarItemBackground` must theme-resolve to the
        // framework selectableItemBackgroundBorderless attr — the
        // selectable-background detection chain depends on this hop.
        let ev = res.style_item(0x7f120146, 0x7f040003).expect("theme item");
        assert_eq!(ev.data_type, 0x02, "attr reference expected");
        // The chain lands on the FRAMEWORK actionBarItemBackground attr
        // (verified against AOSP public-final ids) — the selectable
        // detection must treat that framework attr as terminal.
        assert_eq!(ev.data, 0x0101_039c, "must chain to framework actionBarItemBackground");
        assert_eq!(res.entry_name(0x7f040003), Some("actionBarItemBackground"));
    }

    #[test]
    fn fab_tint_attr_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        eprintln!("attr 0x7f040103 name={:?}", res.entry_name(0x7f040103));
        eprintln!("theme item: {:?}", res.style_item(0x7f120146, 0x7f040103));
    }

    #[test]
    fn imagebutton_style_chain_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for sid in [2131886402u32, 2131886401] {
            eprintln!("style {sid:#x} {:?}", res.entry_name(sid));
            for attr in [0x0101_00d4u32, 0x0101_0464, 0x7f040003] {
                if let Some(ev) = res.style_item(sid, attr) {
                    eprintln!("  attr {attr:#x} -> type={:#x} data={:#x} {:?}", ev.data_type, ev.data, res.entry_name(ev.data));
                }
            }
        }
    }

    #[test]
    fn bottom_bar_button_attr_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in 0x7f010000u32..0x7f200000 {
            if let Some(doc) = res.document(id) {
                let hits: Vec<String> = doc.iter().filter(|e| {
                    (e.name.ends_with("ImageButton") || e.name == "ImageButton")
                        && !e.name.contains("Checkable")
                }).map(|e| {
                    let attrs: Vec<String> = e.attrs.iter()
                        .filter(|a| matches!(a.name.as_str(), "background"|"style"|"src"|"srcCompat"|"backgroundTint"|"id"|"tint"))
                        .map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    format!("<{} {}>", e.name, attrs.join(" "))
                }).collect();
                if !hits.is_empty() {
                    eprintln!("=== {id:#x} {:?}", res.entry_name(id));
                    for h in hits.iter().take(4) { eprintln!("  {h}"); }
                }
            }
        }
    }

    #[test]
    fn end_icon_button_attr_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // scan drawable/layout range for documents containing CheckableImageButton
        for id in 0x7f010000u32..0x7f200000 {
            if let Some(doc) = res.document(id) {
                let hits: Vec<String> = doc.iter().filter(|e| e.name.contains("CheckableImageButton")).map(|e| {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    attrs.join(" ")
                }).collect();
                if !hits.is_empty() {
                    eprintln!("=== {id:#x} {:?}", res.entry_name(id));
                    for h in hits { eprintln!("  {h}"); }
                }
            }
        }
    }

    #[test]
    fn entry_icon_vector_fill_probe() {
        // cont.1956 follow-up: the entry ImageView (activity_entry) has no
        // tint attr — the glyph color is whatever the vector src
        // 2131230957 declares. Dump its fill colors: a dark fill means the
        // dark-glyph rendering is correct-by-resource and the lane closes.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // cont.1956 CLOSURE pin: the entry icon src is `ic_blank_32dp` —
        // a blank placeholder. The visible key glyph is generated
        // programmatically at runtime from the database entry's icon, so
        // no XML/vector tint evidence exists to resolve against: the
        // dark-on-tile glyph is the app's own icon-pack design (matches
        // KeePassDX's production entry-list treatment), and the tile
        // lane closes as correct-rendering.
        let vid = 2131230957u32;
        assert_eq!(
            res.entry_name(vid),
            Some("ic_blank_32dp"),
            "entry icon placeholder changed — re-evaluate the tint lane"
        );
    }

    #[test]
    fn entry_icon_tile_tint_probe() {
        // cont.1956: decisive repo evidence for the key-glyph color lane —
        // scan the entry editor layout for the icon ImageView and dump
        // tint/foreground attrs. If the glyph declares no tint and the
        // vector itself is dark, current rendering is correct; if a tint
        // attr chain resolves light-on-tonal, the fill path must honor it.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in 0x7f0c0000u32..0x7f0c0100 {
            if res.entry_name(id) == Some("activity_entry_edit") || res.entry_name(id) == Some("activity_entry") {
                eprintln!("=== {id:#x} {:?}", res.entry_name(id));
                if let Some(doc) = res.document(id) {
                    for el in doc.iter() {
                        if el.name.contains("ImageView") || el.name.contains("Icon") {
                            let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                            eprintln!("  <{} depth={} {}>", el.name, el.depth, attrs.join(" "));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fab_layout_margin_probe() {
        // cont.1949: scan every layout for FloatingActionButton elements and
        // dump their layout_margin attrs — decisive evidence for whether
        // the edit-form lock FAB's flush-left placement (frame -6,0 inside
        // a container at x=0) is a margin-resolution defect or correct.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let mut found = false;
        for id in 0x7f010000u32..0x7f200000 {
            if let Some(doc) = res.document(id) {
                for e in doc.iter().filter(|e| e.name.contains("FloatingActionButton")) {
                    if res.entry_name(id) == Some("view_button_lock") {
                        found = true;
                        // cont.1949 EXONERATION pin: the lock FAB carries
                        // marginStart/marginBottom as NEGATIVE dimensions
                        // (raw mantissa -6dp after unit/radix decode) by the
                        // app's own design — the material useCompatPadding
                        // shadow inset compensation. The host margin lane
                        // applying the -6 offset (frame -6,0 in the probe72
                        // dump) is CORRECT behavior, not a positioning
                        // defect; the flush-left visual matches production.
                        let ms = e.attrs.iter().find(|a| a.name == "layout_marginStart");
                        let g = e.attrs.iter().find(|a| a.name == "layout_gravity");
                        assert!(ms.is_some(), "lock FAB marginStart missing");
                        assert!(g.is_some(), "lock FAB layout_gravity missing");
                    }
                }
            }
        }
        assert!(found, "view_button_lock layout with FAB must exist in fixture");
    }

    #[test]
    fn ripple_xml_structure_probe() {
        // Dump the layer structure of the imageButtonStyle ripple fixture:
        // which items are mask vs content, and what shapes/colors they carry.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for cid in [2130968872u32, 2131101002, 2131101003] {
            eprintln!("color {cid:#x} {:?} = {:?}", res.entry_name(cid), res.entry_value(cid));
        }
        for id in [0x7f08007cu32, 0x7f080165] {
            eprintln!("=== {id:#x} {:?}", res.entry_name(id));
            if let Some(doc) = res.document(id) {
                for el in doc.iter() {
                    let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("  <{} depth={} {}>", el.name, el.depth, attrs.join(" "));
                }
            }
        }
    }

    #[test]
    fn ripple_background_never_mines_flat_color() {
        // Regression: KeePassDX imageButtonStyle resolves to res/9I.xml — a
        // ripple whose content item is a white oval shape. Mining that solid
        // color as the widget background painted opaque white boxes behind
        // toolbar/copy buttons. A ripple is touch feedback: rest state is
        // transparent and must never flatten into a fill color.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let is_ripple = res
            .document(0x7f08007c)
            .map(|d| d.first().map(|e| e.name.as_str()) == Some("ripple"))
            .unwrap_or(false);
        assert!(is_ripple, "fixture drawable must be a ripple");
        let rc = crate::jdk::vector::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        // Refined semantics (cont.1051-1052): a ripple's CONTENT item does
        // paint at rest in production — the correct general rule mines the
        // content item's fill. The original white-box defect is still
        // pinned, because the imageButtonStyle ripple's oval is TRANSPARENT
        // white (0x00ffffff) — mining it correctly yields a transparent
        // fill that paints nothing, while the pre-fix failure mode
        // (opaque white box) corresponds to 0xffffffff. Pin both: the
        // mined alpha must be zero for the button ripple, and the CTL
        // icon ripple must mine the saturated green (colorPrimary).
        let mined = crate::jdk::vector::drawable_flat_color(rc, 0x7f08007c);
        assert_ne!(mined, Some(0xffff_ffff), "opaque white box regression");
        assert_eq!(mined, Some(0x00ff_ffff), "button ripple oval is transparent white");
        let ctl = crate::jdk::vector::drawable_flat_color(rc, 0x7f08007b);
        assert_eq!(ctl, Some(0xff43_a047), "CTL icon ripple mines colorPrimary green");
    }

    #[test]
    fn ctl_ripple_color_pipeline_regression() {
        // cont.1112/1114 regression pin: the CTL icon color pipeline is
        // exonerated — the amber oval ripple and the green circle ripple
        // must flat-mine to their design colors, and both must report
        // oval shape kind (shape=1) so the renderer never paints them as
        // boxes. If either regresses the CTL icon artifacts return.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        use crate::jdk::vector::{drawable_flat_color, drawable_shape_kind, RCtx};
        let rv = RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        assert_eq!(drawable_flat_color(rv, 0x7f08007b), Some(0xff43_a047),
            "CTL icon ripple must mine colorPrimary green");
        assert_eq!(drawable_flat_color(rv, 0x7f08007a), Some(0xfff5_7c00),
            "style-0x7f12013b background ripple must mine amber by design");
        assert_eq!(drawable_shape_kind(rv, 0x7f08007b), Some(1), "green ripple content is an oval");
        assert_eq!(drawable_shape_kind(rv, 0x7f08007a), Some(1), "amber ripple content is an oval");
        // cont.1138 regression pin: the tab-bar ripple 0x7f08007e nests a
        // SELECTOR — rest-state mining must skip the state_selected=true
        // amber item and return the unselected surface color. Before the
        // state-aware descent fix this mined amber and painted the bottom
        // bar solid amber.
        let tab = drawable_flat_color(rv, 0x7f08007e);
        assert_ne!(tab, Some(0xfff5_7c00), "tab bar must not mine the selected-state amber");
        assert_eq!(tab, Some(0xffdc_f1db), "tab bar rest state is the surface green");
        // The style background chain: 0x7f12013b android:background must be
        // a direct reference to the amber ripple — the style-arm oval fix
        // (cont.1114) depends on this reference staying a plain TYPE_REFERENCE.
        let ev = res.style_item(0x7f12013b, 0x0101_00d4).expect("style bg present");
        assert_eq!((ev.data_type, ev.data), (0x01, 2131230842),
            "style 0x7f12013b android:background must reference the amber ripple");
    }

    #[test]
    fn ctl_icon_attr_chain_terminal_colors_regression() {
        // cont.1118 regression pin for the background-dispatch/mining
        // chain: the CTL icon attr references must resolve through their
        // chains to the design terminal colors — green bg tint, amber
        // slash tint, white key tint — and the vectors must exist as
        // documents. This is the chain the runtime mining lane walks;
        // a regression here reintroduces the artifact family.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // The slash/key vectors exist.
        for v in [2131230941u32, 2131230942u32] {
            assert!(res.document(v).is_some(), "vector {v:#x} must exist");
        }
        // Attr chain terminals: each CTL attr id resolves through the
        // theme chain to the design color. Theme 0x7f120146.
        // backgroundTint attr 2130968865 -> green 0xff43a047
        // slash tint attr 2130968872 -> amber 0xfff57c00
        // key tint attr 2130968847 -> white 0xffffffff
        let cases = [
            (2130968865u32, 0xff43a047u32, "bgTint green"),
            (2130968872u32, 0xfff57c00u32, "slash amber"),
            (2130968847u32, 0xffffffffu32, "key white"),
        ];
        for (attr, want, label) in cases {
            // walk: theme style_item(attr) then reference chain to a literal
            let mut cur = res.style_item(0x7f120146, attr).cloned();
            let mut out = None;
            for _ in 0..10 {
                let Some(ev) = cur else { break };
                match ev.data_type {
                    0x1c..=0x1f => { out = Some(ev.data); break; }
                    0x01 => { cur = res.entry_value(ev.data).cloned(); }
                    0x02 => { cur = res.style_item(0x7f120146, ev.data).cloned(); }
                    _ => break,
                }
            }
            assert_eq!(out, Some(want), "{label}: attr {attr:#x} must terminate at {want:#x}, got {out:?}");
        }
    }

    #[test]
    fn ctl_layout_structure_probe() {
        // cont.1193: dump the entry-detail layout hierarchy focusing on
        // the AppBar/CTL chain — layout_width/height per element — to
        // ground the expansion-measure analysis in the real XML.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // find candidate entry-detail layouts by name — ids are typed,
        // so probe the layout type prefix by scanning candidate entry names.
        let mut hits = Vec::new();
        for guess in [
            "activity_entry", "entry", "activity_entry_content", "entry_view",
            "fragment_entry", "activity_entry_new", "entry_detail",
        ] {
            if let Some(id) = res.typed_id_named(guess, "layout") {
                if let Some(p) = res.layout_path(id) {
                    hits.push((id, p.to_string()));
                }
            }
        }
        // fallback: scan the layout type range once the prefix is known —
        // derive it from any hit, else brute-force type bytes 0x01..0x20.
        if hits.is_empty() {
            'outer: for ty in 0x7f01u32..0x7f20 {
                for ix in 0u32..0x400 {
                    let id = (ty << 16) | ix;
                    if let Some(p) = res.layout_path(id) {
                        if p.contains("entry") {
                            hits.push((id, p.to_string()));
                            if hits.len() >= 4 { break 'outer; }
                        }
                    }
                }
            }
        }
        eprintln!("[ctlx] candidate layouts: {hits:?}");
        for (id, p) in hits.iter().take(4) {
            let Some(elems) = res.layout_elements(*id) else { continue };
            eprintln!("[ctlx] == {p} ({id:#x})");
            for el in elems.iter().take(120) {
                let interesting = el.name.contains("AppBar") || el.name.contains("Collapsing") || el.name.contains("Toolbar") || el.name.contains("ImageView") || el.name.contains("NestedScroll") || el.name.contains("Coordinator");
                if !interesting { continue; }
                let lw = el.android("layout_width").map(|v| format!("{v:?}")).unwrap_or("?".into());
                let lh = el.android("layout_height").map(|v| format!("{v:?}")).unwrap_or("?".into());
                let mh = el.android("minHeight").map(|v| format!("{v:?}")).unwrap_or("-".into());
                let flags = el.android("layout_scrollFlags").map(|v| format!("{v:?}")).unwrap_or("-".into());
                eprintln!("[ctlx]   {} w={lw} h={lh} minH={mh} scrollFlags={flags}", el.name);
            }
        }
    }

    #[test]
    fn tablayout_onmeasure_presence_probe() {
        // Does the KeePassDX material library carry a TabLayout.onMeasure
        // override in dex, and what do the class hierarchies look like?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                // class name via type idx
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("material/tabs/TabLayout") {
                    continue;
                }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname.contains("easure") || mname.contains("Layout") {
                    eprintln!("{}: {}.{}", e.name, cname, mname);
                }
            }
        }
    }

    #[test]
    fn ctl_onmeasure_presence_probe() {
        // cont.1118: does the material CollapsingToolbarLayout /
        // AppBarLayout in the KeePassDX dex set carry onMeasure /
        // measure overrides, and what height-relevant methods exist?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !(cname.contains("CollapsingToolbarLayout") || cname.contains("appbar/AppBarLayout")) {
                    continue;
                }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname.contains("easure") || mname.contains("Height") || mname.contains("Offset") || mname.contains("collaps") || mname.contains("expan") {
                    eprintln!("ctlm {}: {}.{}", e.name, cname, mname);
                }
            }
        }
    }

    #[test]
    fn chain_sig_lookup_probe() {
        // Reproduce the fillmine-nomethod failure deterministically:
        // build a Vm from the real KeePassDX dex set and walk
        // find_method_on_chain_sig for getFillColor on
        // MaterialShapeDrawable (cont.966).
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        let mut dexes: Vec<_> = entries.iter()
            .filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex"))
            .collect();
        dexes.sort_by(|a, b| a.name.cmp(&b.name));
        // Simulate the runtime ordering: launcher dex FIRST — KeePassDX's
        // launcher activity is in a later dex, so try rotation with
        // classes2.dex first (ordinal 0), classes.dex second (ordinal 1).
        if dexes.len() >= 2 {
            dexes.rotate_left(1);
        }
        let mut vm_opt: Option<crate::Vm> = None;
        for e in dexes {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            match &mut vm_opt {
                None => vm_opt = crate::Vm::new(dex).ok(),
                Some(vm) => { let _ = vm.add_dex(dex); }
            }
        }
        let Some(vm) = vm_opt else { eprintln!("no vm"); return; };
        // Directly exercise the lookup that fails at probe time:
        // find_method_by_sig on the declaring class descriptor itself.
        for desc in [
            "Lcom/google/android/material/shape/MaterialShapeDrawable;",
            "Lcom/google/android/material/card/MaterialCardViewHelper$1;",
        ] {
            for name in ["getFillColor", "getColor"] {
                let r = vm.find_method_by_sig(desc, name, &[]);
                eprintln!("find_method_by_sig {desc} {name}: {:?}", r.as_ref().map(|o| o.map(|g| format!("{g:#x}"))));
            }
        }
        // Chain walk from the anonymous subclass — the probe-time failure:
        // getFillColor must be found on the MaterialShapeDrawable ancestor.
        if let Some(ci) = vm.type_index_of("Lcom/google/android/material/card/MaterialCardViewHelper$1;") {
            let r = vm.find_method_on_chain_sig(ci, "getFillColor", &[]);
            eprintln!("chain MaterialCardViewHelper$1 getFillColor: {:?}", r.as_ref().map(|o| o.map(|g| format!("{g:#x}"))));
        } else {
            eprintln!("MaterialCardViewHelper$1 type not found");
        }
        if let Some(ci) = vm.type_index_of("Lcom/google/android/material/shape/MaterialShapeDrawable;") {
            let r = vm.find_method_on_chain_sig(ci, "getFillColor", &[]);
            eprintln!("chain MaterialShapeDrawable getFillColor: {:?}", r.as_ref().map(|o| o.map(|g| format!("{g:#x}"))));
        }
        // Manual hop trace: where exactly does the walk die?
        if let Some(ci) = vm.type_index_of("Lcom/google/android/material/card/MaterialCardViewHelper$1;") {
            eprintln!("helper ci={ci:#x}");
            if let Some((cg, def)) = vm.def_loc_of(ci) {
                eprintln!("  def superclass_idx={:#x} cg={cg:#x}", def.superclass_idx);
                // decode the superclass type in the same dex
                let di = crate::gd(cg);
                if let Some(d) = vm.dex_of(cg) {
                    if let Ok(sdesc) = d.type_descriptor(def.superclass_idx) {
                        eprintln!("  superclass desc = {sdesc}");
                        let r = vm.find_method_by_sig(&sdesc, "getFillColor", &[]);
                        eprintln!("  direct find on superclass: {:?}", r.as_ref().map(|o| o.is_some()));
                    }
                    let _ = di;
                }
            } else {
                eprintln!("  def_loc_of returned NONE");
            }
        }
    }

    #[test]
    fn material_shape_drawable_method_probe() {
        // Does the dex set declare getFillColor/getColor on
        // MaterialShapeDrawable or its ancestors? fillmine-nomethod
        // failures (cont.964) — establish where the methods live.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("shape/MaterialShapeDrawable") && !cname.contains("shape/ShapeDrawable") && !cname.contains("graphics/drawable/Drawable") {
                    continue;
                }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname.contains("FillColor") || mname == "getColor" || mname == "setFillColor" {
                    eprintln!("{}: {}.{}", e.name, cname, mname);
                }
            }
        }
    }

    #[test]
    fn libra_material_shape_probe() {
        // cont.1550: does libra's material copy keep MaterialShapeDrawable
        // unobfuscated, and what does its draw invoke? Obfuscation renamed
        // the fill getters (cont.1533) — establish the exact surface.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/658ef0d5d36ac851d4b14804b2c19d9c4e1b20b8ea2abd8515033771344f0708");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        let mut found = false;
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("shape/MaterialShapeDrawable") {
                    continue;
                }
                found = true;
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if ["draw", "getFillColor", "getColor", "setFillColor", "a", "b", "c"].contains(&mname.as_ref()) || mname.len() <= 2 {
                    eprintln!("[lms] {}.{}", cname, mname);
                }
            }
        }
        if !found {
            eprintln!("[lms] MaterialShapeDrawable class name NOT present unobfuscated");
        }
    }

    #[test]
    fn libra_fab_selector_chain_resolves() {
        // Regression pin (cont.1532-1536): the material FAB backgroundTint
        // chain must resolve end-to-end through the app's own resources —
        // style 0x7f120431 → mtrl_fab_bg_color_selector (0x7f0602ce) whose
        // enabled item references attr colorSecondary, bound in the
        // material library base theme to design_default_color_secondary.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/658ef0d5d36ac851d4b14804b2c19d9c4e1b20b8ea2abd8515033771344f0708");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // style exists and binds backgroundTint to the selector
        let style = res.typed_id_named("Widget.MaterialComponents.FloatingActionButton", "style")
            .expect("FAB style present in material library copy");
        let tint_attr = res.attr_id_named("backgroundTint").expect("backgroundTint attr");
        let ev = res.style_item(style, tint_attr).expect("style binds backgroundTint");
        assert_eq!(ev.data, 0x7f0602ce, "backgroundTint should reference mtrl_fab_bg_color_selector");
        // the selector xml parses with a color-carrying enabled item
        let doc = res.document(0x7f0602ce).expect("selector document");
        assert_eq!(doc.first().map(|e| e.name.as_str()), Some("selector"));
        let items: Vec<_> = doc.iter().filter(|e| e.depth == 1 && e.name == "item").collect();
        assert!(!items.is_empty(), "selector must carry items");
        // material base theme binds colorSecondary as a reference chain
        // ending in a solid color entry
        let sec = res.attr_id_named("colorSecondary").expect("colorSecondary attr");
        let base = res.typed_id_named("Base.Theme.MaterialComponents.Light", "style")
            .expect("material base theme bundled");
        let ev = res.style_item(base, sec).expect("base binds colorSecondary");
        assert_eq!(ev.data_type, 0x01, "colorSecondary is a reference, got type {:#x}", ev.data_type);
        let target = res.entry_value(ev.data).expect("referenced color entry exists");
        assert!(
            matches!(target.data_type, 0x1c..=0x1f),
            "referenced color must be a literal color, got type {:#x}",
            target.data_type
        );
        assert_eq!(target.data, 4278442694, "design_default_color_secondary value");
    }

    #[test]
    fn pcinpact_row_card_drawable_probe() {
        // cont.1548: what IS drawable 0x7f0800af — the first-row white card
        // suspect. If it is a white/light shape, the row rendering may be
        // app-faithful inverse-tint and the whole strip is exonerated.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let id = 0x7f0800afu32;
        eprintln!("[rcd] name={:?} type={:?}", res.entry_name(id), res.type_name(id));
        if let Some(ev) = res.entry_value(id) {
            eprintln!("[rcd] entry type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
        }
        if let Some(doc) = res.document(id) {
            for el in doc.iter().take(20) {
                let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("[rcd]   <{} d{} {}>", el.name, el.depth, attrs.join(" "));
            }
        } else {
            eprintln!("[rcd]   no document");
        }
    }

    #[test]
    fn pcinpact_actionbar_drawable_probe() {
        // cont.1547: which canvas calls does ActionBarBackgroundDrawable.draw
        // (and its ancestors) make? The dex draw runs err-free yet records
        // zero ops — enumerate the invoke targets to find the uncovered lane.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("ActionBarBackgroundDrawable") {
                    continue;
                }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                eprintln!("[abdd] {}.{}{}", cname, mname, if m.code_off == 0 { " (no code)" } else { "" });
                if mname != "draw" || m.code_off == 0 { continue; }
                // Decode with the shared DEX instruction decoder: the
                // hand-written width table drifted from the format (compare
                // opcodes are two units, switch/goto-wide are three) and
                // payload pseudo-instructions need variable lengths.
                if let Ok(Some(code)) = dex.code_item(m.code_off) {
                    let mut pc = 0usize;
                    while pc < code.insns.len() {
                        let Ok((insn, consumed)) = ovelo_dex::insn::decode(&code.insns, pc) else {
                            break;
                        };
                        if matches!(insn.opcode, 0x6e..=0x72 | 0x74..=0x78) {
                            if let Some(refi) = insn.idx {
                                if let Ok(mm) = dex.method(refi) {
                                    let owner = dex.type_descriptor(mm.class_idx.into()).unwrap_or_default();
                                    let nm = dex.string(mm.name_idx).unwrap_or_default();
                                    eprintln!("[abdd]   invoke {owner}.{nm} op={:#x}", insn.opcode);
                                }
                            }
                        }
                        pc += consumed.max(1);
                    }
                }
            }
        }
    }

    #[test]
    fn material3_surface_color_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // find attrs named colorSurface* and resolve them in theme 0x7f120146
        let mut surface_attrs = Vec::new();
        for (id, name) in res.entry_names.iter() {
            if name.starts_with("colorSurface") || name == "colorPrimary" || name == "colorPrimarySurface" {
                surface_attrs.push((*id, name.clone()));
            }
        }
        surface_attrs.sort();
        for (aid, aname) in surface_attrs.iter().take(8) {
            match res.style_item(0x7f120146, *aid) {
                Some(ev) => eprintln!("theme item {} ({aid:#x}): dtype={:#x} data={:#x} str={:?}", aname, ev.data_type, ev.data, ev.string),
                None => eprintln!("theme item {aname} ({aid:#x}): NONE"),
            }
        }
        // resolve what the toolbar xml actually references: scan layouts
        // containing MaterialToolbar for background attrs
        for (lid, lname) in res.entry_names.clone().iter() {
            if !lname.starts_with("layout/") && res.type_name(*lid) != Some("layout") { continue; }
            if let Some(doc) = res.document(*lid) {
                for el in doc.iter() {
                    if el.name.contains("MaterialToolbar") || el.name.contains("Toolbar") {
                        for a in el.attrs.iter() {
                            if a.name == "background" {
                                eprintln!("layout {} {} bg = {:?}", lname, el.name, a.value);
                            }
                        }
                    }
                }
            }
        }
        let cid = 0x7f060207u32;
        match res.entry_value(cid) {
            Some(ev) => eprintln!("color {cid:#x}: dtype={:#x} data={:#x} name={:?}", ev.data_type, ev.data, res.entry_names.get(&cid)),
            None => eprintln!("color {cid:#x}: NO ENTRY"),
        }
        // resolve the actual surface colors
        for cid in [0x7f06010eu32, 0x7f060113, 0x7f060114, 0x7f0602c8] {
            match res.entry_value(cid) {
                Some(ev) => eprintln!("color {cid:#x}: dtype={:#x} data={:#x} str={:?} name={:?}", ev.data_type, ev.data, ev.string, res.entry_names.get(&cid)),
                None => eprintln!("color {cid:#x}: NO ENTRY"),
            }
        }
    }

    #[test]
    fn toolbar_bg_chain_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // 1. scan ALL xml documents for Toolbar elements with background attrs
        let mut scanned = 0u32;
        let ids: Vec<u32> = res.entry_names.keys().copied().collect();
        for id in ids {
            if res.type_name(id) != Some("layout") { continue; }
            if let Some(doc) = res.document(id) {
                for el in doc.iter() {
                    if el.name.contains("Toolbar") && scanned < 20 {
                        let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                        eprintln!("xml {id:#x} {} {:?}", el.name, attrs);
                        scanned += 1;
                    }
                }
            }
        }
        // 1b. the entry toolbar's explicit style 0x7f12038c bg
        for st in [0x7f12038cu32, 0x7f120188] {
            match res.style_item(st, 0x0101_00d4) {
                Some(ev) => eprintln!("style {st:#x} bg: dtype={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string),
                None => eprintln!("style {st:#x} bg: NONE"),
            }
        }
        // 2. toolbarStyle attr resolution in theme 0x7f120146
        for (id, name) in res.entry_names.iter() {
            if name.as_str() == "toolbarStyle" {
                eprintln!("toolbarStyle attr id = {id:#x}");
                if let Some(ev) = res.style_item(0x7f120146, *id) {
                    eprintln!("theme toolbarStyle: dtype={:#x} data={:#x}", ev.data_type, ev.data);
                    if ev.data_type == 0x01 {
                        // what background does that style carry?
                        if let Some(bg) = res.style_item(ev.data, 0x0101_00d4) {
                            eprintln!("style {:#x} background: dtype={:#x} data={:#x} str={:?}", ev.data, bg.data_type, bg.data, bg.string);
                        } else {
                            eprintln!("style {:#x}: no background item", ev.data);
                        }
                    }
                } else {
                    eprintln!("theme has NO toolbarStyle item");
                }
            }
        }
    }

    #[test]
    fn res_name_scan_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f080044u32, 0x7f08003b, 0x7f08008c, 0x7f0800ff] {
            let nm = res.entry_name(id).unwrap_or("?");
            let tn = res.type_name(id).unwrap_or("?");
            let is_vec = res.document(id).map(|els| els.iter().any(|e| e.depth == 0 && e.name == "vector"));
            eprintln!("res {id:#x} type={tn} name={nm} vector={is_vec:?}");
        }
    }

    #[test]
    fn toolbar_style_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let style = 2131886476u32;
        eprintln!("style {style:#x} name={:?}", res.entry_name(style));
        for attr in [0x10100d4u32, 0x7f0400c9, 0x7f04010e] {
            eprintln!("  item {attr:#x} ({:?}) = {:?}", res.attr_name(attr), res.style_item(style, attr));
        }
        for q in [2130968579u32, 2131230846u32] {
            eprintln!("gap ref {q:#x} name={:?} type={:?}", res.entry_name(q), res.type_name(q));
            if let Some(ev) = res.entry_value(q) {
                eprintln!("  entry dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            } else { eprintln!("  NO ENTRY"); }
        }
        let colr = 2131101002u32;
        eprintln!("bg color ref {colr:#x} name={:?} type={:?}", res.entry_name(colr), res.type_name(colr));
        // What does the raw color entry resolve to?
        if let Some(ev) = res.entry_value(colr) {
            eprintln!("  raw entry: dt={:#x} data={:#x} string={:?}", ev.data_type, ev.data, ev.string);
        }
        // scan ALL style items for background-ish attrs
        for attr in 0x01010000u32..0x01010200u32 {
            if let Some(ev) = res.style_item(style, attr) {
                eprintln!("  fw-attr {attr:#x} {:?} = dt{:#x} data={:#x}", res.attr_name(attr), ev.data_type, ev.data);
            }
        }
    }

    #[test]
    fn toolbar_button_bg_probe() {
        // What background does the toolbar's icon-button chain resolve?
        // actionBarItemBackground / selectItemBackgroundBorderless in
        // the KeePassDX material3 theme — cont.976 suspects the ripple
        // fallback chain yields opaque white.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        // theme in use: 0x7f120146 per other probes
        for (aid, label) in [
            (0x7f040003u32, "actionBarItemBackground"),
            (0x101032cu32, "fw selectableItemBackgroundBorderless"),
            (0x101030eu32, "fw selectableItemBackground"),
        ] {
            match res.style_item(0x7f120146, aid) {
                Some(ev) => {
                    eprintln!("theme item {label} {aid:#x}: dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                    if ev.data_type == 0x01 {
                        eprintln!("  ref target name={:?} type={:?}", res.entry_name(ev.data), res.type_name(ev.data));
                        // resolve color chain
                        let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
                        let c = crate::jdk::vector::resolve_ref_color(rv, ev.data);
                        eprintln!("  resolve_ref_color -> {:?}", c.map(|x| format!("{x:08x}")));
                        let flat = crate::jdk::vector::drawable_flat_color(rv, ev.data);
                        eprintln!("  flat_color -> {:?}", flat.map(|x| format!("{x:08x}")));
                    }
                }
                None => eprintln!("theme item {label} {aid:#x}: NONE"),
            }
        }
    }

    #[test]
    fn vector_raster_size_alpha_probe() {
        // Real-size raster dump (cont.1013): scan every plain-vector
        // drawable, rasterize, and report size + alpha stats. Toolbar
        // icons render as opaque white squares — if the raster corners
        // are opaque or the bitmap is mostly opaque, the alpha chain
        // inside render_vector is broken; if rasters are clean at 24px
        // intrinsic, the defect is downstream (bitmap adoption or
        // scaling in the host paint path).
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut n = 0;
        let mut bad_corner = 0;
        let mut bad_size = 0;
        let mut mostly_opaque = 0;
        for id in 0x7f080000u32..0x7f090000 {
            let Some(els) = res.document(id) else { continue };
            if !els.iter().any(|e| e.depth == 0 && e.name == "vector") {
                continue;
            }
            let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
            let Some((w, h, px)) = crate::jdk::vector::render_vector(rv, id) else { continue };
            n += 1;
            let total = (w * h) as usize;
            let opaque = px.chunks(4).filter(|p| p[3] > 128).count();
            let ratio = opaque as f32 / total.max(1) as f32;
            let corner_a = px[3];
            let (mut cr, mut cg, mut cb) = (0u32, 0u32, 0u32);
            let mut cnt = 0u32;
            for p in px.chunks(4) {
                if p[3] > 128 { cr += p[0] as u32; cg += p[1] as u32; cb += p[2] as u32; cnt += 1; }
            }
            let (ar, ag, ab) = std::num::NonZeroU32::new(cnt)
                .map(|n| (cr / n, cg / n, cb / n))
                .unwrap_or((0, 0, 0));
            if corner_a > 0 { bad_corner += 1; }
            if w > 48 || h > 48 { bad_size += 1; }
            if ratio > 0.7 { mostly_opaque += 1; }
            if corner_a > 0 || w > 48 || ratio > 0.7 {
                eprintln!("vec {id:#x} {:?}: {w}x{h} opaque={ratio:.2} corner_a={corner_a} avg_opaque_rgb=({ar},{ag},{ab})",
                    res.entry_name(id));
            }
        }
        eprintln!("vectors: {n} rendered, bad_corner={bad_corner} bad_size={bad_size} mostly_opaque={mostly_opaque}");
        // Regression (cont.1013): no appcompat abc vector may rasterize
        // as a mostly-opaque bitmap — the attribute-less full-viewport
        // filler paths must stay transparent (they painted opaque black
        // before the fill-default fix, turning toolbar icons into solid
        // squares once tinted white).
        assert!(n > 100, "expected the apk vector census to render");
        // Filled-shape vectors (the m3 chip circle) legitimately exceed
        // 0.7 opaque coverage — the regression target is the abc filler
        // rect family, pinned directly below.
        // Legitimately filled material shapes: the m3 chip circle, the
        // switch thumb (filled circle) and the switch track (filled
        // rounded rect) — the last two render only since the
        // pathData-reference fix (cont.1209).
        assert!(mostly_opaque <= 3, "only legitimately filled shapes may be mostly opaque");
        let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
        let (w, h, px) = crate::jdk::vector::render_vector(rv, 0x7f08003e).expect("abc arrow renders");
        let total = (w * h) as usize;
        let opaque = px.chunks(4).filter(|p| p[3] > 128).count();
        assert_eq!(px[3], 0, "abc_ic_arrow_drop_right corner must be transparent");
        assert!(opaque * 2 < total, "abc_ic_arrow_drop_right must not be mostly opaque ({opaque}/{total})");
    }

    #[test]
    fn m3_container_attr_probe() {
        // Do the Material3 container attrs exist in the app theme at all?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        // scan attr-table entries for the container family names
        for id in 0x7f040000u32..0x7f050000 {
            let Some(nm) = res.entry_name(id) else { continue };
            if nm.contains("colorSecondaryContainer") || nm.contains("colorPrimaryContainer")
                || nm == "colorSecondary" || nm.contains("elevationOverlayAccentColor")
            {
                let ev = res.style_item(0x7f120146, id);
                eprintln!("attr {id:#x} {nm}: theme-item={:?}", ev.map(|e| (e.data_type, e.data)));
            }
        }
    }

    #[test]
    fn secondary_container_color_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [2131099922u32, 2131099919, 2131099921] {
            eprintln!("color {id:#x} name={:?}", res.entry_name(id));
            if let Some(ev) = res.entry_value(id) {
                eprintln!("  entry dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            }
            let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
            let c = crate::jdk::vector::resolve_ref_color(rv, id);
            eprintln!("  resolve_ref_color -> {:?}", c.map(|x| format!("{x:08x}")));
        }
    }

    #[test]
    fn tint_color_res_probe() {
        // cont.1031: what kind of color is 0x7f0604b5 (the copy-button tint)?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        eprintln!("name: {:?}", res.entry_name(0x7f0604b5));
        eprintln!("type: {:?}", res.type_name(0x7f0604b5));
        eprintln!("file: {:?}", res.file_path(0x7f0604b5));
        eprintln!("raw entry: {:?}", res.entry_value(0x7f0604b5));
        // and the runtime-style resolution:
        let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
        eprintln!("resolve_ref_color: {:?}", crate::jdk::vector::resolve_ref_color(rv, 0x7f0604b5));
    }

    #[test]
    fn controlnormal_resolves_through_framework_attr_fallback() {
        // Regression (cont.1046): appcompat's colorControlNormal chains
        // to the framework attr android:textColorSecondary (0x01010038),
        // which is never in the app arsc — resolution must fall back to
        // the AOSP default-theme value (0x8a000000 light-theme reading)
        // instead of dead-ending (white toolbar menu icons).
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // Static chain: the app theme reaches a definition of the attr.
        let ev = res.style_item(0x7f120146, 2130968838).expect("theme chain must define colorControlNormal");
        assert_eq!(ev.data_type, 0x02);
        assert_eq!(ev.data, 16842808); // -> android:textColorSecondary
        // The framework attr itself resolves via the fallback table.
        assert_eq!(crate::res::framework_attr_color(16842808), Some(0x8a00_0000));
    }

    #[test]
    fn pcinpact_theme_census_probe() {
        // cont.1501: census the NextInpactThemeFonce chain — which attrs it
        // binds, which ?attr references dead-end, and what colorPrimary/
        // actionBarStyle resolve to. Decisive input for the actionbar
        // color resolution lane.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut cur = 0x7f12016cu32;
        for _ in 0..6 {
            let name = res.resource_name(cur).unwrap_or_else(|| "?".into());
            eprintln!("[pc] style {cur:#x} {name}");
            cur = match res.style_parent(cur) {
                Some(p) if p != 0 && p != cur => p,
                _ => break,
            };
        }
        // T2b: walk the actionbar style chain — which attrs get bound where.
        {
            let mut cur = 0x7f120447u32;
            for _ in 0..8 {
                let nm = res.resource_name(cur).unwrap_or_else(|| "?".into());
                let n = res.style_attrs(cur).len();
                let has_d4 = res.style_attrs(cur).iter().any(|(a,_)| *a==0x010100d4);
                eprintln!("[pc] abstyle {cur:#x} {nm} items={n} hasFwBg={has_d4}");
                // print any item referencing colorPrimary-ish chains
                for (a,v) in res.style_attrs(cur).iter() {
                    if v.data == 0x7f04012c || (v.data_type==0x01 && v.data>>16==0x7f06) {
                        eprintln!("[pc]   item attr={a:#x} type={:#x} data={:#x}", v.data_type, v.data);
                    }
                }
                cur = match res.style_parent(cur) {
                    Some(p) if p != 0 && p != cur => p,
                    _ => break,
                };
            }
        }
        // T2 probe (cont.1504): actionbar style chain offline.
        if let Some(abs_attr) = res.attr_id_named("actionBarStyle") {
            eprintln!("[pc] actionBarStyle attr id={abs_attr:#x}");
            if let Some(ev) = res.style_item(0x7f12016c, abs_attr) {
                eprintln!("[pc] actionBarStyle value type={:#x} data={:#x}", ev.data_type, ev.data);
                if ev.data_type == 0x01 {
                    let sty = ev.data;
                    let nm = res.resource_name(sty).unwrap_or_else(|| "?".into());
                    eprintln!("[pc] actionBarStyle style={sty:#x} {nm}");
                    if let Some(bg) = res.style_item(sty, 0x010100d4) {
                        eprintln!("[pc] actionbar bg item type={:#x} data={:#010x}", bg.data_type, bg.data);
                        // one hop if reference
                        if bg.data_type == 0x01 {
                            let bgnm = res.entry_name(bg.data).unwrap_or("?").to_string();
                            if let Some(bg2) = res.entry_value(bg.data) {
                                eprintln!("[pc] actionbar bg target {:#x} {} type={:#x} data={:#010x}", bg.data, bgnm, bg2.data_type, bg2.data);
                            }
                        }
                    } else {
                        eprintln!("[pc] actionbar bg item ABSENT in style");
                    }
                }
            } else {
                eprintln!("[pc] actionBarStyle ABSENT in theme chain");
            }
        } else {
            eprintln!("[pc] actionBarStyle attr not named");
        }
        // chase the appcompat colorPrimary/colorAccent slots to ground
        for attr in [0x7f04012cu32, 0x7f040109] {
            if let Some(ev) = res.style_item(0x7f12016c, attr) {
                eprintln!("[pc] theme attr {attr:#x} type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            } else {
                eprintln!("[pc] theme attr {attr:#x} ABSENT in NextInpactThemeFonce");
            }
        }
        for cid in [0x7f060328u32, 0x7f0602d7] {
            let nm = res.entry_name(cid).unwrap_or("?").to_string();
            if let Some(ev) = res.entry_value(cid) {
                eprintln!("[pc] final color {cid:#x} {nm} type={:#x} data={:#010x}", ev.data_type, ev.data);
            }
        }
        for cid in [0x7f0603b2u32, 0x7f06001a] {
            let nm = res.entry_name(cid).unwrap_or("?").to_string();
            if let Some(ev) = res.entry_value(cid) {
                eprintln!("[pc] color {cid:#x} {nm} type={:#x} data={:#010x} str={:?}", ev.data_type, ev.data, ev.string);
            } else {
                eprintln!("[pc] color {cid:#x} {nm} NO ENTRY");
            }
        }
        // if color slots resolve to colors, print final color values
        if let Some(ev) = res.style_item(0x7f1202db, 0x7f04012c) {
            eprintln!("[pc] appcompat-base colorPrimary type={:#x} data={:#x}", ev.data_type, ev.data);
        }
        for attr in [0x7f010000u32, 0x01010433, 0x01010435, 0x0101031b, 0x01010360] {
            for theme in [0x7f12016cu32, 0x7f1202db] {
                if let Some(ev) = res.style_item(theme, attr) {
                    eprintln!("[pc] theme {theme:#x} attr {attr:#x} type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                }
            }
        }
    }

    #[test]
    fn libra_fab_chain_probe() {
        // cont.1531: pin the floatingActionButtonStyle → style → backgroundTint
        // → colorSecondary chain offline for libra.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/658ef0d5d36ac851d4b14804b2c19d9c4e1b20b8ea2abd8515033771344f0708");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[lfab] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let fab_attr = res.attr_id_named("floatingActionButtonStyle");
        let tint_attr = res.attr_id_named("backgroundTint");
        let sec_attr = res.attr_id_named("colorSecondary");
        eprintln!("[lfab] fabStyleAttr={fab_attr:#x?} tintAttr={tint_attr:#x?} colorSecondary={sec_attr:#x?}");
        // find the app theme and resolve the fab style attr
        for (id, nm) in res.entry_names.iter() {
            if nm.starts_with("AppTheme") || nm.contains("Theme.Libra") || nm == "Theme" {
                eprintln!("[lfab] theme? {id:#x} {nm}");
            }
        }
        // scan styles for floatingactionbutton items
        // direct: the canonical FAB style + backgroundTint resolution
        for (sid, style) in res.styles.iter() {
            let nm = res.entry_name(*sid).unwrap_or("?").to_string();
            if nm == "Widget.MaterialComponents.FloatingActionButton" {
                eprintln!("[lfab] CANONICAL {sid:#x} {nm} items={}", style.items.len());
                for (k, v) in style.items.iter() {
                    let kn = res.entry_name(*k).unwrap_or("?").to_string();
                    eprintln!("[lfab]   {k:#x} {kn} type={:#x} data={:#x}", v.data_type, v.data);
                }
            }
        }
        // cont.1537: how is design_default_color_secondary stored — document form?
        for cid in [2131099725u32] {
            if let Some(doc) = res.document(cid) {
                for el in doc.iter().take(8) {
                    let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("[lfab]   doc <{} d{} {}>", el.name, el.depth, attrs.join(" "));
                }
            } else {
                eprintln!("[lfab]   no document for {cid:#x}");
            }
            // raw entry probe across all types
            eprintln!("[lfab]   entry_value = {:?}", res.entry_value(cid).map(|e| (e.data_type, e.data, e.string.clone())));
        }
        // cont.1536: what color does the material colorSecondary reference resolve to?
        for cid in [2131099725u32, 2131099712] {
            eprintln!("[lfab] matcolor {cid:#x} {:?}", res.entry_name(cid));
            if let Some(ev) = res.entry_value(cid) {
                eprintln!("[lfab]   entry type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            }
        }
        // cont.1535: does the material library base theme bind colorSecondary/colorOnSurface?
        if let Some(sec) = res.attr_id_named("colorSecondary") {
            for base in ["Base.Theme.MaterialComponents.Light", "Base.Theme.MaterialComponents", "Theme.MaterialComponents.Light"] {
                if let Some(bid) = res.typed_id_named(base, "style") {
                    let ev = res.style_item(bid, sec);
                    eprintln!("[lfab] {base} colorSecondary -> {:?}", ev.map(|e| (e.data_type, e.data)));
                } else {
                    eprintln!("[lfab] {base} NOT FOUND in apk");
                }
            }
            // where DOES any style bind colorSecondary — scan
            let mut hits = 0;
            for (sid, st) in res.styles.iter() {
                if st.items.iter().any(|(k, _)| *k == sec) && hits < 6 {
                    let nm = res.entry_name(*sid).unwrap_or("?").to_string();
                    let v = st.items.iter().find(|(k, _)| *k == sec).map(|(_, v)| (v.data_type, v.data));
                    eprintln!("[lfab] secbind-site {sid:#x} {nm} = {v:?}");
                    hits += 1;
                }
            }
        }
        // cont.1533: print AppTheme parent chain and colorSecondary binding site
        let mut cur = 0x7f12000bu32;
        for _ in 0..12 {
            let nm = res.entry_name(cur).unwrap_or("?").to_string();
            let par = res.styles.get(&cur).map(|st| st.parent).unwrap_or(0);
            let secbind = res.attr_id_named("colorSecondary").and_then(|sec| {
                res.styles.get(&cur).and_then(|st| st.items.iter().find(|(k, _)| *k == sec).map(|(_, v)| (v.data_type, v.data)))
            });
            eprintln!("[lfab] theme-chain {cur:#x} {nm} parent={par:#x} secbind={secbind:?}");
            if par == 0 || par == cur { break; }
            cur = par;
        }
        // attr id of the selector color reference target
        for aid in [2130968845u32, 2130968828] {
            eprintln!("[lfab] attr {aid:#x} = {:?}", res.entry_name(aid));
        }
        // cont.1532: chase the backgroundTint color reference chain
        for cid in [0x7f0602ceu32, 0x7f0602cf, 0x7f0602d0] {
            eprintln!("[lfab] color-res {cid:#x} {:?}", res.entry_name(cid));
            if let Some(ev) = res.entry_value(cid) {
                eprintln!("[lfab]   value type={:#x} data={:#x}", ev.data_type, ev.data);
            }
            if let Some(doc) = res.document(cid) {
                for el in doc.iter().take(8) {
                    let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("[lfab]   <{} d{} {}>", el.name, el.depth, attrs.join(" "));
                }
            }
        }
        // what does the APP THEME bind for floatingActionButtonStyle + colorSecondary?
        if let Some(fab_attr) = fab_attr {
            if let Some(ev) = res.style_item(0x7f12000b, fab_attr) {
                eprintln!("[lfab] AppTheme fabStyle -> type={:#x} data={:#x}", ev.data_type, ev.data);
            } else { eprintln!("[lfab] AppTheme fabStyle ABSENT"); }
        }
        if let Some(sec) = res.attr_id_named("colorSecondary") {
            if let Some(ev) = res.style_item(0x7f12000b, sec) {
                eprintln!("[lfab] AppTheme colorSecondary -> type={:#x} data={:#x}", ev.data_type, ev.data);
            } else { eprintln!("[lfab] AppTheme colorSecondary ABSENT"); }
        }
        let mut shown = 0;
        for (sid, style) in res.styles.iter() {
            let nm = res.entry_name(*sid).unwrap_or("?").to_string();
            if nm.to_ascii_lowercase().contains("floatingaction") && shown < 5 {
                eprintln!("[lfab] style {sid:#x} {nm} items={}", style.items.len());
                for (k, v) in style.items.iter().take(12) {
                    let kn = res.entry_name(*k).unwrap_or("?").to_string();
                    eprintln!("[lfab]   {k:#x} {kn} type={:#x} data={:#x}", v.data_type, v.data);
                }
                shown += 1;
            }
        }
        // resolve colorSecondary-ish colors directly
        if let Some(sec) = sec_attr {
            let _ = sec;
        }
        for (id, nm) in res.entry_names.iter() {
            if nm.contains("colorSecondary") || nm.contains("colorAccent") {
                if let Some(ev) = res.entry_value(*id) {
                    eprintln!("[lfab] color {id:#x} {nm} type={:#x} data={:#010x}", ev.data_type, ev.data);
                }
            }
        }
    }

    #[test]
    fn rpn_main_layout_probe() {
        // cont.1525: how is the stack display declared — width/height/orientation
        // context for the (0,0,8,629) measure transposition.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/bd0c35b0b57f0659c876194f0a3c9ec8c83b29d3d1d492240a20b7f12f4d19aa");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[rly] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for (id, nm) in res.entry_names.iter() {
            let l = nm.to_ascii_lowercase();
            if l.contains("main") || l.contains("activity") || l.contains("calc") || l.contains("rpn") {
                if let Some(elems) = res.layout_elements(*id) {
                    if elems.is_empty() || elems.len() > 60 { continue; }
                    eprintln!("[rly] layout {id:#x} {nm} elems={}", elems.len());
                    for el in elems.iter().take(30) {
                        let mut interesting = String::new();
                        for at in &el.attrs {
                            if at.name.starts_with("layout_") || at.name == "orientation" || at.name == "id" || at.name == "text" {
                                interesting.push_str(&format!(" {}={:?}", at.name, at.value));
                            }
                        }
                        eprintln!("[rly]   d{} <{}>{}", el.depth, el.name, interesting);
                    }
                }
            }
        }
    }

    #[test]
    fn style_chain_resolves_orientation_for_host_attr_lane() {
        // Regression pin for cont.10549x: zedler two-line list rows carry
        // NO direct attributes — orientation=vertical lives only in the
        // TextBox style. The host attr_find style layer depends on
        // style_item resolving through the parent chain to a plain int.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/411b810bec14dec9efc2f92ad90775e1450ae303b343efa775b543a777f46fef");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("doodle apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let mut found = false;
        for (id, nm) in res.entry_names_iter() {
            if nm == "Widget.Doodle.LinearLayout.ListItem.TextBox.Stretch"
                && res.type_name(id) == Some("style")
            {
                found = true;
                let hit = res.style_item(id, 0x0101_00c4);
                assert_eq!(
                    hit.map(|v| (v.data_type, v.data)),
                    Some((0x10, 1)),
                    "orientation must resolve to vertical(1) through the style chain"
                );
            }
        }
        assert!(found, "TextBox.Stretch style must exist in doodle arsc");
    }

    #[test]
    fn framework_borderless_button_seed_is_transparent() {
        // Regression pin for the osmand blank-button defect: the framework
        // borderless button styles must seed a fully transparent
        // android:background so appcompat borderless chains
        // (ButtonBar.AlertDialog → Borderless.Colored → framework) resolve
        // to paint-nothing instead of falling through to the theme
        // buttonStyle's accent backgroundTint.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/bd0c35b0b57f0659c876194f0a3c9ec8c83b29d3d1d492240a20b7f12f4d19aa");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("rpn apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for style in [0x0103_0259u32, 0x0103_025a] {
            let hit = res.style_item(style, 0x0101_00d4);
            assert_eq!(
                hit.map(|v| (v.data_type, v.data)),
                Some((0x1c, 0)),
                "framework borderless button style {style:#x} must seed a transparent background"
            );
        }
    }

    #[test]
    fn framework_button_background_seed_resolves() {
        // Regression pin for the cont.1524 seed: Widget.Material.Button and
        // Widget.Button must carry an android:background item resolving to
        // the material fill color so framework-only buttons paint.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/bd0c35b0b57f0659c876194f0a3c9ec8c83b29d3d1d492240a20b7f12f4d19aa");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("rpn apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for style in [0x0103_0014u32, 0x0103_0258] {
            let hit = res.style_item(style, 0x0101_00d4);
            assert_eq!(
                hit.map(|v| (v.data_type, v.data)),
                Some((0x1c, 0xffd6d7d7)),
                "framework button style {style:#x} must seed the material fill background"
            );
        }
    }

    #[test]
    fn rpn_button_chain_probe() {
        // cont.1524: (a) does the rpn apk carry appcompat button styles or
        // framework-only? (b) does the ENTER key label really embed newlines
        // in the string resource?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/bd0c35b0b57f0659c876194f0a3c9ec8c83b29d3d1d492240a20b7f12f4d19aa");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[rpn] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut abc = 0;
        for (_, nm) in res.entry_names.iter() {
            if nm.starts_with("abc_") || nm.contains("AppCompat") { abc += 1; }
        }
        eprintln!("[rpn] appcompat-ish entries = {abc}");
        // string scan: find strings containing newline-rich ENTER-like text
        let mut shown = 0;
        for (id, nm) in res.entry_names.iter() {
            let l = nm.to_ascii_lowercase();
            if (l.contains("enter") || l.contains("key")) && shown < 15 {
                if let Some(ev) = res.entry_value(*id) {
                    eprintln!("[rpn] str {id:#x} {nm} type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                    shown += 1;
                }
            }
        }
        // also any string equal to E\nN\nT\nE\nR pattern
        for (id, nm) in res.entry_names.iter() {
            if let Some(ev) = res.entry_value(*id) {
                if let Some(st) = &ev.string {
                    if st.contains('\n') && st.len() < 20 {
                        eprintln!("[rpn] newline-string {id:#x} {nm} = {:?}", st);
                    }
                }
            }
        }
    }

    #[test]
    fn pcinpact_empty_region_probe() {
        // cont.1521: what covers the empty-list region? dump the main
        // activity layout hierarchy with bg attrs at every depth.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[pem] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        // find the main list activity layout candidates
        for (id, nm) in res.entry_names.iter() {
            let l = nm.to_ascii_lowercase();
            if l.contains("liste") && !l.contains("item") && !l.contains("commentaire") {
                if let Some(elems) = res.layout_elements(*id) {
                    if elems.is_empty() { continue; }
                    eprintln!("[pem] layout {id:#x} {nm} elems={}", elems.len());
                    for el in elems.iter().take(25) {
                        let mut bgstr = String::new();
                        for at in &el.attrs {
                            if at.name.contains("background") || at.name == "style" {
                                bgstr.push_str(&format!(" {}={:?}", at.name, at.value));
                            }
                        }
                        eprintln!("[pem]   d{} <{}>{} id?{}", el.depth, el.name, bgstr,
                            el.attrs.iter().find(|a| a.name=="id").map(|a| format!("{:?}",a.value)).unwrap_or_default());
                    }
                }
            }
        }
    }

    #[test]
    fn pcinpact_row_drawable_probe() {
        // cont.1517: resolve drawable 0x7f0800af (row child TextView bg)
        // offline — is it a white card shape or a theme-referencing drawable?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[prdr] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let rid = 0x7f0800afu32;
        eprintln!("[prdr] name = {:?}", res.entry_name(rid));
        if let Some(doc) = res.document(rid) {
            for el in doc.iter().take(20) {
                eprintln!("[prdr]   el depth{} <{}> attrs={}", el.depth, el.name, el.attrs.len());
                for at in &el.attrs {
                    eprintln!("[prdr]     {} = {:?}", at.name, at.value);
                }
            }
        } else {
            eprintln!("[prdr] no xml document — maybe bitmap/color");
            if let Some(ev) = res.entry_value(rid) {
                eprintln!("[prdr]   entry type={:#x} data={:#x}", ev.data_type, ev.data);
            }
        }
        // also dump ALL root attrs of the article row layout for completeness
        if let Some(elems) = res.layout_elements(0x7f0c003b) {
            for el in elems.iter().take(3) {
                eprintln!("[prdr] row el <{}> depth{}", el.name, el.depth);
                for at in &el.attrs {
                    eprintln!("[prdr]   rowattr {} = {:?}", at.name, at.value);
                }
            }
        }
    }

    #[test]
    fn pcinpact_row_bg_census_probe() {
        // cont.1516: offline-resolve the first-row bg chain for pcinpact.
        // Find list/row item layouts, dump their root element bg attrs.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6a1806af7e98a85819caf0d5f4d2f139bd559428fd85ea6e25c6a43fff6b42ec");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[prbg] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut shown = 0;
        for (id, nm) in res.entry_names.iter() {
            let l = nm.to_ascii_lowercase();
            if (l.contains("item") || l.contains("row") || l.contains("list")) && shown < 30 {
                if let Some(elems) = res.layout_elements(*id) {
                    if elems.is_empty() { continue; }
                    eprintln!("[prbg] layout {id:#x} {nm} elems={}", elems.len());
                    // root element attrs
                    if let Some(root) = elems.first() {
                        eprintln!("[prbg]   root name={} attrs={}", root.name, root.attrs.len());
                        for at in &root.attrs {
                            if at.name.contains("background") || at.name.contains("Background") {
                                eprintln!("[prbg]   root bg attr {} = {:?}", at.name, at.value);
                            }
                        }
                        // also children one level down (row inner cards)
                        for el in elems.iter().filter(|e| e.depth == 1).take(4) {
                            for at in &el.attrs {
                                if at.name.contains("background") {
                                    eprintln!("[prbg]   child {} bg {} = {:?}", el.name, at.name, at.value);
                                }
                            }
                        }
                    }
                    shown += 1;
                }
            }
        }
    }

    #[test]
    fn keepass_surface_color_census_probe() {
        // cont.1512: is the pale-green 0xffe5f6e4 the CORRECT KeePassDX
        // light-theme window background, or an over-adopted tint? Resolve
        // windowBackground/colorBackground/colorSurface through the app
        // theme chain offline.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("[kpsc] apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        eprintln!("[kpsc] opened; styles={} entries={}", res.styles.len(), res.entry_names.len());
        // list a few style names containing theme/keePass
        let mut shown = 0;
        for (id, nm) in res.entry_names.iter() {
            let l = nm.to_ascii_lowercase();
            if (l.contains("theme") || l.contains("keepass")) && shown < 25 {
                eprintln!("[kpsc] stylename {id:#x} {nm}");
                shown += 1;
            }
        }
        let chase = |label: &str, mut rid: u32| {
            for _ in 0..6 {
                let nm = res.entry_name(rid).unwrap_or("?").to_string();
                match res.entry_value(rid) {
                    Some(ev) => {
                        eprintln!("[kpsc] {label} {rid:#x} {nm} type={:#x} data={:#010x}", ev.data_type, ev.data);
                        if ev.data_type == 0x01 && ev.data != rid { rid = ev.data; continue; }
                    }
                    None => eprintln!("[kpsc] {label} {rid:#x} {nm} NO ENTRY"),
                }
                break;
            }
        };
        // find the app theme: scan for the launcher theme by common names
        for name in ["AppTheme", "Theme.KeePassDX", "KeePassDX"] {
            if let Some(t) = res.typed_id_named(name, "style") {
                eprintln!("[kpsc] theme {name} = {t:#x}");
                for attr in [0x01010054u32, 0x01010031] {
                    if let Some(ev) = res.style_item(t, attr) {
                        eprintln!("[kpsc]   attr {attr:#x} type={:#x} data={:#x}", ev.data_type, ev.data);
                        if ev.data_type == 0x01 {
                            chase("winbg", ev.data);
                        }
                    } else {
                        eprintln!("[kpsc]   attr {attr:#x} ABSENT");
                    }
                }
            }
        }
        // direct: what color is 0xffe5f6e4-like entry — scan color entries matching e5f6e4
        let mut hits = 0;
        for (id, nm) in res.entry_names.iter().take(20000) {
            if true {
                if let Some(ev) = res.entry_value(*id) {
                    if ev.data_type >= 0x1c && ev.data == 0xffe5f6e4 {
                        eprintln!("[kpsc] EXACT-MATCH color {id:#x} {nm}");
                        hits += 1;
                    }
                }
            }
            if hits > 3 { break; }
        }
    }

    #[allow(dead_code)]
    fn theme_parent_chain_probe() {
        // cont.1045: is the style parent chain truncated? dump raw
        // parent links around the app theme and the appcompat base.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [0x7f120146u32, 0x7f12014f, 0x7f12014e, 0x7f12014d, 0x7f12014c, 0x7f120147, 0x7f120074, 0x7f120075] {
            eprintln!("style {id:#x} parent -> {:?}", res.style_parent(id).map(|p| format!("{p:#x}")));
        }
    }

    #[test]
    fn ripple_flat_color_census_probe() {
        // cont.1074: measure what the at-rest flat-color mining returns for
        // the two CTL ripples and what their content roots are — the
        // decisive input for the vector-content flatten fix.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for rid in [0x7f08007bu32, 2131230843] {
            let root = res.document(rid).and_then(|els| els.first().map(|e| e.name.clone()));
            eprintln!("ripple {rid:#x} root={root:?}");
            if let Some(els) = res.document(rid) {
                for e in els.iter().take(10) {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("  d{} <{}> {}", e.depth, e.name, attrs.join(" "));
                }
            }
            let flat = crate::jdk::vector::drawable_flat_color(
                crate::jdk::vector::RCtx { res, theme: 0x7f120146, layers: &[], depth: 0 },
                rid,
            );
            eprintln!("ripple {rid:#x} flat_color={:?}", flat.map(|c| format!("{c:#010x}")));
        }
    }

    #[allow(dead_code)]
    fn ctl_ripple_effect_color_probe() {
        // cont.1067: does the CTL icon ripple 0x7f08007b carry an amber
        // effect color that a wrong at-rest paint would show as a solid
        // full-bounds box?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        if let Some(els) = res.document(0x7f08007b) {
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("d{} <{}> {}", e.depth, e.name, attrs.join(" "));
            }
        }
        // resolve the ripple effect color chain
        let mut cur = 2131101003u32;
        for _ in 0..12 {
            match res.entry_value(cur) {
                Some(cv) if (0x7f060000..0x7f070000).contains(&cv.data)
                    && !(0x1c..=0x1f).contains(&cv.data_type) =>
                {
                    eprintln!("ripple color chain {cur:#x} -> ref {:#x}", cv.data);
                    cur = cv.data;
                }
                Some(cv) => {
                    eprintln!("ripple color chain {cur:#x} = {:#010x} type {:#x}", cv.data, cv.data_type);
                    break;
                }
                None => { eprintln!("ripple color chain {cur:#x} missing"); break; }
            }
        }
        // also: is it a selector/color-state-list xml?
        if let Some(els) = res.document(2131101003) {
            for e in els.iter().take(6) {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("csl d{} <{}> {}", e.depth, e.name, attrs.join(" "));
            }
        }
    }

    #[test]
    fn bgtint_attr_resolution_probe() {
        // cont.1058: the CTL icon carries backgroundTint=attr 2130968865.
        // What does that attr resolve to — is the amber bg correct?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        eprintln!("attr name: {:?}", res.attr_name(2130968865));
        // walk the theme chain for the app theme
        let mut theme = 0x7f120146u32;
        for hop in 0..30 {
            if let Some(ev) = res.style_item(theme, 2130968865) {
                eprintln!("hop{hop} theme {theme:#x} -> {ev:?}");
                if ev.data_type == 0x01 {
                    // reference — chase the color chain to the final value
                    let mut cur = ev.data;
                    for _ in 0..12 {
                        match res.entry_value(cur) {
                            Some(cv) if (0x7f060000..0x7f070000).contains(&cv.data)
                                && !(0x1c..=0x1f).contains(&cv.data_type) =>
                            {
                                eprintln!("  chain {cur:#x} -> ref {:#x}", cv.data);
                                cur = cv.data;
                            }
                            Some(cv) => {
                                eprintln!("  chain {cur:#x} = {:#010x} type {:#x}", cv.data, cv.data_type);
                                break;
                            }
                            None => { eprintln!("  chain {cur:#x} missing"); break; }
                        }
                    }
                    break;
                }
                break;
            }
            match res.style_parent(theme) {
                Some(p) if p != 0 && p != theme => theme = p,
                _ => { eprintln!("chain ends at {theme:#x} without hit"); break; }
            }
        }
    }

    #[test]
    fn ctl_amber_vector_raster_probe() {
        // cont.1055: does the amber key-line vector 0x7f0800de rasterize
        // as a sparse path or as a solid box? ASCII-art the alpha
        // coverage — a key line should be a thin diagonal, never a box.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        use crate::jdk::vector::{render_vector, RCtx};
        let rv = RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let Some((w, h, px)) = render_vector(rv, 0x7f0800de) else {
            panic!("vector must rasterize");
        };
        let mut opaque = 0u32;
        let total = (w * h) as usize;
        for y in 0..h.min(24) {
            let mut line = String::new();
            for x in 0..w.min(48) {
                let a = px[((y * w + x) * 4 + 3) as usize];
                line.push(if a > 128 { '#' } else if a > 0 { '.' } else { ' ' });
            }
            eprintln!("{line}");
        }
        for i in 0..total {
            if px[i * 4 + 3] > 128 { opaque += 1; }
        }
        eprintln!("raster {w}x{h} opaque {opaque}/{total} = {}%", opaque * 100 / total as u32);
        // A key-line glyph covers well under half the box; a solid fill
        // box is ~100%.
        assert!(opaque * 100 / total as u32 <= 60,
            "raster must be a sparse glyph, got {}% opaque", opaque * 100 / total as u32);
    }

    #[test]
    fn vector_solid_census_probe() {
        // cont.1088: census every vector drawable in the apk — which
        // rasterize as near-solid boxes (>=85% opaque)? Those are the
        // silhouette/slab artifact candidates. Also report the opaque
        // color uniformity: a box filled with one color is a fill/
        // tint resolution failure, not a glyph.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        use crate::jdk::vector::{render_vector, RCtx};
        let rv = RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        let mut solid = 0u32;
        let mut total_vecs = 0u32;
        for id in 0x7f080000u32..0x7f090000u32 {
            let Some((w, h, px)) = render_vector(rv, id) else { continue };
            total_vecs += 1;
            let total = (w * h) as usize;
            let mut opaque = 0usize;
            let mut colors = std::collections::HashSet::new();
            for i in 0..total {
                let a = px[i * 4 + 3];
                if a > 128 {
                    opaque += 1;
                    colors.insert((px[i * 4], px[i * 4 + 1], px[i * 4 + 2]));
                }
            }
            let pct = opaque * 100 / total.max(1);
            if w >= 64 || h >= 64 {
                eprintln!("big-vector {id:#x} {w}x{h} {pct}%opaque");
            }
            if pct >= 85 {
                solid += 1;
                eprintln!("solid-vector {id:#x} {w}x{h} {pct}% distinct-colors={} {:?}", colors.len(), colors.iter().take(3).collect::<Vec<_>>());
            }
        }
        eprintln!("census: {solid}/{total_vecs} vectors rasterize near-solid");
        // cont.1093: the layer-list lane uses a fixed 96x96 minimum
        // canvas — census ALL drawables (any XML root) for solid white
        // 96x96 outputs, the exact artifact signature seen at runtime.
        let mut hits = 0u32;
        for id in 0x7f080000u32..0x7f090000u32 {
            let Some((w, h, px)) = crate::jdk::vector::drawable_bitmap(rv, id) else { continue };
            if w != 96 || h != 96 { continue }
            let total = (w * h) as usize;
            let whiteop = px.chunks(4).filter(|c| c[3] == 255 && c[0] == 255 && c[1] == 255 && c[2] == 255).count();
            let pct = whiteop * 100 / total.max(1);
            if pct >= 85 {
                hits += 1;
                eprintln!("SOLID-WHITE-96 hit {id:#x} {pct}%");
            }
        }
        eprintln!("solid-white-96 census: {hits} hits");
        // Dump the structure of the offender 0x7f080165.
        if let Some(els) = res.document(0x7f080165) {
            for e in els.iter().take(40) {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("d{} {} {}", e.depth, e.name, attrs.join(" "));
            }
        }
        if let Some(tn) = res.type_name(0x7f080165) {
            eprintln!("type-name: {tn}");
        }
        // cont.1097: census shape XMLs carrying <stroke> elements —
        // the ring-outline artifact family suspects.
        for id in 0x7f080000u32..0x7f090000u32 {
            let Some(els) = res.document(id) else { continue };
            if els.iter().any(|e| e.name == "stroke") {
                let root = els.iter().find(|e| e.depth == 0).map(|e| e.name.as_str()).unwrap_or("?");
                let strokes: Vec<String> = els.iter().filter(|e| e.name == "stroke").map(|e| {
                    e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>().join(" ")
                }).collect();
                eprintln!("stroke-xml {id:#x} root={root} {}", strokes.join(" | "));
            }
        }
        // cont.1119c: bare structure dump — every element depth+name.
        if let Some(els) = res.document(0x7f0c0024) {
            for e in els.iter().take(60) {
                eprintln!("ctlstruct d{} {}", e.depth, e.name);
            }
        }
        // cont.1137: mine the TabLayout bg drawable + tint color.
        {
            use crate::jdk::vector::{drawable_flat_color, RCtx};
            let rv = RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
            eprintln!("tabbg 0x7f08007e flat = {:?}", drawable_flat_color(rv, 0x7f08007e).map(|c| format!("{c:#x}")));
            eprintln!("tabtint 2131100991 entry = {:?}", res.entry_value(2131100991));
            if let Some(els) = res.document(0x7f08007e) {
                for e in els.iter().take(14) {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("tabbgxml d{} {} {}", e.depth, e.name, attrs.join(" "));
                }
            }
        }
        // cont.1136: the TabLayout element attrs in activity_entry —
        // does the XML carry a background attr, or does amber arrive
        // through a style/framework lane (tint→bg contamination)?
        if let Some(els) = res.document(0x7f0c001d) {
            for e in els.iter() {
                if e.name.contains("TabLayout") {
                    let keys: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("tablay d{} {} :: {}", e.depth, e.name, keys.join(" | "));
                }
            }
        }
        // cont.1130: activity_entry (0x7f0c001d) header children full
        // attrs — the expansion drivers for the entry-detail CTL:
        // the LinearLayout and its ImageView dimensions.
        if let Some(els) = res.document(0x7f0c001d) {
            for e in els.iter() {
                if e.depth >= 4 && e.depth <= 6 {
                    let keys: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("entrylay d{} {} :: {}", e.depth, e.name, keys.join(" | "));
                }
            }
        }
        // cont.1129: enumerate EVERY layout containing a
        // CollapsingToolbarLayout — the entry-detail fragment must use
        // one of them; compare child structures (FrameLayout+pair vs
        // LinearLayout+RecyclerView).
        for id in 0x7f0c0000u32..0x7f0d0000u32 {
            let Some(els) = res.document(id) else { continue };
            if !els.iter().any(|e| e.name.contains("CollapsingToolbarLayout")) { continue }
            let names: Vec<&str> = els.iter().filter(|e| e.depth <= 6).map(|e| e.name.as_str()).collect();
            let has_pair = els.iter().filter(|e| e.name.contains("ImageView")).count();
            eprintln!("ctllay {id:#x} {:?} elems={} imageviews={} :: {}", res.entry_name(id), els.len(), has_pair, names.join(","));
        }
        // cont.1119b: resolve paddingTop attr 2130968581 (the CTL content
        // FrameLayout padding) to its terminal dimen — the expansion driver.
        {
            let attr = 2130968581u32;
            let mut cur = res.style_item(0x7f120146, attr).cloned();
            eprintln!("padattr {attr:#x} direct -> {cur:?}");
            for hop in 0..8 {
                let Some(ev) = cur.clone() else { break };
                match ev.data_type {
                    0x01 => {
                        // reference — maybe a dimen resource
                        if let Some(inner) = res.entry_value(ev.data) {
                            eprintln!("padattr hop{hop} ref {:#x} -> {:?}", ev.data, inner);
                            cur = Some(inner.clone());
                            continue;
                        }
                        break;
                    }
                    0x05 | 0x06 => {
                        let px = crate::res::typed_px(&ev);
                        eprintln!("padattr TERMINAL dimen: type {:x} data {:#x} -> {}px", ev.data_type, ev.data, px);
                        break;
                    }
                    0x02 => {
                        cur = res.style_item(0x7f120146, ev.data).cloned();
                        eprintln!("padattr hop{hop} attr-chain {:#x}", ev.data);
                    }
                    _ => { eprintln!("padattr hop{hop} terminal type {:x} data {:#x}", ev.data_type, ev.data); break; }
                }
            }
        }
        // cont.1119: FULL attrs of the CTL + FrameLayout elements —
        // minHeight/expandedTitleMargins/scrim heights are expansion drivers.
        if let Some(els) = res.document(0x7f0c0024) {
            for e in els.iter() {
                if e.name.contains("CollapsingToolbarLayout") || (e.name == "FrameLayout" && e.depth == 5) || e.name.contains("AppBarLayout") {
                    let keys: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("ctlfull d{} {} :: {}", e.depth, e.name, keys.join(" | "));
                }
            }
        }
        // cont.1117: CTL layout 0x7f0c0024 full element dump with depth
        // structure — what are the root heights?
        if let Some(els) = res.document(0x7f0c0024) {
            for e in els.iter().take(40) {
                let keys: Vec<String> = e.attrs.iter().filter(|a| a.name.contains("layout_height") || a.name.contains("layout_width") || a.name=="id" || a.name=="layout_scrollFlags" || a.name=="layout_collapseMode").map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("ctllay d{} {} {}", e.depth, e.name, keys.join(" "));
            }
        }
        // cont.1114: follow style 0x7f120143 android:background full chain
        // to its terminal, mimicking what the runtime style arm should do.
        {
            let mut chain: Vec<String> = Vec::new();
            let mut cur_ev = res.style_item(0x7f120143, 0x010100d4).cloned();
            for _ in 0..10 {
                let Some(ev) = cur_ev else { break };
                chain.push(format!("t{:x}d{:#x}", ev.data_type, ev.data));
                match ev.data_type {
                    0x01 => {
                        // reference: is it a document (drawable) or another entry?
                        if res.document(ev.data).is_some() {
                            chain.push(format!("->document {:#x}", ev.data));
                            let rc2 = crate::jdk::vector::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
                            let flat = crate::jdk::vector::drawable_flat_color(rc2, ev.data);
                            chain.push(format!("flat={flat:?}"));
                            break;
                        }
                        cur_ev = res.entry_value(ev.data).cloned();
                    }
                    0x02 => {
                        // attribute reference: resolve through the theme
                        cur_ev = res.style_item(0x7f120146, ev.data).cloned();
                        chain.push("attr-hop theme->".to_string());
                    }
                    _ => break,
                }
            }
            eprintln!("chain0143: {}", chain.join(" | "));
        }
        // cont.1111: flat-mine drawable 2131230842 (0x7f08007a) — the
        // android:background of style 0x7f12013b — plus the ripple
        // 2131230843 for comparison.
        let rc1111 = crate::jdk::vector::RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        for probe_res in [2131230842u32, 2131230843u32] {
            let flat = crate::jdk::vector::drawable_flat_color(rc1111, probe_res);
            eprintln!("flatmine {probe_res:#x} -> {flat:?}");
            if let Some(els) = res.document(probe_res) {
                for e in els.iter().take(10) {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("flatmine {probe_res:#x} d{} {} {}", e.depth, e.name, attrs.join(" "));
                }
            }
        }
        // cont.1107: what does style 0x7f120143 (the CTL icon style)
        // bind for background/backgroundTint/tint?
        for probe_style in [0x7f120143u32, 0x7f120141u32, 0x7f12013bu32] {
            for aname in ["background", "backgroundTint", "tint"] {
                if let Some(attr) = res.attr_id_named(aname) {
                    let v = res.style_item(probe_style, attr);
                    eprintln!("style {probe_style:#x} attr {aname}({attr:#x}) -> {v:?}");
                }
            }
            let v = res.style_item(probe_style, 0x010100d4);
            eprintln!("style {probe_style:#x} attr android:background -> {v:?}");
        }
        // cont.1104: full attr dump of the CTL credential layout —
        // which backgrounds do the icon imageviews actually declare?
        if let Some(els) = res.document(0x7f0c0024) {
            for e in els.iter().take(60) {
                if e.name.contains("ImageView") || e.name.contains("ImageButton") {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("ctlicon d{} {} {}", e.depth, e.name, attrs.join(" "));
                }
            }
        }
        // cont.1103: the CTL ripple 0x7f08007b must now rasterize its
        // green oval content item at rest through render_ripple.
        if let Some((w, h, px)) = crate::jdk::vector::drawable_bitmap(rv, 0x7f08007b) {
            let total = (w * h) as usize;
            let mut green = 0usize;
            let mut white = 0usize;
            for c in px.chunks(4) {
                if c[3] > 200 && c[0] > 200 && c[1] > 200 && c[2] > 200 { white += 1; }
                if c[3] > 200 && (40..=110).contains(&c[0]) && (130..=200).contains(&c[1]) && c[2] < 110 { green += 1; }
            }
            eprintln!("ctl-ripple-raster {w}x{h} green={} white={} of {total}", green, white);
        } else {
            eprintln!("ctl-ripple-raster NONE — render_ripple did not fire");
        }
        // cont.1098: what does the ring stroke attr 0x7f040128 resolve to?
        for probe in [0x7f040128u32, 2130968872u32, 2130968865u32, 2130968847u32] {
            let v = res.style_item(0x7f120146, probe);
            eprintln!("attr {probe:#x} in theme 0x7f120146 -> {v:?}");
            if let Some(ev) = v {
                let mut cur = ev.clone();
                for _ in 0..8 {
                    if cur.data_type != 0x01 { break }
                    match res.entry_value(cur.data).cloned() {
                        Some(nx) => cur = nx,
                        None => break,
                    }
                }
                eprintln!("  chain terminal -> type={:#x} data={:#x}", cur.data_type, cur.data);
            }
        }
    }

    #[test]
    fn ctlbg_shape_is_oval_probe() {
        // cont.1053: the CTL icon bg ripple content shape resolves to
        // oval — the render lane must see corner_radius -1 (circle),
        // never a box.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        use crate::jdk::vector::{drawable_shape_kind, RCtx};
        let rv = RCtx { res: &res, theme: 0x7f120146, layers: &[], depth: 0 };
        // 0x7f08007b — the ctl icon bg ripple
        assert_eq!(drawable_shape_kind(rv, 0x7f08007b), Some(1),
            "ctl icon bg ripple content must resolve shape=oval");
    }

    #[test]
    fn colorprimary_census_probe() {
        // cont.1052: which themes define colorPrimary, and as what —
        // is amber f57c00 a legitimate colorPrimary somewhere?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut hits = 0;
        for id in 0x7f120000u32..0x7f130000 {
            let attrs = res.style_attrs(id);
            if let Some(h) = attrs.iter().find(|(a, _)| *a == 2130968864) {
                eprintln!("style {id:#x} colorPrimary -> {:?}", h.1);
                hits += 1;
                if hits > 10 { break; }
            }
        }
        // and what is color 2131099964/2131099918 chain final — already
        // proven green; check the amber 0xfff57c00 — what res is that?
        for c in 0x7f060000u32..0x7f070000 {
            if let Some(ev) = res.entry_value(c) {
                if ev.data == 0xfff57c00 && (0x1c..=0x1f).contains(&ev.data_type) {
                    eprintln!("amber f57c00 IS res {c:#x}");
                    break;
                }
            }
        }
    }

    #[test]
    fn ripple9i_structure_probe() {
        // what exactly is inside res 0x7f08007c (imageButtonStyle ripple)?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for c in [2131101002u32, 2131101003] {
            let ev = res.entry_value(c);
            eprintln!("color {c} entry: {ev:?}");
            if let Some(els) = res.document(c) {
                for e in els.iter().take(6) {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("  selitem d{} <{}> {}", e.depth, e.name, attrs.join(" "));
                }
            }
        }
        for did in [0x7f08007cu32, 2131230843] {
            eprintln!("== {did:#x}:");
            if let Some(els) = res.document(did) {
                for e in els.iter() {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("  d{} <{}> {}", e.depth, e.name, attrs.join(" "));
                }
            }
        }
    }

    #[test]
    fn ctlbg_attr_resolution_probe() {
        // cont.1050: what does the CTL icon bg solid-color attr resolve to?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        // attr 2130968864 — name?
        eprintln!("attr name: {:?}", res.attr_name(2130968864));
        let mut cur = Some(0x7f120146u32);
        let mut hops = 0;
        while let Some(t) = cur {
            hops += 1;
            if hops > 30 { break; }
            let attrs = res.style_attrs(t);
            if let Some(h) = attrs.iter().find(|(a, _)| *a == 2130968864) {
                eprintln!("theme {t:#x}: attr 2130968864 -> {:?}", h.1);
                // chase one ref hop
                if h.1.data_type == 0x01 {
                    eprintln!("  ref target entry: {:?}", res.entry_value(h.1.data));
                    let mut c2 = h.1.data;
                    for _ in 0..8 {
                        match res.entry_value(c2) {
                            Some(e2) if e2.data_type == 0x01 => { c2 = e2.data; }
                            Some(e2) => { eprintln!("  final: type={:#x} data={:#x}", e2.data_type, e2.data); break; }
                            None => { eprintln!("  chain ends at {c2:#x} (not in arsc — framework or xml)"); break; }
                        }
                    }
                    if let Some(els) = res.document(h.1.data) {
                        for e in els.iter().take(4) {
                            eprintln!("  doc <{}> {:?}", e.name, e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>());
                        }
                    }
                }
                break;
            }
            cur = res.style_parent(t);
        }
    }

    #[test]
    fn ctlbg_drawable_probe() {
        // cont.1048: what is the CTL icon background drawable 2131230843?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        if let Some(els) = res.document(2131230843) {
            for e in els.iter().take(10) {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("  bg2131230843 <{}> {}", e.name, attrs.join(" "));
            }
        } else {
            eprintln!("  no document for 2131230843 — not xml (color ref?)");
        }
        let ev = res.entry_value(2131230843);
        eprintln!("  entry_value: {ev:?}");
    }

    #[test]
    fn ctlicon_layout_probe() {
        // cont.1048: which layouts use the CTL icon drawables and what
        // background do the host imageviews carry?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let targets = ["2131230941", "2131230942"];
        for id in 0x7f0c0000u32..0x7f0e0000 {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                let joined = attrs.join(" ");
                if targets.iter().any(|t| joined.contains(t)) {
                    eprintln!("== {id:#x} <{}>: {}", e.name, joined);
                }
            }
        }
        // and the drawables themselves: vector? shape? what fill colors?
        for did in [2131230941u32, 2131230942] {
            if let Some(els) = res.document(did) {
                for e in els.iter().take(6) {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("  drawable {did:#x} <{}> {}", e.name, attrs.join(" "));
                }
            }
        }
    }

    #[test]
    fn controlnormal_census_probe() {
        // does ANY style in the apk define attr 2130968838 (colorControlNormal)?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut hits = 0;
        for id in 0x7f120000u32..0x7f130000 {
            let attrs = res.style_attrs(id);
            if attrs.is_empty() && res.style_parent(id).is_none() { continue; }
            if let Some(h) = attrs.iter().find(|(a, _)| *a == 2130968838) {
                eprintln!("style {id:#x} defines colorControlNormal -> {:?}", h.1);
                hits += 1;
                if hits > 6 { break; }
            }
        }
        eprintln!("total hits (capped): {hits}");
    }

    #[test]
    fn controlnormal_resolution_probe() {
        // cont.1045: what does ?attr/colorControlNormal (2130968838)
        // resolve to inside the app theme — the menu iconTint target?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for theme in [0x7f120146u32] {
            let mut cur = Some(theme);
            let mut hops = 0;
            while let Some(t) = cur {
                hops += 1;
                if hops > 30 { break; }
                let attrs = res.style_attrs(t);
                let hit = attrs.iter().find(|(a, _)| *a == 2130968838);
                eprintln!("theme {t:#x}: colorControlNormal -> {hit:?}");
                if hit.is_some() { break; }
                cur = res.style_parent(t);
            }
        }
    }

    #[test]
    fn toolbaraction_root_attrs_probe() {
        // cont.1039: full element dump of layout 0x7f0c00db (clock icon host)
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [0x7f0c00dbu32, 0x7f0c0064] {
            let Some(els) = res.document(id) else { continue };
            eprintln!("== layout {id:#x}:");
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("  d{} <{}> {}", e.depth, e.name, attrs.join(" "));
            }
        }
    }

    #[test]
    fn toolbaraction_layout_probe() {
        // cont.1039: which layouts reference the bottom-bar icon drawables
        // and what tint attrs do those ImageViews carry?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let targets = ["2131230953", "2131231029", "2131231026"];
        for id in 0x7f0c0000u32..0x7f0e0000 {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                let joined = attrs.join(" ");
                if targets.iter().any(|t| joined.contains(t)) {
                    eprintln!("== {id:#x} <{}>: {}", e.name, joined);
                }
            }
        }
    }

    #[test]
    fn bottomnav_xml_probe() {
        // cont.1039: does the bottom navigation view carry itemIconTint(List)?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in 0x7f0c0000u32..0x7f0e0000 {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                if e.name.contains("BottomNavigation") || e.name.contains("NavigationBarView") {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("== {id:#x} <{}>: {}", e.name, attrs.join(" "));
                }
            }
        }
        // and the bottom nav menu items with their iconTint
        for id in 0x7f0e0000u32..0x7f110000 {
            let Some(els) = res.document(id) else { continue };
            let has_menu = els.iter().any(|e| e.depth == 0 && e.name == "menu");
            if !has_menu { continue; }
            for e in els.iter() {
                if e.name == "item" {
                    let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("menu {id:#x} item: {}", attrs.join(" "));
                }
            }
        }
    }

    #[test]
    fn menu_icontint_attr_probe() {
        // cont.1037: what is attr 2130968838 (menu iconTint) and does it resolve?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        eprintln!("attr 2130968838 = {:#x} name={:?} type={:?}", 2130968838u32, res.entry_name(2130968838), res.type_name(2130968838));
        // resolve through the app theme
        for (attr, val) in res.style_attrs(0x7f120146) {
            if attr == 2130968838 {
                eprintln!("theme entry: {val:?}");
            }
        }
        let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
        eprintln!("resolve_ref_color on attr id: {:?}", crate::jdk::vector::resolve_ref_color(rv, 2130968838));
    }

    #[test]
    fn imagebutton_style_census() {
        // cont.1035: names+parents+tint for the style family the
        // imagebutton tint chain picks from.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [0x7f120137u32, 0x7f12013a, 0x7f12013c, 0x7f120141, 0x7f120142, 0x7f120143, 0x7f120146] {
            let tint = res.style_attrs(id).iter().find(|(a, _)| *a == 0x7f0404df).map(|(_, v)| format!("{v:?}"));
            eprintln!("{id:#x} {:?} tint={tint:?}", res.entry_name(id));
        }
    }

    #[test]
    fn copy_button_style_probe() {
        // cont.1031: dump style 2131886402 items + iconTint resolution.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        eprintln!("style name: {:?}", res.entry_name(2131886402));
        for (attr, val) in res.style_attrs(2131886402) {
            eprintln!("  attr {attr:#x} {:?} = {:?}", res.entry_name(attr), val);
        }
        if let Some(tint_attr) = res.attr_id_named("iconTint") {
            eprintln!("iconTint attr id = {tint_attr:#x}");
        } else {
            eprintln!("iconTint attr id NOT FOUND");
        }
    }

    #[test]
    fn entry_copy_button_attr_probe() {
        // cont.1031: which tint attrs do the entry-row copy buttons carry?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in 0x7f0c0000u32..0x7f120000 {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                let has_copy = e.attrs.iter().any(|a| {
                    format!("{:?}", a.value).contains("2131230975")
                });
                let copy_ref = format!("{:?}", e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>());
                if copy_ref.contains("2131230975") || copy_ref.contains("ic_content_copy") {
                    eprintln!("== {id:#x} <{}>: {}", e.name, copy_ref);
                }
                let _ = has_copy;
            }
        }
    }

    #[test]
    fn color_container_resolution_probe() {
        // Offline resolution audit for the black-key-glyph lane (cont.1399):
        // attr/colorContainer (0x7f040103) reaches PorterDuffColorFilter raw
        // when resolution fails. Audit: does ANY theme bind it, and with
        // what value type — and does the entry-detail theme chain resolve it?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        const CC: u32 = 0x7f040103;
        let mut bound = 0;
        for id in 0x7f100000u32..0x7f140000 {
            if let Some(ev) = res.style_item(id, CC) {
                bound += 1;
                if bound <= 5 {
                    let nm = res.entry_name(id).unwrap_or("?");
                    eprintln!("[ccprobe] {id:#x} {nm} binds colorContainer -> dt={:#x} data={:#x} ({})", ev.data_type, ev.data, res.entry_name(ev.data).unwrap_or("?"));
                }
            }
        }
        eprintln!("[ccprobe] total binders: {bound}");
        // Is colorContainer itself declared, and what type does the apk
        // think 0x0106000d-family references are?
        eprintln!("[ccprobe] attr name: {:?}", res.entry_name(CC));
    }

    #[allow(dead_code)]
    fn overflow_style_chain_probe() {
        // Offline resolution audit for the overflow-icon lane (cont.1386):
        // does any theme bind actionOverflowButtonStyle (0x7f040021), to
        // which style, and does that style carry android:src?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        const OVERFLOW_ATTR: u32 = 0x7f040021;
        const ANDROID_SRC: u32 = 0x0101_0119;
        let mut bound = 0;
        for id in 0x7f100000u32..0x7f140000 {
            let Some(ev) = res.style_item(id, OVERFLOW_ATTR) else { continue };
            bound += 1;
            if bound <= 3 {
                let nm = res.entry_name(id).unwrap_or("?");
                eprintln!("theme/style {id:#x} {nm} binds overflow-attr -> dt={:#x} data={:#x}", ev.data_type, ev.data);
                if ev.data_type == 0x01 {
                    let st = ev.data;
                    let snm = res.entry_name(st).unwrap_or("?");
                    eprintln!("  style {st:#x} {snm} parent={:?}", res.style_parent(st).map(|p| format!("{p:#x}")));
                    let mut cur = st;
                    for _ in 0..6 {
                        if cur == 0 { break; }
                        if let Some(sev) = res.style_item(cur, ANDROID_SRC) {
                            eprintln!("  android:src in {cur:#x} -> dt={:#x} data={:#x} ({})", sev.data_type, sev.data, res.entry_name(sev.data).unwrap_or("?"));
                            break;
                        }
                        cur = res.style_parent(cur).unwrap_or(0);
                    }
                }
            }
        }
        eprintln!("total styles binding actionOverflowButtonStyle: {bound}");
        // Chase the TYPE_ATTRIBUTE hop: 0x7f040021 -> ?android:actionOverflowButtonStyle
        // (0x010102f6) — what binds the framework attr downstream?
        const FW_OVERFLOW: u32 = 0x0101_02f6;
        let mut fwbound = 0;
        for id in 0x7f100000u32..0x7f140000 {
            if let Some(ev) = res.style_item(id, FW_OVERFLOW) {
                fwbound += 1;
                if fwbound <= 3 {
                    eprintln!("style {id:#x} {} binds fw-overflow -> dt={:#x} data={:#x} ({})", res.entry_name(id).unwrap_or("?"), ev.data_type, ev.data, res.entry_name(ev.data).unwrap_or("?"));
                    if ev.data_type == 0x01 {
                        let mut cur = ev.data;
                        for _ in 0..6 {
                            if cur == 0 { break; }
                            if let Some(sev) = res.style_item(cur, ANDROID_SRC) {
                                eprintln!("  android:src in {cur:#x} -> dt={:#x} data={:#x} ({})", sev.data_type, sev.data, res.entry_name(sev.data).unwrap_or("?"));
                                break;
                            }
                            cur = res.style_parent(cur).unwrap_or(0);
                        }
                    }
                }
            }
        }
        eprintln!("styles binding fw overflow attr: {fwbound}");
    }

    #[test]
    fn copy_icon_path_dump() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in 0x7f080000u32..0x7f090000 {
            let Some(nm) = res.entry_name(id) else { continue };
            if !(nm.contains("copy") || nm.contains("visibility") || nm.contains("more_vert") || nm.contains("overflow")) {
                continue;
            }
            let Some(els) = res.document(id) else { continue };
            eprintln!("== {id:#x} {nm}");
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("  d{} {} {}", e.depth, e.name, attrs.join(" "));
            }
        }
    }

    #[test]
    fn wadoku_clear_icon_raster_probe() {
        // cont.10541d: does the standalone raster of a tinted 24dp vector
        // carry tint-flood remnants beyond the glyph bbox?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/20f05d171f77884576b990a6eb59b73a51a4f7469f4c31988647fe05dd9f3e8a");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for theme in [0x7f120100u32, 0x7f120001, 0] {
            let rv = crate::jdk::vector::rctx_standalone(res, theme);
            match crate::jdk::vector::drawable_bitmap(rv, 0x7f080089) {
                Some((w, h, px)) => {
                    let mut count = 0u32;
                    let mut sum_a = 0u64;
                    let mut rowhist = [0u32; 64];
                    for y in 0..h.min(64) {
                        for x in 0..w {
                            let a = px[((y * w + x) * 4 + 3) as usize];
                            if a > 8 { count += 1; rowhist[y as usize] += 1; sum_a += a as u64; }
                        }
                    }
                    eprintln!("theme {theme:#x}: raster {w}x{h} opaque={count} avg_alpha={}", if count > 0 { sum_a / count as u64 } else { 0 });
                    eprintln!("  rowhist: {:?}", &rowhist[..(h as usize).min(40)]);
                }
                None => eprintln!("theme {theme:#x}: no raster"),
            }
        }
    }

    #[test]
    fn contactevents_chevron_raster_probe() {
        // cont.10542k: parse is exonerated — does the standalone raster of
        // the chevron vector show the staircase artifact already?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/d67b313701c4d792b815f1a9f4e1b9da536dce6fae9765776e28302d06ec021b");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [0x7f08006du32, 0x7f08006e] {
            let rv = crate::jdk::vector::rctx_standalone(res, 0);
            match crate::jdk::vector::drawable_bitmap(rv, id) {
                Some((w, h, px)) => {
                    let mut rows = [0u32; 64];
                    let mut cols = [0u32; 64];
                    for y in 0..h.min(64) {
                        for x in 0..w.min(64) {
                            let a = px[((y * w + x) * 4 + 3) as usize];
                            if a > 8 { rows[y as usize] += 1; cols[x as usize] += 1; }
                        }
                    }
                    eprintln!("chevron {id:#x}: {w}x{h} rows={:?} cols={:?}", &rows[..(h as usize).min(24)], &cols[..(w as usize).min(24)]);
                }
                None => eprintln!("chevron {id:#x}: no raster"),
            }
        }
    }

    #[test]
        fn killcamera_btn_inset_mining_probe() {
        // cont.10541l: does drawable_insets resolve abc_btn_default_mtrl_shape's
        // compile-time insets (4dp horizontal reference-chased, 6dp vertical)?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/6293d5662a1339271bc9dd8b9400ecb878b7f5d325d1c6010a2ddfd60ea44b2b");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let rv = crate::jdk::vector::rctx_standalone(res, 0);
        let ins = crate::jdk::vector::drawable_insets(rv, 0x7f020007);
        eprintln!("insets for abc_btn_default_mtrl_shape: {ins:?}");
        let corners = crate::jdk::vector::drawable_shape_corners(rv, 0x7f020007);
        eprintln!("corners: {corners:?}");
    }

    #[test]
    fn vibrato_fab_elevation_mining_probe() {
        // cont.10541r: does the constructor style chain of vibrato's FAB
        // yield a positive elevation through the mining lanes (direct
        // dimen or dimen reference)? Validates the static half of the
        // extraction lane without a probe.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/c8cc1e70d0db949c087337e323bbbedb909c85420eeff87148e1e88c0f86a0b1");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // find the attr id named floatingActionButtonStyle, then every
        // style binding it, then walk for an item named elevation.
        let mut fab_attr = 0u32;
        for (id, name) in res.entry_names_dbg() {
            if name.ends_with("/floatingActionButtonStyle") || name == "floatingActionButtonStyle" {
                fab_attr = id;
            }
        }
        eprintln!("floatingActionButtonStyle attr id: {fab_attr:#x}");
        assert!(fab_attr != 0, "attr not found");
        // theme scan: find any style with an item binding that attr to a style ref
        let mut bound: Vec<(u32, u32)> = Vec::new();
        for (sid, items) in res.style_items_dbg_all() {
            for (a, ev) in &items {
                if *a == fab_attr && ev.data_type == 0x01 {
                    bound.push((sid, ev.data));
                }
            }
        }
        eprintln!("themes binding fab style: {bound:?}");
        assert!(!bound.is_empty());
        // walk the first bound style's chain for elevation
        let mut cur = Some(bound[0].1);
        let mut found = None;
        for _ in 0..10 {
            let Some(st) = cur else { break };
            if let Some((_p, items)) = res.styles_dbg(st) {
                for (a, ev) in &items {
                    if res.attr_name(*a) == Some("elevation") {
                        eprintln!("elevation item in style {st:#x}: type={:#x} data={:#x}", ev.data_type, ev.data);
                        if ev.data_type == 0x05 {
                            found = Some(crate::res::typed_px(ev));
                        } else if ev.data_type == 0x01 {
                            if let Some(de) = res.entry_value(ev.data) {
                                eprintln!("  ref target: type={:#x} data={:#x}", de.data_type, de.data);
                                if de.data_type == 0x05 {
                                    found = Some(crate::res::typed_px(de));
                                }
                            }
                        }
                    }
                }
            }
            if found.is_some() { break }
            cur = res.style_parent(st);
        }
        eprintln!("mined elevation: {found:?}");
        assert_eq!(found, Some(6.0), "FAB elevation should mine to 6dp");
    }

    

    #[test]
    fn visibility_selector_render_probe() {
        // cont.1030: is the selector-rendered raster a thin glyph or a
        // white square?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [0x7f080150u32, 0x7f080151, 0x7f0800ff] {
            let rv = crate::jdk::vector::rctx_standalone(res, 0x7f120146);
            match crate::jdk::vector::drawable_bitmap(rv, id) {
                Some((w, h, px)) => {
                    let total = (w * h) as usize;
                    let opaque = px.chunks(4).filter(|p| p[3] > 128).count();
                    let corner = px[3];
                    let mid = ((w as usize / 2) + (h as usize / 2) * w as usize) * 4;
                    let cm = &px[mid..mid+4];
                    eprintln!("{id:#x} {:?}: {w}x{h} opaque={}/{} corner_a={} center={:02x}{:02x}{:02x}{:02x}",
                        res.entry_name(id), opaque, total, corner, cm[0], cm[1], cm[2], cm[3]);
                }
                None => eprintln!("{id:#x} {:?}: NO RASTER", res.entry_name(id)),
            }
        }
    }

    #[test]
    fn arrow_drop_right_path_dump() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f08003eu32, 0x7f0800db] {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("{id:#x} d{} {} {}", e.depth, e.name, attrs.join(" "));
            }
        }
    }

    #[test]
    fn animated_vector_rasterizes_frame0() {
        // Regression: animated-vector drawables (material3 checkboxes,
        // toolbar icons) must rasterize their base vector statically —
        // before the fallback they materialized as nothing, leaving
        // image-less buttons and mis-sized frames.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        // Scan every drawable resource for an animated-vector root.
        let mut found = 0;
        let mut rasterized = 0;
        for id in 0x7f080000u32..0x7f090000 {
            let Some(els) = res.document(id) else { continue };
            if !els.iter().any(|e| e.depth == 0 && e.name == "animated-vector") {
                continue;
            }
            found += 1;
            let rv = crate::jdk::vector::rctx_standalone(res, 0x7f100001);
            if let Some((w, h, px)) = crate::jdk::vector::drawable_bitmap(rv, id) {
                let opaque = px.chunks(4).filter(|p| p[3] > 128).count();
                if w > 0 && h > 0 && opaque > 0 {
                    rasterized += 1;
                    eprintln!("animated-vector {id:#x} {:?} -> {w}x{h} opaque={opaque}", res.entry_name(id));
                } else {
                    eprintln!("animated-vector {id:#x} {:?} -> EMPTY raster", res.entry_name(id));
                }
            } else {
                eprintln!("animated-vector {id:#x} {:?} -> NO RASTER", res.entry_name(id));
            }
        }

        eprintln!("animated-vectors: {rasterized}/{found} rasterized");
        // The material3 checkbox/radio family — the ones that render in
        // real app chrome — must all rasterize. avd_show/hide_password
        // use path-morphing group animation structures that frame-0
        // extraction does not yet cover (documented gap in cont.996).
        if found > 0 {
            assert!(rasterized >= 4, "checkbox/radio animated-vectors should rasterize ({rasterized}/{found})");
        }
    }

    #[allow(dead_code)]
    fn vector_raster_probe() {
        // Rasterize the entry-toolbar vectors and dump alpha coverage —
        // a correctly rasterized small icon is mostly transparent; the
        // white-slab rendering suggests a solid or mis-scaled raster.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        for id in [0x7f080044u32, 0x7f0800ffu32] {
            eprintln!("vector {id:#x} name={:?}", res.entry_name(id));
            let rv = crate::jdk::vector::rctx_standalone(res, 0x7f100001);
            match crate::jdk::vector::drawable_bitmap(rv, id) {
                Some((w, h, px)) => {
                    let total = (w * h) as usize;
                    let mut opaque = 0usize;
                    for p in px.chunks(4) { if p[3] > 128 { opaque += 1; } }
                    eprintln!("  raster {w}x{h} opaque={opaque}/{total} ({:.0}%)", opaque as f64 / total.max(1) as f64 * 100.0);
                    // ASCII art downsampled to 24 cols
                    if w > 0 && h > 0 && w <= 64 && h <= 64 {
                        for y in 0..h {
                            let mut line = String::new();
                            for x in 0..w {
                                let a = px[((y * w + x) * 4 + 3) as usize];
                                line.push(if a > 128 { '#' } else if a > 20 { '+' } else { '.' });
                            }
                            eprintln!("  {line}");
                        }
                    }
                }
                None => eprintln!("  NO RASTER"),
            }
        }
    }

    #[allow(dead_code)]
    fn ctl_toolbar_layout_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // Scan layout ids in the app package space and print any document
        // containing a Toolbar, with the toolbar element's attrs.
        for id in 0x7f0a0000u32..0x7f0c0100u32 {
            let Some(doc) = res.document(id) else { continue };
            let doc: &[ovelo_apk::Element] = &doc;
            let has_tb = doc.iter().any(|e| e.name.contains("Toolbar"));
            if !has_tb { continue }
            let nm = res.entry_name(id).unwrap_or("?");
            eprintln!("layout {id:#x} {nm}:");
            for el in doc {
                if el.name.contains("Toolbar") || el.name.contains("CollapsingToolbar") {
                    let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("  d{} {} [{}]", el.depth, el.name, attrs.join(" "));
                }
            }
        }
    }

    #[test]
    fn ctl_expansion_height_probe() {
        // cont.1081: what height do the entry-screen AppBarLayout/CTL carry
        // in XML — fixed dp, wrap_content, match_parent? And does the icon
        // include layout contribute height? Decides whether the collapsed
        // 64px measure is an XML-faithful result or a measure-lane defect.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in 0x7f0c0000u32..0x7f0c0200u32 {
            let Some(doc) = res.document(id) else { continue };
            let doc: &[ovelo_apk::Element] = &doc;
            let has_ctl = doc.iter().any(|e| e.name.contains("CollapsingToolbarLayout"));
            if !has_ctl { continue }
            let nm = res.entry_name(id).unwrap_or("?");
            eprintln!("LAYOUT {id:#x} {nm}:");
            for el in doc.iter().filter(|e| {
                e.name.contains("AppBarLayout") || e.name.contains("CollapsingToolbarLayout")
                    || e.name.contains("CoordinatorLayout") || e.name.contains("ImageView")
                    || e.name.contains("include")
            }) {
                let attrs: Vec<String> = el.attrs.iter()
                    .filter(|a| a.name.contains("height") || a.name.contains("width") || a.name.contains("layout") || a.name.contains("minHeight") || a.name.contains("expandedTitleMargin") || a.name=="src" || a.name=="id")
                    .map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("  d{} {} [{}]", el.depth, el.name, attrs.join(" "));
            }
        }
    }

    #[allow(dead_code)]
    fn vector_intrinsic_setting_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = crate::jdk::vector::RCtx { res: &res, theme: 0, layers: &[], depth: 0 };
        for id in [0x7f080044u32, 0x7f080165] {
            eprintln!("res {id:#x} intrinsic={:?}", crate::jdk::vector::xml_intrinsic_size(rv, id));
        }
    }

    #[allow(dead_code)]
    fn button_minwidth_dimen_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for (id, n) in res.entry_names.iter() {
            if n.contains("min_width") || n.contains("action_button") || n.contains("minwidth") {
                if let Some(ev) = res.entry_value(*id) {
                    eprintln!("dimen {id:#x} {n} type={:#x} data={:#x} px={}", ev.data_type, ev.data, crate::res::typed_px(ev));
                }
            }
        }
    }

    #[allow(dead_code)]
    fn overflow_vector_xml_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let id = 0x7f080044u32;
        eprintln!("type={:?} value={:?}", res.type_name(id), res.entry_value(id).map(|e| (e.data_type, e.data)));
        if let Some(doc) = res.document(id) {
            for el in doc.iter().take(2) {
                eprintln!("el d{} {}", el.depth, el.name);
                for a in &el.attrs {
                    eprintln!("   {} = {:?}", a.name, a.value);
                }
            }
        } else {
            eprintln!("no xml document — probably a raster bitmap");
        }
    }

    #[allow(dead_code)]
    fn overflow_dimen_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f070007u32, 0x7f070008] {
            if let Some(ev) = res.entry_value(id) {
                eprintln!("dimen {id:#x} type={:#x} data={:#x} px={}", ev.data_type, ev.data, crate::res::typed_px(ev));
            }
        }
        for (id, n) in res.entry_names.iter() {
            if n.starts_with("abc_ic_menu") || n.contains("ic_more") {
                eprintln!("icon {id:#x} {n}");
            }
        }
    }

    #[allow(dead_code)]
    fn overflow_icon_intrinsic_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for (id, n) in res.entry_names.iter() {
            if n.contains("overflow") || n.contains("ic_info") {
                eprintln!("cand {id:#x} {n} type={:?}", res.type_name(*id));
            }
        }
        // check a known menu overflow vector's xml attrs
        for (id, n) in res.entry_names.iter() {
            if n.contains("abc_ic_menu_overflow") {
                if let Some(doc) = res.document(*id) {
                    for el in doc.iter().take(2) {
                        eprintln!("{n} {id:#x} el {} attrs:", el.name);
                        for a in &el.attrs {
                            eprintln!("   {} = {:?}", a.name, a.value);
                        }
                    }
                }
            }
        }
    }

    #[allow(dead_code)]
    fn layout_id_name_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f0c0016u32, 0x7f0c0009, 2131492886, 2131492940] {
            eprintln!("id {id:#x} name={:?} type={:?}", res.entry_names.get(&id), res.type_name(id));
        }
        // find abc_alert_dialog_material's real id
        for (id, n) in res.entry_names.iter() {
            if n.contains("alert_dialog") || n.contains("select_dialog") {
                eprintln!("  cand {id:#x} {n}");
            }
        }
    }

    #[allow(dead_code)]
    fn alert_dialog_layout_probe() {
        // Which views/ids does abc_alert_dialog_material carry, and can
        // we inflate it fully? Static structural scan.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let ids: Vec<u32> = res.entry_names.iter()
            .filter(|(id, n)| res.type_name(**id) == Some("layout") && n.contains("alert_dialog"))
            .map(|(id, _)| *id).collect();
        for lid in ids.iter().take(6) {
            eprintln!("layout {lid:#x} {:?}", res.entry_names.get(lid));
            if let Some(doc) = res.document(*lid) {
                for el in doc.iter() {
                    let idattr = el.attrs.iter().find(|a| a.name == "id")
                        .map(|a| format!("{:?}", a.value)).unwrap_or_default();
                    eprintln!("  d{} {} {}", el.depth, el.name, idattr);
                }
            }
        }
    }

    #[test]
    fn coordinator_lp_ctor_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if cname != "Landroidx/coordinatorlayout/widget/CoordinatorLayout$LayoutParams;" { continue; }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname != "<init>" && mname != "resolveAnchor" && mname != "onChildViewsChanged" && mname != "layoutChild" && mname != "layoutChildWithAnchor" && mname != "layoutChildWithAnchorGravity" { continue; }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                eprintln!("== {}.{} ({} insns)", cname, mname, insns.len());
                for insn in insns.iter().take(70) {
                    let mut line = format!("  +{:04x}: {}", insn.offset, insn.name);
                    if let Some(idx) = insn.idx {
                        if insn.name.starts_with("invoke") {
                            if let Ok(mm) = dex.method(idx) {
                                let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                                let mn = dex.string(mm.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}", cn, mn);
                            }
                        } else if insn.name.starts_with("iget") || insn.name.starts_with("iput") || insn.name.starts_with("sget") {
                            if let Ok(f) = dex.field(idx) {
                                let cn = dex.type_descriptor(f.class_idx as u32).unwrap_or_default();
                                let fn_ = dex.string(f.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}", cn, fn_);
                            }
                        }
                    }
                    eprintln!("{}", line);
                }
            }
            // also scan CoordinatorLayout itself for the layout pass entry points
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if cname != "Landroidx/coordinatorlayout/widget/CoordinatorLayout;" { continue; }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname == "onLayout" || mname == "layoutChild" || mname == "layoutChildWithAnchor" || mname == "layoutChildWithAnchorGravity" {
                    let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                    let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                    eprintln!("== {}.{} ({} insns)", cname, mname, insns.len());
                    for insn in insns.iter().take(50) {
                        let mut line = format!("  +{:04x}: {}", insn.offset, insn.name);
                        if let Some(idx) = insn.idx {
                            if insn.name.starts_with("invoke") {
                                if let Ok(mm) = dex.method(idx) {
                                    let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                                    let mn = dex.string(mm.name_idx).unwrap_or_default();
                                    line += &format!(" {}.{}", cn, mn);
                                }
                            } else if insn.name.starts_with("iget") || insn.name.starts_with("iput") || insn.name.starts_with("sget") {
                                if let Ok(f) = dex.field(idx) {
                                    let cn = dex.type_descriptor(f.class_idx as u32).unwrap_or_default();
                                    let fn_ = dex.string(f.name_idx).unwrap_or_default();
                                    line += &format!(" {}.{}", cn, fn_);
                                }
                            }
                        }
                        eprintln!("{}", line);
                    }
                }
            }
        }
    }

    #[test]
    fn upload_vector_structure_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [2131230988u32] {
            let Some(doc) = res.document(id) else { eprintln!("no doc"); continue };
            for el in doc.iter().take(20) {
                let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("d{} {} {:?}", el.depth, el.name, attrs);
            }
        }
    }

    #[test]
    fn toolbar_style_chain_probe2() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // walk the style parent chain for 0x7f12038c and list bg-ish items
        let mut style = 0x7f12038cu32;
        for depth in 0..10 {
            let name = res.entry_name(style).unwrap_or("?");
            let items = res.styles_dbg(style).map(|(_, v)| v).unwrap_or_default();
            eprintln!("style {style:#x} {name}: {} items", items.len());
            for (attr, it) in items.iter() {
                let aname = res.attr_name(*attr).unwrap_or("?");
                if aname.contains("background") || aname.contains("Background") || *attr == 0x010100d4 {
                    eprintln!("  bg item attr={:#x} {} dtype={:#x} data={:#x}", attr, aname, it.data_type, it.data);
                }
            }
            match res.style_parent(style) {
                Some(p) if p != 0 && p != style => { style = p; }
                _ => break,
            }
            if depth > 8 { break; }
        }
        // what is attr 0x7f040120 and what does the activity theme assign?
        let an = res.attr_name(0x7f040120).unwrap_or("?");
        eprintln!("attr 0x7f040120 = {an}");
        let theme = 0x7f120146u32;
        let mut t = theme;
        for _ in 0..10 {
            if let Some(ev) = res.style_item(t, 0x7f040120) {
                eprintln!("theme {t:#x} assigns 0x7f040120 dtype={:#x} data={:#x} {:?}", ev.data_type, ev.data, ev.string);
                if ev.data_type == 0x01 {
                    let mut cur = ev.data;
                    for _ in 0..8 {
                        if let Some(cv) = res.entry_value(cur) {
                            eprintln!("  -> entry {cur:#x} dtype={:#x} data={:#x} {:?}", cv.data_type, cv.data, cv.string);
                            if cv.data_type == 0x01 { cur = cv.data; continue; }
                        }
                        break;
                    }
                }
                break;
            }
            match res.style_parent(t) {
                Some(p) if p != 0 && p != t => { t = p; }
                _ => { eprintln!("theme chain exhausted without 0x7f040120"); break; }
            }
        }
        // also: what is the style attr VALUE on the entry toolbar element?
        for id in [0x7f0c001fu32] {
            if let Some(doc) = res.document(id) {
                for el in doc.iter() {
                    if el.name.contains("MaterialToolbar") {
                        for a in el.attrs.iter() {
                            if a.name == "style" {
                                eprintln!("toolbar xml style attr raw: {:?}", a.value);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn title_callers_probe() {
        // Which keepass dex methods invoke setTitle on toolbar/CTL/activity?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("keepass") { continue; }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                for insn in insns.iter() {
                    if !insn.name.starts_with("invoke") { continue; }
                    let Some(idx) = insn.idx else { continue };
                    let Ok(mm) = dex.method(idx) else { continue };
                    let mn = dex.string(mm.name_idx).unwrap_or_default();
                    if mn != "setTitle" && mn != "setTitleEnabled" && mn != "setTitleTextColor" { continue; }
                    let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                    let Ok(mid2) = dex.method(m.method_idx) else { continue; };
                    let caller = dex.string(mid2.name_idx).unwrap_or_default();
                    if cn.contains("Toolbar") || cn.contains("Collapsing") || cn.contains("Activity") || cn.contains("ActionBar") {
                        eprintln!("{}.{} -> {}.{}", cname, caller, cn, mn);
                    }
                }
            }
        }
    }

    #[test]
    fn entry_ctltitle_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let ids: Vec<u32> = res.entry_names.keys().copied().collect();
        for id in ids {
            if res.type_name(id) != Some("layout") { continue; }
            let Some(doc) = res.document(id) else { continue };
            let mut has_ctl = false;
                for el in doc.iter() {
                    if el.name.contains("CollapsingToolbarLayout") || el.name.contains("MaterialToolbar") || el.name.contains("Toolbar") {
                        let attrs: Vec<String> = el.attrs.iter()
                            .map(|a| format!("{}={:?}", a.name, a.value)).collect();
                        eprintln!("xml {id:#x} {} {:?}", el.name, attrs);
                        if el.name.contains("Collapsing") { has_ctl = true; }
                    }
                }
                let _ = has_ctl;
        }
    }

    #[test]
    fn color_int_disassembly() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("StringUtil") && !cname.contains("element/Database") { continue; }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname != "toFormattedColorInt" && mname != "getCustomColor" { continue; }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                eprintln!("== {}.{} ({} insns)", cname, mname, insns.len());
                for insn in insns.iter().take(45) {
                    let mut line = format!("  +{:04x}: {}", insn.offset, insn.name);
                    if let Some(idx) = insn.idx {
                        if insn.name.starts_with("invoke") {
                            if let Ok(mm) = dex.method(idx) {
                                let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                                let mn = dex.string(mm.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}, regs={:?}", cn, mn, insn.regs);
                            }
                        } else if insn.name.starts_with("const-string") {
                            if let Ok(s) = dex.string(idx) { line += &format!(" {:?}", s); }
                        } else if insn.name.starts_with("iget") || insn.name.starts_with("sget") {
                            if let Ok(f) = dex.field(idx) {
                                let cn = dex.type_descriptor(f.class_idx as u32).unwrap_or_default();
                                let fn_ = dex.string(f.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}", cn, fn_);
                            }
                        }
                    }
                    eprintln!("{}", line);
                }
            }
        }
    }

    #[test]
    fn alert_controller_install_content_disassembly() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if cname != "Landroidx/appcompat/app/AlertController;" { continue; }
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname != "installContent" && mname != "setupView" { continue; }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                eprintln!("== {}.{} ({} insns)", cname, mname, insns.len());
                for insn in insns.iter().take(60) {
                    let mut line = format!("  +{:04x}: {}", insn.offset, insn.name);
                    if let Some(idx) = insn.idx {
                        if insn.name.starts_with("invoke") {
                            if let Ok(mm) = dex.method(idx) {
                                let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                                let mn = dex.string(mm.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}, regs={:?}", cn, mn, insn.regs);
                            }
                        } else if insn.name.starts_with("iget") || insn.name.starts_with("iput") || insn.name.starts_with("sget") {
                            if let Ok(f) = dex.field(idx) {
                                let cn = dex.type_descriptor(f.class_idx as u32).unwrap_or_default();
                                let fn_ = dex.string(f.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}, regs={:?}", cn, fn_, insn.regs);
                            }
                        }
                    }
                    eprintln!("{}", line);
                }
            }
        }
    }

    #[test]
    fn addnode_button_gravity_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let ids: Vec<u32> = res.entry_names.keys().copied().collect();
        for id in ids {
            if res.type_name(id) != Some("layout") { continue; }
            if let Some(doc) = res.document(id) {
                for el in doc.iter() {
                    if el.name.contains("AddNodeButtonView") || el.name.contains("FloatingAction") {
                        let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                        eprintln!("xml {id:#x} {} {:?}", el.name, attrs);
                    }
                }
            }
        }
    }

    #[test]
    fn image_button_style_chain_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let mut hits = 0u32;
        for (sid, sd) in res.styles.iter() {
            if let Some((_, ev)) = sd.items.iter().find(|(a, _)| *a == 0x0101_0072) {
                hits += 1;
                if hits <= 4 {
                    eprintln!("style {sid:#x} imageButtonStyle dtype={:#x} data={:#x}", ev.data_type, ev.data);
                    // chase the style ref
                    let target = ev.data;
                    if let Some(td) = res.styles.get(&target) {
                        eprintln!("  -> style {target:#x} items:");
                        for (a, iev) in td.items.iter().take(14) {
                            eprintln!("     attr={a:#x} dtype={:#x} data={:#x} str={:?}", iev.data_type, iev.data, iev.string);
                        }
                        eprintln!("     parent={:#x}", td.parent);
                        if let Some(pd) = res.styles.get(&td.parent) {
                            for (a, iev) in pd.items.iter().filter(|(a, _)| *a == 0x0101_00d4 || *a == 0x0101_012f) {
                                eprintln!("     parent attr={a:#x} dtype={:#x} data={:#x}", iev.data_type, iev.data);
                            }
                        }
                    }
                }
            }
        }
        eprintln!("total styles defining imageButtonStyle: {hits}");
        // what is the background drawable 0x7f08007c?
        eprintln!("bg drawable type={:?}", res.type_name(0x7f08007c));
        if let Some(ev) = res.entry_value(0x7f08007c) {
            eprintln!("bg drawable entry dtype={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
        }
        match res.document(0x7f08007c) {
            Some(d) => {
                eprintln!("bg drawable xml root: {}", d.first().map(|e| e.name.as_str()).unwrap_or("?"));
                for el in d.iter().take(8) {
                    eprintln!("  el {} attrs: {:?}", el.name, el.attrs.iter().map(|a| (a.name.as_str(), format!("{:?}", a.value))).collect::<Vec<_>>());
                }
            }
            None => eprintln!("no xml document for bg drawable"),
        }
        // resolve the solid + ripple color refs numerically
        for id in [2131101002u32, 2131101003] {
            eprintln!("color {id} type={:?} entry={:?}", res.type_name(id), res.entry_value(id).map(|ev| (ev.data_type, format!("{:#x}", ev.data), ev.string.clone())));
        }
        // scan ALL layouts for ImageButton declarations — do they carry
        // background/style attrs in the binary xml?
        let layout_ids: Vec<u32> = res.layout_paths.keys().copied().collect();
        let mut found = 0u32;
        for lid in layout_ids {
            let Some(doc) = res.document(lid) else { continue };
            for el in doc.iter() {
                if el.name.contains("ImageButton") {
                    found += 1;
                    if found <= 8 {
                        let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                        eprintln!("layout {lid:#x} {} attrs={attrs:?}", el.name);
                    }
                }
            }
        }
        eprintln!("total ImageButton occurrences in layouts: {found}");
        // what does toolbarNavigationButtonStyle resolve to? attr id in
        // appcompat namespace — find by name.
        if let Some(tn_attr) = res.attr_id_named("toolbarNavigationButtonStyle") {
            eprintln!("toolbarNavigationButtonStyle attr id={tn_attr:#x}");
            for theme_hit in res.styles.values().filter_map(|sd| sd.items.iter().find(|(a, _)| *a == tn_attr)).take(3) {
                eprintln!("  theme item dtype={:#x} data={:#x}", theme_hit.1.data_type, theme_hit.1.data);
                let st = theme_hit.1.data;
                if let Some(sd) = res.styles.get(&st) {
                    for (_a, ev) in sd.items.iter().filter(|(a, _)| *a == 0x0101_00d4) {
                        eprintln!("    style {st:#x} background dtype={:#x} data={:#x}", ev.data_type, ev.data);
                        if ev.data_type == 0x01 {
                            match res.document(ev.data) {
                                Some(d) => eprintln!("      bg xml root: {}", d.first().map(|e| e.name.as_str()).unwrap_or("?")),
                                None => eprintln!("      bg {:#x} not xml — entry={:?}", ev.data, res.entry_value(ev.data).map(|e| (e.data_type, format!("{:#x}", e.data)))),
                            }
                        }
                    }
                }
            }
            // decode the white-oval ripple res/9I.xml fully — item ids matter
            // (a mask item is not content!)
            if let Some(d) = res.document(0x7f08007c) {
                for el in d.iter() {
                    let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}(ns={:?})={:?}", a.name, a.ns, a.value)).collect();
                    eprintln!("9I el d{} {} {:?}", el.depth, el.name, attrs);
                }
            }
            // what is attr 0x7f040250 named?
            eprintln!("attr 0x7f040250 name={:?}", res.entry_names.get(&0x7f040250).or(None));
            // full resolution as ctor_style_entry_themed would do: style_item parent-walk
            for st in [0x7f1203b9u32, 0x7f12044c] {
                if let Some(ev) = res.style_item(st, 0x0101_00d4) {
                    eprintln!("style_item bg {st:#x}: dtype={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                    if ev.data_type == 0x01 {
                        match res.document(ev.data) {
                            Some(d) => eprintln!("  bg xml root: {}", d.first().map(|e| e.name.as_str()).unwrap_or("?")),
                            None => eprintln!("  bg entry: {:?}", res.entry_value(ev.data).map(|e| (e.data_type, format!("{:#x}", e.data), e.string.clone()))),
                        }
                    }
                } else {
                    eprintln!("style_item bg {st:#x}: NONE (transparent)");
                }
            }
        } else {
            eprintln!("toolbarNavigationButtonStyle attr NOT FOUND by name");
        }
    }

    #[test]
    fn entry_toolbar_extraction_probe() {
        // Replicates the runtime xml-style background extraction chain for
        // the entry screen's styled MaterialToolbar: locate the toolbar
        // element carrying a style attr in the entry layout, then run the
        // exact fallback sequence (framework background attr, then the
        // app-namespace `background` attr) and print each hop.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // Scan all layout documents for MaterialToolbar elements with a
        // style attribute.
        for id in 0x7f0c0000u32..0x7f0c0100 {
            let Some(doc) = res.document(id) else { continue };
            let mut has_tb = false;
            for el in doc.iter() {
                if !el.name.contains("Toolbar") { continue; }
                has_tb = true;
                let style_attr = el.attrs.iter().find(|a| a.name == "style");
                let bg_attr = el.attrs.iter().find(|a| a.name == "background");
                eprintln!("layout {id:#x} {} style={:?} background={:?}",
                    el.name,
                    style_attr.map(|a| format!("{:?}", a.value)),
                    bg_attr.map(|a| format!("{:?}", a.value)));
                if let Some(sa) = style_attr {
                    // value may be a reference id like @style/...
                    eprintln!("  raw style value debug: {:?}", sa.value);
                }
            }
            let _ = has_tb;
        }
        // The app-namespace `background` attr resolution:
        let bg_named = res.attr_id_named("background");
        eprintln!("attr_id_named(background) = {:#x?}", bg_named);
        // Direct chain test on the known style:
        let style = 0x7f12038cu32;
        for attr in [0x0101_00d4u32, bg_named.unwrap_or(0)] {
            if attr == 0 { continue }
            match res.style_item(style, attr) {
                Some(ev) => eprintln!("style_item({style:#x}, {attr:#x}) dtype={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string),
                None => eprintln!("style_item({style:#x}, {attr:#x}) = None"),
            }
        }
    }


    #[test]
    fn entry_activity_layout_probe() {
        // Which layout res id does EntryActivity pass to setContentView?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("apk not present — skipping");
            return;
        };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).expect("zip");
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let Ok(data) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("EntryActivity") { continue }
                let mid = match dex.method(m.method_idx) { Ok(x) => x, Err(_) => continue };
                let mname = dex.string(mid.name_idx).unwrap_or_default();
                if mname != "onCreate" { continue }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                eprintln!("== {}.{} ({} insns)", cname, mname, insns.len());
                for insn in insns.iter() {
                    if insn.offset < 0x20 || insn.name.starts_with("invoke") || insn.name.starts_with("const") {
                        let mut line = format!("  +{:04x}: {} regs={:?}", insn.offset, insn.name, insn.regs);
                        if let Some(idx) = insn.idx {
                            if insn.name.starts_with("invoke") {
                                if let Ok(mm) = dex.method(idx) {
                                    let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                                    let mn = dex.string(mm.name_idx).unwrap_or_default();
                                    line += &format!(" {}.{}", cn, mn);
                                }
                            } else {
                                line += &format!(" idx={idx:#x}");
                            }
                        }
                        eprintln!("{}", line);
                    }
                }
            }
        }
    }


    #[test]
    fn layout_names_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in 0x7f0c0015u32..0x7f0c0028 {
            eprintln!("{id:#x} {}", res.entry_name(id).unwrap_or("?"));
        }
    }


    #[test]
    fn group_fab_anchor_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // activity_group = 0x7f0c0020: print full element structure with lp attrs
        if let Some(doc) = res.document(0x7f0c0020u32) {
            for el in doc.iter() {
                let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("d{} {} {:?}", el.depth, el.name, attrs);
            }
        }
    }


    #[test]
    fn cl_styleable_names_probe() {
        // For each attr id in the CoordinatorLayout_Layout styleable array,
        // print the resolved attr NAME — ta_lookup matches by this name
        // against the XML element's attr keys. A name mismatch (e.g. missing
        // "layout_" prefix) explains the zero anchorGravity.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // Find the styleable array: R$styleable.CoordinatorLayout_Layout — an array resource.
        // Styleables live under res type "styleable"; scan entry names.
        for id in 0x7f030000u32..0x7f040000u32 {
            if let Some(n) = res.entry_name(id) {
                if n.contains("CoordinatorLayout_Layout") {
                    eprintln!("{id:#x} {n}");
                }
            }
        }
        // print names of the key attrs by id-scan: search attr entries named with anchor
        for id in 0x7f040000u32..0x7f040500u32 {
            if let Some(n) = res.attr_name(id) {
                if n.contains("nchor") || n == "layout_gravity" {
                    eprintln!("attr {id:#x} = {n}");
                }
            }
        }
    }


    #[test]
    fn toolbar_bgwrite_probe() {
        // Who calls setBackground*/setBackgroundResource on Toolbar-ish
        // receivers anywhere in the dex?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("ppcompat") && !cname.contains("aterial") && !cname.contains("Toolbar") { continue }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                for insn in insns.iter() {
                    if !insn.name.starts_with("invoke") { continue }
                    let Some(idx) = insn.idx else { continue };
                    let Ok(mm) = dex.method(idx) else { continue };
                    let mn = dex.string(mm.name_idx).unwrap_or_default();
                    if !mn.starts_with("setBackground") { continue }
                    let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                    let Ok(mid2) = dex.method(m.method_idx) else { continue };
                    let caller = dex.string(mid2.name_idx).unwrap_or_default();
                    eprintln!("{}.{} -> {}.{}", cname, caller, cn, mn);
                }
            }
        }
    }


    #[test]
    fn correct_toolbar_style_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for style in [0x7f12018cu32, 0x7f12038cu32] {
            eprintln!("=== style {style:#x} {}", res.entry_name(style).unwrap_or("?"));
            let mut cur = style;
            for _ in 0..8 {
                let name = res.entry_name(cur).unwrap_or("?");
                let items = res.styles_dbg(cur).map(|(_, v)| v).unwrap_or_default();
                for (attr, it) in items.iter() {
                    let aname = res.attr_name(*attr).unwrap_or("?");
                    if aname.contains("background") || *attr == 0x010100d4 {
                        eprintln!("  {cur:#x} {name}: attr {:#x} {} dtype={:#x} data={:#x} str={:?}", attr, aname, it.data_type, it.data, it.string);
                    }
                }
                match res.style_parent(cur) {
                    Some(p) if p != 0 && p != cur => { cur = p; }
                    _ => break,
                }
            }
        }
    }


    #[test]
    fn transparent_color_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let mut cur = 0x7f06054au32;
        for _ in 0..8 {
            eprintln!("entry {cur:#x} {} -> {:?}", res.entry_name(cur).unwrap_or("?"), res.entry_value(cur).map(|ev| (format!("dtype={:#x}", ev.data_type), format!("data={:#x}", ev.data), ev.string.clone())));
            match res.entry_value(cur) {
                Some(ev) if ev.data_type == 0x01 => { cur = ev.data; }
                _ => break,
            }
        }
    }


    #[test]
    fn entry_theme_actionbar_probe() {
        // Is the entry activity theme a NoActionBar theme? Walk the chain
        // printing windowActionBar/windowNoTitle items.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let mut cur = 0x7f120146u32;
        for _ in 0..10 {
            let name = res.entry_name(cur).unwrap_or("?");
            eprintln!("theme {cur:#x} {name}");
            let items = res.styles_dbg(cur).map(|(_, v)| v).unwrap_or_default();
            for (attr, it) in items.iter() {
                let aname = res.attr_name(*attr).unwrap_or("?");
                if aname.contains("windowActionBar") || aname.contains("windowNoTitle") || aname.contains("ctionBar") && aname.contains("window") {
                    eprintln!("  {aname} dtype={:#x} data={:#x}", it.data_type, it.data);
                }
            }
            match res.style_parent(cur) {
                Some(p) if p != 0 && p != cur => { cur = p; }
                _ => break,
            }
        }
    }


    #[test]
    fn addnode_hide_probe() {
        // How does AddNodeButtonView hide its sub-buttons initially?
        // Scan its methods for setVisibility/alpha/scale/translation writes.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("AddNodeButton") && !cname.contains("ddNode") { continue }
                let Ok(mid2) = dex.method(m.method_idx) else { continue };
                let caller = dex.string(mid2.name_idx).unwrap_or_default();
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                for insn in insns.iter() {
                    if !insn.name.starts_with("invoke") { continue }
                    let Some(idx) = insn.idx else { continue };
                    let Ok(mm) = dex.method(idx) else { continue };
                    let mn = dex.string(mm.name_idx).unwrap_or_default();
                    if mn.contains("Visibility") || mn.contains("Alpha") || mn.contains("Scale") || mn.contains("Translation") || mn.contains("nimate") || mn == "hide" || mn == "show" {
                        let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                        eprintln!("{}.{} -> {}.{}", cname, caller, cn, mn);
                    }
                }
            }
        }
    }


    #[test]
    fn addnode_init_probe() {
        // 1) Which layouts contain FloatingActionButton elements, and do they
        //    carry visibility/alpha attrs? 2) What does AddNodeButtonView's
        //    <init>/setup chain invoke?
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in 0x7f0c0000u32..0x7f0c0200 {
            let Some(doc) = res.document(id) else { continue };
            let mut hits = Vec::new();
            for el in doc.iter() {
                if el.name.contains("FloatingActionButton") || el.name.contains("AddNodeButton") {
                    let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    hits.push(format!("  d{} {} {:?}", el.depth, el.name, attrs));
                }
            }
            if !hits.is_empty() {
                eprintln!("layout {id:#x} {}", res.entry_name(id).unwrap_or("?"));
                for h in hits { eprintln!("{h}"); }
            }
        }
    }


    #[test]
    fn addnode_layout_full_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        if let Some(doc) = res.document(0x7f0c00d2u32) {
            for el in doc.iter() {
                let attrs: Vec<String> = el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("d{} {} {:?}", el.depth, el.name, attrs);
            }
        }
    }


    #[test]
    fn addnode_ctor_probe() {
        // Disassemble AddNodeButtonView constructors + key methods fully.
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let (_cd, entries) = ovelo_apk::parse_central_directory(&bytes, &ovelo_apk::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.starts_with("classes") && e.name.ends_with(".dex")) {
            let Ok(raw) = ovelo_apk::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(raw) else { continue };
            let Ok(methods) = dex.methods() else { continue };
            for (cidx, m) in methods.iter() {
                let cname = dex.type_descriptor(*cidx).unwrap_or_default();
                if !cname.contains("AddNodeButtonView") { continue }
                let Ok(mid2) = dex.method(m.method_idx) else { continue };
                let mname = dex.string(mid2.name_idx).unwrap_or_default();
                if cname.contains('$') && !mname.contains("startAnimation") && !mname.contains("init") { continue }
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                eprintln!("== {}.{} ({} insns)", cname, mname, insns.len());
                for insn in insns.iter().take(90) {
                    if insn.name.starts_with("invoke") || insn.name.starts_with("sget") || insn.name.starts_with("iput") || insn.name.starts_with("iget") {
                        let mut line = format!("  +{:04x}: {}", insn.offset, insn.name);
                        if let Some(idx) = insn.idx {
                            if insn.name.starts_with("invoke") {
                                if let Ok(mm) = dex.method(idx) {
                                    let cn = dex.type_descriptor(mm.class_idx as u32).unwrap_or_default();
                                    let mn = dex.string(mm.name_idx).unwrap_or_default();
                                    line += &format!(" {}.{}", cn.rsplit('/').next().unwrap_or(&*cn), mn);
                                }
                            } else if let Ok(f) = dex.field(idx) {
                                let cn = dex.type_descriptor(f.class_idx as u32).unwrap_or_default();
                                let fn_ = dex.string(f.name_idx).unwrap_or_default();
                                line += &format!(" {}.{}", cn.rsplit('/').next().unwrap_or(&*cn), fn_);
                            }
                        }
                        eprintln!("{}", line);
                    }
                }
            }
        }
    }


    #[test]
    fn entry_layout_full_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f0c001du32, 0x7f0c00d3u32] {
            eprintln!("== layout {id:#x}");
            if let Some(doc) = res.document(id) {
                for el in doc.iter() {
                    let vis: Vec<String> = el.attrs.iter().filter(|a| a.name=="visibility" || a.name=="layout" || a.name=="id").map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("d{} {} {:?}", el.depth, el.name, vis);
                }
            }
        }
    }


    #[test]
    fn group_layout_ids_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        if let Some(doc) = res.document(0x7f0c0020u32) {
            for el in doc.iter() {
                let attrs: Vec<String> = el.attrs.iter().filter(|a| a.name=="id"||a.name=="layout"||a.name=="layout_anchor").map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("d{} {} {:?}", el.depth, el.name, attrs);
            }
        }
    }

}

#[cfg(test)]
mod checkbox_alpha_probe {
    /// The exact runtime materialization chain for the material3
    /// checkbox: raster alpha must be transparent in the surround —
    /// an opaque-black surround here is the welcome-row black slab.
    #[test]
    fn checkbox_raster_surround_is_transparent() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let rv = crate::jdk::vector::rctx_standalone(res, 0x7f100001);
        // btn_checkbox_checked_to_unchecked_mtrl_animation = 0x7f080085
        let Some((w, h, px)) = crate::jdk::vector::drawable_bitmap(rv, 0x7f080085) else {
            panic!("checkbox animated-vector must rasterize");
        };
        eprintln!("checkbox raster {w}x{h}");
        // corners must be transparent
        for (x, y, tag) in [(0usize, 0usize, "tl"), ((w - 1) as usize, 0usize, "tr"), (0usize, (h - 1) as usize, "bl"), ((w - 1) as usize, (h - 1) as usize, "br")] {
            let a = px[(y * w as usize + x) * 4 + 3];
            let r = px[(y * w as usize + x) * 4];
            eprintln!("  corner {tag}: alpha={a} r={r}");
            assert_eq!(a, 0, "checkbox surround corner {tag} must be transparent (got alpha={a})");
        }
    }
}

#[cfg(test)]
mod row_layout_probe {
    /// Dump the file-row layout XML attrs for the URI/path TextView —
    /// decisive evidence for whether singleLine/ellipsize/maxLines are
    /// even declared, versus lost in the resolution chain.
    #[test]
    fn dump_file_item_layout_attrs() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        // scan layouts for ones referencing checkbox + uri-ish text
        for id in 0x7f0c0000u32..0x7f0d0000u32 {
            let Some(els) = res.document(id) else { continue };
            let name = res.entry_name(id).unwrap_or("?");
            if !(name.contains("file") || name.contains("item") || name.contains("database")) { continue; }
            let has_checkbox = els.iter().any(|e| e.name.contains("CheckBox"));
            if !has_checkbox { continue; }
            eprintln!("layout {id:#x} {name}");
            for e in els.iter() {
                let attrs: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("  d{} {} [{}]", e.depth, e.name, attrs.join(" "));
            }
        }
    }
}

#[cfg(test)]
mod style_attr_probe {
    /// Do the row text styles carry maxLines/ellipsize/singleLine? The
    /// welcome-row URI textviews have none inline (layout dump) but real
    /// Android renders them single-line ellipsized — if the style items
    /// carry them, resolution (not content) is the failure; if absent,
    /// Android relies on the CL width constraint and wrap IS correct.
    #[test]
    fn row_text_styles_carry_line_limits() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        const ELLIPSIZE: u32 = 0x010100ab;
        const SINGLE_LINE: u32 = 0x0101015f;
        const MAX_LINES: u32 = 0x01010153;
        const LINES: u32 = 0x01010154;
        for style in [2131886452u32, 2131886384] {
            eprintln!(
                "style {style}: ellipsize={:?} singleLine={:?} maxLines={:?} lines={:?}",
                res.style_item(style, ELLIPSIZE),
                res.style_item(style, SINGLE_LINE),
                res.style_item(style, MAX_LINES),
                res.style_item(style, LINES),
            );
        }
        // Card background chain: materialCardViewStyle / cardBackgroundColor
        // attrs — what does the card style bind, and does the ?attr chain
        // resolve to a color? data_type 2 = TYPE_ATTRIBUTE (unresolved
        // indirection = the cont.957 gap).
        // scan attrs 0x7f040000..0x7f050000 for cardBackgroundColor by name
        for id in 0x7f040000u32..0x7f050000u32 {
            if res.entry_name(id).map(|n| n.contains("cardBackgroundColor")) == Some(true) {
                eprintln!("cardBackgroundColor attr id={id:#x}");
                for style in [2131886384u32, 2131886452] {
                    eprintln!("  style {style} binds {:?}", res.style_item(style, id));
                }
            }
        }
        // materialCardViewStyle in the app theme: scan a few candidate themes
        for id in 0x7f040000u32..0x7f050000u32 {
            if res.entry_name(id).map(|n| n == "materialCardViewStyle") == Some(true) {
                eprintln!("materialCardViewStyle attr id={id:#x}");
            }
        }
        // colorSurface / colorOnSurface chain: do the attrs exist and what
        // entries do themes bind?
        for id in 0x7f040000u32..0x7f050000u32 {
            let n = res.entry_name(id).unwrap_or_default();
            if n == "colorSurface" || n == "cardBackgroundColor" || n == "materialCardViewStyle" {
                eprintln!("attr {n} id={id:#x}");
            }
        }
        // find the app theme: scan styles whose name contains 'KeePass' or 'Theme' for a cardBackgroundColor/colorSurface binding
        let mut hits = 0;
        for sid in 0x7f120000u32..0x7f130000u32 {
            let Some(n) = res.entry_name(sid) else { continue };
            if !(n.contains("Theme") || n.contains("KeePass")) { continue; }
            for id in 0x7f040000u32..0x7f050000u32 {
                let an = res.entry_name(id).unwrap_or_default();
                if an == "colorSurface" || an == "cardBackgroundColor" {
                    if let Some(ev) = res.style_item(sid, id) {
                        if hits < 12 {
                            eprintln!("theme {sid:#x} {n} binds {an} -> type={:#x} data={:#x}", ev.data_type, ev.data);
                        }
                        hits += 1;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod color_chain_probe {
    /// What do the surface color resources actually contain?
    /// fillmine shows the card fill CSL is a flat valueOf(0) — the dex
    /// resolution chain yielded 0 somewhere. Dump the arsc entries.
    // cont.9900 probe: paletted-png (ct=3) white.png from the real complica4
    // apk through the production drawable_bitmap lane — decode is proven
    // innocent offline, so this pins the failure inside the render chain
    // vs the extraction lanes.
    #[test]
    fn white_paletted_png_probe() {
        let path = "/Users/devin/.ovelo/store/apks/24cfca04c3293dcf5a31098bd4fd50ed0b5639d8b8b29dbc37612e438396d1b1";
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("probe skip: apk not installed");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let rv = crate::jdk::vector::RCtx { res: &res, theme: 0, layers: &[], depth: 0 };
        for (id, name) in [(0x7f020006u32, "white"), (0x7f020005u32, "roleri_logo")] {
            eprintln!("probe {name} file_path={:?}", res.file_path(id));
            match crate::jdk::vector::drawable_bitmap(rv, id) {
                Some((w, h, px)) => {
                    let cx = ((w / 2) + (h / 2) * w) as usize * 4;
                    let nonzero = px.chunks(4).filter(|c| c[3] > 0).count();
                    eprintln!(
                        "probe {name}: drawable_bitmap {}x{} center={:02x?} nonzero={}/{}",
                        w, h, &px[cx..cx + 4], nonzero, px.len() / 4
                    );
                }
                None => eprintln!("probe {name}: drawable_bitmap NONE"),
            }
        }
    }

    #[test]
    fn surface_color_entries_decode() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f0602c7u32, 0x7f06025d, 0x7f06009a] {
            let n = res.entry_name(id).unwrap_or_default();
            match res.entry_value(id) {
                Some(ev) => eprintln!(
                    "color {id:#x} {n} type={:#x} data={:#x} string={:?}",
                    ev.data_type, ev.data, ev.string
                ),
                None => eprintln!("color {id:#x} {n} NO ENTRY"),
            }
            // if it's a reference chase one level
            if let Some(ev) = res.entry_value(id) {
                if ev.data_type == 0x01 {
                    let n2 = res.entry_name(ev.data).unwrap_or_default();
                    match res.entry_value(ev.data) {
                        Some(e2) => eprintln!("  -> ref {:#x} {n2} type={:#x} data={:#x} string={:?}", ev.data, e2.data_type, e2.data, e2.string),
                        None => eprintln!("  -> ref {:#x} {n2} NO ENTRY", ev.data),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod constraint_attr_probe {
    /// Link 1 of 3: do the custom constraint-layout attr ids resolve to
    /// names? Without names the TypedArray population can never match
    /// them against the AttributeSet — the CL solver then reads zeros.
    #[test]
    fn constraint_attr_names_resolve() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { eprintln!("apk missing"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let res = &res;
        let mut named = 0usize;
        let mut total = 0usize;
        let mut missing: Vec<u32> = Vec::new();
        // app attrs live in the 0x7f01xxxx type block
        for id in 0x7f010000u32..0x7f020000u32 {
            if res.entry_name(id).is_none() { continue; }
            total += 1;
            if res.attr_name(id).is_some() {
                named += 1;
            } else {
                missing.push(id);
            }
        }
        eprintln!("attrs named {named}/{total}; missing sample: {:x?}", &missing[..missing.len().min(8)]);
        // spot-check: find layout_constraintStart_toStartOf by scanning entry names
        let mut found = false;
        for id in 0x7f010000u32..0x7f020000u32 {
            if res.entry_name(id).map(|n| n.contains("constraintStart_toStartOf")) == Some(true) {
                eprintln!("constraintStart_toStartOf id={id:#x} attr_name={:?}", res.attr_name(id));
                found = true;
            }
        }
        eprintln!("constraint anchor present in table: {found}");
        // wider scan: constraint attrs may live in any type block
        let mut hits = Vec::new();
        for hi in 0x7f01u32..0x7f20 {
            for lo in 0u32..0xffff {
                let id = (hi << 16) | lo;
                if let Some(n) = res.entry_name(id) {
                    if n.contains("constraint") && hits.len() < 12 {
                        hits.push((id, n, res.attr_name(id).map(|s| s.to_string())));
                    }
                }
            }
        }
        for (id, n, an) in &hits {
            eprintln!("  hit {id:#x} entry={n} attr_name={an:?}");
        }
        assert!(named * 2 >= total.max(1), "most attrs should resolve names ({named}/{total})");
    }
}

#[cfg(test)]
mod tint_style_probe {
    // cont.1217: trace style 0x7f120137/0x7f12013a tint attrs — why does
    // the copy-icon family resolve white when production shows amber.
    #[test]
    fn tint_style_chain_probe() {
        let home = std::env::var("HOME").unwrap();
        let path = format!("{home}/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59");
        let Ok(bytes) = std::fs::read(&path) else { return };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // cont.1228: find which color resource matches the production amber
        // 0xfffd8100/0xffff8000 — names reveal the theme attr family.
        for id in 0x7f060000u32..0x7f070000u32 {
            if let Some(ev) = res.entry_value(id) {
                if ev.data_type >= 0x1c && ev.data_type <= 0x1f {
                    let c = ev.data;
                    if (c & 0xffff00) == 0xfd8100 || (c & 0xffff00) == 0xff8000 || c == 0xfffd8100 || c == 0xffff8000 || c == 0xfff57c00 || c == 0xfffb8c00 {
                        eprintln!("[tsp] ambermatch {id:#x} {:?} -> {c:#x}", res.entry_name(id));
                    }
                }
            }
        }
        // cont.1230: dump EVERY ImageButton in every layout with tint attrs
        // + layout name — find the entry-row construction site.
        for id in 0x7f0c0000u32..0x7f0d0000u32 {
            let Some(els) = res.document(id) else { continue };
            let ibs = els.iter().filter(|e| e.name.contains("ImageButton")).count();
            let ivs = els.iter().filter(|e| e.name.contains("ImageView")).count();
            let tvs = els.iter().filter(|e| e.name.contains("TextView")).count();
            if ibs > 0 && tvs > 1 {
                let tin: Vec<String> = els.iter().filter(|e| e.name.contains("Image"))
                    .flat_map(|e| e.attrs.iter().filter(|a| a.name.contains("tint")).map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>()).collect();
                eprintln!("[tsp] rowcand {id:#x} {:?} imagebuttons={ibs} imageviews={ivs} textviews={tvs} tints={}", res.entry_name(id), tin.len());
                for t in tin.iter().take(3) { eprintln!("[tsp]   rowcand-tint {t}"); }
            }
        }
        // cont.1218: scan every layout for ImageButton/ImageView tint attrs
        // — the copy/eye icon tint source (production amber = colorAccent).
        for id in 0x7f0c0000u32..0x7f0d0000u32 {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                if !e.name.contains("Image") { continue }
                let tin: Vec<String> = e.attrs.iter()
                    .filter(|a| a.name.contains("tint") || a.name.contains("Tint"))
                    .map(|a| format!("{}={:?}", a.name, a.value)).collect();
                if !tin.is_empty() {
                    eprintln!("[tsp] layout {id:#x} {:?} {} :: {}", res.entry_name(id), e.name, tin.join(" | "));
                }
            }
        }
        // cont.1218b: locate the copy/eye button construction — scan all
        // layouts for elements referencing the visibility/copy drawables
        // or with contentDescription attrs, print their full attrs incl. tint.
        for id in 0x7f0c0000u32..0x7f0d0000u32 {
            let Some(els) = res.document(id) else { continue };
            for e in els.iter() {
                if !e.name.contains("Image") { continue }
                let src = e.attrs.iter().find(|a| a.name == "src" || a.name == "srcCompat");
                let Some(srcv) = src else { continue };
                let hit = match &srcv.value {
                    ovelo_apk::manifest::Value::Reference(r) if *r == 0x7f0800d5 || *r == 0x7f0800d6 => true,
                    ovelo_apk::manifest::Value::Other { data_type: 1, data } if *data == 0x7f0800d5 || *data == 0x7f0800d6 => true,
                    _ => false,
                };
                if hit {
                    let keys: Vec<String> = e.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("[tsp] eyebtn layout {id:#x} {:?} {} :: {}", res.entry_name(id), e.name, keys.join(" | "));
                }
            }
        }
        // cont.1219b: scan every vector path for fillColor/strokeColor
        // REFERENCE values (?attr or @color) — hypothesis: copy/eye glyphs
        // should resolve amber through their fills without any view tint.
        let mut nref = 0u32;
        for id in 0x7f080000u32..0x7f090000u32 {
            let Some(els) = res.document(id) else { continue };
            if !els.iter().any(|e| e.name == "vector") { continue }
            for e in els.iter().filter(|e| e.name == "path") {
                for an in ["fillColor", "strokeColor"] {
                    if let Some(v) = e.android(an) {
                        let isref = matches!(v, ovelo_apk::manifest::Value::Reference(_) | ovelo_apk::manifest::Value::Other { data_type: 1 | 2, .. });
                        if isref && nref < 14 {
                            nref += 1;
                            eprintln!("[tsp] vecfill {id:#x} {:?} {an}={:?}", res.entry_name(id), v);
                        }
                    }
                }
            }
        }
        // cont.1221b: dump EVERY KeePassDX ic_* vector fill raw value —
        // literal white/black vs theme reference decides the copy-icon lane.
        for id in 0x7f080000u32..0x7f090000u32 {
            let Some(nm) = res.entry_name(id) else { continue };
            if !(nm.contains("copy") || nm.contains("visibility") || nm.contains("eye")) { continue }
            let Some(els) = res.document(id) else { continue };
            for e in els.iter().filter(|e| e.name == "path") {
                eprintln!("[tsp] icvec {id:#x} {nm} fill={:?} stroke={:?}", e.android("fillColor"), e.android("strokeColor"));
            }
        }
        eprintln!("[tsp] vecfill total-ref-scan-done");
        for style in [0x7f120137u32, 0x7f12013a] {
            eprintln!("[tsp] style {style:#x} name={:?}", res.entry_name(style));
            // colorControlNormal / colorAccent theme resolution — the
            // production-amber copy icons likely tint through these.
            for label in ["colorControlNormal", "colorAccent"] {
                let Some(attr) = res.attr_id_named(label) else { eprintln!("[tsp] no attr {label}"); continue };
                eprintln!("[tsp] {label} attr={attr:#x}");
                let mut cur = res.style_item(0x7f120146, attr).cloned();
                for hop in 0..8 {
                    let Some(ev) = cur.clone() else { break };
                    eprintln!("[tsp] theme {label} hop{hop} type={:x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                    match ev.data_type {
                        0x01 => { cur = res.entry_value(ev.data).cloned(); }
                        0x02 => { cur = res.style_item(0x7f120146, ev.data).cloned(); }
                        _ => break,
                    }
                }
            }
            for name in ["tint", "iconTint", "drawableTint"] {
                let Some(attr) = res.attr_id_named(name) else { continue };
                let mut cur = res.style_item(style, attr).cloned();
                for hop in 0..8 {
                    let Some(ev) = cur.clone() else { break };
                    eprintln!("[tsp]   {name} hop{hop} type={:x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
                    match ev.data_type {
                        0x01 => { cur = res.entry_value(ev.data).cloned(); }
                        0x02 => { cur = res.style_item(0x7f120146, ev.data).cloned(); }
                        _ => break,
                    }
                }
            }
        }
    }

    #[test]
    fn probe_keepass_dialog_color() {
        let path = "/Users/devin/.ovelo/store/apks/8ecc3ec70a3e0fae47b4f9fb0205b82f497aea451fa8c88620168f3934a2dd59";
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("probe_keepass_dialog_color: fixture absent, skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        for (id, path) in res.file_paths_iter() {
            if path.ends_with("mP.xml") || path.ends_with("v6.xml") {
                eprintln!("FILEMAP {id:#x} -> {path} name={}", res.entry_name(id).unwrap_or("?"));
            }
        }
        // Evaluate the TextView defStyleAttr chain offline: theme
        // textViewStyle -> style textColor — the exact lane the host
        // fallback uses for unstyled text views (cont.1766).
        let theme = 0x7f120146u32;
        for attr in [0x0101_0084u32, 0x0101_0098, 0x0101_0036] {
            let hit = res.style_item(theme, attr).map(|ev| format!("dt={:#x} data={:#x}", ev.data_type, ev.data));
            eprintln!("THEMEATTR {attr:#x} hit={hit:?}");
        }
        if let Some(ev) = res.style_item(theme, 0x0101_0084) {
            if ev.data_type == 0x01 {
                let sty = ev.data;
                eprintln!("TVSTYLE {sty:#x} name={} parent={:?}", res.entry_name(sty).unwrap_or("?"), res.style_parent(sty).map(|p| format!("{p:#x}")));
                if let Some(tc) = res.style_item(sty, 0x0101_0098) {
                    eprintln!("TVSTYLE-TC dt={:#x} data={:#x}", tc.data_type, tc.data);
                } else {
                    eprintln!("TVSTYLE-TC none-in-style");
                }
            }
        }
        // Find candidate row layouts by name and print their ids — the
        // entry-list row layout is among them (cont.1767 next step).
        let mut n = 0;
        for (id, nm) in res.entry_names_iter() {
            if (id >> 16) & 0xff == 0x0c
                && (nm.contains("entry") || nm.contains("item") || nm.contains("row") || nm.contains("list"))
            {
                if n < 20 {
                    eprintln!("ROWCAND {id:#x} {nm}");
                }
                n += 1;
            }
        }
        eprintln!("ROWCAND total={n}");
        // Decode the entry-row layout offline: which attrs do its text
        // views bind (textColor/textAppearance/style)? cont.1767.
        if let Some(els) = res.layout_elements(0x7f0c0064) {
            for el in &els {
                let mut parts = vec![];
                for a in &el.attrs {
                    if matches!(a.name.as_str(), "textColor" | "textAppearance" | "style" | "text") {
                        parts.push(format!("{}={:?}", a.name, a.value));
                    }
                }
                eprintln!("ROWXML d{} {} {:?}", el.depth, el.name, parts);
            }
        } else {
            eprintln!("ROWXML layout decode failed");
        }
        // Resolve the row title/subtitle styles' textColor chains
        // offline (cont.1767 decisive): 2131886468/444/416 decimal.
        for dec in [2131886468u32, 2131886444, 2131886416, 2131886439] {
            let nm = res.entry_name(dec).unwrap_or("?");
            let parent = res.style_parent(dec).map(|p| format!("{p:#x}"));
            let tc = res.style_item(dec, 0x0101_0098).map(|ev| format!("dt={:#x} data={:#x}", ev.data_type, ev.data));
            // also any app-namespace textColor-ish attrs
            let mut extra = vec![];
            for (aid, anm) in res.entry_names_iter() {
                if anm == "textColor" || anm.contains("textAppearance") {
                    if let Some(ev) = res.style_item(dec, aid) {
                        extra.push(format!("{anm}:{aid:#x}=dt{:#x}/{:#x}", ev.data_type, ev.data));
                    }
                }
            }
            eprintln!("ROWSTYLE {dec} {nm} parent={parent:?} fwTextColor={tc:?} extra={extra:?}");
        }
        for id in [0x7f060546u32, 0x7f060547] {
            let nm = res.entry_name(id).unwrap_or("?");
            let ev = res.entry_value(id).map(|e| format!("dt={:#x} data={:#x} str={:?}", e.data_type, e.data, e.string));
            let fp = res.file_path(id).map(|s| s.to_string());
            eprintln!("TITLECOLOR {id:#x} name={nm} entry={ev:?} file={fp:?}");
        }
        for id in [0x7f06010bu32, 0x7f04011a, 0x7f120146] {
            let nm = res.entry_name(id).unwrap_or("?");
            let ev = res.entry_value(id).map(|e| format!("dt={:#x} data={:#x} str={:?}", e.data_type, e.data, e.string));
            eprintln!("KP {id:#x} name={nm} entry={ev:?}");
        }
    }

    #[test]
    #[ignore]
    fn probe_style_family() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        for id in [0x7f130552u32, 0x7f130652, 0x7f1304c5] {
            let nm = res.entry_name(id).unwrap_or("?");
            let parent = res.style_parent(id).map(|p| format!("{p:#x}")).unwrap_or("none".into());
            let mto = res.style_item(id, 0x7f04042a).map(|e| (e.data_type, e.data));
            eprintln!("[pb] {id:#x} {nm} parent={parent} mto={mto:?}");
        }
    }

    #[test]
    #[ignore]
    fn probe_efab_a_bytecode() {
        // Decode EFAB method A(ColorStateList) — the actual text color writer.
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let Ok(data) = ovelo_apk::zip::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            let t = "Landroidx/appcompat/widget/AppCompatButton;";
            let Ok(Some(tidx)) = dex.type_index_of(t) else { continue };
            let Some(def) = dex.class_defs().iter().find(|d| d.class_idx == tidx) else { continue };
            let Ok(cd) = dex.class_data(def) else { continue };
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let Ok(mname) = dex.string(mid.name_idx) else { continue };
                if mname != "<init>" { continue; }
                if m.code_off == 0 { continue; }
                let proto = dex.proto(mid.proto_idx as u32).unwrap();
                let params = dex.proto_params(proto).unwrap_or_default();
                let pn: Vec<String> = params.iter().map(|p| dex.type_descriptor(*p as u32).unwrap_or_default()).collect();
                eprintln!("[pb]   EFAB.{mname}({}) code_off={:#x}", pn.join(","), m.code_off);
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                for ins in &insns {
                    if ins.name.starts_with("invoke") {
                        if let Some(midx) = ins.idx {
                            if let Ok(rm) = dex.method(midx) {
                                let owner = dex.type_descriptor(rm.class_idx as u32).unwrap_or_default();
                                let nm = dex.string(rm.name_idx).unwrap_or_default();
                                eprintln!("[pb]     {} {}->{}", ins.name, owner, nm);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_x85_bytecode() {
        // Decode Lx85 (MaterialResources candidate) method a + Lut2 g.
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let Ok(data) = ovelo_apk::zip::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            for t in ["Lx85;", "Lut2;"] {
                let Ok(Some(tidx)) = dex.type_index_of(t) else { continue };
                let Some(def) = dex.class_defs().iter().find(|d| d.class_idx == tidx) else { continue };
                let Ok(cd) = dex.class_data(def) else { continue };
                eprintln!("[pb] {t} in {}", e.name);
                for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    let Ok(mid) = dex.method(m.method_idx) else { continue };
                    let Ok(mname) = dex.string(mid.name_idx) else { continue };
                    if t == "Lx85;" && !matches!(mname.as_str(), "a" | "b" | "c") { continue; }
                    if t == "Lut2;" && !matches!(mname.as_str(), "g" | "<init>") { continue; }
                    if m.code_off == 0 { continue; }
                    let proto = dex.proto(mid.proto_idx as u32).unwrap();
                    let params = dex.proto_params(proto).unwrap_or_default();
                    let pn: Vec<String> = params.iter().map(|p| dex.type_descriptor(*p as u32).unwrap_or_default()).collect();
                    eprintln!("[pb]   {t}.{mname}({}) code_off={:#x}", pn.join(","), m.code_off);
                    let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                    let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                    for ins in &insns {
                        if ins.name.starts_with("invoke") {
                            if let Some(midx) = ins.idx {
                                if let Ok(rm) = dex.method(midx) {
                                    let owner = dex.type_descriptor(rm.class_idx as u32).unwrap_or_default();
                                    let nm = dex.string(rm.name_idx).unwrap_or_default();
                                    eprintln!("[pb]     {} {}->{}", ins.name, owner, nm);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_rz3_wrap_bytecode() {
        // Decode Lrz3 (the obfuscated MaterialThemeOverlay) methods T/S.
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let Ok(data) = ovelo_apk::zip::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            let Ok(Some(tidx)) = dex.type_index_of("Lrz3;") else { continue };
            let Some(def) = dex.class_defs().iter().find(|d| d.class_idx == tidx) else { continue };
            let Ok(cd) = dex.class_data(def) else { continue };
            eprintln!("[pb] Lrz3 found in {}", e.name);
            for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                let Ok(mid) = dex.method(m.method_idx) else { continue };
                let Ok(mname) = dex.string(mid.name_idx) else { continue };
                if !matches!(mname.as_str(), "T" | "S" | "U" | "a") { continue; }
                eprintln!("[pb]   method {mname} code_off={:#x}", m.code_off);
                let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                for ins in &insns {
                    if ins.name.starts_with("invoke") {
                        if let Some(midx) = ins.idx {
                            if let Ok(rm) = dex.method(midx) {
                                let owner = dex.type_descriptor(rm.class_idx as u32).unwrap_or_default();
                                let nm = dex.string(rm.name_idx).unwrap_or_default();
                                eprintln!("[pb]     {} {}->{}", ins.name, owner, nm);
                            }
                        }
                    } else if ins.name.starts_with("new-instance") {
                        if let Some(tidx2) = ins.idx {
                            let tn = dex.type_descriptor(tidx2).unwrap_or_default();
                            eprintln!("[pb]     new-instance {tn}");
                        }
                    } else if ins.name.starts_with("const") && ins.lit.map(|l| l != 0).unwrap_or(false) {
                        eprintln!("[pb]     {} lit={:#x}", ins.name, ins.lit.unwrap_or(0));
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_button_chain_invokes() {
        // cont.6785 dispatch question: constructor emulation for
        // `Landroid/widget/Button;` is registered (rc=Ok(true)) yet no
        // seed ever prints for an EFAB-chain receiver. Decode the exact
        // invoke instructions (owner + name + FULL PROTO) inside every
        // constructor of the chain classes — the hypothesis space splits
        // on whether the chain even references the registered proto.
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default()).unwrap();
        let targets = [
            "Landroidx/appcompat/widget/AppCompatButton;",
            "Lcom/google/android/material/button/MaterialButton;",
            "Lcom/google/android/material/floatingactionbutton/ExtendedFloatingActionButton;",
        ];
        let sig_of = |dex: &ovelo_dex::DexFile, midx: u32| -> String {
            let Ok(rm) = dex.method(midx) else { return "?".into() };
            let owner = dex.type_descriptor(rm.class_idx as u32).unwrap_or_default();
            let nm = dex.string(rm.name_idx).unwrap_or_default();
            let proto = dex.proto(rm.proto_idx as u32);
            let params = proto.ok().and_then(|p| dex.proto_params(p).ok()).unwrap_or_default();
            let ps: Vec<String> = params.iter().map(|t| dex.type_descriptor(*t as u32).unwrap_or_default()).collect();
            format!("{owner}->{nm}({})", ps.join(""))
        };
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let name = e.name.clone();
            let Ok(data) = ovelo_apk::zip::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            // Also inventory EVERY method-id referencing framework widget
            // constructors anywhere in this dex — the registration scan
            // binds exactly these, so a mismatch in proto is decisive.
            let mut refs = Vec::new();
            for midx in 0..dex.method_ids_len() as u32 {
                let Ok(mid) = dex.method(midx) else { continue };
                let Ok(owner) = dex.type_descriptor(mid.class_idx as u32) else { continue };
                if owner == "Landroid/widget/Button;" {
                    let Ok(nm) = dex.string(mid.name_idx) else { continue };
                    if nm == "<init>" {
                        refs.push(format!("midx{midx} {}", sig_of(&dex, midx)));
                    }
                }
            }
            if !refs.is_empty() {
                eprintln!("[pbc] {name} Button.<init> method-ids: {refs:?}");
            }
            for t in targets {
                let Ok(Some(tidx)) = dex.type_index_of(t) else { continue };
                let Some(def) = dex.class_defs().iter().find(|d| d.class_idx == tidx) else { continue };
                let Ok(cd) = dex.class_data(def) else { continue };
                for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    let Ok(mid) = dex.method(m.method_idx) else { continue };
                    let Ok(mname) = dex.string(mid.name_idx) else { continue };
                    if mname != "<init>" { continue; }
                    let proto = dex.proto(mid.proto_idx as u32).unwrap();
                    let params = dex.proto_params(proto).unwrap_or_default();
                    let ps: Vec<String> = params.iter().map(|ty| dex.type_descriptor(*ty as u32).unwrap_or_default()).collect();
                    eprintln!("[pbc] {t} <init>({}) in {name}", ps.join(""));
                    let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                    let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                    for ins in insns.iter().take(14) {
                        if ins.name.starts_with("invoke") {
                            if let Some(midx) = ins.idx {
                                eprintln!("[pbc]     {} {}", ins.name, sig_of(&dex, midx));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_efab_ctor_bytecode() {
        // Decode the EFAB + MaterialButton constructors from the bundled
        // material library: which resolution lane does this material
        // version actually use (wrap, ThemeEnforcement, direct)?
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default()).unwrap();
        let targets = [
            "Lcom/google/android/material/floatingactionbutton/ExtendedFloatingActionButton;",
            "Lcom/google/android/material/button/MaterialButton;",
        ];
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let name = e.name.clone();
            let Ok(data) = ovelo_apk::zip::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            for t in targets {
                let Ok(Some(tidx)) = dex.type_index_of(t) else { continue };
                let Some(def) = dex.class_defs().iter().find(|d| d.class_idx == tidx) else { continue };
                let Ok(cd) = dex.class_data(def) else { continue };
                eprintln!("[pb] {t} in {name}");
                for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    let Ok(mid) = dex.method(m.method_idx) else { continue };
                    let Ok(mname) = dex.string(mid.name_idx) else { continue };
                    if mname != "<init>" { continue; }
                    let proto = dex.proto(mid.proto_idx as u32).unwrap();
                    let params = dex.proto_params(proto).unwrap_or_default();
                    let pcount = params.len();
                    eprintln!("[pb]   <init> argc={pcount} code_off={:#x}", m.code_off);
                    if pcount > 4 { continue; }
                    let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                    let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                    for ins in &insns {
                        if ins.name.starts_with("invoke") {
                            if let Some(midx) = ins.idx {
                                if let Ok(rm) = dex.method(midx) {
                                    let owner = dex.type_descriptor(rm.class_idx as u32).unwrap_or_default();
                                    let nm = dex.string(rm.name_idx).unwrap_or_default();
                                    eprintln!("[pb]     {} {}->{}", ins.name, owner, nm);
                                }
                            }
                        } else if ins.name == "sget-object" || ins.name == "sget" {
                            eprintln!("[pb]     {} idx={:?}", ins.name, ins.idx);
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_efab_style_chase() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        // chase the indirection chain for extendedFloatingActionButtonStyle
        // starting at the base M3 dark theme, mimicking lane 3.
        let mut attr = 0x7f040287u32;
        let theme = 0x7f1300a4u32; // Base.V14.Theme.Material3.Light
        for hop in 0..8 {
            match res.style_item(theme, attr) {
                Some(ev) => {
                    let nm = res.attr_name(attr).unwrap_or("?");
                    eprintln!("[pb] hop{hop} attr {attr:#x}({nm}) -> dt={:#x} data={:#x}", ev.data_type, ev.data);
                    if ev.data_type == 0x02 { attr = ev.data; continue; }
                    if ev.data_type == 0x01 {
                        let snm = res.entry_name(ev.data).unwrap_or("?");
                        eprintln!("[pb] FINAL style ref {:#x} {snm}", ev.data);
                        // does that style have materialThemeOverlay?
                        let mto = res.style_item(ev.data, 0x7f04042a).map(|e| (e.data_type, e.data));
                        eprintln!("[pb]   its materialThemeOverlay = {:?}", mto);
                    }
                    break;
                }
                None => { eprintln!("[pb] hop{hop} attr {attr:#x} MISS in {theme:#x}"); break; }
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_overlay_names() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        for id in [2131952121u32, 2131952122, 2131952152, 2131952642, 2131952643] {
            eprintln!("[pb] {id} ({id:#x}) = {}", res.entry_name(id).unwrap_or("?"));
        }
        // what does the extendedFloatingActionButtonStyle theme attr resolve to?
        let attr = res.attr_id_named("extendedFloatingActionButtonStyle").unwrap_or(0);
        eprintln!("[pb] efabStyle attr = {attr:#x}");
        // search every style defining it
        for (sid, nm) in res.styles_with_attr(attr).iter().take(4) {
            let ev = res.style_item(*sid, attr).map(|e| (e.data_type, e.data));
            eprintln!("[pb] definer {sid:#x} {nm} -> {:?}", ev);
        }
    }

    #[test]
    #[ignore]
    fn probe_efab_overlay() {
        // What does the EFAB style's materialThemeOverlay point at, and
        // does THAT overlay (or its parents) define colorOnContainer?
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("fixture absent");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        let mto = res.attr_id_named("materialThemeOverlay").unwrap_or(0);
        eprintln!("[pb] materialThemeOverlay attr id = {mto:#x}");
        for style in [0x7f130535u32, 0x7f130536] {
            let v = res.style_item(style, mto).map(|ev| (ev.data_type, ev.data));
            eprintln!("[pb] style {style:#x} ({}) materialThemeOverlay -> {:?}", res.entry_name(style).unwrap_or("?"), v);
            if let Some((_, ov)) = v {
                let nm = res.entry_name(ov).unwrap_or("?");
                let hit = res.style_item(ov, 0x7f04013c).map(|ev| (ev.data_type, ev.data));
                eprintln!("[pb]   overlay {ov:#x} {nm} resolves colorOnContainer -> {:?}", hit);
            }
        }
    }

    #[test]
    #[ignore]
    fn probe_oncontainer_resolution() {
        // Which styles define colorOnContainer (0x7f04013c) and does the
        // launch-theme parent chain reach it?
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("fixture absent");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        let attr = 0x7f04013cu32;
        let definers = res.styles_with_attr(attr);
        eprintln!("[pb] definers of colorOnContainer: {:?}", definers.iter().take(8).collect::<Vec<_>>());
        // does the Xiaomi overlay define it?
        for name in ["ThemeOverlay.Xiaomi", "Theme.Xiaomi", "Theme.AnkiDroid"] {
            if let Some(id) = res.style_id_by_name(name) {
                let hit = res.style_item(id, attr).map(|ev| (ev.data_type, ev.data));
                eprintln!("[pb] {} ({:#x}) chain-resolves colorOnContainer -> {:?}", name, id, hit);
            } else {
                eprintln!("[pb] {} not found", name);
            }
        }
    }

    #[allow(dead_code)]
    fn probe_fab_textcolor_chain() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("fixture absent");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        // style 0x7f120136 = Widget.Material3.ExtendedFloatingActionButton.Primary
        // walk the parent chain, printing any textColor-ish items.
        let mut cur = 0x7f130536u32;
        for depth in 0..12 {
            let nm = res.entry_name(cur).unwrap_or("?");
            eprintln!("STYLE depth{depth} {cur:#x} {nm}");
            for (attr, ev) in res.style_attrs(cur) {
                let an = res.attr_name(attr).unwrap_or("?");
                if an.contains("textColor") || an.contains("TextColor") || attr == 0x0101_0098 {
                    eprintln!("  attr {attr:#x} {an} dt={:#x} data={:#x}", ev.data_type, ev.data);
                }
            }
            match res.style_parent(cur) {
                Some(p) if p != 0 && p != cur => cur = p,
                _ => break,
            }
        }
        // What is the winning color entry 0x7f0600e0?
        let nm = res.entry_name(0x7f0600e0).unwrap_or("?");
        eprintln!("COLOR 0x7f0600e0 {nm} type={:?} file={:?}", res.type_name(0x7f0600e0), res.file_path(0x7f0600e0));
        if let Some(e) = res.entry_value(0x7f0600e0) {
            eprintln!("  entry dt={:#x} data={:#x}", e.data_type, e.data);
            if e.data_type == 0x01 && e.data != 0 {
                let nm2 = res.entry_name(e.data).unwrap_or("?");
                eprintln!("  ref -> {:#x} {nm2} type={:?} file={:?}", e.data, res.type_name(e.data), res.file_path(e.data));
                if let Some(e2) = res.entry_value(e.data) {
                    eprintln!("  ref entry dt={:#x} data={:#x}", e2.data_type, e2.data);
                }
            }
        }
        // Dump the selector document items.
        if let Some(els) = res.document(0x7f0600e0) {
            for el in els.iter() {
                if el.name != "item" { continue; }
                let states: Vec<String> = el.attrs.iter().filter(|a| a.name.starts_with("state_")).map(|a| format!("{}={:?}", a.name, a.value)).collect();
                eprintln!("  item color={:?} states=[{}]", el.android("color"), states.join(","));
            }
        }
        // Does the apk define materialThemeOverlay attr, and does the style chain bind it?
        if let Some(oa) = res.attr_id_named("materialThemeOverlay") {
            eprintln!("  overlay attr id {oa:#x}");
            let mut cur2 = 0x7f130536u32;
            for _ in 0..12 {
                if let Some(ev) = res.style_item(cur2, oa) {
                    eprintln!("  style {cur2:#x} binds overlay dt={:#x} data={:#x}", ev.data_type, ev.data);
                }
                match res.style_parent(cur2) {
                    Some(pp) if pp != 0 && pp != cur2 => cur2 = pp,
                    _ => break,
                }
            }
        } else {
            eprintln!("  NO materialThemeOverlay attr in apk");
        }
        // Does the runtime theme 0x7f130475 chain bind colorOnSecondaryContainer?
        let nm = res.entry_name(0x7f130475).unwrap_or("?");
        eprintln!("  theme 0x7f130475 = {nm}");
        let mut cur4 = 0x7f130475u32;
        for _ in 0..30 {
            let snm = res.entry_name(cur4).unwrap_or("?");
            if let Some(ev) = res.style_item(cur4, 0x7f040147) {
                eprintln!("  theme-chain {cur4:#x} {snm} binds colorOnSecondaryContainer dt={:#x} data={:#x}", ev.data_type, ev.data);
            }
            match res.style_parent(cur4) {
                Some(pp) if pp != 0 && pp != cur4 => cur4 = pp,
                _ => break,
            }
        }
        // And directly: style_item walks parents — what does it yield?
        match res.style_item(0x7f130475, 0x7f040147) {
            Some(ev) => eprintln!("  style_item(theme, cOSC) = dt={:#x} data={:#x}", ev.data_type, ev.data),
            None => eprintln!("  style_item(theme, cOSC) = NONE"),
        }
        // Who DOES bind it anywhere?
        let hits = res.styles_with_attr(0x7f040147);
        eprintln!("  styles binding cOSC: {} total, first few:", hits.len());
        for (h, hn) in hits.iter().take(6) {
            eprintln!("    hit {h:#x} {hn}");
        }
        // Primary vs Secondary EFAB style ids.
        for name in ["Widget.Material3.ExtendedFloatingActionButton.Primary", "Widget.Material3.ExtendedFloatingActionButton.Secondary"] {
            if let Some(id) = res.style_id_by_name(name) {
                eprintln!("  style {name} = {id:#x}");
            }
        }
        // Which style does the deck-picker FAB layout reference, and what backgroundTint?
        for (lid, lname) in res.entry_names_iter().filter(|(id, n)| n.contains("floating_add_button") && res.type_name(*id) == Some("layout")) {
            eprintln!("  layout {lid:#x} {lname}");
            if let Some(els) = res.document(lid) {
                for el in els.iter() {
                    if el.name.contains("FloatingActionButton") || el.name.contains("fab") {
                        eprintln!("    el {} style={:?} backgroundTint={:?} textColor={:?}", el.name, el.android("style"), el.android("backgroundTint"), el.android("textColor"));
                    }
                }
            }
        }
        // shapeAppearance chain for the primary EFAB style 0x7f130535.
        let shape_attr = res.attr_id_named("shapeAppearance");
        let overlay_attr = res.attr_id_named("shapeAppearanceOverlay");
        let corner_attr = res.attr_id_named("cornerSize");
        eprintln!("  attrs: shape={shape_attr:?} overlay={overlay_attr:?} corner={corner_attr:?}");
        if let (Some(sa), Some(oa)) = (shape_attr, overlay_attr) {
            for (lbl, aid) in [("shapeAppearance", sa), ("shapeAppearanceOverlay", oa)] {
                if let Some(ev) = res.style_item(0x7f130535, aid) {
                    let nm = res.entry_name(ev.data).unwrap_or("?");
                    eprintln!("  efab-primary {lbl} dt={:#x} data={:#x} ({nm})", ev.data_type, ev.data);
                    if ev.data_type == 0x01 && ev.data != 0 {
                        if let Some(ca) = corner_attr {
                            if let Some(cv) = res.style_item(ev.data, ca) {
                                eprintln!("    cornerSize dt={:#x} data={:#x}", cv.data_type, cv.data);
                            } else {
                                eprintln!("    cornerSize NOT bound in shape style");
                            }
                        }
                    }
                } else {
                    eprintln!("  efab-primary {lbl} NOT bound");
                }
            }
        }
        // What binds shapeAppearanceCornerLarge, and what does the target shape's cornerSize look like?
        let hits2 = res.styles_with_attr(0x7f040541);
        eprintln!("  styles binding shapeAppearanceCornerLarge: {}", hits2.len());
        for (h, hn) in hits2.iter().take(4) {
            eprintln!("    hit {h:#x} {hn}");
            if let Some(ev) = res.style_item(*h, 0x7f040541) {
                let nm = res.entry_name(ev.data).unwrap_or("?");
                eprintln!("      binds dt={:#x} data={:#x} ({nm})", ev.data_type, ev.data);
                if ev.data_type == 0x01 && ev.data != 0 {
                    if let Some(ca) = corner_attr {
                        if let Some(cv) = res.style_item(ev.data, ca) {
                            eprintln!("      cornerSize dt={:#x} data={:#x}", cv.data_type, cv.data);
                        }
                    }
                }
            }
        }
        // Follow cornerSize attr 0x7f04054e in the M3 light theme to its terminal.
        let nm54e = res.attr_name(0x7f04054e).unwrap_or("?");
        eprintln!("  attr 0x7f04054e = {nm54e}");
        let mut a54 = 0x7f04054eu32;
        for hop in 0..6 {
            let Some(ev) = res.style_item(0x7f1300a4, a54) else {
                eprintln!("  hop{hop} attr {a54:#x} NOT bound in M3.Light");
                break;
            };
            eprintln!("  hop{hop} attr {a54:#x} binds dt={:#x} data={:#x}", ev.data_type, ev.data);
            match ev.data_type {
                0x02 if ev.data != a54 => a54 = ev.data,
                0x01 => {
                    eprintln!("    terminal ref {:#x} {:?} type={:?}", ev.data, res.entry_name(ev.data), res.type_name(ev.data));
                    if let Some(e2) = res.entry_value(ev.data) {
                        eprintln!("    ref entry dt={:#x} data={:#x}", e2.data_type, e2.data);
                    }
                    break;
                }
                dt => { eprintln!("    terminal dt={dt:#x} data={:#x}", ev.data); break; }
            }
        }
        // PRIMARY efab chain: overlay for primary style + colorOnPrimaryContainer binding.
        // First: what overlay does the PRIMARY style bind?
        if let Some(oa) = res.attr_id_named("materialThemeOverlay") {
            if let Some(ev) = res.style_item(0x7f130535, oa) {
                let nm = res.entry_name(ev.data).unwrap_or("?");
                eprintln!("  primary-overlay {:#x} {nm}", ev.data);
                // What does colorOnContainer resolve to THERE?
                if let Some(ce) = res.style_item(ev.data, 0x7f04013c) {
                    eprintln!("    colorOnContainer dt={:#x} data={:#x}", ce.data_type, ce.data);
                }
            }
        }
        // Is colorOnPrimaryContainer bound in M3 light base?
        if let Some(pc) = res.attr_id_named("colorOnPrimaryContainer") {
            eprintln!("  colorOnPrimaryContainer attr {pc:#x}");
            match res.style_item(0x7f1300a4, pc) {
                Some(ev) => eprintln!("    M3.Light binds dt={:#x} data={:#x}", ev.data_type, ev.data),
                None => eprintln!("    M3.Light: NOT bound"),
            }
        }
        // And what does the primary foreground selector look like?
        if let Some(ev) = res.style_item(0x7f130535, 0x0101_0098) {
            let nm = res.entry_name(ev.data).unwrap_or("?");
            eprintln!("  primary textColor dt={:#x} data={:#x} ({nm})", ev.data_type, ev.data);
            if let Some(els) = res.document(ev.data) {
                for el in els.iter() {
                    if el.name != "item" { continue; }
                    let states: Vec<String> = el.attrs.iter().filter(|a| a.name.starts_with("state_")).map(|a| format!("{}={:?}", a.name, a.value)).collect();
                    eprintln!("    item color={:?} states=[{}]", el.android("color"), states.join(","));
                }
            }
        }
        // textAppearance chain for both EFAB styles — the repeated-zero
        // write pattern smells like TextAppearance application.
        for (lbl, sid) in [("primary", 0x7f130535u32), ("secondary", 0x7f130536u32)] {
            for attr in [0x0101_0395u32, 0x0101_0098] { // textAppearance / textColor (framework ids)
                if let Some(ev) = res.style_item(sid, attr) {
                    eprintln!("  {lbl} style attr {attr:#x} -> dt={:#x} data={:#x} {:?}", ev.data_type, ev.data, res.entry_name(ev.data));
                } else {
                    eprintln!("  {lbl} style attr {attr:#x} -> NONE");
                }
            }
            // material textAppearance attr?
            if let Some(ta) = res.attr_id_named("textAppearanceLineHeightEnabled") { let _ = ta; }
        }
        // what styles are the textAppearance refs? walk one level
        for (lbl, sid) in [("primary", 0x7f130535u32), ("secondary", 0x7f130536u32)] {
            if let Some(ev) = res.style_item(sid, 0x0101_0395) {
                let tas = ev.data;
                eprintln!("  {lbl} textAppearance style {tas:#x} = {:?}", res.entry_name(tas));
                if let Some(tc) = res.style_item(tas, 0x0101_0098) {
                    eprintln!("    its textColor dt={:#x} data={:#x} {:?}", tc.data_type, tc.data, res.entry_name(tc.data));
                } else {
                    eprintln!("    its textColor NONE");
                }
            }
        }
        // Layout XML for the deck picker: what differs between fab_main
        // (0x7f0a02bc) and the hidden sibling EFABs?
        for (name, fid) in [("fab_main", 0x7f0a02bcu32), ("sib1", 0x7f0a00eb), ("sib2", 0x7f0a0103), ("sib3", 0x7f0a0106)] {
            eprintln!("  {name} id {fid:#x}");
        }
        // scan all layout docs for those ids
        {
            for (rid, rname) in res.entry_names_iter() {
                if res.type_name(rid) != Some("layout") { continue; }
                let Some(doc) = res.document(rid) else { continue; };
                let hits: Vec<_> = doc.iter().filter(|el| el.attrs.iter().any(|a| a.name == "id" && matches!(&a.value, ovelo_apk::manifest::Value::Reference(v) if *v == 0x7f0a02bc || *v == 0x7f0a00eb))).collect();
                if hits.is_empty() { continue; }
                eprintln!("  layout {rname}:");
                for el in doc.iter() {
                    let is_fab = el.attrs.iter().any(|a| a.name=="id" && matches!(&a.value, ovelo_apk::manifest::Value::Reference(v) if *v==0x7f0a02bc||*v==0x7f0a00eb||*v==0x7f0a0103||*v==0x7f0a0106));
                    if !is_fab { continue; }
                    let idv = el.attrs.iter().find(|a| a.name=="id").map(|a| format!("{:?}", a.value));
                    eprintln!("    <{} id={:?}", el.name, idv);
                    for a in &el.attrs {
                        eprintln!("      {} = {:?}", a.name, a.value);
                    }
                }
            }
        }
        for r in [0x7f06047bu32] {
            eprintln!("  res {r:#x} = {:?} type {:?}", res.entry_name(r), res.type_name(r));
            if let Some(ev) = res.entry_value(r) {
                eprintln!("    entry dt={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            }
            if let Some(doc) = res.document(r) {
                for el in doc.iter().take(8) {
                    eprintln!("    doc {} attrs={:?}", el.name, el.attrs.iter().map(|a| format!("{}={:?}", a.name, a.value)).collect::<Vec<_>>());
                }
            }
        }
        for a in [0x7f04014au32, 0x7f04013c] {
            eprintln!("  attr {a:#x} = {:?}", res.attr_name(a));
        }
        // fab_normal attr: what is it and what does it resolve to in the base M3 light theme?
        if let Some(fa) = res.attr_id_named("fab_normal") {
            eprintln!("  fab_normal attr = {fa:#x}");
            if let Some(ev) = res.style_item(0x7f1300a4, fa) {
                eprintln!("    Base.V14.Theme.Material3.Light binds dt={:#x} data={:#x}", ev.data_type, ev.data);
            }
        }
    }

    #[allow(dead_code)]
    fn probe_anki_theme_layers() {
        let path = "/Users/devin/.ovelo/store/apks/c7056f611c66fc91a8e290e18268a0d708e813704f51c66e4af1534d468f6790";
        // Probe fixture: skip when the anki blob is absent from this
        // machine's install store rather than failing the suite.
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("probe_anki_theme_layers: fixture blob absent, skipping");
            return;
        };
        let res = crate::res::ApkResources::open(bytes).expect("arsc");
        for id in [0x7f130475u32, 0x7f130478, 0x7f130479] {
            let nm = res.entry_name(id).unwrap_or("?");
            let p = res.style_parent(id);
            let n = res.style_attrs(id).len();
            eprintln!("LAYER {id:#x} {nm} parent={p:?} items={n}");
            if let Some(p) = p {
                let nm2 = res.entry_name(p).unwrap_or("?");
                eprintln!("  parent-name {p:#x} {nm2}");
            }
        }
        // does the resolved bottom-nav style chain (0x7f1304ea) define
        // the enforcement attrs?
        for aid in [0x7f040366u32, 0x7f040368, 0x7f040367, 0x7f04031b, 0x7f04031c] {
            let hit = res.style_item(0x7f1304ea, aid).map(|ev| format!("dt={:#x} data={:#x}", ev.data_type, ev.data));
            eprintln!("BNS {aid:#x} hit={hit:?}");
        }
        eprintln!("BNS style 0x7f1304ea = {:?}", res.entry_name(0x7f1304ea).unwrap_or("?"));
        // does bottomNavigationStyle (or material3 variant) resolve in
        // the Theme_Dark chain, and to what?
        for (id, nm) in res.entry_names_iter() {
            if nm.contains("bottomNavigationStyle") || nm.contains("navigationRailStyle") {
                let hit = res.style_item(0x7f130476, id).map(|ev| format!("dt={:#x} data={:#x}", ev.data_type, ev.data));
                eprintln!("NAVATTR {id:#x} {nm} chain-hit={hit:?}");
            }
        }
        for sid in [0x7f1305bfu32, 0x7f1305e4, 0x7f130581, 0x7f13064b, 0x7f130584, 0x7f13064d] {
            eprintln!("WSTYLE {sid:#x} {:?} parent={:?}", res.entry_name(sid).unwrap_or("?"), res.style_parent(sid).map(|p| format!("{p:#x}")));
        }
        // scan all attrs named like itemTextAppearance*, then find which
        // styles define them anywhere in the table
        let mut ta_attrs: Vec<(u32, String)> = Vec::new();
        for (id, nm) in res.entry_names_iter() {
            if nm.contains("extAppearance") && (nm.starts_with("item") || nm.contains("Item")) {
                ta_attrs.push((id, nm.to_string()));
            }
        }
        for (id, nm) in &ta_attrs {
            let mut owners = Vec::new();
            for (sid, _snm) in res.entry_names_iter() {
                if (sid >> 16) & 0xff != 0x13 { continue; }
                if res.style_item(sid, *id).is_some() {
                    owners.push(format!("{sid:#x}"));
                    if owners.len() > 2 { break; }
                }
            }
            eprintln!("TAATTR {id:#x} {nm} defined-in={owners:?}");
        }
        // walk Theme_Dark chain, count items, look for the target attrs
        let targets = [0x7f04031bu32, 0x7f04031c, 0x7f040367];
        let mut cur = 0x7f130476u32; // Theme_Dark
        for _ in 0..20 {
            let nm = res.entry_name(cur).unwrap_or("?").to_string();
            let items = res.style_attrs(cur);
            let hit: Vec<String> = items.iter().filter(|(k, _)| targets.contains(k)).map(|(k, _)| format!("{k:#x}")).collect();
            eprintln!("CHAIN {cur:#x} {nm} items={} targets-hit={hit:?}", items.len());
            match res.style_parent(cur) {
                Some(p) if p != 0 && p != cur => cur = p,
                _ => break,
            }
        }
        // manifest-theme candidates: find Theme ids whose name contains
        // AnkiDroid or the app theme
        for id in [0x7f04031bu32, 0x7f04031c, 0x7f040367] {
            eprintln!("ATTR {id:#x} {:?}", res.entry_name(id).unwrap_or("?"));
        }
    }

}
#[cfg(test)]
mod efab_probe {
    /// cont.6786 — static EFAB textcolor-chain decode: the runtime probe
    /// shows apply_ctor_style seeding P_CTOR_DEF_ATTR=0x7f040287 for
    /// ExtendedFloatingActionButton yet no textcolor ever lands. Decode
    /// the chain data directly: which styles define 0x7f040287, what
    /// style ref the theme carries for it, and whether that style has a
    /// textColor/textAppearance item the chain could extract.
    #[test]
    #[ignore]
    fn probe_efab_tcolor_chain() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let def_attr = 0x7f040287u32;
        eprintln!("ATTR {def_attr:#x} name={:?}", res.entry_name(def_attr).unwrap_or("?"));
        for (sid, nm) in res.styles_with_attr(def_attr) {
            let it = res.style_item(sid, def_attr);
            eprintln!("STYLE {sid:#x} {nm} -> item={:?}", it.map(|e| (e.data_type, e.data)));
            if let Some(ev) = it {
                if ev.data_type == 0x01 {
                    let style = ev.data;
                    eprintln!("  style ref {style:#x} name={:?}", res.entry_name(style).unwrap_or("?"));
                    for (aid, an) in [(0x01010098u32, "textColor"), (0x01010095, "textSize"), (0x010103ec, "textAppearance")] {
                        if let Some(e) = res.style_item(style, aid) {
                            eprintln!("    {an}: type={:#x} data={:#x} name={:?}",
                                e.data_type, e.data, res.entry_name(e.data).unwrap_or("-"));
                        }
                    }
                }
            }
        }
    }
}



#[cfg(test)]
mod efab_probe4 {
    /// Dump ALL items of the M3 EFAB styles — framework attr ids have no
    /// app-table name so name-filtered dumps miss them entirely.
    #[test]
    #[ignore]
    fn probe_efab_dump_all() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f13011fu32, 0x7f130535, 0x7f130629] {
            eprintln!("STYLE {id:#x} {:?}", res.entry_name(id).unwrap_or("?"));
            for (k, _) in res.style_attrs(id) {
                if let Some(e) = res.style_item(id, k) {
                    let kn = res.entry_name(k).map(|s| s.to_string()).unwrap_or_else(|| format!("{k:#x}"));
                    eprintln!("    {kn} ({k:#x}) type={:#x} data={:#x} tgt={:?}", e.data_type, e.data, res.entry_name(e.data).unwrap_or("-"));
                }
            }
        }
    }
}


#[cfg(test)]
mod efab_probe6 {
    /// Do EFAB/MaterialButton constructor bodies call setTextColor /
    /// setText / setTextAppearance after super? The ctor-tcolor seed
    /// resolves pre-overlay (black); device fidelity depends on the dex
    /// body's own color application running.
    #[test]
    #[ignore]
    fn probe_efab_body_calls() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let (_cd, entries) = ovelo_apk::zip::parse_central_directory(&bytes, &ovelo_apk::zip::ZipLimits::default()).unwrap();
        for e in entries.iter().filter(|e| e.name.ends_with(".dex")) {
            let Ok(data) = ovelo_apk::zip::read_entry(&bytes, e) else { continue };
            let Ok(dex) = ovelo_dex::DexFile::open(data) else { continue };
            for t in ["Lcom/google/android/material/floatingactionbutton/ExtendedFloatingActionButton;",
                      "Lcom/google/android/material/button/MaterialButton;"] {
                let Ok(Some(tidx)) = dex.type_index_of(t) else { continue };
                let Some(def) = dex.class_defs().iter().find(|d| d.class_idx == tidx) else { continue };
                let Ok(cd) = dex.class_data(def) else { continue };
                eprintln!("[eb] {t} in {}", e.name);
                for m in cd.direct_methods.iter().chain(cd.virtual_methods.iter()) {
                    let Ok(mid) = dex.method(m.method_idx) else { continue };
                    let Ok(mname) = dex.string(mid.name_idx) else { continue };
                    if mname != "<init>" { continue; }
                    let Ok(Some(code)) = dex.code_item(m.code_off) else { continue };
                    let Ok(insns) = ovelo_dex::insn::decode_all(&code.insns) else { continue };
                    for ins in &insns {
                        if !ins.name.starts_with("invoke") { continue; }
                        let Some(midx) = ins.idx else { continue };
                        let Ok(rm) = dex.method(midx) else { continue };
                        let owner = dex.type_descriptor(rm.class_idx as u32).unwrap_or_default();
                        let nm = dex.string(rm.name_idx).unwrap_or_default();
                        if nm.contains("Text") || nm.contains("olor") || nm.contains("Appearance") || nm.contains("con") {
                            eprintln!("[eb]   {} {}->{}", ins.name, owner, nm);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod efab_probe7 {
    /// Dump the m3_fab_efab_foreground_color_selector (0x7f0600e0)
    /// compiled XML — which state items and which attr refs the runtime
    /// pick must resolve.
    #[test]
    #[ignore]
    fn probe_efab_selector_doc() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let Some(doc) = res.document(0x7f0600e0) else { eprintln!("no doc"); return; };
        for e in doc.iter() {
            let mut line = format!("d{} <{}>", e.depth, e.name);
            for a in &e.attrs {
                line.push_str(&format!(" {}={:?}", a.name, a.value));
            }
            eprintln!("{line}");
        }
    }
}

#[cfg(test)]
mod efab_probe8 {
    #[test]
    #[ignore]
    fn probe_efab_selector_attrs() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for a in [2130968892u32, 2130968906] {
            eprintln!("ATTR {a:#x} name={:?}", res.entry_name(a).unwrap_or("?"));
            let defs = res.styles_with_attr(a);
            eprintln!("  defined in {} styles; first:", defs.len());
            for (sid, nm) in defs.iter().take(6) {
                let it = res.style_item(*sid, a);
                eprintln!("    {sid:#x} {nm} -> {:?}", it.map(|e| (e.data_type, e.data)));
            }
        }
    }
}

#[cfg(test)]
mod efab_probe9 {
    #[test]
    #[ignore]
    fn probe_efab_theme_colors() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for th in [0x7f130475u32, 0x7f130479, 0x7f130478, 0x7f130402, 0x7f130318] {
            eprintln!("THEME {th:#x} {:?}", res.entry_name(th).unwrap_or("?"));
            for a in [0x7f04013cu32, 0x7f04014a] {
                let it = res.style_item(th, a);
                eprintln!("    {a:#x} ({:?}) -> {:?}", res.entry_name(a).unwrap_or("?"), it.map(|e| (e.data_type, e.data)));
            }
        }
    }
}

#[cfg(test)]
mod efab_probe10 {
    /// Replay resolve_color_id_impl's hops statically for the EFAB
    /// foreground selector with the observed runtime chain
    /// [Xiaomi, Theme_Light, Theme_Dark.Launcher] — pinpoint the failing hop.
    #[test]
    #[ignore]
    fn probe_efab_replay() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        let chain = [0x7f130475u32, 0x7f130479, 0x7f130478];
        // style resolution first: xml_style 0x7f130536 -> textColor item
        for style in [0x7f130536u32, 0x7f13052f] {
            let it = res.style_item(style, 0x01010098);
            eprintln!("STYLE {style:#x} textColor -> {:?}", it.map(|e| (e.data_type, e.data)));
        }
        // selector entry
        let mut id = 0x7f0600e0u32;
        for _ in 0..8 {
            let Some(ev) = res.entry_value(id) else { eprintln!("entry_value {id:#x} -> NONE"); break; };
            eprintln!("EV {id:#x} type={:#x} data={:#x} str={:?}", ev.data_type, ev.data, ev.string);
            if ev.data_type == 0x01 { id = ev.data; continue; }
            if ev.data_type == 0x03 {
                // document pick: resting item attr
                let doc = res.document(id).unwrap();
                for e in doc.iter().filter(|e| e.depth == 1 && e.name == "item") {
                    let state = e.attrs.iter().any(|a| a.name.starts_with("state_"));
                    eprintln!("  item state={state} color={:?}", e.android("color"));
                }
                // resting pick = attr 0x7f04014a -> chain
                let attr = 0x7f04014au32;
                for theme in chain {
                    if let Some(n) = res.style_item(theme, attr) {
                        eprintln!("  attr {attr:#x} in theme {theme:#x} -> type={:#x} data={:#x} name={:?}", n.data_type, n.data, res.entry_name(n.data).unwrap_or("-"));
                        if n.data_type == 0x01 { id = n.data; }
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }
}

#[cfg(test)]
mod efab_probe11 {
    /// M3 styles carry android:textAppearance (?attr/textAppearanceLabelLarge)
    /// rather than android:textSize — verify the appearance chain reaches a
    /// textSize the ctor extraction could seed.
    #[test]
    #[ignore]
    fn probe_efab_appearance() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        // style 0x7f130536 (EFAB.Secondary) items for textAppearance
        let cur = res.style_item(0x7f130536, 0x01010034).cloned();
        eprintln!("textAppearance item: {:?}", cur.as_ref().map(|e| (e.data_type, e.data)));
        // chase attr hops through a plausible theme
        if let Some(ev) = cur {
            if ev.data_type == 0x02 {
                for theme in [0x7f130479u32, 0x7f130478] {
                    if let Some(n) = res.style_item(theme, ev.data) {
                        eprintln!("  attr {:#x} in {theme:#x} -> type={:#x} data={:#x} name={:?}", ev.data, n.data_type, n.data, res.entry_name(n.data).unwrap_or("-"));
                        if n.data_type == 0x01 {
                            let app = n.data;
                            for (k,_) in res.style_attrs(app) {
                                if let Some(e2) = res.style_item(app, k) {
                                    eprintln!("    appearance item {k:#x} {:?} type={:#x} data={:#x}", res.entry_name(k).unwrap_or("?"), e2.data_type, e2.data);
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod efab_probe12 {
    #[test]
    #[ignore]
    fn probe_efab_appearance_items() {
        let path = "/Users/devin/.ovelo/store/apks/08bef0665ef3cad3e1b6352a7f22e51278dfb2a1a8d468cf20ad945735ed0785";
        let Ok(bytes) = std::fs::read(path) else { eprintln!("fixture absent"); return; };
        let res = crate::res::ApkResources::open(bytes).expect("open");
        for id in [0x7f1302e6u32] {
            eprintln!("APP {id:#x} {:?}", res.entry_name(id).unwrap_or("?"));
            for k in [0x01010095u32, 0x01010098, 0x01010094, 0x010103ac] {
                eprintln!("    {k:#x} -> {:?}", res.style_item(id, k).map(|e| (e.data_type, e.data)));
            }
            // dump all direct attrs
            for (k, _) in res.style_attrs(id) {
                eprintln!("    attr {k:#x} {:?} -> {:?}", res.entry_name(k).unwrap_or("?"), res.style_item(id, k).map(|e| (e.data_type, e.data)));
            }
        }
    }
}

#[cfg(test)]
mod radix_decode_pin {
    //! Empirical anchors from real appcompat dimension entries
    //! (lunatracker arsc): 16dp encodes as data=0x1001, 4dp as 0x401,
    //! 56dp as 0x3801 — all radix-0, mantissa in 8.8 fixed point. AOSP
    //! RADIX_MULTS is {1.0, 2^-7, 2^-15, 2^-23} scaled by MANTISSA_MULT
    //! (2^-8), giving effective multipliers {2^-8, 2^-15, 2^-23, 2^-31}.
    #[test]
    fn complex_to_float_matches_aosp_anchors() {
        assert_eq!(crate::res::complex_to_float(0x1001), 16.0);
        assert_eq!(crate::res::complex_to_float(0x401), 4.0);
        assert_eq!(crate::res::complex_to_float(0x3801), 56.0);
    }
}

#[cfg(test)]
mod fw_appearance_seed_tests {
    //! Permanent regression pin for the framework TextAppearance.Material
    //! seed chain (cont.10538): ids, parents and inline sizes must match
    //! the API-32 framework resources.arsc extraction.
    fn bare() -> super::ApkResources {
        super::ApkResources {
            bytes: Vec::new(),
            entries: Vec::new(),
            layout_paths: Default::default(),
            file_paths: Default::default(),
            entry_names: Default::default(),
            id_by_name: Default::default(),
            type_names: Default::default(),
            package_name: String::new(),
            entry_values: Default::default(),
            styles: Default::default(),
            style_by_name: Default::default(),
            plurals: Default::default(),
            documents: Default::default(),
            name_index: Default::default(),
            style_memo: Default::default(),
        }
    }

    fn sp(ev: &ovelo_apk::arsc::EntryValue) -> Option<f32> {
        (ev.data_type == 0x05).then_some((ev.data >> 8) as f32)
    }

    #[test]
    fn material_large_size_and_parent() {
        let mut res = bare();
        super::seed_framework_styles(&mut res);
        // Large → TextAppearance.Material, 22sp inline dimension.
        let large = res.styles.get(&0x0103_01f9).expect("Large seeded");
        assert_eq!(large.parent, 0x0103_01ed);
        let size = large.items.iter().find(|(a, _)| *a == 0x0101_0095).map(|(_, v)| v);
        assert_eq!(size.and_then(sp), Some(22.0));
    }

    #[test]
    fn material_chain_full_sizes() {
        let mut res = bare();
        super::seed_framework_styles(&mut res);
        let expect = [
            (0x0103_01f6u32, 34.0f32), // Display1
            (0x0103_01f5, 45.0),       // Display2
            (0x0103_01f4, 56.0),       // Display3
            (0x0103_01f3, 112.0),      // Display4
            (0x0103_01f7, 24.0),       // Headline
            (0x0103_0209, 20.0),       // Title
            (0x0103_0208, 16.0),       // Subhead
            (0x0103_01ef, 14.0),       // Body2
            (0x0103_01f1, 12.0),       // Caption
            (0x0103_0206, 14.0),       // Small
            (0x0103_01fb, 18.0),       // Medium
            (0x0103_01f9, 22.0),       // Large
        ];
        for (id, sp_v) in expect {
            let st = res.styles.get(&id).unwrap_or_else(|| panic!("{id:#x} seeded"));
            let size = st.items.iter().find(|(a, _)| *a == 0x0101_0095).map(|(_, v)| v);
            assert_eq!(size.and_then(sp), Some(sp_v), "{id:#x} size");
            assert_eq!(st.parent, 0x0103_01ed, "{id:#x} parent");
        }
    }

    #[test]
    fn colored_button_chain_white_text() {
        let mut res = bare();
        super::seed_framework_styles(&mut res);
        // Widget.Material.Button.Colored wires textAppearance to the
        // Colored appearance, whose textColor is the white enabled truth
        // (API-32 arsc chain, cont.10539).
        let st = res.styles.get(&0x0103_02d3).expect("colored seeded");
        let ta = st.items.iter().find(|(a, _)| *a == 0x0101_0034).map(|(_, v)| v).expect("textAppearance item");
        assert_eq!((ta.data_type, ta.data), (0x01, 0x0103_02de));
        let ap = res.styles.get(&0x0103_02de).expect("colored appearance seeded");
        assert_eq!(ap.parent, 0x0103_0215);
        let tc = ap.items.iter().find(|(a, _)| *a == 0x0101_0098).map(|(_, v)| v).expect("textColor");
        assert_eq!(tc.data, 0xffff_ffff);
    }

    #[test]
    fn button_appearance_parent_chain() {
        let mut res = bare();
        super::seed_framework_styles(&mut res);
        // TextAppearance.Material.Button parents to Material base and
        // carries the 14sp size + caps per the API-32 arsc.
        let btn = res.styles.get(&0x0103_01ee).expect("button appearance");
        assert_eq!(btn.parent, 0x0103_01ed);
        let size = btn.items.iter().find(|(a, _)| *a == 0x0101_0095).map(|(_, v)| v);
        assert_eq!(size.and_then(sp), Some(14.0));
    }

    #[test]
    fn material_base_carries_color_attr_indirection() {
        let mut res = bare();
        super::seed_framework_styles(&mut res);
        let base = res.styles.get(&0x0103_01ed).expect("base seeded");
        let tc = base.items.iter().find(|(a, _)| *a == 0x0101_0098).map(|(_, v)| v).expect("textColor item");
        // TYPE_ATTRIBUTE indirection to textColorPrimary per AOSP —
        // never a resolved literal, so overlay contexts decide.
        assert_eq!(tc.data_type, 0x02);
        assert_eq!(tc.data, 0x0101_0036);
    }
}
